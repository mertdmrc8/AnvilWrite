//! `.txt`, `.md` (Markdown) ve yazdırmaya/PDF'e hazır `.html` okuyucu/yazıcıları.

use std::fs;
use std::path::Path;

use anvilwrite_core::{
    Alignment, Block, ColorRgb, Document, ListKind, Paragraph, ParagraphStyle, TableBlock,
    TableCell, TextRun, TextStyle,
};
use encoding_rs::{UTF_16BE, UTF_16LE, WINDOWS_1254};

use crate::docx_writer::push_xml_escaped;
use crate::{atomic_fs, IoError};

/// HTML/Markdown dışa aktarımları için güvenli köprü URL şema izin listesi (`http:`, `https:`, `mailto:` veya `#` iç çapa).
pub fn sanitize_hyperlink_url(url: &str) -> Option<&str> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.bytes().any(|b| b < 0x20 || b == 0x7F) {
        return None;
    }
    if trimmed.starts_with('#') {
        return Some(trimmed);
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("mailto:")
    {
        Some(trimmed)
    } else {
        None
    }
}

/// HTML `data:` URI gömülü görselleri için sıkı MIME türü izin listesi.
pub fn sanitize_image_mime(mime: &str) -> &'static str {
    match mime.trim().to_ascii_lowercase().as_str() {
        "image/png" => "image/png",
        "image/jpeg" => "image/jpeg",
        "image/gif" => "image/gif",
        "image/webp" => "image/webp",
        _ => "image/png",
    }
}

fn escape_md_table_cell(text: &str) -> String {
    text.replace('|', "\\|")
        .replace("\r\n", "<br>")
        .replace('\n', "<br>")
}

#[inline]
fn safe_chart_val(v: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// Ham baytları UTF-8, UTF-16 veya Windows-1254 (Türkçe) olarak güvenle çözer.
fn decode_bytes_smart(raw: &[u8]) -> String {
    if raw.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&raw[3..]).into_owned();
    }
    if raw.starts_with(&[0xFF, 0xFE]) {
        return UTF_16LE.decode(&raw[2..]).0.into_owned();
    }
    if raw.starts_with(&[0xFE, 0xFF]) {
        return UTF_16BE.decode(&raw[2..]).0.into_owned();
    }
    if let Ok(s) = std::str::from_utf8(raw) {
        return s.to_string();
    }
    WINDOWS_1254.decode(raw).0.into_owned()
}

const MAX_PLAIN_FILE_BYTES: u64 = 64 * 1024 * 1024;

pub fn read_txt(path: &Path) -> Result<Document, IoError> {
    if fs::metadata(path)?.len() > MAX_PLAIN_FILE_BYTES {
        return Err(IoError::InvalidFormat(
            "Metin dosyası 64 MB güvenlik sınırını aşıyor.".to_string(),
        ));
    }
    let raw = fs::read(path)?;
    let text = decode_bytes_smart(&raw);
    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Belge")
        .to_string();

    let mut doc = Document::new_blank(&title, "Calibri", 11.0);
    doc.blocks.clear();
    for line in text.replace("\r\n", "\n").split('\n') {
        doc.push_paragraph(line, ParagraphStyle::Normal);
    }
    doc.ensure_non_empty();
    Ok(doc)
}

pub fn write_txt(doc: &Document, path: &Path) -> Result<(), IoError> {
    atomic_fs::write_atomic(path, doc.to_plain_text().as_bytes())?;
    Ok(())
}

pub fn read_markdown(path: &Path) -> Result<Document, IoError> {
    if fs::metadata(path)?.len() > MAX_PLAIN_FILE_BYTES {
        return Err(IoError::InvalidFormat(
            "Markdown dosyası 64 MB güvenlik sınırını aşıyor.".to_string(),
        ));
    }
    let raw = fs::read(path)?;
    let text = decode_bytes_smart(&raw).replace("\r\n", "\n");
    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Belge")
        .to_string();

    let mut doc = Document::new_blank(&title, "Calibri", 11.0);
    doc.blocks.clear();

    let lines: Vec<&str> = text.lines().collect();
    let mut in_code_fence = false;
    let mut li = 0usize;
    while li < lines.len() {
        let line = lines[li];
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_code_fence = !in_code_fence;
            li += 1;
            continue;
        }
        if in_code_fence {
            doc.push_paragraph(line, ParagraphStyle::Code);
            li += 1;
            continue;
        }
        if trimmed.is_empty() {
            li += 1;
            continue;
        }
        if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            doc.blocks.push(Block::HorizontalRule);
            li += 1;
            continue;
        }

        // GFM Markdown Tablo blokları (`| col1 | col2 |` + `| --- | --- |`) -> gerçek `Block::Table`!
        if trimmed.starts_with('|')
            && trimmed.ends_with('|')
            && li + 1 < lines.len()
            && is_md_table_separator(lines[li + 1].trim())
        {
            let header_cells = split_md_table_row(trimmed);
            let mut rows: Vec<Vec<TableCell>> = Vec::new();
            let mut hdr_row: Vec<TableCell> = header_cells
                .into_iter()
                .map(|c| {
                    let mut cell = TableCell {
                        text: c,
                        ..TableCell::default()
                    };
                    cell.bold = true;
                    cell.shading = Some(ColorRgb::new(235, 241, 250));
                    cell
                })
                .collect();
            if hdr_row.is_empty() {
                hdr_row.push(TableCell::default());
            }
            rows.push(hdr_row);
            li += 2; // başlık + ayırıcı satırı geç
            while li < lines.len() && rows.len() < 2000 {
                let row_t = lines[li].trim();
                if !row_t.starts_with('|') || !row_t.contains('|') {
                    break;
                }
                let cells = split_md_table_row(row_t)
                    .into_iter()
                    .map(|c| TableCell {
                        text: c,
                        ..TableCell::default()
                    })
                    .collect();
                rows.push(cells);
                li += 1;
            }
            let tid = doc.alloc_id();
            let mut tbl = TableBlock {
                id: tid,
                rows,
                header_row: true,
                show_borders: true,
                caption: String::new(),
                linked_grid_source: None,
                col_widths_pct: Vec::new(),
            };
            tbl.sanitize_merges();
            doc.blocks.push(Block::Table(tbl));
            continue;
        }

        let (p_style, list_kind, content) = if let Some(rest) = trimmed.strip_prefix("###### ") {
            (ParagraphStyle::Heading6, ListKind::None, rest)
        } else if let Some(rest) = trimmed.strip_prefix("##### ") {
            (ParagraphStyle::Heading5, ListKind::None, rest)
        } else if let Some(rest) = trimmed.strip_prefix("#### ") {
            (ParagraphStyle::Heading4, ListKind::None, rest)
        } else if let Some(rest) = trimmed.strip_prefix("### ") {
            (ParagraphStyle::Heading3, ListKind::None, rest)
        } else if let Some(rest) = trimmed.strip_prefix("## ") {
            (ParagraphStyle::Heading2, ListKind::None, rest)
        } else if let Some(rest) = trimmed.strip_prefix("# ") {
            (ParagraphStyle::Heading1, ListKind::None, rest)
        } else if let Some(rest) = trimmed.strip_prefix("> ") {
            (ParagraphStyle::Quote, ListKind::None, rest)
        } else if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            (ParagraphStyle::Normal, ListKind::Bullet, rest)
        } else if let Some(rest) = strip_md_numbered(trimmed) {
            (ParagraphStyle::Normal, ListKind::Numbered, rest)
        } else {
            (ParagraphStyle::Normal, ListKind::None, line)
        };

        let id = doc.alloc_id();
        let mut p = Paragraph::new(id);
        p.list_kind = list_kind;
        if p_style != ParagraphStyle::Normal {
            p.apply_paragraph_style(p_style, &doc.default_font);
        }
        let base_style = p.primary_style();
        p.runs = parse_md_inline(content, &base_style);
        p.merge_adjacent_runs();
        doc.blocks.push(Block::Paragraph(p));
        li += 1;
    }

    doc.ensure_non_empty();
    Ok(doc)
}

