//! Module 6: volume mixer over WASAPI (IAudioEndpointVolume for the device,
//! ISimpleAudioVolume per app session). Read on demand; nothing polls.

use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    AudioSessionStateExpired, DEVICE_STATE_ACTIVE, IAudioSessionControl, IAudioSessionControl2,
    IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
    eCapture, eCommunications, eConsole, eRender,
};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    STGM_READ,
};
use windows::core::{GUID, Interface};

use keywright_input_win::winutil;

#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    /// Stable id for this session while it lives.
    pub id: String,
    pub name: String,
    pub volume: f32,
    pub muted: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mixer {
    pub device: String,
    pub volume: f32,
    pub muted: bool,
    pub sessions: Vec<Session>,
}

/// Makes sure COM is up on this thread (GPUI's thread already has it).
pub fn init_com() {
    // SAFETY: may return S_FALSE or RPC_E_CHANGED_MODE; both are fine.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

fn device() -> windows::core::Result<IMMDevice> {
    // SAFETY: COM call on an initialised thread.
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        e.GetDefaultAudioEndpoint(eRender, eConsole)
    }
}

fn endpoint() -> windows::core::Result<IAudioEndpointVolume> {
    // SAFETY: COM call.
    unsafe { device()?.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }
}

fn device_name(d: &IMMDevice) -> String {
    // SAFETY: property store read; the string is freed with CoTaskMemFree.
    unsafe {
        let Ok(store) = d.OpenPropertyStore(STGM_READ) else {
            return String::new();
        };
        let key = windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
        let Ok(v) = store.GetValue(&key) else {
            return String::new();
        };
        match PropVariantToStringAlloc(&v) {
            Ok(p) => {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as *const _));
                s
            }
            Err(_) => String::new(),
        }
    }
}

type Found = Vec<(IAudioSessionControl2, ISimpleAudioVolume)>;

fn sessions() -> windows::core::Result<Found> {
    sessions_of(&device()?)
}

/// The sessions of every output, not only the default one: that one often
/// changes when a headset comes or goes with a call.
fn all_sessions() -> Found {
    // SAFETY: COM calls; interfaces are reference counted.
    unsafe {
        let Ok(e): windows::core::Result<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return Vec::new();
        };
        let Ok(list) = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
            return Vec::new();
        };
        (0..list.GetCount().unwrap_or(0))
            .filter_map(|i| sessions_of(&list.Item(i).ok()?).ok())
            .flatten()
            .collect()
    }
}

fn sessions_of(d: &IMMDevice) -> windows::core::Result<Found> {
    // SAFETY: COM calls; interfaces are reference counted.
    unsafe {
        let m: IAudioSessionManager2 = d.Activate(CLSCTX_ALL, None)?;
        let list = m.GetSessionEnumerator()?;
        let n = list.GetCount()?;
        let mut out = Vec::new();
        for i in 0..n {
            let Ok(c): windows::core::Result<IAudioSessionControl> = list.GetSession(i) else {
                continue;
            };
            if c.GetState().is_ok_and(|s| s == AudioSessionStateExpired) {
                continue;
            }
            let (Ok(c2), Ok(v)) = (
                c.cast::<IAudioSessionControl2>(),
                c.cast::<ISimpleAudioVolume>(),
            ) else {
                continue;
            };
            out.push((c2, v));
        }
        Ok(out)
    }
}

fn session_id(c: &IAudioSessionControl2) -> String {
    // SAFETY: string freed with CoTaskMemFree.
    unsafe {
        match c.GetSessionInstanceIdentifier() {
            Ok(p) => {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as *const _));
                s
            }
            Err(_) => String::new(),
        }
    }
}

fn session_name(c: &IAudioSessionControl2, system_label: &str) -> String {
    // SAFETY: COM calls; string freed with CoTaskMemFree.
    unsafe {
        if c.IsSystemSoundsSession().0 == 0 {
            return system_label.to_string();
        }
        if let Ok(p) = c.GetDisplayName() {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as *const _));
            if !s.is_empty() && !s.starts_with('@') {
                return s;
            }
        }
        let pid = c.GetProcessId().unwrap_or(0);
        let exe = winutil::exe_of_pid(pid).unwrap_or_else(|| format!("pid {pid}"));
        let stem = exe.strip_suffix(".exe").unwrap_or(&exe);
        let mut chars = stem.chars();
        match chars.next() {
            Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
            None => exe,
        }
    }
}

