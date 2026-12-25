use anyhow::{ensure, Result};
use std::{
    ffi::c_void,
    sync::atomic::{AtomicBool, Ordering},
};
use windows::{
    core::{HSTRING, PWSTR},
    Win32::{
        Foundation::*,
        System::{Threading::*, WinRT::*},
        UI::WindowsAndMessaging::*,
    },
};
pub struct Apartment;
impl Apartment {
    pub fn enter() -> Result<Self> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}
pub struct Lock(HANDLE);
impl Lock {
    pub fn take(name: &str) -> Result<Self> {
        unsafe {
            let h = Self(CreateMutexW(None, false, &HSTRING::from(name))?);
            ensure!(
                GetLastError() != ERROR_ALREADY_EXISTS,
                "VuNMix is already running. Check the system tray."
            );
            Ok(h)
        }
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
pub fn alert(s: &str) {
    unsafe {
        let _ = MessageBoxW(
            None,
            &HSTRING::from(s),
            &HSTRING::from("VuNMix"),
            MB_OK | MB_ICONWARNING,
        );
    }
}
pub fn registered_startup() -> Option<bool> {
    use winreg::{enums::*, RegKey};
    let exe = std::env::current_exe().ok()?;
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .ok()?;
    let cmd: String = key.get_value("VuNMix").unwrap_or_default();
    Some(
        cmd.to_lowercase()
            .contains(&exe.to_string_lossy().to_lowercase()),
    )
}
pub fn startup(enable: bool) -> Result<()> {
    use winreg::{enums::*, RegKey};
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Run",
        KEY_SET_VALUE,
    )?;
    if enable {
        key.set_value(
            "VuNMix",
            &format!("\"{}\" --tray", std::env::current_exe()?.display()),
        )?
    } else if let Err(e) = key.delete_value("VuNMix") {
        if e.kind() != std::io::ErrorKind::NotFound {
            return Err(e.into());
        }
    }
    Ok(())
}
pub fn process_started(pid: u32) -> Option<u64> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut start = FILETIME::default();
        let mut end = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        let result = GetProcessTimes(h, &mut start, &mut end, &mut kernel, &mut user);
        let _ = CloseHandle(h);
        result.ok()?;
        Some((u64::from(start.dwHighDateTime) << 32) | u64::from(start.dwLowDateTime))
    }
}
pub fn process_path(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buf = [0u16; 2048];
        let mut len = buf.len() as u32;
        let result =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        if result.is_err() {
            String::new()
        } else {
            String::from_utf16_lossy(&buf[..len as usize])
        }
    }
}
pub fn foreground() -> String {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
        std::path::Path::new(&process_path(pid))
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
}
pub fn resource_stats() -> String {
    use windows::Win32::System::ProcessStatus::*;
    unsafe {
        let mut handles = 0;
        let _ = GetProcessHandleCount(GetCurrentProcess(), &mut handles);
        let mut metrics = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = std::mem::size_of_val(&metrics) as u32;
        metrics.cb = size;
        let _ = K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&mut metrics as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
            size,
        );
        format!(
            "{} handles · {} MiB private",
            handles,
            metrics.PrivateUsage / 1048576
        )
    }
}
pub fn mem_mb() -> usize {
    use windows::Win32::System::ProcessStatus::*;
    unsafe {
        let mut s = PROCESS_MEMORY_COUNTERS::default();
        let _ = K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut s,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        );
        s.WorkingSetSize / 1048576
    }
}
pub static ASLEEP: AtomicBool = AtomicBool::new(false);
pub static RESUME: AtomicBool = AtomicBool::new(false);
#[repr(C)]
struct Subscription {
    callback: unsafe extern "system" fn(*mut c_void, u32, *mut c_void) -> u32,
    context: *mut c_void,
}
#[link(name = "powrprof")]
extern "system" {
    fn PowerRegisterSuspendResumeNotification(
        flags: u32,
        subscriber: *const Subscription,
        handle: *mut isize,
    ) -> u32;
    fn PowerUnregisterSuspendResumeNotification(handle: isize) -> u32;
}
unsafe extern "system" fn power_event(_: *mut c_void, event: u32, _: *mut c_void) -> u32 {
    match event {
        4 => ASLEEP.store(true, Ordering::Release),
        7 | 18 => {
            ASLEEP.store(false, Ordering::Release);
            RESUME.store(true, Ordering::Release)
        }
        _ => (),
    }
    0
}
pub struct Power(isize, Box<Subscription>);
impl Power {
    pub fn listen() -> Self {
        let mut p = Self(
            0,
            Box::new(Subscription {
                callback: power_event,
                context: std::ptr::null_mut(),
            }),
        );
        if unsafe { PowerRegisterSuspendResumeNotification(2, &*p.1, &mut p.0) } != 0 {
            log::warn!("Power notifications unavailable")
        }
        p
    }
}
impl Drop for Power {
    fn drop(&mut self) {
        unsafe {
            if self.0 != 0 {
                PowerUnregisterSuspendResumeNotification(self.0);
            }
        }
    }
}
pub fn rgb565(rgb: &[u8]) -> Vec<u8> {
    rgb.chunks(3)
        .filter(|p| p.len() == 3)
        .flat_map(|p| {
            (((p[0] as u16 & 248) << 8) | ((p[1] as u16 & 252) << 3) | ((p[2] as u16) >> 3))
                .to_le_bytes()
        })
        .collect()
}
pub fn icon(path: &str) -> Vec<u8> {
    use windows::Win32::{Graphics::Gdi::*, UI::Shell::ExtractIconExW};
    let mut rgb = vec![32u8; 16 * 16 * 3];
    unsafe {
        let mut h = HICON::default();
        if !path.is_empty()
            && ExtractIconExW(&HSTRING::from(path), 0, None, Some(&mut h), 1) > 0
            && !h.is_invalid()
        {
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: 40,
                    biWidth: 16,
                    biHeight: -16,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            if let Ok(bmp) = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                let old = SelectObject(dc, bmp);
                if !bits.is_null() {
                    std::ptr::write_bytes(bits.cast::<u8>(), 32, 1024);
                    let _ = DrawIconEx(dc, 0, 0, h, 16, 16, 0, None, DI_NORMAL);
                    let _ = GdiFlush();
                    for (p, d) in std::slice::from_raw_parts(bits.cast::<u8>(), 1024)
                        .chunks(4)
                        .zip(rgb.chunks_mut(3))
                    {
                        d.copy_from_slice(&[p[2], p[1], p[0]])
                    }
                }
                SelectObject(dc, old);
                let _ = DeleteObject(bmp);
            }
            let _ = DeleteDC(dc);
            let _ = DestroyIcon(h);
        }
    }
    rgb565(&rgb)
}
pub fn install(path: &std::path::Path) -> Result<()> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    let file = HSTRING::from(path.as_os_str());
    let result = unsafe {
        ShellExecuteW(
            None,
            windows::core::w!("open"),
            &file,
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    ensure!(
        result.0 as isize > 32,
        "Could not launch installer or user cancelled"
    );
    Ok(())
}

pub fn file_dialog(save: bool) -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows::core::PCWSTR;
    use windows::Win32::UI::Controls::Dialogs::*;
    let mut buffer = vec![0u16; 32768];
    let filter: Vec<u16> = if save {
        "VuNMix settings\0*.json\0\0"
    } else {
        "ESP32-S3 application\0*.bin\0\0"
    }
    .encode_utf16()
    .collect();
    let ext: Vec<u16> = if save { "json\0" } else { "bin\0" }
        .encode_utf16()
        .collect();
    if save {
        for (slot, ch) in buffer
            .iter_mut()
            .zip("VuNMix-config-backup.json".encode_utf16())
        {
            *slot = ch;
        }
    }
    let mut dlg = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrDefExt: PCWSTR(ext.as_ptr()),
        lpstrFile: PWSTR(buffer.as_mut_ptr()),
        nMaxFile: buffer.len() as u32,
        Flags: OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | OFN_EXPLORER
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            },
        ..Default::default()
    };
    let ok = unsafe {
        if save {
            GetSaveFileNameW(&mut dlg)
        } else {
            GetOpenFileNameW(&mut dlg)
        }
    };
    if !ok.as_bool() {
        return None;
    }
    let n = buffer.iter().position(|c| *c == 0)?;
    Some(std::ffi::OsString::from_wide(&buffer[..n]).into())
}
