//! Saf Native Rust OASIS OpenDocument Text (`.odt`) okuyucu ve yazıcı —
//! LibreOffice Writer ve OpenDocument 1.2 standardıyla uyumlu, sıfır dış bağımlılık.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Cursor, Write};
use std::path::Path;
use std::sync::Arc;

use anvilwrite_core::{
    Alignment, Block, ColorRgb, Document, Footnote, ImageBlock, ImageBorderStyle,
    ImagePositionMode, Paragraph, ParagraphStyle, TableBlock, TableCell, TextRun, TextStyle,
    PT_PER_MM,
};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::{
    atomic_fs, read_zip_entry_limited, IoError, MAX_ZIP_ENTRY_BYTES, MAX_ZIP_TOTAL_BYTES,
};

const ODT_MIMETYPE: &str = "application/vnd.oasis.opendocument.text";

fn xml_escape(input: &str) -> String {
    let mut s = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '"' => s.push_str("&quot;"),
            c if c == '\t' || c == '\n' || c == '\r' || c >= ' ' => s.push(c),
            _ => {}
        }
    }
    s
}

/// Metni ODT XML içerik etiketlerine (`<text:line-break/>`, `<text:tab/>`) dönüştürerek yazar.
fn push_odt_inline_text(out: &mut String, input: &str) {
    let mut lines = input.split('\n').peekable();
    while let Some(line) = lines.next() {
        let mut tabs = line.split('\t').peekable();
        while let Some(seg) = tabs.next() {
            if !seg.is_empty() {
                out.push_str(&xml_escape(seg));
            }
            if tabs.peek().is_some() {
                out.push_str("<text:tab/>");
            }
        }
        if lines.peek().is_some() {
            out.push_str("<text:line-break/>");
        }
    }
}

fn push_odt_footnote(out: &mut String, fn_num: usize, note_text: &str) {
    out.push_str(&format!(
        "<text:note text:id=\"ftn{n}\" text:note-class=\"footnote\"><text:note-citation>{n}</text:note-citation><text:note-body>",
        n = fn_num
    ));
    for line in note_text.split('\n') {
        out.push_str("<text:p>");
        push_odt_inline_text(out, line);
        out.push_str("</text:p>");
    }
    out.push_str("</text:note-body></text:note>");
}

fn odt_text_style_name(
    st: &TextStyle,
    style_map: &mut HashMap<String, String>,
    style_defs: &mut String,
) -> Option<String> {
    let mut props = String::new();
    if st.bold {
        props.push_str(" fo:font-weight=\"bold\"");
    }
    if st.italic {
        props.push_str(" fo:font-style=\"italic\"");
    }
    if st.underline {
        props.push_str(" style:text-underline-style=\"solid\" style:text-underline-width=\"auto\"");
    }
    if st.strikethrough {
        props.push_str(" style:text-line-through-style=\"solid\"");
    }
    if let Some(c) = st.color {
        props.push_str(&format!(" fo:color=\"#{:02x}{:02x}{:02x}\"", c.r, c.g, c.b));
    }
    if let Some(hl) = st.highlight {
        props.push_str(&format!(
            " fo:background-color=\"#{:02x}{:02x}{:02x}\"",
            hl.r, hl.g, hl.b
        ));
    }
    if st.superscript {
        props.push_str(" style:text-position=\"super 65%\"");
    } else if st.subscript {
        props.push_str(" style:text-position=\"sub 65%\"");
    }
    if props.is_empty() {
        return None;
    }
    if let Some(existing) = style_map.get(&props) {
        return Some(existing.clone());
    }
    let name = format!("AwT{}", style_map.len() + 1);
    style_defs.push_str(&format!(
        "<style:style style:name=\"{}\" style:family=\"text\"><style:text-properties{}/></style:style>\n",
        name, props
    ));
    style_map.insert(props, name.clone());
    Some(name)
}

fn push_odt_styled_chunk(
    out: &mut String,
    chunk: &str,
    st: &TextStyle,
    style_map: &mut HashMap<String, String>,
    style_defs: &mut String,
) {
    if chunk.is_empty() {
        return;
    }
    let safe_href = st.hyperlink.as_deref().and_then(|u| {
        let trimmed = u.trim();
        let low = trimmed.to_ascii_lowercase();
        if low.starts_with("http://") || low.starts_with("https://") || low.starts_with("mailto:") {
            Some(trimmed)
        } else {
            None
        }
    });
    if let Some(href) = safe_href {
        out.push_str(&format!(
            "<text:a xlink:type=\"simple\" xlink:href=\"{}\">",
            xml_escape(href)
        ));
    }
    let span_name = odt_text_style_name(st, style_map, style_defs);
    if let Some(ref sname) = span_name {
        out.push_str(&format!("<text:span text:style-name=\"{}\">", sname));
    }
    push_odt_inline_text(out, chunk);
    if span_name.is_some() {
        out.push_str("</text:span>");
    }
    if safe_href.is_some() {
        out.push_str("</text:a>");
    }
}

fn push_odt_runs_with_footnotes(
    out: &mut String,
    runs: &[TextRun],
    para_fns: &[(usize, &Footnote)],
    emitted_fn_nums: &mut Vec<usize>,
    style_map: &mut HashMap<String, String>,
    style_defs: &mut String,
) {
    for run in runs {
        let mut rem = run.text.as_str();
        if para_fns.is_empty() {
            push_odt_styled_chunk(out, rem, &run.style, style_map, style_defs);
            continue;
        }
        while !rem.is_empty() {
            let mut best: Option<(usize, usize, usize, &Footnote)> = None;
            for &(fn_num, f) in para_fns {
                if emitted_fn_nums.contains(&fn_num) {
                    continue;
                }
                let marker = format!("[{}]", fn_num);
                if let Some(pos) = rem.find(&marker) {
                    if best.map(|(bp, _, _, _)| pos < bp).unwrap_or(true) {
                        best = Some((pos, fn_num, marker.len(), f));
                    }
                }
            }
            if let Some((pos, fn_num, mlen, f)) = best {
                if pos > 0 {
                    push_odt_styled_chunk(out, &rem[..pos], &run.style, style_map, style_defs);
                }
                emitted_fn_nums.push(fn_num);
                push_odt_footnote(out, fn_num, &f.text);
                rem = &rem[pos + mlen..];
            } else {
                push_odt_styled_chunk(out, rem, &run.style, style_map, style_defs);
                break;
            }
        }
    }
    for &(fn_num, f) in para_fns {
        if !emitted_fn_nums.contains(&fn_num) {
            emitted_fn_nums.push(fn_num);
            push_odt_footnote(out, fn_num, &f.text);
        }
    }
}