/// Current state of the default output device and its sessions.
pub fn read(system_label: &str) -> Result<Mixer, String> {
    let d = device().map_err(|e| e.to_string())?;
    let ep = endpoint().map_err(|e| e.to_string())?;
    // SAFETY: COM calls.
    let (volume, muted) = unsafe {
        (
            ep.GetMasterVolumeLevelScalar().unwrap_or(0.0),
            ep.GetMute().map(|b| b.as_bool()).unwrap_or(false),
        )
    };
    let mut list: Vec<Session> = sessions()
        .unwrap_or_default()
        .into_iter()
        .map(|(c, v)| {
            // SAFETY: COM calls.
            let (vol, mute) = unsafe {
                (
                    v.GetMasterVolume().unwrap_or(0.0),
                    v.GetMute().map(|b| b.as_bool()).unwrap_or(false),
                )
            };
            Session {
                id: session_id(&c),
                name: session_name(&c, system_label),
                volume: vol,
                muted: mute,
            }
        })
        .collect();
    list.sort_by_key(|a| a.name.to_lowercase());
    // One row per app: Chrome-like apps open several sessions.
    list.dedup_by(|a, b| a.name == b.name);
    Ok(Mixer {
        device: device_name(&d),
        volume,
        muted,
        sessions: list,
    })
}

pub fn set_master(volume: f32) {
    if let Ok(ep) = endpoint() {
        // SAFETY: COM call; null event context.
        unsafe {
            let _ = ep.SetMasterVolumeLevelScalar(volume.clamp(0.0, 1.0), std::ptr::null::<GUID>());
        }
    }
}

pub fn master() -> (f32, bool) {
    match endpoint() {
        // SAFETY: COM calls.
        Ok(ep) => unsafe {
            (
                ep.GetMasterVolumeLevelScalar().unwrap_or(0.0),
                ep.GetMute().map(|b| b.as_bool()).unwrap_or(false),
            )
        },
        Err(_) => (0.0, false),
    }
}

pub fn set_master_mute(mute: bool) {
    if let Ok(ep) = endpoint() {
        // SAFETY: COM call.
        unsafe {
            let _ = ep.SetMute(mute, std::ptr::null::<GUID>());
        }
    }
}

/// Changes every session with this name (see the dedup in [`read`]).
pub fn set_session(name: &str, system_label: &str, volume: Option<f32>, mute: Option<bool>) {
    for (c, v) in sessions().unwrap_or_default() {
        if session_name(&c, system_label) != name {
            continue;
        }
        // SAFETY: COM calls.
        unsafe {
            if let Some(vol) = volume {
                let _ = v.SetMasterVolume(vol.clamp(0.0, 1.0), std::ptr::null::<GUID>());
            }
            if let Some(m) = mute {
                let _ = v.SetMute(m, std::ptr::null::<GUID>());
            }
        }
    }
}

/// An output device.
#[derive(Clone, Debug)]
pub struct Output {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// Active output devices (speakers, headphones, HDMI...).
pub fn outputs() -> Vec<Output> {
    devices(eRender)
}

/// Active input devices (microphones).
pub fn inputs() -> Vec<Output> {
    devices(eCapture)
}

fn devices(flow: windows::Win32::Media::Audio::EDataFlow) -> Vec<Output> {
    // SAFETY: COM calls; strings freed with CoTaskMemFree.
    unsafe {
        let Ok(e): windows::core::Result<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return Vec::new();
        };
        let default_id = e
            .GetDefaultAudioEndpoint(flow, eConsole)
            .ok()
            .and_then(|d| d.GetId().ok())
            .map(|p| {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as *const _));
                s
            })
            .unwrap_or_default();
        let Ok(list) = e.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else {
            return Vec::new();
        };
        let n = list.GetCount().unwrap_or(0);
        let mut out = Vec::new();
        for i in 0..n {
            let Ok(d) = list.Item(i) else { continue };
            let Ok(p) = d.GetId() else { continue };
            let id = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as *const _));
            out.push(Output {
                is_default: id == default_id,
                name: device_name(&d),
                id,
            });
        }
        out
    }
}

