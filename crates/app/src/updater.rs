//! GitHub Releases tabanlı, API kota sınırsız (403'süz) AnvilWrite Windows otomatik güncelleyici.

use semver::Version;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

pub const GITHUB_OWNER: &str = "mertdmrc8";
pub const GITHUB_REPO: &str = "AnvilWrite";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// İndirilen PE kurulum/çalıştırılabilir dosyası için minimum makul dosya boyutu (64 KiB).
pub const MIN_INSTALLER_BYTES: u64 = 64 * 1024;
/// İndirilen kurulum dosyası için üst güvenlik sınırı (256 MiB — disk doldurma/DoS koruması).
pub const MAX_INSTALLER_BYTES: u64 = 256 * 1024 * 1024;

static UPDATE_FILE_SEQ: AtomicU64 = AtomicU64::new(1);

/// İndirme bağlantısının yalnızca resmi AnvilWrite GitHub Releases deposuna işaret ettiğini
/// ve yol geçişi (`..`, `%2e`, `\`) içermediğini doğrular.
pub fn is_allowed_download_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.bytes().any(|b| b <= 0x20 || b == 0x7F) {
        return false;
    }
    let prefix = format!(
        "https://github.com/{}/{}/releases/download/",
        GITHUB_OWNER, GITHUB_REPO
    );
    if !trimmed.starts_with(&prefix) || trimmed.len() <= prefix.len() {
        return false;
    }
    let tail = &trimmed[prefix.len()..];
    let lower = tail.to_ascii_lowercase();
    if tail.contains("..")
        || tail.contains('\\')
        || tail.contains('?')
        || tail.contains('#')
        || lower.contains("%2e")
        || lower.contains("%5c")
        || lower.contains("%2f")
    {
        return false;
    }
    true
}

/// Akışı `max_bytes` üst sınırıyla kopyalar ve isteğe bağlı `Content-Length` değerini doğrular.
pub fn copy_bounded_installer<R: Read, W: Write>(
    reader: R,
    writer: &mut W,
    expected_len: Option<u64>,
    max_bytes: u64,
) -> Result<u64, String> {
    if let Some(exp) = expected_len {
        if exp > max_bytes {
            return Err(format!(
                "Kurulum dosyası azami güvenlik boyutunu ({} MB) aşıyor.",
                max_bytes / (1024 * 1024)
            ));
        }
    }
    let mut limited = reader.take(max_bytes.saturating_add(1));
    let written = std::io::copy(&mut limited, writer)
        .map_err(|e| format!("İndirme kesildi: {}", e))?;
    if written > max_bytes {
        return Err(format!(
            "İndirilen kurulum dosyası azami güvenlik boyutunu ({} MB) aştı.",
            max_bytes / (1024 * 1024)
        ));
    }
    if let Some(exp) = expected_len {
        if written != exp {
            return Err(format!(
                "İndirme eksik tamamlandı ({} / {} bayt).",
                written, exp
            ));
        }
    }
    Ok(written)
}

/// Yönlendirme sonrası nihai URL'nin güvenli HTTPS GitHub etki alanında olduğunu doğrular.
pub fn is_allowed_final_host(url: &str) -> bool {
    let Some(rest) = url.trim().strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host = match authority.split_once(':') {
        Some((h, port)) => {
            if port != "443" {
                return false;
            }
            h
        }
        None => authority,
    };
    let lower = host.to_ascii_lowercase();
    if lower == "github.com" {
        return true;
    }
    if let Some(sub) = lower.strip_suffix(".githubusercontent.com") {
        return !sub.is_empty()
            && !sub.starts_with('.')
            && !sub.ends_with('.')
            && sub
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.');
    }
    false
}

