//! Regresyon testleri: Tam Word biçim uyumluluğu (.docm/.dotx/.dotm/.doc/.htm/.html/.mht/.xml/.udf)
//! ve yerel görsel çözücüler (PNG, JPEG, BMP, TIFF, GIF, WebP, ICO).

use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::sync::Arc;

use anvilwrite_core::{
    Alignment, Block, ColorRgb, Document, ImageBlock, ImageBorderStyle, ImagePositionMode,
    ListKind, ParagraphStyle, TableBlock,
};
use anvilwrite_io::{docx_writer, open_document, text_formats};
use image::{ImageFormat, Rgba, RgbaImage};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

fn make_tiny_rgba(w: u32, h: u32, rgba: [u8; 4]) -> RgbaImage {
    RgbaImage::from_pixel(w, h, Rgba(rgba))
}

fn encode_image(img: &RgbaImage, fmt: ImageFormat) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img.clone())
        .write_to(&mut buf, fmt)
        .expect("görsel kodlanabilmeli");
    buf.into_inner()
}

fn simple_base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn make_image_block(id: u64, filename: &str, mime: &str, bytes: Vec<u8>) -> Block {
    Block::Image(ImageBlock {
        id,
        filename: filename.to_string(),
        mime: mime.to_string(),
        bytes: Arc::new(bytes),
        width_pt: 120.0,
        height_pt: 80.0,
        alignment: Alignment::Center,
        caption: String::new(),
        position_mode: ImagePositionMode::Inline,
        pos_x_pt: 0.0,
        pos_y_pt: 0.0,
        lock_aspect: true,
        border_style: ImageBorderStyle::None,
        border_color: ColorRgb::BLACK,
        corner_radius_pt: 0.0,
        drop_shadow: false,
        flip_horizontal: false,
        flip_vertical: false,
        rotation_deg: 0,
        opacity: 1.0,
    })
}

#[test]
fn test_native_image_codecs_and_docx_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let img = make_tiny_rgba(8, 6, [45, 130, 210, 255]);

    let jpeg_bytes = {
        let mut buf = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img.clone())
            .to_rgb8()
            .write_to(&mut buf, ImageFormat::Jpeg)
            .expect("jpeg encode");
        buf.into_inner()
    };
    let gif_bytes = encode_image(&img, ImageFormat::Gif);
    let webp_bytes = encode_image(&img, ImageFormat::WebP);
    let ico_bytes = encode_image(&img, ImageFormat::Ico);
    let bmp_bytes = encode_image(&img, ImageFormat::Bmp);
    let tiff_bytes = encode_image(&img, ImageFormat::Tiff);

    // Tüm yerel çözücülerin doğrudan image::load_from_memory ile açıldığını doğrula
    for (name, bytes) in [
        ("jpeg", &jpeg_bytes),
        ("gif", &gif_bytes),
        ("webp", &webp_bytes),
        ("ico", &ico_bytes),
        ("bmp", &bmp_bytes),
        ("tiff", &tiff_bytes),
    ] {
        let decoded = image::load_from_memory(bytes)
            .unwrap_or_else(|e| panic!("{} yerel çözücü hatası: {}", name, e));
        assert_eq!((decoded.width(), decoded.height()), (8, 6), "{} boyut eşleşmeli", name);
    }

    let mut doc = Document::new_blank("Gorsel Test", "Calibri", 11.0);
    doc.blocks.push(make_image_block(10, "a.jpg", "image/jpeg", jpeg_bytes.clone()));
    doc.blocks.push(make_image_block(11, "b.gif", "image/gif", gif_bytes.clone()));
    doc.blocks.push(make_image_block(12, "c.webp", "image/webp", webp_bytes.clone()));
    doc.blocks.push(make_image_block(13, "d.ico", "image/x-icon", ico_bytes));
    doc.blocks.push(make_image_block(14, "e.bmp", "image/bmp", bmp_bytes));
    doc.blocks.push(make_image_block(15, "f.tiff", "image/tiff", tiff_bytes));

    let docx_path = dir.path().join("all_codecs.docx");
    docx_writer::write_docx(&doc, &docx_path).unwrap();

    // [Content_Types].xml tüm desteklenen uzantıları ilan etmeli ve GIF/WebP/JPEG yerel korunmalı
    let mut z = ZipArchive::new(File::open(&docx_path).unwrap()).unwrap();
    let mut ct = String::new();
    z.by_name("[Content_Types].xml").unwrap().read_to_string(&mut ct).unwrap();
    for ext in ["png", "jpg", "jpeg", "jfif", "bmp", "gif", "webp", "tif", "tiff", "ico"] {
        assert!(
            ct.contains(&format!("Extension=\"{}\"", ext)),
            "[Content_Types].xml eksik uzantı: {}",
            ext
        );
    }
    let mut media_names = Vec::new();
    for i in 0..z.len() {
        let name = z.by_index(i).unwrap().name().to_string();
        if name.starts_with("word/media/") {
            media_names.push(name);
        }
    }
    assert!(media_names.iter().any(|n| n.ends_with(".jpg")), "JPEG korunmalı");
    assert!(media_names.iter().any(|n| n.ends_with(".gif")), "GIF yerel korunmalı");
    assert!(media_names.iter().any(|n| n.ends_with(".webp")), "WebP yerel korunmalı");
    assert_eq!(media_names.len(), 6, "6 görselin tamamı word/media/ altında olmalı");

    // Yeniden açılışta 6 görselin hepsi çözülebilir olarak geri dönmeli
    let reopened = open_document(&docx_path).unwrap();
    let imgs: Vec<&ImageBlock> = reopened
        .blocks
        .iter()
        .filter_map(|b| match b {
            Block::Image(im) => Some(im),
            _ => None,
        })
        .collect();
    assert_eq!(imgs.len(), 6);
    assert_eq!(imgs[0].mime, "image/jpeg");
    assert_eq!(imgs[1].mime, "image/gif");
    assert_eq!(imgs[2].mime, "image/webp");
    for im in imgs {
        let d = image::load_from_memory(&im.bytes).expect("round-trip görsel çözülebilmeli");
        assert_eq!((d.width(), d.height()), (8, 6));
    }
}

