// Non-public interfaces. Only enter a vtable after explicitly requesting
// the matching IID. A missing interface disables that policy, never the mixer.
use anyhow::{ensure, Result};
use std::{ffi::c_void, ptr::null_mut};
use windows::core::{IUnknown, Interface, GUID, HRESULT};

#[link(name = "ole32")]
extern "system" {
    #[link_name = "CoCreateInstance"]
    fn create(
        class: *const GUID,
        outer: *mut c_void,
        context: u32,
        iid: *const GUID,
        object: *mut *mut c_void,
    ) -> HRESULT;
}
#[link(name = "runtimeobject")]
extern "system" {
    fn WindowsCreateString(p: *const u16, len: u32, out: *mut *mut c_void) -> HRESULT;
    fn WindowsGetStringRawBuffer(s: *mut c_void, len: *mut u32) -> *const u16;
    fn WindowsDeleteString(s: *mut c_void) -> HRESULT;
    fn RoGetActivationFactory(
        name: *mut c_void,
        iid: *const GUID,
        out: *mut *mut c_void,
    ) -> HRESULT;
}
struct Text(*mut c_void);
impl Text {
    fn new(s: &str) -> Result<Self> {
        let wide: Vec<_> = s.encode_utf16().collect();
        let mut v = null_mut();
        unsafe { WindowsCreateString(wide.as_ptr(), wide.len() as u32, &mut v).ok()? }
        Ok(Self(v))
    }
}
impl Drop for Text {
    fn drop(&mut self) {
        unsafe {
            let _ = WindowsDeleteString(self.0);
        }
    }
}
unsafe fn method(obj: &IUnknown, index: usize) -> *const c_void {
    *(*(obj.as_raw() as *const *const *const c_void)).add(index)
}
pub fn set_default(device: &str) -> Result<()> {
    let cls = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    let iid = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    let mut ptr = null_mut();
    let id: Vec<_> = device.encode_utf16().chain([0]).collect();
    unsafe {
        create(&cls, null_mut(), 23, &iid, &mut ptr).ok()?;
        let cfg = IUnknown::from_raw(ptr);
        // IUnknown + ten policy methods before SetDefaultEndpoint.
        let set: unsafe extern "system" fn(*mut c_void, *const u16, u32) -> HRESULT =
            std::mem::transmute(method(&cfg, 13));
        for role in 0..3 {
            set(cfg.as_raw(), id.as_ptr(), role).ok()?
        }
    }
    Ok(())
}
fn factory() -> Result<IUnknown> {
    let class = Text::new("Windows.Media.Internal.AudioPolicyConfig")?;
    for iid in [
        0xab3d4648_e242_459f_b02f_541c70306324,
        0x2a59116d_6c4f_45e0_a74f_707e3fef9258,
    ] {
        unsafe {
            let mut raw = null_mut();
            if RoGetActivationFactory(class.0, &GUID::from_u128(iid), &mut raw).is_err() {
                continue;
            }
            return Ok(IUnknown::from_raw(raw));
        }
    }
    anyhow::bail!("Per-application routing is unavailable on this Windows build")
}
fn read(obj: &IUnknown, pid: u32, role: i32) -> Result<String> {
    unsafe {
        // GetPersistedDefaultAudioEndpoint follows Set on both supported IIDs.
        let get: unsafe extern "system" fn(
            *mut c_void,
            u32,
            i32,
            i32,
            *mut *mut c_void,
        ) -> HRESULT = std::mem::transmute(method(obj, 26));
        let mut value = null_mut();
        let hr = get(obj.as_raw(), pid, 0, role, &mut value);
        let text = Text(value);
        if hr.0 as u32 == 0x80070490 {
            return Ok(String::new());
        }
        hr.ok()?;
        if value.is_null() {
            return Ok(String::new());
        }
        let mut n = 0;
        let data = WindowsGetStringRawBuffer(text.0, &mut n);
        if n == 0 || data.is_null() {
            return Ok(String::new());
        }
        Ok(String::from_utf16(std::slice::from_raw_parts(
            data, n as usize,
        ))?)
    }
}
fn write(obj: &IUnknown, pid: u32, role: i32, id: &str) -> Result<()> {
    let text = Text::new(id)?;
    unsafe {
        let set: unsafe extern "system" fn(*mut c_void, u32, i32, i32, *mut c_void) -> HRESULT =
            std::mem::transmute(method(obj, 25));
        set(obj.as_raw(), pid, 0, role, text.0).ok()?
    }
    Ok(())
}
pub struct Override {
    started: u64,
    pub endpoint: String,
    previous: [String; 2],
    assigned: String,
}
impl Override {
    pub fn owns_process(&self, pid: u32) -> bool {
        crate::host::process_started(pid) == Some(self.started)
    }
    pub fn restore(&self, pid: u32) -> Result<()> {
        if !self.owns_process(pid) {
            return Ok(());
        }
        let obj = factory()?;
        for (role, before) in self.previous.iter().enumerate() {
            if read(&obj, pid, role as i32)? == self.assigned {
                write(&obj, pid, role as i32, before)?;
            }
        }
        Ok(())
    }
}
pub fn route(pid: u32, device: &str) -> Result<Override> {
    ensure!(pid > 0 && !device.is_empty(), "Invalid audio session");
    let started =
        crate::host::process_started(pid).ok_or_else(|| anyhow::anyhow!("Audio process exited"))?;
    let obj = factory()?;
    let previous = [read(&obj, pid, 0)?, read(&obj, pid, 1)?];
    let assigned = format!(r"\\?\SWD#MMDEVAPI#{device}#{{e6327cad-dcec-4949-ae8a-991e976a79d2}}");
    write(&obj, pid, 0, &assigned)?;
    if let Err(e) = write(&obj, pid, 1, &assigned) {
        write(&obj, pid, 0, &previous[0])?;
        return Err(e);
    }
    Ok(Override {
        started,
        endpoint: device.to_string(),
        previous,
        assigned,
    })
}