/// Makes a device (output or microphone) the default for every role.
///
/// Windows has no documented call for this. Like other volume tools, this
/// uses the `IPolicyConfig` interface that the Sound control panel itself
/// uses (DECISIONS.md D-026: undocumented, may change with a Windows update;
/// on failure nothing happens and the user is told).
pub fn set_default_output(id: &str) -> Result<(), String> {
    use std::ffi::c_void;
    use windows::core::{HRESULT, IUnknown, PCWSTR};
    const CLSID_POLICY_CONFIG_CLIENT: GUID =
        GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const IID_POLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    type SetDefault = unsafe extern "system" fn(*mut c_void, PCWSTR, i32) -> HRESULT;
    type Release = unsafe extern "system" fn(*mut c_void) -> u32;
    let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: the object is created and queried through COM; the method is
    // called through its vtable slot (13: after IUnknown's 3 and 10 others)
    // with the documented-by-use signature, then released.
    unsafe {
        let unk: IUnknown = CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)
            .map_err(|e| e.to_string())?;
        let mut ptr: *mut c_void = std::ptr::null_mut();
        unk.query(&IID_POLICY_CONFIG, &mut ptr)
            .ok()
            .map_err(|e| e.to_string())?;
        if ptr.is_null() {
            return Err("not available on this Windows version".into());
        }
        let vtbl = *(ptr as *const *const usize);
        let set: SetDefault = std::mem::transmute(*vtbl.add(13));
        let release: Release = std::mem::transmute(*vtbl.add(2));
        let mut result = Ok(());
        for role in [0, 1, 2] {
            // eConsole, eMultimedia, eCommunications
            let hr = set(ptr, PCWSTR(wide.as_ptr()), role);
            if hr.is_err() {
                result = Err(hr.message());
            }
        }
        release(ptr);
        result
    }
}

/// Switches to the next active output device. Returns its name.
pub fn next_output() -> Result<String, String> {
    next_of(outputs(), "only one output device")
}

/// Switches to the next active microphone. Returns its name.
pub fn next_input() -> Result<String, String> {
    next_of(inputs(), "only one microphone")
}

fn next_of(list: Vec<Output>, alone: &str) -> Result<String, String> {
    if list.len() < 2 {
        return Err(alone.into());
    }
    let i = list.iter().position(|o| o.is_default).unwrap_or(0);
    let next = &list[(i + 1) % list.len()];
    set_default_output(&next.id)?;
    Ok(next.name.clone())
}

fn mic() -> windows::core::Result<IAudioEndpointVolume> {
    // SAFETY: COM calls.
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let d = e.GetDefaultAudioEndpoint(eCapture, eCommunications)?;
        d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
    }
}

/// Toggles the default microphone. Returns the new muted state.
pub fn toggle_mic() -> Result<bool, String> {
    let ep = mic().map_err(|_| "no microphone found".to_string())?;
    // SAFETY: COM calls.
    unsafe {
        let muted = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        ep.SetMute(!muted, std::ptr::null::<GUID>())
            .map_err(|e| e.to_string())?;
        Ok(!muted)
    }
}

pub fn mic_muted() -> Option<bool> {
    let ep = mic().ok()?;
    // SAFETY: COM call.
    unsafe { ep.GetMute().ok().map(|b| b.as_bool()) }
}

fn session_exe(c: &IAudioSessionControl2) -> Option<String> {
    // SAFETY: COM call.
    let pid = unsafe { c.GetProcessId() }.ok()?;
    if pid == 0 {
        return None; // system sounds
    }
    winutil::exe_of_pid(pid)
}

/// Volume and mute of one program's sounds (every session of that exe, so a
/// browser's separate audio process counts). `delta` changes the volume,
/// `toggle_mute` flips the mute. Returns the new (volume, muted), or None
/// when the program is not playing or has no audio session.
pub fn app_volume(exe: &str, delta: f32, toggle_mute: bool) -> Option<(f32, bool)> {
    let mine: Vec<_> = sessions()
        .unwrap_or_default()
        .into_iter()
        .filter(|(c, _)| session_exe(c).as_deref() == Some(exe))
        .collect();
    let (_, first) = mine.first()?;
    // SAFETY: COM calls.
    unsafe {
        let vol = first.GetMasterVolume().unwrap_or(1.0);
        let muted = first.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        let new_vol = (vol + delta).clamp(0.0, 1.0);
        let new_mute = if toggle_mute {
            !muted
        } else {
            muted && delta <= 0.0
        };
        for (_, v) in &mine {
            let _ = v.SetMasterVolume(new_vol, std::ptr::null::<GUID>());
            let _ = v.SetMute(new_mute, std::ptr::null::<GUID>());
        }
        Some((new_vol, new_mute))
    }
}

