//! Windows yerel `WM_DROPFILES` + `ChangeWindowMessageFilterEx` sürükle-bırak köprüsü.
//!
//! Neden gerekli?
//! `winit`'in varsayılan OLE `RegisterDragDrop` mekanizması Windows'ta uygulama Yönetici (High IL)
//! veya karma ayrıcalık bağlamında açıldığında UIPI tarafından sessizce engellenir.
//! `RevokeDragDrop` + `DragAcceptFiles` + `ChangeWindowMessageFilterEx(WM_DROPFILES | 0x0049 | WM_COPYDATA)`
//! + hafif `GWLP_WNDPROC` kancası sayesinde hem normal hem yükseltilmiş oturumlarda Masaüstü ve
//! Dosya Gezgini'nden sürükle-bırak %100 güvenilir çalışır!

use std::path::PathBuf;

#[cfg(windows)]
mod imp {
    use std::ffi::{c_void, OsString};
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::{Mutex, OnceLock};

    type Hwnd = isize;
    type Hdrop = isize;
    type Wparam = usize;
    type Lparam = isize;
    type Lresult = isize;
    type WndProc = unsafe extern "system" fn(Hwnd, u32, Wparam, Lparam) -> Lresult;

    const WM_DROPFILES: u32 = 0x0233;
    const WM_COPYDATA: u32 = 0x004A;
    const WM_COPYGLOBALDATA: u32 = 0x0049;
    const MSGFLT_ALLOW: u32 = 1;
    const GWLP_WNDPROC: i32 = -4;

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(lp_enum_func: unsafe extern "system" fn(Hwnd, Lparam) -> i32, lparam: Lparam) -> i32;
        fn GetWindowThreadProcessId(hwnd: Hwnd, lpdw_process_id: *mut u32) -> u32;
        fn IsWindowVisible(hwnd: Hwnd) -> i32;
        fn ChangeWindowMessageFilterEx(
            hwnd: Hwnd,
            message: u32,
            action: u32,
            change_filter: *mut c_void,
        ) -> i32;
        fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, new_long: isize) -> isize;
        fn CallWindowProcW(
            prev_func: WndProc,
            hwnd: Hwnd,
            msg: u32,
            wparam: Wparam,
            lparam: Lparam,
        ) -> Lresult;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn DragAcceptFiles(hwnd: Hwnd, accept: i32);
        fn DragQueryFileW(hdrop: Hdrop, i_file: u32, lpsz_file: *mut u16, cch: u32) -> u32;
        fn DragFinish(hdrop: Hdrop);
    }

    #[link(name = "ole32")]
    extern "system" {
        fn RevokeDragDrop(hwnd: Hwnd) -> i32;
    }

    static INSTALLED_HWND: AtomicIsize = AtomicIsize::new(0);
    static PREV_WNDPROC: AtomicIsize = AtomicIsize::new(0);
    static DROP_QUEUE: OnceLock<Mutex<Vec<PathBuf>>> = OnceLock::new();

    fn queue() -> &'static Mutex<Vec<PathBuf>> {
        DROP_QUEUE.get_or_init(|| Mutex::new(Vec::new()))
    }

    unsafe extern "system" fn find_our_hwnd_cb(hwnd: Hwnd, lparam: Lparam) -> i32 {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == std::process::id() && IsWindowVisible(hwnd) != 0 {
            *(lparam as *mut Hwnd) = hwnd;
            return 0; // Bulundu, durdur
        }
        1
    }

    unsafe extern "system" fn drop_wndproc(
        hwnd: Hwnd,
        msg: u32,
        wparam: Wparam,
        lparam: Lparam,
    ) -> Lresult {
        if msg == WM_DROPFILES {
            let hdrop = wparam as Hdrop;
            let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, std::ptr::null_mut(), 0);
            let mut paths = Vec::with_capacity(count as usize);
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, std::ptr::null_mut(), 0);
                if len > 0 {
                    let mut buf = vec![0u16; (len + 1) as usize];
                    let got = DragQueryFileW(hdrop, i, buf.as_mut_ptr(), len + 1);
                    if got > 0 {
                        let os = OsString::from_wide(&buf[..got as usize]);
                        paths.push(PathBuf::from(os));
                    }
                }
            }
            DragFinish(hdrop);
            if !paths.is_empty() {
                if let Ok(mut q) = queue().lock() {
                    q.extend(paths);
                }
            }
            return 0;
        }
        let prev = PREV_WNDPROC.load(Ordering::Acquire);
        if prev != 0 {
            let prev_fn: WndProc = std::mem::transmute(prev);
            CallWindowProcW(prev_fn, hwnd, msg, wparam, lparam)
        } else {
            0
        }
    }

    pub fn ensure_installed() {
        if INSTALLED_HWND.load(Ordering::Acquire) != 0 {
            return;
        }
        let mut hwnd: Hwnd = 0;
        unsafe {
            EnumWindows(find_our_hwnd_cb, (&mut hwnd as *mut Hwnd) as Lparam);
            if hwnd == 0 {
                return;
            }
            // OLE IDropTarget yerine UIPI-dostu `WM_DROPFILES` kabul et!
            let _ = RevokeDragDrop(hwnd);
            let _ = ChangeWindowMessageFilterEx(hwnd, WM_DROPFILES, MSGFLT_ALLOW, std::ptr::null_mut());
            let _ = ChangeWindowMessageFilterEx(hwnd, WM_COPYDATA, MSGFLT_ALLOW, std::ptr::null_mut());
            let _ = ChangeWindowMessageFilterEx(
                hwnd,
                WM_COPYGLOBALDATA,
                MSGFLT_ALLOW,
                std::ptr::null_mut(),
            );
            DragAcceptFiles(hwnd, 1);

            let prev = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, drop_wndproc as *const () as isize);
            if prev != 0 {
                PREV_WNDPROC.store(prev, Ordering::Release);
                INSTALLED_HWND.store(hwnd, Ordering::Release);
            }
        }
    }

    pub fn drain_dropped_files() -> Vec<PathBuf> {
        if let Ok(mut q) = queue().lock() {
            if !q.is_empty() {
                return std::mem::take(&mut *q);
            }
        }
        Vec::new()
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::PathBuf;
    pub fn ensure_installed() {}
    pub fn drain_dropped_files() -> Vec<PathBuf> {
        Vec::new()
    }
}

/// Ana pencere hazır olduğunda Windows `WM_DROPFILES` kancasını tek seferde etkinleştirir.
pub fn ensure_win_drop_installed() {
    if !cfg!(test) {
        imp::ensure_installed();
    }
}

/// Windows `WM_DROPFILES` kuyruğunda bekleyen sürüklenip bırakılmış dosya yollarını alır.
pub fn drain_win_dropped_files() -> Vec<PathBuf> {
    if cfg!(test) {
        return Vec::new();
    }
    imp::drain_dropped_files()
}