fn is_md_table_separator(line: &str) -> bool {
    if !line.starts_with('|') || !line.contains('-') {
        return false;
    }
    let trimmed = line.trim_matches('|');
    if trimmed.is_empty() {
        return false;
    }
    trimmed.split('|').all(|seg| {
        let s = seg.trim();
        !s.is_empty() && s.chars().all(|c| c == '-' || c == ':') && s.contains('-')
    })
}

fn split_md_table_row(line: &str) -> Vec<String> {
    let inner = line.strip_prefix('|').unwrap_or(line);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&'|') {
            chars.next();
            cur.push('|');
        } else if c == '|' {
            cells.push(cur.trim().replace("<br>", "\n").replace("<br/>", "\n"));
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    cells.push(cur.trim().replace("<br>", "\n").replace("<br/>", "\n"));
    cells
}

fn strip_md_numbered(s: &str) -> Option<&str> {
    let dot = s.find(". ")?;
    if dot > 0 && dot <= 4 && s[..dot].chars().all(|c| c.is_ascii_digit()) {
        Some(&s[dot + 2..])
    } else {
        None
    }
}

fn parse_md_inline(input: &str, base: &TextStyle) -> Vec<TextRun> {
    let mut runs = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0usize;
    let mut bold = base.bold;
    let mut italic = base.italic;
    let mut strike = base.strikethrough;
    let mut buf = String::new();

    let flush = |buf: &mut String, runs: &mut Vec<TextRun>, b: bool, it: bool, st: bool| {
        if !buf.is_empty() {
            let mut style = base.clone();
            style.bold = b;
            style.italic = it;
            style.strikethrough = st;
            runs.push(TextRun::new(std::mem::take(buf), style));
        }
    };

    while i < chars.len() {
        // Markdown köprü sözdizimi: `[etiket](https://...)` (yalnızca güvenli URL şemaları!)
        if chars[i] == '[' {
            if let Some(close_b) = (i + 1..chars.len()).find(|&k| chars[k] == ']') {
                if close_b + 1 < chars.len() && chars[close_b + 1] == '(' {
                    if let Some(close_p) = (close_b + 2..chars.len()).find(|&k| chars[k] == ')') {
                        let lbl: String = chars[i + 1..close_b].iter().collect();
                        let url_raw: String = chars[close_b + 2..close_p].iter().collect();
                        if let Some(safe_url) = sanitize_hyperlink_url(&url_raw) {
                            flush(&mut buf, &mut runs, bold, italic, strike);
                            let mut l_st = base.clone();
                            l_st.bold = bold;
                            l_st.italic = italic;
                            l_st.strikethrough = strike;
                            l_st.underline = true;
                            l_st.color = Some(ColorRgb::WORD_BLUE);
                            l_st.hyperlink = Some(safe_url.to_string());
                            runs.push(TextRun::new(lbl, l_st));
                            i = close_p + 1;
                            continue;
                        }
                    }
                }
            }
        }
        if i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '*' {
            flush(&mut buf, &mut runs, bold, italic, strike);
            bold = !bold;
            i += 2;
        } else if i + 1 < chars.len() && chars[i] == '~' && chars[i + 1] == '~' {
            flush(&mut buf, &mut runs, bold, italic, strike);
            strike = !strike;
            i += 2;
        } else if chars[i] == '*' {
            flush(&mut buf, &mut runs, bold, italic, strike);
            italic = !italic;
            i += 1;
        } else {
            buf.push(chars[i]);
            i += 1;
        }
    }
    flush(&mut buf, &mut runs, bold, italic, strike);
    if runs.is_empty() {
        runs.push(TextRun::new("", base.clone()));
    }
    runs
}