#[test]
fn test_docm_dotx_dotm_open_document() {
    let dir = tempfile::tempdir().unwrap();
    let mut src = Document::new_blank("Şablon ve Makro", "Calibri", 11.0);
    src.blocks.clear();
    src.push_paragraph("Kurumsal Şablon Başlığı", ParagraphStyle::Heading1);
    src.push_paragraph("Türkçe içerik: Ğğ Şş İı Çç Öö Üü", ParagraphStyle::Normal);
    let raw = docx_writer::write_docx_to_bytes(&src).unwrap();

    for ext in ["docm", "dotx", "dotm"] {
        let p = dir.path().join(format!("sample.{}", ext));
        fs::write(&p, &raw).unwrap();
        let opened = open_document(&p).unwrap_or_else(|e| panic!(".{} açılamadı: {}", ext, e));
        let full = opened.to_plain_text();
        assert!(full.contains("Kurumsal Şablon Başlığı"), ".{} başlık korunmalı", ext);
        assert!(full.contains("Ğğ Şş İı Çç Öö Üü"), ".{} Türkçe metin korunmalı", ext);
    }
}

#[test]
fn test_html_open_printable_roundtrip_entities_table_and_base64_image() {
    let dir = tempfile::tempdir().unwrap();

    // 1. AnvilWrite'ın kendi write_printable_html çıktısını kayıpsız geri aç!
    let mut src = Document::new_blank("HTML Gidiş Dönüş", "Calibri", 11.0);
    src.blocks.clear();
    src.push_paragraph("Yıllık Değerlendirme Raporu", ParagraphStyle::Heading1);
    src.push_paragraph("İlk çeyrek satışları %24 artış göstermiştir.", ParagraphStyle::Normal);
    let mut tbl = TableBlock::new(100, 2, 2);
    tbl.rows[0][0].text = "Şube".to_string();
    tbl.rows[0][1].text = "Gelir".to_string();
    tbl.rows[1][0].text = "İstanbul".to_string();
    tbl.rows[1][1].text = "450.000 ₺".to_string();
    src.blocks.push(Block::Table(tbl));

    let printable_path = dir.path().join("anvil_export.html");
    text_formats::write_printable_html(&src, &printable_path).unwrap();
    let reopened = open_document(&printable_path).expect("write_printable_html geri açılabilmeli");
    let text = reopened.to_plain_text();
    assert!(text.contains("Yıllık Değerlendirme Raporu"));
    assert!(text.contains("İlk çeyrek satışları %24 artış göstermiştir."));
    let t = reopened
        .blocks
        .iter()
        .find_map(|b| b.as_table())
        .expect("HTML tablosu korunmalı");
    assert_eq!(t.rows[0][0].text, "Şube");
    assert_eq!(t.rows[1][0].text, "İstanbul");

    // 2. Zengin HTML5: Türkçe varlıklar, liste, colspan/rowspan tablo, base64 PNG görsel
    let png = encode_image(&make_tiny_rgba(6, 4, [20, 180, 90, 255]), ImageFormat::Png);
    let b64 = simple_base64_encode(&png);
    let rich_html = format!(
        r#"<!DOCTYPE html>
<html><head><meta charset="utf-8"><title>Türkçe HTML</title></head>
<body>
<h1>&Ccedil;al&#305;&#351;ma Plan&#305; &mdash; &#286;&uuml;ncel</h1>
<p><strong>Kal&#305;n</strong> ve <em>italik</em> <a href="https://anvilwrite.local">Ba&#287;lant&#305;</a></p>
<ul><li>Birinci madde</li><li>&#304;kinci madde</li></ul>
<table>
  <tr><th colspan="2">Birle&#351;ik Ba&#351;l&#305;k</th></tr>
  <tr><td rowspan="2">Sol</td><td>Sa&#287; 1</td></tr>
  <tr><td>Sa&#287; 2</td></tr>
</table>
<p><img src="data:image/png;base64,{}" alt="Logo"/></p>
</body></html>"#,
        b64
    );
    let rich_path = dir.path().join("rich.htm");
    fs::write(&rich_path, rich_html.as_bytes()).unwrap();
    let rich_doc = open_document(&rich_path).unwrap();
    assert_eq!(rich_doc.title, "Türkçe HTML");

    let h1 = rich_doc
        .blocks
        .iter()
        .filter_map(|b| b.as_paragraph())
        .find(|p| p.style == ParagraphStyle::Heading1)
        .expect("H1 bulunmalı");
    assert!(h1.plain_text().contains("Çalışma Planı — Ğüncel"));

    let bullets: Vec<_> = rich_doc
        .blocks
        .iter()
        .filter_map(|b| b.as_paragraph())
        .filter(|p| p.list_kind == ListKind::Bullet)
        .collect();
    assert_eq!(bullets.len(), 2);

    let rt = rich_doc
        .blocks
        .iter()
        .find_map(|b| b.as_table())
        .expect("colspan/rowspan tablo bulunmalı");
    assert_eq!(rt.rows.len(), 3);
    assert_eq!(rt.rows[0][0].col_span, 2);
    assert_eq!(rt.rows[1][0].row_span, 2);
    assert_eq!(rt.rows[2][1].text, "Sağ 2");

    let img_block = rich_doc
        .blocks
        .iter()
        .find_map(|b| match b {
            Block::Image(im) => Some(im),
            _ => None,
        })
        .expect("base64 data URI görseli çözülmeli");
    assert_eq!(img_block.mime, "image/png");
    let dec = image::load_from_memory(&img_block.bytes).unwrap();
    assert_eq!((dec.width(), dec.height()), (6, 4));

    // 3. Windows-1254 HTML charset tespiti
    let mut cp1254_bytes = b"<html><head><meta charset=\"windows-1254\"></head><body><p>".to_vec();
    // "Türkçe ğış" in CP1254: T(54) ü(FC) r(72) k(6B) ç(E7) e(65) space(20) ğ(F0) ı(FD) ş(FE)
    cp1254_bytes.extend_from_slice(&[0x54, 0xFC, 0x72, 0x6B, 0xE7, 0x65, 0x20, 0xF0, 0xFD, 0xFE]);
    cp1254_bytes.extend_from_slice(b"</p></body></html>");
    let cp_path = dir.path().join("cp1254.html");
    fs::write(&cp_path, &cp1254_bytes).unwrap();
    let cp_doc = open_document(&cp_path).unwrap();
    assert!(
        cp_doc.to_plain_text().contains("Türkçe ğış"),
        "Windows-1254 HTML Türkçe karakterleri doğru çözülmeli, gelen: {}",
        cp_doc.to_plain_text()
    );
}

