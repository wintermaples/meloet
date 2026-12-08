#![allow(non_snake_case)]

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, c_char, c_int, c_uint, c_void};
use std::io::Write as _;
use std::ptr::{null, null_mut};

use vst3::Steinberg::Vst::{
    BusDirection, BusInfo, BusInfo_, BusTypes_, IAudioProcessor, IAudioProcessorTrait, IComponent,
    IComponentHandler, IComponentTrait, IEditController, IEditControllerTrait, IoMode, MediaType,
    MediaTypes_, ParameterInfo, ProcessData, ProcessSetup, RoutingInfo, SpeakerArr,
    SpeakerArrangement, String128, SymbolicSampleSizes_, TChar,
};
use vst3::Steinberg::{
    FIDString, FUnknown, IBStream, IPlugFrame, IPlugFrameTrait, IPlugView,
    IPlugViewContentScaleSupport, IPlugViewContentScaleSupportTrait, IPlugViewTrait,
    IPluginBaseTrait, IPluginFactory, IPluginFactory2Trait, IPluginFactory3, IPluginFactory3Trait,
    IPluginFactoryTrait, PClassInfo, PClassInfo_, PClassInfo2, PClassInfoW, PFactoryInfo, TBool,
    TUID, ViewRect, char16, int16, int32, kInvalidArgument, kNotImplemented, kResultFalse,
    kResultOk, kResultTrue, tresult, uint32,
};
use vst3::{Class, ComPtr, ComRef, ComWrapper, uid};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, KillTimer, MB_OK, MessageBoxW, MoveWindow, SetTimer, WS_CHILD,
    WS_VISIBLE,
};

/// "meloet-test-vst3".
const CID: TUID = uid(0x6D656C6F, 0x65742D74, 0x6573742D, 0x76737433);
const NAME: &str = "Täst ウィンドウ";
const VENDOR: &str = "meloet tests";
/// The view at a scale of 1: as it starts, after it asked to grow, and the smallest it takes.
const SIZE: (i32, i32) = (300, 200);
const GROWN: (i32, i32) = (400, 260);
const SMALLEST: (i32, i32) = (100, 80);
const GROW_AFTER_MS: u32 = 300;
const GROW_TIMER: usize = 1;

fn log(line: &str) {
    if let Some(path) = std::env::var_os("MELOET_TEST_VST3_LOG")
        && let Ok(mut file) = (std::fs::OpenOptions::new().create(true).append(true)).open(path)
    {
        let _ = writeln!(file, "{line}");
    }
}

/// Writes to descriptors 1 and 2 of each C runtime in this process, as `printf` and
/// `fprintf(stderr, …)` would, and to Rust's standard output and error.
fn noise() {
    type Found = unsafe extern "system" fn() -> isize;
    type Write = unsafe extern "C" fn(c_int, *const c_void, c_uint) -> c_int;
    let text = b"noise from the test plugin\n";
    for runtime in ["ucrtbase.dll", "msvcrt.dll"] {
        let name = wide(runtime);
        // SAFETY: a NUL-terminated name; a runtime found is the process's own and stays; its
        // `_write` has this signature.
        unsafe {
            let module = GetModuleHandleW(name.as_ptr());
            if module.is_null() {
                continue;
            }
            if let Some(found) = GetProcAddress(module, c"_write".as_ptr().cast()) {
                let write = std::mem::transmute::<Found, Write>(found);
                for fd in [1, 2] {
                    write(fd, text.as_ptr().cast(), text.len() as c_uint);
                }
            }
        }
    }
    println!("noise from the test plugin");
    eprintln!("noise from the test plugin");
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// What `MELOET_TEST_VST3_FAULT` asks of the plugin at `at` (`MELOET_TEST_VST3_FAULT_AT`:
/// `init` in `InitDll`, else `create` in `createInstance`), as a plugin that goes wrong
/// while it is read: `crash` (an access violation), `abort` (a fail-fast, as Rust's and the C
/// runtime's `abort` are), `hang`, `box` (a message box that waits for a person).
fn fault(at: &str) {
    let Some(what) = std::env::var_os("MELOET_TEST_VST3_FAULT") else {
        return;
    };
    let wanted = std::env::var_os("MELOET_TEST_VST3_FAULT_AT");
    if wanted.as_deref().unwrap_or("create".as_ref()) != at {
        return;
    }
    log(&format!("fault {} at {at}", what.to_string_lossy()));
    match what.to_str() {
        // SAFETY: none; the write to address 0 is the point.
        Some("crash") => unsafe { std::ptr::null_mut::<u32>().write_volatile(1) },
        Some("abort") => std::process::abort(),
        Some("hang") => loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
        },
        Some("box") => {
            let (text, title) = (wide("The test plugin waits for a click."), wide(NAME));
            // SAFETY: two NUL-terminated texts; no owner window.
            unsafe { MessageBoxW(null_mut(), text.as_ptr(), title.as_ptr(), MB_OK) };
        }
        _ => {}
    }
}

