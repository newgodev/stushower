use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(
        lp_mutex_attributes: *mut core::ffi::c_void,
        b_initial_owner: i32,
        lp_name: *const u16,
    ) -> *mut core::ffi::c_void;
    fn GetLastError() -> u32;
    fn OpenProcess(
        dw_desired_access: u32,
        b_inherit_handle: i32,
        dw_process_id: u32,
    ) -> *mut core::ffi::c_void;
    fn GetExitCodeProcess(h_process: *mut core::ffi::c_void, lp_exit_code: *mut u32) -> i32;
    fn CloseHandle(h_object: *mut core::ffi::c_void) -> i32;
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn GetSystemMetrics(n_index: i32) -> i32;
}

pub struct MutexGuard {
    #[cfg(windows)]
    handle: *mut core::ffi::c_void,
}

#[cfg(windows)]
impl Drop for MutexGuard {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(windows)]
pub fn acquire_single_instance(name: &str) -> Option<MutexGuard> {
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let h = CreateMutexW(std::ptr::null_mut(), 0, wide.as_ptr());
        if h.is_null() {
            return None;
        }
        if GetLastError() == 183 {
            CloseHandle(h);
            return None;
        }
        Some(MutexGuard { handle: h })
    }
}

#[cfg(not(windows))]
pub fn acquire_single_instance(_name: &str) -> Option<MutexGuard> {
    Some(MutexGuard {})
}

#[cfg(windows)]
pub fn is_pid_alive(pid: u32) -> bool {
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut code: u32 = 0;
        let ok = GetExitCodeProcess(h, &mut code);
        CloseHandle(h);
        ok != 0 && code == STILL_ACTIVE
    }
}

#[cfg(not(windows))]
pub fn is_pid_alive(_pid: u32) -> bool {
    true
}

#[cfg(windows)]
pub fn screen_size() -> (f32, f32) {
    unsafe {
        let w = GetSystemMetrics(0).max(800) as f32;
        let h = GetSystemMetrics(1).max(600) as f32;
        (w, h)
    }
}

#[cfg(not(windows))]
pub fn screen_size() -> (f32, f32) {
    (1920.0, 1080.0)
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(p) = path.parent() {
        let _ = fs::create_dir_all(p);
    }
    let tmp = PathBuf::from(format!("{}.{}.tmp", path.display(), std::process::id()));
    {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        f.flush()?;
    }
    let mut last_err = None;
    for i in 0..6 {
        match fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(25 * (i + 1)));
            }
        }
    }
    let _ = fs::remove_file(&tmp);
    Err(last_err.unwrap_or_else(|| std::io::Error::new(std::io::ErrorKind::Other, "rename failed")))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedPos {
    pub x: i32,
    pub y: i32,
}

pub fn load_pos(base_dir: &Path, win_w: f32) -> (f32, f32) {
    let (sw, sh) = screen_size();
    let p = base_dir.join("pos.json");
    if let Ok(txt) = fs::read_to_string(&p) {
        if let Ok(sp) = serde_json::from_str::<SavedPos>(&txt) {
            let x = (sp.x as f32).clamp(0.0, (sw - win_w).max(0.0));
            let y = (sp.y as f32).clamp(0.0, (sh - 100.0).max(0.0));
            return (x, y);
        }
    }
    (((sw - win_w) / 2.0).max(0.0), 120.0)
}

pub fn save_pos(base_dir: &Path, x: f32, y: f32) {
    let sp = SavedPos {
        x: x.round() as i32,
        y: y.round() as i32,
    };
    if let Ok(bytes) = serde_json::to_vec(&sp) {
        let _ = write_atomic(&base_dir.join("pos.json"), &bytes);
    }
}
