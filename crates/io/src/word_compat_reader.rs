//! Tam Word biçim uyumluluğu okuyucuları:
//! - HTML (`.htm`, `.html`) ve MHTML (`.mht`, `.mhtml`) — UTF-8 / Windows-1254, quoted-printable,
//!   base64 gömülü görseller, tablolar (`colspan`/`rowspan`), listeler, başlıklar ve Türkçe varlıklar.
//! - WordprocessingML 2003 (`<w:wordDocument>`) ve Flat OPC (`<pkg:package>`) `.xml`.
//! - Eski Word 97–2003 OLE2/CFB ikili `.doc` (`WordDocument` + `0Table`/`1Table` FIB + `Clx`/`PlcPcd`
//!   parça tablosu: CP1254/CP1252 sıkıştırılmış + UTF-16LE, alan kodu temizleme, tablo ve sayfa sonu).
//! - UYAP Doküman Editörü `.udf` (ZIP + `content.xml` CDATA + `<paragraph>`/`<content>`/`<table>`).

use std::collections::HashSet;
use std::fs::{self, File};
use std::path::Path;
use std::sync::Arc;

use anvilwrite_core::{
    Alignment, Block, ColorRgb, Document, ImageBlock, ImageBorderStyle, ImagePositionMode,
    ListKind, Paragraph, ParagraphStyle, TableBlock, TableCell, TextRun, TextStyle,
};
use encoding_rs::{UTF_16BE, UTF_16LE, WINDOWS_1252, WINDOWS_1254};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use zip::ZipArchive;

use crate::{read_zip_entry_limited, IoError, MAX_ZIP_ENTRY_BYTES, MAX_ZIP_TOTAL_BYTES};

/// Doğrudan belleğe alınacak uyumluluk belgeleri için güvenlik sınırı (64 MiB).
pub const MAX_COMPAT_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Tek bir gömülü HTML/MHTML base64 görseli için üst sınır (16 MiB).
const MAX_INLINE_IMAGE_BYTES: usize = 16 * 1024 * 1024;
const MAX_INLINE_IMAGES: usize = 128;
const MAX_TABLE_ROWS: usize = 2000;
const MAX_TABLE_COLS: usize = 64;

pub const OLE2_MAGIC: &[u8; 8] = &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
pub const ZIP_MAGIC: &[u8; 4] = b"PK\x03\x04";

fn read_file_bounded(path: &Path) -> Result<Vec<u8>, IoError> {
    let len = fs::metadata(path)?.len();
    if len > MAX_COMPAT_FILE_BYTES {
        return Err(IoError::InvalidFormat(format!(
            "Dosya 64 MB güvenlik sınırını aşıyor ({} bayt).",
            len
        )));
    }
    Ok(fs::read(path)?)
}

fn title_from_path(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Belge")
        .to_string()
}

/// Dosya başlık baytlarına bakarak içerik türünü tanımlar (maskeli `.doc`/`.xml`/`.htm` için).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SniffedFormat {
    Zip,
    Ole2,
    Rtf,
    Mhtml,
    Html,
    WordMlXml,
    Unknown,
}

pub fn sniff_header_bytes(head: &[u8]) -> SniffedFormat {
    if head.starts_with(ZIP_MAGIC) {
        return SniffedFormat::Zip;
    }
    if head.starts_with(OLE2_MAGIC) {
        return SniffedFormat::Ole2;
    }
    let trimmed = skip_bom_and_ws(head);
    if trimmed.starts_with(b"{\\rtf") || trimmed.starts_with(b"{\\RTF") {
        return SniffedFormat::Rtf;
    }
    let probe_len = trimmed.len().min(4096);
    let low = String::from_utf8_lossy(&trimmed[..probe_len]).to_ascii_lowercase();
    if low.contains("mime-version:") && (low.contains("multipart/") || low.contains("content-type:"))
    {
        return SniffedFormat::Mhtml;
    }
    if low.contains("<w:worddocument")
        || low.contains("<pkg:package")
        || low.contains("schemas.microsoft.com/office/word/2003/wordml")
        || low.contains("progid=\"word.document\"")
    {
        return SniffedFormat::WordMlXml;
    }
    if low.starts_with("<!doctype html")
        || low.starts_with("<html")
        || low.contains("<html")
        || low.contains("<body")
        || low.contains("<table")
    {
        return SniffedFormat::Html;
    }
    SniffedFormat::Unknown
}

fn skip_bom_and_ws(mut b: &[u8]) -> &[u8] {
    if b.starts_with(&[0xEF, 0xBB, 0xBF]) {
        b = &b[3..];
    }
    while let Some(&first) = b.first() {
        if first.is_ascii_whitespace() {
            b = &b[1..];
        } else {
            break;
        }
    }
    b
}

// ============================================================================
// 1. HTML & MHTML OKUYUCU (`.htm`, `.html`, `.mht`, `.mhtml`)
// ============================================================================

pub fn read_html_or_mhtml(path: &Path) -> Result<Document, IoError> {
    let raw = read_file_bounded(path)?;
    let title = title_from_path(path);
    read_html_or_mhtml_bytes(&raw, &title)
}

pub fn read_html_or_mhtml_bytes(raw: &[u8], default_title: &str) -> Result<Document, IoError> {
    let ext_sniff = sniff_header_bytes(raw);
    if ext_sniff == SniffedFormat::Mhtml {
        let html_bytes = extract_mhtml_primary_html(raw);
        return parse_html_bytes(&html_bytes, default_title);
    }
    parse_html_bytes(raw, default_title)
}

