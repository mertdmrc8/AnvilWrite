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

#[cfg(test)]
mod round7_tests {
    use super::*;
    use anvilwrite_core::{
        Alignment, Block, ColorRgb, ImageBlock, ImageBorderStyle, ImagePositionMode, ListKind,
        ParagraphStyle, TableBlock, Watermark,
    };
    use std::io::{Read, Write};

    #[test]
    fn test_round7_toc_gating_docx_html_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = Document::new_blank("R7 TOC Gate", "Calibri", 11.0);
        doc.blocks.clear();
        doc.push_paragraph("Fatura Özeti", ParagraphStyle::Heading1);
        doc.push_paragraph("Toplam\t1500", ParagraphStyle::Normal);
        assert!(!doc.is_toc_entry_at(1), "Sıradan 'Toplam\\t1500' satırı TOC sayılmamalı!");

        let docx_p = dir.path().join("plain_tab.docx");
        docx_writer::write_docx(&doc, &docx_p).unwrap();
        let mut z = zip::ZipArchive::new(std::fs::File::open(&docx_p).unwrap()).unwrap();
        let mut xml = String::new();
        z.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
        assert!(!xml.contains("TOC \\o"), "Sıradan sekme satırı DOCX TOC alanına çevrilmemeli!");
        assert!(!xml.contains("w:leader=\"dot\""), "Sıradan sekme satırına TOC noktalı lider eklenmemeli!");

        let html_p = dir.path().join("plain_tab.html");
        text_formats::write_printable_html(&doc, &html_p).unwrap();
        let html = std::fs::read_to_string(&html_p).unwrap();
        assert!(!html.contains("border-bottom:1.2px dotted"), "Sıradan satır HTML'de TOC olmamalı!");
        assert!(html.contains("Toplam") && html.contains("1500"));