#[test]
fn test_mhtml_quoted_printable() {
    let dir = tempfile::tempdir().unwrap();
    let mht = concat!(
        "MIME-Version: 1.0\r\n",
        "Content-Type: multipart/related; boundary=\"----=_NextPart_01\"\r\n",
        "\r\n",
        "------=_NextPart_01\r\n",
        "Content-Type: text/html; charset=\"utf-8\"\r\n",
        "Content-Transfer-Encoding: quoted-printable\r\n",
        "\r\n",
        "<html><body><h2>MHTML Ba=C5=9Fl=C4=B1k</h2>",
        "<p>=C3=87oklu sat=C4=B1r =\r\n",
        "devam ediyor: =C4=9F=C5=9F=C3=B6=C3=BC</p></body></html>\r\n",
        "------=_NextPart_01--\r\n"
    );
    let p = dir.path().join("web_archive.mht");
    fs::write(&p, mht.as_bytes()).unwrap();
    let doc = open_document(&p).expect(".mht dosyası açılabilmeli");
    let txt = doc.to_plain_text();
    assert!(txt.contains("MHTML Başlık"), "MHTML başlık: {}", txt);
    assert!(
        txt.contains("Çoklu satır devam ediyor: ğşöü"),
        "Quoted-printable UTF-8 + soft break çözülmeli, gelen: {}",
        txt
    );
}