fn sniff_odt_image_type(bytes: &[u8]) -> (&'static str, &'static str) {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        ("png", "image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        ("jpg", "image/jpeg")
    } else if bytes.starts_with(b"GIF8") {
        ("gif", "image/gif")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        ("webp", "image/webp")
    } else if bytes.starts_with(b"BM") {
        ("bmp", "image/bmp")
    } else {
        ("png", "image/png")
    }
}

/// Belgeyi standart OpenDocument Text (`.odt`) paketi olarak kaydeder.
pub fn write_odt(doc: &Document, path: &Path) -> Result<(), IoError> {
    let mut body = String::new();
    let mut emitted_fn_nums: Vec<usize> = Vec::new();
    let mut text_style_map: HashMap<String, String> = HashMap::new();
    let mut text_style_defs = String::new();
    let mut pictures: Vec<(String, String, Vec<u8>)> = Vec::new();
    for block in &doc.blocks {
        match block {
            Block::Paragraph(p) => {
                let para_fns: Vec<(usize, &Footnote)> = doc
                    .footnotes
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.paragraph_id == p.id)
                    .map(|(i, f)| (i + 1, f))
                    .collect();
                let heading_lvl = match p.style {
                    ParagraphStyle::Title | ParagraphStyle::Heading1 => Some(1),
                    ParagraphStyle::Subtitle | ParagraphStyle::Heading2 => Some(2),
                    ParagraphStyle::Heading3 => Some(3),
                    ParagraphStyle::Heading4 => Some(4),
                    ParagraphStyle::Heading5 => Some(5),
                    ParagraphStyle::Heading6 => Some(6),
                    _ => None,
                };
                if let Some(lvl) = heading_lvl {
                    body.push_str(&format!("<text:h text:outline-level=\"{}\">", lvl));
                    push_odt_runs_with_footnotes(
                        &mut body,
                        &p.runs,
                        &para_fns,
                        &mut emitted_fn_nums,
                        &mut text_style_map,
                        &mut text_style_defs,
                    );
                    body.push_str("</text:h>\n");
                } else {
                    body.push_str("<text:p>");
                    push_odt_runs_with_footnotes(
                        &mut body,
                        &p.runs,
                        &para_fns,
                        &mut emitted_fn_nums,
                        &mut text_style_map,
                        &mut text_style_defs,
                    );
                    body.push_str("</text:p>\n");
                }
            }
            Block::Table(tbl) => {
                body.push_str("<table:table>\n");
                let ncols = tbl.rows.iter().map(Vec::len).max().unwrap_or(1);
                body.push_str(&format!(
                    "<table:table-column table:number-columns-repeated=\"{}\"/>\n",
                    ncols
                ));
                for row in &tbl.rows {
                    body.push_str("<table:table-row>\n");
                    for cell in row {
                        if cell.merged_hidden {
                            body.push_str("<table:covered-table-cell/>\n");
                            continue;
                        }
                        body.push_str("<table:table-cell office:value-type=\"string\"");
                        if cell.col_span > 1 {
                            body.push_str(&format!(
                                " table:number-columns-spanned=\"{}\"",
                                cell.col_span
                            ));
                        }
                        if cell.row_span > 1 {
                            body.push_str(&format!(
                                " table:number-rows-spanned=\"{}\"",
                                cell.row_span
                            ));
                        }
                        body.push('>');
                        for line in cell.text.split('\n') {
                            body.push_str("<text:p>");
                            push_odt_inline_text(&mut body, line);
                            body.push_str("</text:p>");
                        }
                        body.push_str("</table:table-cell>\n");
                    }
                    body.push_str("</table:table-row>\n");
                }
                body.push_str("</table:table>\n");
            }
            Block::Callout(c) => {
                body.push_str("<text:p>");
                push_odt_inline_text(&mut body, &format!("{}: {}", c.title, c.body));
                body.push_str("</text:p>\n");
            }
            Block::Equation(eq) => {
                body.push_str("<text:p>");
                push_odt_inline_text(&mut body, &eq.latex);
                body.push_str("</text:p>\n");
            }
            Block::Shape(sh) => {
                if sh.kind == anvilwrite_core::ShapeKind::ProcessSteps3 {
                    let steps = sh.process_steps();
                    body.push_str(&format!("<text:p>{}</text:p>\n", xml_escape(&sh.title)));
                    body.push_str("<table:table>\n<table:table-column table:number-columns-repeated=\"3\"/>\n<table:table-row>\n");
                    for st in &steps {
                        body.push_str(&format!(
                            "<table:table-cell office:value-type=\"string\"><text:p>{}</text:p></table:table-cell>\n",
                            xml_escape(st)
                        ));
                    }
                    body.push_str("</table:table-row>\n</table:table>\n");
                } else {
                    let line = if sh.subtitle.trim().is_empty() {
                        format!("[{}] {}", sh.kind.label_tr(), sh.title.trim())
                    } else {
                        format!(
                            "[{}] {} — {}",
                            sh.kind.label_tr(),
                            sh.title.trim(),
                            sh.subtitle.trim()
                        )
                    };
                    body.push_str(&format!(
                        "<table:table>\n<table:table-column/>\n<table:table-row><table:table-cell office:value-type=\"string\"><text:p>{}</text:p></table:table-cell></table:table-row>\n</table:table>\n",
                        xml_escape(&line)
                    ));
                }
            }
            Block::HorizontalRule => {
                body.push_str("<text:p>──────────</text:p>\n");
            }
            Block::PageBreak => {
                body.push_str("<text:p text:style-name=\"AwPageBreak\"/>\n");
            }
            Block::Image(im) => {
                if !im.bytes.is_empty() {
                    let (ext, mime) = sniff_odt_image_type(&im.bytes);
                    let pic_idx = pictures.len() + 1;
                    let rel_path = format!("Pictures/img{}.{}", pic_idx, ext);
                    let w_mm = (im.width_pt.max(24.0) / PT_PER_MM).clamp(10.0, 180.0);
                    let h_mm = (im.height_pt.max(24.0) / PT_PER_MM).clamp(10.0, 240.0);
                    pictures.push((rel_path.clone(), mime.to_string(), im.bytes.as_ref().clone()));
                    body.push_str(&format!(
                        "<text:p><draw:frame draw:name=\"Image{}\" text:anchor-type=\"as-char\" svg:width=\"{:.2}mm\" svg:height=\"{:.2}mm\"><draw:image xlink:href=\"{}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/></draw:frame></text:p>\n",
                        pic_idx, w_mm, h_mm, rel_path
                    ));
                }
                if !im.caption.trim().is_empty() {
                    body.push_str("<text:p>");
                    push_odt_inline_text(&mut body, im.caption.trim());
                    body.push_str("</text:p>\n");
                }
            }
            Block::Chart(ch) => {
                if !ch.title.trim().is_empty() {
                    body.push_str("<text:p>");
                    push_odt_inline_text(&mut body, ch.title.trim());
                    body.push_str("</text:p>\n");
                }
                body.push_str("<table:table>\n<table:table-column table:number-columns-repeated=\"2\"/>\n");
                body.push_str("<table:table-row><table:table-cell office:value-type=\"string\"><text:p>Kategori</text:p></table:table-cell><table:table-cell office:value-type=\"string\"><text:p>Değer</text:p></table:table-cell></table:table-row>\n");
                for (cat, val) in ch.categories.iter().zip(ch.values.iter()) {
                    body.push_str("<table:table-row><table:table-cell office:value-type=\"string\"><text:p>");
                    push_odt_inline_text(&mut body, cat);
                    body.push_str("</text:p></table:table-cell><table:table-cell office:value-type=\"string\"><text:p>");
                    push_odt_inline_text(&mut body, &format!("{:.2}", val));
                    body.push_str("</text:p></table:table-cell></table:table-row>\n");
                }
                body.push_str("</table:table>\n");
                if !ch.caption.trim().is_empty() {
                    body.push_str("<text:p>");
                    push_odt_inline_text(&mut body, ch.caption.trim());
                    body.push_str("</text:p>\n");
                }
            }
        }
    }

    // Herhangi bir paragrafla eşleşmemiş sahipsiz dipnotları da kayıpsız dışa aktar
    let remaining_fns: Vec<(usize, &Footnote)> = doc
        .footnotes
        .iter()
        .enumerate()
        .filter(|(i, _)| !emitted_fn_nums.contains(&(i + 1)))
        .map(|(i, f)| (i + 1, f))
        .collect();
    if !remaining_fns.is_empty() {
        body.push_str("<text:p>");
        for (fn_num, f) in remaining_fns {
            push_odt_footnote(&mut body, fn_num, &f.text);
        }
        body.push_str("</text:p>\n");
    }

    if !doc.endnotes.is_empty() {
        body.push_str("<text:h text:outline-level=\"2\">SONNOTLAR</text:h>\n");
        for (ei, en) in doc.endnotes.iter().enumerate() {
            let rom = anvilwrite_core::format_roman_lower(ei + 1);
            body.push_str(&format!("<text:p>[{}] ", rom));
            push_odt_inline_text(&mut body, &en.text);
            body.push_str("</text:p>\n");
        }
    }

    let content_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <office:document-content \
         xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
         xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
         xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" \
         xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
         xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" \
         xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" \
         xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" \
         xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
         office:version=\"1.2\">\n\
         <office:automatic-styles>\n\
         <style:style style:name=\"AwPageBreak\" style:family=\"paragraph\"><style:paragraph-properties fo:break-before=\"page\"/></style:style>\n\
         {}\
         </office:automatic-styles>\n\
         <office:body><office:text>\n{}\
         </office:text></office:body>\n\
         </office:document-content>\n",
        text_style_defs, body
    );

    let styles_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
        <office:document-styles xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" office:version=\"1.2\">\
        <office:styles/></office:document-styles>\n";

    let mut manifest_entries = String::new();
    for (rel_path, mime, _) in &pictures {
        manifest_entries.push_str(&format!(
            "<manifest:file-entry manifest:full-path=\"{}\" manifest:media-type=\"{}\"/>\n",
            xml_escape(rel_path),
            xml_escape(mime)
        ));
    }
    let manifest_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
        <manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.2\">\n\
        <manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"application/vnd.oasis.opendocument.text\"/>\n\
        <manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/>\n\
        <manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/>\n\
        {}\
        </manifest:manifest>\n",
        manifest_entries
    );

    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buf);
        // OASIS ODF kuralı: mimetype dosyası sıkıştırılmadan (Stored) ilk giriş olmalı!
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file("mimetype", stored)?;
        zip.write_all(ODT_MIMETYPE.as_bytes())?;

        let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, bytes) in [
            ("content.xml", content_xml.as_bytes()),
            ("styles.xml", styles_xml.as_bytes()),
            ("META-INF/manifest.xml", manifest_xml.as_bytes()),
        ] {
            zip.start_file(name, deflated)?;
            zip.write_all(bytes)?;
        }
        for (rel_path, _, img_bytes) in &pictures {
            zip.start_file(rel_path.as_str(), stored)?;
            zip.write_all(img_bytes)?;
        }
        zip.finish()?;
    }
    atomic_fs::write_atomic(path, &buf.into_inner())?;
    Ok(())
}

