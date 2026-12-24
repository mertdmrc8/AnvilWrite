//! Çökme ve elektrik kesintisine dayanıklı atomik dosya yazma yardımcıları.
//!
//! 1. Hedef dosya ile aynı dizinde benzersiz geçici kardeş dosya (`<ad>.tmp.<pid>.<sayaç>`) oluşturur.
//! 2. Veriyi yazar ve `File::sync_all()` ile diske boşaltır.
//! 3. Windows'ta Win32 `MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)` ile
//!    hedefi önceden silmeden atomik olarak değiştirir (non-Windows'ta `fs::rename`).
//! 4. Herhangi bir hata durumunda geçici dosyayı temizler ve hedef dosyaya dokunmaz.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Geçici dosya oluşturup kapatıldıktan sonra hedefle atomik olarak değiştirir.
pub fn write_atomic_with<F, E>(path: &Path, writer_fn: F) -> Result<(), E>
where
    F: FnOnce(&mut File) -> Result<(), E>,
    E: From<io::Error>,
{
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let base_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("anvilwrite");
    let pid = std::process::id();

    let (mut file, tmp_path) = create_unique_sibling(parent, base_name, pid)?;

    let write_res = writer_fn(&mut file);
    if let Err(e) = write_res {
        drop(file);
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }

    if let Err(e) = file.sync_all() {
        drop(file);
        let _ = fs::remove_file(&tmp_path);
        return Err(E::from(e));
    }

    // Windows'ta dosyayı taşımadan önce tanıtıcı (handle) mutlaka kapatılmalıdır.
    drop(file);

    if let Err(e) = atomic_replace(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(E::from(e));
    }

    Ok(())
}

/// Ham bayt dilimini hedef yola atomik olarak yazar.
pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    write_atomic_with(path, |file| file.write_all(data))
}

fn create_unique_sibling(parent: &Path, base_name: &str, pid: u32) -> io::Result<(File, PathBuf)> {
    for _ in 0..64 {
        let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp_name = format!(".{}.tmp.{}.{}", base_name, pid, seq);
        let tmp_path = parent.join(tmp_name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)
        {
            Ok(f) => return Ok((f, tmp_path)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "Benzersiz geçici dosya oluşturulamadı",
    ))
}

#[cfg(windows)]
fn atomic_replace(src: &Path, dst: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    const MOVEFILE_REPLACE_EXISTING: u32 = 0x0000_0001;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x0000_0008;

    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(
            lp_existing_file_name: *const u16,
            lp_new_file_name: *const u16,
            dw_flags: u32,
        ) -> i32;
    }

    let src_w: Vec<u16> = src
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let dst_w: Vec<u16> = dst
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let ok = unsafe {
        MoveFileExW(
            src_w.as_ptr(),
            dst_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok != 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(windows))]
fn atomic_replace(src: &Path, dst: &Path) -> io::Result<()> {
    fs::rename(src, dst)
}
