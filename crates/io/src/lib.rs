//! `anvilwrite-io` — `.docx`/`.docm`/`.dotx`/`.dotm`, `.doc`, `.odt`, `.rtf`, `.html`/`.mht`, `.xml` (WordML), `.udf` (UYAP), `.pdf`, `.txt`, `.md` ve şifreli `.awdoc` belge giriş/çıkış motoru.

pub mod atomic_fs;
pub mod crypto;
pub mod docx_reader;
pub mod docx_writer;
pub mod odt_io;
pub mod pdf_ttf;
pub mod pdf_writer;
pub mod rich_clipboard;
pub mod rtf_io;
pub mod text_formats;
pub mod word_compat_reader;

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
    const MAX_ENCRYPTED_FILE_BYTES: u64 = 128 * 1024 * 1024;
    if fs::metadata(path)?.len() > MAX_ENCRYPTED_FILE_BYTES {
        return Err(IoError::InvalidFormat(
            "Şifreli belge 128 MB güvenlik sınırını aşıyor.".to_string(),
        ));
    }
    let encrypted = fs::read(path)?;
    let raw_docx = crypto::decrypt_bytes(&encrypted, password)?;
    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Şifreli Belge");
    docx_reader::read_docx_from_bytes(&raw_docx, title)
}

/// Dosya başlığının ilk 4 KiB baytını okuyarak içerik türünü tespit eder (maskeli uzantılar için).
fn sniff_file_format(path: &Path) -> Result<word_compat_reader::SniffedFormat, IoError> {
    let mut f = fs::File::open(path)?;
    let mut head = [0u8; 4096];
    let n = f.read(&mut head)?;
    Ok(word_compat_reader::sniff_header_bytes(&head[..n]))
}

/// Dosya uzantısı ve içerik imzasına göre belgeyi açar
/// (`.docx`, `.docm`, `.dotx`, `.dotm`, `.doc`, `.odt`, `.rtf`, `.htm`/`.html`, `.mht`/`.mhtml`, `.xml`, `.udf`, `.md`, `.txt`).
pub fn open_document(path: &Path) -> Result<Document, IoError> {
    use word_compat_reader::SniffedFormat;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "docx" | "docm" | "dotx" | "dotm" => match sniff_file_format(path)? {
            SniffedFormat::Rtf => rtf_io::read_rtf(path),
            SniffedFormat::Ole2 => word_compat_reader::read_ole2_doc(path),
            SniffedFormat::Html | SniffedFormat::Mhtml => {
                word_compat_reader::read_html_or_mhtml(path)
            }
            SniffedFormat::WordMlXml => word_compat_reader::read_wordml(path),
            _ => docx_reader::read_docx(path),
        },
        "doc" => match sniff_file_format(path)? {
            SniffedFormat::Zip => docx_reader::read_docx(path)
                .or_else(|_| word_compat_reader::read_udf(path))
                .or_else(|_| odt_io::read_odt(path)),
            SniffedFormat::Rtf => rtf_io::read_rtf(path),
            SniffedFormat::Html | SniffedFormat::Mhtml => {
                word_compat_reader::read_html_or_mhtml(path)
            }
            SniffedFormat::WordMlXml => word_compat_reader::read_wordml(path),
            SniffedFormat::Ole2 => word_compat_reader::read_ole2_doc(path),
            SniffedFormat::Unknown => Err(IoError::InvalidFormat(
                "Geçersiz veya bozuk .doc belgesi (tanınan Word/RTF/HTML/ZIP başlığı bulunamadı)."
                    .to_string(),
            )),
        },
        "udf" => word_compat_reader::read_udf(path),
        "odt" => odt_io::read_odt(path),
        "rtf" => match sniff_file_format(path)? {
            SniffedFormat::Zip => docx_reader::read_docx(path),
            SniffedFormat::Ole2 => word_compat_reader::read_ole2_doc(path),
            SniffedFormat::Html | SniffedFormat::Mhtml => {
                word_compat_reader::read_html_or_mhtml(path)
            }
            SniffedFormat::WordMlXml => word_compat_reader::read_wordml(path),
            _ => rtf_io::read_rtf(path),
        },
        "htm" | "html" | "mht" | "mhtml" => match sniff_file_format(path)? {
            SniffedFormat::Rtf => rtf_io::read_rtf(path),
            SniffedFormat::WordMlXml => word_compat_reader::read_wordml(path),
            _ => word_compat_reader::read_html_or_mhtml(path),
        },
        "xml" => match sniff_file_format(path)? {
            SniffedFormat::WordMlXml => word_compat_reader::read_wordml(path),
            SniffedFormat::Html | SniffedFormat::Mhtml => {
                word_compat_reader::read_html_or_mhtml(path)
            }
            _ => word_compat_reader::read_wordml(path).or_else(|_| text_formats::read_txt(path)),
        },
        "md" | "markdown" => text_formats::read_markdown(path),
        "txt" | "log" | "csv" | "json" | "rs" | "toml" => text_formats::read_txt(path),
        other => Err(IoError::InvalidFormat(format!(
            "Desteklenmeyen dosya uzantısı: .{}",
            other
        ))),
    }
}

/// Doğrudan üzerine yazılamayan (yalnızca içe aktarma veya şablon) dosya uzantısı mı?
pub fn is_import_only_or_template_ext(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "doc" | "docm" | "dotx" | "dotm" | "udf" | "xml" | "mht" | "mhtml"
    )
}