pub fn write_markdown(doc: &Document, path: &Path) -> Result<(), IoError> {
    let mut out = String::new();
    for (idx, block) in doc.blocks.iter().enumerate() {
        match block {
            Block::PageBreak => out.push_str("\n---\n\n"),
            Block::HorizontalRule => out.push_str("\n---\n\n"),
            Block::Table(tbl) => {
                if !tbl.caption.trim().is_empty() {
                    out.push_str(&format!("*{}*\n\n", tbl.caption.trim()));
                }
                for (r_idx, row) in tbl.rows.iter().enumerate() {
                    out.push('|');
                    for cell in row {
                        out.push(' ');
                        out.push_str(&escape_md_table_cell(&cell.text));
                        out.push_str(" |");
                    }
                    out.push('\n');
                    if r_idx == 0 {
                        out.push('|');
                        for _ in row {
                            out.push_str(" --- |");
                        }
                        out.push('\n');
                    }
                }
                out.push('\n');
            }
            Block::Image(im) => {
                out.push_str(&format!("![{}]({})\n\n", im.caption, im.filename));
            }
            Block::Callout(cb) => {
                out.push_str(&format!("> **{}**: {}\n\n", cb.title, cb.body));
            }
            Block::Chart(ch) => {
                out.push_str(&format!("**{}** ({})\n\n", ch.title, ch.kind.label_tr()));
                out.push_str("| Kategori | Değer |\n| --- | --- |\n");
                for (lbl, &val) in ch.categories.iter().zip(ch.values.iter()) {
                    out.push_str(&format!(
                        "| {} | {:.2} |\n",
                        escape_md_table_cell(lbl),
                        safe_chart_val(val)
                    ));
                }
                out.push('\n');
            }
            Block::Equation(eq) => {
                out.push_str(&format!("$$\n{}\n$$\n\n", eq.latex));
            }
            Block::Shape(sh) => {
                if sh.subtitle.trim().is_empty() {
                    out.push_str(&format!("> **[{}] {}**\n\n", sh.kind.label_tr(), sh.title));
                } else {
                    out.push_str(&format!(
                        "> **[{}] {}** — {}\n\n",
                        sh.kind.label_tr(),
                        sh.title,
                        sh.subtitle
                    ));
                }
            }
            Block::Paragraph(p) => {
                let prefix = match p.style {
                    ParagraphStyle::Title | ParagraphStyle::Heading1 => "# ".to_string(),
                    ParagraphStyle::Heading2 => "## ".to_string(),
                    ParagraphStyle::Heading3 => "### ".to_string(),
                    ParagraphStyle::Heading4 => "#### ".to_string(),
                    ParagraphStyle::Heading5 => "##### ".to_string(),
                    ParagraphStyle::Heading6 => "###### ".to_string(),
                    ParagraphStyle::Quote | ParagraphStyle::IntenseQuote => "> ".to_string(),
                    _ => match p.list_kind {
                        ListKind::Bullet => format!("{}- ", "  ".repeat(p.list_level as usize)),
                        ListKind::Numbered => {
                            format!(
                                "{}{}. ",
                                "  ".repeat(p.list_level as usize),
                                doc.numbered_list_index(idx)
                            )
                        }
                        ListKind::None => String::new(),
                    },
                };
                if p.style == ParagraphStyle::Code {
                    out.push_str("```\n");
                    out.push_str(&p.plain_text());
                    out.push_str("\n```\n\n");
                } else {
                    out.push_str(&prefix);
                    let hp = doc.heading_number_prefix(idx);
                    if !hp.is_empty() && !p.plain_text().trim_start().starts_with(hp.trim()) {
                        out.push_str(&hp);
                    }
                    let is_heading =
                        p.style == ParagraphStyle::Title || p.style.heading_level().is_some();
                    for run in &p.runs {
                        if run.text.is_empty() {
                            continue;
                        }
                        let mut seg = run.text.clone();
                        if !is_heading && run.style.bold && !p.style.default_bold() {
                            seg = format!("**{}**", seg);
                        }
                        if run.style.italic && !p.style.default_italic() {
                            seg = format!("*{}*", seg);
                        }
                        if run.style.strikethrough {
                            seg = format!("~~{}~~", seg);
                        }
                        if let Some(url) = &run.style.hyperlink {
                            if let Some(safe_url) = sanitize_hyperlink_url(url) {
                                seg = format!("[{}]({})", seg, safe_url);
                            }
                        }
                        out.push_str(&seg);
                    }
                    out.push_str("\n\n");
                }
            }
        }
    }
    if !doc.endnotes.is_empty() {
        out.push_str("## SONNOTLAR\n\n");
        for (ei, en) in doc.endnotes.iter().enumerate() {
            out.push_str(&format!(
                "[{}] {}\n\n",
                anvilwrite_core::format_roman_lower(ei + 1),
                en.text
            ));
        }
    }
    atomic_fs::write_atomic(path, out.as_bytes())?;
    Ok(())
}

/// Yazdırma ve Tarayıcıdan PDF Kaydetme için tam biçimlendirilmiş A4/Letter HTML üretir.
/// HTML/CSS font-family enjeksiyonunu önler (`'`, `"`, `<`, `>`, `;`, `{`, `}`, `\` temizlenir).
fn sanitize_css_font(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|&c| {
            c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.')
        })
        .take(64)
        .collect();
    if cleaned.trim().is_empty() {
        "Calibri".to_string()
    } else {
        cleaned.trim().to_string()
    }
}

/// Yazdırılabilir HTML çıktısı için sayfa numarası & yazıcı üstverisi.
#[derive(Clone, Debug, Default)]
pub struct HtmlPrintMeta {
    /// Her çıkış sayfasının orijinal belge sayfa numarası (1-tabanlı; boşsa `1..=N` kullanılır).
    pub page_numbers: Vec<usize>,
    /// Orijinal toplam belge sayfa sayısı (0 ise çıkış sayfa sayısı kullanılır).
    pub total_original_pages: usize,
    /// Hedef yazıcı adı (araç çubuğu rozeti için).
    pub printer_name: String,
    /// Kopya sayısı (rozet için).
    pub copies: u32,
    /// Filtreli baskıda her dipnotun orijinal 1-tabanlı numarası (boşsa `1..=N`).
    pub footnote_numbers: Vec<usize>,
    /// Filtreli baskıda her sonnotun orijinal 1-tabanlı numarası (boşsa `1..=N`).
    pub endnote_numbers: Vec<usize>,
}

pub fn write_printable_html(doc: &Document, path: &Path) -> Result<(), IoError> {
    write_printable_html_with_options(doc, path, false)
}

/// İsteğe bağlı otomatik `window.print()` tetikleyici ile yazdırmaya hazır HTML üretir.
pub fn write_printable_html_with_options(
    doc: &Document,
    path: &Path,
    auto_print: bool,
) -> Result<(), IoError> {
    write_printable_html_with_meta(doc, path, auto_print, &HtmlPrintMeta::default())
}

