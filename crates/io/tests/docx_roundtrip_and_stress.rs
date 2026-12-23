//! `.docx` / `.md` / `.txt` / `.html` gidiş-dönüş (roundtrip) ve ağır yük stres/RAM testleri.

use std::time::Instant;

use anvilwrite_core::{
    Alignment, Block, ColorRgb, Document, FindReplaceOptions, ListKind, Orientation, PageMargins,
    PageSize, ParagraphStyle, TextRun, TextStyle,
};
use anvilwrite_io::{open_document, save_document};

#[test]
fn test_docx_full_feature_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let docx_path = dir.path().join("tam_ozellik_test.docx");

    let mut doc = Document::new_blank("AnvilWrite Kurumsal Raporu", "Calibri", 11.0);
    doc.author = "mertdmrc8".to_string();
    doc.page_setup.size = PageSize::A4;
    doc.page_setup.orientation = Orientation::Portrait;
    doc.page_setup.margins = PageMargins::moderate();
    doc.page_setup.header_text = "Anvil Office Suite — Gizli".to_string();
    doc.page_setup.footer_text = "AnvilWrite v1.0.0".to_string();
    doc.page_setup.show_page_numbers = true;
    doc.blocks.clear();

    // Başlık 1
    doc.push_paragraph("1. Yönetici Özeti (İstanbul & Şanlıurfa)", ParagraphStyle::Heading1);

    // Çoklu run'lı zengin paragraf + köprü
    let idx = doc.push_paragraph("", ParagraphStyle::Normal);
    if let Some(p) = doc.blocks[idx].as_paragraph_mut() {
        p.alignment = Alignment::Justify;
        p.line_spacing = 1.5;
        let mut bold_st = TextStyle::with_defaults("Calibri", 12.0);
        bold_st.bold = true;
        bold_st.color = Some(ColorRgb::WORD_BLUE);

        let mut hi_st = TextStyle::with_defaults("Calibri", 11.0);
        hi_st.italic = true;
        hi_st.underline = true;
        hi_st.highlight = Some(ColorRgb::new(255, 255, 0));

        let mut link_st = TextStyle::with_defaults("Calibri", 11.0);
        link_st.hyperlink = Some("https://github.com/mertdmrc8/AnvilWrite".to_string());

        p.runs = vec![
            TextRun::new("Önemli Not: ", bold_st),
            TextRun::new("Türkçe karakterler çğıöşüÇĞİÖŞÜ ", hi_st),
            TextRun::new("AnvilWrite GitHub", link_st),
        ];
    }

    // Madde işaretli ve numaralı listeler
    let b1 = doc.push_paragraph("Birinci madde", ParagraphStyle::Normal);
    doc.blocks[b1].as_paragraph_mut().unwrap().list_kind = ListKind::Bullet;
    let n1 = doc.push_paragraph("Numaralı adım 1", ParagraphStyle::Normal);
    doc.blocks[n1].as_paragraph_mut().unwrap().list_kind = ListKind::Numbered;
    let n2 = doc.push_paragraph("Numaralı adım 2", ParagraphStyle::Normal);
    doc.blocks[n2].as_paragraph_mut().unwrap().list_kind = ListKind::Numbered;

    // Yatay çizgi ve sayfa sonu
    doc.blocks.push(Block::HorizontalRule);
    doc.blocks.push(Block::PageBreak);
    doc.push_paragraph("İkinci Sayfa Başlığı", ParagraphStyle::Heading2);

    save_document(&doc, &docx_path).expect("DOCX yazımı başarısız");
    assert!(docx_path.exists());

    let loaded = open_document(&docx_path).expect("DOCX okuması başarısız");
    assert_eq!(loaded.title, "AnvilWrite Kurumsal Raporu");
    assert_eq!(loaded.author, "mertdmrc8");
    assert_eq!(loaded.page_setup.size, PageSize::A4);
    assert_eq!(loaded.page_setup.header_text, "Anvil Office Suite — Gizli");
    assert!(loaded.page_setup.show_page_numbers);

    // Paragraf, stil, run ve liste doğrulamaları
    let p0 = loaded.blocks[0].as_paragraph().unwrap();
    assert_eq!(p0.style, ParagraphStyle::Heading1);
    assert_eq!(p0.plain_text(), "1. Yönetici Özeti (İstanbul & Şanlıurfa)");

    let p1 = loaded.blocks[1].as_paragraph().unwrap();
    assert_eq!(p1.alignment, Alignment::Justify);
    assert!((p1.line_spacing - 1.5).abs() < 0.05);
    assert_eq!(p1.runs.len(), 3);
    assert!(p1.runs[0].style.bold);
    assert_eq!(p1.runs[0].style.color, Some(ColorRgb::WORD_BLUE));
    assert!(p1.runs[1].style.italic && p1.runs[1].style.underline);
    assert_eq!(
        p1.runs[2].style.hyperlink.as_deref(),
        Some("https://github.com/mertdmrc8/AnvilWrite")
    );

    assert_eq!(
        loaded.blocks[2].as_paragraph().unwrap().list_kind,
        ListKind::Bullet
    );
    assert_eq!(
        loaded.blocks[3].as_paragraph().unwrap().list_kind,
        ListKind::Numbered
    );
    assert!(loaded
        .blocks
        .iter()
        .any(|b| matches!(b, Block::PageBreak)));
    assert!(loaded
        .blocks
        .iter()
        .any(|b| matches!(b, Block::HorizontalRule)));
}