/// Dosya uzantısına göre belgeyi kaydeder (`.docx`, `.odt`, `.pdf`, `.rtf`, `.md`, `.txt`, `.html`).
/// İçe aktarma/şablon biçimlerini (`.doc`, `.docm`, `.dotx`, `.dotm`, `.udf`, `.xml`, `.mht`, `.mhtml`)
/// ve şifreli `.awdoc` dosyalarını asla yanlışlıkla `.docx` ile ezmez.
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
        e if is_import_only_or_template_ext(e) => Err(IoError::InvalidFormat(format!(
            ".{} biçimi doğrudan üzerine yazılamaz; lütfen Farklı Kaydet ile .docx, .odt, .rtf, .pdf, .html, .md veya .txt olarak kaydedin.",
            e
        ))),
        "docx" => docx_writer::write_docx(doc, path),
        "odt" => odt_io::write_odt(doc, path),
        "pdf" => pdf_writer::write_pdf(doc, path),
        "rtf" => rtf_io::write_rtf(doc, path),
        "md" | "markdown" => text_formats::write_markdown(doc, path),
        "txt" => text_formats::write_txt(doc, path),
        "html" | "htm" => text_formats::write_printable_html(doc, path),
        other => Err(IoError::InvalidFormat(format!(
            "Desteklenmeyen kayıt dosya uzantısı: .{}",
            other
        ))),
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
            bytes: std::sync::Arc::new(bmp_bytes),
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

    #[test]
    fn test_round8_docx_empty_p_multiline_cells_comment_date_odt_large_merged_table_and_pdf_dropcap() {
        let dir = tempfile::tempdir().unwrap();

        // 1. DOCX okuyucu kendi kapanan `<w:p/>` boş paragraflarını kaybetmemeli!
        let empty_p_docx = dir.path().join("empty_p.docx");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&empty_p_docx).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            z.start_file("[Content_Types].xml", opts).unwrap();
            z.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/></Types>"#).unwrap();
            z.start_file("word/document.xml", opts).unwrap();
            z.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Ust</w:t></w:r></w:p><w:p/><w:p><w:r><w:t>Alt</w:t></w:r></w:p></w:body></w:document>"#).unwrap();
            z.finish().unwrap();
        }
        let parsed = docx_reader::read_docx(&empty_p_docx).unwrap();
        assert_eq!(parsed.blocks.len(), 3, "Boş <w:p/> paragrafı korunmalı!");
        assert_eq!(parsed.blocks[0].as_paragraph().unwrap().plain_text(), "Ust");
        assert_eq!(parsed.blocks[1].as_paragraph().unwrap().plain_text(), "");
        assert_eq!(parsed.blocks[2].as_paragraph().unwrap().plain_text(), "Alt");

        // 2. DOCX yazıcı: çok satırlı birleşik tablo hücresi <w:br/> üretmeli ve yorum tarihini UTF-8 güvenli ISO-8601 korumalı!
        let mut doc = Document::new_blank("R8 Docx", "Calibri", 11.0);
        let p0_id = doc.blocks[0].as_paragraph().unwrap().id;
        doc.add_comment(p0_id, "Yazar".into(), "25.12.2026 14:30".into(), "Satir1\nSatir2".into());
        doc.add_comment(p0_id, "Turkce".into(), "2026-12-1ğ".into(), "UTF-8 sınır testi".into());
        doc.add_comment(p0_id, "Bozuk".into(), "test-aa-bb".into(), "Geçersiz tarih".into());
        doc.add_comment(p0_id, "IsoTam".into(), "2026-12-24T09:15:30Z".into(), "ISO".into());
        let tidx = doc.insert_table_after(0, 2, 2);
        let tbl = doc.blocks[tidx].as_table_mut().unwrap();
        tbl.rows[0][0].text = "A1".into();
        tbl.rows[1][0].text = "A2".into();
        assert!(tbl.merge_down(0, 0));
        let ml_docx = dir.path().join("multiline_cell.docx");
        docx_writer::write_docx(&doc, &ml_docx).unwrap();
        let mut z = zip::ZipArchive::new(std::fs::File::open(&ml_docx).unwrap()).unwrap();
        let mut doc_xml = String::new();
        z.by_name("word/document.xml").unwrap().read_to_string(&mut doc_xml).unwrap();
        assert!(doc_xml.contains("<w:br/>"), "Çok satırlı tablo hücresi <w:br/> üretmeli!");
        let mut com_xml = String::new();
        z.by_name("word/comments.xml").unwrap().read_to_string(&mut com_xml).unwrap();
        assert!(com_xml.contains("w:date=\"2026-12-25T14:30:00Z\""));
        assert!(com_xml.contains("w:date=\"2026-12-24T09:15:30Z\""));
        assert!(!com_xml.contains("test-aa-bb") && !com_xml.contains("2026-12-1ğ"));
        assert_eq!(com_xml.matches("w:date=\"2026-12-22T12:00:00Z\"").count(), 2);
        assert!(com_xml.contains("<w:br/>"));
        let reopened = docx_reader::read_docx(&ml_docx).unwrap();
        let rt_tbl = reopened.blocks.iter().find_map(|b| b.as_table()).unwrap();
        assert_eq!(rt_tbl.rows[0][0].text, "A1\nA2");

        // 3. ODT: >50 satırlı (65 satır) ve birleşik hücreli (covered-table-cell) tablo kayıpsız gidiş-dönüş yapmalı!
        let mut odt_doc = Document::new_blank("R8 ODT", "Calibri", 11.0);
        odt_doc.blocks.clear();
        let mut big_tbl = TableBlock::new(odt_doc.alloc_id(), 3, 3);
        big_tbl.rows[0][0].text = "Birlestirilmis".into();
        big_tbl.rows[0][2].text = "SagBaslik".into();
        assert!(big_tbl.merge_right(0, 0));
        for r in 3..65 {
            big_tbl.add_row();
            big_tbl.rows[r][0].text = format!("R{}", r);
            big_tbl.rows[r][2].text = format!("C2_{}", r);
        }
        odt_doc.blocks.push(Block::Table(big_tbl));
        let odt_p = dir.path().join("big_merged.odt");
        odt_io::write_odt(&odt_doc, &odt_p).unwrap();
        let odt_re = odt_io::read_odt(&odt_p).unwrap();
        let odt_tbl = odt_re.blocks.iter().find_map(|b| b.as_table()).unwrap();
        assert_eq!(odt_tbl.rows.len(), 65, "65 satırlı ODT tablosu 50'de kırpılmamalı!");
        assert_eq!(odt_tbl.rows[0][0].col_span, 2);
        assert!(odt_tbl.rows[0][1].merged_hidden);
        assert_eq!(odt_tbl.rows[0][2].text, "SagBaslik", "covered-table-cell sonrası sütun kaymamalı!");
        assert_eq!(odt_tbl.rows[64][2].text, "C2_64");

        // 4. PDF: 1 satırlık Drop Cap paragrafı ile sonraki paragraf çakışmamalı + 1 noktalı Line grafik çizilmeli!
        let mut pdoc = Document::new_blank("R8 PDF", "Calibri", 11.0);
        pdoc.blocks.clear();
        let i0 = pdoc.push_paragraph("Kısa.", ParagraphStyle::Normal);
        pdoc.blocks[i0].as_paragraph_mut().unwrap().drop_cap = true;
        pdoc.push_paragraph("SonrakiSatir", ParagraphStyle::Normal);
        let ch_idx = pdoc.insert_chart_after(1, anvilwrite_core::ChartKind::Line);
        if let Some(ch) = pdoc.blocks[ch_idx].as_chart_mut() {
            ch.categories = vec!["Tek".into()];
            ch.values = vec![42.0];
        }
        let pdf_p = dir.path().join("r8_dropcap_line.pdf");
        pdf_writer::write_pdf(&pdoc, &pdf_p).unwrap();
        let pdf_s = String::from_utf8_lossy(&std::fs::read(&pdf_p).unwrap()).into_owned();
        assert!(pdf_s.contains("(SonrakiSatir)"));
        assert!(pdf_s.contains("5.0 5.0 re f"), "1 noktalı çizgi grafik işaretçisi görünür olmalı!");
        // 1 noktalı çizgi grafik X ekseni etiketi de işaretçiyle aynı ortalanmış X koordinatını kullanmalı!
        let marker_x: f32 = pdf_s
            .lines()
            .find_map(|l| {
                let idx = l.find("5.0 5.0 re f")?;
                let prefix = l[..idx].trim_end();
                let mut toks = prefix.split_whitespace().rev();
                let _y = toks.next()?;
                let x = toks.next()?.parse::<f32>().ok()?;
                Some(x + 2.5)
            })
            .expect("1 noktalı işaretçi koordinatı bulunamadı");
        let label_x: f32 = pdf_s
            .lines()
            .find_map(|l| {
                let idx = l.find(" Td (Tek) Tj")?;
                let prefix = l[..idx].trim_end();
                let mut toks = prefix.split_whitespace().rev();
                let _y = toks.next()?;
                toks.next()?.parse::<f32>().ok()
            })
            .expect("1 noktalı X ekseni etiketi bulunamadı");
        assert!(
            (marker_x - (label_x + 10.0)).abs() < 1.0,
            "1 noktalı çizgi grafik etiketi ortalanmalı: marker_x={:.2}, label_x={:.2}",
            marker_x,
            label_x
        );
    }

    #[test]
    fn test_v312_docx_endnotes_xml_rich_clipboard_pdf_ttf_multirun_links_page_footnotes_and_tblheader() {
        let dir = tempfile::tempdir().unwrap();

        // 1. Gerçek OOXML `word/endnotes.xml` çift yönlü gidiş-dönüş (gövde paragrafına düzleştirilmeden!)
        let mut doc = Document::new_blank("v312 Endnotes & Table", "Calibri", 11.0);
        doc.blocks.clear();
        let p0 = doc.push_paragraph("Birinci sayfa metni.", ParagraphStyle::Normal);
        let p0_id = doc.blocks[p0].as_paragraph().unwrap().id;
        doc.add_footnote(p0_id, "Sayfa 1 alt dipnotu — ĞğİıŞş".into());
        doc.add_endnote(p0, "Gerçek OOXML sonnot metni — ÇçÖöÜü".into());
        doc.insert_page_break_after(p0);
        let p2 = doc.push_paragraph("İkinci sayfa metni.", ParagraphStyle::Normal);
        let p2_id = doc.blocks[p2].as_paragraph().unwrap().id;
        doc.add_footnote(p2_id, "Sayfa 2 kendi alt dipnotu".into());

        // Özel sütun genişlikleri + `w:tblHeader` (header_row) gidiş-dönüşü
        let t_idx = doc.insert_table_after(p2, 3, 3);
        {
            let tbl = doc.blocks[t_idx].as_table_mut().unwrap();
            tbl.header_row = true;
            tbl.rows[0][0].text = "BaslikSutun1".into();
            tbl.rows[0][1].text = "BaslikSutun2".into();
            tbl.rows[0][2].text = "BaslikSutun3".into();
            assert!(tbl.adjust_col_divider(0, 0.20));
            for r in 3..42 {
                tbl.add_row();
                tbl.rows[r][0].text = format!("Veri {}", r);
            }
        }

        let docx_p = dir.path().join("v312_endnotes_table.docx");
        docx_writer::write_docx(&doc, &docx_p).unwrap();
        {
            let mut z = zip::ZipArchive::new(std::fs::File::open(&docx_p).unwrap()).unwrap();
            let mut ct = String::new();
            z.by_name("[Content_Types].xml").unwrap().read_to_string(&mut ct).unwrap();
            assert!(ct.contains("word/endnotes.xml"), "[Content_Types].xml endnotes.xml içermeli!");
            let mut en_xml = String::new();
            z.by_name("word/endnotes.xml").unwrap().read_to_string(&mut en_xml).unwrap();
            assert!(en_xml.contains("<w:endnotes") && en_xml.contains("Gerçek OOXML sonnot metni"));
            let mut d_xml = String::new();
            z.by_name("word/document.xml").unwrap().read_to_string(&mut d_xml).unwrap();
            assert!(d_xml.contains("<w:endnoteReference w:id=\"1\"/>"));
            assert!(!d_xml.contains(">SONNOTLAR<"), "Sonnotlar artık gövde paragrafına düzleştirilmemeli!");
            assert!(d_xml.contains("<w:tblHeader/>"));
        }
        let reopened = docx_reader::read_docx(&docx_p).unwrap();
        assert_eq!(reopened.endnotes.len(), 1, "word/endnotes.xml doc.endnotes içine okunmalı!");
        assert!(reopened.endnotes[0].text.contains("Gerçek OOXML sonnot metni"));
        let rt_tbl = reopened.blocks.iter().find_map(|b| b.as_table()).unwrap();
        assert!(rt_tbl.header_row, "w:tblHeader korunmalı!");
        let rt_w = rt_tbl.normalized_col_widths();
        assert!(rt_w[0] > rt_w[1] + 0.15, "w:gridCol sütun genişlikleri korunmalı: {:?}", rt_w);
        assert_eq!(p0_id, doc.blocks[0].as_paragraph().unwrap().id);

        // 2. Zengin Pano (CF_HTML + RTF): başlık, kalın, italik, liste, güvenli köprü ve XSS filtresi
        let cf_html = "Version:0.9\r\n<html><body><!--StartFragment--><h1>Başlık Şğİı</h1><p>Normal <strong>Kalın</strong> ve <em>İtalik</em> <a href=\"https://anvilwrite.dev\">Bağlantı</a> <a href=\"javascript:alert(1)\">Zararlı</a></p><script>evil()</script><ul><li>Madde Bir</li></ul><!--EndFragment--></body></html>";
        let html_paras = rich_clipboard::parse_rich_html_fragment(cf_html, "Calibri", 11.0);
        assert_eq!(html_paras.len(), 3);
        assert_eq!(html_paras[0].style, ParagraphStyle::Heading1);
        assert_eq!(html_paras[0].plain_text(), "Başlık Şğİı");
        assert!(html_paras[1].runs.iter().any(|r| r.style.bold && r.text.contains("Kalın")));
        assert!(html_paras[1].runs.iter().any(|r| r.style.italic && r.text.contains("İtalik")));
        assert!(html_paras[1].runs.iter().any(|r| r.style.hyperlink.as_deref() == Some("https://anvilwrite.dev")));
        assert!(!html_paras[1].runs.iter().any(|r| r.style.hyperlink.as_deref().map(|u| u.starts_with("javascript")).unwrap_or(false)));
        assert!(!html_paras.iter().any(|p| p.plain_text().contains("evil")));
        assert_eq!(html_paras[2].list_kind, anvilwrite_core::ListKind::Bullet);

        let exported_cf = rich_clipboard::export_paragraphs_to_cf_html(&html_paras);
        assert!(exported_cf.starts_with("Version:0.9") && exported_cf.contains("<!--StartFragment-->"));
        let roundtrip_html = rich_clipboard::parse_rich_html_fragment(&exported_cf, "Calibri", 11.0);
        assert_eq!(roundtrip_html.len(), 3);
        assert!(roundtrip_html[1].runs.iter().any(|r| r.style.bold && r.text.contains("Kalın")));

        let sample_rtf = br"{\rtf1\ansi\ansicpg1254 {\b Kalin Metin} ve {\i Italik}}";
        let rtf_paras = rich_clipboard::parse_rich_rtf_fragment(sample_rtf);
        assert_eq!(rtf_paras.len(), 1);
        assert!(rtf_paras[0].runs.iter().any(|r| r.style.bold && r.text.contains("Kalin")));

        // 3. PDF: Gömülü TrueType alt-küme + çoklu-run biçim/renk/üst-simge + tıklanabilir köprü + sayfa altı dipnot + tekrarlanan tablo başlığı!
        let mut pdoc = doc.clone();
        let multi_idx = pdoc.push_paragraph("", ParagraphStyle::Normal);
        if let Some(mp) = pdoc.blocks[multi_idx].as_paragraph_mut() {
            mp.runs.clear();
            let mut st_norm = anvilwrite_core::TextStyle::with_defaults("Calibri", 11.0);
            mp.runs.push(anvilwrite_core::TextRun::new("Normal ", st_norm.clone()));
            let mut st_bold = st_norm.clone();
            st_bold.bold = true;
            st_bold.color = Some(anvilwrite_core::ColorRgb::new(220, 38, 38));
            mp.runs.push(anvilwrite_core::TextRun::new("KırmızıKalın ", st_bold));
            let mut st_sup = st_norm.clone();
            st_sup.superscript = true;
            mp.runs.push(anvilwrite_core::TextRun::new("2 ", st_sup));
            st_norm.hyperlink = Some("https://anvilwrite.dev".into());
            mp.runs.push(anvilwrite_core::TextRun::new("AnvilLink", st_norm));
        }
        let pdf_p = dir.path().join("v312_rich_ttf.pdf");
        pdf_writer::write_pdf(&pdoc, &pdf_p).unwrap();
        let pdf_s = String::from_utf8_lossy(&std::fs::read(&pdf_p).unwrap()).into_owned();
        assert!(pdf_s.contains("/Subtype /Link") && pdf_s.contains("/URI (https://anvilwrite.dev)"), "PDF tıklanabilir köprü ek açıklaması içermeli!");
        assert!(pdf_s.contains("0.863 0.149 0.149 rg"), "PDF run bazlı kırmızı renk çizilmeli!");
        assert!(pdf_s.contains("BaslikSutun1"));
        assert!(
            pdf_s.matches("(BaslikSutun1) Tj").count() >= 2,
            "Bölünen 42 satırlık tabloda başlık satırı yeni sayfada otomatik tekrarlanmalı!"
        );
        // Windows sisteminde TTF yüklüyse gerçek TrueType alt-küme gömülmüş olmalı!
        if std::path::Path::new(r"C:\Windows\Fonts\calibri.ttf").is_file()
            || std::path::Path::new(r"C:\Windows\Fonts\arial.ttf").is_file()
        {
            assert!(pdf_s.contains("/Subtype /TrueType"), "Windows sistem TTF gömülmeli!");
            assert!(pdf_s.contains("/FontFile2"), "TTF FontFile2 akışı yer almalı!");
            assert!(pdf_s.contains("/ToUnicode"), "Türkçe arama/kopyalama için ToUnicode CMap yer almalı!");
        }
        // Sayfa 1 dipnotu sayfa 1 içeriğinde, Sayfa 2 dipnotu sayfa 2 içeriğinde görünmeli!
        let pos_fn1 = pdf_s.find("Sayfa 1 alt dipnotu").expect("Sayfa 1 dipnotu PDF'te olmalı");
        let pos_p2 = pdf_s.find("kinci sayfa metni").expect("Sayfa 2 metni PDF'te olmalı");
        let pos_fn2 = pdf_s.find("Sayfa 2 kendi alt dipnotu").expect("Sayfa 2 dipnotu PDF'te olmalı");
        assert!(pos_fn1 < pos_p2 && pos_p2 < pos_fn2, "Dipnotlar kendi sayfalarının altında dağıtılmalı!");
    }

    #[test]
    fn test_v3121_round9_adversarial_ttf_corrupt_clipboard_dos_xml_special_and_pdf_overflow() {
        let dir = tempfile::tempdir().unwrap();

        // 1. Bozuk / kırpılmış / OTF-CFF (`OTTO`) TTF baytları paniklemeden `None` dönmeli!
        let gids: std::collections::BTreeSet<u16> = [0u16, 1, 2].into_iter().collect();
        assert!(pdf_ttf::subset_truetype_glyf(&[], &gids).is_none());
        assert!(pdf_ttf::subset_truetype_glyf(b"OTTO\x00\x01\x00\x00\x00\x00\x00\x00", &gids).is_none());
        assert!(pdf_ttf::subset_truetype_glyf(&[0, 1, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0], &gids).is_none());

        // 2. Zengin Pano DoS & derin iç içe HTML + kontrol karakterli URL + bozuk RTF paniksiz sınırlandırılmalı!
        let deep_html = format!(
            "{}Derin İçerik ĞğİıŞş<a href=\"https://ornek.com/a\r\nb\">KötüLink</a>{}",
            "<b>".repeat(250),
            "</b>".repeat(250)
        );
        let parsed_deep = rich_clipboard::parse_rich_html_fragment(&deep_html, "Calibri", 11.0);
        assert_eq!(parsed_deep.len(), 1);
        assert!(parsed_deep[0].plain_text().contains("Derin İçerik ĞğİıŞş"));
        assert!(
            !parsed_deep[0].runs.iter().any(|r| r.style.hyperlink.is_some()),
            "CRLF kontrol karakterli URL reddedilmeli!"
        );
        let malformed_rtf = br"{\rtf1\ansi {\b Bozuk \u999999? metin";
        let _ = rich_clipboard::parse_rich_rtf_fragment(malformed_rtf);

        // 3. XML özel karakterli (`<>&"'`) dipnot & sonnot DOCX gidiş-dönüşü
        let mut xdoc = Document::new_blank("XML Special", "Calibri", 11.0);
        let pid = xdoc.blocks[0].as_paragraph().unwrap().id;
        xdoc.add_footnote(pid, "Dipnot <a & \"b\"> 'c'".into());
        xdoc.add_endnote(0, "Sonnot <x & \"y\"> 'z'\nİkinci satır".into());
        let xdocx = dir.path().join("r9_xml_notes.docx");
        docx_writer::write_docx(&xdoc, &xdocx).unwrap();
        let xre = docx_reader::read_docx(&xdocx).unwrap();
        assert_eq!(xre.footnotes.len(), 1);
        assert!(xre.footnotes[0].text.contains("<a & \"b\"> 'c'"));
        assert_eq!(xre.endnotes.len(), 1);
        assert!(xre.endnotes[0].text.contains("<x & \"y\"> 'z'"));

        // 4. PDF: UTF-8 Türkçe köprü yüzde-kodlama + emoji + yoğun sayfa altı dipnot + 20 sütunlu tablo + küçük A5 sayfa sonsuz döngüsüz üretilmeli!
        let mut pdoc = Document::new_blank("R9 PDF Stress", "Calibri", 11.0);
        pdoc.page_setup.size = anvilwrite_core::PageSize::A5;
        pdoc.page_setup.orientation = anvilwrite_core::Orientation::Landscape;
        let p0_id = pdoc.blocks[0].as_paragraph().unwrap().id;
        if let Some(p0) = pdoc.blocks[0].as_paragraph_mut() {
            p0.runs.clear();
            let mut st = anvilwrite_core::TextStyle::with_defaults("Calibri", 10.0);
            st.hyperlink = Some("https://ornek.com/şişli bilgi".into());
            p0.runs.push(anvilwrite_core::TextRun::new("Türkçe Link 🚀", st));
        }
        for i in 0..8 {
            pdoc.add_footnote(p0_id, format!("Uzun sayfa altı dipnot satırı {} ĞğİıŞş", i + 1));
        }
        pdoc.insert_callout_after(0, anvilwrite_core::CalloutKind::Note, "Not", "Gövde");
        pdoc.insert_chart_after(1, anvilwrite_core::ChartKind::Bar);
        let t20 = pdoc.insert_table_after(2, 12, 20);
        pdoc.blocks[t20].as_table_mut().unwrap().rows[0][0].text = "S1".into();
        let r9_pdf = dir.path().join("r9_stress.pdf");
        pdf_writer::write_pdf(&pdoc, &r9_pdf).unwrap();
        let pdf_s = String::from_utf8_lossy(&std::fs::read(&r9_pdf).unwrap()).into_owned();
        assert!(pdf_s.starts_with("%PDF-1.4") && pdf_s.contains("%%EOF"));
        assert!(
            pdf_s.contains("/URI (https://ornek.com/%C5%9Fi%C5%9Fli%20bilgi)"),
            "PDF Türkçe/boşluklu URI yüzde-kodlanmalı!"
        );
    }

    #[test]
    fn test_v3122_round10_complex_combined_io_and_markdown_table_link_roundtrip() {
        let dir = tempfile::tempdir().unwrap();

        // 1. Tüm zengin öğeleri aynı anda içeren birleşik belge -> DOCX / RTF / ODT / MD / TXT / PDF dışa aktarım ve okuma!
        let mut doc = Document::new_blank("Birleşik R10 Belgesi ĞğİıŞş", "Calibri", 11.0);
        doc.blocks.clear();
        doc.page_setup.header_text = "Üstbilgi — {{SAYFA}}/{{TOPLAM_SAYFA}} ĞğİıŞş".into();
        doc.page_setup.footer_text = "Altbilgi — ÇçÖöÜü".into();
        let h0 = doc.push_paragraph("Giriş Bölümü ĞğİıŞş", ParagraphStyle::Heading1);
        let p1 = doc.push_paragraph("", ParagraphStyle::Normal);
        if let Some(pm) = doc.blocks[p1].as_paragraph_mut() {
            pm.runs.clear();
            let base = anvilwrite_core::TextStyle::with_defaults("Calibri", 11.0);
            let mut b = base.clone();
            b.bold = true;
            pm.runs.push(anvilwrite_core::TextRun::new("Kalın Türkçe ", b));
            let mut l = base.clone();
            l.hyperlink = Some("https://anvilwrite.dev/rehber".into());
            pm.runs.push(anvilwrite_core::TextRun::new("Anvil Rehberi", l));
        }
        let p1_id = doc.blocks[p1].as_paragraph().unwrap().id;
        doc.add_footnote(p1_id, "Birleşik dipnot ĞğİıŞş".into());
        doc.add_endnote(p1, "Birleşik sonnot ÇçÖöÜü".into());
        doc.add_comment(p1_id, "Denetçi".into(), "25.12.2026 10:00".into(), "İnceleme notu".into());
        doc.track_changes_enabled = true;
        doc.record_tracked_change(p1, "Yazar".into(), anvilwrite_core::ChangeKind::Edit, "Eski".into(), "Yeni metin".into());

        let tidx = doc.insert_table_after(p1, 2, 2);
        {
            let t = doc.blocks[tidx].as_table_mut().unwrap();
            t.rows[0][0].text = "Ölçüt".into();
            t.rows[0][1].text = "Değer | %".into();
            t.rows[1][0].text = "İstanbul".into();
            t.rows[1][1].text = "Satır1\nSatır2".into();
            t.adjust_col_divider(0, 0.12);
        }
        doc.insert_equation_after(tidx, "E = mc^2 + \\alpha", "Enerji");
        // 1x1 geçerli PNG gömülü görsel
        let mut png_bytes = Vec::new();
        {
            let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([37, 99, 235, 255]));
            img.write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png).unwrap();
        }
        doc.insert_image_after(tidx + 1, "ornek.png".into(), "image/png".into(), png_bytes, 60.0, 60.0);
        let _ = h0;

        for ext in ["docx", "rtf", "odt", "md", "txt", "pdf"] {
            let p = dir.path().join(format!("combined_r10.{}", ext));
            save_document(&doc, &p).unwrap_or_else(|e| panic!("{} kaydı başarısız: {}", ext, e));
            assert!(std::fs::metadata(&p).unwrap().len() > 20);
        }

        // DOCX tam gidiş-dönüş kontrolü
        let re_docx = open_document(&dir.path().join("combined_r10.docx")).unwrap();
        assert_eq!(re_docx.footnotes.len(), 1);
        assert_eq!(re_docx.endnotes.len(), 1);
        assert_eq!(re_docx.comments.len(), 1);
        assert!(re_docx.blocks.iter().any(|b| b.as_table().is_some()));
        assert!(re_docx.blocks.iter().any(|b| b.as_image().is_some()));

        // 2. Markdown GFM Tablo (`| ... |` + kaçışlı `\|` + `<br>`) ve `[etiket](url)` köprü gidiş-dönüşü + XSS engeli!
        let re_md = open_document(&dir.path().join("combined_r10.md")).unwrap();
        let md_tbl = re_md
            .blocks
            .iter()
            .find_map(|b| b.as_table())
            .expect("Markdown tablosu gerçek Block::Table olarak geri okunmalı!");
        assert_eq!(md_tbl.rows[0][0].text, "Ölçüt");
        assert_eq!(md_tbl.rows[0][1].text, "Değer | %");
        assert_eq!(md_tbl.rows[1][1].text, "Satır1\nSatır2");
        assert!(
            re_md.blocks.iter().any(|b| {
                b.as_paragraph()
                    .map(|p| {
                        p.runs.iter().any(|r| {
                            r.text.contains("Anvil Rehberi")
                                && r.style.hyperlink.as_deref() == Some("https://anvilwrite.dev/rehber")
                        })
                    })
                    .unwrap_or(false)
            }),
            "Markdown [etiket](url) köprüsü geri okunmalı!"
        );

        let xss_md = dir.path().join("xss_link.md");
        std::fs::write(&xss_md, "Zararlı [tıkla](javascript:alert(1)) ve [güvenli](https://anvilwrite.dev)").unwrap();
        let xss_doc = open_document(&xss_md).unwrap();
        let p_xss = xss_doc.blocks[0].as_paragraph().unwrap();
        assert!(!p_xss.runs.iter().any(|r| r.style.hyperlink.as_deref().map(|u| u.starts_with("javascript")).unwrap_or(false)));
        assert!(p_xss.runs.iter().any(|r| r.style.hyperlink.as_deref() == Some("https://anvilwrite.dev")));
    }

    #[test]
    fn test_round11_p1_docx_meta_pdf_footnotes_odt_rich_clip_and_rtf() {
        let dir = tempfile::tempdir().unwrap();

        // 1. DOCX meta round-trip: bookmarks, tracked_changes, cross_refs, comment.resolved, flags + <w:moveFrom> skip
        let mut doc = Document::new_blank("R11 Meta", "Calibri", 11.0);
        doc.blocks.clear();
        doc.track_changes_enabled = true;
        let h0 = doc.push_paragraph("Başlık 1", ParagraphStyle::Heading1);
        let p1 = doc.push_paragraph("Metin paragrafı", ParagraphStyle::Normal);
        let p1_id = doc.blocks[p1].as_paragraph().unwrap().id;
        let h0_id = doc.blocks[h0].as_paragraph().unwrap().id;
        doc.add_bookmark("bm_bolum1".into(), p1);
        doc.record_tracked_change(
            p1,
            "Denetçi".into(),
            anvilwrite_core::ChangeKind::Edit,
            "Eski".into(),
            "Metin paragrafı".into(),
        );
        doc.add_comment(p1_id, "Editör".into(), "2026-12-25".into(), "Çözüldü mü?".into());
        doc.comments[0].resolved = true;
        doc.insert_cross_reference(p1, h0_id, anvilwrite_core::CrossRefKind::Heading);
        doc.track_changes_enabled = true;
        doc.read_only = true;
        doc.auto_number_headings = true;

        let meta_docx = dir.path().join("r11_meta.docx");
        save_document(&doc, &meta_docx).unwrap();
        let back = open_document(&meta_docx).unwrap();
        assert_eq!(back.bookmarks.len(), 1);
        assert_eq!(back.bookmarks[0].name, "bm_bolum1");
        assert_eq!(back.bookmarks[0].block_index, 1);
        assert_eq!(back.tracked_changes.len(), 1);
        assert_eq!(back.tracked_changes[0].author, "Denetçi");
        assert_eq!(back.cross_refs.len(), 1);
        assert_eq!(back.cross_refs[0].target_block_id, back.blocks[0].as_paragraph().unwrap().id);
        assert_eq!(back.comments.len(), 1);
        assert!(back.comments[0].resolved);
        assert!(back.track_changes_enabled);
        assert!(back.read_only);
        assert!(back.auto_number_headings);

        // <w:moveFrom> içeriği DOCX okunurken atlanmalı
        let mf_docx = dir.path().join("r11_movefrom.docx");
        {
            let f = std::fs::File::create(&mf_docx).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let opt = zip::write::SimpleFileOptions::default();
            z.start_file("word/document.xml", opt).unwrap();
            let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
                <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
                  <w:body>
                    <w:p>
                      <w:r><w:t>Kalan </w:t></w:r>
                      <w:moveFrom w:id="1"><w:r><w:t>TASINAN_ESKI </w:t></w:r></w:moveFrom>
                      <w:moveTo w:id="2"><w:r><w:t>Yeni</w:t></w:r></w:moveTo>
                    </w:p>
                  </w:body>
                </w:document>"#;
            std::io::Write::write_all(&mut z, xml.as_bytes()).unwrap();
            z.finish().unwrap();
        }
        let mf_doc = open_document(&mf_docx).unwrap();
        let mf_txt = mf_doc.blocks[0].as_paragraph().unwrap().plain_text();
        assert!(mf_txt.contains("Kalan") && mf_txt.contains("Yeni"));
        assert!(!mf_txt.contains("TASINAN_ESKI"), "<w:moveFrom> metni dışlanmalı!");

        // 2. PDF dipnot taşma devam sayfası + çok sayfalı Callout bölme
        let mut pdf_doc = Document::new_blank("R11 PDF", "Calibri", 11.0);
        pdf_doc.blocks.clear();
        let p0 = pdf_doc.push_paragraph("Çok dipnotlu paragraf.", ParagraphStyle::Normal);
        let p0_id = pdf_doc.blocks[p0].as_paragraph().unwrap().id;
        for i in 1..=12 {
            pdf_doc.add_footnote(
                p0_id,
                format!(
                    "Dipnot {} uzun açıklama metni taşma devam sayfasına eksiksiz aktarılmalıdır — tekrar eden akademik kaynak bilgisi ve ayrıntılar.",
                    i
                ),
            );
        }
        let mut huge_body = String::new();
        for i in 1..=90 {
            huge_body.push_str(&format!("Satır {} uzun uyarı kutusu gövde metni. ", i));
        }
        pdf_doc.insert_callout_after(p0, anvilwrite_core::CalloutKind::Note, "Uzun Kutucuk", huge_body);
        let pdf_path = dir.path().join("r11_pdf.pdf");
        save_document(&pdf_doc, &pdf_path).unwrap();
        let pdf_bytes = std::fs::read(&pdf_path).unwrap();
        let pdf_str = String::from_utf8_lossy(&pdf_bytes);
        assert!(pdf_str.contains("[12]"), "12. dipnot taşmada kesilmeden devam sayfasında yer almalı!");
        assert!(pdf_str.contains("Sat") && pdf_str.contains("90"), "Çok sayfalı callout son satırı kaybolmamalı!");

        // 3. ODT okuyucu (annotation/deletion atla + iç içe text:p) ve yazıcı (görsel, sayfa sonu, grafik, kalın/köprü)
        let mut odt_doc = Document::new_blank("R11 ODT", "Calibri", 11.0);
        odt_doc.blocks.clear();
        let op0 = odt_doc.push_paragraph("", ParagraphStyle::Normal);
        if let Some(pm) = odt_doc.blocks[op0].as_paragraph_mut() {
            let mut st_bold = anvilwrite_core::TextStyle::default();
            st_bold.bold = true;
            st_bold.hyperlink = Some("https://anvilwrite.dev".into());
            pm.runs = vec![anvilwrite_core::TextRun::new("Kalın Link", st_bold)];
        }
        odt_doc.blocks.push(Block::PageBreak);
        let mut png_bytes = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(4, 4, image::Rgb([10, 80, 200])))
            .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .unwrap();
        odt_doc.insert_image_after(1, "graf.png".into(), "image/png".into(), png_bytes, 60.0, 60.0);
        let ch_idx = odt_doc.insert_chart_after(2, anvilwrite_core::ChartKind::Bar);
        if let Some(ch) = odt_doc.blocks[ch_idx].as_chart_mut() {
            ch.title = "Satışlar".into();
        }
        let odt_path = dir.path().join("r11_out.odt");
        save_document(&odt_doc, &odt_path).unwrap();
        {
            let f = std::fs::File::open(&odt_path).unwrap();
            let mut z = zip::ZipArchive::new(f).unwrap();
            assert!(z.by_name("Pictures/img1.png").is_ok(), "ODT Pictures/img1.png içermeli!");
            let mut cxml = String::new();
            std::io::Read::read_to_string(&mut z.by_name("content.xml").unwrap(), &mut cxml).unwrap();
            assert!(cxml.contains("AwPageBreak") && cxml.contains("fo:break-before=\"page\""));
            assert!(cxml.contains("fo:font-weight=\"bold\""));
            assert!(cxml.contains("https://anvilwrite.dev"));
            assert!(cxml.contains("draw:image"));
            assert!(cxml.contains("Satışlar"));
        }

        let odt_nested = dir.path().join("r11_nested.odt");
        {
            let f = std::fs::File::create(&odt_nested).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let opt = zip::write::SimpleFileOptions::default();
            z.start_file("content.xml", opt).unwrap();
            let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
                <office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
                                         xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
                                         xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0">
                  <office:body><office:text>
                    <text:p>Önce <office:annotation><text:p>YORUM_ATLANMALI</text:p></office:annotation><text:deletion><text:p>SILINEN_ATLANMALI</text:p></text:deletion>Sonra</text:p>
                    <text:p>Dış1 <draw:frame><draw:text-box><text:p>İçKutu</text:p></draw:text-box></draw:frame> Dış2</text:p>
                  </office:text></office:body>
                </office:document-content>"#;
            std::io::Write::write_all(&mut z, xml.as_bytes()).unwrap();
            z.finish().unwrap();
        }
        let odt_in = open_document(&odt_nested).unwrap();
        let all_odt_txt = odt_in.to_plain_text();
        assert!(all_odt_txt.contains("Önce") && all_odt_txt.contains("Sonra"));
        assert!(!all_odt_txt.contains("YORUM_ATLANMALI"));
        assert!(!all_odt_txt.contains("SILINEN_ATLANMALI"));
        assert!(all_odt_txt.contains("Dış1") && all_odt_txt.contains("Dış2"));

        // 4. Google Docs <b style="font-weight:normal"> yanlış kalınlaştırma yapmamalı!
        let gd_html = r#"<b id="docs-internal-guid-1" style="font-weight:normal;">Normal metin <span style="font-weight:700">Gerçek Kalın</span></b>"#;
        let gd_paras = rich_clipboard::parse_rich_html_fragment(gd_html, "Calibri", 11.0);
        assert_eq!(gd_paras.len(), 1);
        let r0 = gd_paras[0].runs.iter().find(|r| r.text.contains("Normal")).unwrap();
        let r1 = gd_paras[0].runs.iter().find(|r| r.text.contains("Gerçek")).unwrap();
        assert!(!r0.style.bold, "Google Docs <b style=\"font-weight:normal\"> kalın olmamalı!");
        assert!(r1.style.bold, "İçteki font-weight:700 kalın olmalı!");

        // 5. RTF \ansicpg1252 + \cell ayırıcı + aşırı iç içe { yığın koruması
        let rtf_path = dir.path().join("r11_test.rtf");
        let deep_open = "{".repeat(600);
        let deep_close = "}".repeat(600);
        let rtf_payload = format!(
            r#"{{\rtf1\ansi\ansicpg1252\deff0 Caf\'e9\par {{\trowd\intbl A\cell B\cell\row}}{}X{}}}"#,
            deep_open, deep_close
        );
        std::fs::write(&rtf_path, rtf_payload.as_bytes()).unwrap();
        let rtf_doc = open_document(&rtf_path).unwrap();
        let rtf_txt = rtf_doc.to_plain_text();
        assert!(rtf_txt.contains("Café"), "RTF \\ansicpg1252 \\'e9 -> é çözümlenmeli!");
        assert!(rtf_txt.contains("A\tB"), "RTF \\cell sütunları sekmeyle ayrılmalı!");
        assert!(!rtf_txt.contains("A\tB\t"), "RTF \\row sonunda fazladan sekme kalmamalı!");
    }

    #[test]
    fn test_wave2_docx_meta_caption_offset_omath_pdf_eq_odt_roundtrip() {
        let dir = tempfile::tempdir().unwrap();

        // 1. DOCX anvil_meta.json indeksleri başlıklı Tablo & altyazılı Görsel sonrası kaymamalı!
        let mut doc = Document::new_blank("W2 Meta", "Calibri", 11.0);
        doc.blocks.clear();
        doc.track_changes_enabled = true;
        let t_idx = doc.insert_table_after(0, 2, 2);
        doc.blocks[t_idx].as_table_mut().unwrap().caption = "Tablo 1: Özet".into();
        let mut png_bytes = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(4, 4, image::Rgb([20, 120, 220])))
            .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .unwrap();
        let im_idx = doc.insert_image_after(t_idx, "sekil.png".into(), "image/png".into(), png_bytes.clone(), 80.0, 60.0);
        doc.blocks[im_idx].as_image_mut().unwrap().caption = "Şekil 1: Grafik".into();
        let target_p = doc.push_paragraph("Hedef Paragraf Metni", ParagraphStyle::Normal);
        doc.add_bookmark("bm_hedef".into(), target_p);
        doc.record_tracked_change(
            target_p,
            "Yazar".into(),
            anvilwrite_core::ChangeKind::Edit,
            "Eski".into(),
            "Hedef Paragraf Metni".into(),
        );
        let p_docx = dir.path().join("w2_meta_offset.docx");
        save_document(&doc, &p_docx).unwrap();
        let back = open_document(&p_docx).unwrap();
        let bm_i = back.bookmarks[0].block_index;
        let tc_i = back.tracked_changes[0].block_index;
        assert_eq!(
            back.blocks[bm_i].as_paragraph().unwrap().plain_text(),
            "Hedef Paragraf Metni",
            "Başlıklı tablo/görsel sonrası yer imi hâlâ hedef paragrafa bağlanmalı!"
        );
        assert_eq!(
            back.blocks[tc_i].as_paragraph().unwrap().plain_text(),
            "Hedef Paragraf Metni",
            "Başlıklı tablo/görsel sonrası değişiklik izleme hâlâ hedef paragrafa bağlanmalı!"
        );

        // 2. DOCX satır içi <m:oMath> metinli paragrafta korunmalı!
        let om_docx = dir.path().join("w2_inline_omath.docx");
        {
            let f = std::fs::File::create(&om_docx).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let opt = zip::write::SimpleFileOptions::default();
            z.start_file("word/document.xml", opt).unwrap();
            let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
                <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
                            xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math">
                  <w:body>
                    <w:p>
                      <w:r><w:t>Denklem:</w:t></w:r>
                      <m:oMath><m:r><m:t>E=mc^2</m:t></m:r></m:oMath>
                    </w:p>
                  </w:body>
                </w:document>"#;
            std::io::Write::write_all(&mut z, xml.as_bytes()).unwrap();
            z.finish().unwrap();
        }
        let om_doc = open_document(&om_docx).unwrap();
        let om_txt = om_doc.blocks[0].as_paragraph().unwrap().plain_text();
        assert!(om_txt.contains("Denklem:") && om_txt.contains("E=mc^2"), "Satır içi oMath kaybolmamalı: {}", om_txt);

        // 3. ODT tam gidiş-dönüş (write_odt -> read_odt): kalın+köprü, sayfa sonu, görsel
        let mut odt_d = Document::new_blank("W2 ODT RT", "Calibri", 11.0);
        odt_d.blocks.clear();
        let op = odt_d.push_paragraph("", ParagraphStyle::Normal);
        if let Some(pm) = odt_d.blocks[op].as_paragraph_mut() {
            let mut st = anvilwrite_core::TextStyle::default();
            st.bold = true;
            st.hyperlink = Some("https://anvilwrite.dev/w2".into());
            pm.runs = vec![anvilwrite_core::TextRun::new("KalınLink", st)];
        }
        odt_d.blocks.push(Block::PageBreak);
        odt_d.insert_image_after(1, "p1.png".into(), "image/png".into(), png_bytes, 90.0, 60.0);
        let odt_p = dir.path().join("w2_rt.odt");
        save_document(&odt_d, &odt_p).unwrap();
        let odt_back = open_document(&odt_p).unwrap();
        assert!(odt_back.blocks.iter().any(|b| matches!(b, Block::PageBreak)), "ODT sayfa sonu geri okunmalı!");
        assert!(odt_back.blocks.iter().any(|b| b.as_image().is_some()), "ODT görsel geri okunmalı!");
        let p_back = odt_back.blocks.iter().find_map(|b| b.as_paragraph()).unwrap();
        assert!(
            p_back.runs.iter().any(|r| r.style.bold && r.style.hyperlink.as_deref() == Some("https://anvilwrite.dev/w2")),
            "ODT kalın + köprü stili geri okunmalı!"
        );

        // 4. PDF çok satırlı uzun denklem (2 sütunda taşmadan)
        let mut eq_pdf = Document::new_blank("W2 EqPDF", "Calibri", 11.0);
        eq_pdf.page_setup.columns = 2;
        eq_pdf.insert_equation_after(
            0,
            r"\int_{0}^{\infty} e^{-x^2} dx + \sum_{k=1}^{n} \frac{a_k x^k}{k!} + \alpha + \beta + \gamma = \frac{\sqrt{\pi}}{2}",
            "Uzun Denklem",
        );
        let eq_pdf_path = dir.path().join("w2_eq.pdf");
        save_document(&eq_pdf, &eq_pdf_path).unwrap();
        assert!(std::fs::metadata(&eq_pdf_path).unwrap().len() > 200);
    }
}