#[test]
fn test_wordml_2003_and_flat_opc_xml() {
    let dir = tempfile::tempdir().unwrap();

    // 1. WordprocessingML 2003
    let wml2003 = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<?mso-application progid="Word.Document"?>
<w:wordDocument xmlns:w="http://schemas.microsoft.com/office/word/2003/wordml">
  <w:body>
    <w:p>
      <w:pPr><w:pStyle w:val="Heading1"/></w:pPr>
      <w:r><w:t>WordML 2003 Başlık</w:t></w:r>
    </w:p>
    <w:p>
      <w:r><w:rPr><w:b/><w:i/><w:u w:val="single"/><w:color w:val="C00000"/><w:sz w:val="28"/></w:rPr><w:t>Biçimli Türkçe Metin</w:t></w:r>
    </w:p>
    <w:tbl>
      <w:tr>
        <w:tc><w:p><w:r><w:t>Ad</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Değer</w:t></w:r></w:p></w:tc>
      </w:tr>
      <w:tr>
        <w:tc><w:p><w:r><w:t>Çay</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>100</w:t></w:r></w:p></w:tc>
      </w:tr>
    </w:tbl>
  </w:body>
</w:wordDocument>"#;
    let p1 = dir.path().join("legacy_wordml.xml");
    fs::write(&p1, wml2003.as_bytes()).unwrap();
    let d1 = open_document(&p1).expect("WordML 2003 .xml açılabilmeli");
    let p_h1 = d1.blocks[0].as_paragraph().unwrap();
    assert_eq!(p_h1.style, ParagraphStyle::Heading1);
    assert_eq!(p_h1.plain_text(), "WordML 2003 Başlık");
    let p_fmt = d1.blocks[1].as_paragraph().unwrap();
    assert!(p_fmt.runs[0].style.bold && p_fmt.runs[0].style.italic && p_fmt.runs[0].style.underline);
    assert_eq!(p_fmt.runs[0].style.font_size, 14.0);
    assert_eq!(p_fmt.runs[0].style.color, Some(ColorRgb::new(0xC0, 0x00, 0x00)));
    let tbl = d1.blocks[2].as_table().expect("WordML tablosu okunmalı");
    assert_eq!(tbl.rows[1][0].text, "Çay");

    // 2. Flat OPC (.xml)
    let flat_opc = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<pkg:package xmlns:pkg="http://schemas.microsoft.com/office/2006/xmlPackage">
  <pkg:part pkg:name="/word/document.xml" pkg:contentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml">
    <pkg:xmlData>
      <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
        <w:body>
          <w:p><w:r><w:t>Flat OPC İçerik ĞŞİ</w:t></w:r></w:p>
        </w:body>
      </w:document>
    </pkg:xmlData>
  </pkg:part>
</pkg:package>"#;
    let p2 = dir.path().join("flat_opc.xml");
    fs::write(&p2, flat_opc.as_bytes()).unwrap();
    let d2 = open_document(&p2).expect("Flat OPC .xml açılabilmeli");
    assert!(d2.to_plain_text().contains("Flat OPC İçerik ĞŞİ"));
}