        let pdf_p = dir.path().join("plain_tab.pdf");
        pdf_writer::write_pdf(&doc, &pdf_p).unwrap();
        let pdf_str = String::from_utf8_lossy(&std::fs::read(&pdf_p).unwrap()).into_owned();
        assert!(!pdf_str.contains("(. . . "), "Sıradan satır PDF'de TOC noktalı lideri üretmemeli!");
    }

    #[test]
    fn test_round7_docx_txbx_table_change_tracking_watermark_and_multilevel_list() {
        let dir = tempfile::tempdir().unwrap();

        let custom_docx = dir.path().join("txbx_changes_list.docx");
        {
            let file = std::fs::File::create(&custom_docx).unwrap();
            let mut z = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            z.start_file("[Content_Types].xml", opts).unwrap();
            z.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/></Types>"#).unwrap();
            z.start_file("word/numbering.xml", opts).unwrap();
            z.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:abstractNum w:abstractNumId="5"><w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl><w:lvl w:ilvl="1"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum><w:num w:numId="9"><w:abstractNumId w:val="5"/></w:num></w:numbering>"#).unwrap();
            z.start_file("word/document.xml", opts).unwrap();
            z.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:p><w:pPr><w:jc w:val="center"/><w:pPrChange w:id="1" w:author="Old"><w:pPr><w:jc w:val="right"/></w:pPr></w:pPrChange></w:pPr><w:r><w:rPr><w:b/><w:rPrChange w:id="2" w:author="Old"><w:rPr><w:b w:val="0"/></w:rPr></w:rPrChange></w:rPr><w:t>Guncel</w:t></w:r><w:del w:id="3" w:author="Old"><w:r><w:delText>Silinmis</w:delText><w:t>SilinmisT</w:t></w:r></w:del></w:p>
<w:p><w:r><w:t>Dis metin</w:t></w:r><w:txbxContent><w:tbl><w:tr><w:tc><w:p><w:r><w:t>KutuHucre1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>KutuHucre2</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:txbxContent></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="9"/></w:numPr></w:pPr><w:r><w:t>Seviye0</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="9"/></w:numPr></w:pPr><w:r><w:t>Seviye1</w:t></w:r></w:p>
</w:body></w:document>"#).unwrap();
            z.finish().unwrap();
        }
        let parsed = docx_reader::read_docx(&custom_docx).unwrap();
        let p0 = parsed.blocks[0].as_paragraph().unwrap();
        assert_eq!(p0.alignment, Alignment::Center, "pPrChange mevcut hizalamayı ezmemeli!");
        assert!(p0.runs[0].style.bold, "rPrChange mevcut kalın biçimini ezmemeli!");
        assert_eq!(p0.plain_text(), "Guncel", "<w:del> içeriği gövdeye girmemeli!");

        let tbl = parsed
            .blocks
            .iter()
            .find_map(|b| b.as_table())
            .expect("<w:txbxContent> içindeki tablo korunmalı!");
        assert_eq!(tbl.rows[0][0].text, "KutuHucre1");
        assert_eq!(tbl.rows[0][1].text, "KutuHucre2");

        let lvl0 = parsed
            .blocks
            .iter()
            .filter_map(|b| b.as_paragraph())
            .find(|p| p.plain_text() == "Seviye0")
            .unwrap();
        let lvl1 = parsed
            .blocks
            .iter()
            .filter_map(|b| b.as_paragraph())
            .find(|p| p.plain_text() == "Seviye1")
            .unwrap();
        assert_eq!(lvl0.list_kind, ListKind::Numbered);
        assert_eq!(lvl1.list_kind, ListKind::Bullet);

        let mut wm_doc = Document::new_blank("Filigran Test", "Calibri", 11.0);
        wm_doc.page_setup.header_text = "Rapor — Sayfa {{SAYFA}} / {{TOPLAM_SAYFA}}".to_string();
        wm_doc.page_setup.footer_text = "Gizli — {{SAYFA}}/{{TOPLAM_SAYFA}}".to_string();
        wm_doc.page_setup.watermark = Some(Watermark::preset("TASLAK"));
        let wm_path = dir.path().join("wm_hf_roundtrip.docx");
        docx_writer::write_docx(&wm_doc, &wm_path).unwrap();
        let wm_re = docx_reader::read_docx(&wm_path).unwrap();
        assert_eq!(wm_re.page_setup.header_text, "Rapor — Sayfa {{SAYFA}} / {{TOPLAM_SAYFA}}");
        assert_eq!(wm_re.page_setup.footer_text, "Gizli — {{SAYFA}}/{{TOPLAM_SAYFA}}");
        assert_eq!(
            wm_re.page_setup.watermark.as_ref().map(|w| w.text.as_str()),
            Some("TASLAK")
        );
    }

    #[test]
    fn test_round7_odt_malformed_xml_nested_table_and_repeated_columns() {
        let dir = tempfile::tempdir().unwrap();

        let bad_odt = dir.path().join("malformed.odt");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&bad_odt).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            z.start_file("content.xml", opts).unwrap();
            z.write_all(b"<office:document-content><office:body><text:p>Bozuk</office:body>").unwrap();
            z.finish().unwrap();
        }
        assert!(
            odt_io::read_odt(&bad_odt).is_err(),
            "Bozuk ODT XML'i InvalidFormat hatası döndürmeli!"
        );

        let nested_odt = dir.path().join("nested_rep.odt");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&nested_odt).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            z.start_file("content.xml", opts).unwrap();
            z.write_all(br#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0">
<office:body><office:text>
<table:table>
  <table:table-row>
    <table:table-cell><text:p>DisA</text:p><table:table><table:table-row><table:table-cell><text:p>Ic1</text:p></table:table-cell><table:table-cell><text:p>Ic2</text:p></table:table-cell></table:table-row></table:table></table:table-cell>
    <table:table-cell table:number-columns-repeated="3"><text:p>Tekrar</text:p></table:table-cell>
  </table:table-row>
  <table:table-row>
    <table:table-cell><text:p>Satir2A</text:p></table:table-cell>
    <table:table-cell table:number-columns-repeated="2"/>
    <table:table-cell><text:p>Satir2D</text:p></table:table-cell>
  </table:table-row>
</table:table>
</office:text></office:body></office:document-content>"#).unwrap();
            z.finish().unwrap();
        }
        let odt_doc = odt_io::read_odt(&nested_odt).unwrap();
        let tbl = odt_doc.blocks.iter().find_map(|b| b.as_table()).expect("Dış tablo korunmalı!");
        assert_eq!(tbl.rows.len(), 2);
        assert_eq!(tbl.col_count(), 4);
        assert!(tbl.rows[0][0].text.contains("DisA") && tbl.rows[0][0].text.contains("Ic1 | Ic2"));
        assert_eq!(tbl.rows[0][1].text, "Tekrar");
        assert_eq!(tbl.rows[0][2].text, "Tekrar");
        assert_eq!(tbl.rows[0][3].text, "Tekrar");
        assert_eq!(tbl.rows[1][0].text, "Satir2A");
        assert_eq!(tbl.rows[1][1].text, "");
        assert_eq!(tbl.rows[1][2].text, "");
        assert_eq!(tbl.rows[1][3].text, "Satir2D");
    }

    #[test]
    fn test_round7_rotated_image_pdf_bmp_docx_transcode_dropcap_and_split_table_vmerge() {
        let dir = tempfile::tempdir().unwrap();
        let img = image::RgbImage::from_pixel(4, 2, image::Rgb([24, 90, 189]));
        let mut bmp_bytes = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut std::io::Cursor::new(&mut bmp_bytes), image::ImageFormat::Bmp)
            .unwrap();

        let mut doc = Document::new_blank("R7 ImgTbl", "Calibri", 11.0);
        doc.blocks.clear();
        doc.push_paragraph("istanbul boğazı eşsizdir.", ParagraphStyle::Normal);
        doc.blocks[0].as_paragraph_mut().unwrap().drop_cap = true;
        let img_id = doc.alloc_id();
        doc.blocks.push(Block::Image(ImageBlock {
            id: img_id,
            filename: "test.bmp".to_string(),
            mime: "image/bmp".to_string(),
            bytes: bmp_bytes,
            width_pt: 100.0,
            height_pt: 200.0,
            alignment: Alignment::Left,
            caption: String::new(),
            position_mode: ImagePositionMode::Inline,
            pos_x_pt: 0.0,
            pos_y_pt: 0.0,
            lock_aspect: true,
            border_style: ImageBorderStyle::None,
            border_color: ColorRgb::new(0, 0, 0),
            corner_radius_pt: 0.0,
            drop_shadow: false,
            flip_horizontal: false,
            flip_vertical: false,
            rotation_deg: 90,
            opacity: 1.0,
        }));

        // 1. PDF: 90° döndürülmüş görselde çift takas OLMAMALI (100x200)
        let pdf_p = dir.path().join("rot_img.pdf");
        pdf_writer::write_pdf(&doc, &pdf_p).unwrap();
        let pdf_str = String::from_utf8_lossy(&std::fs::read(&pdf_p).unwrap()).into_owned();
        assert!(
            pdf_str.contains("100.00 0 0 200.00 "),
            "90° döndürülmüş görsel PDF'de çift takas yapmadan 100x200 çizilmeli!"
        );

        // 2. DOCX: BMP görseli gerçek PNG baytlarına dönüştürülmüş + dropCap framePr + roundtrip
        let docx_p = dir.path().join("bmp_dropcap.docx");
        docx_writer::write_docx(&doc, &docx_p).unwrap();
        let mut z = zip::ZipArchive::new(std::fs::File::open(&docx_p).unwrap()).unwrap();
        let mut media = Vec::new();
        z.by_name("word/media/image1.png").unwrap().read_to_end(&mut media).unwrap();
        assert!(media.starts_with(b"\x89PNG\r\n\x1a\n"), "BMP görseli DOCX'te geçerli PNG'ye dönüştürülmeli!");
        let mut xml = String::new();
        z.by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
        assert!(xml.contains(r#"<w:framePr w:dropCap="drop" w:lines="3"/>"#));
        let reopened = docx_reader::read_docx(&docx_p).unwrap();
        assert!(reopened.blocks[0].as_paragraph().unwrap().drop_cap);

        // 3. HTML: drop-cap CSS sınıfı
        let html_p = dir.path().join("dropcap.html");
        text_formats::write_printable_html(&doc, &html_p).unwrap();
        let html = std::fs::read_to_string(&html_p).unwrap();
        assert!(html.contains(".drop-cap::first-letter") && html.contains("class=\"drop-cap\""));

        // 4. PDF: Sayfa bölünmesine yayılan dikey birleştirilmiş tablo hücresi 2. sayfada kenarlık çizmeli!
        let mut tdoc = Document::new_blank("R7 SplitTbl", "Calibri", 11.0);
        tdoc.blocks.clear();
        let mut tbl = TableBlock::new(tdoc.alloc_id(), 40, 2);
        tbl.rows[0][0].text = "UzunDikey".into();
        for r in 1..40 {
            tbl.rows[r][1].text = format!("Satir {}", r);
        }
        for _ in 1..40 {
            assert!(tbl.merge_down(0, 0));
        }
        tdoc.blocks.push(Block::Table(tbl));
        let spdf = dir.path().join("split_vmerge.pdf");
        pdf_writer::write_pdf(&tdoc, &spdf).unwrap();
        let spdf_str = String::from_utf8_lossy(&std::fs::read(&spdf).unwrap()).into_owned();
        assert!(spdf_str.contains("Satir 39"));
        assert!(spdf_str.contains("/Count 2"), "40 satırlık tablo 2 sayfaya bölünmeli!");
    }
}