fn local_name_str(raw: &[u8]) -> &str {
    let s = std::str::from_utf8(raw).unwrap_or("");
    s.rsplit(':').next().unwrap_or(s)
}

fn get_attr_local(e: &BytesStart<'_>, wanted_local: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        if local_name_str(attr.key.as_ref()) == wanted_local {
            if let Ok(v) = attr.unescape_value() {
                return Some(v.into_owned());
            }
        }
    }
    None
}

#[derive(Clone, Default)]
struct OdtTextStylePatch {
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strikethrough: Option<bool>,
    color: Option<ColorRgb>,
    highlight: Option<ColorRgb>,
    superscript: Option<bool>,
    subscript: Option<bool>,
}

impl OdtTextStylePatch {
    fn apply_to(&self, st: &mut TextStyle) {
        if let Some(b) = self.bold {
            st.bold = b;
        }
        if let Some(i) = self.italic {
            st.italic = i;
        }
        if let Some(u) = self.underline {
            st.underline = u;
        }
        if let Some(s) = self.strikethrough {
            st.strikethrough = s;
        }
        if let Some(c) = self.color {
            st.color = Some(c);
        }
        if let Some(h) = self.highlight {
            st.highlight = Some(h);
        }
        if let Some(sup) = self.superscript {
            st.superscript = sup;
            if sup {
                st.subscript = false;
            }
        }
        if let Some(sub) = self.subscript {
            st.subscript = sub;
            if sub {
                st.superscript = false;
            }
        }
    }
}