fn extract_mhtml_primary_html(raw: &[u8]) -> Vec<u8> {
    let header_end = find_subslice(raw, b"\r\n\r\n")
        .map(|i| (i, 4))
        .or_else(|| find_subslice(raw, b"\n\n").map(|i| (i, 2)));
    let Some((h_end, sep_len)) = header_end else {
        return raw.to_vec();
    };
    let top_headers = String::from_utf8_lossy(&raw[..h_end]);
    let boundary = extract_mime_boundary(&top_headers);
    let body = &raw[h_end + sep_len..];

    let Some(bound) = boundary else {
        let enc = extract_header_value(&top_headers, "content-transfer-encoding")
            .unwrap_or_default()
            .to_ascii_lowercase();
        return decode_mime_transfer_encoding(body, &enc);
    };

    let marker = format!("--{}", bound);
    let marker_bytes = marker.as_bytes();
    let mut parts: Vec<&[u8]> = Vec::new();
    let mut pos = 0usize;
    while let Some(rel) = find_subslice(&body[pos..], marker_bytes) {
        let start = pos + rel + marker_bytes.len();
        if body[start..].starts_with(b"--") {
            break;
        }
        let part_start = if body[start..].starts_with(b"\r\n") {
            start + 2
        } else if body[start..].starts_with(b"\n") {
            start + 1
        } else {
            start
        };
        let next_end = find_subslice(&body[part_start..], marker_bytes)
            .map(|r| part_start + r)
            .unwrap_or(body.len());
        parts.push(&body[part_start..next_end]);
        pos = next_end;
    }

    for part in &parts {
        let p_sep = find_subslice(part, b"\r\n\r\n")
            .map(|i| (i, 4))
            .or_else(|| find_subslice(part, b"\n\n").map(|i| (i, 2)));
        let Some((ph_end, ps_len)) = p_sep else {
            continue;
        };
        let p_hdrs = String::from_utf8_lossy(&part[..ph_end]);
        let ctype = extract_header_value(&p_hdrs, "content-type")
            .unwrap_or_default()
            .to_ascii_lowercase();
        if ctype.contains("text/html") {
            let enc = extract_header_value(&p_hdrs, "content-transfer-encoding")
                .unwrap_or_default()
                .to_ascii_lowercase();
            let decoded = decode_mime_transfer_encoding(&part[ph_end + ps_len..], &enc);
            // Charset başlığı varsa HTML başına ipucu olarak koru (decode_html_bytes algılasın)
            if ctype.contains("windows-1254") || ctype.contains("iso-8859-9") {
                let mut out = b"<meta charset=\"windows-1254\">".to_vec();
                out.extend_from_slice(&decoded);
                return out;
            }
            return decoded;
        }
    }
    raw.to_vec()
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn extract_header_value(headers: &str, name_lower: &str) -> Option<String> {
    let mut collecting = false;
    let mut acc = String::new();
    for line in headers.lines() {
        if collecting {
            if line.starts_with(' ') || line.starts_with('\t') {
                acc.push(' ');
                acc.push_str(line.trim());
                continue;
            } else {
                break;
            }
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case(name_lower) {
                collecting = true;
                acc.push_str(v.trim());
            }
        }
    }
    if acc.is_empty() {
        None
    } else {
        Some(acc)
    }
}

fn extract_mime_boundary(headers: &str) -> Option<String> {
    let ct = extract_header_value(headers, "content-type")?;
    let low = ct.to_ascii_lowercase();
    let idx = low.find("boundary=")?;
    let rest = ct[idx + 9..].trim();
    if let Some(quoted) = rest.strip_prefix('"') {
        let end = quoted.find('"').unwrap_or(quoted.len());
        return Some(quoted[..end].to_string());
    }
    let end = rest
        .find([';', ' ', '\t', '\r', '\n'])
        .unwrap_or(rest.len());
    let b = rest[..end].trim();
    if b.is_empty() {
        None
    } else {
        Some(b.to_string())
    }
}

fn decode_mime_transfer_encoding(data: &[u8], enc: &str) -> Vec<u8> {
    if enc.contains("quoted-printable") {
        decode_quoted_printable(data)
    } else if enc.contains("base64") {
        decode_base64(data).unwrap_or_else(|| data.to_vec())
    } else {
        data.to_vec()
    }
}

fn decode_quoted_printable(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0usize;
    while i < input.len() {
        if input[i] == b'=' {
            if i + 2 < input.len() && input[i + 1] == b'\r' && input[i + 2] == b'\n' {
                i += 3;
                continue;
            }
            if i + 1 < input.len() && input[i + 1] == b'\n' {
                i += 2;
                continue;
            }
            if i + 2 < input.len() {
                if let (Some(h), Some(l)) = (hex_nibble(input[i + 1]), hex_nibble(input[i + 2])) {
                    out.push((h << 4) | l);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(input[i]);
        i += 1;
    }
    out
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn decode_base64(input: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = [0u8; 4];
    let mut count = 0usize;
    for &b in input {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            buf[count] = 64;
            count += 1;
        } else {
            let v = match b {
                b'A'..=b'Z' => b - b'A',
                b'a'..=b'z' => b - b'a' + 26,
                b'0'..=b'9' => b - b'0' + 52,
                b'+' | b'-' => 62,
                b'/' | b'_' => 63,
                _ => return None,
            };
            buf[count] = v;
            count += 1;
        }
        if count == 4 {
            if buf[0] >= 64 || buf[1] >= 64 {
                return None;
            }
            out.push((buf[0] << 2) | (buf[1] >> 4));
            if buf[2] < 64 {
                out.push((buf[1] << 4) | (buf[2] >> 2));
                if buf[3] < 64 {
                    out.push((buf[2] << 6) | buf[3]);
                }
            }
            count = 0;
        }
    }
    if count >= 2 && buf[0] < 64 && buf[1] < 64 {
        out.push((buf[0] << 2) | (buf[1] >> 4));
        if count == 3 && buf[2] < 64 {
            out.push((buf[1] << 4) | (buf[2] >> 2));
        }
    }
    Some(out)
}

fn decode_html_bytes(raw: &[u8]) -> String {
    if raw.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&raw[3..]).into_owned();
    }
    if raw.starts_with(&[0xFF, 0xFE]) {
        return UTF_16LE.decode(&raw[2..]).0.into_owned();
    }
    if raw.starts_with(&[0xFE, 0xFF]) {
        return UTF_16BE.decode(&raw[2..]).0.into_owned();
    }
    let head = String::from_utf8_lossy(&raw[..raw.len().min(2048)]).to_ascii_lowercase();
    if head.contains("windows-1254") || head.contains("iso-8859-9") || head.contains("latin5") {
        return WINDOWS_1254.decode(raw).0.into_owned();
    }
    if let Ok(s) = std::str::from_utf8(raw) {
        return s.to_string();
    }
    WINDOWS_1254.decode(raw).0.into_owned()
}

fn parse_html_bytes(raw: &[u8], default_title: &str) -> Result<Document, IoError> {
    let html = decode_html_bytes(raw);
    let mut doc = Document::new_blank(default_title, "Calibri", 11.0);
    doc.blocks.clear();

    let base_style = TextStyle::with_defaults("Calibri", 11.0);
    let mut style_stack: Vec<TextStyle> = vec![base_style.clone()];
    let mut cur_para: Option<Paragraph> = None;
    let mut list_stack: Vec<ListKind> = Vec::new();
    let mut skip_tag: Option<String> = None;
    let mut in_title = false;
    let mut title_buf = String::new();
    let mut in_pre = false;
    let mut inline_img_count = 0usize;

    struct HtmlCell {
        text: String,
        bold: bool,
        col_span: usize,
        row_span: usize,
    }
    impl HtmlCellLike for HtmlCell {
        fn text(&self) -> &str {
            &self.text
        }
        fn bold(&self) -> bool {
            self.bold
        }
        fn col_span(&self) -> usize {
            self.col_span
        }
        fn row_span(&self) -> usize {
            self.row_span
        }
    }
    struct HtmlTableState {
        rows: Vec<Vec<HtmlCell>>,
        cur_row: Vec<HtmlCell>,
        in_cell: bool,
        cur_cell_text: String,
        cur_cell_bold: bool,
        cur_cell_colspan: usize,
        cur_cell_rowspan: usize,
    }
    let mut table_stack: Vec<HtmlTableState> = Vec::new();

    let flush_para = |doc: &mut Document, cur_para: &mut Option<Paragraph>| {
        if let Some(mut p) = cur_para.take() {
            p.merge_adjacent_runs();
            let has_text = p.runs.iter().any(|r| !r.text.trim().is_empty());
            if has_text {
                doc.blocks.push(Block::Paragraph(p));
            }
        }
    };

    let start_para = |doc: &mut Document,
                      cur_para: &mut Option<Paragraph>,
                      pstyle: ParagraphStyle,
                      align: Alignment,
                      list_kind: ListKind,
                      list_level: u8| {
        flush_para(doc, cur_para);
        let pid = doc.alloc_id();
        let mut p = Paragraph::new(pid);
        p.style = pstyle;
        p.alignment = align;
        p.list_kind = list_kind;
        p.list_level = list_level;
        p.runs.clear();
        *cur_para = Some(p);
    };

    let bytes = html.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            // HTML yorumu <!-- ... -->
            if html[i..].starts_with("<!--") {
                if let Some(end) = html[i + 4..].find("-->") {
                    i = i + 4 + end + 3;
                    continue;
                } else {
                    break;
                }
            }
            let Some(rel_gt) = html[i + 1..].find('>') else {
                break;
            };
            let raw_tag = html[i + 1..i + 1 + rel_gt].trim();
            i = i + 1 + rel_gt + 1;
            if raw_tag.is_empty() || raw_tag.starts_with('!') || raw_tag.starts_with('?') {
                continue;
            }
            let is_end = raw_tag.starts_with('/');
            let is_self_closing = raw_tag.ends_with('/');
            let inner = raw_tag
                .trim_start_matches('/')
                .trim_end_matches('/')
                .trim();
            let mut split_it = inner.splitn(2, |c: char| c.is_ascii_whitespace());
            let tag = split_it.next().unwrap_or("").to_ascii_lowercase();
            let attrs = split_it.next().unwrap_or("");

            if let Some(ref sk) = skip_tag {
                if is_end && &tag == sk {
                    skip_tag = None;
                }
                continue;
            }
            if !is_end && matches!(tag.as_str(), "style" | "script" | "noscript" | "svg") {
                if !is_self_closing {
                    skip_tag = Some(tag);
                }
                continue;
            }
            if tag == "title" {
                if !is_end && !is_self_closing {
                    in_title = true;
                    title_buf.clear();
                } else if is_end {
                    in_title = false;
                    let t = decode_html_entities(title_buf.trim());
                    if !t.is_empty() {
                        doc.title = t;
                    }
                }
                continue;
            }
            if matches!(tag.as_str(), "head" | "meta" | "link" | "html" | "body") {
                continue;
            }

            if is_end {
                match tag.as_str() {
                    "b" | "strong" | "i" | "em" | "u" | "ins" | "s" | "del" | "strike" | "sup"
                    | "sub" | "span" | "font" | "a" | "code" | "mark" => {
                        if style_stack.len() > 1 {
                            style_stack.pop();
                        }
                    }
                    "pre" => {
                        in_pre = false;
                        flush_para(&mut doc, &mut cur_para);
                    }
                    "ul" | "ol" => {
                        flush_para(&mut doc, &mut cur_para);
                        list_stack.pop();
                    }
                    "p" | "div" | "blockquote" | "li" | "h1" | "h2" | "h3" | "h4" | "h5"
                    | "h6" => {
                        if let Some(ts) = table_stack.last_mut() {
                            if ts.in_cell && !ts.cur_cell_text.is_empty() && !ts.cur_cell_text.ends_with('\n') {
                                ts.cur_cell_text.push('\n');
                            }
                        } else {
                            flush_para(&mut doc, &mut cur_para);
                            if matches!(tag.as_str(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
                                && style_stack.len() > 1
                            {
                                style_stack.pop();
                            }
                        }
                    }
                    "td" | "th" => {
                        if let Some(ts) = table_stack.last_mut() {
                            if ts.in_cell {
                                ts.in_cell = false;
                                let txt = std::mem::take(&mut ts.cur_cell_text).trim().to_string();
                                ts.cur_row.push(HtmlCell {
                                    text: txt,
                                    bold: ts.cur_cell_bold,
                                    col_span: ts.cur_cell_colspan,
                                    row_span: ts.cur_cell_rowspan,
                                });
                            }
                        }
                    }
                    "tr" => {
                        if let Some(ts) = table_stack.last_mut() {
                            if ts.in_cell {
                                ts.in_cell = false;
                                let txt = std::mem::take(&mut ts.cur_cell_text).trim().to_string();
                                ts.cur_row.push(HtmlCell {
                                    text: txt,
                                    bold: ts.cur_cell_bold,
                                    col_span: ts.cur_cell_colspan,
                                    row_span: ts.cur_cell_rowspan,
                                });
                            }
                            if !ts.cur_row.is_empty() && ts.rows.len() < MAX_TABLE_ROWS {
                                ts.rows.push(std::mem::take(&mut ts.cur_row));
                            } else {
                                ts.cur_row.clear();
                            }
                        }
                    }
                    "table" => {
                        if let Some(ts) = table_stack.pop() {
                            if let Some(parent) = table_stack.last_mut() {
                                if parent.in_cell {
                                    for r in ts.rows {
                                        let line: String = r
                                            .into_iter()
                                            .map(|c| c.text)
                                            .filter(|s| !s.is_empty())
                                            .collect::<Vec<_>>()
                                            .join(" | ");
                                        if !line.is_empty() {
                                            if !parent.cur_cell_text.is_empty() {
                                                parent.cur_cell_text.push('\n');
                                            }
                                            parent.cur_cell_text.push_str(&line);
                                        }
                                    }
                                }
                            } else if !ts.rows.is_empty() {
                                push_html_table_block(&mut doc, ts.rows);
                            }
                        }
                    }
                    _ => {}
                }
            } else {
                // Açılış / kendi kendini kapatan etiketler
                let in_cell = table_stack.last().map(|t| t.in_cell).unwrap_or(false);
                match tag.as_str() {
                    "br" => {
                        if in_cell {
                            if let Some(ts) = table_stack.last_mut() {
                                ts.cur_cell_text.push('\n');
                            }
                        } else if let Some(ref mut p) = cur_para {
                            let st = style_stack.last().cloned().unwrap_or_else(|| base_style.clone());
                            p.runs.push(TextRun::new("\n", st));
                        }
                    }
                    "hr" if !in_cell => {
                        flush_para(&mut doc, &mut cur_para);
                        doc.blocks.push(Block::HorizontalRule);
                    }
                    "img" if !in_cell && inline_img_count < MAX_INLINE_IMAGES => {
                        if let Some(src) = get_html_attr(attrs, "src") {
                            if let Some(im_block) = decode_data_uri_image(&src, &mut doc) {
                                flush_para(&mut doc, &mut cur_para);
                                doc.blocks.push(Block::Image(im_block));
                                inline_img_count += 1;
                            }
                        }
                    }
                    "table" => {
                        flush_para(&mut doc, &mut cur_para);
                        table_stack.push(HtmlTableState {
                            rows: Vec::new(),
                            cur_row: Vec::new(),
                            in_cell: false,
                            cur_cell_text: String::new(),
                            cur_cell_bold: false,
                            cur_cell_colspan: 1,
                            cur_cell_rowspan: 1,
                        });
                    }
                    "tr" if !table_stack.is_empty() => {
                        if let Some(ts) = table_stack.last_mut() {
                            ts.cur_row.clear();
                        }
                    }
                    "td" | "th" if !table_stack.is_empty() => {
                        if let Some(ts) = table_stack.last_mut() {
                            if ts.in_cell {
                                let txt = std::mem::take(&mut ts.cur_cell_text).trim().to_string();
                                ts.cur_row.push(HtmlCell {
                                    text: txt,
                                    bold: ts.cur_cell_bold,
                                    col_span: ts.cur_cell_colspan,
                                    row_span: ts.cur_cell_rowspan,
                                });
                            }
                            ts.in_cell = true;
                            ts.cur_cell_text.clear();
                            ts.cur_cell_bold = tag == "th";
                            ts.cur_cell_colspan = get_html_attr(attrs, "colspan")
                                .and_then(|v| v.trim().parse::<usize>().ok())
                                .unwrap_or(1)
                                .clamp(1, MAX_TABLE_COLS);
                            ts.cur_cell_rowspan = get_html_attr(attrs, "rowspan")
                                .and_then(|v| v.trim().parse::<usize>().ok())
                                .unwrap_or(1)
                                .clamp(1, 200);
                        }
                    }
                    "ul" if !in_cell => {
                        flush_para(&mut doc, &mut cur_para);
                        list_stack.push(ListKind::Bullet);
                    }
                    "ol" if !in_cell => {
                        flush_para(&mut doc, &mut cur_para);
                        list_stack.push(ListKind::Numbered);
                    }
                    "li" if !in_cell => {
                        let lk = list_stack.last().copied().unwrap_or(ListKind::Bullet);
                        let lvl = list_stack.len().saturating_sub(1).min(4) as u8;
                        start_para(
                            &mut doc,
                            &mut cur_para,
                            ParagraphStyle::Normal,
                            parse_html_align(attrs),
                            lk,
                            lvl,
                        );
                    }
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" if !in_cell => {
                        let (ps, sz) = match tag.as_str() {
                            "h1" => (ParagraphStyle::Heading1, 18.0),
                            "h2" => (ParagraphStyle::Heading2, 15.0),
                            "h3" => (ParagraphStyle::Heading3, 13.0),
                            "h4" => (ParagraphStyle::Heading4, 12.0),
                            "h5" => (ParagraphStyle::Heading5, 11.5),
                            _ => (ParagraphStyle::Heading6, 11.0),
                        };
                        start_para(
                            &mut doc,
                            &mut cur_para,
                            ps,
                            parse_html_align(attrs),
                            ListKind::None,
                            0,
                        );
                        let mut st = style_stack.last().cloned().unwrap_or_else(|| base_style.clone());
                        st.bold = true;
                        st.font_size = sz;
                        apply_html_inline_css(attrs, &mut st);
                        if !is_self_closing {
                            style_stack.push(st);
                        }
                    }
                    "p" | "div" | "blockquote" | "pre" if !in_cell => {
                        let ps = if tag == "blockquote" {
                            ParagraphStyle::Quote
                        } else if tag == "pre" {
                            in_pre = !is_self_closing;
                            ParagraphStyle::Code
                        } else {
                            ParagraphStyle::Normal
                        };
                        if let Some(css) = get_html_attr(attrs, "style") {
                            let low = css.to_ascii_lowercase();
                            if low.contains("page-break-before") && low.contains("always")
                                || low.contains("break-before") && low.contains("page")
                            {
                                flush_para(&mut doc, &mut cur_para);
                                doc.blocks.push(Block::PageBreak);
                            }
                        }
                        start_para(
                            &mut doc,
                            &mut cur_para,
                            ps,
                            parse_html_align(attrs),
                            ListKind::None,
                            0,
                        );
                    }
                    "b" | "strong" | "i" | "em" | "u" | "ins" | "s" | "del" | "strike" | "sup"
                    | "sub" | "span" | "font" | "a" | "code" | "mark" => {
                        if !is_self_closing {
                            let mut st =
                                style_stack.last().cloned().unwrap_or_else(|| base_style.clone());
                            match tag.as_str() {
                                "b" | "strong" => st.bold = true,
                                "i" | "em" => st.italic = true,
                                "u" | "ins" => st.underline = true,
                                "s" | "del" | "strike" => st.strikethrough = true,
                                "sup" => {
                                    st.superscript = true;
                                    st.subscript = false;
                                }
                                "sub" => {
                                    st.subscript = true;
                                    st.superscript = false;
                                }
                                "code" => st.font_family = "Consolas".to_string(),
                                "mark" => st.highlight = Some(ColorRgb::new(255, 255, 0)),
                                "a" => {
                                    if let Some(href) = get_html_attr(attrs, "href") {
                                        let t = decode_html_entities(href.trim());
                                        let low = t.to_ascii_lowercase();
                                        if low.starts_with("http://")
                                            || low.starts_with("https://")
                                            || low.starts_with("mailto:")
                                        {
                                            st.hyperlink = Some(t);
                                            st.underline = true;
                                        }
                                    }
                                }
                                "font" => {
                                    if let Some(col) = get_html_attr(attrs, "color") {
                                        if let Some(rgb) = parse_css_color(&col) {
                                            st.color = Some(rgb);
                                        }
                                    }
                                    if let Some(face) = get_html_attr(attrs, "face") {
                                        let f = face.split(',').next().unwrap_or("").trim();
                                        if !f.is_empty() {
                                            st.font_family = f.to_string();
                                        }
                                    }
                                }
                                _ => {}
                            }
                            apply_html_inline_css(attrs, &mut st);
                            style_stack.push(st);
                        }
                    }
                    _ => {}
                }
            }
        } else {
            let next_lt = html[i..].find('<').map(|r| i + r).unwrap_or(html.len());
            let chunk = &html[i..next_lt];
            i = next_lt;
            if skip_tag.is_some() {
                continue;
            }
            if in_title {
                title_buf.push_str(chunk);
                continue;
            }
            let decoded = decode_html_entities(chunk);
            let text = if in_pre {
                decoded
            } else {
                collapse_html_ws(&decoded)
            };
            if text.is_empty() {
                continue;
            }
            if let Some(ts) = table_stack.last_mut() {
                if ts.in_cell {
                    if !ts.cur_cell_text.is_empty()
                        && !ts.cur_cell_text.ends_with([' ', '\n'])
                        && !text.starts_with(' ')
                    {
                        ts.cur_cell_text.push(' ');
                    }
                    ts.cur_cell_text.push_str(text.trim_start_matches(' '));
                }
                continue;
            }
            if cur_para.is_none() {
                if text.trim().is_empty() {
                    continue;
                }
                let pid = doc.alloc_id();
                let mut p = Paragraph::new(pid);
                p.runs.clear();
                cur_para = Some(p);
            }
            if let Some(ref mut p) = cur_para {
                let st = style_stack
                    .last()
                    .cloned()
                    .unwrap_or_else(|| base_style.clone());
                let trimmed = if p.runs.is_empty() && !in_pre {
                    text.trim_start().to_string()
                } else {
                    text
                };
                if !trimmed.is_empty() {
                    if let Some(last) = p.runs.last_mut() {
                        if last.style == st {
                            last.text.push_str(&trimmed);
                            continue;
                        }
                    }
                    p.runs.push(TextRun::new(trimmed, st));
                }
            }
        }
    }
    flush_para(&mut doc, &mut cur_para);
    while let Some(ts) = table_stack.pop() {
        if table_stack.is_empty() && !ts.rows.is_empty() {
            push_html_table_block(&mut doc, ts.rows);
        }
    }
    doc.ensure_non_empty();
    Ok(doc)
}

fn push_html_table_block<T>(doc: &mut Document, raw_rows: Vec<Vec<T>>)
where
    T: HtmlCellLike,
{
    let nrows = raw_rows.len().min(MAX_TABLE_ROWS);
    if nrows == 0 {
        return;
    }
    // Occupancy ızgarasıyla colspan + rowspan yerleştirmesi
    let mut grid: Vec<Vec<Option<TableCell>>> = vec![Vec::new(); nrows];
    let mut max_cols = 1usize;

    for (r_idx, row) in raw_rows.into_iter().take(nrows).enumerate() {
        let mut c_idx = 0usize;
        for cell in row {
            while c_idx < grid[r_idx].len() && grid[r_idx][c_idx].is_some() {
                c_idx += 1;
            }
            if c_idx >= MAX_TABLE_COLS {
                break;
            }
            let cspan = cell.col_span().clamp(1, MAX_TABLE_COLS - c_idx);
            let rspan = cell.row_span().clamp(1, nrows - r_idx);
            let end_c = c_idx + cspan;
            max_cols = max_cols.max(end_c);
            for dr in 0..rspan {
                let rr = r_idx + dr;
                if grid[rr].len() < end_c {
                    grid[rr].resize(end_c, None);
                }
                for dc in 0..cspan {
                    let cc = c_idx + dc;
                    if dr == 0 && dc == 0 {
                        let mut tc = TableCell::default();
                        tc.text = cell.text().to_string();
                        tc.bold = cell.bold() || r_idx == 0;
                        tc.col_span = cspan;
                        tc.row_span = rspan;
                        if r_idx == 0 {
                            tc.shading = Some(ColorRgb::new(235, 241, 250));
                        }
                        grid[rr][cc] = Some(tc);
                    } else if grid[rr][cc].is_none() {
                        let mut hidden = TableCell::default();
                        hidden.merged_hidden = true;
                        grid[rr][cc] = Some(hidden);
                    }
                }
            }
            c_idx = end_c;
        }
    }

    let ncols = max_cols.clamp(1, MAX_TABLE_COLS);
    let mut rows = Vec::with_capacity(nrows);
    for (r_idx, mut row_opt) in grid.into_iter().enumerate() {
        row_opt.resize(ncols, None);
        let row: Vec<TableCell> = row_opt
            .into_iter()
            .map(|o| {
                o.unwrap_or_else(|| {
                    let mut c = TableCell::default();
                    if r_idx == 0 {
                        c.bold = true;
                        c.shading = Some(ColorRgb::new(235, 241, 250));
                    }
                    c
                })
            })
            .collect();
        rows.push(row);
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
}

trait HtmlCellLike {
    fn text(&self) -> &str;
    fn bold(&self) -> bool;
    fn col_span(&self) -> usize;
    fn row_span(&self) -> usize;
}

fn decode_data_uri_image(src: &str, doc: &mut Document) -> Option<ImageBlock> {
    let trimmed = src.trim();
    let rest = trimmed.strip_prefix("data:")?;
    let (meta, payload) = rest.split_once(',')?;
    let meta_low = meta.to_ascii_lowercase();
    if !meta_low.starts_with("image/") || !meta_low.contains(";base64") {
        return None;
    }
    let mime = meta_low.split(';').next().unwrap_or("image/png").to_string();
    let clean_mime = match mime.as_str() {
        "image/png" | "image/jpeg" | "image/jpg" | "image/gif" | "image/webp" | "image/bmp"
        | "image/tiff" | "image/x-icon" => {
            if mime == "image/jpg" {
                "image/jpeg".to_string()
            } else {
                mime
            }
        }
        _ => return None,
    };
    if payload.len() > (MAX_INLINE_IMAGE_BYTES * 4) / 3 + 64 {
        return None;
    }
    let bytes = decode_base64(payload.as_bytes())?;
    if bytes.is_empty() || bytes.len() > MAX_INLINE_IMAGE_BYTES {
        return None;
    }
    let (w_pt, h_pt) = match image::load_from_memory(&bytes) {
        Ok(im) => {
            let pw = im.width().max(1) as f32;
            let ph = im.height().max(1) as f32;
            let tw = (pw * 0.75).clamp(80.0, 380.0);
            let th = (tw * (ph / pw)).clamp(36.0, 460.0);
            (tw, th)
        }
        Err(_) => return None,
    };
    let ext = match clean_mime.as_str() {
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/bmp" => "bmp",
        "image/tiff" => "tiff",
        "image/x-icon" => "ico",
        _ => "png",
    };
    let id = doc.alloc_id();
    Some(ImageBlock {
        id,
        filename: format!("html_gorsel_{}.{}", id, ext),
        mime: clean_mime,
        bytes: Arc::new(bytes),
        width_pt: w_pt,
        height_pt: h_pt,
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

fn get_html_attr(attrs: &str, wanted: &str) -> Option<String> {
    let mut i = 0usize;
    let bytes = attrs.as_bytes();
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        let name = &attrs[name_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let val = if bytes[i] == b'"' || bytes[i] == b'\'' {
            let q = bytes[i];
            i += 1;
            let vs = i;
            while i < bytes.len() && bytes[i] != q {
                i += 1;
            }
            let v = &attrs[vs..i];
            if i < bytes.len() {
                i += 1;
            }
            v
        } else {
            let vs = i;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            &attrs[vs..i]
        };
        if name.eq_ignore_ascii_case(wanted) {
            return Some(val.to_string());
        }
    }
    None
}

fn parse_html_align(attrs: &str) -> Alignment {
    if let Some(a) = get_html_attr(attrs, "align") {
        match a.trim().to_ascii_lowercase().as_str() {
            "center" => return Alignment::Center,
            "right" => return Alignment::Right,
            "justify" => return Alignment::Justify,
            _ => {}
        }
    }
    if let Some(css) = get_html_attr(attrs, "style") {
        for decl in css.split(';') {
            if let Some((k, v)) = decl.split_once(':') {
                if k.trim().eq_ignore_ascii_case("text-align") {
                    match v.trim().to_ascii_lowercase().as_str() {
                        "center" => return Alignment::Center,
                        "right" => return Alignment::Right,
                        "justify" => return Alignment::Justify,
                        _ => {}
                    }
                }
            }
        }
    }
    Alignment::Left
}

fn apply_html_inline_css(attrs: &str, st: &mut TextStyle) {
    let Some(css) = get_html_attr(attrs, "style") else {
        return;
    };
    for decl in css.split(';') {
        let Some((k, v)) = decl.split_once(':') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim().to_ascii_lowercase();
        match key.as_str() {
            "font-weight" => {
                if val == "normal" || val == "lighter" {
                    st.bold = false;
                } else if val == "bold" || val == "bolder" {
                    st.bold = true;
                } else if let Ok(n) = val.parse::<u32>() {
                    st.bold = n >= 600;
                }
            }
            "font-style" => {
                if val == "normal" {
                    st.italic = false;
                } else if val == "italic" || val == "oblique" {
                    st.italic = true;
                }
            }
            "text-decoration" | "text-decoration-line" => {
                if val == "none" {
                    st.underline = false;
                    st.strikethrough = false;
                } else {
                    if val.contains("underline") {
                        st.underline = true;
                    }
                    if val.contains("line-through") {
                        st.strikethrough = true;
                    }
                }
            }
            "color" => {
                if let Some(rgb) = parse_css_color(&val) {
                    st.color = Some(rgb);
                }
            }
            "background" | "background-color" => {
                if let Some(rgb) = parse_css_color(&val) {
                    if rgb != ColorRgb::WHITE {
                        st.highlight = Some(rgb);
                    }
                }
            }
            "font-size" => {
                if let Some(n) = val.strip_suffix("pt").and_then(|s| s.trim().parse::<f32>().ok()) {
                    st.font_size = n.clamp(7.0, 72.0);
                } else if let Some(n) =
                    val.strip_suffix("px").and_then(|s| s.trim().parse::<f32>().ok())
                {
                    st.font_size = (n * 0.75).clamp(7.0, 72.0);
                }
            }
            _ => {}
        }
    }
}

fn parse_css_color(val: &str) -> Option<ColorRgb> {
    let t = val.trim();
    if let Some(hex) = t.strip_prefix('#') {
        if hex.is_ascii() && hex.len() == 6 {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            return Some(ColorRgb::new(r, g, b));
        } else if hex.is_ascii() && hex.len() == 3 {
            let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
            return Some(ColorRgb::new(r, g, b));
        }
    }
    if let Some(inner) = t.strip_prefix("rgb(").and_then(|s| s.strip_suffix(')')) {
        let mut nums = inner.split(',').filter_map(|p| p.trim().parse::<u8>().ok());
        return Some(ColorRgb::new(nums.next()?, nums.next()?, nums.next()?));
    }
    match t.to_ascii_lowercase().as_str() {
        "red" => Some(ColorRgb::new(220, 38, 38)),
        "blue" => Some(ColorRgb::new(37, 99, 235)),
        "green" => Some(ColorRgb::new(22, 163, 74)),
        "black" => Some(ColorRgb::BLACK),
        "white" => Some(ColorRgb::WHITE),
        "yellow" => Some(ColorRgb::new(255, 255, 0)),
        "gray" | "grey" => Some(ColorRgb::new(100, 116, 139)),
        _ => None,
    }
}

fn collapse_html_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = false;
    for ch in s.chars() {
        if ch == '\u{00A0}' {
            out.push(' ');
            prev_ws = false;
        } else if ch.is_whitespace() {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    out
}

/// HTML5 ve Türkçe isimlendirilmiş/sayısal karakter varlıklarını çözer.
pub fn decode_html_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(rel_semi) = input[i + 1..].find(';') {
                if rel_semi <= 12 {
                    let ent = &input[i + 1..i + 1 + rel_semi];
                    if let Some(ch) = resolve_html_entity(ent) {
                        out.push(ch);
                        i = i + 1 + rel_semi + 1;
                        continue;
                    }
                }
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn resolve_html_entity(ent: &str) -> Option<char> {
    if let Some(num) = ent.strip_prefix('#') {
        let code = if let Some(hex) = num.strip_prefix('x').or_else(|| num.strip_prefix('X')) {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            num.parse::<u32>().ok()?
        };
        return char::from_u32(code);
    }
    let ch = match ent {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "ndash" => '–',
        "mdash" => '—',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "hellip" => '…',
        "bull" => '•',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "euro" => '€',
        "pound" => '£',
        "times" => '×',
        "divide" => '÷',
        "plusmn" => '±',
        "deg" => '°',
        "sect" => '§',
        "para" => '¶',
        "laquo" => '«',
        "raquo" => '»',
        "ccedil" => 'ç',
        "Ccedil" => 'Ç',
        "ouml" => 'ö',
        "Ouml" => 'Ö',
        "uuml" => 'ü',
        "Uuml" => 'Ü',
        "acirc" => 'â',
        "Acirc" => 'Â',
        "icirc" => 'î',
        "Icirc" => 'Î',
        "ucirc" => 'û',
        "Ucirc" => 'Û',
        "Gbreve" => 'Ğ',
        "gbreve" => 'ğ',
        "Scedil" => 'Ş',
        "scedil" => 'ş',
        "Idot" => 'İ',
        "inodot" => 'ı',
        _ => return None,
    };
    Some(ch)
}

// ============================================================================
// 2. WORDPROCESSINGML 2003 & FLAT OPC XML OKUYUCU (`.xml`)
// ============================================================================

pub fn read_wordml(path: &Path) -> Result<Document, IoError> {
    let raw = read_file_bounded(path)?;
    let title = title_from_path(path);
    read_wordml_bytes(&raw, &title)
}

pub fn read_wordml_bytes(raw: &[u8], default_title: &str) -> Result<Document, IoError> {
    let xml = decode_html_bytes(raw);
    let mut doc = Document::new_blank(default_title, "Calibri", 11.0);
    doc.blocks.clear();

    let mut reader = Reader::from_str(&xml);
    reader.config_mut().trim_text(false);
    let mut buf = Vec::new();

    let mut in_body = false;
    let mut skip_depth = 0usize;
    let mut in_p = false;
    let mut in_r = false;
    let mut in_t = false;
    let mut cur_p = Paragraph::new(1);
    let mut cur_run_style = TextStyle::with_defaults("Calibri", 11.0);
    let mut cur_run_text = String::new();

    struct WmlCell {
        text: String,
        bold: bool,
        col_span: usize,
        row_span: usize,
    }
    impl HtmlCellLike for WmlCell {
        fn text(&self) -> &str {
            &self.text
        }
        fn bold(&self) -> bool {
            self.bold
        }
        fn col_span(&self) -> usize {
            self.col_span
        }
        fn row_span(&self) -> usize {
            self.row_span
        }
    }
    struct WmlTable {
        rows: Vec<Vec<WmlCell>>,
        cur_row: Vec<WmlCell>,
        in_tc: bool,
        cur_cell_text: String,
        cur_cell_bold: bool,
        cur_cell_colspan: usize,
        cur_cell_paras: usize,
    }
    let mut tables: Vec<WmlTable> = Vec::new();

    let get_val = |e: &BytesStart<'_>, wanted: &str| -> Option<String> {
        for attr in e.attributes().flatten() {
            let k = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
            let local = k.rsplit(':').next().unwrap_or(k);
            if local == wanted {
                if let Ok(v) = attr.unescape_value() {
                    return Some(v.into_owned());
                }
            }
        }
        None
    };

    loop {
        let in_tc = tables.last().map(|t| t.in_tc).unwrap_or(false);
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let qn = e.name();
                let raw_tag = std::str::from_utf8(qn.as_ref()).unwrap_or("");
                let tag = raw_tag.rsplit(':').next().unwrap_or(raw_tag);
                if skip_depth > 0 {
                    skip_depth += 1;
                    buf.clear();
                    continue;
                }
                if !in_body {
                    if tag == "body" {
                        in_body = true;
                    }
                    buf.clear();
                    continue;
                }
                if matches!(tag, "del" | "moveFrom" | "instrText" | "fldData" | "binData") {
                    skip_depth = 1;
                    buf.clear();
                    continue;
                }
                match tag {
                    "tbl" => {
                        tables.push(WmlTable {
                            rows: Vec::new(),
                            cur_row: Vec::new(),
                            in_tc: false,
                            cur_cell_text: String::new(),
                            cur_cell_bold: false,
                            cur_cell_colspan: 1,
                            cur_cell_paras: 0,
                        });
                    }
                    "tr" if !tables.is_empty() => {
                        if let Some(t) = tables.last_mut() {
                            t.cur_row.clear();
                        }
                    }
                    "tc" if !tables.is_empty() => {
                        if let Some(t) = tables.last_mut() {
                            t.in_tc = true;
                            t.cur_cell_text.clear();
                            t.cur_cell_bold = false;
                            t.cur_cell_colspan = 1;
                            t.cur_cell_paras = 0;
                        }
                    }
                    "p" => {
                        if in_tc {
                            if let Some(t) = tables.last_mut() {
                                if t.cur_cell_paras > 0 && !t.cur_cell_text.is_empty() {
                                    t.cur_cell_text.push('\n');
                                }
                                t.cur_cell_paras += 1;
                            }
                        } else {
                            in_p = true;
                            let pid = doc.alloc_id();
                            cur_p = Paragraph::new(pid);
                            cur_p.runs.clear();
                        }
                    }
                    "r" => {
                        in_r = true;
                        cur_run_style = TextStyle::with_defaults("Calibri", 11.0);
                        cur_run_text.clear();
                    }
                    "t" if in_r => {
                        in_t = true;
                    }
                    "pStyle" if in_p && !in_tc => {
                        if let Some(v) = get_val(&e, "val") {
                            apply_wml_pstyle(&v, &mut cur_p);
                        }
                    }
                    "jc" if in_p && !in_tc => {
                        if let Some(v) = get_val(&e, "val") {
                            cur_p.alignment = parse_wml_align(&v);
                        }
                    }
                    "gridSpan" if in_tc => {
                        if let Some(t) = tables.last_mut() {
                            t.cur_cell_colspan = get_val(&e, "val")
                                .and_then(|v| v.parse::<usize>().ok())
                                .unwrap_or(1)
                                .clamp(1, MAX_TABLE_COLS);
                        }
                    }
                    "b" if in_r => {
                        let on = get_val(&e, "val")
                            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false") && !v.eq_ignore_ascii_case("off"))
                            .unwrap_or(true);
                        cur_run_style.bold = on;
                        if in_tc && on {
                            if let Some(t) = tables.last_mut() {
                                t.cur_cell_bold = true;
                            }
                        }
                    }
                    "i" if in_r => {
                        let on = get_val(&e, "val")
                            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false") && !v.eq_ignore_ascii_case("off"))
                            .unwrap_or(true);
                        cur_run_style.italic = on;
                    }
                    "u" if in_r => {
                        let on = get_val(&e, "val")
                            .map(|v| !v.eq_ignore_ascii_case("none"))
                            .unwrap_or(true);
                        cur_run_style.underline = on;
                    }
                    "strike" if in_r => {
                        let on = get_val(&e, "val")
                            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
                            .unwrap_or(true);
                        cur_run_style.strikethrough = on;
                    }
                    "color" if in_r => {
                        if let Some(hex) = get_val(&e, "val") {
                            if let Some(rgb) = parse_css_color(&format!("#{}", hex.trim_start_matches('#'))) {
                                cur_run_style.color = Some(rgb);
                            }
                        }
                    }
                    "sz" if in_r => {
                        if let Some(hp) = get_val(&e, "val").and_then(|v| v.parse::<f32>().ok()) {
                            cur_run_style.font_size = (hp * 0.5).clamp(7.0, 72.0);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                if !in_body || skip_depth > 0 {
                    buf.clear();
                    continue;
                }
                let qn = e.name();
                let raw_tag = std::str::from_utf8(qn.as_ref()).unwrap_or("");
                let tag = raw_tag.rsplit(':').next().unwrap_or(raw_tag);
                match tag {
                    "pStyle" if in_p && !in_tc => {
                        if let Some(v) = get_val(&e, "val") {
                            apply_wml_pstyle(&v, &mut cur_p);
                        }
                    }
                    "jc" if in_p && !in_tc => {
                        if let Some(v) = get_val(&e, "val") {
                            cur_p.alignment = parse_wml_align(&v);
                        }
                    }
                    "gridSpan" if in_tc => {
                        if let Some(t) = tables.last_mut() {
                            t.cur_cell_colspan = get_val(&e, "val")
                                .and_then(|v| v.parse::<usize>().ok())
                                .unwrap_or(1)
                                .clamp(1, MAX_TABLE_COLS);
                        }
                    }
                    "b" if in_r => {
                        let on = get_val(&e, "val")
                            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false") && !v.eq_ignore_ascii_case("off"))
                            .unwrap_or(true);
                        cur_run_style.bold = on;
                        if in_tc && on {
                            if let Some(t) = tables.last_mut() {
                                t.cur_cell_bold = true;
                            }
                        }
                    }
                    "i" if in_r => {
                        let on = get_val(&e, "val")
                            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false") && !v.eq_ignore_ascii_case("off"))
                            .unwrap_or(true);
                        cur_run_style.italic = on;
                    }
                    "u" if in_r => {
                        let on = get_val(&e, "val")
                            .map(|v| !v.eq_ignore_ascii_case("none"))
                            .unwrap_or(true);
                        cur_run_style.underline = on;
                    }
                    "strike" if in_r => {
                        let on = get_val(&e, "val")
                            .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
                            .unwrap_or(true);
                        cur_run_style.strikethrough = on;
                    }
                    "color" if in_r => {
                        if let Some(hex) = get_val(&e, "val") {
                            if let Some(rgb) = parse_css_color(&format!("#{}", hex.trim_start_matches('#'))) {
                                cur_run_style.color = Some(rgb);
                            }
                        }
                    }
                    "sz" if in_r => {
                        if let Some(hp) = get_val(&e, "val").and_then(|v| v.parse::<f32>().ok()) {
                            cur_run_style.font_size = (hp * 0.5).clamp(7.0, 72.0);
                        }
                    }
                    "br" if in_r => {
                        if get_val(&e, "type").as_deref() == Some("page") && !in_tc {
                            doc.blocks.push(Block::PageBreak);
                        } else if in_tc {
                            if let Some(t) = tables.last_mut() {
                                t.cur_cell_text.push('\n');
                            }
                        } else {
                            cur_run_text.push('\n');
                        }
                    }
                    "tab" if in_r => {
                        if in_tc {
                            if let Some(t) = tables.last_mut() {
                                t.cur_cell_text.push('\t');
                            }
                        } else {
                            cur_run_text.push('\t');
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(t)) => {
                if in_body && skip_depth == 0 && in_t {
                    if let Ok(decoded) = t.unescape() {
                        if in_tc {
                            if let Some(tbl) = tables.last_mut() {
                                tbl.cur_cell_text.push_str(&decoded);
                            }
                        } else {
                            cur_run_text.push_str(&decoded);
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                let qn = e.name();
                let raw_tag = std::str::from_utf8(qn.as_ref()).unwrap_or("");
                let tag = raw_tag.rsplit(':').next().unwrap_or(raw_tag);
                if skip_depth > 0 {
                    skip_depth -= 1;
                    buf.clear();
                    continue;
                }
                if !in_body {
                    buf.clear();
                    continue;
                }
                match tag {
                    "body" => in_body = false,
                    "t" => in_t = false,
                    "r" => {
                        in_r = false;
                        in_t = false;
                        if in_p && !in_tc && !cur_run_text.is_empty() {
                            cur_p.runs.push(TextRun::new(
                                std::mem::take(&mut cur_run_text),
                                cur_run_style.clone(),
                            ));
                        } else {
                            cur_run_text.clear();
                        }
                    }
                    "p" if !in_tc && in_p => {
                        in_p = false;
                        if cur_p.runs.is_empty() {
                            cur_p.runs.push(TextRun::plain(""));
                        } else {
                            cur_p.merge_adjacent_runs();
                        }
                        doc.blocks.push(Block::Paragraph(cur_p));
                        cur_p = Paragraph::new(1);
                    }
                    "tc" if !tables.is_empty() => {
                        if let Some(t) = tables.last_mut() {
                            t.in_tc = false;
                            let txt = std::mem::take(&mut t.cur_cell_text).trim().to_string();
                            t.cur_row.push(WmlCell {
                                text: txt,
                                bold: t.cur_cell_bold,
                                col_span: t.cur_cell_colspan,
                                row_span: 1,
                            });
                        }
                    }
                    "tr" if !tables.is_empty() => {
                        if let Some(t) = tables.last_mut() {
                            if !t.cur_row.is_empty() && t.rows.len() < MAX_TABLE_ROWS {
                                t.rows.push(std::mem::take(&mut t.cur_row));
                            } else {
                                t.cur_row.clear();
                            }
                        }
                    }
                    "tbl" => {
                        if let Some(t) = tables.pop() {
                            if tables.is_empty() && !t.rows.is_empty() {
                                push_html_table_block(&mut doc, t.rows);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(IoError::InvalidFormat(format!("WordML XML hatası: {}", e)));
            }
            _ => {}
        }
        buf.clear();
    }

    doc.ensure_non_empty();
    Ok(doc)
}

fn apply_wml_pstyle(val: &str, p: &mut Paragraph) {
    let low = val.trim().to_ascii_lowercase();
    p.style = match low.as_str() {
        "heading1" | "başlık1" | "baslik1" | "1" => ParagraphStyle::Heading1,
        "heading2" | "başlık2" | "baslik2" | "2" => ParagraphStyle::Heading2,
        "heading3" | "başlık3" | "baslik3" | "3" => ParagraphStyle::Heading3,
        "heading4" | "başlık4" | "baslik4" | "4" => ParagraphStyle::Heading4,
        "heading5" | "başlık5" | "baslik5" | "5" => ParagraphStyle::Heading5,
        "heading6" | "başlık6" | "baslik6" | "6" => ParagraphStyle::Heading6,
        "title" | "konubaşlığı" => ParagraphStyle::Title,
        "subtitle" | "altbaşlık" => ParagraphStyle::Subtitle,
        "quote" | "alıntı" => ParagraphStyle::Quote,
        _ => ParagraphStyle::Normal,
    };
}

fn parse_wml_align(val: &str) -> Alignment {
    match val.trim().to_ascii_lowercase().as_str() {
        "center" => Alignment::Center,
        "right" => Alignment::Right,
        "both" | "justify" => Alignment::Justify,
        _ => Alignment::Left,
    }
}

// ============================================================================
// 3. ESKİ WORD 97–2003 OLE2/CFB İKİLİ `.doc` OKUYUCU
// ============================================================================

pub fn read_ole2_doc(path: &Path) -> Result<Document, IoError> {
    let raw = read_file_bounded(path)?;
    let title = title_from_path(path);
    read_ole2_doc_bytes(&raw, &title)
}

fn rd_u16(b: &[u8], off: usize) -> Option<u16> {
    let s = b.get(off..off + 2)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

fn rd_u32(b: &[u8], off: usize) -> Option<u32> {
    let s = b.get(off..off + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

struct Ole2Container<'a> {
    data: &'a [u8],
    sector_size: usize,
    mini_sector_size: usize,
    mini_cutoff: usize,
    fat: Vec<u32>,
    mini_fat: Vec<u32>,
    mini_stream: Vec<u8>,
    entries: Vec<Ole2DirEntry>,
}

struct Ole2DirEntry {
    name: String,
    obj_type: u8,
    start_sector: u32,
    size: usize,
}

const ENDOFCHAIN: u32 = 0xFFFF_FFFE;
const FREESECT: u32 = 0xFFFF_FFFF;

impl<'a> Ole2Container<'a> {
    fn parse(data: &'a [u8]) -> Result<Self, IoError> {
        if data.len() < 512 || !data.starts_with(OLE2_MAGIC) {
            return Err(IoError::InvalidFormat(
                "Geçerli OLE2/CFB (.doc) başlığı bulunamadı.".to_string(),
            ));
        }
        let sector_shift = rd_u16(data, 30).unwrap_or(9);
        if sector_shift != 9 && sector_shift != 12 {
            return Err(IoError::InvalidFormat(format!(
                "Desteklenmeyen OLE2 sektör boyutu (2^{}).",
                sector_shift
            )));
        }
        let sector_size = 1usize << sector_shift;
        let mini_shift = rd_u16(data, 32).unwrap_or(6);
        let mini_sector_size = if (4..=sector_shift).contains(&mini_shift) {
            1usize << mini_shift
        } else {
            64
        };
        let first_dir_sec = rd_u32(data, 48).unwrap_or(ENDOFCHAIN);
        let mini_cutoff = rd_u32(data, 56).unwrap_or(4096) as usize;
        let first_minifat_sec = rd_u32(data, 60).unwrap_or(ENDOFCHAIN);
        let num_minifat_secs = rd_u32(data, 64).unwrap_or(0).min(1024) as usize;
        let first_difat_sec = rd_u32(data, 68).unwrap_or(ENDOFCHAIN);
        let num_difat_secs = rd_u32(data, 72).unwrap_or(0).min(1024) as usize;

        let max_sectors = data.len().saturating_sub(512) / sector_size + 1;
        let sector_slice = |sec: u32| -> Option<&'a [u8]> {
            let off = 512usize.checked_add((sec as usize).checked_mul(sector_size)?)?;
            data.get(off..off + sector_size)
        };

        // 1. DIFAT -> FAT sektör listesi (tekrarsız ve dosya boyutuna göre sıkı sınırlı: OOM koruması)
        let max_fat_sectors = max_sectors.min(4096);
        let mut fat_sectors: Vec<u32> = Vec::new();
        let mut seen_fat_sectors = HashSet::new();
        for idx in 0..109 {
            if fat_sectors.len() >= max_fat_sectors {
                break;
            }
            let s = rd_u32(data, 76 + idx * 4).unwrap_or(FREESECT);
            if s < 0xFFFF_FFFC && (s as usize) < max_sectors && seen_fat_sectors.insert(s) {
                fat_sectors.push(s);
            }
        }
        let mut cur_difat = first_difat_sec;
        let mut seen_difat = HashSet::new();
        for _ in 0..num_difat_secs {
            if cur_difat >= 0xFFFF_FFFC
                || fat_sectors.len() >= max_fat_sectors
                || !seen_difat.insert(cur_difat)
            {
                break;
            }
            let Some(sec_bytes) = sector_slice(cur_difat) else {
                break;
            };
            let per_sec = sector_size / 4;
            for idx in 0..per_sec.saturating_sub(1) {
                if fat_sectors.len() >= max_fat_sectors {
                    break;
                }
                let s = rd_u32(sec_bytes, idx * 4).unwrap_or(FREESECT);
                if s < 0xFFFF_FFFC && (s as usize) < max_sectors && seen_fat_sectors.insert(s) {
                    fat_sectors.push(s);
                }
            }
            cur_difat = rd_u32(sec_bytes, (per_sec - 1) * 4).unwrap_or(ENDOFCHAIN);
        }

        // 2. FAT tablosunu oluştur
        let entries_per_fat = sector_size / 4;
        let fat_cap = fat_sectors
            .len()
            .saturating_mul(entries_per_fat)
            .min(max_sectors.saturating_add(entries_per_fat));
        let mut fat: Vec<u32> = Vec::with_capacity(fat_cap);
        for &fs in &fat_sectors {
            if let Some(sec_bytes) = sector_slice(fs) {
                for off in (0..sector_size).step_by(4) {
                    fat.push(rd_u32(sec_bytes, off).unwrap_or(FREESECT));
                }
            }
        }

        let read_fat_chain = |start: u32, limit: usize| -> Vec<u8> {
            let mut out = Vec::new();
            let mut sec = start;
            let mut seen = HashSet::new();
            let max_steps = fat.len().min(65536).max(1);
            for _ in 0..max_steps {
                if sec >= 0xFFFF_FFFC || !seen.insert(sec) {
                    break;
                }
                let Some(slice) = sector_slice(sec) else {
                    break;
                };
                out.extend_from_slice(slice);
                if out.len() >= limit {
                    out.truncate(limit);
                    break;
                }
                sec = fat.get(sec as usize).copied().unwrap_or(ENDOFCHAIN);
            }
            out
        };

        // 3. Dizin girişlerini oku (128 baytlık kayıtlar)
        let dir_bytes = read_fat_chain(first_dir_sec, 8 * 1024 * 1024);
        let mut entries = Vec::new();
        for chunk in dir_bytes.chunks_exact(128) {
            let obj_type = chunk[66];
            if obj_type == 0 {
                continue;
            }
            let name_bytes_len = (rd_u16(chunk, 64).unwrap_or(0) as usize).min(64);
            let mut u16s = Vec::with_capacity(name_bytes_len / 2);
            for j in (0..name_bytes_len.saturating_sub(1)).step_by(2) {
                let code = u16::from_le_bytes([chunk[j], chunk[j + 1]]);
                if code == 0 {
                    break;
                }
                u16s.push(code);
            }
            let name = String::from_utf16_lossy(&u16s);
            let start_sector = rd_u32(chunk, 116).unwrap_or(ENDOFCHAIN);
            let size = (rd_u32(chunk, 120).unwrap_or(0) as usize)
                .min(MAX_COMPAT_FILE_BYTES as usize);
            entries.push(Ole2DirEntry {
                name,
                obj_type,
                start_sector,
                size,
            });
        }

        // 4. MiniFAT ve MiniStream (Root Entry, obj_type == 5)
        let mut mini_fat = Vec::new();
        if first_minifat_sec < 0xFFFF_FFFC && num_minifat_secs > 0 {
            let mf_bytes = read_fat_chain(first_minifat_sec, num_minifat_secs * sector_size);
            for off in (0..mf_bytes.len().saturating_sub(3)).step_by(4) {
                mini_fat.push(rd_u32(&mf_bytes, off).unwrap_or(FREESECT));
            }
        }
        let mini_stream = entries
            .iter()
            .find(|e| e.obj_type == 5)
            .map(|root| read_fat_chain(root.start_sector, root.size.min(16 * 1024 * 1024)))
            .unwrap_or_default();

        Ok(Self {
            data,
            sector_size,
            mini_sector_size,
            mini_cutoff,
            fat,
            mini_fat,
            mini_stream,
            entries,
        })
    }

    fn read_stream(&self, wanted_name: &str) -> Option<Vec<u8>> {
        let entry = self
            .entries
            .iter()
            .find(|e| e.obj_type == 2 && e.name.eq_ignore_ascii_case(wanted_name))?;
        if entry.size == 0 {
            return Some(Vec::new());
        }
        if entry.size < self.mini_cutoff && !self.mini_stream.is_empty() {
            let mut out = Vec::with_capacity(entry.size.min(self.mini_stream.len()));
            let mut sec = entry.start_sector;
            let mut seen = HashSet::new();
            let max_steps = self.mini_fat.len().min(65536).max(1);
            for _ in 0..max_steps {
                if sec >= 0xFFFF_FFFC || !seen.insert(sec) {
                    break;
                }
                let off = (sec as usize).checked_mul(self.mini_sector_size)?;
                let end = (off + self.mini_sector_size).min(self.mini_stream.len());
                if off >= end {
                    break;
                }
                out.extend_from_slice(&self.mini_stream[off..end]);
                if out.len() >= entry.size {
                    out.truncate(entry.size);
                    break;
                }
                sec = self.mini_fat.get(sec as usize).copied().unwrap_or(ENDOFCHAIN);
            }
            return Some(out);
        }
        let mut out = Vec::with_capacity(entry.size.min(self.data.len()));
        let mut sec = entry.start_sector;
        let mut seen = HashSet::new();
        let max_steps = self.fat.len().min(65536).max(1);
        for _ in 0..max_steps {
            if sec >= 0xFFFF_FFFC || !seen.insert(sec) {
                break;
            }
            let off = 512usize.checked_add((sec as usize).checked_mul(self.sector_size)?)?;
            let slice = self.data.get(off..off + self.sector_size)?;
            out.extend_from_slice(slice);
            if out.len() >= entry.size {
                out.truncate(entry.size);
                break;
            }
            sec = self.fat.get(sec as usize).copied().unwrap_or(ENDOFCHAIN);
        }
        Some(out)
    }
}

pub fn read_ole2_doc_bytes(raw: &[u8], default_title: &str) -> Result<Document, IoError> {
    let ole = Ole2Container::parse(raw)?;
    let word_doc = ole.read_stream("WordDocument").ok_or_else(|| {
        IoError::InvalidFormat("OLE2 konteyneri içinde 'WordDocument' akışı bulunamadı.".to_string())
    })?;
    if word_doc.len() < 32 {
        return Err(IoError::InvalidFormat(
            "WordDocument akışı geçerli bir FIB başlığı için çok kısa.".to_string(),
        ));
    }

    let w_ident = rd_u16(&word_doc, 0).unwrap_or(0);
    if w_ident != 0xA5EC && w_ident != 0xA5DC && w_ident != 0xA5DB {
        return Err(IoError::InvalidFormat(format!(
            "Desteklenmeyen Word ikili imzası: 0x{:04X}",
            w_ident
        )));
    }
    let lid = rd_u16(&word_doc, 6).unwrap_or(0x041F);
    let flags = rd_u16(&word_doc, 10).unwrap_or(0);
    let is_encrypted = (flags & 0x0100) != 0;
    if is_encrypted {
        return Err(IoError::InvalidFormat(
            "Parola korumalı eski .doc dosyası doğrudan açılamaz; lütfen şifresiz kaydedin veya .docx/.awdoc kullanın.".to_string(),
        ));
    }
    let use_1table = (flags & 0x0200) != 0;
    let ccp_text = rd_u32(&word_doc, 0x004C).unwrap_or(0) as usize;
    let fc_clx = rd_u32(&word_doc, 0x01A2).unwrap_or(0) as usize;
    let lcb_clx = rd_u32(&word_doc, 0x01A6).unwrap_or(0) as usize;

    let cp8_encoding = if lid == 0x041F || lid == 0 {
        WINDOWS_1254
    } else {
        WINDOWS_1252
    };

    let mut extracted = String::new();
    let table_name = if use_1table { "1Table" } else { "0Table" };
    if lcb_clx > 0 {
        if let Some(table_stm) = ole
            .read_stream(table_name)
            .or_else(|| ole.read_stream(if use_1table { "0Table" } else { "1Table" }))
        {
            if let Some(clx) = table_stm.get(fc_clx..fc_clx.saturating_add(lcb_clx)) {
                extracted = extract_word_clx_text(&word_doc, clx, ccp_text, cp8_encoding);
            }
        }
    }

    // Yedek (Word 6/7 veya eksik Clx): fcMin..fcMac ham metin bölgesi
    if extracted.is_empty() {
        let fc_min = rd_u32(&word_doc, 0x0018).unwrap_or(0) as usize;
        let fc_mac = rd_u32(&word_doc, 0x001C).unwrap_or(0) as usize;
        if fc_mac > fc_min && fc_mac <= word_doc.len() {
            let slice = &word_doc[fc_min..fc_mac.min(fc_min + 8 * 1024 * 1024)];
            extracted = cp8_encoding.decode(slice).0.into_owned();
        }
    }

    let mut doc = Document::new_blank(default_title, "Calibri", 11.0);
    doc.blocks.clear();
    populate_doc_from_word_stream(&mut doc, &extracted);
    doc.ensure_non_empty();
    Ok(doc)
}

fn extract_word_clx_text(
    word_doc: &[u8],
    clx: &[u8],
    ccp_text: usize,
    cp8_enc: &'static encoding_rs::Encoding,
) -> String {
    let mut pos = 0usize;
    let mut pcdt_slice: Option<&[u8]> = None;
    while pos < clx.len() {
        match clx[pos] {
            0x01 => {
                // Grpprl: 1 bayt tip + 2 bayt cbGrpprl + veri
                let Some(cb) = rd_u16(clx, pos + 1) else {
                    break;
                };
                let next = pos.saturating_add(3).saturating_add(cb as usize);
                if next <= pos || next > clx.len() {
                    break;
                }
                pos = next;
            }
            0x02 => {
                let Some(lcb) = rd_u32(clx, pos + 1) else {
                    break;
                };
                let start = pos + 5;
                let end = start.saturating_add(lcb as usize).min(clx.len());
                if end > start {
                    pcdt_slice = Some(&clx[start..end]);
                }
                break;
            }
            _ => break,
        }
    }

    let Some(plc) = pcdt_slice else {
        return String::new();
    };
    if plc.len() < 16 {
        return String::new();
    }
    let n = (plc.len() - 4) / 12;
    let pcd_base = (n + 1) * 4;
    let max_chars = if ccp_text > 0 {
        ccp_text.min(16 * 1024 * 1024)
    } else {
        16 * 1024 * 1024
    };
    let mut out = String::new();
    let mut emitted_chars = 0usize;

    for i in 0..n {
        let Some(cp0) = rd_u32(plc, i * 4) else {
            break;
        };
        let Some(cp1) = rd_u32(plc, (i + 1) * 4) else {
            break;
        };
        if cp1 <= cp0 {
            continue;
        }
        let cp0_u = cp0 as usize;
        if ccp_text > 0 && cp0_u >= max_chars {
            break;
        }
        let eff_cp1 = if ccp_text > 0 {
            (cp1 as usize).min(max_chars)
        } else {
            cp1 as usize
        };
        let char_count = eff_cp1.saturating_sub(cp0_u);
        if char_count == 0 || emitted_chars.saturating_add(char_count) > 16 * 1024 * 1024 {
            break;
        }
        let pcd_off = pcd_base + i * 8;
        let Some(fc_raw) = rd_u32(plc, pcd_off + 2) else {
            break;
        };
        let compressed = (fc_raw & 0x4000_0000) != 0;
        let fc = (fc_raw & 0x3FFF_FFFF) as usize;
        if compressed {
            let byte_off = fc / 2;
            let byte_end = byte_off.saturating_add(char_count);
            if let Some(slice) = word_doc.get(byte_off..byte_end) {
                out.push_str(&cp8_enc.decode(slice).0);
                emitted_chars += char_count;
            }
        } else {
            let byte_off = fc;
            let byte_end = byte_off.saturating_add(char_count.saturating_mul(2));
            if let Some(slice) = word_doc.get(byte_off..byte_end) {
                out.push_str(&UTF_16LE.decode(slice).0);
                emitted_chars += char_count;
            }
        }
    }
    out
}

fn populate_doc_from_word_stream(doc: &mut Document, raw_text: &str) {
    // 1. Word alan kodlarını (`\x13 ... \x14 görünür metin \x15`) temizle
    let mut cleaned = String::with_capacity(raw_text.len());
    let mut field_depth = 0usize;
    let mut in_field_result: Vec<bool> = Vec::new();
    for ch in raw_text.chars() {
        match ch {
            '\u{0013}' => {
                field_depth += 1;
                in_field_result.push(false);
            }
            '\u{0014}' => {
                if let Some(last) = in_field_result.last_mut() {
                    *last = true;
                }
            }
            '\u{0015}' => {
                if field_depth > 0 {
                    field_depth -= 1;
                    in_field_result.pop();
                }
            }
            '\u{0001}' | '\u{0002}' | '\u{0005}' | '\u{0008}' => {
                // Gömülü nesne/dipnot/yorum çapası özel kontrol karakterleri
            }
            _ => {
                let visible = in_field_result.iter().all(|&r| r);
                if visible {
                    cleaned.push(ch);
                }
            }
        }
    }

    // 2. Paragrafları (`\r`), tablo hücrelerini (`\x07`) ve sayfa sonlarını (`\x0c`) dönüştür
    struct DocCell(String);
    impl HtmlCellLike for DocCell {
        fn text(&self) -> &str {
            &self.0
        }
        fn bold(&self) -> bool {
            false
        }
        fn col_span(&self) -> usize {
            1
        }
        fn row_span(&self) -> usize {
            1
        }
    }

    let mut cur_line = String::new();
    let mut cur_tbl_rows: Vec<Vec<DocCell>> = Vec::new();
    let mut cur_tbl_row: Vec<DocCell> = Vec::new();

    let flush_table = |doc: &mut Document,
                       rows: &mut Vec<Vec<DocCell>>,
                       row: &mut Vec<DocCell>| {
        if !row.is_empty() && rows.len() < MAX_TABLE_ROWS {
            rows.push(std::mem::take(row));
        }
        if !rows.is_empty() {
            push_html_table_block(doc, std::mem::take(rows));
        }
    };

    for ch in cleaned.chars() {
        match ch {
            '\u{0007}' => {
                // Tablo hücresi veya satır sonu (boş hücre + \x07 = satır bitişi)
                if cur_line.is_empty() && !cur_tbl_row.is_empty() {
                    if cur_tbl_rows.len() < MAX_TABLE_ROWS {
                        cur_tbl_rows.push(std::mem::take(&mut cur_tbl_row));
                    } else {
                        cur_tbl_row.clear();
                    }
                } else if cur_tbl_row.len() < MAX_TABLE_COLS {
                    cur_tbl_row.push(DocCell(std::mem::take(&mut cur_line).trim().to_string()));
                } else {
                    cur_line.clear();
                }
            }
            '\u{000C}' => {
                flush_table(doc, &mut cur_tbl_rows, &mut cur_tbl_row);
                if !cur_line.is_empty() {
                    doc.push_paragraph(std::mem::take(&mut cur_line), ParagraphStyle::Normal);
                }
                doc.blocks.push(Block::PageBreak);
            }
            '\r' => {
                flush_table(doc, &mut cur_tbl_rows, &mut cur_tbl_row);
                doc.push_paragraph(std::mem::take(&mut cur_line), ParagraphStyle::Normal);
            }
            '\u{000B}' => {
                cur_line.push('\n');
            }
            '\n' => {
                // `\r\n` dizilerindeki ikinci karakteri yut, tekil `\n` paragraf böl
            }
            '\t' => cur_line.push('\t'),
            c if c >= ' ' => cur_line.push(c),
            _ => {}
        }
    }
    flush_table(doc, &mut cur_tbl_rows, &mut cur_tbl_row);
    if !cur_line.trim().is_empty() {
        doc.push_paragraph(cur_line, ParagraphStyle::Normal);
    }
}

// ============================================================================
// 4. UYAP DOKÜMAN EDİTÖRÜ `.udf` OKUYUCU (ZIP + `content.xml`)
// ============================================================================

pub fn read_udf(path: &Path) -> Result<Document, IoError> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;
    let mut total_decompressed = 0u64;
    let entry = archive.by_name("content.xml").map_err(|_| {
        IoError::InvalidFormat("UYAP .udf arşivi içinde content.xml bulunamadı.".to_string())
    })?;
    let xml_bytes = read_zip_entry_limited(
        entry,
        "content.xml",
        &mut total_decompressed,
        MAX_ZIP_ENTRY_BYTES,
        MAX_ZIP_TOTAL_BYTES,
    )?;
    let title = title_from_path(path);
    parse_udf_content_xml(&xml_bytes, &title)
}

pub fn parse_udf_content_xml(xml_bytes: &[u8], default_title: &str) -> Result<Document, IoError> {
    let xml = decode_html_bytes(xml_bytes);
    let mut doc = Document::new_blank(default_title, "Calibri", 11.0);
    doc.blocks.clear();

    let mut reader = Reader::from_str(&xml);
    reader.config_mut().trim_text(false);
    let mut buf = Vec::new();

    // 1. Önce üst düzey `<content>` CDATA metnini ve `<elements>` yapısını sırayla topla
    let mut content_text = String::new();
    let mut in_root_content = false;
    let mut in_elements = false;

    let mut cur_para: Option<Paragraph> = None;
    struct UdfCell {
        text: String,
    }
    impl HtmlCellLike for UdfCell {
        fn text(&self) -> &str {
            &self.text
        }
        fn bold(&self) -> bool {
            false
        }
        fn col_span(&self) -> usize {
            1
        }
        fn row_span(&self) -> usize {
            1
        }
    }
    struct UdfTable {
        rows: Vec<Vec<UdfCell>>,
        cur_row: Vec<UdfCell>,
        in_cell: bool,
        cur_cell_text: String,
    }
    let mut tables: Vec<UdfTable> = Vec::new();
    let mut content_chars: Vec<char> = Vec::new();

    let get_attr = |e: &BytesStart<'_>, wanted: &str| -> Option<String> {
        for attr in e.attributes().flatten() {
            let k = std::str::from_utf8(attr.key.as_ref()).unwrap_or("");
            if k.eq_ignore_ascii_case(wanted) {
                if let Ok(v) = attr.unescape_value() {
                    return Some(v.into_owned());
                }
            }
        }
        None
    };

    let apply_udf_span = |e: &BytesStart<'_>,
                          content_chars: &[char],
                          cur_para: &mut Option<Paragraph>,
                          tables: &mut [UdfTable]| {
        let Some(off) = get_attr(e, "startOffset").and_then(|v| v.parse::<usize>().ok()) else {
            return;
        };
        let Some(len) = get_attr(e, "length").and_then(|v| v.parse::<usize>().ok()) else {
            return;
        };
        if off >= content_chars.len() || len == 0 {
            return;
        }
        let end = off.saturating_add(len).min(content_chars.len());
        let mut slice: String = content_chars[off..end].iter().collect();
        // UYAP her paragrafın sonunda tek `\n` saklar; son `\n` karakterini paragraf ayırıcısı olarak temizle
        if slice.ends_with('\n') {
            slice.pop();
        }
        if let Some(t) = tables.last_mut() {
            if t.in_cell {
                if !slice.is_empty() {
                    if !t.cur_cell_text.is_empty() {
                        t.cur_cell_text.push('\n');
                    }
                    t.cur_cell_text.push_str(&slice);
                }
                return;
            }
        }
        let Some(ref mut p) = cur_para else {
            return;
        };
        if slice.is_empty() {
            return;
        }
        let mut st = TextStyle::with_defaults("Calibri", 11.0);
        if get_attr(e, "bold").map(|v| v.eq_ignore_ascii_case("true")).unwrap_or(false) {
            st.bold = true;
        }
        if get_attr(e, "italic").map(|v| v.eq_ignore_ascii_case("true")).unwrap_or(false) {
            st.italic = true;
        }
        if get_attr(e, "underline").map(|v| v.eq_ignore_ascii_case("true")).unwrap_or(false) {
            st.underline = true;
        }
        if let Some(sz) = get_attr(e, "size").and_then(|v| v.parse::<f32>().ok()) {
            st.font_size = sz.clamp(7.0, 72.0);
        }
        if let Some(fam) = get_attr(e, "family") {
            let f = fam.trim();
            if !f.is_empty() {
                st.font_family = f.to_string();
            }
        }
        if let Some(fg) = get_attr(e, "foreground").and_then(|v| v.parse::<i32>().ok()) {
            let r = ((fg >> 16) & 0xFF) as u8;
            let g = ((fg >> 8) & 0xFF) as u8;
            let b = (fg & 0xFF) as u8;
            st.color = Some(ColorRgb::new(r, g, b));
        }
        p.runs.push(TextRun::new(slice, st));
    };

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let qn = e.name();
                let tag = std::str::from_utf8(qn.as_ref()).unwrap_or("");
                if !in_elements {
                    if tag.eq_ignore_ascii_case("content") {
                        in_root_content = true;
                    } else if tag.eq_ignore_ascii_case("elements") {
                        in_elements = true;
                        content_chars = content_text.chars().collect();
                    }
                } else {
                    match tag.to_ascii_lowercase().as_str() {
                        "table" => {
                            tables.push(UdfTable {
                                rows: Vec::new(),
                                cur_row: Vec::new(),
                                in_cell: false,
                                cur_cell_text: String::new(),
                            });
                        }
                        "row" if !tables.is_empty() => {
                            if let Some(t) = tables.last_mut() {
                                t.cur_row.clear();
                            }
                        }
                        "cell" if !tables.is_empty() => {
                            if let Some(t) = tables.last_mut() {
                                t.in_cell = true;
                                t.cur_cell_text.clear();
                            }
                        }
                        "paragraph" if tables.last().map(|t| !t.in_cell).unwrap_or(true) => {
                            let pid = doc.alloc_id();
                            let mut p = Paragraph::new(pid);
                            p.runs.clear();
                            p.alignment = match get_attr(&e, "Alignment").as_deref() {
                                Some("1") => Alignment::Center,
                                Some("2") => Alignment::Right,
                                Some("3") => Alignment::Justify,
                                _ => Alignment::Left,
                            };
                            cur_para = Some(p);
                        }
                        "content" | "field" => {
                            apply_udf_span(&e, &content_chars, &mut cur_para, &mut tables);
                        }
                        _ => {}
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                if in_elements {
                    let qn = e.name();
                    let tag = std::str::from_utf8(qn.as_ref()).unwrap_or("");
                    if tag.eq_ignore_ascii_case("content") || tag.eq_ignore_ascii_case("field") {
                        apply_udf_span(&e, &content_chars, &mut cur_para, &mut tables);
                    } else if tag.eq_ignore_ascii_case("page-break") {
                        doc.blocks.push(Block::PageBreak);
                    }
                }
            }
            Ok(Event::Text(t)) => {
                if in_root_content {
                    if let Ok(decoded) = t.unescape() {
                        content_text.push_str(&decoded);
                    }
                }
            }
            Ok(Event::CData(c)) => {
                if in_root_content {
                    content_text.push_str(&String::from_utf8_lossy(c.as_ref()));
                }
            }
            Ok(Event::End(e)) => {
                let qn = e.name();
                let tag = std::str::from_utf8(qn.as_ref()).unwrap_or("");
                if !in_elements {
                    if tag.eq_ignore_ascii_case("content") {
                        in_root_content = false;
                    }
                } else {
                    match tag.to_ascii_lowercase().as_str() {
                        "elements" => in_elements = false,
                        "paragraph" if tables.last().map(|t| !t.in_cell).unwrap_or(true) => {
                            if let Some(mut p) = cur_para.take() {
                                if p.runs.is_empty() {
                                    p.runs.push(TextRun::plain(""));
                                } else {
                                    p.merge_adjacent_runs();
                                }
                                doc.blocks.push(Block::Paragraph(p));
                            }
                        }
                        "cell" if !tables.is_empty() => {
                            if let Some(t) = tables.last_mut() {
                                t.in_cell = false;
                                let txt = std::mem::take(&mut t.cur_cell_text).trim().to_string();
                                t.cur_row.push(UdfCell { text: txt });
                            }
                        }
                        "row" if !tables.is_empty() => {
                            if let Some(t) = tables.last_mut() {
                                if !t.cur_row.is_empty() && t.rows.len() < MAX_TABLE_ROWS {
                                    t.rows.push(std::mem::take(&mut t.cur_row));
                                } else {
                                    t.cur_row.clear();
                                }
                            }
                        }
                        "table" => {
                            if let Some(t) = tables.pop() {
                                if tables.is_empty() && !t.rows.is_empty() {
                                    push_html_table_block(&mut doc, t.rows);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(IoError::InvalidFormat(format!("UYAP .udf XML hatası: {}", e)));
            }
            _ => {}
        }
        buf.clear();
    }

    // Yedek: `<elements>` boşsa ham `<content>` metnini paragraflara böl
    if doc.blocks.is_empty() && !content_text.trim().is_empty() {
        for line in content_text.replace("\r\n", "\n").split('\n') {
            doc.push_paragraph(line, ParagraphStyle::Normal);
        }
    }

    doc.ensure_non_empty();
    Ok(doc)
}