fn chars(text: &str, into: &mut [c_char]) {
    let end = text.len().min(into.len() - 1);
    for (to, from) in into.iter_mut().zip(text.bytes().take(end)) {
        *to = from as c_char;
    }
    into[end] = 0;
}

fn wide_chars(text: &str, into: &mut [TChar]) {
    let (mut end, most) = (0, into.len() - 1);
    for (to, from) in into.iter_mut().take(most).zip(text.encode_utf16()) {
        *to = from;
        end += 1;
    }
    into[end] = 0;
}

struct Factory;

impl Class for Factory {
    type Interfaces = (IPluginFactory3,);
}

impl IPluginFactoryTrait for Factory {
    unsafe fn getFactoryInfo(&self, info: *mut PFactoryInfo) -> tresult {
        // SAFETY: the host's struct to fill, or null.
        let Some(info) = (unsafe { info.as_mut() }) else {
            return kInvalidArgument;
        };
        chars(VENDOR, &mut info.vendor);
        kResultOk
    }

    unsafe fn countClasses(&self) -> int32 {
        1
    }

    unsafe fn getClassInfo(&self, index: int32, info: *mut PClassInfo) -> tresult {
        // SAFETY: as above.
        let (0, Some(info)) = (index, unsafe { info.as_mut() }) else {
            return kInvalidArgument;
        };
        noise();
        info.cid = CID;
        info.cardinality = PClassInfo_::ClassCardinality_::kManyInstances as int32;
        chars("Audio Module Class", &mut info.category);
        chars("Test", &mut info.name);
        kResultOk
    }

    unsafe fn createInstance(
        &self,
        cid: FIDString,
        iid: FIDString,
        obj: *mut *mut c_void,
    ) -> tresult {
        // SAFETY: a class id is 16 bytes.
        if cid.is_null() || obj.is_null() || unsafe { *cid.cast::<TUID>() } != CID {
            return kInvalidArgument;
        }
        log("createInstance");
        fault("create");
        let Some(made) = ComWrapper::new(Plugin).to_com_ptr::<FUnknown>() else {
            return kInvalidArgument;
        };
        let made = made.as_ptr();
        // SAFETY: the object's own `queryInterface`, which adds the reference `obj` holds.
        unsafe { ((*(*made).vtbl).queryInterface)(made, iid.cast::<TUID>(), obj) }
    }
}

impl IPluginFactory2Trait for Factory {
    unsafe fn getClassInfo2(&self, _index: int32, _info: *mut PClassInfo2) -> tresult {
        kNotImplemented
    }
}

impl IPluginFactory3Trait for Factory {
    unsafe fn getClassInfoUnicode(&self, index: int32, info: *mut PClassInfoW) -> tresult {
        // SAFETY: as above.
        let (0, Some(info)) = (index, unsafe { info.as_mut() }) else {
            return kInvalidArgument;
        };
        info.cid = CID;
        info.cardinality = PClassInfo_::ClassCardinality_::kManyInstances as int32;
        chars("Audio Module Class", &mut info.category);
        wide_chars(NAME, &mut info.name);
        chars("Fx", &mut info.subCategories);
        wide_chars(VENDOR, &mut info.vendor);
        wide_chars("1.2.3", &mut info.version);
        wide_chars("VST 3.7", &mut info.sdkVersion);
        kResultOk
    }

    unsafe fn setHostContext(&self, _context: *mut FUnknown) -> tresult {
        kResultOk
    }
}

/// The component, its processor and its controller in one object.
struct Plugin;

impl Class for Plugin {
    type Interfaces = (IComponent, IAudioProcessor, IEditController);
}

impl IPluginBaseTrait for Plugin {
    unsafe fn initialize(&self, _context: *mut FUnknown) -> tresult {
        kResultOk
    }