/// Çok sayfalı, her sayfada ayrı üst/alt bilgi, sayfa numarası, filigran ve serbest görsel
/// konumlandırmasına sahip CSS Paged Media L3 uyumlu baskı HTML'i üretir.
pub fn write_printable_html_with_meta(
    doc: &Document,
    path: &Path,
    auto_print: bool,
    meta: &HtmlPrintMeta,
) -> Result<(), IoError> {
    let (w_mm, h_mm) = doc.page_setup.dimensions_mm();
    let m = doc.page_setup.margins;
    let safe_default_font = sanitize_css_font(&doc.default_font);

    // Belgeyi gerçek sayfa kesmelerine göre sayfalara böl (Block::PageBreak + p.page_break_before)
    let mut html_pages: Vec<Vec<usize>> = vec![Vec::new()];
    for (idx, block) in doc.blocks.iter().enumerate() {
        match block {
            Block::PageBreak => {
                html_pages.push(Vec::new());
            }
            Block::Paragraph(p) => {
                if p.page_break_before && !html_pages.last().map(|v| v.is_empty()).unwrap_or(true) {
                    html_pages.push(Vec::new());
                }
                html_pages.last_mut().unwrap().push(idx);
            }
            _ => {
                html_pages.last_mut().unwrap().push(idx);
            }
        }
    }
    let page_count = html_pages.len().max(1);
    let total_display_pages = if meta.total_original_pages > 0 {
        meta.total_original_pages
    } else {
        page_count
    };

    let mut html = String::with_capacity(8192);
    html.push_str("<!DOCTYPE html><html lang=\"tr\"><head><meta charset=\"UTF-8\"><title>");
    push_xml_escaped(&mut html, &doc.title);
    html.push_str("</title><style>");
    // CSS Paged Media L3: explicit mm boyutlarda landscape/portrait anahtar kelimesi KULLANILMAZ (zaten w_mm/h_mm çevrilmiştir)!
    html.push_str(&format!(
        "@page {{ size: {:.1}mm {:.1}mm; margin: {:.1}mm {:.1}mm {:.1}mm {:.1}mm; }}\n",
        w_mm, h_mm, m.top_mm, m.right_mm, m.bottom_mm, m.left_mm
    ));
    html.push_str("* { -webkit-print-color-adjust: exact !important; print-color-adjust: exact !important; box-sizing: border-box; }\n");
    html.push_str(&format!(
        "body {{ font-family: '{}', 'Segoe UI', Calibri, sans-serif; font-size: {}pt; color: #1b1f24; background: #e8ecf1; margin: 0; padding: 20px; }}\n",
        safe_default_font, doc.default_font_size
    ));
    let page_bg_css = doc
        .page_setup
        .page_color
        .map(|c| format!("#{}", c.to_hex()))
        .unwrap_or_else(|| "#fff".to_string());
    let border_css = match doc.page_setup.page_border {
        anvilwrite_core::PageBorderStyle::None => String::new(),
        anvilwrite_core::PageBorderStyle::Thin => {
            format!("border:1px solid #{};", doc.page_setup.page_border_color.to_hex())
        }
        anvilwrite_core::PageBorderStyle::Double => {
            format!("border:4px double #{};", doc.page_setup.page_border_color.to_hex())
        }
        anvilwrite_core::PageBorderStyle::Accent => {
            format!("border:3px solid #{};", doc.page_setup.page_border_color.to_hex())
        }
    };
    let cols_css = if doc.page_setup.columns > 1 {
        format!(
            "column-count:{};column-gap:{:.1}mm;column-rule:1px solid #d5dce6;",
            doc.page_setup.columns.clamp(1, 3),
            doc.page_setup.column_gap_mm.clamp(2.0, 30.0)
        )
    } else {
        String::new()
    };
    html.push_str(".print-toolbar { max-width: 820px; margin: 0 auto 14px auto; display: flex; justify-content: space-between; align-items: center; background: #fff; border: 1px solid #d4dde8; border-radius: 8px; padding: 8px 14px; font-family: 'Segoe UI', sans-serif; font-size: 12px; color: #334155; }\n");
    html.push_str(".print-btn { background: #185ABD; color: #fff; border: none; padding: 6px 14px; border-radius: 6px; font-weight: 600; cursor: pointer; }\n");
    html.push_str(&format!(
        ".page {{ position:relative; display:flex; flex-direction:column; width: {:.1}mm; min-height: {:.1}mm; margin: 0 auto 18px auto; background: {}; box-shadow: 0 4px 20px rgba(0,0,0,0.12); padding: {:.1}mm {:.1}mm {:.1}mm {:.1}mm; overflow: hidden; {} }}\n",
        w_mm, h_mm, page_bg_css, m.top_mm, m.right_mm, m.bottom_mm, m.left_mm, border_css
    ));
    html.push_str(".page-next { page-break-before: always; break-before: page; }\n");
    html.push_str(&format!(".content {{ flex: 1; {} }}\n", cols_css));
    html.push_str(".watermark { position:absolute; top:48%; left:50%; font-size:60pt; font-weight:700; pointer-events:none; user-select:none; white-space:nowrap; z-index: 0; }\n");
    html.push_str("@media print { .print-toolbar { display: none !important; } body { background: #fff; padding: 0; } .page { box-shadow: none; width: auto; min-height: calc(100vh - 2mm); margin: 0; padding: 0; overflow: visible; } }\n");
    html.push_str(".doc-header { color: #7f7f7f; font-size: 9pt; text-align: right; border-bottom: 1px solid #e6e9ef; padding-bottom: 5px; margin-bottom: 12px; position: relative; z-index: 1; }\n");
    html.push_str(".doc-footer { color: #7f7f7f; font-size: 9pt; text-align: center; border-top: 1px solid #e6e9ef; padding-top: 5px; margin-top: 16px; position: relative; z-index: 1; }\n");
    html.push_str(".drop-cap::first-letter { float: left; font-size: 3.1em; line-height: 0.85; font-weight: 700; padding-right: 6px; padding-top: 2px; font-family: Georgia, serif; }\n");
    html.push_str("hr { border: none; border-top: 1px solid #c4cbd4; margin: 12px 0; }\n");
    html.push_str("</style></head><body>");

    // Yazdırma üst çubuğu (kağıda basılmaz)
    html.push_str("<div class=\"print-toolbar\"><div><strong>AnvilWrite Yazdır</strong> — ");
    push_xml_escaped(&mut html, &doc.title);
    html.push_str(&format!(" · {} sayfa", page_count));
    if meta.copies > 1 {
        html.push_str(&format!(" · {} kopya", meta.copies));
    }
    if !meta.printer_name.trim().is_empty() {
        html.push_str(" · Yazıcı: ");
        push_xml_escaped(&mut html, meta.printer_name.trim());
    }
    html.push_str("</div><button class=\"print-btn\" onclick=\"window.print()\">Yazdır / PDF Kaydet</button></div>");

    for (pg_i, block_indices) in html_pages.iter().enumerate() {
        let orig_page_num = meta
            .page_numbers
            .get(pg_i)
            .copied()
            .unwrap_or(pg_i + 1);
        let suppress_hf = doc.page_setup.different_first_page && orig_page_num == 1;
        let cls = if pg_i > 0 { "page page-next" } else { "page" };
        html.push_str(&format!(
            "<section class=\"{}\" data-page=\"{}\">",
            cls, orig_page_num
        ));

        if let Some(wm) = &doc.page_setup.watermark {
            let tf = if wm.diagonal {
                "translate(-50%,-50%) rotate(-35deg)"
            } else {
                "translate(-50%,-50%)"
            };
            html.push_str(&format!(
                "<div class=\"watermark\" style=\"color:#{};opacity:{:.2};transform:{};\">",
                wm.color.to_hex(),
                wm.opacity.clamp(0.05, 0.6),
                tf
            ));
            push_xml_escaped(&mut html, &wm.text);
            html.push_str("</div>");
        }

        let html_file_name = path.file_name().and_then(|s| s.to_str());
        if !suppress_hf && !doc.page_setup.header_text.trim().is_empty() {
            let resolved_hdr = doc.resolve_header_footer_tokens(
                doc.page_setup.header_text.trim(),
                orig_page_num,
                total_display_pages,
                html_file_name,
            );
            html.push_str("<div class=\"doc-header\">");
            push_xml_escaped(&mut html, resolved_hdr.trim());
            html.push_str("</div>");
        }
        html.push_str("<div class=\"content\">");

        for &idx in block_indices {
            let block = &doc.blocks[idx];
            match block {
                Block::PageBreak => {}
                Block::HorizontalRule => html.push_str("<hr/>"),
                Block::Table(tbl) => {
                    if !tbl.caption.trim().is_empty() {
                        html.push_str("<div style=\"font-size:9.5pt;color:#334155;font-style:italic;font-weight:600;margin:10pt 0 4pt 0;\">");
                        push_xml_escaped(&mut html, tbl.caption.trim());
                        html.push_str("</div>");
                    }
                    let border_css = if tbl.show_borders {
                        "border:1px solid #c6cdd6;"
                    } else {
                        ""
                    };
                    html.push_str("<table style=\"width:100%;border-collapse:collapse;margin:10pt 0;\">");
                    for (r_idx, row) in tbl.rows.iter().enumerate() {
                        html.push_str("<tr>");
                        let cell_tag = if r_idx == 0 && tbl.header_row { "th" } else { "td" };
                        for cell in row {
                            if cell.merged_hidden {
                                continue;
                            }
                            let bg = cell
                                .shading
                                .map(|c| format!("background-color:#{};", c.to_hex()))
                                .unwrap_or_default();
                            let fw = if cell.bold { "font-weight:700;" } else { "" };
                            let al = match cell.alignment {
                                Alignment::Left => "left",
                                Alignment::Center => "center",
                                Alignment::Right => "right",
                                Alignment::Justify => "justify",
                            };
                            let mut span_attrs = String::new();
                            if cell.col_span > 1 {
                                span_attrs.push_str(&format!(" colspan=\"{}\"", cell.col_span));
                            }
                            if cell.row_span > 1 {
                                span_attrs.push_str(&format!(" rowspan=\"{}\"", cell.row_span));
                            }
                            html.push_str(&format!(
                                "<{}{} style=\"padding:6px 8px;text-align:{};{}{}{}\">",
                                cell_tag, span_attrs, al, border_css, bg, fw
                            ));
                            push_xml_escaped(&mut html, &cell.text);
                            html.push_str(&format!("</{}>", cell_tag));
                        }
                        html.push_str("</tr>");
                    }
                    html.push_str("</table>");
                }
                Block::Image(im) => {
                    let mut fx_css = String::new();
                    let mut xf = Vec::new();
                    if im.flip_horizontal {
                        xf.push("scaleX(-1)".to_string());
                    }
                    if im.flip_vertical {
                        xf.push("scaleY(-1)".to_string());
                    }
                    if im.rotation_deg % 360 != 0 {
                        xf.push(format!("rotate({}deg)", im.rotation_deg % 360));
                    }
                    if !xf.is_empty() {
                        fx_css.push_str(&format!("transform:{};", xf.join(" ")));
                    }
                    let sw = im.border_style.stroke_pt();
                    if sw > 0.1 {
                        fx_css.push_str(&format!(
                            "border:{:.1}pt solid #{};",
                            sw,
                            im.border_color.to_hex()
                        ));
                    }
                    if im.corner_radius_pt > 0.5 {
                        fx_css.push_str(&format!("border-radius:{:.0}pt;", im.corner_radius_pt));
                    }
                    if im.drop_shadow
                        || matches!(
                            im.border_style,
                            anvilwrite_core::ImageBorderStyle::ShadowCard
                                | anvilwrite_core::ImageBorderStyle::Polaroid
                        )
                    {
                        fx_css.push_str("box-shadow:0 4px 14px rgba(0,0,0,0.24);");
                    }
                    if (im.opacity - 1.0).abs() > 0.02 {
                        fx_css.push_str(&format!("opacity:{:.2};", im.opacity.clamp(0.15, 1.0)));
                    }
                    let safe_mime = sanitize_image_mime(&im.mime);
                    if im.position_mode == anvilwrite_core::ImagePositionMode::FreeFloating {
                        html.push_str(&format!(
                            "<div style=\"position:absolute;left:{:.1}pt;top:{:.1}pt;z-index:10;text-align:center;\"><img src=\"data:{};base64,{}\" style=\"width:{:.1}pt;height:{:.1}pt;display:block;{}\" alt=\"",
                            im.pos_x_pt,
                            im.pos_y_pt,
                            safe_mime,
                            encode_base64(&im.bytes),
                            im.width_pt,
                            im.height_pt,
                            fx_css
                        ));
                        push_xml_escaped(&mut html, &im.filename);
                        html.push_str("\"/>");
                        if !im.caption.trim().is_empty() {
                            html.push_str("<div style=\"font-size:9pt;color:#666;font-style:italic;margin-top:2px;\">");
                            push_xml_escaped(&mut html, im.caption.trim());
                            html.push_str("</div>");
                        }
                        html.push_str("</div>");
                    } else {
                        let al = match im.alignment {
                            Alignment::Left | Alignment::Justify => "left",
                            Alignment::Center => "center",
                            Alignment::Right => "right",
                        };
                        html.push_str(&format!("<div style=\"text-align:{};margin:10pt 0;\">", al));
                        html.push_str(&format!(
                            "<img src=\"data:{};base64,{}\" style=\"width:{:.1}pt;height:{:.1}pt;max-width:100%;height:auto;{}\" alt=\"",
                            safe_mime,
                            encode_base64(&im.bytes),
                            im.width_pt,
                            im.height_pt,
                            fx_css
                        ));
                        push_xml_escaped(&mut html, &im.filename);
                        html.push_str("\"/>");
                        if !im.caption.trim().is_empty() {
                            html.push_str("<div style=\"font-size:9.5pt;color:#666;font-style:italic;margin-top:4px;\">");
                            push_xml_escaped(&mut html, im.caption.trim());
                            html.push_str("</div>");
                        }
                        html.push_str("</div>");
                    }
                }
                Block::Callout(cb) => {
                    let acc = cb.kind.accent_color().to_hex();
                    let bg = cb.kind.bg_color().to_hex();
                    html.push_str(&format!(
                        "<div style=\"border:1px solid #{a};border-left:4px solid #{a};background:#{b};padding:10px 14px;border-radius:6px;margin:10pt 0;\"><div style=\"font-weight:700;color:#{a};margin-bottom:4px;\">",
                        a = acc, b = bg
                    ));
                    push_xml_escaped(&mut html, if cb.title.trim().is_empty() { cb.kind.label_tr() } else { cb.title.trim() });
                    html.push_str("</div><div>");
                    push_xml_escaped(&mut html, &cb.body);
                    html.push_str("</div></div>");
                }
                Block::Chart(ch) => {
                    html.push_str(&render_chart_svg_html(ch));
                }
                Block::Equation(eq) => {
                    let eq_num = if eq.display_centered {
                        format!("({})", doc.equation_number(idx))
                    } else {
                        String::new()
                    };
                    html.push_str("<div style=\"display:flex;align-items:center;justify-content:space-between;background:#f8fafc;border:1px solid #e2e8f0;border-radius:6px;padding:10px 16px;margin:10pt 0;font-family:'Cambria Math','Times New Roman',serif;font-size:13pt;\"><span style=\"width:40px;\"></span><span style=\"text-align:center;flex:1;\">");
                    push_xml_escaped(&mut html, &eq.pretty_unicode());
                    html.push_str("</span><span style=\"width:40px;text-align:right;color:#64748b;font-size:10.5pt;\">");
                    push_xml_escaped(&mut html, &eq_num);
                    html.push_str("</span></div>");
                }
                Block::Shape(sh) => {
                    html.push_str(&render_shape_svg_html(sh));
                }
                Block::Paragraph(p) => {
                    if doc.is_toc_entry_at(idx) {
                        if let Some((toc_title, toc_page)) = p.parse_toc_entry() {
                            let st = p.primary_style();
                            let fw = if st.bold { "700" } else { "400" };
                            let safe_ff = sanitize_css_font(&st.font_family);
                            html.push_str(&format!(
                                "<div style=\"display:flex;align-items:baseline;margin:{}pt 0 {}pt {}pt;font-family:'{}',serif;font-size:{}pt;font-weight:{};\"><span>",
                                p.space_before_pt, p.space_after_pt, p.indent_left_pt, safe_ff, st.font_size, fw
                            ));
                            push_xml_escaped(&mut html, &toc_title);
                            html.push_str("</span><span style=\"flex:1;border-bottom:1.2px dotted #94a3b8;margin:0 8px;position:relative;top:-3px;\"></span><span>");
                            push_xml_escaped(&mut html, &toc_page);
                            html.push_str("</span></div>");
                            continue;
                        }
                    }
                    let tag = match p.style {
                        ParagraphStyle::Title | ParagraphStyle::Heading1 => "h1",
                        ParagraphStyle::Heading2 => "h2",
                        ParagraphStyle::Heading3 => "h3",
                        ParagraphStyle::Heading4 => "h4",
                        ParagraphStyle::Heading5 => "h5",
                        ParagraphStyle::Heading6 => "h6",
                        ParagraphStyle::Quote | ParagraphStyle::IntenseQuote => "blockquote",
                        ParagraphStyle::Code => "pre",
                        _ => "p",
                    };
                    let align = match p.alignment {
                        Alignment::Left => "left",
                        Alignment::Center => "center",
                        Alignment::Right => "right",
                        Alignment::Justify => "justify",
                    };
                    let indent = p.indent_left_pt
                        + if p.list_kind != ListKind::None {
                            22.0 * (p.list_level as f32 + 1.0)
                        } else {
                            0.0
                        };
                    let mut bg = p
                        .shading
                        .map(|c| format!("background-color:#{};padding:6px 10px;border-radius:4px;", c.to_hex()))
                        .unwrap_or_default();
                    if p.column_break_before {
                        bg.push_str("break-before:column;-webkit-column-break-before:always;");
                    }
                    let dc_cls = if p.drop_cap { " class=\"drop-cap\"" } else { "" };
                    html.push_str(&format!(
                        "<{}{} style=\"text-align:{};margin:{}pt 0 {}pt {}pt;line-height:{};text-indent:{}pt;{}\">",
                        tag, dc_cls, align, p.space_before_pt, p.space_after_pt, indent, p.line_spacing, p.first_line_indent_pt, bg
                    ));
                    match p.list_kind {
                        ListKind::Bullet => html.push_str("•&nbsp;"),
                        ListKind::Numbered => {
                            html.push_str(&format!("{}.&nbsp;", doc.numbered_list_index(idx)));
                        }
                        ListKind::None => {}
                    }
                    let hp = doc.heading_number_prefix(idx);
                    if !hp.is_empty() && !p.plain_text().trim_start().starts_with(hp.trim()) {
                        push_xml_escaped(&mut html, &hp);
                    }
                    if p.is_empty() {
                        html.push_str("&nbsp;");
                    } else {
                        for run in &p.runs {
                            if run.text.is_empty() {
                                continue;
                            }
                            let st = &run.style;
                            let safe_ff = sanitize_css_font(&st.font_family);
                            let mut css = format!(
                                "font-family:'{}',sans-serif;font-size:{}pt;",
                                safe_ff, st.font_size
                            );
                            if st.bold {
                                css.push_str("font-weight:700;");
                            }
                            if st.italic {
                                css.push_str("font-style:italic;");
                            }
                            if st.underline && st.strikethrough {
                                css.push_str("text-decoration:underline line-through;");
                            } else if st.underline {
                                css.push_str("text-decoration:underline;");
                            } else if st.strikethrough {
                                css.push_str("text-decoration:line-through;");
                            }
                            if st.superscript {
                                css.push_str("vertical-align:super;font-size:0.72em;");
                            } else if st.subscript {
                                css.push_str("vertical-align:sub;font-size:0.72em;");
                            }
                            if let Some(c) = st.color {
                                css.push_str(&format!("color:#{};", c.to_hex()));
                            }
                            if let Some(h) = st.highlight {
                                css.push_str(&format!("background-color:#{};", h.to_hex()));
                            }
                            if let Some(safe_url) = st
                                .hyperlink
                                .as_deref()
                                .and_then(sanitize_hyperlink_url)
                            {
                                html.push_str("<a href=\"");
                                push_xml_escaped(&mut html, safe_url);
                                html.push_str("\" style=\"");
                                html.push_str(&css);
                                html.push_str("\">");
                                push_xml_escaped(&mut html, &run.text);
                                html.push_str("</a>");
                            } else {
                                html.push_str("<span style=\"");
                                html.push_str(&css);
                                html.push_str("\">");
                                push_xml_escaped(&mut html, &run.text);
                                html.push_str("</span>");
                            }
                        }
                    }
                    html.push_str(&format!("</{}>", tag));
                }
            }
        }

        html.push_str("</div>");

        // Bu sayfadaki paragraflara ait dipnotları (veya son sayfada kalan tüm dipnotları) göster
        if !doc.footnotes.is_empty() {
            let page_pids: std::collections::HashSet<u64> = block_indices
                .iter()
                .filter_map(|&bi| doc.blocks.get(bi).and_then(|b| b.as_paragraph()).map(|p| p.id))
                .collect();
            let is_last_pg = pg_i + 1 == page_count;
            let page_fns: Vec<(usize, &anvilwrite_core::Footnote)> = doc
                .footnotes
                .iter()
                .enumerate()
                .filter(|(_, f)| page_pids.contains(&f.paragraph_id) || (is_last_pg && !doc.blocks.iter().any(|b| b.as_paragraph().map(|p| p.id == f.paragraph_id).unwrap_or(false))))
                .collect();
            if !page_fns.is_empty() {
                html.push_str("<hr/><div style=\"font-size:9pt;color:#555;\">");
                for (i, f) in page_fns {
                    let fn_num = meta.footnote_numbers.get(i).copied().unwrap_or(i + 1);
                    html.push_str(&format!("<div><sup>{}</sup> ", fn_num));
                    push_xml_escaped(&mut html, &f.text);
                    html.push_str("</div>");
                }
                html.push_str("</div>");
            }
        }

        if pg_i + 1 == page_count && !doc.endnotes.is_empty() {
            html.push_str("<hr/><div style=\"font-size:9.2pt;color:#475569;margin-top:10pt;\"><div style=\"font-weight:700;color:#1e3a5f;margin-bottom:4pt;\">SONNOTLAR</div>");
            for (ei, en) in doc.endnotes.iter().enumerate() {
                let en_num = meta.endnote_numbers.get(ei).copied().unwrap_or(ei + 1);
                html.push_str(&format!(
                    "<div><sup>{}</sup> ",
                    anvilwrite_core::format_roman_lower(en_num)
                ));
                push_xml_escaped(&mut html, &en.text);
                html.push_str("</div>");
            }
            html.push_str("</div>");
        }

        if !suppress_hf {
            let raw_ft = doc.page_setup.footer_text.trim();
            let resolved_ft = doc.resolve_header_footer_tokens(
                raw_ft,
                orig_page_num,
                total_display_pages,
                html_file_name,
            );
            let ft_trim = resolved_ft.trim();
            let has_page_tok = Document::template_has_page_token(raw_ft);
            let ftr = match (ft_trim.is_empty(), doc.page_setup.show_page_numbers && !has_page_tok) {
                (false, true) => format!("{} — Sayfa {} / {}", ft_trim, orig_page_num, total_display_pages),
                (false, false) => ft_trim.to_string(),
                (true, true) => format!("Sayfa {} / {}", orig_page_num, total_display_pages),
                (true, false) => String::new(),
            };
            if !ftr.is_empty() {
                html.push_str("<div class=\"doc-footer\">");
                push_xml_escaped(&mut html, &ftr);
                html.push_str("</div>");
            }
        }

        html.push_str("</section>");
    }

    if auto_print {
        html.push_str("<script>window.addEventListener('load', function(){ setTimeout(function(){ window.print(); }, 180); });</script>");
    }
    html.push_str("</body></html>");
    atomic_fs::write_atomic(path, html.as_bytes())?;
    Ok(())
}

