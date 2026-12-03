//! The state of an LV2 plugin, taken while its audio thread runs it. LV2 lets `save()` run
//! beside `run()` (state.h), so the state is made by lilv from the plugin's instance as lilv
//! has it, with the values of the control inputs from meloet's own copy of them: the instance
//! is never reached through livi, whose port buffer the audio thread writes.

use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::Path;
use std::ptr::{NonNull, null, null_mut};

use livi::Features;
use livi::lilv::{self, sys};
use lv2_raw::LV2Feature;

/// `LV2_STATE_IS_POD | LV2_STATE_IS_PORTABLE`, as livi takes a state.
const FLAGS: u32 = 1 | 2;

/// The lilv instance under a livi one; only ever handed to lilv.
#[derive(Clone, Copy)]
pub(super) struct RawInstance(NonNull<sys::LilvInstance>);

// `lilv::instance::Instance` is its pointer and nothing else, so the pointer is at its start.
const _: () = {
    assert!(size_of::<lilv::instance::Instance>() == size_of::<NonNull<sys::LilvInstance>>());
    assert!(align_of::<lilv::instance::Instance>() == align_of::<NonNull<sys::LilvInstance>>());
};

impl RawInstance {
    /// Read before the audio thread has the instance. Good for as long as the instance.
    pub(super) fn of(instance: &livi::Instance) -> RawInstance {
        let lilv: *const lilv::instance::Instance = instance.raw().instance();
        // SAFETY: the bytes of the type are those of its one pointer (checked above).
        RawInstance(unsafe { lilv.cast::<NonNull<sys::LilvInstance>>().read() })
    }
}

/// A state lilv made, freed with it.
pub(super) struct Taken(NonNull<sys::LilvState>);

impl Drop for Taken {
    fn drop(&mut self) {
        // SAFETY: lilv's own state, freed once.
        unsafe { sys::lilv_state_free(self.0.as_ptr()) };
    }
}

/// What lilv asks the value of each control input from.
struct Ports<'a> {
    symbols: &'a HashMap<CString, u32>,
    /// By port number.
    values: &'a [Option<f32>],
    float: u32,
}

/// `LilvGetPortValueFunc`.
unsafe extern "C" fn port_value(
    symbol: *const c_char,
    ports: *mut c_void,
    size: *mut u32,
    kind: *mut u32,
) -> *const c_void {
    if symbol.is_null() || ports.is_null() || size.is_null() || kind.is_null() {
        return null();
    }
    // SAFETY: `ports` is the `Ports` `take` hands lilv for this call; a symbol is a C string.
    let (ports, symbol) = unsafe { (&*ports.cast::<Ports>(), CStr::from_ptr(symbol)) };
    let Some(value) =
        (ports.symbols.get(symbol)).and_then(|&port| ports.values.get(port as usize)?.as_ref())
    else {
        return null();
    };
    // SAFETY: lilv's own words for the answer; the value lives until `take` returns.
    unsafe {
        *size = size_of::<f32>() as u32;
        *kind = ports.float;
    }
    std::ptr::from_ref(value).cast()
}

/// The URID map and unmap of `features`; they live as long as `features`.
fn urid(features: &Features) -> Result<[*const LV2Feature; 2], String> {
    let no_worker = LV2Feature {
        uri: c"urn:meloet:none".as_ptr(),
        data: null_mut(),
    };
    let mut found = [None, None];
    for feature in features.iter_features(&no_worker) {
        // SAFETY: a feature's URI is a C string.
        match unsafe { CStr::from_ptr(feature.uri) }.to_bytes() {
            b"http://lv2plug.in/ns/ext/urid#map" => found[0] = Some(std::ptr::from_ref(feature)),
            b"http://lv2plug.in/ns/ext/urid#unmap" => found[1] = Some(std::ptr::from_ref(feature)),
            _ => {}
        }
    }
    match found {
        [Some(map), Some(unmap)] => Ok([map, unmap]),
        _ => Err("no URID map".into()),
    }
}

