//! The computer's volume, that of single programs and the microphone, as the taskbar's
//! settings show them.

use std::collections::HashMap;
use std::ffi::c_void;
use std::{mem, ptr};

use anyhow::{Context, Result, ensure};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, AudioSessionStateExpired, DEVICE_STATE_ACTIVE, EDataFlow,
    IAudioSessionControl, IAudioSessionControl2, IAudioSessionManager2, IMMDevice,
    IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eCapture, eCommunications,
    eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, CoCreateInstance, CoIncrementMTAUsage, CoTaskMemFree, STGM_READ,
};
use windows::core::{BOOL, GUID, HRESULT, HSTRING, IUnknown, Interface, PCWSTR};
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};

use crate::actions::{Turn, Volume};
use crate::platform::{Loudness, Microphone, SoundOutput, program_behind};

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
            percent: (output.GetMasterVolumeLevelScalar()? * 100.0).round() as u16,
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

/// Something a program plays, or has played and may go on with.
pub struct Stream {
    volume: ISimpleAudioVolume,
    pub programs: Vec<String>,
    pub now: Loudness,
}

impl Stream {
    pub fn set(&self, to: Loudness) -> Result<()> {
        // SAFETY: plain COM calls; the context may be null.
        unsafe {
            let level = f32::from(to.percent) / 100.0;
            self.volume.SetMasterVolume(level, ptr::null())?;
            self.volume.SetMute(to.muted, ptr::null())?;
        }
        Ok(())
    }
}

/// What programs play, on whatever device.
pub fn streams() -> Result<Vec<Stream>> {
    let processes = processes();
    let mut found = Vec::new();
    // SAFETY: plain COM calls.
    unsafe {
        let all = devices()?.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for i in 0..all.GetCount()? {
            // One that goes away meanwhile plays nothing.
            let sessions = all.Item(i).and_then(|device| sessions(&device));
            let sessions = sessions.unwrap_or_default();
            found.extend(sessions.iter().filter_map(|s| stream(s, &processes).ok()));
        }
    }
    Ok(found)
}

fn stream(
    session: &IAudioSessionControl,
    processes: &HashMap<u32, (u32, String)>,
) -> windows::core::Result<Stream> {
    // SAFETY: plain COM calls.
    unsafe {
        let process = session.cast::<IAudioSessionControl2>()?.GetProcessId()?;
        let program = program_behind(process, |process| processes.get(&process).cloned());
        let volume: ISimpleAudioVolume = session.cast()?;
        Ok(Stream {
            programs: program.into_iter().collect(),
            now: Loudness {
                percent: (volume.GetMasterVolume()? * 100.0).round() as u16,
                muted: volume.GetMute()?.as_bool(),
            },
            volume,
        })
    }
}

/// The parent of each process, and the file name of its program.
fn processes() -> HashMap<u32, (u32, String)> {
    let mut found = HashMap::new();
    // SAFETY: plain Win32 calls; the structure knows its size, and the handle is closed.
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if all == INVALID_HANDLE_VALUE {
            return found;
        }
        let mut process: PROCESSENTRY32W = mem::zeroed();
        process.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(all, &mut process);
        while more != 0 {
            let name = String::from_utf16_lossy(&process.szExeFile);
            let name = name.split('\0').next().unwrap_or_default().to_owned();
            found.insert(process.th32ProcessID, (process.th32ParentProcessID, name));
            more = Process32NextW(all, &mut process);
        }
        CloseHandle(all);
    }
    found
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

/// The microphones programs use, by their ids. The user can choose another one for calls.
pub fn usual_microphones() -> Result<Vec<String>> {
    let devices = devices()?;
    let mut ids = Vec::new();
    for role in [eConsole, eCommunications] {
        // SAFETY: a plain COM call.
        match unsafe { devices.GetDefaultAudioEndpoint(eCapture, role) } {
            Err(error) if error.code() == NOT_FOUND => {}
            microphone => ids.push(id_of(&microphone?)?),
        }
    }
    ids.dedup();
    Ok(ids)
}