#[test]
fn test_disguised_doc_sniffing() {
    let dir = tempfile::tempdir().unwrap();

    // 1. RTF kılıklı .doc
    let rtf_doc_path = dir.path().join("disguised_rtf.doc");
    fs::write(&rtf_doc_path, br#"{\rtf1\ansi\ansicpg1254 {\par Maskeli RTF Belgesi\par}}"#).unwrap();
    let d_rtf = open_document(&rtf_doc_path).expect("RTF kılıklı .doc açılmalı");
    assert!(d_rtf.to_plain_text().contains("Maskeli RTF Belgesi"));

    // 2. HTML kılıklı .doc
    let html_doc_path = dir.path().join("disguised_html.doc");
    fs::write(
        &html_doc_path,
        "<!DOCTYPE html><html><body><p>Maskeli HTML Belgesi</p></body></html>".as_bytes(),
    )
    .unwrap();
    let d_html = open_document(&html_doc_path).expect("HTML kılıklı .doc açılmalı");
    assert!(d_html.to_plain_text().contains("Maskeli HTML Belgesi"));

    // 3. ZIP/DOCX kılıklı .doc
    let mut base = Document::new_blank("ZipDoc", "Calibri", 11.0);
    base.blocks.clear();
    base.push_paragraph("Maskeli DOCX Belgesi", ParagraphStyle::Normal);
    let docx_bytes = docx_writer::write_docx_to_bytes(&base).unwrap();
    let zip_doc_path = dir.path().join("disguised_docx.doc");
    fs::write(&zip_doc_path, &docx_bytes).unwrap();
    let d_zip = open_document(&zip_doc_path).expect("DOCX kılıklı .doc açılmalı");
    assert!(d_zip.to_plain_text().contains("Maskeli DOCX Belgesi"));
}

/// Geçerli bir sentetik Word 97–2003 OLE2/CFB `.doc` dosyası üretir (512B sektörler, Root + WordDocument + 1Table).
fn build_synthetic_ole2_doc(word_doc_stream: &[u8], table_stream: &[u8]) -> Vec<u8> {
    const SEC: usize = 512;
    const FREESECT: u32 = 0xFFFF_FFFF;
    const ENDOFCHAIN: u32 = 0xFFFF_FFFE;
    const FATSECT: u32 = 0xFFFF_FFFD;

    // Sektör düzeni:
    // Header (512B, dosya ofseti 0..512)
    // Sector 0: FAT
    // Sector 1: Directory (4 adet 128B girdi: Root Entry, WordDocument, 1Table, boş)
    // Sector 2..2+w_secs: WordDocument stream (en az 4096B yapıyoruz ki MiniFAT değil normal FAT kullansın)
    // Sector 2+w_secs..: 1Table stream (en az 4096B)
    let mut wd = word_doc_stream.to_vec();
    if wd.len() < 4096 {
        wd.resize(4096, 0);
    }
    let mut tbl = table_stream.to_vec();
    if tbl.len() < 4096 {
        tbl.resize(4096, 0);
    }
    let w_secs = (wd.len() + SEC - 1) / SEC;
    let t_secs = (tbl.len() + SEC - 1) / SEC;
    let total_secs = 2 + w_secs + t_secs;

    let mut out = vec![0u8; (1 + total_secs) * SEC];

    // 1. CFB Header
    out[0..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    out[24..26].copy_from_slice(&0x003Eu16.to_le_bytes()); // minor version
    out[26..28].copy_from_slice(&0x0003u16.to_le_bytes()); // major version 3 (512B sectors)
    out[28..30].copy_from_slice(&0xFFFEu16.to_le_bytes()); // little-endian
    out[30..32].copy_from_slice(&9u16.to_le_bytes()); // sector shift = 9 (512)
    out[32..34].copy_from_slice(&6u16.to_le_bytes()); // mini sector shift = 6 (64)
    out[44..48].copy_from_slice(&1u32.to_le_bytes()); // num FAT sectors = 1
    out[48..52].copy_from_slice(&1u32.to_le_bytes()); // first directory sector = 1
    out[56..60].copy_from_slice(&4096u32.to_le_bytes()); // mini stream cutoff = 4096
    out[60..64].copy_from_slice(&ENDOFCHAIN.to_le_bytes()); // first mini FAT
    out[64..68].copy_from_slice(&0u32.to_le_bytes()); // num mini FAT
    out[68..72].copy_from_slice(&ENDOFCHAIN.to_le_bytes()); // first DIFAT
    out[72..76].copy_from_slice(&0u32.to_le_bytes()); // num DIFAT
    // DIFAT[0] = sector 0 (FAT), kalanlar FREESECT
    out[76..80].copy_from_slice(&0u32.to_le_bytes());
    for i in 1..109 {
        let off = 76 + i * 4;
        out[off..off + 4].copy_from_slice(&FREESECT.to_le_bytes());
    }

    // 2. FAT Sector (sector 0 -> file offset 512)
    let mut fat = vec![FREESECT; 128];
    fat[0] = FATSECT;
    fat[1] = ENDOFCHAIN; // Directory
    let w_start = 2usize;
    for i in 0..w_secs {
        fat[w_start + i] = if i + 1 < w_secs {
            (w_start + i + 1) as u32
        } else {
            ENDOFCHAIN
        };
    }
    let t_start = w_start + w_secs;
    for i in 0..t_secs {
        fat[t_start + i] = if i + 1 < t_secs {
            (t_start + i + 1) as u32
        } else {
            ENDOFCHAIN
        };
    }
    for (i, &val) in fat.iter().enumerate() {
        let off = SEC + i * 4;
        out[off..off + 4].copy_from_slice(&val.to_le_bytes());
    }

    // 3. Directory Sector (sector 1 -> file offset 1024)
    let write_dir_entry = |buf: &mut [u8], slot: usize, name: &str, obj_type: u8, start_sec: u32, size: u32| {
        let base = 2 * SEC + slot * 128;
        let utf16: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        for (i, &u) in utf16.iter().enumerate() {
            buf[base + i * 2..base + i * 2 + 2].copy_from_slice(&u.to_le_bytes());
        }
        buf[base + 64..base + 66].copy_from_slice(&((utf16.len() * 2) as u16).to_le_bytes());
        buf[base + 66] = obj_type;
        buf[base + 67] = 1; // black
        buf[base + 68..base + 72].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes()); // left
        buf[base + 72..base + 76].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes()); // right
        buf[base + 76..base + 80].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes()); // child
        buf[base + 116..base + 120].copy_from_slice(&start_sec.to_le_bytes());
        buf[base + 120..base + 124].copy_from_slice(&size.to_le_bytes());
    };
    write_dir_entry(&mut out, 0, "Root Entry", 5, ENDOFCHAIN, 0);
    write_dir_entry(&mut out, 1, "WordDocument", 2, w_start as u32, wd.len() as u32);
    write_dir_entry(&mut out, 2, "1Table", 2, t_start as u32, tbl.len() as u32);

    // 4. Stream verileri
    out[(1 + w_start) * SEC..(1 + w_start) * SEC + wd.len()].copy_from_slice(&wd);
    out[(1 + t_start) * SEC..(1 + t_start) * SEC + tbl.len()].copy_from_slice(&tbl);
    out
}