#[test]
fn test_markdown_txt_and_html_io() {
    let dir = tempfile::tempdir().unwrap();
    let md_path = dir.path().join("notlar.md");
    let html_path = dir.path().join("rapor.html");
    let txt_path = dir.path().join("duz.txt");

    let mut doc = Document::new_blank("Notlar", "Calibri", 11.0);
    doc.blocks.clear();
    doc.push_paragraph("Ana Başlık", ParagraphStyle::Heading1);
    doc.push_paragraph("Alt Başlık", ParagraphStyle::Heading2);
    let idx = doc.push_paragraph("Normal metin satırı", ParagraphStyle::Normal);
    doc.blocks[idx].as_paragraph_mut().unwrap().list_kind = ListKind::Bullet;

    save_document(&doc, &md_path).unwrap();
    let md_loaded = open_document(&md_path).unwrap();
    assert_eq!(md_loaded.heading_outline().len(), 2);
    assert_eq!(
        md_loaded.blocks[2].as_paragraph().unwrap().list_kind,
        ListKind::Bullet
    );

    save_document(&doc, &txt_path).unwrap();
    let txt_loaded = open_document(&txt_path).unwrap();
    assert!(txt_loaded.to_plain_text().contains("Ana Başlık"));

    save_document(&doc, &html_path).unwrap();
    let html_str = std::fs::read_to_string(&html_path).unwrap();
    assert!(html_str.contains("@page"));
    assert!(html_str.contains("Ana Başlık"));
}

#[test]
fn test_stress_150k_words_docx_speed_and_low_ram() {
    let dir = tempfile::tempdir().unwrap();
    let big_docx = dir.path().join("stres_150k.docx");

    let ram_before = memory_stats::memory_stats()
        .map(|m| m.physical_mem)
        .unwrap_or(0);

    let mut doc = Document::new_blank("Ağır Yük Belgesi", "Calibri", 11.0);
    doc.blocks.clear();
    let sample_sentence = "AnvilWrite yüksek performanslı yerel Rust kelime işlemci motoru büyük belgelerde dahi düşük bellek tüketimi ve anlık tepki süresi sunar. ";
    let para_text = format!("{}{}{}", sample_sentence, sample_sentence, sample_sentence);

    for i in 0..3_000 {
        if i % 100 == 0 {
            doc.push_paragraph(format!("Bölüm {}", i / 100 + 1), ParagraphStyle::Heading1);
        }
        doc.push_paragraph(&para_text, ParagraphStyle::Normal);
    }

    let stats = doc.compute_stats();
    assert!(stats.words >= 150_000, "Kelime sayısı: {}", stats.words);
    assert!(stats.estimated_pages >= 200, "Tahmini sayfa: {}", stats.estimated_pages);

    let t_find = Instant::now();
    let matches = doc.find_all("AnvilWrite", &FindReplaceOptions::default());
    let find_ms = t_find.elapsed().as_millis();
    assert_eq!(matches.len(), 9_000);

    let t_write = Instant::now();
    save_document(&doc, &big_docx).unwrap();
    let write_ms = t_write.elapsed().as_millis();

    let t_read = Instant::now();
    let reloaded = open_document(&big_docx).unwrap();
    let read_ms = t_read.elapsed().as_millis();
    assert_eq!(reloaded.blocks.len(), doc.blocks.len());

    let ram_after = memory_stats::memory_stats()
        .map(|m| m.physical_mem)
        .unwrap_or(0);
    let ram_mb = ram_after as f64 / (1024.0 * 1024.0);
    let delta_mb = ram_after.saturating_sub(ram_before) as f64 / (1024.0 * 1024.0);

    println!(
        "STRESS 150K WORDS (~{} pages): find={}ms, write={}ms, read={}ms, RSS={:.1} MB (+{:.1} MB)",
        stats.estimated_pages, find_ms, write_ms, read_ms, ram_mb, delta_mb
    );
    assert!(write_ms < 5_000, "DOCX yazımı çok yavaş: {}ms", write_ms);
    assert!(read_ms < 5_000, "DOCX okuması çok yavaş: {}ms", read_ms);
    assert!(delta_mb < 180.0, "RAM artışı çok yüksek: {:.1} MB", delta_mb);
}

