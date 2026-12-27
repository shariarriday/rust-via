//! The computer's volume and microphone, as the taskbar's settings show them.

use std::ffi::c_void;
use std::ptr;

use anyhow::{Context, Result};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, DEVICE_STATE_ACTIVE, EDataFlow, IAudioSessionManager2, IMMDevice,
    IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, CoCreateInstance, CoIncrementMTAUsage, CoTaskMemFree, STGM_READ,
};
use windows::core::{BOOL, GUID, HRESULT, HSTRING, IUnknown, Interface, PCWSTR};

use crate::actions::{Turn, Volume};
use crate::platform::{Loudness, Microphone, SoundOutput};

fn devices() -> Result<IMMDeviceEnumerator> {
    // SAFETY: plain COM calls. The apartment is never let go of, so no object
    // made in it can outlive it.
    unsafe {
        CoIncrementMTAUsage()?;
        Ok(CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?)
    }
}

fn volume_of(flow: EDataFlow) -> Result<IAudioEndpointVolume> {
    // SAFETY: plain COM calls.
    unsafe {
        let device = devices()?.GetDefaultAudioEndpoint(flow, eConsole)?;
        Ok(device.Activate(CLSCTX_ALL, None)?)
    }
}

pub fn set_volume(volume: Volume) -> Result<()> {
    let output = volume_of(eRender).context("there is no sound output")?;
    // SAFETY: plain COM calls; the context may be null.
    unsafe {
        let level = match volume {
            Volume::Mute(turn) => return mute(&output, turn),
            Volume::To(percent) => f32::from(percent) / 100.0,
            Volume::By(percent) => {
                output.GetMasterVolumeLevelScalar()? + f32::from(percent) / 100.0
            }
        };
        output.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), ptr::null())?;
        // Louder has to be heard.
        if volume != Volume::To(0) {
            output.SetMute(false, ptr::null())?;
        }
    }
    Ok(())
}

/// How loud the computer is now.
pub fn loudness() -> Result<Loudness> {
    let output = volume_of(eRender).context("there is no sound output")?;
    // SAFETY: plain COM calls.
    unsafe {
        Ok(Loudness {
            percent: (output.GetMasterVolumeLevelScalar()? * 100.0).round() as u8,
            muted: output.GetMute()?.as_bool(),
        })
    }
}

/// Tells how loud the computer is.
pub struct VolumeWatcher;

impl VolumeWatcher {
    pub fn open() -> Result<Self> {
        Ok(Self)
    }

    pub fn read(&mut self) -> Result<Loudness> {
        loudness()
    }
}

/// The devices that can play sound.
pub fn sound_outputs() -> Result<Vec<SoundOutput>> {
    // SAFETY: plain COM calls.
    unsafe {
        let devices = devices()?;
        let current = devices.GetDefaultAudioEndpoint(eRender, eConsole);
        let current = current.and_then(|device| id_of(&device)).ok();
        let all = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let output = |i| {
            let device = all.Item(i)?;
            let about = device.OpenPropertyStore(STGM_READ)?;
            let id = id_of(&device)?;
            Ok(SoundOutput {
                current: current.as_ref() == Some(&id),
                name: about.GetValue(&PKEY_Device_FriendlyName)?.to_string(),
                id,
            })
        };
        (0..all.GetCount()?).map(output).collect()
    }
}

fn id_of(device: &IMMDevice) -> windows::core::Result<String> {
    // SAFETY: Windows hands over a string that ends with a zero, to be freed.
    unsafe {
        let id = device.GetId()?;
        let text = id.to_string().unwrap_or_default();
        CoTaskMemFree(Some(id.as_ptr().cast()));
        Ok(text)
    }
}

/// Windows lets its own settings choose the device, but documents no way for
/// programs. The interface behind it has not changed since Windows 7, and every
/// tool that switches devices uses it.
const POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const POLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

/// The part of its method table that is needed.
#[repr(C)]
struct PolicyConfig {
    /// IUnknown's three, and ten about formats and properties.
    others: [usize; 13],
    set_default: unsafe extern "system" fn(*mut c_void, PCWSTR, i32) -> HRESULT,
}

/// Calls keep the device that was chosen for them.
pub fn use_sound_output(output: &SoundOutput) -> Result<()> {
    let id = HSTRING::from(&output.id);
    // SAFETY: COM checks that the object offers this interface, whose method table
    // begins as described above. `policy` keeps the object alive meanwhile, and the
    // reference that `query` adds is taken over by `IUnknown`, which lets go of it.
    unsafe {
        CoIncrementMTAUsage()?;
        let policy: IUnknown = CoCreateInstance(&POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)?;
        let mut found = ptr::null_mut();
        policy.query(&POLICY_CONFIG, &mut found).ok()?;
        let found = IUnknown::from_raw(found);
        let table = *found.as_raw().cast::<*const PolicyConfig>();
        for role in [eConsole, eMultimedia] {
            ((*table).set_default)(found.as_raw(), PCWSTR(id.as_ptr()), role.0).ok()?;
        }
    }
    Ok(())
}

/// Switched off, the microphone is muted.
pub fn turn_microphone(turn: Turn) -> Result<()> {
    let microphone = volume_of(eCapture).context("there is no microphone")?;
    mute(&microphone, turn.other_way())
}

fn mute(endpoint: &IAudioEndpointVolume, turn: Turn) -> Result<()> {
    // SAFETY: plain COM calls; the context may be null.
    unsafe {
        let muted: BOOL = endpoint.GetMute()?;
        endpoint.SetMute(turn.after(muted.as_bool()), ptr::null())?;
    }
    Ok(())
}

/// Whether a program records from any microphone, and whether the usual one is muted.
pub fn microphone() -> Result<Microphone> {
    // SAFETY: plain COM calls.
    unsafe {
        let all = devices()?.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        let mut used = false;
        for i in 0..all.GetCount()? {
            // One that goes away meanwhile is not in use.
            used |= all
                .Item(i)
                .and_then(|device| recording(&device))
                .unwrap_or(false);
        }
        let muted = volume_of(eCapture).and_then(|volume| Ok(volume.GetMute()?.as_bool()));
        Ok(Microphone {
            used,
            muted: muted.unwrap_or(false),
        })
    }
}

fn recording(device: &IMMDevice) -> windows::core::Result<bool> {
    // SAFETY: plain COM calls.
    unsafe {
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        for i in 0..sessions.GetCount()? {
            if sessions.GetSession(i)?.GetState()? == AudioSessionStateActive {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
