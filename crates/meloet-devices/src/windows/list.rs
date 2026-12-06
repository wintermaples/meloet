//! Reading the endpoints, as the MMDevice API has them now.

use windows::Win32::{
    Media::Audio::{
        AUDCLNT_E_SERVICE_NOT_RUNNING, DEVICE_STATE, DEVICE_STATE_ACTIVE, DEVICE_STATE_DISABLED,
        DEVICE_STATE_UNPLUGGED, EDataFlow, IAudioClient, IMMDevice, IMMDeviceEnumerator, eCapture,
        eConsole, eRender,
    },
    System::Com::{CLSCTX_ALL, STGM_READ},
};

use meloet_os::com::TaskMem;

use super::com;
use crate::mmdevice::{self, EndpointFacts, Facts, State};

/// What one listing gives: the facts, and whether an endpoint had to be left out because it
/// could not be read (it may have been going away).
pub(crate) struct Listing {
    pub facts: Facts,
    pub left_out: bool,
}

/// `Err`: the list itself could not be had, or the audio service is not running.
pub(crate) fn read(enumerator: &IMMDeviceEnumerator) -> windows::core::Result<Listing> {
    let mut left_out = false;
    let outputs = endpoints(enumerator, eRender, &mut left_out)?;
    let inputs = endpoints(enumerator, eCapture, &mut left_out)?;
    Ok(Listing {
        facts: Facts {
            outputs,
            inputs,
            default_output: default_id(enumerator, eRender),
            default_input: default_id(enumerator, eCapture),
        },
        left_out,
    })
}

fn endpoints(
    enumerator: &IMMDeviceEnumerator,
    flow: EDataFlow,
    left_out: &mut bool,
) -> windows::core::Result<Vec<EndpointFacts>> {
    let states =
        DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0 | DEVICE_STATE_DISABLED.0);
    // SAFETY: plain COM calls on live interfaces; the collection is released at its drop.
    let all = unsafe { enumerator.EnumAudioEndpoints(flow, states) }?;
    // SAFETY: as above.
    let count = unsafe { all.GetCount() }?;
    let mut out = Vec::with_capacity(count as usize);
    for index in 0..count {
        // SAFETY: `index` is below the count the collection gave.
        let read = unsafe { all.Item(index) }.and_then(|device| endpoint(&device));
        match read {
            Ok(Some(facts)) => out.push(facts),
            Ok(None) => {}
            Err(e) if e.code() == AUDCLNT_E_SERVICE_NOT_RUNNING => return Err(e),
            Err(_) => *left_out = true,
        }
    }
    Ok(out)
}

/// `Ok(None)`: an endpoint whose adapter is gone.
fn endpoint(device: &IMMDevice) -> windows::core::Result<Option<EndpointFacts>> {
    // SAFETY: plain COM calls on a live device; the string is taken over and freed once.
    let id = com::take_string(unsafe { device.GetId() }?);
    let Some(id) = id else {
        return Ok(None);
    };
    // SAFETY: as above.
    let state = match unsafe { device.GetState() }? {
        DEVICE_STATE_ACTIVE => State::Active,
        DEVICE_STATE_UNPLUGGED => State::Unplugged,
        DEVICE_STATE_DISABLED => State::Disabled,
        _ => return Ok(None),
    };
    // SAFETY: as above; the store is released at its drop.
    let store = unsafe { device.OpenPropertyStore(STGM_READ) }?;
    // A failed read is not taken as "no stable id": that would change the id the settings keep.
    let stable_id = com::string(&store, mmdevice::STABLE_ID)?;
    let text = |key| com::string(&store, key).ok().flatten();
    let shared_channels = match state {
        State::Active => mix_channels(device)?,
        State::Unplugged | State::Disabled => None,
    };
    Ok(Some(EndpointFacts {
        id,
        stable_id,
        state,
        friendly_name: text(mmdevice::FRIENDLY_NAME),
        description: text(mmdevice::DEVICE_DESC),
        interface_name: text(mmdevice::INTERFACE_FRIENDLY_NAME),
        enumerator: text(mmdevice::ENUMERATOR_NAME),
        form_factor: com::number(&store, mmdevice::FORM_FACTOR),
        channels: shared_channels.or_else(|| com::format_channels(&store, mmdevice::DEVICE_FORMAT)),
    }))
}

/// The channels a shared-mode stream of this endpoint has. Only the
/// audio service not running is an error; anything else leaves it to the stored format.
fn mix_channels(device: &IMMDevice) -> windows::core::Result<Option<u16>> {
    // SAFETY: activating an audio client opens no stream; the client is released at its drop.
    let format = unsafe {
        device
            .Activate::<IAudioClient>(CLSCTX_ALL, None)
            .and_then(|client| client.GetMixFormat())
    };
    match format {
        // SAFETY: the mix format is a WAVEFORMATEX of CoTaskMemAlloc that is ours to free.
        Ok(format) => Ok(unsafe { TaskMem::take(format) }
            .map(|f| f.read().nChannels)
            .filter(|c| *c > 0)),
        Err(e) if e.code() == AUDCLNT_E_SERVICE_NOT_RUNNING => Err(e),
        Err(_) => Ok(None),
    }
}

/// `GetId` of the default endpoint of the console role; none is not an error (`E_NOTFOUND`).
fn default_id(enumerator: &IMMDeviceEnumerator, flow: EDataFlow) -> Option<String> {
    // SAFETY: plain COM calls on live interfaces; the string is taken over and freed once.
    unsafe {
        let device = enumerator.GetDefaultAudioEndpoint(flow, eConsole).ok()?;
        com::take_string(device.GetId().ok()?)
    }
}