/// Mutes every program except `exe`. Returns the session ids it muted, so
/// [`unmute_sessions`] can undo exactly that.
pub fn solo(exe: &str) -> Vec<String> {
    let mut muted = Vec::new();
    for (c, v) in sessions().unwrap_or_default() {
        if session_exe(&c).as_deref() == Some(exe) {
            continue;
        }
        // SAFETY: COM calls.
        unsafe {
            if v.GetMute().is_ok_and(|m| !m.as_bool())
                && v.SetMute(true, std::ptr::null::<GUID>()).is_ok()
            {
                muted.push(session_id(&c));
            }
        }
    }
    muted
}

/// Unmutes the sessions [`solo`] muted (those still alive).
pub fn unmute_sessions(ids: &[String]) {
    for (c, v) in all_sessions() {
        if ids.contains(&session_id(&c)) {
            // SAFETY: COM call.
            unsafe {
                let _ = v.SetMute(false, std::ptr::null::<GUID>());
            }
        }
    }
}

/// Programs using a microphone right now (an open, running capture
/// stream on any active input device), by exe name. Reads session state
/// only; no audio is touched.
pub fn capturing_apps() -> Vec<String> {
    use windows::Win32::Media::Audio::AudioSessionStateActive;
    let me = std::process::id();
    let mut out = Vec::new();
    // SAFETY: COM calls on an initialised thread; interfaces are reference
    // counted and dropped at the end of each iteration.
    unsafe {
        let Ok(e): windows::core::Result<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return out;
        };
        let Ok(devs) = e.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE) else {
            return out;
        };
        for i in 0..devs.GetCount().unwrap_or(0) {
            let Ok(d) = devs.Item(i) else { continue };
            let Ok(m): windows::core::Result<IAudioSessionManager2> = d.Activate(CLSCTX_ALL, None)
            else {
                continue;
            };
            let Ok(list) = m.GetSessionEnumerator() else {
                continue;
            };
            for j in 0..list.GetCount().unwrap_or(0) {
                let Ok(c) = list.GetSession(j) else { continue };
                if !c.GetState().is_ok_and(|s| s == AudioSessionStateActive) {
                    continue;
                }
                let Ok(c2) = c.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let pid = c2.GetProcessId().unwrap_or(0);
                if pid == 0 || pid == me {
                    continue;
                }
                if let Some(exe) = winutil::exe_of_pid(pid)
                    && !out.contains(&exe)
                {
                    out.push(exe);
                }
            }
        }
    }
    out
}

/// A session [`duck`] lowered: its id, the volume it had and the one it got.
#[derive(Debug, Clone)]
pub struct Ducked {
    id: String,
    before: f32,
    after: f32,
}

/// Lowers every playing program except `except` to `level` (0–1) of its
/// volume, skipping sessions already in `done`. Returns the new ones.
pub fn duck(except: &[String], level: f32, done: &[Ducked]) -> Vec<Ducked> {
    let mut out = Vec::new();
    for (c, v) in sessions().unwrap_or_default() {
        let Some(exe) = session_exe(&c) else {
            continue; // system sounds stay as they are
        };
        if except.contains(&exe) {
            continue;
        }
        let id = session_id(&c);
        if done.iter().any(|d| d.id == id) {
            continue;
        }
        // SAFETY: COM calls.
        unsafe {
            let before = v.GetMasterVolume().unwrap_or(1.0);
            let after = (before * level).clamp(0.0, 1.0);
            if v.SetMasterVolume(after, std::ptr::null::<GUID>()).is_ok() {
                out.push(Ducked { id, before, after });
            }
        }
    }
    out
}

/// Gives back the volume [`duck`] took, unless the user changed it since.
pub fn unduck(list: &[Ducked]) {
    for (c, v) in all_sessions() {
        let id = session_id(&c);
        let Some(d) = list.iter().find(|d| d.id == id) else {
            continue;
        };
        // SAFETY: COM calls.
        unsafe {
            let now = v.GetMasterVolume().unwrap_or(d.after);
            if (now - d.after).abs() < 0.02 {
                let _ = v.SetMasterVolume(d.before, std::ptr::null::<GUID>());
            }
        }
    }
}