#[test]
fn test_genuine_ole2_cfb_binary_doc_cp1254_and_utf16le() {
    let dir = tempfile::tempdir().unwrap();

    // Parça 1 (CP1254 sıkıştırılmış 8-bit): "Türkçe Şehir Işık\r"
    let piece1_cp1254: Vec<u8> = vec![
        b'T', 0xFC, b'r', b'k', 0xE7, b'e', b' ', 0xDE, b'e', b'h', b'i', b'r', b' ', b'I', 0xFE,
        0xFD, b'k', b'\r',
    ];
    // Parça 2 (UTF-16LE 16-bit): alan kodu + sayfa sonu + 2 hücreli tablo satırı
    let piece2_str = "\x13 HYPERLINK \"https://example.com\" \x14Tıkla\x15\r\x0cHücre1\x07Hücre2\x07\x07";
    let piece2_utf16: Vec<u8> = piece2_str
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();

    let piece1_offset: u32 = 0x0400; // 1024
    let piece2_offset: u32 = 0x0600; // 1536 (çift ofset!)

    // WordDocument stream: FIB + metin parçaları
    let mut wd = vec![0u8; 4096];
    wd[0..2].copy_from_slice(&0xA5ECu16.to_le_bytes()); // wIdent
    wd[6..8].copy_from_slice(&0x041Fu16.to_le_bytes()); // lid = 1055 (Türkçe CP1254)
    wd[10..12].copy_from_slice(&0x0200u16.to_le_bytes()); // fWhichTblStm = 1 -> 1Table
    // ccpText (FIB offset 0x004C)
    let cp1_len = piece1_cp1254.len() as u32;
    let cp2_len = piece2_str.encode_utf16().count() as u32;
    let total_cp = cp1_len + cp2_len;
    wd[0x004C..0x0050].copy_from_slice(&total_cp.to_le_bytes());

    // Clx oluştur (1Table ofset 0):
    // 0x02 (Pcdt) + lcb (4B) + PlcPcd:
    //   aCP: [0, cp1_len, total_cp] (3 * 4B = 12B)
    //   aPcd: 2 * 8B = 16B
    //     PCD[0]: fc = (piece1_offset * 2) | 0x4000_0000 (sıkıştırılmış 8-bit)
    //     PCD[1]: fc = piece2_offset (UTF-16LE 16-bit)
    let mut clx = Vec::new();
    clx.push(0x02u8);
    let plc_len: u32 = 12 + 16;
    clx.extend_from_slice(&plc_len.to_le_bytes());
    clx.extend_from_slice(&0u32.to_le_bytes());
    clx.extend_from_slice(&cp1_len.to_le_bytes());
    clx.extend_from_slice(&total_cp.to_le_bytes());
    // PCD 0 (8 bytes: u16 flags, u32 fc, u16 prm)
    clx.extend_from_slice(&0u16.to_le_bytes());
    clx.extend_from_slice(&((piece1_offset * 2) | 0x4000_0000).to_le_bytes());
    clx.extend_from_slice(&0u16.to_le_bytes());
    // PCD 1
    clx.extend_from_slice(&0u16.to_le_bytes());
    clx.extend_from_slice(&piece2_offset.to_le_bytes());
    clx.extend_from_slice(&0u16.to_le_bytes());

    // FIB fcClx (0x01A2) ve lcbClx (0x01A6)
    wd[0x01A2..0x01A6].copy_from_slice(&0u32.to_le_bytes());
    wd[0x01A6..0x01AA].copy_from_slice(&(clx.len() as u32).to_le_bytes());

    // Metin parçalarını WordDocument içine yerleştir
    wd[piece1_offset as usize..piece1_offset as usize + piece1_cp1254.len()]
        .copy_from_slice(&piece1_cp1254);
    wd[piece2_offset as usize..piece2_offset as usize + piece2_utf16.len()]
        .copy_from_slice(&piece2_utf16);

    let ole2_bytes = build_synthetic_ole2_doc(&wd, &clx);
    let doc_path = dir.path().join("legacy_word97.doc");
    fs::write(&doc_path, &ole2_bytes).unwrap();

    let parsed = open_document(&doc_path).expect("Gerçek ikili OLE2 .doc açılabilmeli");
    let full = parsed.to_plain_text();
    assert!(
        full.contains("Türkçe Şehir Işık"),
        "CP1254 sıkıştırılmış parça doğru çözülmeli, gelen: {:?}",
        full
    );
    assert!(full.contains("Tıkla"), "UTF-16LE görünen alan metni korunmalı: {:?}", full);
    assert!(
        !full.contains("HYPERLINK"),
        "Word alan kodu komutu (0x13..0x14) gövdeden temizlenmeli: {:?}",
        full
    );
    assert!(
        parsed.blocks.iter().any(|b| matches!(b, Block::PageBreak)),
        "\\x0c sayfa sonu korunmalı"
    );
    let tbl = parsed
        .blocks
        .iter()
        .find_map(|b| b.as_table())
        .expect("\\x07 tablo satırı Block::Table olarak çözülmeli");
    assert_eq!(tbl.rows[0][0].text, "Hücre1");
    assert_eq!(tbl.rows[0][1].text, "Hücre2");
}

