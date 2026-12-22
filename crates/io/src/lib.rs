//! `anvilwrite-io` — `.docx` (OOXML), `.pdf`, `.rtf`, `.txt`, `.md` ve `.html` belge giriş/çıkış motoru.

pub mod docx_reader;
pub mod docx_writer;
pub mod pdf_writer;
pub mod rtf_io;
pub mod text_formats;

use std::path::Path;

use anvilwrite_core::Document;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum IoError {
    #[error("Dosya okuma/yazma hatası: {0}")]
    Io(#[from] std::io::Error),
    #[error("ZIP arşiv hatası: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("Geçersiz belge biçimi: {0}")]
    InvalidFormat(String),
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
        "docx" => docx_writer::write_docx(doc, path),
        "pdf" => pdf_writer::write_pdf(doc, path),
        "rtf" => rtf_io::write_rtf(doc, path),
        "md" | "markdown" => text_formats::write_markdown(doc, path),
        "txt" => text_formats::write_txt(doc, path),
        "html" | "htm" => text_formats::write_printable_html(doc, path),
        _ => docx_writer::write_docx(doc, path),
    }
}
