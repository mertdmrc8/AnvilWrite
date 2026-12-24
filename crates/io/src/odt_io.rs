//! Saf Native Rust OASIS OpenDocument Text (`.odt`) okuyucu ve yazıcı —
//! LibreOffice Writer ve OpenDocument 1.2 standardıyla uyumlu, sıfır dış bağımlılık.

use std::fs::File;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use anvilwrite_core::{Block, Document, Paragraph, ParagraphStyle, TableBlock, TextRun, TextStyle};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::IoError;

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

fn decode_xml_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(semi) = s[i..].find(';') {
                let ent = &s[i + 1..i + semi];
                let decoded = match ent {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "nbsp" => Some(' '),
                    _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                        u32::from_str_radix(&ent[2..], 16)
                            .ok()
                            .and_then(char::from_u32)
                    }
                    _ if ent.starts_with('#') => ent[1..]
                        .parse::<u32>()
                        .ok()
                        .and_then(char::from_u32),
                    _ => None,
                };
                if let Some(ch) = decoded {
                    out.push(ch);
                    i += semi + 1;
                    continue;
                }
            }
        }
        if let Some(ch) = s[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

/// Belgeyi standart OpenDocument Text (`.odt`) paketi olarak kaydeder.
pub fn write_odt(doc: &Document, path: &Path) -> Result<(), IoError> {
    let mut body = String::new();
    for block in &doc.blocks {
        match block {
            Block::Paragraph(p) => {
                let text = p.plain_text();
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
                    body.push_str(&format!(
                        "<text:h text:outline-level=\"{}\">{}</text:h>\n",
                        lvl,
                        xml_escape(&text)
                    ));
                } else {
                    body.push_str(&format!("<text:p>{}</text:p>\n", xml_escape(&text)));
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
                        body.push_str(&format!(
                            "<table:table-cell office:value-type=\"string\"><text:p>{}</text:p></table:table-cell>\n",
                            xml_escape(&cell.text)
                        ));
                    }
                    body.push_str("</table:table-row>\n");
                }
                body.push_str("</table:table>\n");
            }
            Block::Callout(c) => {
                body.push_str(&format!(
                    "<text:p>{}: {}</text:p>\n",
                    xml_escape(&c.title),
                    xml_escape(&c.body)
                ));
            }
            Block::Equation(eq) => {
                body.push_str(&format!("<text:p>{}</text:p>\n", xml_escape(&eq.latex)));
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
                        format!("[{}] {} — {}", sh.kind.label_tr(), sh.title.trim(), sh.subtitle.trim())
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

    if !doc.endnotes.is_empty() {
        body.push_str("<text:h text:outline-level=\"2\">SONNOTLAR</text:h>\n");
        for (ei, en) in doc.endnotes.iter().enumerate() {
            let rom = anvilwrite_core::format_roman_lower(ei + 1);
            body.push_str(&format!(
                "<text:p>[{}] {}</text:p>\n",
                rom,
                xml_escape(&en.text)
            ));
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
    std::fs::write(path, buf.into_inner())?;
    Ok(())
}

/// Standart OpenDocument Text (`.odt`) belgesini okur.
pub fn read_odt(path: &Path) -> Result<Document, IoError> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;
    let mut xml = String::new();
    archive
        .by_name("content.xml")
        .map_err(|_| IoError::InvalidFormat("ODT içinde content.xml bulunamadı.".to_string()))?
        .read_to_string(&mut xml)?;

    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Belge")
        .to_string();
    let mut doc = Document::new_blank(title, "Calibri", 11.0);
    doc.blocks.clear();

    let mut next_id = 1u64;
    let mut in_tag = false;
    let mut tag = String::new();
    let mut text_buf = String::new();

    let mut in_para = false;
    let mut cur_heading: Option<u8> = None;
    let mut in_table = false;
    let mut cur_table_rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut in_cell = false;
    let mut cur_cell_text = String::new();

    for ch in xml.chars() {
        if ch == '<' {
            if !text_buf.is_empty() {
                let decoded = decode_xml_entities(&text_buf);
                if in_cell {
                    cur_cell_text.push_str(&decoded);
                } else if in_para {
                    if let Some(Block::Paragraph(p)) = doc.blocks.last_mut() {
                        if p.runs.is_empty() {
                            p.runs.push(TextRun::new(decoded, TextStyle::default()));
                        } else {
                            p.runs[0].text.push_str(&decoded);
                        }
                    }
                }
                text_buf.clear();
            }
            in_tag = true;
            tag.clear();
        } else if ch == '>' {
            in_tag = false;
            let trimmed = tag.trim();
            let self_closing = trimmed.ends_with('/');
            let name = trimmed
                .trim_end_matches('/')
                .split_whitespace()
                .next()
                .unwrap_or("");
            match name {
                "table:table" if !self_closing => {
                    in_table = true;
                    cur_table_rows.clear();
                }
                "/table:table" => {
                    in_table = false;
                    if !cur_table_rows.is_empty() {
                        let nrows = cur_table_rows.len();
                        let ncols = cur_table_rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
                        let mut tbl = TableBlock::new(next_id, nrows, ncols);
                        next_id += 1;
                        for (r, row_vals) in cur_table_rows.iter().enumerate() {
                            for (c, val) in row_vals.iter().enumerate() {
                                if let Some(cell) = tbl.rows.get_mut(r).and_then(|rv| rv.get_mut(c)) {
                                    cell.text = val.clone();
                                }
                            }
                        }
                        doc.blocks.push(Block::Table(tbl));
                    }
                    cur_table_rows.clear();
                }
                "table:table-row" if in_table && !self_closing => {
                    cur_row.clear();
                }
                "/table:table-row" if in_table => {
                    if !cur_row.is_empty() {
                        cur_table_rows.push(std::mem::take(&mut cur_row));
                    }
                }
                "table:table-cell" if in_table => {
                    cur_cell_text.clear();
                    if self_closing {
                        cur_row.push(String::new());
                    } else {
                        in_cell = true;
                    }
                }
                "/table:table-cell" if in_table => {
                    in_cell = false;
                    cur_row.push(std::mem::take(&mut cur_cell_text));
                }
                "text:h" if !in_cell => {
                    let lvl = trimmed
                        .find("outline-level=\"")
                        .and_then(|pos| {
                            let rest = &trimmed[pos + 15..];
                            rest.find('"').and_then(|e| rest[..e].parse::<u8>().ok())
                        })
                        .unwrap_or(1);
                    cur_heading = Some(lvl);
                    let mut p = Paragraph::new(next_id);
                    next_id += 1;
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
                    in_para = !self_closing;
                }
                "/text:h" => {
                    in_para = false;
                    cur_heading = None;
                }
                "text:p" if !in_cell => {
                    let mut p = Paragraph::new(next_id);
                    next_id += 1;
                    p.runs = vec![TextRun::plain("")];
                    doc.blocks.push(Block::Paragraph(p));
                    in_para = !self_closing;
                }
                "/text:p" if !in_cell => {
                    in_para = false;
                }
                "text:line-break" => {
                    if in_cell {
                        cur_cell_text.push('\n');
                    } else if in_para {
                        if let Some(Block::Paragraph(p)) = doc.blocks.last_mut() {
                            if let Some(r) = p.runs.first_mut() {
                                r.text.push('\n');
                            }
                        }
                    }
                }
                "text:s" => {
                    if in_cell {
                        cur_cell_text.push(' ');
                    } else if in_para {
                        if let Some(Block::Paragraph(p)) = doc.blocks.last_mut() {
                            if let Some(r) = p.runs.first_mut() {
                                r.text.push(' ');
                            }
                        }
                    }
                }
                _ => {}
            }
            let _ = cur_heading;
        } else if in_tag {
            tag.push(ch);
        } else {
            text_buf.push(ch);
        }
    }

    if doc.blocks.is_empty() {
        doc.blocks.push(Block::Paragraph(Paragraph::new(next_id)));
    }
    Ok(doc)
}
