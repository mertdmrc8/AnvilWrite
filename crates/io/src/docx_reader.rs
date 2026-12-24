//! Hızlı ve MS Word 365 ile tam uyumlu OOXML `.docx` okuyucu.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Cursor, Read, Seek};
use std::path::Path;

use anvilwrite_core::{
    Alignment, Block, CitationSource, CitationStyle, ColorRgb, Document, DocumentComment,
    EquationBlock, Footnote, ImageBlock, ImageBorderStyle, ImagePositionMode, ListKind,
    Orientation, PageBorderStyle, PageMargins, PageSetup, PageSize, Paragraph, ParagraphStyle,
    TableBlock, TableCell, TextRun, TextStyle, PT_PER_MM, TWIPS_PER_PT,
};
use quick_xml::events::Event;
use quick_xml::Reader;
use serde::Deserialize;
use zip::ZipArchive;

use crate::IoError;

#[derive(Deserialize)]
struct AnvilBibliographyPart {
    #[serde(default)]
    citation_style: CitationStyle,
    #[serde(default)]
    sources: Vec<CitationSource>,
}

/// `.docx` arşivini okuyarak `anvilwrite_core::Document` yapısına dönüştürür.
pub fn read_docx(path: &Path) -> Result<Document, IoError> {
    let file = File::open(path)?;
    let title_fallback = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Belge");
    read_docx_from_reader(file, title_fallback)
}

/// Bellek içi `.docx` baytlarından `Document` okur (şifreli `.awdoc` açılışı için).
pub fn read_docx_from_bytes(bytes: &[u8], title_fallback: &str) -> Result<Document, IoError> {
    read_docx_from_reader(Cursor::new(bytes), title_fallback)
}

fn read_docx_from_reader<R: Read + Seek>(
    reader: R,
    title_fallback: &str,
) -> Result<Document, IoError> {
    let mut archive = ZipArchive::new(reader)?;

    let mut doc = Document::new_blank(title_fallback, "Calibri", 11.0);
    doc.blocks.clear();

    // 1. Metadata (`docProps/core.xml`)
    if let Some(xml) = read_zip_string(&mut archive, "docProps/core.xml") {
        parse_core_props(&xml, &mut doc);
    }

    // 2. İlişkiler (`word/_rels/document.xml.rels`) — köprü URL'leri ve üst/alt bilgi hedefleri
    let rels = read_zip_string(&mut archive, "word/_rels/document.xml.rels")
        .map(|x| parse_relationships(&x))
        .unwrap_or_default();

    // 3. Numaralandırma haritası (`word/numbering.xml`): numId -> ListKind
    let numbering_map = read_zip_string(&mut archive, "word/numbering.xml")
        .map(|x| parse_numbering(&x))
        .unwrap_or_default();

    // 4. Üstbilgi ve Altbilgi (`word/header1..3.xml`, `word/footer1..3.xml` — MS Word farklı ilk sayfa destekli)
    for hdr_name in ["word/header1.xml", "word/header2.xml", "word/header3.xml"] {
        if let Some(hdr_xml) = read_zip_string(&mut archive, hdr_name) {
            let txt = extract_simple_text(&hdr_xml);
            if !txt.trim().is_empty() {
                doc.page_setup.header_text = txt;
                break;
            }
        }
    }
    let mut found_footer = false;
    for ftr_name in ["word/footer1.xml", "word/footer2.xml", "word/footer3.xml"] {
        if let Some(ftr_xml) = read_zip_string(&mut archive, ftr_name) {
            found_footer = true;
            let has_page = ftr_xml.contains("PAGE") || ftr_xml.contains("w:fldSimple");
            doc.page_setup.show_page_numbers = has_page;
            let raw_txt = extract_simple_text_excluding_fields(&ftr_xml);
            let cleaned = raw_txt
                .trim()
                .trim_end_matches("Sayfa")
                .trim()
                .trim_end_matches('—')
                .trim_end_matches('-')
                .trim()
                .to_string();
            if !cleaned.is_empty() {
                doc.page_setup.footer_text = cleaned;
            }
            break;
        }
    }
    if !found_footer {
        doc.page_setup.show_page_numbers = false;
    }

    // 4b. Gömülü medya dosyalarını (`word/media/*`) önbelleğe al (LibreOffice `/word/media/...` önekleri dahil!)
    let mut media_files: HashMap<String, Vec<u8>> = HashMap::new();
    for target in rels.values() {
        if target.starts_with("media/") || target.contains("/media/") {
            let trimmed = target.trim_start_matches('/');
            let zip_name = if trimmed.starts_with("word/") {
                trimmed.to_string()
            } else {
                format!("word/{}", trimmed)
            };
            if let Ok(mut entry) = archive.by_name(&zip_name) {
                let mut bytes = Vec::with_capacity(entry.size().min(16 * 1024 * 1024) as usize);
                if entry.read_to_end(&mut bytes).is_ok() {
                    media_files.insert(target.clone(), bytes);
                }
            }
        }
    }

    // 4c. Dipnotlar (`word/footnotes.xml`)
    let footnotes_map = read_zip_string(&mut archive, "word/footnotes.xml")
        .map(|x| parse_footnotes_xml(&x))
        .unwrap_or_default();

    // 5. Ana gövde (`word/document.xml`)
    let doc_xml = read_zip_string(&mut archive, "word/document.xml")
        .ok_or_else(|| IoError::InvalidFormat("word/document.xml bulunamadı".to_string()))?;

    let mut referenced_fn_ids: Vec<(u64, String)> = Vec::new();
    parse_document_xml(
        &doc_xml,
        &rels,
        &numbering_map,
        &media_files,
        &footnotes_map,
        &mut referenced_fn_ids,
        &mut doc,
    )?;

    // Dipnotları `doc.footnotes` listesine geri yükle (gövde paragraflarına taşmadan!)
    if !referenced_fn_ids.is_empty() {
        for (para_id, fn_id) in &referenced_fn_ids {
            if let Some(fn_text) = footnotes_map.get(fn_id) {
                let id = doc.alloc_id();
                doc.footnotes.push(Footnote {
                    id,
                    paragraph_id: *para_id,
                    text: fn_text.clone(),
                });
            }
        }
    } else if !footnotes_map.is_empty() {
        let first_pid = doc
            .blocks
            .first()
            .and_then(|b| b.as_paragraph())
            .map(|p| p.id)
            .unwrap_or(1);
        let mut sorted: Vec<(i64, String)> = footnotes_map
            .iter()
            .filter_map(|(k, v)| k.parse::<i64>().ok().map(|n| (n, v.clone())))
            .collect();
        sorted.sort_by_key(|(n, _)| *n);
        for (_, fn_text) in sorted {
            let id = doc.alloc_id();
            doc.footnotes.push(Footnote {
                id,
                paragraph_id: first_pid,
                text: fn_text,
            });
        }
    }

    // 6. Yorumlar (`word/comments.xml`)
    if let Some(comments_xml) = read_zip_string(&mut archive, "word/comments.xml") {
        parse_comments_xml(&comments_xml, &mut doc);
    }

    // 7. Akademik kaynaklar ve atıf stili (`docProps/anvil_bibliography.json`)
    if let Some(bib_json) = read_zip_string(&mut archive, "docProps/anvil_bibliography.json") {
        if let Ok(part) = serde_json::from_str::<AnvilBibliographyPart>(&bib_json) {
            doc.citation_style = part.citation_style;
            let max_src_id = part.sources.iter().map(|s| s.id).max().unwrap_or(0);
            doc.sources = part.sources;
            doc.bump_next_id_past(max_src_id);
        }
    }

    doc.ensure_non_empty();
    Ok(doc)
}