fn render_shape_svg_html(sh: &anvilwrite_core::ShapeBlock) -> String {
    use anvilwrite_core::ShapeKind;
    let acc = sh.accent.to_hex();
    let tint = anvilwrite_core::ColorRgb::new(
        (228u16 + (sh.accent.r as u16 * 27 / 255)).min(255) as u8,
        (228u16 + (sh.accent.g as u16 * 27 / 255)).min(255) as u8,
        (228u16 + (sh.accent.b as u16 * 27 / 255)).min(255) as u8,
    )
    .to_hex();
    let title = if sh.title.trim().is_empty() {
        sh.kind.label_tr()
    } else {
        sh.title.trim()
    };
    let sub = sh.subtitle.trim();
    let mut s = String::with_capacity(1024);
    s.push_str("<div style=\"text-align:center;margin:12pt 0;\"><svg viewBox=\"0 0 520 120\" style=\"width:100%;max-width:520px;height:auto;\">");
    match sh.kind {
        ShapeKind::ProcessBox => {
            s.push_str(&format!(
                "<rect x=\"20\" y=\"12\" width=\"480\" height=\"96\" rx=\"10\" fill=\"#{t}\" stroke=\"#{a}\" stroke-width=\"2\"/>\
                 <rect x=\"20\" y=\"12\" width=\"8\" height=\"96\" rx=\"3\" fill=\"#{a}\"/>\
                 <text x=\"260\" y=\"52\" text-anchor=\"middle\" font-size=\"15\" font-weight=\"700\" fill=\"#{a}\">",
                t = tint, a = acc
            ));
            push_xml_escaped(&mut s, title);
            s.push_str("</text><text x=\"260\" y=\"78\" text-anchor=\"middle\" font-size=\"12\" fill=\"#334155\">");
            push_xml_escaped(&mut s, sub);
            s.push_str("</text>");
        }
        ShapeKind::DecisionDiamond => {
            s.push_str(&format!(
                "<polygon points=\"260,6 490,60 260,114 30,60\" fill=\"#{t}\" stroke=\"#{a}\" stroke-width=\"2\"/>\
                 <text x=\"260\" y=\"54\" text-anchor=\"middle\" font-size=\"14\" font-weight=\"700\" fill=\"#{a}\">",
                t = tint, a = acc
            ));
            push_xml_escaped(&mut s, title);
            s.push_str("</text><text x=\"260\" y=\"74\" text-anchor=\"middle\" font-size=\"11\" fill=\"#334155\">");
            push_xml_escaped(&mut s, sub);
            s.push_str("</text>");
        }
        ShapeKind::FlowArrow => {
            s.push_str(&format!(
                "<polygon points=\"20,28 410,28 410,10 500,60 410,110 410,92 20,92\" fill=\"#{t}\" stroke=\"#{a}\" stroke-width=\"2\"/>\
                 <text x=\"42\" y=\"54\" font-size=\"14\" font-weight=\"700\" fill=\"#{a}\">",
                t = tint, a = acc
            ));
            push_xml_escaped(&mut s, title);
            s.push_str("</text><text x=\"42\" y=\"76\" font-size=\"11.5\" fill=\"#334155\">");
            push_xml_escaped(&mut s, sub);
            s.push_str("</text>");
        }
        ShapeKind::InfoBanner => {
            s.push_str(&format!(
                "<rect x=\"16\" y=\"16\" width=\"488\" height=\"88\" rx=\"8\" fill=\"#{t}\" stroke=\"#{a}\" stroke-width=\"1.6\"/>\
                 <rect x=\"16\" y=\"16\" width=\"34\" height=\"88\" rx=\"8\" fill=\"#{a}\"/>\
                 <text x=\"33\" y=\"65\" text-anchor=\"middle\" font-size=\"16\" font-weight=\"700\" fill=\"#ffffff\">i</text>\
                 <text x=\"66\" y=\"50\" font-size=\"14.5\" font-weight=\"700\" fill=\"#{a}\">",
                t = tint, a = acc
            ));
            push_xml_escaped(&mut s, title);
            s.push_str("</text><text x=\"66\" y=\"76\" font-size=\"12\" fill=\"#334155\">");
            push_xml_escaped(&mut s, sub);
            s.push_str("</text>");
        }
        ShapeKind::ProcessSteps3 => {
            let steps = sh.process_steps();
            s.push_str(&format!(
                "<text x=\"260\" y=\"20\" text-anchor=\"middle\" font-size=\"13.5\" font-weight=\"700\" fill=\"#{a}\">",
                a = acc
            ));
            push_xml_escaped(&mut s, title);
            s.push_str("</text>");
            for (i, st) in steps.iter().enumerate() {
                let x = 16 + i * 170;
                s.push_str(&format!(
                    "<rect x=\"{x}\" y=\"32\" width=\"148\" height=\"76\" rx=\"8\" fill=\"#{t}\" stroke=\"#{a}\" stroke-width=\"1.6\"/>\
                     <rect x=\"{x}\" y=\"32\" width=\"148\" height=\"6\" rx=\"3\" fill=\"#{a}\"/>\
                     <text x=\"{tx}\" y=\"74\" text-anchor=\"middle\" font-size=\"12\" font-weight=\"600\" fill=\"#1e293b\">",
                    x = x, tx = x + 74, t = tint, a = acc
                ));
                push_xml_escaped(&mut s, st);
                s.push_str("</text>");
                if i < 2 {
                    let ax = x + 150;
                    s.push_str(&format!(
                        "<line x1=\"{ax}\" y1=\"70\" x2=\"{ax2}\" y2=\"70\" stroke=\"#{a}\" stroke-width=\"2\"/>\
                         <polygon points=\"{ax2},70 {ax3},64 {ax3},76\" fill=\"#{a}\"/>",
                        ax = ax, ax2 = ax + 16, ax3 = ax + 10, a = acc
                    ));
                }
            }
        }
    }
    s.push_str("</svg></div>");
    s
}