    unsafe fn terminate(&self) -> tresult {
        kResultOk
    }
}

impl IComponentTrait for Plugin {
    unsafe fn getControllerClassId(&self, _class: *mut TUID) -> tresult {
        kNotImplemented
    }

    unsafe fn setIoMode(&self, _mode: IoMode) -> tresult {
        kResultOk
    }

    unsafe fn getBusCount(&self, kind: MediaType, _direction: BusDirection) -> int32 {
        int32::from(kind == MediaTypes_::kAudio as MediaType)
    }

    unsafe fn getBusInfo(
        &self,
        kind: MediaType,
        direction: BusDirection,
        index: int32,
        bus: *mut BusInfo,
    ) -> tresult {
        // SAFETY: the host's struct to fill, or null.
        let Some(bus) = (unsafe { bus.as_mut() }) else {
            return kInvalidArgument;
        };
        if kind != MediaTypes_::kAudio as MediaType || index != 0 {
            return kInvalidArgument;
        }
        bus.mediaType = kind;
        bus.direction = direction;
        bus.channelCount = 2;
        wide_chars("Main", &mut bus.name);
        bus.busType = BusTypes_::kMain as int32;
        bus.flags = BusInfo_::BusFlags_::kDefaultActive as uint32;
        kResultOk
    }

    unsafe fn getRoutingInfo(&self, _in: *mut RoutingInfo, _out: *mut RoutingInfo) -> tresult {
        kNotImplemented
    }

    unsafe fn activateBus(
        &self,
        _kind: MediaType,
        _direction: BusDirection,
        _index: int32,
        _state: TBool,
    ) -> tresult {
        kResultOk
    }

    unsafe fn setActive(&self, _state: TBool) -> tresult {
        kResultOk
    }

    unsafe fn setState(&self, _state: *mut IBStream) -> tresult {
        kResultOk
    }

    unsafe fn getState(&self, _state: *mut IBStream) -> tresult {
        kResultOk
    }
}

impl IAudioProcessorTrait for Plugin {
    unsafe fn setBusArrangements(
        &self,
        _inputs: *mut SpeakerArrangement,
        _ins: int32,
        _outputs: *mut SpeakerArrangement,
        _outs: int32,
    ) -> tresult {
        kResultOk
    }

    unsafe fn getBusArrangement(
        &self,
        _direction: BusDirection,
        index: int32,
        arrangement: *mut SpeakerArrangement,
    ) -> tresult {
        if index != 0 || arrangement.is_null() {
            return kInvalidArgument;
        }
        // SAFETY: checked above.
        unsafe { *arrangement = SpeakerArr::kStereo };
        kResultOk
    }

    unsafe fn canProcessSampleSize(&self, size: int32) -> tresult {
        if size == SymbolicSampleSizes_::kSample32 as int32 {
            kResultOk
        } else {
            kResultFalse
        }
    }

    unsafe fn getLatencySamples(&self) -> uint32 {
        0
    }

    unsafe fn setupProcessing(&self, _setup: *mut ProcessSetup) -> tresult {
        kResultOk
    }

    unsafe fn setProcessing(&self, _state: TBool) -> tresult {
        kResultOk
    }

    unsafe fn process(&self, data: *mut ProcessData) -> tresult {
        // SAFETY: the host's block, with as many buffers as it says, each of `numSamples`.
        unsafe {
            let Some(data) = data.as_ref() else {
                return kInvalidArgument;
            };
            if data.numInputs < 1
                || data.numOutputs < 1
                || data.inputs.is_null()
                || data.outputs.is_null()
            {
                return kResultOk;
            }
            let (input, output) = (&*data.inputs, &*data.outputs);
            let channels = input.numChannels.min(output.numChannels).max(0) as usize;
            for channel in 0..channels {
                let from = *input.__field0.channelBuffers32.add(channel);
                let to = *output.__field0.channelBuffers32.add(channel);
                if from.is_null() || to.is_null() {
                    continue;
                }
                for frame in 0..data.numSamples.max(0) as usize {
                    *to.add(frame) = *from.add(frame) * 0.5;
                }
            }
        }
        kResultOk
    }

    unsafe fn getTailSamples(&self) -> uint32 {
        0
    }
}

impl IEditControllerTrait for Plugin {
    unsafe fn setComponentState(&self, _state: *mut IBStream) -> tresult {
        kResultOk
    }