fn parse_footnotes_xml(xml: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut cur_id: Option<String> = None;
    let mut cur_text = String::new();
    let mut in_t = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = local_name_str(e.name().as_ref());
                if tag == "footnote" {
                    let fn_type = get_attr(&e, "type").unwrap_or_default();
                    let fn_id = get_attr(&e, "id").unwrap_or_default();
                    let is_special = fn_type == "separator"
                        || fn_type == "continuationSeparator"
                        || fn_id.parse::<i64>().map(|n| n <= 0).unwrap_or(true);
                    if !is_special {
                        cur_id = Some(fn_id);
                        cur_text.clear();
                    } else {
                        cur_id = None;
                    }
                } else if cur_id.is_some() {
                    if tag == "p" {
                        if !cur_text.is_empty() && !cur_text.ends_with('\n') {
                            cur_text.push('\n');
                        }
                    } else if tag == "t" {
                        in_t = true;
                    } else if tag == "br" {
                        cur_text.push('\n');
                    } else if tag == "tab" {
                        cur_text.push('\t');
                    }
                }
            }
            Ok(Event::Empty(e)) if cur_id.is_some() => {
                let tag = local_name_str(e.name().as_ref());
                if tag == "br" {
                    cur_text.push('\n');
                } else if tag == "tab" {
                    cur_text.push('\t');
                }
            }
            Ok(Event::Text(t)) if in_t => {
                if let Ok(s) = t.unescape() {
                    cur_text.push_str(&s);
                }
            }
            Ok(Event::End(e)) => {
                let tag = local_name_str(e.name().as_ref());
                if tag == "t" {
                    in_t = false;
                } else if tag == "footnote" {
                    if let Some(id) = cur_id.take() {
                        let cleaned = cur_text.trim().to_string();
                        if !cleaned.is_empty() {
                            map.insert(id, cleaned);
                        }
                    }
                    cur_text.clear();
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    map
}

fn parse_comments_xml(xml: &str, doc: &mut Document) {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut cur_author = String::new();
    let mut cur_date = String::new();
    let mut cur_text = String::new();
    let mut in_comment = false;
    let mut in_t = false;
    let first_pid = doc
        .blocks
        .first()
        .and_then(|b| b.as_paragraph())
        .map(|p| p.id)
        .unwrap_or(1);

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = local_name_str(e.name().as_ref());
                if tag == "comment" {
                    in_comment = true;
                    cur_author = get_attr(&e, "author").unwrap_or_else(|| "Yazar".to_string());
                    cur_date = get_attr(&e, "date").unwrap_or_default();
                    cur_text.clear();
                } else if tag == "t" && in_comment {
                    in_t = true;
                }
            }
            Ok(Event::Text(t)) if in_t => {
                if let Ok(s) = t.unescape() {
                    cur_text.push_str(&s);
                }
            }
            Ok(Event::End(e)) => {
                let tag = local_name_str(e.name().as_ref());
                if tag == "t" {
                    in_t = false;
                } else if tag == "comment" && in_comment {
                    let id = doc.alloc_id();
                    doc.comments.push(DocumentComment {
                        id,
                        paragraph_id: first_pid,
                        author: std::mem::take(&mut cur_author),
                        date: std::mem::take(&mut cur_date),
                        text: std::mem::take(&mut cur_text),
                        resolved: false,
                    });
                    in_comment = false;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
}

fn read_zip_string<R: Read + Seek>(archive: &mut ZipArchive<R>, name: &str) -> Option<String> {
    let mut entry = archive.by_name(name).ok()?;
    let mut buf = String::with_capacity(entry.size().min(4 * 1024 * 1024) as usize);
    entry.read_to_string(&mut buf).ok()?;
    Some(buf)
}

fn parse_core_props(xml: &str, doc: &mut Document) {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();
    let mut cur_tag = String::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                cur_tag = local_name_str(e.name().as_ref());
            }
            Ok(Event::Text(t)) => {
                if let Ok(txt) = t.unescape() {
                    let s = txt.trim();
                    if !s.is_empty() {
                        if cur_tag == "title" {
                            doc.title = s.to_string();
                        } else if cur_tag == "creator" {
                            doc.author = s.to_string();
                        } else if cur_tag == "subject" {
                            doc.subject = s.to_string();
                        } else if cur_tag == "keywords" {
                            doc.keywords = s.to_string();
                        }
                    }
                }
            }
            Ok(Event::End(_)) => cur_tag.clear(),
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
}

fn parse_relationships(xml: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Empty(e)) | Ok(Event::Start(e)) => {
                if local_name_str(e.name().as_ref()) == "Relationship" {
                    let mut id = None;
                    let mut target = None;
                    for attr in e.attributes().flatten() {
                        let k = local_name_str(attr.key.as_ref());
                        if let Ok(v) = attr.unescape_value() {
                            if k == "Id" {
                                id = Some(v.into_owned());
                            } else if k == "Target" {
                                target = Some(v.into_owned());
                            }
                        }
                    }
                    if let (Some(i), Some(t)) = (id, target) {
                        map.insert(i, t);
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    map
}

fn parse_numbering(xml: &str) -> HashMap<String, ListKind> {
    let mut abstract_kinds: HashMap<String, ListKind> = HashMap::new();
    let mut num_to_abstract: HashMap<String, String> = HashMap::new();

    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut cur_abstract: Option<String> = None;
    let mut cur_num: Option<String> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = local_name_str(e.name().as_ref());
                if tag == "abstractNum" {
                    cur_abstract = get_attr(&e, "abstractNumId");
                } else if tag == "num" {
                    cur_num = get_attr(&e, "numId");
                } else if tag == "numFmt" {
                    if let (Some(abs_id), Some(val)) = (cur_abstract.as_ref(), get_attr(&e, "val"))
                    {
                        let kind = if val.eq_ignore_ascii_case("bullet") {
                            ListKind::Bullet
                        } else {
                            ListKind::Numbered
                        };
                        abstract_kinds.entry(abs_id.clone()).or_insert(kind);
                    }
                } else if tag == "abstractNumId" {
                    if let (Some(nid), Some(val)) = (cur_num.as_ref(), get_attr(&e, "val")) {
                        num_to_abstract.insert(nid.clone(), val);
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                let tag = local_name_str(e.name().as_ref());
                if tag == "numFmt" {
                    if let (Some(abs_id), Some(val)) = (cur_abstract.as_ref(), get_attr(&e, "val"))
                    {
                        let kind = if val.eq_ignore_ascii_case("bullet") {
                            ListKind::Bullet
                        } else {
                            ListKind::Numbered
                        };
                        abstract_kinds.entry(abs_id.clone()).or_insert(kind);
                    }
                } else if tag == "abstractNumId" {
                    if let (Some(nid), Some(val)) = (cur_num.as_ref(), get_attr(&e, "val")) {
                        num_to_abstract.insert(nid.clone(), val);
                    }
                }
            }
            Ok(Event::End(e)) => {
                let tag = local_name_str(e.name().as_ref());
                if tag == "abstractNum" {
                    cur_abstract = None;
                } else if tag == "num" {
                    cur_num = None;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    let mut out = HashMap::new();
    for (num_id, abs_id) in num_to_abstract {
        if let Some(&kind) = abstract_kinds.get(&abs_id) {
            out.insert(num_id, kind);
        }
    }
    out
}

fn extract_simple_text(xml: &str) -> String {
    extract_simple_text_impl(xml, false)
}

fn extract_simple_text_excluding_fields(xml: &str) -> String {
    extract_simple_text_impl(xml, true)
}

fn extract_simple_text_impl(xml: &str, skip_fields: bool) -> String {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut in_t = false;
    let mut field_depth = 0usize;
    let mut in_complex_field = false;
    let mut out = String::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let ln = local_name_str(e.name().as_ref());
                if skip_fields && ln == "fldSimple" {
                    field_depth += 1;
                } else if ln == "t" && field_depth == 0 && !in_complex_field {
                    in_t = true;
                }
            }
            Ok(Event::Empty(e)) => {
                if skip_fields && local_name_str(e.name().as_ref()) == "fldChar" {
                    if let Some(ft) = get_attr(&e, "fldCharType") {
                        if ft == "begin" {
                            in_complex_field = true;
                        } else if ft == "end" {
                            in_complex_field = false;
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                let ln = local_name_str(e.name().as_ref());
                if skip_fields && ln == "fldSimple" {
                    field_depth = field_depth.saturating_sub(1);
                } else if ln == "t" {
                    in_t = false;
                }
            }
            Ok(Event::Text(t)) if in_t && field_depth == 0 && !in_complex_field => {
                if let Ok(s) = t.unescape() {
                    out.push_str(&s);
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out.trim().to_string()
}

fn parse_document_xml(
    xml: &str,
    rels: &HashMap<String, String>,
    numbering_map: &HashMap<String, ListKind>,
    media_files: &HashMap<String, Vec<u8>>,
    footnotes_map: &HashMap<String, String>,
    referenced_fn_ids: &mut Vec<(u64, String)>,
    doc: &mut Document,
) -> Result<(), IoError> {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();

    let mut in_p = false;
    let mut in_ppr = false;
    let mut in_r = false;
    let mut in_rpr = false;
    let mut in_t = false;
    let mut in_sectpr = false;
    let mut active_hyperlink: Option<String> = None;

    // Tablo durum makinesi (`w:tbl` -> `w:tr` -> `w:tc`)
    let mut cur_table: Option<TableBlock> = None;
    let mut cur_row: Option<Vec<TableCell>> = None;
    let mut cur_cell: Option<TableCell> = None;
    let mut cur_cell_vmerge_cont = false;
    let mut in_tcpr = false;

    // Office Math (`m:oMath` / `m:oMathPara`) durum makinesi
    let mut in_math = false;
    let mut cur_math_text = String::new();

    // Görsel durum makinesi (`w:drawing` inline / anchor + MS Word çerçeve/gölge/ayna/döndürme)
    let mut cur_drawing_rid: Option<String> = None;
    let mut cur_drawing_ext: Option<(f32, f32)> = None;
    let mut cur_drawing_anchor = false;
    let mut in_pos_h = false;
    let mut in_pos_v = false;
    let mut in_pos_offset = false;
    let mut cur_pos_x_pt = 72.0_f32;
    let mut cur_pos_y_pt = 120.0_f32;
    let mut cur_flip_h = false;
    let mut cur_flip_v = false;
    let mut cur_rot_deg = 0u16;
    let mut in_pic_ln = false;
    let mut cur_border_style = ImageBorderStyle::None;
    let mut cur_border_color = ColorRgb::new(51, 65, 85);
    let mut cur_drop_shadow = false;
    let mut cur_corner_radius = 0.0_f32;

    // MS Word `<mc:Fallback>` bloklarını atla (SmartArt / Metin Kutusu çiftlenmesini önler)
    let mut fallback_depth: usize = 0;

    let mut cur_para: Option<Paragraph> = None;
    let mut cur_run_text = String::new();
    let mut cur_run_style = TextStyle::default();
    let mut para_has_only_page_break = false;
    let mut para_saw_page_break = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = local_name_str(e.name().as_ref());
                if tag == "Fallback" {
                    fallback_depth += 1;
                    buf.clear();
                    continue;
                }
                if fallback_depth > 0 {
                    buf.clear();
                    continue;
                }
                match tag.as_str() {
                    "tbl" => {
                        let id = doc.alloc_id();
                        cur_table = Some(TableBlock {
                            id,
                            rows: Vec::new(),
                            header_row: false,
                            show_borders: true,
                            caption: String::new(),
                            linked_grid_source: None,
                        });
                    }
                    "tr" if cur_table.is_some() => {
                        cur_row = Some(Vec::new());
                    }
                    "tc" if cur_row.is_some() => {
                        cur_cell = Some(TableCell::default());
                        cur_cell_vmerge_cont = false;
                    }
                    "tcPr" if cur_cell.is_some() => in_tcpr = true,
                    "oMath" | "oMathPara" => {
                        in_math = true;
                        cur_math_text.clear();
                    }
                    "p" => {
                        in_p = true;
                        let id = doc.alloc_id();
                        let mut p = Paragraph::new(id);
                        p.runs.clear();
                        cur_para = Some(p);
                        para_saw_page_break = false;
                        para_has_only_page_break = false;
                        cur_drawing_rid = None;
                        cur_drawing_ext = None;
                        cur_drawing_anchor = false;
                        cur_pos_x_pt = 72.0;
                        cur_pos_y_pt = 120.0;
                        cur_flip_h = false;
                        cur_flip_v = false;
                        cur_rot_deg = 0;
                        in_pic_ln = false;
                        cur_border_style = ImageBorderStyle::None;
                        cur_border_color = ColorRgb::new(51, 65, 85);
                        cur_drop_shadow = false;
                        cur_corner_radius = 0.0;
                        cur_math_text.clear();
                    }
                    "pPr" if in_p => in_ppr = true,
                    "r" if in_p => {
                        in_r = true;
                        cur_run_text.clear();
                        cur_run_style = TextStyle::with_defaults(
                            doc.default_font.clone(),
                            doc.default_font_size,
                        );
                        if let Some(p) = cur_para.as_ref() {
                            if p.style != ParagraphStyle::Normal {
                                cur_run_style.font_size = p.style.default_font_size();
                                cur_run_style.bold = p.style.default_bold();
                                cur_run_style.italic = p.style.default_italic();
                                cur_run_style.color = p.style.default_color();
                            }
                        }
                        cur_run_style.hyperlink = active_hyperlink.clone();
                    }
                    "rPr" if in_r => in_rpr = true,
                    "t" if in_r || in_math => in_t = true,
                    "hyperlink" if in_p => {
                        if let Some(rid) = get_attr(&e, "id") {
                            active_hyperlink = rels.get(&rid).cloned();
                        }
                    }
                    "anchor" if in_r => {
                        cur_drawing_anchor = true;
                    }
                    "positionH" if in_r => in_pos_h = true,
                    "positionV" if in_r => in_pos_v = true,
                    "posOffset" if in_r && (in_pos_h || in_pos_v) => in_pos_offset = true,
                    "xfrm" if in_r => {
                        if get_attr(&e, "flipH").as_deref() == Some("1") {
                            cur_flip_h = true;
                        }
                        if get_attr(&e, "flipV").as_deref() == Some("1") {
                            cur_flip_v = true;
                        }
                        if let Some(rot) = get_attr(&e, "rot").and_then(|s| s.parse::<u64>().ok()) {
                            cur_rot_deg = ((rot / 60_000) % 360) as u16;
                        }
                    }
                    "extent" if in_r => {
                        if let (Some(cx), Some(cy)) = (
                            get_attr(&e, "cx").and_then(|s| s.parse::<f64>().ok()),
                            get_attr(&e, "cy").and_then(|s| s.parse::<f64>().ok()),
                        ) {
                            cur_drawing_ext = Some(((cx / 12700.0) as f32, (cy / 12700.0) as f32));
                        }
                    }
                    "blip" if in_r => {
                        if let Some(rid) = get_attr(&e, "embed") {
                            cur_drawing_rid = Some(rid);
                        }
                    }
                    "ln" if in_r => {
                        in_pic_ln = true;
                        let w_pt = get_attr(&e, "w")
                            .and_then(|s| s.parse::<f64>().ok())
                            .map(|emu| (emu / 12700.0) as f32)
                            .unwrap_or(1.5);
                        cur_border_style = if w_pt >= 3.8 {
                            ImageBorderStyle::Thick
                        } else if w_pt >= 2.0 {
                            ImageBorderStyle::Medium
                        } else {
                            ImageBorderStyle::Thin
                        };
                    }
                    "srgbClr" if in_pic_ln => {
                        if let Some(val) = get_attr(&e, "val").and_then(|v| ColorRgb::from_hex(&v)) {
                            cur_border_color = val;
                        }
                    }
                    "outerShdw" if in_r => {
                        cur_drop_shadow = true;
                    }
                    "prstGeom" if in_r => {
                        if get_attr(&e, "prst").as_deref() == Some("roundRect") {
                            cur_corner_radius = 8.0;
                        }
                    }
                    "background" => {
                        if let Some(col) = get_attr(&e, "color") {
                            doc.page_setup.page_color = ColorRgb::from_hex(&col);
                        }
                    }
                    "sectPr" => in_sectpr = true,
                    _ => {
                        if in_tcpr {
                            if tag == "shd" {
                                if let (Some(c), Some(fill)) = (cur_cell.as_mut(), get_attr(&e, "fill")) {
                                    if !fill.eq_ignore_ascii_case("auto") && !fill.eq_ignore_ascii_case("none") {
                                        c.shading = ColorRgb::from_hex(&fill);
                                    }
                                }
                            } else if tag == "gridSpan" {
                                if let (Some(c), Some(n)) = (
                                    cur_cell.as_mut(),
                                    get_attr(&e, "val").and_then(|v| v.parse::<usize>().ok()),
                                ) {
                                    c.col_span = n.max(1);
                                }
                            } else if tag == "vMerge" {
                                if get_attr(&e, "val").as_deref() != Some("restart") {
                                    cur_cell_vmerge_cont = true;
                                }
                            }
                        } else if in_ppr {
                            if let Some(p) = cur_para.as_mut() {
                                apply_ppr_element(&tag, &e, p, numbering_map);
                            }
                        } else if in_rpr {
                            apply_rpr_element(&tag, &e, &mut cur_run_style);
                        } else if in_sectpr {
                            apply_sectpr_element(&tag, &e, &mut doc.page_setup);
                        }
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                if fallback_depth > 0 {
                    buf.clear();
                    continue;
                }
                let tag = local_name_str(e.name().as_ref());
                if tag == "tblHeader" {
                    if let Some(t) = cur_table.as_mut() {
                        t.header_row = true;
                    }
                } else if in_tcpr && tag == "shd" {
                    if let (Some(c), Some(fill)) = (cur_cell.as_mut(), get_attr(&e, "fill")) {
                        if !fill.eq_ignore_ascii_case("auto") && !fill.eq_ignore_ascii_case("none") {
                            c.shading = ColorRgb::from_hex(&fill);
                        }
                    }
                } else if in_tcpr && tag == "gridSpan" {
                    if let (Some(c), Some(n)) = (
                        cur_cell.as_mut(),
                        get_attr(&e, "val").and_then(|v| v.parse::<usize>().ok()),
                    ) {
                        c.col_span = n.max(1);
                    }
                } else if in_tcpr && tag == "vMerge" {
                    if get_attr(&e, "val").as_deref() != Some("restart") {
                        cur_cell_vmerge_cont = true;
                    }
                } else if in_ppr {
                    if let Some(p) = cur_para.as_mut() {
                        apply_ppr_element(&tag, &e, p, numbering_map);
                    }
                } else if in_rpr {
                    apply_rpr_element(&tag, &e, &mut cur_run_style);
                } else if in_sectpr {
                    apply_sectpr_element(&tag, &e, &mut doc.page_setup);
                } else if tag == "background" {
                    if let Some(col) = get_attr(&e, "color") {
                        doc.page_setup.page_color = ColorRgb::from_hex(&col);
                    }
                } else if in_r {
                    if tag == "br" {
                        match get_attr(&e, "type").as_deref() {
                            Some("page") => para_saw_page_break = true,
                            Some("column") => {
                                if let Some(p) = cur_para.as_mut() {
                                    p.column_break_before = true;
                                }
                            }
                            _ => cur_run_text.push('\n'),
                        }
                    } else if tag == "tab" {
                        cur_run_text.push('\t');
                    } else if tag == "footnoteReference" {
                        if let Some(fn_id) = get_attr(&e, "id") {
                            if footnotes_map.contains_key(&fn_id) {
                                if let Some(p) = cur_para.as_mut() {
                                    if !cur_run_text.is_empty() {
                                        p.runs.push(TextRun::new(
                                            std::mem::take(&mut cur_run_text),
                                            cur_run_style.clone(),
                                        ));
                                    }
                                    referenced_fn_ids.push((p.id, fn_id));
                                    let num = referenced_fn_ids.len();
                                    let mut fn_st = p.primary_style();
                                    fn_st.superscript = true;
                                    fn_st.color = Some(ColorRgb::WORD_BLUE);
                                    p.runs.push(TextRun::new(format!("[{}]", num), fn_st));
                                }
                            }
                        }
                    } else if tag == "extent" {
                        if let (Some(cx), Some(cy)) = (
                            get_attr(&e, "cx").and_then(|s| s.parse::<f64>().ok()),
                            get_attr(&e, "cy").and_then(|s| s.parse::<f64>().ok()),
                        ) {
                            cur_drawing_ext = Some(((cx / 12700.0) as f32, (cy / 12700.0) as f32));
                        }
                    } else if tag == "blip" {
                        if let Some(rid) = get_attr(&e, "embed") {
                            cur_drawing_rid = Some(rid);
                        }
                    } else if tag == "srgbClr" && in_pic_ln {
                        if let Some(val) = get_attr(&e, "val").and_then(|v| ColorRgb::from_hex(&v)) {
                            cur_border_color = val;
                        }
                    } else if tag == "outerShdw" {
                        cur_drop_shadow = true;
                    } else if tag == "prstGeom" {
                        if get_attr(&e, "prst").as_deref() == Some("roundRect") {
                            cur_corner_radius = 8.0;
                        }
                    }
                }
            }
            Ok(Event::Text(t)) if in_pos_offset => {
                if let Ok(s) = t.unescape() {
                    if let Ok(emu) = s.trim().parse::<f64>() {
                        let pt = (emu / 12700.0) as f32;
                        if in_pos_h {
                            cur_pos_x_pt = pt.clamp(0.0, 540.0);
                        } else if in_pos_v {
                            cur_pos_y_pt = pt.clamp(0.0, 760.0);
                        }
                    }
                }
            }
            Ok(Event::Text(t)) if in_t => {
                if let Ok(s) = t.unescape() {
                    if in_math {
                        cur_math_text.push_str(&s);
                    } else {
                        cur_run_text.push_str(&s);
                    }
                }
            }
            Ok(Event::End(e)) => {
                let tag = local_name_str(e.name().as_ref());
                if tag == "Fallback" && fallback_depth > 0 {
                    fallback_depth -= 1;
                    buf.clear();
                    continue;
                }
                if fallback_depth > 0 {
                    buf.clear();
                    continue;
                }
                match tag.as_str() {
                    "t" => in_t = false,
                    "ln" => in_pic_ln = false,
                    "positionH" => in_pos_h = false,
                    "positionV" => in_pos_v = false,
                    "posOffset" => in_pos_offset = false,
                    "rPr" => in_rpr = false,
                    "r" => {
                        if let Some(p) = cur_para.as_mut() {
                            if !cur_run_text.is_empty() {
                                p.runs.push(TextRun::new(
                                    std::mem::take(&mut cur_run_text),
                                    cur_run_style.clone(),
                                ));
                            }
                        }
                        in_r = false;
                    }
                    "pPr" => {
                        if let Some(p) = cur_para.as_mut() {
                            if p.style.heading_level().is_some() && p.list_kind == ListKind::Numbered {
                                doc.auto_number_headings = true;
                                p.list_kind = ListKind::None;
                                p.list_level = 0;
                            }
                        }
                        in_ppr = false;
                    }
                    "tcPr" => in_tcpr = false,
                    "oMath" | "oMathPara" => in_math = false,
                    "hyperlink" => active_hyperlink = None,
                    "sectPr" => in_sectpr = false,
                    "tc" => {
                        if let (Some(row), Some(mut cell)) = (cur_row.as_mut(), cur_cell.take()) {
                            let c_span = cell.col_span.max(1);
                            let col_idx = row.len();
                            if cur_cell_vmerge_cont {
                                cell.merged_hidden = true;
                                cell.col_span = 1;
                                if let Some(tbl) = cur_table.as_mut() {
                                    for pr in (0..tbl.rows.len()).rev() {
                                        if let Some(above) = tbl.rows[pr].get_mut(col_idx) {
                                            if !above.merged_hidden {
                                                above.row_span = above.row_span.max(1) + 1;
                                                break;
                                            }
                                        }
                                    }
                                }
                            }
                            row.push(cell);
                            for _ in 1..c_span {
                                row.push(TableCell {
                                    merged_hidden: true,
                                    ..Default::default()
                                });
                            }
                        }
                        cur_cell_vmerge_cont = false;
                    }
                    "tr" => {
                        if let (Some(tbl), Some(row)) = (cur_table.as_mut(), cur_row.take()) {
                            if !row.is_empty() {
                                tbl.rows.push(row);
                            }
                        }
                    }
                    "tbl" => {
                        if let Some(tbl) = cur_table.take() {
                            if !tbl.rows.is_empty() {
                                doc.blocks.push(Block::Table(tbl));
                            }
                        }
                    }
                    "p" => {
                        if let Some(mut p) = cur_para.take() {
                            if let Some(cell) = cur_cell.as_mut() {
                                let txt = p.plain_text();
                                if !cell.text.is_empty() && !txt.is_empty() {
                                    cell.text.push('\n');
                                }
                                cell.text.push_str(&txt);
                                cell.alignment = p.alignment;
                                if p.runs.iter().any(|r| r.style.bold) {
                                    cell.bold = true;
                                }
                            } else if let Some(rid) = cur_drawing_rid.take() {
                                // KRİTİK [C4]: MS Word `wp:anchor` görselleri metin paragrafının içine gömer!
                                // Paragrafta metin de varsa ÖNCE paragrafı koru, asla metni silme!
                                let has_para_text = !p.plain_text().trim().is_empty();
                                let p_align = p.alignment;
                                if has_para_text {
                                    p.merge_adjacent_runs();
                                    doc.blocks.push(Block::Paragraph(p));
                                }
                                if let Some(target) = rels.get(&rid) {
                                    if let Some(bytes) = media_files.get(target) {
                                        let (w_pt, h_pt) =
                                            cur_drawing_ext.take().unwrap_or((240.0, 160.0));
                                        let filename = target
                                            .rsplit('/')
                                            .next()
                                            .unwrap_or("image.png")
                                            .to_string();
                                        let mime = if filename.ends_with(".jpg")
                                            || filename.ends_with(".jpeg")
                                        {
                                            "image/jpeg".to_string()
                                        } else {
                                            "image/png".to_string()
                                        };
                                        let id = doc.alloc_id();
                                        doc.blocks.push(Block::Image(ImageBlock {
                                            id,
                                            filename,
                                            mime,
                                            bytes: bytes.clone(),
                                            width_pt: w_pt.clamp(36.0, 520.0),
                                            height_pt: h_pt.clamp(24.0, 680.0),
                                            alignment: p_align,
                                            caption: String::new(),
                                            position_mode: if cur_drawing_anchor {
                                                ImagePositionMode::FreeFloating
                                            } else {
                                                ImagePositionMode::Inline
                                            },
                                            pos_x_pt: cur_pos_x_pt,
                                            pos_y_pt: cur_pos_y_pt,
                                            lock_aspect: true,
                                            border_style: cur_border_style,
                                            border_color: cur_border_color,
                                            corner_radius_pt: cur_corner_radius,
                                            drop_shadow: cur_drop_shadow,
                                            flip_horizontal: cur_flip_h,
                                            flip_vertical: cur_flip_v,
                                            rotation_deg: cur_rot_deg,
                                            opacity: 1.0,
                                        }));
                                    }
                                }
                            } else if !cur_math_text.trim().is_empty() && p.runs.is_empty() {
                                let raw_math = std::mem::take(&mut cur_math_text);
                                let cleaned = raw_math.trim();
                                // Sondaki otomatik denklem numarası `(1)` varsa ayıkla
                                let (expr, numbered) = if let Some(idx) = cleaned.rfind("   (") {
                                    if cleaned.ends_with(')') {
                                        (cleaned[..idx].trim().to_string(), true)
                                    } else {
                                        (cleaned.to_string(), false)
                                    }
                                } else {
                                    (cleaned.to_string(), true)
                                };
                                let id = doc.alloc_id();
                                doc.blocks.push(Block::Equation(EquationBlock {
                                    id,
                                    latex: expr,
                                    label: "Denklem".to_string(),
                                    display_centered: numbered,
                                }));
                            } else {
                                if para_saw_page_break && p.runs.is_empty() {
                                    para_has_only_page_break = true;
                                }
                                if para_has_only_page_break {
                                    doc.blocks.push(Block::PageBreak);
                                } else if p.border_bottom && p.is_empty() {
                                    doc.blocks.push(Block::HorizontalRule);
                                } else {
                                    if p.runs.is_empty() {
                                        let mut st = TextStyle::with_defaults(
                                            doc.default_font.clone(),
                                            doc.default_font_size,
                                        );
                                        if p.style != ParagraphStyle::Normal {
                                            st.font_size = p.style.default_font_size();
                                            st.bold = p.style.default_bold();
                                            st.italic = p.style.default_italic();
                                            st.color = p.style.default_color();
                                        }
                                        p.runs.push(TextRun::new("", st));
                                    }
                                    p.merge_adjacent_runs();
                                    doc.blocks.push(Block::Paragraph(p));
                                    if para_saw_page_break {
                                        doc.blocks.push(Block::PageBreak);
                                    }
                                }
                            }
                        }
                        in_p = false;
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => {
                return Err(IoError::InvalidFormat(format!(
                    "XML ayrıştırma hatası: {}",
                    err
                )));
            }
            _ => {}
        }
        buf.clear();
    }

    Ok(())
}

fn apply_ppr_element(
    tag: &str,
    e: &quick_xml::events::BytesStart<'_>,
    p: &mut Paragraph,
    numbering_map: &HashMap<String, ListKind>,
) {
    match tag {
        "pStyle" => {
            if let Some(val) = get_attr(e, "val") {
                let low = val.trim().to_lowercase();
                if low == "toc1" || low == "indekiler1" || low == "iindekiler1" {
                    p.style = ParagraphStyle::Normal;
                    p.indent_left_pt = 0.0;
                    p.space_before_pt = 4.0;
                    p.space_after_pt = 2.0;
                } else if low == "toc2" || low == "indekiler2" || low == "iindekiler2" {
                    p.style = ParagraphStyle::Normal;
                    p.indent_left_pt = 18.0;
                    p.space_before_pt = 1.5;
                    p.space_after_pt = 1.5;
                } else if low == "toc3" || low == "indekiler3" || low == "iindekiler3" {
                    p.style = ParagraphStyle::Normal;
                    p.indent_left_pt = 36.0;
                    p.space_before_pt = 1.0;
                    p.space_after_pt = 1.5;
                } else if low == "tocheading" {
                    p.style = ParagraphStyle::Heading2;
                    p.border_bottom = true;
                    p.space_after_pt = 8.0;
                } else {
                    p.style = ParagraphStyle::from_ooxml_style_id(&val);
                }
            }
        }
        "jc" => {
            if let Some(val) = get_attr(e, "val") {
                p.alignment = Alignment::from_ooxml_val(&val);
            }
        }
        "spacing" => {
            if let Some(before) = get_attr(e, "before").and_then(|s| s.parse::<f32>().ok()) {
                p.space_before_pt = (before / 20.0).clamp(0.0, 144.0);
            }
            if let Some(after) = get_attr(e, "after").and_then(|s| s.parse::<f32>().ok()) {
                p.space_after_pt = (after / 20.0).clamp(0.0, 144.0);
            }
            if let Some(line) = get_attr(e, "line").and_then(|s| s.parse::<f32>().ok()) {
                let rule = get_attr(e, "lineRule").unwrap_or_else(|| "auto".to_string());
                if rule.eq_ignore_ascii_case("auto") {
                    p.line_spacing = (line / 240.0).clamp(0.8, 4.0);
                }
            }
        }
        "ind" => {
            if let Some(left) = get_attr(e, "left")
                .or_else(|| get_attr(e, "start"))
                .and_then(|s| s.parse::<f32>().ok())
            {
                p.indent_left_pt = (left / 20.0).clamp(0.0, 360.0);
            }
            if let Some(first) = get_attr(e, "firstLine").and_then(|s| s.parse::<f32>().ok()) {
                p.first_line_indent_pt = (first / 20.0).clamp(0.0, 180.0);
            }
        }
        "shd" => {
            if let Some(fill) = get_attr(e, "fill") {
                if !fill.eq_ignore_ascii_case("auto") && !fill.eq_ignore_ascii_case("none") {
                    p.shading = ColorRgb::from_hex(&fill);
                }
            }
        }
        "bottom" => {
            if let Some(val) = get_attr(e, "val") {
                if !val.eq_ignore_ascii_case("none") && !val.eq_ignore_ascii_case("nil") {
                    p.border_bottom = true;
                }
            }
        }
        "pageBreakBefore" => {
            p.page_break_before = get_attr(e, "val").as_deref() != Some("0");
        }
        "ilvl" => {
            if let Some(lvl) = get_attr(e, "val").and_then(|s| s.parse::<u8>().ok()) {
                p.list_level = lvl.min(4);
            }
        }
        "numId" => {
            if let Some(nid) = get_attr(e, "val") {
                if nid != "0" {
                    p.list_kind = numbering_map.get(&nid).copied().unwrap_or(ListKind::Bullet);
                }
            }
        }
        _ => {}
    }
}

fn apply_rpr_element(tag: &str, e: &quick_xml::events::BytesStart<'_>, st: &mut TextStyle) {
    match tag {
        "rFonts" => {
            if let Some(f) = get_attr(e, "ascii")
                .or_else(|| get_attr(e, "hAnsi"))
                .or_else(|| get_attr(e, "cs"))
            {
                if !f.trim().is_empty() {
                    st.font_family = f;
                }
            }
        }
        "sz" => {
            if let Some(half_pt) = get_attr(e, "val").and_then(|s| s.parse::<f32>().ok()) {
                st.font_size = (half_pt / 2.0).clamp(6.0, 144.0);
            }
        }
        "b" => st.bold = is_ooxml_bool_on(e),
        "i" => st.italic = is_ooxml_bool_on(e),
        "u" => {
            let val = get_attr(e, "val").unwrap_or_else(|| "single".to_string());
            st.underline = !val.eq_ignore_ascii_case("none");
        }
        "strike" | "dstrike" => st.strikethrough = is_ooxml_bool_on(e),
        "vertAlign" => {
            if let Some(val) = get_attr(e, "val") {
                st.superscript = val.eq_ignore_ascii_case("superscript");
                st.subscript = val.eq_ignore_ascii_case("subscript");
            }
        }
        "color" => {
            if let Some(val) = get_attr(e, "val") {
                if !val.eq_ignore_ascii_case("auto") {
                    st.color = ColorRgb::from_hex(&val);
                }
            }
        }
        "highlight" => {
            if let Some(val) = get_attr(e, "val") {
                st.highlight = ooxml_highlight_to_rgb(&val);
            }
        }
        "shd" => {
            if st.highlight.is_none() {
                if let Some(fill) = get_attr(e, "fill") {
                    if !fill.eq_ignore_ascii_case("auto") && !fill.eq_ignore_ascii_case("none") {
                        st.highlight = ColorRgb::from_hex(&fill);
                    }
                }
            }
        }
        _ => {}
    }
}

fn apply_sectpr_element(tag: &str, e: &quick_xml::events::BytesStart<'_>, setup: &mut PageSetup) {
    match tag {
        "pgSz" => {
            let w = get_attr(e, "w").and_then(|s| s.parse::<u32>().ok());
            let h = get_attr(e, "h").and_then(|s| s.parse::<u32>().ok());
            if let (Some(wv), Some(hv)) = (w, h) {
                let (sz, mut orient) = PageSize::from_twips(wv, hv);
                if get_attr(e, "orient").as_deref() == Some("landscape") {
                    orient = Orientation::Landscape;
                }
                setup.size = sz;
                setup.orientation = orient;
            }
        }
        "pgMar" => {
            let k = TWIPS_PER_PT * PT_PER_MM;
            let mut m = PageMargins::normal();
            if let Some(v) = get_attr(e, "top").and_then(|s| s.parse::<f32>().ok()) {
                m.top_mm = (v / k).clamp(5.0, 100.0);
            }
            if let Some(v) = get_attr(e, "bottom").and_then(|s| s.parse::<f32>().ok()) {
                m.bottom_mm = (v / k).clamp(5.0, 100.0);
            }
            if let Some(v) = get_attr(e, "left").and_then(|s| s.parse::<f32>().ok()) {
                m.left_mm = (v / k).clamp(5.0, 100.0);
            }
            if let Some(v) = get_attr(e, "right").and_then(|s| s.parse::<f32>().ok()) {
                m.right_mm = (v / k).clamp(5.0, 100.0);
            }
            setup.margins = m;
        }
        "titlePg" => {
            setup.different_first_page = is_ooxml_bool_on(e);
        }
        "cols" => {
            if let Some(n) = get_attr(e, "num").and_then(|s| s.parse::<u8>().ok()) {
                setup.columns = n.clamp(1, 3);
            }
            if let Some(sp) = get_attr(e, "space").and_then(|s| s.parse::<f32>().ok()) {
                let k = TWIPS_PER_PT * PT_PER_MM;
                setup.column_gap_mm = (sp / k).clamp(2.0, 30.0);
            }
        }
        "top" | "bottom" | "left" | "right" => {
            if let Some(val) = get_attr(e, "val") {
                if val.eq_ignore_ascii_case("double") {
                    setup.page_border = PageBorderStyle::Double;
                } else if !val.eq_ignore_ascii_case("none") && !val.eq_ignore_ascii_case("nil") {
                    setup.page_border = PageBorderStyle::Thin;
                }
                if let Some(col) = get_attr(e, "color").and_then(|c| ColorRgb::from_hex(&c)) {
                    setup.page_border_color = col;
                }
            }
        }
        _ => {}
    }
}

fn is_ooxml_bool_on(e: &quick_xml::events::BytesStart<'_>) -> bool {
    match get_attr(e, "val") {
        None => true,
        Some(v) => !matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "0" | "false" | "off"
        ),
    }
}

fn get_attr(e: &quick_xml::events::BytesStart<'_>, wanted_local: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        if local_name_str(attr.key.as_ref()) == wanted_local {
            if let Ok(v) = attr.unescape_value() {
                return Some(v.into_owned());
            }
        }
    }
    None
}

fn local_name_str(raw: &[u8]) -> String {
    let slice = match raw.iter().rposition(|&b| b == b':') {
        Some(pos) => &raw[pos + 1..],
        None => raw,
    };
    String::from_utf8_lossy(slice).into_owned()
}

fn ooxml_highlight_to_rgb(name: &str) -> Option<ColorRgb> {
    match name.trim().to_ascii_lowercase().as_str() {
        "yellow" => Some(ColorRgb::new(255, 255, 0)),
        "green" => Some(ColorRgb::new(0, 255, 0)),
        "cyan" => Some(ColorRgb::new(0, 255, 255)),
        "magenta" => Some(ColorRgb::new(255, 0, 255)),
        "blue" => Some(ColorRgb::new(0, 0, 255)),
        "red" => Some(ColorRgb::new(255, 0, 0)),
        "darkblue" => Some(ColorRgb::new(0, 0, 128)),
        "darkcyan" => Some(ColorRgb::new(0, 128, 128)),
        "darkgreen" => Some(ColorRgb::new(0, 128, 0)),
        "darkmagenta" => Some(ColorRgb::new(128, 0, 128)),
        "darkred" => Some(ColorRgb::new(128, 0, 0)),
        "darkyellow" => Some(ColorRgb::new(128, 128, 0)),
        "darkgray" => Some(ColorRgb::new(128, 128, 128)),
        "lightgray" => Some(ColorRgb::new(211, 211, 211)),
        "black" => Some(ColorRgb::new(0, 0, 0)),
        _ => None,
    }
}