#[test]
fn test_uyap_udf_zip_reader() {
    let dir = tempfile::tempdir().unwrap();
    let udf_path = dir.path().join("dilekce.udf");

    let content_text = "T.C. ANKARA MAHKEMESİ\nSayın Hakimliğe arz olunur.\nDavacı\nDavalı";
    // Karakter ofsetleri (UTF-8 char index):
    // "T.C. ANKARA MAHKEMESİ" -> 0..21 (len 21)
    // "\n" -> 21
    // "Sayın Hakimliğe arz olunur." -> 22..49 (len 27)
    // "\n" -> 49
    // "Davacı" -> 50..56 (len 6)
    // "\n" -> 56
    // "Davalı" -> 57..63 (len 6)
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<template format_id="1.8">
  <content><![CDATA[{}]]></content>
  <elements>
    <paragraph Alignment="1">
      <content startOffset="0" length="21" bold="true" size="14"/>
    </paragraph>
    <paragraph Alignment="3">
      <content startOffset="22" length="27"/>
    </paragraph>
    <table>
      <row>
        <cell><paragraph><content startOffset="50" length="6"/></paragraph></cell>
        <cell><paragraph><content startOffset="57" length="6"/></paragraph></cell>
      </row>
    </table>
  </elements>
</template>"#,
        content_text
    );

    {
        let mut z = ZipWriter::new(File::create(&udf_path).unwrap());
        z.start_file("content.xml", SimpleFileOptions::default()).unwrap();
        z.write_all(xml.as_bytes()).unwrap();
        z.finish().unwrap();
    }

    let doc = open_document(&udf_path).expect("UYAP .udf açılabilmeli");
    let p0 = doc.blocks[0].as_paragraph().unwrap();
    assert_eq!(p0.alignment, Alignment::Center);
    assert_eq!(p0.plain_text(), "T.C. ANKARA MAHKEMESİ");
    assert!(p0.runs[0].style.bold);
    assert_eq!(p0.runs[0].style.font_size, 14.0);

    let p1 = doc.blocks[1].as_paragraph().unwrap();
    assert_eq!(p1.alignment, Alignment::Justify);
    assert_eq!(p1.plain_text(), "Sayın Hakimliğe arz olunur.");

    let tbl = doc.blocks[2].as_table().expect("UYAP tablosu okunmalı");
    assert_eq!(tbl.rows[0][0].text, "Davacı");
    assert_eq!(tbl.rows[0][1].text, "Davalı");
}

#[test]
fn test_corrupt_ole2_and_bad_doc_safety() {
    let dir = tempfile::tempdir().unwrap();

    // 1. Kesilmiş OLE2 başlığı
    let trunc_path = dir.path().join("truncated.doc");
    fs::write(&trunc_path, &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0, 0]).unwrap();
    assert!(open_document(&trunc_path).is_err(), "Kesilmiş OLE2 temiz hata vermeli");

    // 2. Tanınmayan çöp baytlar
    let garbage_path = dir.path().join("garbage.doc");
    fs::write(&garbage_path, &[0xDE, 0xAD, 0xBE, 0xEF, 0x00, 0x01, 0x02]).unwrap();
    assert!(open_document(&garbage_path).is_err(), "Bozuk .doc temiz hata vermeli");

    // 3. Döngüsel FAT zincirli OLE2 (sonsuz döngüye girmemeli!)
    let mut bad_ole = vec![0u8; 2048];
    bad_ole[0..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    bad_ole[30..32].copy_from_slice(&9u16.to_le_bytes());
    bad_ole[32..34].copy_from_slice(&6u16.to_le_bytes());
    bad_ole[44..48].copy_from_slice(&1u32.to_le_bytes());
    bad_ole[48..52].copy_from_slice(&1u32.to_le_bytes()); // dir sector = 1
    bad_ole[76..80].copy_from_slice(&0u32.to_le_bytes()); // FAT sector = 0
    // FAT[1] = 1 (kendine döngü!)
    bad_ole[512 + 4..512 + 8].copy_from_slice(&1u32.to_le_bytes());
    let cycle_path = dir.path().join("cycle.doc");
    fs::write(&cycle_path, &bad_ole).unwrap();
    assert!(open_document(&cycle_path).is_err(), "Döngüsel FAT zinciri temiz hata vermeli");
}

