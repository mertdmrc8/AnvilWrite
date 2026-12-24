//! `anvilwrite-io` — `.docx` (OOXML), `.pdf`, `.rtf`, `.txt`, `.md`, `.html` ve şifreli `.awdoc` belge giriş/çıkış motoru.

pub mod atomic_fs;
pub mod crypto;
pub mod docx_reader;
pub mod docx_writer;
pub mod odt_io;
pub mod pdf_writer;
pub mod rtf_io;
pub mod text_formats;

use std::fs;
use std::io::Read;
use std::path::Path;

use anvilwrite_core::Document;
use thiserror::Error;

/// Tek bir ZIP arşiv girdisi için izin verilen azami açılmış boyut (32 MiB — ZIP bombası koruması).
pub const MAX_ZIP_ENTRY_BYTES: u64 = 32 * 1024 * 1024;
/// Tek bir arşivde toplam izin verilen açılmış bayt bütçesi (128 MiB — ZIP bombası koruması).
pub const MAX_ZIP_TOTAL_BYTES: u64 = 128 * 1024 * 1024;

/// ZIP girdisini tek-girdi ve toplam arşiv bellek bütçesi sınırları dahilinde okur.
pub(crate) fn read_zip_entry_limited<R: Read>(
    entry: R,
    entry_name: &str,
    total_decompressed: &mut u64,
    entry_limit: u64,
    total_limit: u64,
) -> Result<Vec<u8>, IoError> {
    let remaining = total_limit.saturating_sub(*total_decompressed);
    let cap = entry_limit.min(remaining);
    let mut buf = Vec::new();
    entry.take(cap.saturating_add(1)).read_to_end(&mut buf)?;
    if (buf.len() as u64) > cap {
        return Err(IoError::InvalidFormat(format!(
            "Arşiv açılmış boyut sınırı aşıldı ({}): olası ZIP bombası veya bozuk belge",
            entry_name
        )));
    }
    *total_decompressed = total_decompressed.saturating_add(buf.len() as u64);
    Ok(buf)
}

#[derive(Debug, Error)]
pub enum IoError {
    #[error("Dosya okuma/yazma hatası: {0}")]
    Io(#[from] std::io::Error),
    #[error("ZIP arşiv hatası: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("Geçersiz belge biçimi: {0}")]
    InvalidFormat(String),
    #[error("Parola hatalı veya şifreli dosya bozulmuş")]
    WrongPassword,
    #[error("Şifreleme hatası: {0}")]
    Crypto(String),
}

/// Belgeyi AES-256-CTR + PBKDF2-HMAC-SHA256 + HMAC-SHA256 ile şifreli `.awdoc` olarak kaydeder.
pub fn save_encrypted_docx(doc: &Document, path: &Path, password: &str) -> Result<(), IoError> {
    let raw_docx = docx_writer::write_docx_to_bytes(doc)?;
    let encrypted = crypto::encrypt_bytes(&raw_docx, password)?;
    atomic_fs::write_atomic(path, &encrypted)?;
    Ok(())
}

/// Şifreli `.awdoc` dosyasını parola ile doğrular, çözer ve `Document` olarak açar.
pub fn open_encrypted_docx(path: &Path, password: &str) -> Result<Document, IoError> {
    let encrypted = fs::read(path)?;
    let raw_docx = crypto::decrypt_bytes(&encrypted, password)?;
    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Şifreli Belge");
    docx_reader::read_docx_from_bytes(&raw_docx, title)
}

/// Dosya uzantısına göre belgeyi açar (`.docx`, `.rtf`, `.md`, `.txt`).
pub fn open_document(path: &Path) -> Result<Document, IoError> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "docx" => docx_reader::read_docx(path),
        "odt" => odt_io::read_odt(path),
        "rtf" => rtf_io::read_rtf(path),
        "md" | "markdown" => text_formats::read_markdown(path),
        "txt" | "log" | "csv" | "json" | "rs" | "toml" => text_formats::read_txt(path),
        other => Err(IoError::InvalidFormat(format!(
            "Desteklenmeyen dosya uzantısı: .{}",
            other
        ))),
    }
}

/// Dosya uzantısına göre belgeyi kaydeder (`.docx`, `.pdf`, `.rtf`, `.md`, `.txt`, `.html`).
pub fn save_document(doc: &Document, path: &Path) -> Result<(), IoError> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("docx")
        .to_ascii_lowercase();
    match ext.as_str() {
        "awdoc" => Err(IoError::InvalidFormat(
            "Şifreli .awdoc dosyası düz metin olarak kaydedilemez; Parola ile Kaydet kullanın."
                .to_string(),
        )),
        "docx" => docx_writer::write_docx(doc, path),
        "odt" => odt_io::write_odt(doc, path),
        "pdf" => pdf_writer::write_pdf(doc, path),
        "rtf" => rtf_io::write_rtf(doc, path),
        "md" | "markdown" => text_formats::write_markdown(doc, path),
        "txt" => text_formats::write_txt(doc, path),
        "html" | "htm" => text_formats::write_printable_html(doc, path),
        _ => docx_writer::write_docx(doc, path),
    }
}