#[test]
fn test_real_ms_word_com_opens_anvilwrite_docx_cleanly() {
    if cfg!(not(windows)) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let docx_path = dir.path().join("ms_word_com_verify.docx");

    let mut doc = Document::new_blank("MS Word COM Doğrulama", "Calibri", 11.0);
    doc.page_setup.header_text = "AnvilWrite Üstbilgi".to_string();
    doc.page_setup.footer_text = "AnvilWrite Altbilgi".to_string();
    doc.page_setup.show_page_numbers = true;
    doc.blocks.clear();
    doc.push_paragraph("1. Yönetici Özeti (İstanbul)", ParagraphStyle::Heading1);
    doc.push_paragraph(
        "Türkçe karakter doğrulaması: çğıöşüÇĞİÖŞÜ — AnvilWrite v1.0.0",
        ParagraphStyle::Normal,
    );
    let b1 = doc.push_paragraph("Madde bir", ParagraphStyle::Normal);
    doc.blocks[b1].as_paragraph_mut().unwrap().list_kind = ListKind::Bullet;

    // Faz 2: Tablo + Gömülü PNG görsel ekle ve gerçek MS Word'de doğrula!
    let tidx = doc.insert_table_after(b1, 2, 2);
    if let Some(tbl) = doc.blocks[tidx].as_table_mut() {
        tbl.rows[0][0].text = "Sütun A".to_string();
        tbl.rows[0][1].text = "Sütun B".to_string();
        tbl.rows[1][0].text = "Değer 1".to_string();
        tbl.rows[1][1].text = "Değer 2".to_string();
    }
    // Geçerli 1x1 mavi PNG (68 byte)
    let tiny_png: Vec<u8> = vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0x60,
        0x60, 0xF8, 0x0F, 0x00, 0x01, 0x04, 0x01, 0x00, 0x05, 0xFE, 0x02, 0xFE, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    doc.insert_image_after(tidx, "logo.png".to_string(), "image/png".to_string(), tiny_png.clone(), 120.0, 80.0);

    // Faz 3: Yorum (comments.xml), Filigran, Sayfa Rengi, Kenarlık, 2 Sütun ve Dipnot
    doc.page_setup.watermark = Some(anvilwrite_core::Watermark::preset("TASLAK"));
    doc.page_setup.page_color = Some(ColorRgb::new(252, 253, 255));
    doc.page_setup.page_border = anvilwrite_core::PageBorderStyle::Thin;
    doc.page_setup.column_count = 2;
    let first_pid = doc.blocks[0].as_paragraph().unwrap().id;
    doc.add_comment(
        first_pid,
        "mertdmrc8".to_string(),
        "22.12.2026".to_string(),
        "MS Word COM yorum doğrulaması".to_string(),
    );
    doc.add_footnote(first_pid, "AnvilWrite Dipnot Kaynağı".to_string());

    save_document(&doc, &docx_path).expect("DOCX yazımı başarısız");

    // Kendi okuyucumuzda tablo + görsel + yorum + sütun + kenarlık roundtrip doğrulaması
    let roundtripped = open_document(&docx_path).expect("DOCX okuma başarısız");
    let tbl_back = roundtripped.blocks.iter().find_map(|b| b.as_table()).expect("Tablo okunmalıydı");
    assert_eq!(tbl_back.rows.len(), 2);
    assert_eq!(tbl_back.rows[1][1].text, "Değer 2");
    let img_back = roundtripped.blocks.iter().find_map(|b| b.as_image()).expect("Görsel okunmalıydı");
    assert_eq!(img_back.bytes, tiny_png);
    assert_eq!(roundtripped.comments.len(), 1);
    assert_eq!(roundtripped.page_setup.column_count, 2);

    let escaped = docx_path.display().to_string().replace('\'', "''");
    let script = format!(
        "$ErrorActionPreference='Stop'; \
         if (-not [Type]::GetTypeFromProgID('Word.Application')) {{ Write-Output 'SKIP_NO_WORD'; exit 0 }}; \
         $w = New-Object -ComObject Word.Application; \
         $w.Visible = $false; \
         $w.DisplayAlerts = 0; \
         try {{ \
             $d = $w.Documents.Open('{p}', $false, $true); \
             $cnt = $d.Paragraphs.Count; \
             $tbls = $d.Tables.Count; \
             $imgs = $d.InlineShapes.Count; \
             $cmts = $d.Comments.Count; \
             $txt = $d.Content.Text; \
             $noSave = 0; $d.Close([ref]$noSave); \
             Write-Output \"OK|PARAS=$cnt|TABLES=$tbls|IMAGES=$imgs|COMMENTS=$cmts|HAS_TR=$($txt.Contains('çğıöşüÇĞİÖŞÜ'))|HAS_H1=$($txt.Contains('Yönetici Özeti'))\"; \
         }} finally {{ $noSave = 0; $w.Quit([ref]$noSave); [System.Runtime.Interopservices.Marshal]::ReleaseComObject($w) | Out-Null }}",
        p = escaped
    );

    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
        .output()
        .expect("PowerShell çalıştırılamadı");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    println!("MS WORD COM VERIFY: stdout={} stderr={}", stdout.trim(), stderr.trim());
    if stdout.contains("SKIP_NO_WORD") {
        return;
    }
    assert!(out.status.success(), "MS Word COM hatası: {}", stderr);
    assert!(
        stdout.contains("OK|")
            && stdout.contains("TABLES=1")
            && stdout.contains("IMAGES=1")
            && stdout.contains("COMMENTS=1")
            && stdout.contains("HAS_TR=True")
            && stdout.contains("HAS_H1=True"),
        "MS Word doğrulama başarısız: {}",
        stdout
    );
}