#[test]
fn test_save_document_rejects_import_only_and_template_formats_without_clobbering() {
    let dir = tempfile::tempdir().unwrap();
    let doc = Document::new_blank("Korumali Kayit", "Calibri", 11.0);
    let sentinel = b"ORIGINAL_PROTECTED_BYTES_DO_NOT_OVERWRITE";

    for ext in ["udf", "doc", "docm", "dotx", "dotm", "xml", "mht", "mhtml"] {
        let p = dir.path().join(format!("protected.{}", ext));
        fs::write(&p, sentinel).unwrap();
        let res = anvilwrite_io::save_document(&doc, &p);
        assert!(
            res.is_err(),
            "save_document .{} biçimini üzerine yazmayı reddetmeli!",
            ext
        );
        assert_eq!(
            fs::read(&p).unwrap().as_slice(),
            sentinel,
            ".{} dosyasının özgün baytları bozulmamalı!",
            ext
        );
    }
}

#[test]
fn test_non_ascii_css_hex_color_no_utf8_panic() {
    let dir = tempfile::tempdir().unwrap();
    // "#ğ1" -> 3 UTF-8 baytı; "#1ğ234" -> 6 UTF-8 baytı (char boundary dışı dilimleme paniği vermemeli!)
    let html = r#"<!DOCTYPE html><html><body>
<p><span style="color:#ğ1;background-color:#1ğ234">Güvenli UTF-8 Renk</span></p>
</body></html>"#;
    let p = dir.path().join("non_ascii_hex.html");
    fs::write(&p, html.as_bytes()).unwrap();
    let doc = open_document(&p).expect("ASCII dışı CSS hex rengi panik atmadan açılmalı");
    assert!(doc.to_plain_text().contains("Güvenli UTF-8 Renk"));
}

#[test]
fn test_ole2_repeated_difat_fat_sectors_no_oom() {
    let dir = tempfile::tempdir().unwrap();
    // 4096B sektörlü OLE2: 16 zincirli DIFAT sektörü her yuvasında sektör 0'ı tekrarlar + sahte 64 MiB akış boyutu
    const SEC: usize = 4096;
    const ENDOFCHAIN: u32 = 0xFFFF_FFFE;
    let num_difat = 16usize;
    // Header (512B) + Sector 0 (FAT) + Sector 1 (Dir) + Sectors 2..2+num_difat (DIFAT zinciri)
    let total_secs = 2 + num_difat;
    let mut ole = vec![0u8; 512 + total_secs * SEC];
    ole[0..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    ole[26..28].copy_from_slice(&4u16.to_le_bytes()); // v4
    ole[28..30].copy_from_slice(&0xFFFEu16.to_le_bytes());
    ole[30..32].copy_from_slice(&12u16.to_le_bytes()); // 4096B sectors
    ole[32..34].copy_from_slice(&6u16.to_le_bytes());
    ole[44..48].copy_from_slice(&1024u32.to_le_bytes());
    ole[48..52].copy_from_slice(&1u32.to_le_bytes()); // first dir = 1
    ole[56..60].copy_from_slice(&4096u32.to_le_bytes());
    ole[60..64].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
    ole[68..72].copy_from_slice(&2u32.to_le_bytes()); // first DIFAT = 2
    ole[72..76].copy_from_slice(&(num_difat as u32).to_le_bytes());
    // Header DIFAT[0..109]: tamamı sektör 0'ı tekrarlasın
    for i in 0..109 {
        ole[76 + i * 4..80 + i * 4].copy_from_slice(&0u32.to_le_bytes());
    }
    // DIFAT zinciri: tüm 1023 giriş sektör 0'ı tekrarlasın
    for d in 0..num_difat {
        let sec_idx = 2 + d;
        let base = 512 + sec_idx * SEC;
        for slot in 0..1023 {
            ole[base + slot * 4..base + slot * 4 + 4].copy_from_slice(&0u32.to_le_bytes());
        }
        let next_difat = if d + 1 < num_difat {
            (sec_idx + 1) as u32
        } else {
            ENDOFCHAIN
        };
        ole[base + 1023 * 4..base + 1024 * 4].copy_from_slice(&next_difat.to_le_bytes());
    }
    // FAT sektör 0: Dir=ENDOFCHAIN
    let fat_base = 512;
    ole[fat_base + 4..fat_base + 8].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
    // Dir sektör 1: WordDocument sahte 64 MiB boyutu beyan etsin
    let dir_base = 512 + SEC;
    let wd_name: Vec<u16> = "WordDocument\0".encode_utf16().collect();
    for (i, &u) in wd_name.iter().enumerate() {
        ole[dir_base + i * 2..dir_base + i * 2 + 2].copy_from_slice(&u.to_le_bytes());
    }
    ole[dir_base + 64..dir_base + 66].copy_from_slice(&((wd_name.len() * 2) as u16).to_le_bytes());
    ole[dir_base + 66] = 2; // stream
    ole[dir_base + 116..dir_base + 120].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
    ole[dir_base + 120..dir_base + 124].copy_from_slice(&(64u32 * 1024 * 1024).to_le_bytes());

    let p = dir.path().join("difat_bomb.doc");
    fs::write(&p, &ole).unwrap();
    assert!(
        open_document(&p).is_err(),
        "Tekrarlı DIFAT + şişirilmiş akış boyutlu .doc OOM olmadan temiz hata döndürmeli!"
    );
}
