//! Saf Native Rust OASIS OpenDocument Text (`.odt`) okuyucu ve yazıcı —
//! LibreOffice Writer ve OpenDocument 1.2 standardıyla uyumlu, sıfır dış bağımlılık.

use std::fs::File;
use std::io::{Cursor, Write};
use std::path::Path;

use anvilwrite_core::{
    Block, Document, Footnote, Paragraph, ParagraphStyle, TableBlock, TableCell, TextRun,
    TextStyle,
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

fn push_odt_para_with_footnotes(
    out: &mut String,
    text: &str,
    para_fns: &[(usize, &Footnote)],
    emitted_fn_nums: &mut Vec<usize>,
) {
    if para_fns.is_empty() {
        push_odt_inline_text(out, text);
        return;
    }
    let mut rem = text;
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
                push_odt_inline_text(out, &rem[..pos]);
            }
            emitted_fn_nums.push(fn_num);
            push_odt_footnote(out, fn_num, &f.text);
            rem = &rem[pos + mlen..];
        } else {
            push_odt_inline_text(out, rem);
            break;
        }
    }
    for &(fn_num, f) in para_fns {
        if !emitted_fn_nums.contains(&fn_num) {
            emitted_fn_nums.push(fn_num);
            push_odt_footnote(out, fn_num, &f.text);
        }
    }
}

/// Belgeyi standart OpenDocument Text (`.odt`) paketi olarak kaydeder.
pub fn write_odt(doc: &Document, path: &Path) -> Result<(), IoError> {
    let mut body = String::new();
    let mut emitted_fn_nums: Vec<usize> = Vec::new();
    for block in &doc.blocks {
        match block {
            Block::Paragraph(p) => {
                let text = p.plain_text();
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
                    push_odt_para_with_footnotes(&mut body, &text, &para_fns, &mut emitted_fn_nums);
                    body.push_str("</text:h>\n");
                } else {
                    body.push_str("<text:p>");
                    push_odt_para_with_footnotes(&mut body, &text, &para_fns, &mut emitted_fn_nums);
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
            Block::PageBreak | Block::Image(_) | Block::Chart(_) => {}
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
         office:version=\"1.2\">\n\
         <office:body><office:text>\n{}\
         </office:text></office:body>\n\
         </office:document-content>\n",
        body
    );

    let styles_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
        <office:document-styles xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" office:version=\"1.2\">\
        <office:styles/></office:document-styles>\n";

    let manifest_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
        <manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.2\">\n\
        <manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"application/vnd.oasis.opendocument.text\"/>\n\
        <manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/>\n\
        <manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/>\n\
        </manifest:manifest>\n";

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

fn append_text_to_outer_para(doc: &mut Document, para_idx: Option<usize>, txt: &str) {
    if txt.is_empty() {
        return;
    }
    let Some(idx) = para_idx else {
        return;
    };
    let Some(Block::Paragraph(p)) = doc.blocks.get_mut(idx) else {
        return;
    };
    if let Some(last) = p.runs.last_mut() {
        if !last.style.superscript {
            last.text.push_str(txt);
            return;
        }
    }
    let mut base = p.primary_style();
    base.superscript = false;
    p.runs.push(TextRun::new(txt.to_string(), base));
}

/// Standart OpenDocument Text (`.odt`) belgesini `quick_xml` ile kayıpsız okur.
pub fn read_odt(path: &Path) -> Result<Document, IoError> {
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

    let mut in_para = false;
    let mut cur_para_idx: Option<usize> = None;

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
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let qname = e.name();
                let tag = local_name_str(qname.as_ref());
                match tag {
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
                        cur_para_idx = Some(idx);
                        in_para = true;
                    }
                    "p" if !in_cell && !in_note => {
                        let idx = make_body_para(&mut doc);
                        cur_para_idx = Some(idx);
                        in_para = true;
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
                            append_text_to_outer_para(&mut doc, cur_para_idx, "\n");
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
                            append_text_to_outer_para(&mut doc, cur_para_idx, "\t");
                        }
                    }
                    "s" => {
                        let cnt = get_attr_local(&e, "c")
                            .and_then(|s| s.parse::<usize>().ok())
                            .unwrap_or(1)
                            .clamp(1, 1024);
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
                            append_text_to_outer_para(&mut doc, cur_para_idx, &spaces);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let qname = e.name();
                let tag = local_name_str(qname.as_ref());
                match tag {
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
                            append_text_to_outer_para(&mut doc, cur_para_idx, "\n");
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
                            append_text_to_outer_para(&mut doc, cur_para_idx, "\t");
                        }
                    }
                    "s" => {
                        let cnt = get_attr_local(&e, "c")
                            .and_then(|s| s.parse::<usize>().ok())
                            .unwrap_or(1)
                            .clamp(1, 1024);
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
                            append_text_to_outer_para(&mut doc, cur_para_idx, &spaces);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(t)) => {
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
                        append_text_to_outer_para(&mut doc, cur_para_idx, &decoded);
                    }
                }
            }
            Ok(Event::CData(c)) => {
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
                    append_text_to_outer_para(&mut doc, cur_para_idx, &decoded);
                }
            }
            Ok(Event::End(e)) => {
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
                                tf.rows.push(std::mem::take(&mut tf.cur_row));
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
                    "h" | "p" if !in_cell && !in_note => {
                        if let Some(Block::Paragraph(p)) =
                            cur_para_idx.and_then(|i| doc.blocks.get_mut(i))
                        {
                            if p.runs.len() > 1 {
                                p.runs.retain(|r| !r.text.is_empty());
                            }
                            if p.runs.is_empty() {
                                p.runs.push(TextRun::plain(""));
                            }
                        }
                        in_para = false;
                        cur_para_idx = None;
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