fn render_chart_svg_html(ch: &anvilwrite_core::ChartBlock) -> String {
    let palette = ["#2563EB", "#0EA5E9", "#10B981", "#F59E0B", "#8B5CF6", "#EC4899"];
    let mut s = String::with_capacity(2048);
    s.push_str("<div style=\"border:1px solid #dce3ec;border-radius:8px;padding:12px;margin:12pt 0;background:#fff;text-align:center;\">");
    s.push_str("<div style=\"font-weight:700;font-size:11pt;margin-bottom:8px;color:#1e293b;\">");
    push_xml_escaped(&mut s, &ch.title);
    s.push_str("</div><svg viewBox=\"0 0 520 200\" style=\"width:100%;max-width:520px;height:auto;\">");
    let max_v = ch
        .values
        .iter()
        .map(|&v| safe_chart_val(v).abs())
        .fold(0.0_f64, f64::max)
        .max(1e-9);
    let n = ch.values.len().max(1);
    match ch.kind {
        anvilwrite_core::ChartKind::Bar => {
            s.push_str("<line x1=\"44\" y1=\"165\" x2=\"500\" y2=\"165\" stroke=\"#94a3b8\" stroke-width=\"1\"/>");
            let slot: f64 = 440.0 / n as f64;
            let bar_w: f64 = (slot * 0.62).min(64.0);
            for (i, (lbl, &raw_val)) in ch.categories.iter().zip(ch.values.iter()).enumerate() {
                let val = safe_chart_val(raw_val);
                let h: f64 = (val.max(0.0) / max_v) * 135.0;
                let x: f64 = 52.0 + i as f64 * slot + (slot - bar_w) * 0.5;
                let y: f64 = 165.0 - h;
                let col = palette[i % palette.len()];
                s.push_str(&format!(
                    "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"3\" fill=\"{}\"/>",
                    x, y, bar_w, h, col
                ));
                s.push_str(&format!(
                    "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10\" fill=\"#334155\">{:.0}</text>",
                    x + bar_w * 0.5,
                    (y - 4.0).max(12.0),
                    val
                ));
                s.push_str(&format!(
                    "<text x=\"{:.1}\" y=\"182\" text-anchor=\"middle\" font-size=\"10\" fill=\"#475569\">",
                    x + bar_w * 0.5
                ));
                push_xml_escaped(&mut s, lbl);
                s.push_str("</text>");
            }
        }
        anvilwrite_core::ChartKind::HorizontalBar => {
            let row_h: f64 = (160.0 / n as f64).min(36.0);
            for (i, (lbl, &raw_val)) in ch.categories.iter().zip(ch.values.iter()).enumerate() {
                let val = safe_chart_val(raw_val);
                let y: f64 = 16.0 + i as f64 * row_h;
                let bw: f64 = (val.max(0.0) / max_v) * 340.0;
                let col = palette[i % palette.len()];
                s.push_str(&format!(
                    "<text x=\"96\" y=\"{:.1}\" text-anchor=\"end\" font-size=\"10\" fill=\"#334155\">",
                    y + row_h * 0.55
                ));
                push_xml_escaped(&mut s, lbl);
                s.push_str("</text>");
                s.push_str(&format!(
                    "<rect x=\"104\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"3\" fill=\"{}\"/>",
                    y + 4.0,
                    bw,
                    (row_h - 10.0).max(10.0),
                    col
                ));
                s.push_str(&format!(
                    "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"10\" fill=\"#334155\">{:.0}</text>",
                    110.0 + bw,
                    y + row_h * 0.55,
                    val
                ));
            }
        }
        anvilwrite_core::ChartKind::Line => {
            s.push_str("<line x1=\"44\" y1=\"165\" x2=\"500\" y2=\"165\" stroke=\"#94a3b8\" stroke-width=\"1\"/>");
            let step: f64 = if n > 1 { 420.0 / (n - 1) as f64 } else { 0.0 };
            let mut pts = String::new();
            for (i, &raw_val) in ch.values.iter().enumerate() {
                let val = safe_chart_val(raw_val);
                let x = 60.0 + i as f64 * step;
                let y = 165.0 - (val.max(0.0) / max_v) * 135.0;
                pts.push_str(&format!("{:.1},{:.1} ", x, y));
            }
            s.push_str(&format!(
                "<polyline fill=\"none\" stroke=\"#2563EB\" stroke-width=\"2.5\" points=\"{}\"/>",
                pts.trim()
            ));
            for (i, (lbl, &raw_val)) in ch.categories.iter().zip(ch.values.iter()).enumerate() {
                let val = safe_chart_val(raw_val);
                let x = 60.0 + i as f64 * step;
                let y = 165.0 - (val.max(0.0) / max_v) * 135.0;
                s.push_str(&format!(
                    "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"4\" fill=\"#2563EB\"/><text x=\"{:.1}\" y=\"182\" text-anchor=\"middle\" font-size=\"10\" fill=\"#475569\">",
                    x, y, x
                ));
                push_xml_escaped(&mut s, lbl);
                s.push_str("</text>");
            }
        }
        anvilwrite_core::ChartKind::Pie => {
            let total: f64 = ch
                .values
                .iter()
                .map(|&v| safe_chart_val(v).max(0.0))
                .sum::<f64>()
                .max(1e-9);
            let cx = 145.0_f64;
            let cy = 100.0_f64;
            let r = 74.0_f64;
            let mut angle = -std::f64::consts::FRAC_PI_2;
            for (i, (lbl, &raw_val)) in ch.categories.iter().zip(ch.values.iter()).enumerate() {
                let val = safe_chart_val(raw_val);
                let frac = (val.max(0.0) / total).clamp(0.0, 1.0);
                let col = palette[i % palette.len()];
                if frac >= 0.9999 {
                    s.push_str(&format!(
                        "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{:.1}\" fill=\"{}\"/>",
                        cx, cy, r, col
                    ));
                } else if frac > 1e-6 {
                    let sweep = frac * std::f64::consts::TAU;
                    let x1 = cx + r * angle.cos();
                    let y1 = cy + r * angle.sin();
                    let end = angle + sweep;
                    let x2 = cx + r * end.cos();
                    let y2 = cy + r * end.sin();
                    let large = if sweep > std::f64::consts::PI { 1 } else { 0 };
                    s.push_str(&format!(
                        "<path d=\"M {:.1} {:.1} L {:.1} {:.1} A {:.1} {:.1} 0 {} 1 {:.1} {:.1} Z\" fill=\"{}\"/>",
                        cx, cy, x1, y1, r, r, large, x2, y2, col
                    ));
                    angle = end;
                }
                let ly = 34.0 + i as f64 * 22.0;
                s.push_str(&format!(
                    "<rect x=\"260\" y=\"{:.1}\" width=\"12\" height=\"12\" rx=\"2\" fill=\"{}\"/><text x=\"278\" y=\"{:.1}\" font-size=\"11\" fill=\"#334155\">",
                    ly, col, ly + 10.0
                ));
                push_xml_escaped(&mut s, &format!("{} ({:.0}%)", lbl, frac * 100.0));
                s.push_str("</text>");
            }
        }
    }
    s.push_str("</svg>");
    if !ch.caption.trim().is_empty() {
        s.push_str("<div style=\"font-size:9.5pt;color:#64748b;font-style:italic;margin-top:4px;\">");
        push_xml_escaped(&mut s, ch.caption.trim());
        s.push_str("</div>");
    }
    s.push_str("</div>");
    s
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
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