/// The state of `instance`, an instance of the plugin `plugin_uri`, with each control input
/// at its value in `values` (by port number, the port found by its symbol in `symbols`; one
/// that is `None` is left out).
///
/// # Safety
/// `instance` is alive. No call LV2 keeps from `save()` (`instantiate`, `activate`,
/// `deactivate`, `cleanup`, the state's `restore`) runs meanwhile: meloet makes those on this
/// thread only. lilv asks the plugin for its state interface (`extension_data`) here, beside
/// `run`, which LV2's core rules keep a "Discovery" function from; as other hosts that take
/// states with lilv, meloet counts on the plugin answering it without touching anything else.
pub(super) unsafe fn take(
    world: &livi::World,
    features: &Features,
    plugin_uri: &str,
    instance: RawInstance,
    symbols: &HashMap<CString, u32>,
    values: &[Option<f32>],
) -> Result<Taken, String> {
    let raw = world.raw();
    let uri = raw.new_uri(plugin_uri);
    let [map, unmap] = urid(features)?;
    let list = [map, unmap, null()];
    let ports = Ports {
        symbols,
        values,
        float: features.urid(c"http://lv2plug.in/ns/ext/atom#Float"),
    };
    // SAFETY: lilv's own world, plugin and instance; the features and `ports` live for the
    // call. lilv copies each value as it is given.
    let state = unsafe {
        let plugin = sys::lilv_plugins_get_by_uri(
            sys::lilv_world_get_all_plugins(raw.as_ptr()),
            uri.as_ptr(),
        );
        if plugin.is_null() {
            return Err("the plugin's bundle does not describe it any more".into());
        }
        sys::lilv_state_new_from_instance(
            plugin,
            instance.0.as_ptr(),
            (*map).data.cast(),
            null(),
            null(),
            null(),
            null(),
            Some(port_value),
            std::ptr::from_ref(&ports).cast_mut().cast(),
            FLAGS,
            list.as_ptr(),
        )
    };
    NonNull::new(state)
        .map(Taken)
        .ok_or_else(|| "state: lilv made none".into())
}

impl Taken {
    /// As Turtle, with `uri` as its subject, as `livi::state::State::to_string` gives it.
    pub(super) fn text(
        &self,
        world: &livi::World,
        features: &Features,
        uri: &str,
    ) -> Result<String, String> {
        let [map, unmap] = urid(features)?;
        let uri = CString::new(uri).map_err(|e| e.to_string())?;
        // SAFETY: a state of lilv's own, made in this world with these features; the text is
        // lilv's, freed by it.
        unsafe {
            let text = sys::lilv_state_to_string(
                world.raw().as_ptr(),
                (*map).data.cast(),
                (*unmap).data,
                self.0.as_ptr(),
                uri.as_ptr(),
                null(),
            );
            if text.is_null() {
                return Err("state: lilv wrote none".into());
            }
            let owned = CStr::from_ptr(text).to_string_lossy().into_owned();
            sys::lilv_free(text.cast());
            Ok(owned)
        }
    }

    /// Writes it as the preset `label`: the file `file` in the bundle folder `dir`, and its
    /// line in the bundle's manifest (`lilv_state_save`).
    pub(super) fn save(
        &self,
        world: &livi::World,
        features: &Features,
        dir: &Path,
        file: &str,
        label: &str,
    ) -> Result<(), String> {
        let [map, unmap] = urid(features)?;
        let c = |text: &str| CString::new(text).map_err(|e| e.to_string());
        let dir = c(dir.to_str().ok_or("not a place a preset is written to")?)?;
        let (file, label) = (c(file)?, c(label)?);
        // SAFETY: as in `text`.
        let status = unsafe {
            sys::lilv_state_set_label(self.0.as_ptr(), label.as_ptr());
            sys::lilv_state_save(
                world.raw().as_ptr(),
                (*map).data.cast(),
                (*unmap).data,
                self.0.as_ptr(),
                null(),
                dir.as_ptr(),
                file.as_ptr(),
            )
        };
        if status != 0 {
            return Err(format!("the preset was not written ({status})"));
        }
        Ok(())
    }
}