/// `ERROR_NOT_FOUND`, for a device that Windows does not know, or not any more.
const NOT_FOUND: HRESULT = HRESULT::from_win32(1168);

/// A microphone by its id, unless it is gone or unplugged.
fn microphone_called(id: &str) -> Result<Option<IAudioEndpointVolume>> {
    // SAFETY: plain COM calls.
    unsafe {
        let device = match devices()?.GetDevice(&HSTRING::from(id)) {
            Err(error) if error.code() == NOT_FOUND => return Ok(None),
            device => device?,
        };
        if device.GetState()? != DEVICE_STATE_ACTIVE {
            return Ok(None);
        }
        Ok(Some(device.Activate(CLSCTX_ALL, None)?))
    }
}

pub fn is_muted(microphone: &str) -> Result<bool> {
    let microphone = microphone_called(microphone)?.context("the microphone is gone")?;
    // SAFETY: a plain COM call.
    Ok(unsafe { microphone.GetMute() }?.as_bool())
}

/// Tells whether it is there.
pub fn mute_microphone(microphone: &str, muted: bool) -> Result<bool> {
    let Some(microphone) = microphone_called(microphone)? else {
        return Ok(false);
    };
    // SAFETY: a plain COM call; the context may be null.
    unsafe { microphone.SetMute(muted, ptr::null()) }?;
    Ok(true)
}

/// Whether nobody can be heard. It is not enough that one of them is muted.
fn all_muted(microphones: &[String]) -> Result<bool> {
    let muted: Vec<bool> = microphones
        .iter()
        .map(|id| is_muted(id))
        .collect::<Result<_>>()?;
    Ok(!muted.is_empty() && !muted.contains(&false))
}

/// Switched off, the microphone is muted.
pub fn turn_microphone(turn: Turn) -> Result<()> {
    let microphones = usual_microphones()?;
    ensure!(!microphones.is_empty(), "there is no microphone");
    let muted = turn.other_way().after(all_muted(&microphones)?);
    for microphone in &microphones {
        mute_microphone(microphone, muted)?;
    }
    Ok(())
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
        let muted = usual_microphones().and_then(|usual| all_muted(&usual));
        Ok(Microphone {
            used,
            muted: muted.unwrap_or(false),
        })
    }
}

fn recording(device: &IMMDevice) -> windows::core::Result<bool> {
    for session in sessions(device)? {
        // SAFETY: a plain COM call.
        if unsafe { session.GetState()? } == AudioSessionStateActive {
            return Ok(true);
        }
    }
    Ok(false)
}

/// What programs play or record on a device. Those whose program is gone are left out.
fn sessions(device: &IMMDevice) -> windows::core::Result<Vec<IAudioSessionControl>> {
    // SAFETY: plain COM calls.
    unsafe {
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        let mut found = Vec::new();
        for i in 0..sessions.GetCount()? {
            let session = sessions.GetSession(i)?;
            if session.GetState()? != AudioSessionStateExpired {
                found.push(session);
            }
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "asks the sound devices, and changes nothing; run it by hand with --ignored"]
    fn reads_the_sound_of_this_computer() {
        let outputs = sound_outputs().unwrap();
        for (n, output) in outputs.iter().enumerate() {
            println!("output {n}, in use: {}", output.current);
            assert!(!output.id.is_empty() && !output.name.is_empty());
        }
        if !outputs.is_empty() {
            let now = loudness().unwrap();
            println!(
                "{now:?}, and {} programs with sound",
                streams().unwrap().len()
            );
            assert!(now.percent <= 100);
        }
        for id in usual_microphones().unwrap() {
            println!("a microphone, muted: {}", is_muted(&id).unwrap());
        }
        println!("{:?}", microphone().unwrap());
    }
}