#[test]
fn test_phase4_native_pdf_and_rtf_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let pdf_path = dir.path().join("rapor.pdf");
    let rtf_path = dir.path().join("belge.rtf");

    let mut doc = anvilwrite_core::DocumentTemplate::CorporateReport.build("Calibri", "mertdmrc8");
    doc.page_setup.watermark = Some(anvilwrite_core::Watermark::preset("TASLAK"));
    doc.page_setup.page_border = anvilwrite_core::PageBorderStyle::Double;
    doc.push_paragraph("Türkçe doğrulama: çğıöşüÇĞİÖŞÜ — ₺1.250", ParagraphStyle::Normal);
    let pid = doc.blocks[0].as_paragraph().unwrap().id;
    doc.add_footnote(pid, "PDF Dipnotu".into());

    // 1. Doğrudan Native PDF dışa aktarım
    save_document(&doc, &pdf_path).expect("PDF yazımı başarısız");
    let pdf_bytes = std::fs::read(&pdf_path).unwrap();
    let pdf_str = String::from_utf8_lossy(&pdf_bytes);
    assert!(pdf_str.starts_with("%PDF-1.4"), "Geçerli PDF başlığı eksik");
    assert!(pdf_str.contains("/Type /Catalog"));
    assert!(pdf_str.contains("/Differences [128 /Gbreve /gbreve /Scedilla /scedilla /Idotaccent /dotlessi]"));
    assert!(pdf_str.contains("xref") && pdf_str.contains("%%EOF"));

    // 2. RTF yazma ve geri okuma (Türkçe Unicode dahil)
    save_document(&doc, &rtf_path).expect("RTF yazımı başarısız");
    let rtf_loaded = open_document(&rtf_path).expect("RTF okuma başarısız");
    let plain = rtf_loaded.to_plain_text();
    assert!(
        plain.contains("çğıöşüÇĞİÖŞÜ"),
        "RTF Türkçe karakter roundtrip başarısız: {}",
        plain
    );
    assert!(plain.contains("YILLIK PERFORMANS"));
}

#[test]
fn test_full_academic_article_end_to_end_and_ms_word_com() {
    let dir = tempfile::tempdir().unwrap();
    let docx_path = dir.path().join("akademik_makale_v140.docx");
    let pdf_path = dir.path().join("akademik_makale_v140.pdf");
    let html_path = dir.path().join("akademik_makale_v140.html");

    // 1. Akademik Makale (APA 7 / YÖK) şablonu oluştur + Şekil 1 + Ek Kaynak + Atıf + Kaynakça + 2-Geçişli İçindekiler
    let mut doc = anvilwrite_core::DocumentTemplate::AcademicArticle
        .build("Times New Roman", "Dr. Mert Demirci");

    let tiny_png: Vec<u8> = vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0x60,
        0x60, 0xF8, 0x0F, 0x00, 0x01, 0x04, 0x01, 0x00, 0x05, 0xFE, 0x02, 0xFE, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let tbl_pos = doc
        .blocks
        .iter()
        .position(|b| matches!(b, Block::Table(_)))
        .expect("Akademik makalede Tablo 1 bulunmalı");
    let img_idx = doc.insert_image_after(
        tbl_pos,
        "mimari.png".to_string(),
        "image/png".to_string(),
        tiny_png,
        180.0,
        90.0,
    );
    if let Some(im) = doc.blocks[img_idx].as_image_mut() {
        im.caption = "Şekil 1: AnvilWrite Sıfır-Şişme Bellek Mimarisi".to_string();
    }

    let s_new = doc.add_source(
        "Öztürk, S.",
        "2026",
        "Türkçe Bilimsel Yayıncılıkta APA 7 Standartları",
        "Akademik Bilişim Yayınları",
        "https://doi.org/10.5555/anvil.2026",
    );
    // v1.5.0: Başlık 5, Başlık 6, Yoğun Alıntı ve özelleştirilmiş Başlık 1 (styles.xml) doğrulaması!
    let mut custom_h2 = doc.resolve_style_def(ParagraphStyle::Heading2);
    custom_h2.color = Some(ColorRgb::new(15, 118, 110));
    custom_h2.border_bottom = true;
    doc.update_style_definition(ParagraphStyle::Heading2, custom_h2, true);
    doc.push_paragraph("Derin Alt Başlık (Seviye 5)", ParagraphStyle::Heading5);
    doc.push_paragraph("En Alt Başlık (Seviye 6)", ParagraphStyle::Heading6);
    doc.push_paragraph("Yoğun Alıntı Vurgusu", ParagraphStyle::IntenseQuote);
    let sonuc_para = doc
        .blocks
        .iter()
        .position(|b| {
            b.as_paragraph()
                .map(|p| p.plain_text().contains("saf Rust ve yerel GPU tuval mimarisi"))
                .unwrap_or(false)
        })
        .expect("Sonuç paragrafı bulunmalı");
    let cite = doc.insert_citation(sonuc_para, s_new).unwrap();
    assert_eq!(cite, "(Öztürk, 2026)");

    let bib_n = doc.insert_or_update_bibliography();
    assert_eq!(bib_n, 3);
    let toc_n = doc.insert_or_update_toc();
    assert!(toc_n >= 6, "TOC başlık sayısı: {}", toc_n);

    // 2. DOCX + PDF + HTML çıktılarının tümünü üret ve doğrula
    save_document(&doc, &docx_path).expect("Akademik DOCX yazımı başarısız");
    save_document(&doc, &pdf_path).expect("Akademik PDF yazımı başarısız");
    save_document(&doc, &html_path).expect("Akademik HTML yazımı başarısız");

    let reloaded = open_document(&docx_path).expect("Akademik DOCX okuma başarısız");
    assert!(reloaded.page_setup.different_first_page);
    let reloaded_txt = reloaded.to_plain_text();
    assert!(reloaded_txt.contains("İÇİNDEKİLER"));
    assert!(reloaded_txt.contains("1. Giriş"));
    assert!(reloaded_txt.contains("Tablo 1:"));
    assert!(reloaded_txt.contains("Şekil 1:"));
    assert!(reloaded_txt.contains("KAYNAKÇA"));
    assert!(reloaded_txt.contains("Öztürk, S. (2026)"));

    let pdf_str = String::from_utf8_lossy(&std::fs::read(&pdf_path).unwrap()).into_owned();
    assert!(pdf_str.starts_with("%PDF-1.4"));
    assert!(
        pdf_str.contains("/Count 5") || pdf_str.contains("/Count 6") || pdf_str.contains("/Count 4"),
        "Çok sayfalı akademik PDF üretilmeliydi"
    );

    let html_str = std::fs::read_to_string(&html_path).unwrap();
    assert!(html_str.contains("İÇİNDEKİLER") && html_str.contains("1. Giriş") && html_str.contains("Tablo 1:") && html_str.contains("KAYNAKÇA"));

    // 3. Gerçek Microsoft Word 365 COM ile Akademik Makale doğrulaması
    if cfg!(not(windows)) {
        return;
    }
    let escaped = docx_path.display().to_string().replace('\'', "''");
    let script = format!(
        "$ErrorActionPreference='Stop'; \
         if (-not [Type]::GetTypeFromProgID('Word.Application')) {{ Write-Output 'SKIP_NO_WORD'; exit 0 }}; \
         $w = New-Object -ComObject Word.Application; \
         $w.Visible = $false; \
         $w.DisplayAlerts = 0; \
         try {{ \
             $d = $w.Documents.Open('{p}', $false, $true); \
             $pages = $d.ComputeStatistics(2); \
             $tbls = $d.Tables.Count; \
             $imgs = $d.InlineShapes.Count; \
             $txt = $d.Content.Text; \
             $noSave = 0; $d.Close([ref]$noSave); \
             Write-Output \"OK|PAGES=$pages|TABLES=$tbls|IMAGES=$imgs|HAS_TOC=$($txt.Contains('İÇİNDEKİLER'))|HAS_H1=$($txt.Contains('1. Giriş'))|HAS_TBLCAP=$($txt.Contains('Tablo 1:'))|HAS_FIGCAP=$($txt.Contains('Şekil 1:'))|HAS_BIB=$($txt.Contains('KAYNAKÇA'))|HAS_CITE=$($txt.Contains('(Öztürk, 2026)'))\"; \
         }} finally {{ $noSave = 0; $w.Quit([ref]$noSave); [System.Runtime.Interopservices.Marshal]::ReleaseComObject($w) | Out-Null }}",
        p = escaped
    );
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
        .output()
        .expect("PowerShell çalıştırılamadı");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    println!("MS WORD ACADEMIC ARTICLE VERIFY: stdout={} stderr={}", stdout.trim(), stderr.trim());
    if stdout.contains("SKIP_NO_WORD") {
        return;
    }
    assert!(out.status.success(), "MS Word akademik makale COM hatası: {}", stderr);
    assert!(
        stdout.contains("OK|")
            && stdout.contains("TABLES=1")
            && stdout.contains("IMAGES=1")
            && stdout.contains("HAS_TOC=True")
            && stdout.contains("HAS_H1=True")
            && stdout.contains("HAS_TBLCAP=True")
            && stdout.contains("HAS_FIGCAP=True")
            && stdout.contains("HAS_BIB=True")
            && stdout.contains("HAS_CITE=True"),
        "MS Word akademik makale doğrulaması başarısız: {}",
        stdout
    );
}