    unsafe fn setState(&self, _state: *mut IBStream) -> tresult {
        kResultOk
    }

    unsafe fn getState(&self, _state: *mut IBStream) -> tresult {
        kResultOk
    }

    unsafe fn getParameterCount(&self) -> int32 {
        0
    }

    unsafe fn getParameterInfo(&self, _index: int32, _info: *mut ParameterInfo) -> tresult {
        kInvalidArgument
    }

    unsafe fn getParamStringByValue(
        &self,
        _id: u32,
        _value: f64,
        _text: *mut String128,
    ) -> tresult {
        kInvalidArgument
    }

    unsafe fn getParamValueByString(
        &self,
        _id: u32,
        _text: *mut TChar,
        _value: *mut f64,
    ) -> tresult {
        kInvalidArgument
    }

    unsafe fn normalizedParamToPlain(&self, _id: u32, value: f64) -> f64 {
        value
    }

    unsafe fn plainParamToNormalized(&self, _id: u32, value: f64) -> f64 {
        value
    }

    unsafe fn getParamNormalized(&self, _id: u32) -> f64 {
        0.0
    }

    unsafe fn setParamNormalized(&self, _id: u32, _value: f64) -> tresult {
        kInvalidArgument
    }

    unsafe fn setComponentHandler(&self, _handler: *mut IComponentHandler) -> tresult {
        kResultOk
    }

    unsafe fn createView(&self, name: FIDString) -> *mut IPlugView {
        // SAFETY: a NUL-terminated name, or null.
        if name.is_null() || unsafe { CStr::from_ptr(name) } != c"editor" {
            return null_mut();
        }
        log("createView");
        View::make()
    }
}

thread_local! {
    /// The view that asks to grow when the timer comes. Main thread only.
    static GROWING: Cell<*const View> = const { Cell::new(null()) };
}

struct View {
    /// This view as the host holds it; no reference of its own.
    me: Cell<*mut IPlugView>,
    frame: RefCell<Option<ComPtr<IPlugFrame>>>,
    child: Cell<HWND>,
    scale: Cell<f32>,
    /// At a scale of 1.
    size: Cell<(i32, i32)>,
}

impl Class for View {
    type Interfaces = (IPlugView, IPlugViewContentScaleSupport);
}

impl View {
    fn make() -> *mut IPlugView {
        let view = ComWrapper::new(View {
            me: Cell::new(null_mut()),
            frame: RefCell::new(None),
            child: Cell::new(null_mut()),
            scale: Cell::new(1.0),
            size: Cell::new(SIZE),
        });
        let Some(made) = view.to_com_ptr::<IPlugView>() else {
            return null_mut();
        };
        view.me.set(made.as_ptr());
        made.into_raw()
    }

    fn scaled(&self, (width, height): (i32, i32)) -> (i32, i32) {
        let scale = self.scale.get();
        let by = |length: i32| (length as f32 * scale).round() as i32;
        (by(width), by(height))
    }

    /// Asks the host for the view's size at its scale.
    fn ask(&self) {
        let (width, height) = self.scaled(self.size.get());
        let mut rect = ViewRect {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        let frame = self.frame.borrow().clone();
        if let Some(frame) = frame {
            log(&format!("ask {width}x{height}"));
            // SAFETY: the host's frame, set for this view, on the main thread.
            unsafe { frame.resizeView(self.me.get(), &mut rect) };
        }
    }
}

unsafe extern "system" fn grow(window: HWND, _: u32, timer: usize, _: u32) {
    // SAFETY: the timer of this view's own window; the view is alive while it is attached
    // (`removed` clears `GROWING`).
    unsafe {
        KillTimer(window, timer);
        if let Some(view) = GROWING.take().as_ref() {
            view.size.set(GROWN);
            view.ask();
        }
    }
}

impl IPlugViewTrait for View {
    unsafe fn isPlatformTypeSupported(&self, kind: FIDString) -> tresult {
        // SAFETY: a NUL-terminated name, or null.
        if !kind.is_null() && unsafe { CStr::from_ptr(kind) } == c"HWND" {
            kResultTrue
        } else {
            kResultFalse
        }
    }