fn parse_odt_hex_color(s: &str) -> Option<ColorRgb> {
    let hex = s.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(ColorRgb::new(r, g, b))
}

fn parse_odt_length_pt(s: &str) -> Option<f32> {
    let t = s.trim().to_ascii_lowercase();
    if let Some(v) = t.strip_suffix("mm").and_then(|n| n.trim().parse::<f32>().ok()) {
        return Some(v * PT_PER_MM);
    }
    if let Some(v) = t.strip_suffix("cm").and_then(|n| n.trim().parse::<f32>().ok()) {
        return Some(v * 10.0 * PT_PER_MM);
    }
    if let Some(v) = t.strip_suffix("in").and_then(|n| n.trim().parse::<f32>().ok()) {
        return Some(v * 72.0);
    }
    if let Some(v) = t.strip_suffix("pt").and_then(|n| n.trim().parse::<f32>().ok()) {
        return Some(v);
    }
    if let Some(v) = t.strip_suffix("px").and_then(|n| n.trim().parse::<f32>().ok()) {
        return Some(v * 0.75);
    }
    None
}

fn parse_odt_text_props_patch(e: &BytesStart<'_>) -> OdtTextStylePatch {
    let mut patch = OdtTextStylePatch::default();
    if let Some(fw) = get_attr_local(e, "font-weight") {
        let low = fw.trim().to_ascii_lowercase();
        if low == "bold" || low.parse::<u32>().map(|n| n >= 600).unwrap_or(false) {
            patch.bold = Some(true);
        } else if low == "normal" {
            patch.bold = Some(false);
        }
    }
    if let Some(fs) = get_attr_local(e, "font-style") {
        let low = fs.trim().to_ascii_lowercase();
        if low == "italic" || low == "oblique" {
            patch.italic = Some(true);
        } else if low == "normal" {
            patch.italic = Some(false);
        }
    }
    if let Some(ul) = get_attr_local(e, "text-underline-style") {
        let low = ul.trim().to_ascii_lowercase();
        patch.underline = Some(!low.is_empty() && low != "none");
    }
    if let Some(st) = get_attr_local(e, "text-line-through-style") {
        let low = st.trim().to_ascii_lowercase();
        patch.strikethrough = Some(!low.is_empty() && low != "none");
    }
    if let Some(col) = get_attr_local(e, "color") {
        patch.color = parse_odt_hex_color(&col);
    }
    if let Some(bg) = get_attr_local(e, "background-color") {
        patch.highlight = parse_odt_hex_color(&bg);
    }
    if let Some(pos) = get_attr_local(e, "text-position") {
        let low = pos.trim().to_ascii_lowercase();
        if low.starts_with("super") {
            patch.superscript = Some(true);
        } else if low.starts_with("sub") {
            patch.subscript = Some(true);
        }
    }
    patch
}

fn append_text_to_outer_para(
    doc: &mut Document,
    para_idx: Option<usize>,
    txt: &str,
    span_stack: &[OdtTextStylePatch],
    link_stack: &[Option<String>],
) {
    if txt.is_empty() {
        return;
    }
    let Some(idx) = para_idx else {
        return;
    };
    let Some(Block::Paragraph(p)) = doc.blocks.get_mut(idx) else {
        return;
    };
    let mut style = p.primary_style();
    style.superscript = false;
    style.subscript = false;
    style.hyperlink = None;
    for patch in span_stack {
        patch.apply_to(&mut style);
    }
    if let Some(href) = link_stack.iter().rev().flatten().next() {
        style.hyperlink = Some(href.clone());
    }
    let single_run = p.runs.len() == 1;
    if let Some(last) = p.runs.last_mut() {
        if last.text.is_empty() && single_run {
            last.text.push_str(txt);
            last.style = style;
            return;
        }
        if last.style == style {
            last.text.push_str(txt);
            return;
        }
    }
    p.runs.push(TextRun::new(txt.to_string(), style));
}