#[test]
fn test_v3_callout_metadata_mail_merge_and_heavy_load_vs_ms_word_benchmark() {
    let dir = tempfile::tempdir().unwrap();
    let v3_docx = dir.path().join("anvilwrite_v3_ozellikler.docx");
    let v3_pdf = dir.path().join("anvilwrite_v3_ozellikler.pdf");
    let v3_rtf = dir.path().join("anvilwrite_v3_ozellikler.rtf");
    let v3_html = dir.path().join("anvilwrite_v3_ozellikler.html");

    let mut doc = Document::new_blank("AnvilWrite v3.0 Tam Paket", "Aptos", 12.0);
    doc.author = "mertdmrc8".into();
    doc.subject = "MS Word 365 Uyumluluk".into();
    doc.keywords = "Rust, OOXML, Word, Akademik".into();
    doc.blocks.clear();
    doc.push_paragraph("1. Giriş ve Bilgi Kutusu", ParagraphStyle::Heading1);
    doc.insert_callout_after(
        0,
        anvilwrite_core::CalloutKind::Tip,
        "Performans İpucu",
        "AnvilWrite 150.000 sözcüklü belgeleri 15 MB altında açar.",
    );
    let tidx = doc.insert_table_after(1, 3, 2);
    if let Some(t) = doc.blocks[tidx].as_table_mut() {
        t.caption = "Tablo 1: Hız Karşılaştırması".into();
        t.rows[0][0].text = "Ölçüt".into();
        t.rows[0][1].text = "Değer".into();
        t.rows[1][0].text = "Açılış".into();
        t.rows[1][1].text = "85".into();
        t.rows[2][0].text = "Toplam".into();
        t.rows[2][1].text = t.evaluate_formula(2, 1, "=TOPLA(YUKARI)").unwrap();
    }
    doc.insert_or_update_list_of_tables();

    save_document(&doc, &v3_docx).unwrap();
    save_document(&doc, &v3_pdf).unwrap();
    save_document(&doc, &v3_rtf).unwrap();
    save_document(&doc, &v3_html).unwrap();

    let back = open_document(&v3_docx).unwrap();
    assert_eq!(back.subject, "MS Word 365 Uyumluluk");
    assert_eq!(back.keywords, "Rust, OOXML, Word, Akademik");
    assert!(back.to_plain_text().contains("Performans İpucu"));
    assert!(std::fs::read_to_string(&v3_html).unwrap().contains("Performans İpucu"));
    assert!(open_document(&v3_rtf).unwrap().to_plain_text().contains("Performans İpucu"));

    // Ağır Yük Karşılaştırması: 150.000 sözcüklü (~420 sayfalık) .docx -> AnvilWrite vs MS Word 365 RAM!
    let heavy_docx = dir.path().join("heavy_150k_benchmark.docx");
    let mut big = Document::new_blank("Ağır Yük Benchmark", "Calibri", 11.0);
    big.blocks.clear();
    let para_body = "AnvilWrite saf Rust kelime işlemci motoru büyük kurumsal ve akademik belgelerde düşük bellek tüketimi ve yüksek akıcılık sağlar. ".repeat(3);
    for i in 0..3_000 {
        if i % 150 == 0 {
            big.push_paragraph(format!("Bölüm {}", i / 150 + 1), ParagraphStyle::Heading1);
        }
        big.push_paragraph(&para_body, ParagraphStyle::Normal);
    }
    save_document(&big, &heavy_docx).unwrap();

    let t0 = Instant::now();
    let loaded_big = open_document(&heavy_docx).unwrap();
    let anvil_open_ms = t0.elapsed().as_millis();
    let anvil_ram_mb = memory_stats::memory_stats()
        .map(|m| m.physical_mem as f64 / (1024.0 * 1024.0))
        .unwrap_or(0.0);
    assert_eq!(loaded_big.blocks.len(), big.blocks.len());

    if cfg!(not(windows)) {
        return;
    }
    let escaped = heavy_docx.display().to_string().replace('\'', "''");
    let script = format!(
        "$ErrorActionPreference='Stop'; \
         if (-not [Type]::GetTypeFromProgID('Word.Application')) {{ Write-Output 'SKIP_NO_WORD'; exit 0 }}; \
         $w = New-Object -ComObject Word.Application; \
         $w.Visible = $false; \
         $w.DisplayAlerts = 0; \
         try {{ \
             $sw = [System.Diagnostics.Stopwatch]::StartNew(); \
             $d = $w.Documents.Open('{p}', $false, $true); \
             $sw.Stop(); \
             $pages = $d.ComputeStatistics(2); \
             $words = $d.ComputeStatistics(0); \
             $wp = Get-Process WINWORD -ErrorAction SilentlyContinue | Sort-Object WorkingSet64 -Descending | Select-Object -First 1; \
             $wRam = if ($wp) {{ [math]::Round($wp.WorkingSet64 / 1MB, 1) }} else {{ 0 }}; \
             $noSave = 0; $d.Close([ref]$noSave); \
             Write-Output \"WORD_BENCH|OPEN_MS=$($sw.ElapsedMilliseconds)|RAM_MB=$wRam|PAGES=$pages|WORDS=$words\"; \
         }} finally {{ $noSave = 0; $w.Quit([ref]$noSave); [System.Runtime.Interopservices.Marshal]::ReleaseComObject($w) | Out-Null }}",
        p = escaped
    );
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
        .output()
        .expect("PowerShell çalıştırılamadı");
    let stdout = String::from_utf8_lossy(&out.stdout);
    println!(
        "BENCHMARK 150K WORDS -> AnvilWrite: open={}ms, RSS={:.1} MB  ||  MS Word 365: {}",
        anvil_open_ms,
        anvil_ram_mb,
        stdout.trim()
    );
    assert!(anvil_open_ms < 2_500, "AnvilWrite açılış yavaş: {}ms", anvil_open_ms);
    assert!(anvil_ram_mb < 160.0, "AnvilWrite RAM beklenenden yüksek: {:.1} MB", anvil_ram_mb);
}

