//! Windows sürükle-bırak, yükseltme (UIPI) tespiti, görev çubuğu AUMID ve DWM tema uyumlu başlık çubuğu.
//!
//! Normal kullanıcı oturumunda (Medium Integrity) `winit`'in yerel OLE `RegisterDragDrop` motoru
//! hem `HoveredFile` (mavi bırakma önizleme katmanı) hem `DroppedFile` için %100 doğal çalışır.
//! Eğer uygulama Yönetici (High Integrity) olarak başlatılmışsa Windows UIPI Explorer'dan
//! sürükle-bırakı engeller; bu modül yükseltme durumunu tespit eder ve tek tıkla
//! `explorer.exe` üzerinden normal (Medium IL) modda yeniden başlatma sunar.

use std::path::PathBuf;

#[cfg(windows)]
mod imp {
    use std::ffi::{c_void, OsStr, OsString};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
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
    const GW_OWNER: u32 = 4;

    const DWMWA_USE_IMMERSIVE_DARK_MODE_OLD: u32 = 19;
    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWA_CAPTION_COLOR: u32 = 35;
    const DWMWA_TEXT_COLOR: u32 = 36;
    const DWMWCP_ROUND: i32 = 2;

    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_FRAMECHANGED: u32 = 0x0020;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> Handle;
        fn CloseHandle(h: Handle) -> i32;
        fn GetModuleHandleW(lp_module_name: *const u16) -> Handle;
        fn GetProcAddress(hmodule: Handle, lp_proc_name: *const u8) -> *const c_void;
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

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: Hwnd,
            dw_attribute: u32,
            pv_attribute: *const c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(lp_enum_func: unsafe extern "system" fn(Hwnd, Lparam) -> i32, lparam: Lparam) -> i32;
        fn GetWindowThreadProcessId(hwnd: Hwnd, lpdw_process_id: *mut u32) -> u32;
        fn IsWindowVisible(hwnd: Hwnd) -> i32;
        fn GetWindow(hwnd: Hwnd, u_cmd: u32) -> Hwnd;
        fn SetWindowPos(
            hwnd: Hwnd,
            hwnd_insert_after: Hwnd,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            u_flags: u32,
        ) -> i32;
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
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: Wparam, lparam: Lparam) -> Lresult;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn SetCurrentProcessExplicitAppUserModelID(app_id: *const u16) -> i32;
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
    static LAST_TITLEBAR_SIG: AtomicU64 = AtomicU64::new(0);

    #[inline]
    fn rgb_to_colorref(rgb: [u8; 3]) -> u32 {
        (rgb[0] as u32) | ((rgb[1] as u32) << 8) | ((rgb[2] as u32) << 16)
    }

    pub fn init_aumid() {
        unsafe {
            // Windows 10/11 Per-Monitor-V2 DPI farkındalığı (sıfır ek yük).
            let u32_w: Vec<u16> = OsStr::new("user32.dll")
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let u32_mod = GetModuleHandleW(u32_w.as_ptr());
            if u32_mod != 0 {
                let p = GetProcAddress(u32_mod, b"SetProcessDpiAwarenessContext\0".as_ptr());
                if !p.is_null() {
                    let f: unsafe extern "system" fn(isize) -> i32 = std::mem::transmute(p);
                    let _ = f(-4isize); // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
                }
            }
        }
        let wide: Vec<u16> = OsStr::new("mertdmrc8.AnvilWrite")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let _ = SetCurrentProcessExplicitAppUserModelID(wide.as_ptr());
        }
    }

    struct FindMainState {
        pid: u32,
        primary_hwnd: Hwnd,
        fallback_hwnd: Hwnd,
    }

    unsafe extern "system" fn find_main_hwnd_cb(hwnd: Hwnd, lparam: Lparam) -> i32 {
        let st = &mut *(lparam as *mut FindMainState);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == st.pid && IsWindowVisible(hwnd) != 0 {
            if st.fallback_hwnd == 0 {
                st.fallback_hwnd = hwnd;
            }
            if GetWindow(hwnd, GW_OWNER) == 0 {
                st.primary_hwnd = hwnd;
                return 0;
            }
        }
        1
    }

    fn find_main_hwnd() -> Hwnd {
        let mut st = FindMainState {
            pid: std::process::id(),
            primary_hwnd: 0,
            fallback_hwnd: 0,
        };
        unsafe {
            EnumWindows(find_main_hwnd_cb, (&mut st as *mut FindMainState) as Lparam);
        }
        if st.primary_hwnd != 0 {
            st.primary_hwnd
        } else {
            st.fallback_hwnd
        }
    }

    pub fn sync_titlebar_theme(
        caption_rgb: [u8; 3],
        text_rgb: [u8; 3],
        border_rgb: [u8; 3],
        dark_caption: bool,
    ) {
        let cap_ref = rgb_to_colorref(caption_rgb);
        let txt_ref = rgb_to_colorref(text_rgb);
        let brd_ref = rgb_to_colorref(border_rgb);
        let sig: u64 = (1u64 << 63)
            | ((dark_caption as u64) << 62)
            | ((cap_ref as u64) << 38)
            | ((txt_ref as u64) << 14)
            | ((brd_ref as u64) & 0x3FFF);
        if LAST_TITLEBAR_SIG.load(Ordering::Relaxed) == sig {
            return;
        }
        let hwnd = find_main_hwnd();
        if hwnd == 0 {
            return;
        }
        unsafe {
            let dark_val: i32 = if dark_caption { 1 } else { 0 };
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&dark_val as *const i32) as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE_OLD,
                (&dark_val as *const i32) as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_CAPTION_COLOR,
                (&cap_ref as *const u32) as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_TEXT_COLOR,
                (&txt_ref as *const u32) as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );
            let corner_round: i32 = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&corner_round as *const i32) as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&brd_ref as *const u32) as *const c_void,
                std::mem::size_of::<u32>() as u32,
            );
            let _ = SetWindowPos(
                hwnd,
                0,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
        LAST_TITLEBAR_SIG.store(sig, Ordering::Relaxed);
    }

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

    unsafe extern "system" fn drop_wndproc(
        hwnd: Hwnd,
        msg: u32,
        wparam: Wparam,
        lparam: Lparam,
    ) -> Lresult {
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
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
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }));
        match res {
            Ok(v) => v,
            Err(_) => DefWindowProcW(hwnd, msg, wparam, lparam),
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
        let hwnd = find_main_hwnd();
        if hwnd == 0 {
            return;
        }
        unsafe {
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
    pub fn init_aumid() {}
    pub fn sync_titlebar_theme(_: [u8; 3], _: [u8; 3], _: [u8; 3], _: bool) {}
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

pub fn init_app_user_model_id() {
    if !cfg!(test) {
        imp::init_aumid();
    }
}

pub fn sync_window_titlebar_theme(
    caption_rgb: [u8; 3],
    text_rgb: [u8; 3],
    border_rgb: [u8; 3],
    dark_caption: bool,
) {
    if !cfg!(test) {
        imp::sync_titlebar_theme(caption_rgb, text_rgb, border_rgb, dark_caption);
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