/// Standart OpenDocument Text (`.odt`) belgesini `quick_xml` ile kayıpsız okur.
pub fn read_odt(path: &Path) -> Result<Document, IoError> {
    const MAX_ODT_SPACE_CHARS: usize = 2 * 1024 * 1024;
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;
    let mut total_decompressed = 0u64;
    let entry = archive
        .by_name("content.xml")
        .map_err(|_| IoError::InvalidFormat("ODT içinde content.xml bulunamadı.".to_string()))?;
    let bytes = read_zip_entry_limited(
        entry,
        "content.xml",
        &mut total_decompressed,
        MAX_ZIP_ENTRY_BYTES,
        MAX_ZIP_TOTAL_BYTES,
    )?;
    let xml = String::from_utf8(bytes)
        .map_err(|_| IoError::InvalidFormat("ODT content.xml geçerli UTF-8 değil.".to_string()))?;

    // Gömülü `Pictures/*` görsellerini ZIP bütçesi dahilinde `Arc<Vec<u8>>` olarak önbelleğe al
    let mut odt_pictures: HashMap<String, Arc<Vec<u8>>> = HashMap::new();
    let entry_names: Vec<String> = (0..archive.len())
        .filter_map(|i| archive.by_index(i).ok().map(|f| f.name().to_string()))
        .filter(|n| n.starts_with("Pictures/") && !n.ends_with('/'))
        .take(256)
        .collect();
    for ename in entry_names {
        if let Ok(ent) = archive.by_name(&ename) {
            if let Ok(b) = read_zip_entry_limited(
                ent,
                &ename,
                &mut total_decompressed,
                MAX_ZIP_ENTRY_BYTES,
                MAX_ZIP_TOTAL_BYTES,
            ) {
                odt_pictures.insert(ename, Arc::new(b));
            }
        }
    }

    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Belge")
        .to_string();
    let mut doc = Document::new_blank(title, "Calibri", 11.0);
    doc.blocks.clear();

    let mut reader = Reader::from_str(&xml);
    reader.config_mut().trim_text(false);
    let mut buf = Vec::new();

    let mut para_stack: Vec<usize> = Vec::new();
    let mut skip_depth: usize = 0;
    let mut total_space_chars: usize = 0;
    let mut in_auto_styles = false;
    let mut cur_style_name: Option<String> = None;
    let mut cur_style_family: Option<String> = None;
    let mut text_styles: HashMap<String, OdtTextStylePatch> = HashMap::new();
    let mut page_break_styles: HashSet<String> = HashSet::new();
    let mut span_style_stack: Vec<OdtTextStylePatch> = Vec::new();
    let mut link_stack: Vec<Option<String>> = Vec::new();
    let mut frame_dims_stack: Vec<(f32, f32)> = Vec::new();
    let mut pending_para_images: Vec<(String, f32, f32)> = Vec::new();

    #[derive(Clone)]
    struct OdtParsedCell {
        text: String,
        col_span: usize,
        row_span: usize,
        merged_hidden: bool,
    }
    struct OdtTableFrame {
        rows: Vec<Vec<OdtParsedCell>>,
        cur_row: Vec<OdtParsedCell>,
        in_cell: bool,
        cur_cell_text: String,
        cur_cell_para_count: usize,
        cur_cell_repeat: usize,
        cur_cell_col_span: usize,
        cur_cell_row_span: usize,
    }
    let mut table_stack: Vec<OdtTableFrame> = Vec::new();

    let mut in_note = false;
    let mut in_note_citation = false;
    let mut in_note_body = false;
    let mut cur_note_class = String::new();
    let mut cur_note_text = String::new();
    let mut cur_note_para_count: usize = 0;

    let make_heading_para = |doc: &mut Document, lvl: u8| -> usize {
        let pid = doc.alloc_id();
        let mut p = Paragraph::new(pid);
        p.style = match lvl {
            1 => ParagraphStyle::Heading1,
            2 => ParagraphStyle::Heading2,
            3 => ParagraphStyle::Heading3,
            4 => ParagraphStyle::Heading4,
            5 => ParagraphStyle::Heading5,
            _ => ParagraphStyle::Heading6,
        };
        p.runs = vec![TextRun::new(
            "",
            TextStyle {
                font_size: match lvl {
                    1 => 18.0,
                    2 => 15.0,
                    3 => 13.0,
                    _ => 11.5,
                },
                bold: true,
                ..TextStyle::default()
            },
        )];
        doc.blocks.push(Block::Paragraph(p));
        doc.blocks.len() - 1
    };

    let make_body_para = |doc: &mut Document| -> usize {
        let pid = doc.alloc_id();
        let mut p = Paragraph::new(pid);
        p.runs = vec![TextRun::plain("")];
        doc.blocks.push(Block::Paragraph(p));
        doc.blocks.len() - 1
    };

    loop {
        let in_cell = table_stack.last().map(|t| t.in_cell).unwrap_or(false);
        let cur_para_idx = para_stack.last().copied();
        let in_para = cur_para_idx.is_some();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let qname = e.name();
                let tag = local_name_str(qname.as_ref());
                if skip_depth > 0
                    || matches!(
                        tag,
                        "annotation"
                            | "tracked-changes"
                            | "change-info"
                            | "deletion"
                            | "deleted-content"
                    )
                {
                    skip_depth += 1;
                    buf.clear();
                    continue;
                }
                match tag {
                    "automatic-styles" | "styles" => {
                        in_auto_styles = true;
                    }
                    "style" if in_auto_styles => {
                        cur_style_name = get_attr_local(&e, "name");
                        cur_style_family = get_attr_local(&e, "family");
                    }
                    "text-properties" if in_auto_styles => {
                        if let Some(ref sname) = cur_style_name {
                            let patch = parse_odt_text_props_patch(&e);
                            text_styles.insert(sname.clone(), patch);
                        }
                    }
                    "paragraph-properties" if in_auto_styles => {
                        if cur_style_family.as_deref() == Some("paragraph") {
                            if let Some(ref sname) = cur_style_name {
                                if get_attr_local(&e, "break-before")
                                    .map(|v| v.eq_ignore_ascii_case("page"))
                                    .unwrap_or(false)
                                {
                                    page_break_styles.insert(sname.clone());
                                }
                            }
                        }
                    }
                    "note" if !in_note => {
                        in_note = true;
                        in_note_citation = false;
                        in_note_body = false;
                        cur_note_class = get_attr_local(&e, "note-class")
                            .unwrap_or_else(|| "footnote".to_string());
                        cur_note_text.clear();
                        cur_note_para_count = 0;
                    }
                    "note-citation" if in_note => {
                        in_note_citation = true;
                    }
                    "note-body" if in_note => {
                        in_note_body = true;
                    }
                    "p" | "h" if in_note => {
                        if in_note_body {
                            if cur_note_para_count > 0 && !cur_note_text.is_empty() {
                                cur_note_text.push('\n');
                            }
                            cur_note_para_count += 1;
                        }
                    }
                    "table" if !in_note => {
                        table_stack.push(OdtTableFrame {
                            rows: Vec::new(),
                            cur_row: Vec::new(),
                            in_cell: false,
                            cur_cell_text: String::new(),
                            cur_cell_para_count: 0,
                            cur_cell_repeat: 1,
                            cur_cell_col_span: 1,
                            cur_cell_row_span: 1,
                        });
                    }
                    "table-row" if !table_stack.is_empty() && !in_note => {
                        if let Some(tf) = table_stack.last_mut() {
                            tf.cur_row.clear();
                        }
                    }
                    "table-cell" if !table_stack.is_empty() && !in_note => {
                        if let Some(tf) = table_stack.last_mut() {
                            let rep = get_attr_local(&e, "number-columns-repeated")
                                .and_then(|s| s.parse::<usize>().ok())
                                .unwrap_or(1)
                                .clamp(1, 64);
                            let cspan = get_attr_local(&e, "number-columns-spanned")
                                .and_then(|s| s.parse::<usize>().ok())
                                .unwrap_or(1)
                                .clamp(1, 64);
                            let rspan = get_attr_local(&e, "number-rows-spanned")
                                .and_then(|s| s.parse::<usize>().ok())
                                .unwrap_or(1)
                                .clamp(1, 200);
                            tf.in_cell = true;
                            tf.cur_cell_text.clear();
                            tf.cur_cell_para_count = 0;
                            tf.cur_cell_repeat = rep;
                            tf.cur_cell_col_span = cspan;
                            tf.cur_cell_row_span = rspan;
                        }
                    }
                    "covered-table-cell" if !table_stack.is_empty() && !in_note => {
                        if let Some(tf) = table_stack.last_mut() {
                            let rep = get_attr_local(&e, "number-columns-repeated")
                                .and_then(|s| s.parse::<usize>().ok())
                                .unwrap_or(1)
                                .clamp(1, 64);
                            for _ in 0..rep {
                                tf.cur_row.push(OdtParsedCell {
                                    text: String::new(),
                                    col_span: 1,
                                    row_span: 1,
                                    merged_hidden: true,
                                });
                            }
                        }
                    }
                    "p" | "h" if in_cell && !in_note => {
                        if let Some(tf) = table_stack.last_mut() {
                            if tf.cur_cell_para_count > 0 {
                                tf.cur_cell_text.push('\n');
                            }
                            tf.cur_cell_para_count += 1;
                        }
                    }
                    "h" if !in_cell && !in_note => {
                        let lvl = get_attr_local(&e, "outline-level")
                            .and_then(|s| s.parse::<u8>().ok())
                            .unwrap_or(1);
                        let idx = make_heading_para(&mut doc, lvl);
                        para_stack.push(idx);
                    }
                    "p" if !in_cell && !in_note => {
                        if let Some(sname) = get_attr_local(&e, "style-name") {
                            if page_break_styles.contains(&sname) {
                                doc.blocks.push(Block::PageBreak);
                            }
                        }
                        let idx = make_body_para(&mut doc);
                        para_stack.push(idx);
                    }
                    "span" if !in_cell && !in_note && in_para => {
                        let patch = get_attr_local(&e, "style-name")
                            .and_then(|sn| text_styles.get(&sn).cloned())
                            .unwrap_or_default();
                        span_style_stack.push(patch);
                    }
                    "a" if !in_cell && !in_note && in_para => {
                        let safe_href = get_attr_local(&e, "href").and_then(|u| {
                            let t = u.trim().to_string();
                            let low = t.to_ascii_lowercase();
                            if low.starts_with("http://")
                                || low.starts_with("https://")
                                || low.starts_with("mailto:")
                            {
                                Some(t)
                            } else {
                                None
                            }
                        });
                        link_stack.push(safe_href);
                    }
                    "frame" if !in_cell && !in_note => {
                        let w = get_attr_local(&e, "width")
                            .and_then(|s| parse_odt_length_pt(&s))
                            .unwrap_or(240.0)
                            .clamp(36.0, 520.0);
                        let h = get_attr_local(&e, "height")
                            .and_then(|s| parse_odt_length_pt(&s))
                            .unwrap_or(160.0)
                            .clamp(24.0, 680.0);
                        frame_dims_stack.push((w, h));
                    }
                    "image" if !in_cell && !in_note => {
                        if let Some(href) = get_attr_local(&e, "href") {
                            let norm = href.trim_start_matches("./").trim_start_matches('/').to_string();
                            let (w, h) = frame_dims_stack.last().copied().unwrap_or((240.0, 160.0));
                            pending_para_images.push((norm, w, h));
                        }
                    }
                    "line-break" => {
                        if in_note {
                            if in_note_body && !in_note_citation {
                                cur_note_text.push('\n');
                            }
                        } else if in_cell {
                            if let Some(tf) = table_stack.last_mut() {
                                tf.cur_cell_text.push('\n');
                            }
                        } else if in_para {
                            append_text_to_outer_para(&mut doc, cur_para_idx, "\n", &span_style_stack, &link_stack);
                        }
                    }
                    "tab" => {
                        if in_note {
                            if in_note_body && !in_note_citation {
                                cur_note_text.push('\t');
                            }
                        } else if in_cell {
                            if let Some(tf) = table_stack.last_mut() {
                                tf.cur_cell_text.push('\t');
                            }
                        } else if in_para {
                            append_text_to_outer_para(&mut doc, cur_para_idx, "\t", &span_style_stack, &link_stack);
                        }
                    }
                    "s" => {
                        let rem = MAX_ODT_SPACE_CHARS.saturating_sub(total_space_chars);
                        let cnt = get_attr_local(&e, "c")
                            .and_then(|s| s.parse::<usize>().ok())
                            .unwrap_or(1)
                            .clamp(1, 1024)
                            .min(rem);
                        if cnt > 0 {
                            total_space_chars += cnt;
                            let spaces = " ".repeat(cnt);
                            if in_note {
                                if in_note_body && !in_note_citation {
                                    cur_note_text.push_str(&spaces);
                                }
                            } else if in_cell {
                                if let Some(tf) = table_stack.last_mut() {
                                    tf.cur_cell_text.push_str(&spaces);
                                }
                            } else if in_para {
                                append_text_to_outer_para(&mut doc, cur_para_idx, &spaces, &span_style_stack, &link_stack);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                if skip_depth > 0 {
                    buf.clear();
                    continue;
                }
                let qname = e.name();
                let tag = local_name_str(qname.as_ref());
                match tag {
                    "text-properties" if in_auto_styles => {
                        if let Some(ref sname) = cur_style_name {
                            let patch = parse_odt_text_props_patch(&e);
                            text_styles.insert(sname.clone(), patch);
                        }
                    }
                    "paragraph-properties" if in_auto_styles => {
                        if cur_style_family.as_deref() == Some("paragraph") {
                            if let Some(ref sname) = cur_style_name {
                                if get_attr_local(&e, "break-before")
                                    .map(|v| v.eq_ignore_ascii_case("page"))
                                    .unwrap_or(false)
                                {
                                    page_break_styles.insert(sname.clone());
                                }
                            }
                        }
                    }
                    "image" if !in_cell && !in_note => {
                        if let Some(href) = get_attr_local(&e, "href") {
                            let norm = href.trim_start_matches("./").trim_start_matches('/').to_string();
                            let (w, h) = frame_dims_stack.last().copied().unwrap_or((240.0, 160.0));
                            pending_para_images.push((norm, w, h));
                        }
                    }
                    "table-cell" if !table_stack.is_empty() && !in_note => {
                        if let Some(tf) = table_stack.last_mut() {
                            let rep = get_attr_local(&e, "number-columns-repeated")
                                .and_then(|s| s.parse::<usize>().ok())
                                .unwrap_or(1)
                                .clamp(1, 64);
                            let cspan = get_attr_local(&e, "number-columns-spanned")
                                .and_then(|s| s.parse::<usize>().ok())
                                .unwrap_or(1)
                                .clamp(1, 64);
                            let rspan = get_attr_local(&e, "number-rows-spanned")
                                .and_then(|s| s.parse::<usize>().ok())
                                .unwrap_or(1)
                                .clamp(1, 200);
                            for _ in 0..rep {
                                tf.cur_row.push(OdtParsedCell {
                                    text: String::new(),
                                    col_span: cspan,
                                    row_span: rspan,
                                    merged_hidden: false,
                                });
                            }
                        }
                    }
                    "covered-table-cell" if !table_stack.is_empty() && !in_note => {
                        if let Some(tf) = table_stack.last_mut() {
                            let rep = get_attr_local(&e, "number-columns-repeated")
                                .and_then(|s| s.parse::<usize>().ok())
                                .unwrap_or(1)
                                .clamp(1, 64);
                            for _ in 0..rep {
                                tf.cur_row.push(OdtParsedCell {
                                    text: String::new(),
                                    col_span: 1,
                                    row_span: 1,
                                    merged_hidden: true,
                                });
                            }
                        }
                    }
                    "h" if !in_cell && !in_note => {
                        let lvl = get_attr_local(&e, "outline-level")
                            .and_then(|s| s.parse::<u8>().ok())
                            .unwrap_or(1);
                        let _ = make_heading_para(&mut doc, lvl);
                    }
                    "p" if !in_cell && !in_note => {
                        if let Some(sname) = get_attr_local(&e, "style-name") {
                            if page_break_styles.contains(&sname) {
                                doc.blocks.push(Block::PageBreak);
                                buf.clear();
                                continue;
                            }
                        }
                        let _ = make_body_para(&mut doc);
                    }
                    "p" | "h" if in_cell && !in_note => {
                        if let Some(tf) = table_stack.last_mut() {
                            if tf.cur_cell_para_count > 0 {
                                tf.cur_cell_text.push('\n');
                            }
                            tf.cur_cell_para_count += 1;
                        }
                    }
                    "line-break" => {
                        if in_note {
                            if in_note_body && !in_note_citation {
                                cur_note_text.push('\n');
                            }
                        } else if in_cell {
                            if let Some(tf) = table_stack.last_mut() {
                                tf.cur_cell_text.push('\n');
                            }
                        } else if in_para {
                            append_text_to_outer_para(&mut doc, cur_para_idx, "\n", &span_style_stack, &link_stack);
                        }
                    }
                    "tab" => {
                        if in_note {
                            if in_note_body && !in_note_citation {
                                cur_note_text.push('\t');
                            }
                        } else if in_cell {
                            if let Some(tf) = table_stack.last_mut() {
                                tf.cur_cell_text.push('\t');
                            }
                        } else if in_para {
                            append_text_to_outer_para(&mut doc, cur_para_idx, "\t", &span_style_stack, &link_stack);
                        }
                    }
                    "s" => {
                        let rem = MAX_ODT_SPACE_CHARS.saturating_sub(total_space_chars);
                        let cnt = get_attr_local(&e, "c")
                            .and_then(|s| s.parse::<usize>().ok())
                            .unwrap_or(1)
                            .clamp(1, 1024)
                            .min(rem);
                        if cnt > 0 {
                            total_space_chars += cnt;
                            let spaces = " ".repeat(cnt);
                            if in_note {
                                if in_note_body && !in_note_citation {
                                    cur_note_text.push_str(&spaces);
                                }
                            } else if in_cell {
                                if let Some(tf) = table_stack.last_mut() {
                                    tf.cur_cell_text.push_str(&spaces);
                                }
                            } else if in_para {
                                append_text_to_outer_para(&mut doc, cur_para_idx, &spaces, &span_style_stack, &link_stack);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(t)) => {
                if skip_depth > 0 {
                    buf.clear();
                    continue;
                }
                if let Ok(decoded) = t.unescape() {
                    if in_note {
                        if in_note_body && !in_note_citation {
                            cur_note_text.push_str(&decoded);
                        }
                    } else if in_cell {
                        if let Some(tf) = table_stack.last_mut() {
                            tf.cur_cell_text.push_str(&decoded);
                        }
                    } else if in_para {
                        append_text_to_outer_para(&mut doc, cur_para_idx, &decoded, &span_style_stack, &link_stack);
                    }
                }
            }
            Ok(Event::CData(c)) => {
                if skip_depth > 0 {
                    buf.clear();
                    continue;
                }
                let decoded = String::from_utf8_lossy(c.as_ref());
                if in_note {
                    if in_note_body && !in_note_citation {
                        cur_note_text.push_str(&decoded);
                    }
                } else if in_cell {
                    if let Some(tf) = table_stack.last_mut() {
                        tf.cur_cell_text.push_str(&decoded);
                    }
                } else if in_para {
                    append_text_to_outer_para(&mut doc, cur_para_idx, &decoded, &span_style_stack, &link_stack);
                }
            }
            Ok(Event::End(e)) => {
                if skip_depth > 0 {
                    skip_depth -= 1;
                    buf.clear();
                    continue;
                }
                let qname = e.name();
                let tag = local_name_str(qname.as_ref());
                match tag {
                    "note-citation" if in_note => {
                        in_note_citation = false;
                    }
                    "note-body" if in_note => {
                        in_note_body = false;
                    }
                    "note" if in_note => {
                        in_note = false;
                        in_note_body = false;
                        in_note_citation = false;
                        let cleaned = cur_note_text.trim().to_string();
                        cur_note_text.clear();
                        if !cleaned.is_empty() {
                            let target_pid = cur_para_idx
                                .and_then(|i| doc.blocks.get(i))
                                .and_then(|b| b.as_paragraph())
                                .map(|p| p.id)
                                .or_else(|| {
                                    doc.blocks
                                        .iter()
                                        .rev()
                                        .find_map(|b| b.as_paragraph().map(|p| p.id))
                                })
                                .unwrap_or(1);
                            if cur_note_class.eq_ignore_ascii_case("endnote") {
                                let eid = doc.alloc_id();
                                let en_num = doc.endnotes.len() + 1;
                                doc.endnotes.push(Footnote {
                                    id: eid,
                                    paragraph_id: target_pid,
                                    text: cleaned,
                                });
                                if let Some(Block::Paragraph(p)) =
                                    cur_para_idx.and_then(|i| doc.blocks.get_mut(i))
                                {
                                    let mut st = p.primary_style();
                                    st.superscript = true;
                                    p.runs.push(TextRun::new(
                                        format!("[{}]", anvilwrite_core::format_roman_lower(en_num)),
                                        st,
                                    ));
                                }
                            } else {
                                let fid = doc.alloc_id();
                                let fn_num = doc.footnotes.len() + 1;
                                doc.footnotes.push(Footnote {
                                    id: fid,
                                    paragraph_id: target_pid,
                                    text: cleaned,
                                });
                                if let Some(Block::Paragraph(p)) =
                                    cur_para_idx.and_then(|i| doc.blocks.get_mut(i))
                                {
                                    let mut st = p.primary_style();
                                    st.superscript = true;
                                    p.runs.push(TextRun::new(format!("[{}]", fn_num), st));
                                }
                            }
                        }
                    }
                    "table" if !table_stack.is_empty() && !in_note => {
                        if let Some(tf) = table_stack.pop() {
                            if let Some(parent_tf) = table_stack.last_mut() {
                                // İç içe tablo: dış tabloyu silmeden içeriği üst hücreye düzleştirerek ekle
                                if parent_tf.in_cell {
                                    let flat_lines: Vec<String> = tf
                                        .rows
                                        .iter()
                                        .map(|r| {
                                            r.iter()
                                                .filter(|c| !c.merged_hidden)
                                                .map(|c| c.text.trim())
                                                .filter(|s| !s.is_empty())
                                                .collect::<Vec<_>>()
                                                .join(" | ")
                                        })
                                        .filter(|s| !s.is_empty())
                                        .collect();
                                    if !flat_lines.is_empty() {
                                        if !parent_tf.cur_cell_text.is_empty() {
                                            parent_tf.cur_cell_text.push('\n');
                                        }
                                        parent_tf.cur_cell_text.push_str(&flat_lines.join("\n"));
                                    }
                                }
                            } else if !tf.rows.is_empty() {
                                // 50 satırlık UI şablon sınırına takılmadan büyük ODT tablolarını (2000 satıra kadar) eksiksiz koru!
                                let nrows = tf.rows.len().min(2000);
                                let ncols = tf
                                    .rows
                                    .iter()
                                    .take(nrows)
                                    .map(Vec::len)
                                    .max()
                                    .unwrap_or(1)
                                    .clamp(1, 64);
                                let tid = doc.alloc_id();
                                let mut rows = Vec::with_capacity(nrows);
                                for (r_idx, row_vals) in tf.rows.iter().take(nrows).enumerate() {
                                    let mut row = Vec::with_capacity(ncols);
                                    for c_idx in 0..ncols {
                                        let mut cell = TableCell::default();
                                        if r_idx == 0 {
                                            cell.bold = true;
                                            cell.shading =
                                                Some(anvilwrite_core::ColorRgb::new(235, 241, 250));
                                        }
                                        if let Some(parsed) = row_vals.get(c_idx) {
                                            cell.text = parsed.text.clone();
                                            cell.col_span = parsed.col_span;
                                            cell.row_span = parsed.row_span;
                                            cell.merged_hidden = parsed.merged_hidden;
                                        }
                                        row.push(cell);
                                    }
                                    rows.push(row);
                                }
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
                        }
                    }
                    "table-row" if !table_stack.is_empty() && !in_note => {
                        if let Some(tf) = table_stack.last_mut() {
                            if !tf.cur_row.is_empty() {
                                let row = std::mem::take(&mut tf.cur_row);
                                if tf.rows.len() < 2000 {
                                    tf.rows.push(row);
                                }
                            }
                        }
                    }
                    "table-cell" if !table_stack.is_empty() && !in_note => {
                        if let Some(tf) = table_stack.last_mut() {
                            tf.in_cell = false;
                            let val = std::mem::take(&mut tf.cur_cell_text);
                            let rep = tf.cur_cell_repeat.clamp(1, 64);
                            let cspan = tf.cur_cell_col_span.max(1);
                            let rspan = tf.cur_cell_row_span.max(1);
                            for _ in 0..rep {
                                tf.cur_row.push(OdtParsedCell {
                                    text: val.clone(),
                                    col_span: cspan,
                                    row_span: rspan,
                                    merged_hidden: false,
                                });
                            }
                            tf.cur_cell_repeat = 1;
                            tf.cur_cell_col_span = 1;
                            tf.cur_cell_row_span = 1;
                        }
                    }
                    "automatic-styles" | "styles" => {
                        in_auto_styles = false;
                        cur_style_name = None;
                        cur_style_family = None;
                    }
                    "style" if in_auto_styles => {
                        cur_style_name = None;
                        cur_style_family = None;
                    }
                    "span" if !in_cell && !in_note => {
                        span_style_stack.pop();
                    }
                    "a" if !in_cell && !in_note => {
                        link_stack.pop();
                    }
                    "frame" if !in_cell && !in_note => {
                        frame_dims_stack.pop();
                    }
                    "h" | "p" if !in_cell && !in_note => {
                        let mut remove_empty_wrapper = false;
                        if let Some(p_idx) = para_stack.pop() {
                            if let Some(Block::Paragraph(p)) = doc.blocks.get_mut(p_idx) {
                                if p.runs.len() > 1 {
                                    p.runs.retain(|r| !r.text.is_empty());
                                }
                                if p.runs.is_empty() {
                                    p.runs.push(TextRun::plain(""));
                                }
                                p.merge_adjacent_runs();
                                if !pending_para_images.is_empty()
                                    && p.plain_text().trim().is_empty()
                                    && p_idx + 1 == doc.blocks.len()
                                {
                                    remove_empty_wrapper = true;
                                }
                            }
                            if remove_empty_wrapper {
                                doc.blocks.pop();
                            }
                        }
                        if !pending_para_images.is_empty() && para_stack.is_empty() {
                            for (href, w_pt, h_pt) in pending_para_images.drain(..) {
                                if let Some(img_bytes) = odt_pictures.get(&href) {
                                    let (_, mime) = sniff_odt_image_type(img_bytes);
                                    let fname = href.rsplit('/').next().unwrap_or("image.png").to_string();
                                    let id = doc.alloc_id();
                                    doc.blocks.push(Block::Image(ImageBlock {
                                        id,
                                        filename: fname,
                                        mime: mime.to_string(),
                                        bytes: Arc::clone(img_bytes),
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
                                    }));
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(IoError::InvalidFormat(format!("ODT XML hatası: {}", e)));
            }
            _ => {}
        }
        buf.clear();
    }

    doc.ensure_non_empty();
    Ok(doc)
}