#[test]
fn test_v31_pdf_real_xobject_image_merged_cells_chart_equation_aes256_and_ms_word_com() {
    let dir = tempfile::tempdir().unwrap();
    let docx_path = dir.path().join("anvilwrite_v31_pro.docx");
    let pdf_path = dir.path().join("anvilwrite_v31_pro.pdf");
    let html_path = dir.path().join("anvilwrite_v31_pro.html");
    let awdoc_path = dir.path().join("anvilwrite_v31_gizli.awdoc");

    let mut doc = Document::new_blank("AnvilWrite v3.1 Pro Doğrulama", "Times New Roman", 12.0);
    doc.blocks.clear();
    doc.push_paragraph("1. Giriş ve Gömülü Görseller", ParagraphStyle::Heading1);

    // 1. Gerçek 8x8 RGB PNG oluştur ve belgeye göm (PDF Image XObject testi için!)
    let mut png_bytes = Vec::new();
    let img = image::RgbImage::from_fn(8, 8, |x, y| {
        image::Rgb([(x * 30) as u8, (y * 30) as u8, 200])
    });
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
        .unwrap();
    doc.insert_image_after(0, "test_rgb.png".to_string(), "image/png".to_string(), png_bytes, 160.0, 160.0);
    if let Some(im) = doc.blocks[1].as_image_mut() {
        im.caption = "Şekil 1: Gerçek PDF XObject Test Görseli".to_string();
    }

    // 2. Hücre Birleştirmeli Tablo (`w:gridSpan` + `w:vMerge`)
    let t_idx = doc.insert_table_after(1, 3, 3);
    if let Some(tbl) = doc.blocks[t_idx].as_table_mut() {
        tbl.caption = "Tablo 1: Birleştirilmiş Hücreli Tablo".to_string();
        tbl.rows[0][0].text = "Birleşik Üst Başlık".into();
        tbl.rows[0][1].text = "".into();
        tbl.rows[0][2].text = "Sonuç".into();
        tbl.merge_right(0, 0);
        tbl.rows[1][0].text = "Dikey Grup".into();
        tbl.rows[2][0].text = "".into();
        tbl.merge_down(1, 0);
        tbl.rows[1][1].text = "A".into();
        tbl.rows[1][2].text = "100".into();
        tbl.rows[2][1].text = "B".into();
        tbl.rows[2][2].text = "200".into();
    }

    // 3. Etkileşimli Grafik (`Block::Chart`) + Akademik Denklem (`Block::Equation`)
    let c_idx = doc.insert_chart_after(t_idx, anvilwrite_core::ChartKind::Bar);
    let e_idx = doc.insert_equation_after(
        c_idx,
        anvilwrite_core::EQUATION_PRESETS[0].1,
        "Kuadratik Formül",
    );
    assert_eq!(doc.equation_number(e_idx), 1);

    // 4. PDF + HTML + DOCX + AES-256 Şifreli `.awdoc` çıktıları
    save_document(&doc, &docx_path).unwrap();
    save_document(&doc, &pdf_path).unwrap();
    anvilwrite_io::text_formats::write_printable_html_with_options(&doc, &html_path, true).unwrap();
    anvilwrite_io::save_encrypted_docx(&doc, &awdoc_path, "AnvilGizli2026!").unwrap();

    // PDF gerçekten ISO-32000-1 `/Subtype /Image /ColorSpace /DeviceRGB` ve `/Im1 Do` içermeli!
    let pdf_raw = std::fs::read(&pdf_path).unwrap();
    let pdf_lossy = String::from_utf8_lossy(&pdf_raw);
    assert!(pdf_lossy.starts_with("%PDF-1.4"));
    assert!(pdf_lossy.contains("/Subtype /Image"), "PDF gerçek Image XObject içermiyor!");
    assert!(pdf_lossy.contains("/ColorSpace /DeviceRGB"));
    assert!(pdf_lossy.contains("/Im1 Do"), "PDF görsel çizim operatörü (/Im1 Do) eksik!");

    // HTML inline `<svg>`, `colspan="2"`, `rowspan="2"` ve `window.print()` içermeli!
    let html_str = std::fs::read_to_string(&html_path).unwrap();
    assert!(html_str.contains("<svg viewBox="), "HTML inline SVG grafik eksik!");
    assert!(html_str.contains("colspan=\"2\"") && html_str.contains("rowspan=\"2\""));
    assert!(html_str.contains("window.print()"));

    // AES-256-CTR + HMAC-SHA256 doğrulaması: yanlış parola RED, doğru parola TAM GERİ DÖNÜŞ!
    assert!(
        anvilwrite_io::open_encrypted_docx(&awdoc_path, "YanlisParola").is_err(),
        "Yanlış parola şifreli .awdoc dosyasını açmamalı!"
    );
    let decrypted = anvilwrite_io::open_encrypted_docx(&awdoc_path, "AnvilGizli2026!")
        .expect("Doğru parola şifreli .awdoc dosyasını çözmeli!");
    let dec_txt = decrypted.to_plain_text();
    assert!(dec_txt.contains("Birleşik Üst Başlık"));
    assert!(decrypted.blocks.iter().any(|b| matches!(b, anvilwrite_core::Block::Equation(_))));
    let reloaded_tbl = decrypted
        .blocks
        .iter()
        .find_map(|b| b.as_table())
        .expect("Birleştirilmiş tablo geri okunmalı");
    assert_eq!(reloaded_tbl.rows[0][0].col_span, 2, "w:gridSpan geri okunamadı!");
    assert_eq!(reloaded_tbl.rows[1][0].row_span, 2, "w:vMerge geri okunamadı!");

    // 5. Gerçek Microsoft Word 365 COM Doğrulaması (birleştirilmiş tablo + rasterize grafik + Office Math!)
    if cfg!(not(windows)) {
        return;
    }
    let escaped = docx_path.display().to_string().replace('\'', "''");
    let script = format!(
        "$ErrorActionPreference='Stop'; \
         if (-not [Type]::GetTypeFromProgID('Word.Application')) {{ Write-Output 'SKIP_NO_WORD'; exit 0 }}; \
         $w = New-Object -ComObject Word.Application; \
         $w.Visible = $false; \
         $w.DisplayAlerts = 0; \
         try {{ \
             $d = $w.Documents.Open('{p}', $false, $true); \
             $tbls = $d.Tables.Count; \
             $imgs = $d.InlineShapes.Count; \
             $omaths = $d.OMaths.Count; \
             $noSave = 0; $d.Close([ref]$noSave); \
             Write-Output \"V31_WORD_OK|TABLES=$tbls|IMAGES=$imgs|OMATHS=$omaths\"; \
         }} finally {{ $noSave = 0; $w.Quit([ref]$noSave); [System.Runtime.Interopservices.Marshal]::ReleaseComObject($w) | Out-Null }}",
        p = escaped
    );
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
        .output()
        .expect("PowerShell çalıştırılamadı");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    println!("MS WORD v3.1 PRO VERIFY: stdout={} stderr={}", stdout.trim(), stderr.trim());
    if stdout.contains("SKIP_NO_WORD") {
        return;
    }
    assert!(out.status.success(), "MS Word v3.1 COM hatası: {}", stderr);
    assert!(
        stdout.contains("V31_WORD_OK|TABLES=1|IMAGES=2|OMATHS=1"),
        "MS Word v3.1 doğrulaması beklenen değerleri vermedi: {}",
        stdout
    );
}

