//! Power plans and the battery, through documented APIs that need no
//! administrator rights: powrprof (PowerEnumerate, PowerSetActiveScheme)
//! and the battery driver's IOCTL_BATTERY_QUERY_INFORMATION.

use keywright_core::sys::{Battery, PowerPlan};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, GUID_DEVCLASS_BATTERY, SP_DEVICE_INTERFACE_DATA,
    SP_DEVICE_INTERFACE_DETAIL_DATA_W, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces,
    SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
};
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HLOCAL, LocalFree};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Power::{
    ACCESS_SCHEME, BATTERY_INFORMATION, BATTERY_QUERY_INFORMATION, BatteryInformation,
    GetSystemPowerStatus, IOCTL_BATTERY_QUERY_INFORMATION, IOCTL_BATTERY_QUERY_TAG, PowerEnumerate,
    PowerGetActiveScheme, PowerReadFriendlyName, PowerSetActiveScheme, SYSTEM_POWER_STATUS,
};
use windows::core::{GUID, PCWSTR};

fn guid_text(g: &GUID) -> String {
    format!("{g:?}").to_lowercase()
}

fn active_scheme() -> Option<GUID> {
    let mut p: *mut GUID = std::ptr::null_mut();
    // SAFETY: Windows allocates the GUID; it is copied, then freed with
    // LocalFree as documented.
    unsafe {
        if PowerGetActiveScheme(None, &mut p) != ERROR_SUCCESS || p.is_null() {
            return None;
        }
        let g = *p;
        let _ = LocalFree(Some(HLOCAL(p.cast())));
        Some(g)
    }
}

fn plan_name(g: &GUID) -> String {
    let mut buf = [0u16; 256];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: buffer and its byte size match.
    let r = unsafe {
        PowerReadFriendlyName(
            None,
            Some(g),
            None,
            None,
            Some(buf.as_mut_ptr().cast()),
            &mut size,
        )
    };
    if r != ERROR_SUCCESS {
        return guid_text(g);
    }
    let n = (size as usize / 2).min(buf.len());
    String::from_utf16_lossy(&buf[..n])
        .trim_end_matches('\0')
        .to_string()
}

fn scheme_guids() -> Vec<GUID> {
    let mut out = Vec::new();
    for i in 0..32 {
        let mut g = GUID::zeroed();
        let mut size = std::mem::size_of::<GUID>() as u32;
        // SAFETY: the buffer is one GUID and its size is passed.
        let r = unsafe {
            PowerEnumerate(
                None,
                None,
                None,
                ACCESS_SCHEME,
                i,
                Some((&mut g as *mut GUID).cast()),
                &mut size,
            )
        };
        if r != ERROR_SUCCESS {
            break;
        }
        out.push(g);
    }
    out
}

/// The power plans Windows offers this user. Many laptops with Modern
/// Standby show only "Balanced"; their power *mode* slider has no
/// documented API, so it is not offered.
pub fn plans() -> Vec<PowerPlan> {
    let active = active_scheme();
    scheme_guids()
        .into_iter()
        .map(|g| PowerPlan {
            id: guid_text(&g),
            name: plan_name(&g),
            active: Some(g) == active,
        })
        .collect()
}

/// Switches to the plan with this id (from [`plans`]).
pub fn set_plan(id: &str) -> Result<(), String> {
    let g = scheme_guids()
        .into_iter()
        .find(|g| guid_text(g) == id)
        .ok_or_else(|| "power plan not found".to_string())?;
    // SAFETY: a GUID that Windows just listed.
    let r = unsafe { PowerSetActiveScheme(None, Some(&g)) };
    if r == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!("Windows refused the power plan (error {})", r.0))
    }
}

/// Charge, power source and, when the driver reports it, wear and cycles.
/// None on a PC without a battery.
pub fn battery() -> Option<Battery> {
    let mut st = SYSTEM_POWER_STATUS::default();
    // SAFETY: valid out pointer.
    unsafe { GetSystemPowerStatus(&mut st) }.ok()?;
    // 128 = no system battery, 255 = unknown status.
    if st.BatteryFlag == 128 || st.BatteryFlag == 255 {
        return None;
    }
    let mut b = Battery {
        percent: st.BatteryLifePercent.min(100),
        on_ac: st.ACLineStatus == 1,
        ..Default::default()
    };
    if let Some(info) = battery_information() {
        b.design_mwh = info.DesignedCapacity;
        b.full_mwh = info.FullChargedCapacity;
        b.cycles = info.CycleCount;
    }
    Some(b)
}

/// BATTERY_INFORMATION of the first battery, the way Microsoft's battery
/// sample reads it.
fn battery_information() -> Option<BATTERY_INFORMATION> {
    // SAFETY: SetupAPI enumeration with sizes Windows reports; the device
    // list and the file handle are released before returning.
    unsafe {
        let set = SetupDiGetClassDevsW(
            Some(&GUID_DEVCLASS_BATTERY),
            PCWSTR::null(),
            None,
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        )
        .ok()?;
        let mut iface = SP_DEVICE_INTERFACE_DATA {
            cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
            ..Default::default()
        };
        let path = if SetupDiEnumDeviceInterfaces(set, None, &GUID_DEVCLASS_BATTERY, 0, &mut iface)
            .is_ok()
        {
            let mut need = 0u32;
            let _ = SetupDiGetDeviceInterfaceDetailW(set, &iface, None, 0, Some(&mut need), None);
            // u64 words keep the buffer aligned for the struct.
            let mut buf = vec![0u64; (need as usize).div_ceil(8).max(1)];
            let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(set, &iface, Some(detail), need, None, None).is_ok()
            {
                let p = std::ptr::addr_of!((*detail).DevicePath) as *const u16;
                let mut v = Vec::new();
                let mut k = 0;
                while *p.add(k) != 0 {
                    v.push(*p.add(k));
                    k += 1;
                }
                v.push(0);
                Some(v)
            } else {
                None
            }
        } else {
            None
        };
        let _ = SetupDiDestroyDeviceInfoList(set);
        let path = path?;
        let h = CreateFileW(
            PCWSTR(path.as_ptr()),
            (FILE_GENERIC_READ | FILE_GENERIC_WRITE).0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
        .ok()?;
        let mut tag = 0u32;
        let wait = 0u32;
        let mut got = 0u32;
        let mut info = None;
        if DeviceIoControl(
            h,
            IOCTL_BATTERY_QUERY_TAG,
            Some((&wait as *const u32).cast()),
            4,
            Some((&mut tag as *mut u32).cast()),
            4,
            Some(&mut got),
            None,
        )
        .is_ok()
            && tag != 0
        {
            let q = BATTERY_QUERY_INFORMATION {
                BatteryTag: tag,
                InformationLevel: BatteryInformation,
                AtRate: 0,
            };
            let mut bi = BATTERY_INFORMATION::default();
            if DeviceIoControl(
                h,
                IOCTL_BATTERY_QUERY_INFORMATION,
                Some((&q as *const BATTERY_QUERY_INFORMATION).cast()),
                std::mem::size_of::<BATTERY_QUERY_INFORMATION>() as u32,
                Some((&mut bi as *mut BATTERY_INFORMATION).cast()),
                std::mem::size_of::<BATTERY_INFORMATION>() as u32,
                Some(&mut got),
                None,
            )
            .is_ok()
            {
                info = Some(bi);
            }
        }
        let _ = CloseHandle(h);
        info
    }
}
