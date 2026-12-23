//! GitHub Releases tabanlı, API kota sınırsız (403'süz) AnvilWrite Windows otomatik güncelleyici.

use semver::Version;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::Arc;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

pub const GITHUB_OWNER: &str = "mertdmrc8";
pub const GITHUB_REPO: &str = "AnvilWrite";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

fn build_https_agent() -> Result<ureq::Agent, String> {
    let tls = native_tls::TlsConnector::new()
        .map_err(|e| format!("TLS bağlantısı başlatılamadı: {}", e))?;
    Ok(ureq::AgentBuilder::new()
        .tls_connector(Arc::new(tls))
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

        if is_setup_installer {
            let setup_path = std::env::temp_dir().join("AnvilWrite-Setup-Update.exe");
            let mut reader = resp.into_reader();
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
            if let Err(e) = std::io::copy(&mut reader, &mut out_file) {
                let _ = std::fs::remove_file(&setup_path);
                let _ = tx.send(UpdateEvent::DownloadError(format!("İndirme kesildi: {}", e)));
                ctx.request_repaint();
                return;
            }
            drop(out_file);
            match launch_elevated_setup(&setup_path) {
                Ok(()) => {
                    let _ = tx.send(UpdateEvent::InstallerLaunched);
                }
                Err(e) => {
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
        let mut reader = resp.into_reader();
        let Ok(mut out_file) = std::fs::File::create(&new_path) else {
            let _ = tx.send(UpdateEvent::DownloadError(
                "Güncelleme dosyası yazılamadı".to_string(),
            ));
            ctx.request_repaint();
            return;
        };
        if let Err(e) = std::io::copy(&mut reader, &mut out_file) {
            let _ = std::fs::remove_file(&new_path);
            let _ = tx.send(UpdateEvent::DownloadError(format!("İndirme kesildi: {}", e)));
            ctx.request_repaint();
            return;
        }
        drop(out_file);
        let old_path = exe_path.with_extension("old.exe");
        let _ = std::fs::remove_file(&old_path);
        if std::fs::rename(&exe_path, &old_path).is_err() {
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

fn launch_elevated_setup(setup_path: &std::path::Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let escaped = setup_path.display().to_string().replace('\'', "''");
        let ps_cmd = format!(
            "Start-Process -FilePath '{}' -ArgumentList '/SILENT','/CLOSEAPPLICATIONS' -Verb RunAs",
            escaped
        );
        std::process::Command::new("powershell.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_cmd])
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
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