    unsafe fn attached(&self, parent: *mut c_void, kind: FIDString) -> tresult {
        // SAFETY: as above.
        if parent.is_null() || unsafe { self.isPlatformTypeSupported(kind) } != kResultTrue {
            return kResultFalse;
        }
        log(&format!("attached at {:.2}", self.scale.get()));
        let (width, height) = self.scaled(self.size.get());
        let class = wide("STATIC");
        // SAFETY: a child of the host's window, of a class Windows has.
        let child = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                null(),
                WS_CHILD | WS_VISIBLE,
                0,
                0,
                width,
                height,
                parent,
                null_mut(),
                null_mut(),
                null(),
            )
        };
        if child.is_null() {
            return kResultFalse;
        }
        self.child.set(child);
        if std::env::var_os("MELOET_TEST_VST3_GROW").is_some() {
            GROWING.set(self);
            // SAFETY: a timer of the window just made.
            unsafe { SetTimer(child, GROW_TIMER, GROW_AFTER_MS, Some(grow)) };
        }
        kResultOk
    }

    unsafe fn removed(&self) -> tresult {
        let child = self.child.replace(null_mut());
        if !child.is_null() {
            // SAFETY: the window this view made.
            unsafe {
                KillTimer(child, GROW_TIMER);
                DestroyWindow(child);
            }
        }
        GROWING.set(null());
        log("removed");
        kResultOk
    }

    unsafe fn onWheel(&self, _distance: f32) -> tresult {
        kResultFalse
    }

    unsafe fn onKeyDown(&self, _key: char16, _code: int16, _modifiers: int16) -> tresult {
        kResultFalse
    }

    unsafe fn onKeyUp(&self, _key: char16, _code: int16, _modifiers: int16) -> tresult {
        kResultFalse
    }

    unsafe fn getSize(&self, size: *mut ViewRect) -> tresult {
        // SAFETY: the host's rectangle, or null.
        let Some(size) = (unsafe { size.as_mut() }) else {
            return kInvalidArgument;
        };
        let (width, height) = self.scaled(self.size.get());
        *size = ViewRect {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        kResultOk
    }

    unsafe fn onSize(&self, size: *mut ViewRect) -> tresult {
        // SAFETY: as above.
        let Some(size) = (unsafe { size.as_ref() }) else {
            return kInvalidArgument;
        };
        let (width, height) = (size.right - size.left, size.bottom - size.top);
        let scale = self.scale.get();
        let unscaled = |length: i32| (length as f32 / scale).round() as i32;
        self.size.set((unscaled(width), unscaled(height)));
        // SAFETY: the window this view made, if it is attached.
        unsafe { MoveWindow(self.child.get(), 0, 0, width, height, 1) };
        log(&format!("size {width}x{height}"));
        kResultOk
    }

    unsafe fn onFocus(&self, _state: TBool) -> tresult {
        kResultOk
    }

    unsafe fn setFrame(&self, frame: *mut IPlugFrame) -> tresult {
        // SAFETY: the host's frame, or null; a reference of its own is kept.
        *self.frame.borrow_mut() = unsafe { ComRef::from_raw(frame) }.map(|f| f.to_com_ptr());
        kResultOk
    }

    unsafe fn canResize(&self) -> tresult {
        kResultTrue
    }

    unsafe fn checkSizeConstraint(&self, rect: *mut ViewRect) -> tresult {
        // SAFETY: the host's rectangle, or null.
        let Some(rect) = (unsafe { rect.as_mut() }) else {
            return kInvalidArgument;
        };
        let (width, height) = self.scaled(SMALLEST);
        rect.right = rect.right.max(rect.left + width);
        rect.bottom = rect.bottom.max(rect.top + height);
        kResultTrue
    }
}

impl IPlugViewContentScaleSupportTrait for View {
    unsafe fn setContentScaleFactor(&self, factor: f32) -> tresult {
        log(&format!("scale {factor:.2}"));
        let before = self.scale.replace(factor);
        if !self.child.get().is_null() && before != factor {
            self.ask();
        }
        kResultTrue
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn InitDll() -> bool {
    log("InitDll");
    noise();
    fault("init");
    true
}

#[unsafe(no_mangle)]
pub extern "system" fn ExitDll() -> bool {
    log("ExitDll");
    true
}

#[unsafe(no_mangle)]
pub extern "system" fn GetPluginFactory() -> *mut IPluginFactory {
    ComWrapper::new(Factory)
        .to_com_ptr::<IPluginFactory>()
        .map_or(null_mut(), ComPtr::into_raw)
}
