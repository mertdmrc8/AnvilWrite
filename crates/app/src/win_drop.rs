//! Windows sürükle-bırak ve yükseltme (UIPI) tespiti yardımcısı.
//!
//! Normal kullanıcı oturumunda (Medium Integrity) `winit`'in yerel OLE `RegisterDragDrop` motoru
//! hem `HoveredFile` (mavi bırakma önizleme katmanı) hem `DroppedFile` için %100 doğal çalışır.
//! Eğer uygulama Yönetici (High Integrity) olarak başlatılmışsa Windows UIPI Explorer'dan
//! sürükle-bırakı engeller; bu modül yükseltme durumunu tespit eder ve tek tıkla
//! `explorer.exe` üzerinden normal (Medium IL) modda yeniden başlatma sunar.

use std::path::PathBuf;

#[cfg(windows)]
mod imp {
    use std::ffi::{c_void, OsString};
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::{Mutex, OnceLock};

    type Handle = isize;
    type Hwnd = isize;
    type Hdrop = isize;
    type Wparam = usize;
    type Lparam = isize;
    type Lresult = isize;
    type WndProc = unsafe extern "system" fn(Hwnd, u32, Wparam, Lparam) -> Lresult;

    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_ELEVATION_CLASS: u32 = 20;
    const WM_DROPFILES: u32 = 0x0233;
    const WM_COPYDATA: u32 = 0x004A;
    const WM_COPYGLOBALDATA: u32 = 0x0049;
    const MSGFLT_ALLOW: u32 = 1;
    const GWLP_WNDPROC: i32 = -4;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> Handle;
        fn CloseHandle(h: Handle) -> i32;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(process_handle: Handle, desired_access: u32, token_handle: *mut Handle) -> i32;
        fn GetTokenInformation(
            token_handle: Handle,
            token_information_class: u32,
            token_information: *mut c_void,
            token_information_length: u32,
            return_length: *mut u32,
        ) -> i32;
    }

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

    static IS_ELEVATED_CACHE: OnceLock<bool> = OnceLock::new();
    static INSTALLED_HWND: AtomicIsize = AtomicIsize::new(0);
    static PREV_WNDPROC: AtomicIsize = AtomicIsize::new(0);
    static DROP_QUEUE: OnceLock<Mutex<Vec<PathBuf>>> = OnceLock::new();

    fn queue() -> &'static Mutex<Vec<PathBuf>> {
        DROP_QUEUE.get_or_init(|| Mutex::new(Vec::new()))
    }

    pub fn is_elevated() -> bool {
        *IS_ELEVATED_CACHE.get_or_init(|| unsafe {
            let mut token: Handle = 0;
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return false;
            }
            let mut elevation: u32 = 0;
            let mut ret_len: u32 = 0;
            let ok = GetTokenInformation(
                token,
                TOKEN_ELEVATION_CLASS,
                (&mut elevation as *mut u32) as *mut c_void,
                4,
                &mut ret_len,
            );
            CloseHandle(token);
            ok != 0 && elevation != 0
        })
    }

    pub fn relaunch_unelevated() -> bool {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        std::process::Command::new("explorer.exe")
            .arg(&exe)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .is_ok()
    }

    unsafe extern "system" fn find_our_hwnd_cb(hwnd: Hwnd, lparam: Lparam) -> i32 {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == std::process::id() && IsWindowVisible(hwnd) != 0 {
            *(lparam as *mut Hwnd) = hwnd;
            return 0;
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
        // Normal (yükseltilmemiş) oturumda winit'in yerel OLE RegisterDragDrop'ına DOKUNMA!
        // (HoveredFile mavi önizleme + DroppedFile eksiksiz çalışır.)
        if !is_elevated() {
            return;
        }
        if INSTALLED_HWND.load(Ordering::Acquire) != 0 {
            return;
        }
        let mut hwnd: Hwnd = 0;
        unsafe {
            EnumWindows(find_our_hwnd_cb, (&mut hwnd as *mut Hwnd) as Lparam);
            if hwnd == 0 {
                return;
            }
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
    pub fn is_elevated() -> bool {
        false
    }
    pub fn relaunch_unelevated() -> bool {
        false
    }
    pub fn ensure_installed() {}
    pub fn drain_dropped_files() -> Vec<PathBuf> {
        Vec::new()
    }
}

pub fn is_process_elevated() -> bool {
    !cfg!(test) && imp::is_elevated()
}

pub fn relaunch_unelevated_via_explorer() -> bool {
    if cfg!(test) {
        return false;
    }
    imp::relaunch_unelevated()
}

pub fn ensure_win_drop_installed() {
    if !cfg!(test) {
        imp::ensure_installed();
    }
}

pub fn drain_win_dropped_files() -> Vec<PathBuf> {
    if cfg!(test) {
        return Vec::new();
    }
    imp::drain_dropped_files()
}