/// İndirilen çalıştırılabilir dosyanın geçerli Windows PE (`MZ`) başlığına ve minimum boyuta sahip olduğunu doğrular.
pub fn validate_pe_installer(path: &Path) -> Result<(), String> {
    let meta = std::fs::metadata(path)
        .map_err(|e| format!("İndirilen dosya doğrulanamadı: {}", e))?;
    if meta.len() < MIN_INSTALLER_BYTES {
        return Err(format!(
            "İndirilen kurulum dosyası beklenenden çok küçük ({} bayt); indirme bozulmuş olabilir.",
            meta.len()
        ));
    }
    let mut f = std::fs::File::open(path)
        .map_err(|e| format!("İndirilen dosya açılamadı: {}", e))?;
    let mut magic = [0u8; 2];
    f.read_exact(&mut magic)
        .map_err(|e| format!("Dosya başlığı okunamadı: {}", e))?;
    if &magic != b"MZ" {
        return Err("İndirilen dosya geçerli bir Windows çalıştırılabilir (PE/MZ) dosyası değil.".to_string());
    }
    Ok(())
}

fn build_https_agent() -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::new()
        .map_err(|e| format!("TLS bağlantısı başlatılamadı: {}", e))?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(30))
        .build())
}

#[derive(Clone, Debug)]
pub struct ReleaseInfo {
    pub version: String,
    pub notes: String,
    pub download_url: Option<String>,
    pub is_setup_installer: bool,
}

#[derive(Debug)]
pub enum UpdateEvent {
    UpToDate,
    Available(ReleaseInfo),
    Error(String),
    InstallerLaunched,
    DownloadFinished(PathBuf),
    DownloadError(String),
}

pub fn cleanup_old_binary() {
    if let Ok(exe) = std::env::current_exe() {
        let old = exe.with_extension("old.exe");
        if old.exists() {
            let _ = std::fs::remove_file(old);
        }
    }
    if let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let s = name.to_string_lossy();
            if s.starts_with("AnvilWrite-Setup-Update") && s.ends_with(".exe") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

pub fn fetch_latest_release_event() -> UpdateEvent {
    let agent = match build_https_agent() {
        Ok(a) => a,
        Err(e) => return UpdateEvent::Error(e),
    };

    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let latest_url = format!(
        "https://github.com/{}/{}/releases/latest?_={}",
        GITHUB_OWNER, GITHUB_REPO, ts
    );
    let ua = format!("AnvilWrite/{}", CURRENT_VERSION);

    let resp = agent
        .head(&latest_url)
        .set("User-Agent", &ua)
        .set("Cache-Control", "no-cache")
        .set("Pragma", "no-cache")
        .call();
    let final_url = match resp {
        Ok(r) => r.get_url().to_string(),
        Err(ureq::Error::Status(404, _)) => return UpdateEvent::UpToDate,
        Err(e) => return UpdateEvent::Error(format!("Güncelleme sunucusuna ulaşılamadı: {}", e)),
    };

    let Some(tag_part) = final_url.rsplit("/releases/tag/").next() else {
        return UpdateEvent::UpToDate;
    };
    let tag_name = tag_part
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if tag_name.is_empty() || final_url.ends_with("/releases") {
        return UpdateEvent::UpToDate;
    }

    let clean_ver = tag_name.trim_start_matches('v').trim();
    let (Some(cur), Some(latest)) = (
        Version::parse(CURRENT_VERSION).ok(),
        Version::parse(clean_ver).ok(),
    ) else {
        return UpdateEvent::UpToDate;
    };
    if latest <= cur {
        return UpdateEvent::UpToDate;
    }

    let setup_name = format!("AnvilWrite-Setup-{}.exe", tag_name);
    let setup_url = format!(
        "https://github.com/{}/{}/releases/download/{}/{}",
        GITHUB_OWNER, GITHUB_REPO, tag_name, setup_name
    );
    let portable_name = "AnvilWrite-windows-x86_64.exe".to_string();
    let portable_url = format!(
        "https://github.com/{}/{}/releases/download/{}/{}",
        GITHUB_OWNER, GITHUB_REPO, tag_name, portable_name
    );

    let (download_url, is_setup) =
        if agent.head(&setup_url).set("User-Agent", &ua).call().is_ok() {
            (Some(setup_url), true)
        } else if agent
            .head(&portable_url)
            .set("User-Agent", &ua)
            .call()
            .is_ok()
        {
            (Some(portable_url), false)
        } else {
            (None, false)
        };

    UpdateEvent::Available(ReleaseInfo {
        version: latest.to_string(),
        notes: "Yeni AnvilWrite sürümü GitHub Releases üzerinde hazır. Tek tıkla kurabilirsiniz."
            .to_string(),
        download_url,
        is_setup_installer: is_setup,
    })
}

pub fn check_for_updates_async(tx: Sender<UpdateEvent>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let ev = fetch_latest_release_event();
        let _ = tx.send(ev);
        ctx.request_repaint();
    });
}