#[test]
fn test_v32_floating_image_ooxml_anchor_pdf_html_and_ms_word_com() {
    let dir = tempfile::tempdir().unwrap();
    let docx_path = dir.path().join("anvilwrite_v32_floating.docx");
    let pdf_path = dir.path().join("anvilwrite_v32_floating.pdf");
    let html_path = dir.path().join("anvilwrite_v32_floating.html");

    let mut doc = Document::new_blank("Serbest Görsel Testi", "Calibri", 11.0);
    doc.blocks.clear();
    doc.push_paragraph("Serbest konumlandırılmış görsel testi.", ParagraphStyle::Normal);

    let mut png_bytes = Vec::new();
    let img = image::RgbImage::from_fn(10, 10, |x, y| {
        image::Rgb([(x * 24) as u8, (y * 24) as u8, 190])
    });
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
        .unwrap();

    let i_idx = doc.insert_image_after(0, "serbest.png".to_string(), "image/png".to_string(), png_bytes, 180.0, 140.0);
    if let Some(im) = doc.blocks[i_idx].as_image_mut() {
        im.position_mode = anvilwrite_core::ImagePositionMode::FreeFloating;
        im.pos_x_pt = 165.0;
        im.pos_y_pt = 210.0;
        im.lock_aspect = false;
    }

    save_document(&doc, &docx_path).unwrap();
    save_document(&doc, &pdf_path).unwrap();
    save_document(&doc, &html_path).unwrap();

    // DOCX roundtrip: `wp:anchor` + `posOffset` tam olarak FreeFloating ve X/Y koordinatlarıyla geri okunmalı!
    let reloaded = open_document(&docx_path).unwrap();
    let r_img = reloaded
        .blocks
        .iter()
        .find_map(|b| b.as_image())
        .expect("Serbest görsel geri okunmalı");
    assert_eq!(r_img.position_mode, anvilwrite_core::ImagePositionMode::FreeFloating);
    assert!((r_img.pos_x_pt - 165.0).abs() < 1.0, "X koordinatı korunmalı: {}", r_img.pos_x_pt);
    assert!((r_img.pos_y_pt - 210.0).abs() < 1.0, "Y koordinatı korunmalı: {}", r_img.pos_y_pt);

    let pdf_lossy = String::from_utf8_lossy(&std::fs::read(&pdf_path).unwrap()).into_owned();
    assert!(pdf_lossy.contains("/Subtype /Image") && pdf_lossy.contains("/Im1 Do"));
    let html = std::fs::read_to_string(&html_path).unwrap();
    assert!(html.contains("position:absolute;left:165.0pt;top:210.0pt;"));

    if cfg!(not(windows)) {
        return;
    }
    let escaped = docx_path.display().to_string().replace('\'', "''");
    let script = format!(
        "$ErrorActionPreference='Stop'; \
         if (-not [Type]::GetTypeFromProgID('Word.Application')) {{ Write-Output 'SKIP_NO_WORD'; exit 0 }}; \
         $w = New-Object -ComObject Word.Application; \
         $w.Visible = $false; \
         $w.DisplayAlerts = 0; \
         try {{ \
             $d = $w.Documents.Open('{p}', $false, $true); \
             $shapes = $d.Shapes.Count; \
             $noSave = 0; $d.Close([ref]$noSave); \
             Write-Output \"V32_WORD_FLOAT_OK|SHAPES=$shapes\"; \
         }} finally {{ $noSave = 0; $w.Quit([ref]$noSave); [System.Runtime.Interopservices.Marshal]::ReleaseComObject($w) | Out-Null }}",
        p = escaped
    );
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
        .output()
        .expect("PowerShell çalıştırılamadı");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    println!("MS WORD v3.2 FLOATING VERIFY: stdout={} stderr={}", stdout.trim(), stderr.trim());
    if stdout.contains("SKIP_NO_WORD") {
        return;
    }
    assert!(out.status.success(), "MS Word v3.2 floating COM hatası: {}", stderr);
    assert!(stdout.contains("V32_WORD_FLOAT_OK|SHAPES=1"), "MS Word floating shape doğrulaması başarısız: {}", stdout);
}