pub fn download_and_install_async(
    download_url: String,
    is_setup_installer: bool,
    tx: Sender<UpdateEvent>,
    ctx: egui::Context,
) {
    std::thread::spawn(move || {
        if !is_allowed_download_url(&download_url) {
            let _ = tx.send(UpdateEvent::DownloadError(
                "Güvenlik doğrulaması başarısız: İndirme bağlantısı resmi AnvilWrite GitHub Releases adresine ait değil."
                    .to_string(),
            ));
            ctx.request_repaint();
            return;
        }
        let agent = match build_https_agent() {
            Ok(a) => a,
            Err(e) => {
                let _ = tx.send(UpdateEvent::DownloadError(e));
                ctx.request_repaint();
                return;
            }
        };
        let resp = match agent
            .get(&download_url)
            .set("User-Agent", &format!("AnvilWrite/{}", CURRENT_VERSION))
            .call()
        {
            Ok(r) => r,
            Err(e) => {
                let _ = tx.send(UpdateEvent::DownloadError(format!("İndirme hatası: {}", e)));
                ctx.request_repaint();
                return;
            }
        };

        if !is_allowed_final_host(resp.get_url()) {
            let _ = tx.send(UpdateEvent::DownloadError(
                "Güvenlik doğrulaması başarısız: Yönlendirilen sunucu izinli GitHub etki alanında değil."
                    .to_string(),
            ));
            ctx.request_repaint();
            return;
        }

        let expected_len = resp
            .header("Content-Length")
            .and_then(|v| v.trim().parse::<u64>().ok());

        if is_setup_installer {
            let seq = UPDATE_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
            let setup_path = std::env::temp_dir().join(format!(
                "AnvilWrite-Setup-Update-{}-{}.exe",
                std::process::id(),
                seq
            ));
            let reader = resp.into_reader();
            let mut out_file = match std::fs::File::create(&setup_path) {
                Ok(f) => f,
                Err(e) => {
                    let _ = tx.send(UpdateEvent::DownloadError(format!(
                        "Kurulum dosyası yazılamadı: {}",
                        e
                    )));
                    ctx.request_repaint();
                    return;
                }
            };
            if let Err(e) = copy_bounded_installer(reader, &mut out_file, expected_len, MAX_INSTALLER_BYTES) {
                drop(out_file);
                let _ = std::fs::remove_file(&setup_path);
                let _ = tx.send(UpdateEvent::DownloadError(e));
                ctx.request_repaint();
                return;
            }
            let _ = out_file.sync_all();
            drop(out_file);
            if let Err(e) = validate_pe_installer(&setup_path) {
                let _ = std::fs::remove_file(&setup_path);
                let _ = tx.send(UpdateEvent::DownloadError(e));
                ctx.request_repaint();
                return;
            }
            match launch_elevated_setup(&setup_path) {
                Ok(()) => {
                    let _ = tx.send(UpdateEvent::InstallerLaunched);
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&setup_path);
                    let _ = tx.send(UpdateEvent::DownloadError(format!(
                        "Kurulum başlatılamadı: {}",
                        e
                    )));
                }
            }
            ctx.request_repaint();
            return;
        }

        let Ok(exe_path) = std::env::current_exe() else {
            let _ = tx.send(UpdateEvent::DownloadError(
                "Uygulama yolu alınamadı".to_string(),
            ));
            ctx.request_repaint();
            return;
        };
        let new_path = exe_path.with_extension("new.exe");
        let reader = resp.into_reader();
        let Ok(mut out_file) = std::fs::File::create(&new_path) else {
            let _ = tx.send(UpdateEvent::DownloadError(
                "Güncelleme dosyası yazılamadı".to_string(),
            ));
            ctx.request_repaint();
            return;
        };
        if let Err(e) = copy_bounded_installer(reader, &mut out_file, expected_len, MAX_INSTALLER_BYTES) {
            drop(out_file);
            let _ = std::fs::remove_file(&new_path);
            let _ = tx.send(UpdateEvent::DownloadError(e));
            ctx.request_repaint();
            return;
        }
        let _ = out_file.sync_all();
        drop(out_file);
        if let Err(e) = validate_pe_installer(&new_path) {
            let _ = std::fs::remove_file(&new_path);
            let _ = tx.send(UpdateEvent::DownloadError(e));
            ctx.request_repaint();
            return;
        }
        let old_path = exe_path.with_extension("old.exe");
        let _ = std::fs::remove_file(&old_path);
        if std::fs::rename(&exe_path, &old_path).is_err() {
            let _ = std::fs::remove_file(&new_path);
            let _ = tx.send(UpdateEvent::DownloadError(
                "Mevcut dosya değiştirilemedi".to_string(),
            ));
            ctx.request_repaint();
            return;
        }
        if std::fs::rename(&new_path, &exe_path).is_err() {
            let _ = std::fs::rename(&old_path, &exe_path);
            let _ = tx.send(UpdateEvent::DownloadError(
                "Yeni sürüm yerleştirilemedi".to_string(),
            ));
            ctx.request_repaint();
            return;
        }
        let _ = tx.send(UpdateEvent::DownloadFinished(exe_path));
        ctx.request_repaint();
    });
}

fn launch_elevated_setup(setup_path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::ffi::{c_void, OsStr};
        use std::os::windows::ffi::OsStrExt;

        const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
        const SEE_MASK_NOASYNC: u32 = 0x0000_0100;
        const SEE_MASK_FLAG_NO_UI: u32 = 0x0000_0400;
        const SW_SHOWNORMAL: i32 = 1;
        const ERROR_CANCELLED: u32 = 1223;

        #[repr(C)]
        struct ShellExecuteInfoW {
            cb_size: u32,
            f_mask: u32,
            hwnd: isize,
            lp_verb: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show: i32,
            h_inst_app: isize,
            lp_id_list: *mut c_void,
            lp_class: *const u16,
            hkey_class: isize,
            dw_hot_key: u32,
            h_icon_or_monitor: isize,
            h_process: isize,
        }

        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteExW(p_exec_info: *mut ShellExecuteInfoW) -> i32;
        }

        #[link(name = "kernel32")]
        extern "system" {
            fn GetLastError() -> u32;
            fn CloseHandle(h_object: isize) -> i32;
        }

        let verb_w: Vec<u16> = OsStr::new("runas")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let file_w: Vec<u16> = setup_path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let params_w: Vec<u16> = OsStr::new("/SILENT /CLOSEAPPLICATIONS")
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let mut sei = ShellExecuteInfoW {
            cb_size: std::mem::size_of::<ShellExecuteInfoW>() as u32,
            f_mask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            hwnd: 0,
            lp_verb: verb_w.as_ptr(),
            lp_file: file_w.as_ptr(),
            lp_parameters: params_w.as_ptr(),
            lp_directory: std::ptr::null(),
            n_show: SW_SHOWNORMAL,
            h_inst_app: 0,
            lp_id_list: std::ptr::null_mut(),
            lp_class: std::ptr::null(),
            hkey_class: 0,
            dw_hot_key: 0,
            h_icon_or_monitor: 0,
            h_process: 0,
        };

        let ok = unsafe { ShellExecuteExW(&mut sei) };
        if sei.h_process != 0 {
            unsafe {
                CloseHandle(sei.h_process);
            }
        }
        if ok != 0 && sei.h_inst_app > 32 {
            Ok(())
        } else {
            let err = unsafe { GetLastError() };
            if err == ERROR_CANCELLED {
                Err("Yönetici izni (UAC) kullanıcı tarafından iptal edildi.".to_string())
            } else {
                Err(format!(
                    "Kurulum başlatılamadı (Win32 hata: {}, hInstApp: {})",
                    err, sei.h_inst_app
                ))
            }
        }
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new(setup_path)
            .args(["/SILENT", "/CLOSEAPPLICATIONS", "/RESTARTAPPLICATIONS"])
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}
