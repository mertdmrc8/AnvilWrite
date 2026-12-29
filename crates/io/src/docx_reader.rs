//! Hızlı OOXML `.docx` okuyucu (ZIP-bomb korumalı, iç içe tablo/metin kutusu ve çoklu görsel destekli).

use std::collections::HashMap;
use std::fs::File;
use std::io::{Cursor, Read, Seek};
use std::path::Path;
use std::sync::Arc;

use anvilwrite_core::{
    Alignment, Block, Bookmark, CitationSource, CitationStyle, ColorRgb, CrossRef, Document,
    DocumentComment, EquationBlock, Footnote, ImageBlock, ImageBorderStyle, ImagePositionMode,
    ListKind, Orientation, PageBorderStyle, PageMargins, PageSetup, PageSize, Paragraph,
    ParagraphStyle, TableBlock, TableCell, TextRun, TextStyle, TrackedChange, Watermark,
    PT_PER_MM, TWIPS_PER_PT,
};
use quick_xml::events::Event;
use quick_xml::Reader;
use serde::Deserialize;
use zip::result::ZipError;
use zip::ZipArchive;

use crate::{read_zip_entry_limited, IoError, MAX_ZIP_ENTRY_BYTES, MAX_ZIP_TOTAL_BYTES};

#[derive(Deserialize)]
struct AnvilBibliographyPart {
    #[serde(default)]
    citation_style: CitationStyle,
    #[serde(default)]
    sources: Vec<CitationSource>,
}

#[derive(Deserialize)]
struct AnvilMetaPart {
    #[serde(default)]
    bookmarks: Vec<Bookmark>,
    #[serde(default)]
    tracked_changes: Vec<TrackedChange>,
    #[serde(default)]
    cross_refs: Vec<CrossRef>,
    #[serde(default)]
    cross_ref_target_indices: Vec<Option<usize>>,
    #[serde(default)]
    comment_resolved: Vec<bool>,
    #[serde(default)]
    track_changes_enabled: bool,
    #[serde(default)]
    read_only: bool,
    #[serde(default)]
    auto_number_headings: bool,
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
    let mut total_decompressed = 0u64;

    let mut doc = Document::new_blank(title_fallback, "Calibri", 11.0);
    doc.blocks.clear();

    // 1. Metadata (`docProps/core.xml`)
    if let Some(xml) = read_zip_string_limited(&mut archive, "docProps/core.xml", &mut total_decompressed)? {
        parse_core_props(&xml, &mut doc);
    }

    // 2. İlişkiler (`word/_rels/document.xml.rels`) — köprü URL'leri ve üst/alt bilgi hedefleri
    let rels = read_zip_string_limited(
        &mut archive,
        "word/_rels/document.xml.rels",
        &mut total_decompressed,
    )?
    .map(|x| parse_relationships(&x))
    .unwrap_or_default();

    // 3. Numaralandırma haritası (`word/numbering.xml`): numId -> ListKind
    let numbering_map = read_zip_string_limited(
        &mut archive,
        "word/numbering.xml",
        &mut total_decompressed,
    )?
    .map(|x| parse_numbering(&x))
    .unwrap_or_default();

    // 4. Üstbilgi, Filigran ve Altbilgi (`word/header1..3.xml`, `word/footer1..3.xml`)
    for hdr_name in ["word/header1.xml", "word/header2.xml", "word/header3.xml"] {
        if let Some(hdr_xml) = read_zip_string_limited(&mut archive, hdr_name, &mut total_decompressed)? {
            let (txt, _, wm_opt) = extract_hf_content(&hdr_xml);
            if doc.page_setup.watermark.is_none() && wm_opt.is_some() {
                doc.page_setup.watermark = wm_opt;
            }
            if doc.page_setup.header_text.is_empty() && !txt.trim().is_empty() {
                doc.page_setup.header_text = txt;
            }
            if !doc.page_setup.header_text.is_empty() && doc.page_setup.watermark.is_some() {
                break;
            }
        }
    }
    let mut found_footer_content = false;
    let mut any_footer_has_page = false;
    for ftr_name in ["word/footer1.xml", "word/footer2.xml", "word/footer3.xml"] {
        if let Some(ftr_xml) = read_zip_string_limited(&mut archive, ftr_name, &mut total_decompressed)? {
            let (raw_txt, saw_page_field, _) = extract_hf_content(&ftr_xml);
            let has_page = saw_page_field || ftr_xml.contains("PAGE");
            let trimmed = raw_txt.trim();
            // Varsayılan otomatik eklenen "  —  Sayfa {{SAYFA}}" sonekini ya da yalın "{{SAYFA}}" alanını
            // kullanıcı şablonunu bozmadan ayrıştır!
            let cleaned = if trimmed == "{{SAYFA}}" {
                String::new()
            } else if let Some(prefix) = trimmed
                .strip_suffix("—  Sayfa {{SAYFA}}")
                .or_else(|| trimmed.strip_suffix("— Sayfa {{SAYFA}}"))
                .or_else(|| trimmed.strip_suffix("- Sayfa {{SAYFA}}"))
            {
                prefix.trim().to_string()
            } else if !trimmed.contains("{{TOPLAM_SAYFA}}") {
                if let Some(prefix) = trimmed.strip_suffix("{{SAYFA}}") {
                    if !prefix.is_empty()
                        && !prefix.ends_with(|c: char| {
                            c.is_whitespace() || c == '/' || c == '-' || c == '—' || c == ':'
                        })
                    {
                        prefix.trim().to_string()
                    } else {
                        trimmed.to_string()
                    }
                } else {
                    trimmed.to_string()
                }
            } else {
                trimmed.to_string()
            };
            if has_page {
                any_footer_has_page = true;
            }
            if !cleaned.is_empty() && doc.page_setup.footer_text.is_empty() {
                doc.page_setup.footer_text = cleaned;
            }
            if !doc.page_setup.footer_text.is_empty() || any_footer_has_page {
                found_footer_content = true;
                break;
            }
        }
    }
    doc.page_setup.show_page_numbers = found_footer_content && any_footer_has_page;

    // 4b. Gömülü medya dosyalarını (`word/media/*`) `Arc<Vec<u8>>` ile önbelleğe al (tekrarlı referanslarda OOM önlenir!)
    let mut media_files: HashMap<String, Arc<Vec<u8>>> = HashMap::new();
    for target in rels.values() {
        if target.starts_with("media/") || target.contains("/media/") {
            if media_files.contains_key(target) {
                continue;
            }
            let trimmed = target.trim_start_matches('/');
            let zip_name = if trimmed.starts_with("word/") {
                trimmed.to_string()
            } else {
                format!("word/{}", trimmed)
            };
            match archive.by_name(&zip_name) {
                Ok(entry) => {
                    let bytes = read_zip_entry_limited(
                        entry,
                        &zip_name,
                        &mut total_decompressed,
                        MAX_ZIP_ENTRY_BYTES,
                        MAX_ZIP_TOTAL_BYTES,
                    )?;
                    media_files.insert(target.clone(), Arc::new(bytes));
                }
                Err(ZipError::FileNotFound) => {}
                Err(e) => return Err(IoError::Zip(e)),
            }
        }
    }

    // 4c. Dipnotlar (`word/footnotes.xml`) ve Sonnotlar (`word/endnotes.xml`)
    let footnotes_map = read_zip_string_limited(
        &mut archive,
        "word/footnotes.xml",
        &mut total_decompressed,
    )?
    .map(|x| parse_notes_xml(&x, "footnote"))
    .unwrap_or_default();

    let endnotes_map = read_zip_string_limited(
        &mut archive,
        "word/endnotes.xml",
        &mut total_decompressed,
    )?
    .map(|x| parse_notes_xml(&x, "endnote"))
    .unwrap_or_default();

    // 5. Ana gövde (`word/document.xml`)
    let doc_xml = read_zip_string_limited(&mut archive, "word/document.xml", &mut total_decompressed)?
        .ok_or_else(|| IoError::InvalidFormat("word/document.xml bulunamadı".to_string()))?;

    let mut referenced_fn_ids: Vec<(u64, String)> = Vec::new();
    let mut referenced_en_ids: Vec<(u64, String)> = Vec::new();
    let mut comment_anchors: HashMap<String, u64> = HashMap::new();
    parse_document_xml(
        &doc_xml,
        &rels,
        &numbering_map,
        &media_files,
        &footnotes_map,
        &endnotes_map,
        &mut referenced_fn_ids,
        &mut referenced_en_ids,
        &mut comment_anchors,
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

    // Sonnotları `doc.endnotes` listesine geri yükle (`word/endnotes.xml` çift yönlü desteği!)
    if !referenced_en_ids.is_empty() {
        for (para_id, en_id) in &referenced_en_ids {
            if let Some(en_text) = endnotes_map.get(en_id) {
                let id = doc.alloc_id();
                doc.endnotes.push(Footnote {
                    id,
                    paragraph_id: *para_id,
                    text: en_text.clone(),
                });
            }
        }
    } else if !endnotes_map.is_empty() {
        let first_pid = doc
            .blocks
            .first()
            .and_then(|b| b.as_paragraph())
            .map(|p| p.id)
            .unwrap_or(1);
        let mut sorted: Vec<(i64, String)> = endnotes_map
            .iter()
            .filter_map(|(k, v)| k.parse::<i64>().ok().map(|n| (n, v.clone())))
            .collect();
        sorted.sort_by_key(|(n, _)| *n);
        for (_, en_text) in sorted {
            let id = doc.alloc_id();
            doc.endnotes.push(Footnote {
                id,
                paragraph_id: first_pid,
                text: en_text,
            });
        }
    }

    // 6. Yorumlar (`word/comments.xml`) — gerçek paragraf çapalarına bağla
    if let Some(comments_xml) =
        read_zip_string_limited(&mut archive, "word/comments.xml", &mut total_decompressed)?
    {
        parse_comments_xml(&comments_xml, &comment_anchors, &mut doc);
    }

    // 7. Akademik kaynaklar ve atıf stili (`docProps/anvil_bibliography.json`)
    if let Some(bib_json) = read_zip_string_limited(
        &mut archive,
        "docProps/anvil_bibliography.json",
        &mut total_decompressed,
    )? {
        if let Ok(part) = serde_json::from_str::<AnvilBibliographyPart>(&bib_json) {
            doc.citation_style = part.citation_style;
            let max_src_id = part.sources.iter().map(|s| s.id).max().unwrap_or(0);
            doc.sources = part.sources;
            doc.bump_next_id_past(max_src_id);
        }
    }

    // 7b. AnvilWrite inceleme/başvuru meta verisi (`docProps/anvil_meta.json`: yer imleri, değişiklik izleme, çapraz başvurular, yorum çözüldü durumu)
    if let Some(meta_json) = read_zip_string_limited(
        &mut archive,
        "docProps/anvil_meta.json",
        &mut total_decompressed,
    )? {
        if let Ok(meta) = serde_json::from_str::<AnvilMetaPart>(&meta_json) {
            let max_idx = doc.blocks.len().saturating_sub(1);
            for mut bm in meta.bookmarks {
                bm.id = doc.alloc_id();
                bm.block_index = bm.block_index.min(max_idx);
                doc.bookmarks.push(bm);
            }
            for mut tc in meta.tracked_changes {
                tc.id = doc.alloc_id();
                tc.block_index = tc.block_index.min(max_idx);
                tc.paragraph_id = doc
                    .blocks
                    .get(tc.block_index)
                    .and_then(|b| b.as_paragraph())
                    .map(|p| p.id)
                    .unwrap_or(0);
                doc.tracked_changes.push(tc);
            }
            let block_id_at = |idx: usize, blocks: &[Block]| -> Option<u64> {
                match blocks.get(idx)? {
                    Block::Paragraph(p) => Some(p.id),
                    Block::Table(t) => Some(t.id),
                    Block::Image(im) => Some(im.id),
                    Block::Callout(cb) => Some(cb.id),
                    Block::Chart(ch) => Some(ch.id),
                    Block::Equation(eq) => Some(eq.id),
                    Block::Shape(sh) => Some(sh.id),
                    Block::PageBreak | Block::HorizontalRule => None,
                }
            };
            for (ci, mut cr) in meta.cross_refs.into_iter().enumerate() {
                cr.id = doc.alloc_id();
                if let Some(Some(t_idx)) = meta.cross_ref_target_indices.get(ci) {
                    if let Some(new_bid) = block_id_at(*t_idx, &doc.blocks) {
                        cr.target_block_id = new_bid;
                    }
                }
                doc.cross_refs.push(cr);
            }
            for (ci, resolved) in meta.comment_resolved.into_iter().enumerate() {
                if let Some(c) = doc.comments.get_mut(ci) {
                    c.resolved = resolved;
                }
            }
            doc.track_changes_enabled = meta.track_changes_enabled;
            doc.read_only = meta.read_only;
            doc.auto_number_headings = meta.auto_number_headings;
        }
    }

    doc.ensure_non_empty();
    Ok(doc)
}

fn parse_notes_xml(xml: &str, item_tag: &str) -> HashMap<String, String> {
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
                if tag == item_tag {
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
                } else if tag == item_tag {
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

fn parse_comments_xml(xml: &str, comment_anchors: &HashMap<String, u64>, doc: &mut Document) {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut cur_cid = String::new();
    let mut cur_author = String::new();
    let mut cur_date = String::new();
    let mut cur_text = String::new();
    let mut in_comment = false;
    let mut in_t = false;
    let first_pid = doc
        .blocks
        .iter()
        .find_map(|b| b.as_paragraph().map(|p| p.id))
        .unwrap_or(1);

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = local_name_str(e.name().as_ref());
                if tag == "comment" {
                    in_comment = true;
                    cur_cid = get_attr(&e, "id").unwrap_or_default();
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
                    let target_pid = comment_anchors
                        .get(&cur_cid)
                        .copied()
                        .unwrap_or(first_pid);
                    doc.comments.push(DocumentComment {
                        id,
                        paragraph_id: target_pid,
                        author: std::mem::take(&mut cur_author),
                        date: std::mem::take(&mut cur_date),
                        text: std::mem::take(&mut cur_text),
                        resolved: false,
                    });
                    cur_cid.clear();
                    in_comment = false;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
}

fn read_zip_string_limited<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
    total_decompressed: &mut u64,
) -> Result<Option<String>, IoError> {
    let entry = match archive.by_name(name) {
        Ok(e) => e,
        Err(ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(IoError::Zip(e)),
    };
    let bytes = read_zip_entry_limited(
        entry,
        name,
        total_decompressed,
        MAX_ZIP_ENTRY_BYTES,
        MAX_ZIP_TOTAL_BYTES,
    )?;
    let s = String::from_utf8(bytes)
        .unwrap_or_else(|err| String::from_utf8_lossy(err.as_bytes()).into_owned());
    Ok(Some(s))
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

fn parse_numbering(xml: &str) -> HashMap<(String, u8), ListKind> {
    let mut abstract_kinds: HashMap<(String, u8), ListKind> = HashMap::new();
    let mut num_to_abstract: HashMap<String, String> = HashMap::new();

    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut cur_abstract: Option<String> = None;
    let mut cur_ilvl: u8 = 0;
    let mut cur_num: Option<String> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = local_name_str(e.name().as_ref());
                if tag == "abstractNum" {
                    cur_abstract = get_attr(&e, "abstractNumId");
                    cur_ilvl = 0;
                } else if tag == "lvl" {
                    cur_ilvl = get_attr(&e, "ilvl")
                        .and_then(|s| s.parse::<u8>().ok())
                        .unwrap_or(0);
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
                        abstract_kinds
                            .entry((abs_id.clone(), cur_ilvl))
                            .or_insert(kind);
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
                        abstract_kinds
                            .entry((abs_id.clone(), cur_ilvl))
                            .or_insert(kind);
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
                    cur_ilvl = 0;
                } else if tag == "lvl" {
                    cur_ilvl = 0;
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
        for ((a_id, ilvl), &kind) in &abstract_kinds {
            if a_id == &abs_id {
                out.insert((num_id.clone(), *ilvl), kind);
            }
        }
    }
    out
}

/// Üstbilgi/altbilgi XML'inden metni (`PAGE` -> `{{SAYFA}}`, `NUMPAGES` -> `{{TOPLAM_SAYFA}}`),
/// sayfa alanı varlığını ve isteğe bağlı gömülü filigran üstverisini çıkarır.
fn extract_hf_content(xml: &str) -> (String, bool, Option<Watermark>) {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut in_t = false;
    let mut in_instr = false;
    let mut fld_simple_depth = 0usize;
    let mut in_complex_field = false;
    let mut complex_instr = String::new();
    let mut saw_page_field = false;
    let mut watermark: Option<Watermark> = None;
    let mut out = String::new();

    let map_instr_token = |instr: &str, out: &mut String, saw_page: &mut bool| {
        if let Some(cmd) = instr.split_whitespace().next() {
            if cmd.eq_ignore_ascii_case("PAGE") {
                out.push_str("{{SAYFA}}");
                *saw_page = true;
            } else if cmd.eq_ignore_ascii_case("NUMPAGES") {
                out.push_str("{{TOPLAM_SAYFA}}");
            }
        }
    };

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Comment(c)) => {
                if watermark.is_none() {
                    if let Ok(raw) = std::str::from_utf8(c.as_ref()) {
                        if let Some(json_str) = raw.trim().strip_prefix("anvil-watermark:") {
                            if let Ok(wm) = serde_json::from_str::<Watermark>(json_str.trim()) {
                                watermark = Some(wm);
                            }
                        }
                    }
                }
            }
            Ok(Event::Start(e)) => {
                let ln = local_name_str(e.name().as_ref());
                if ln == "fldSimple" {
                    if fld_simple_depth == 0 {
                        if let Some(instr) = get_attr(&e, "instr") {
                            map_instr_token(&instr, &mut out, &mut saw_page_field);
                        }
                    }
                    fld_simple_depth += 1;
                } else if ln == "instrText" && in_complex_field {
                    in_instr = true;
                } else if ln == "t" && fld_simple_depth == 0 && !in_complex_field {
                    in_t = true;
                } else if ln == "textpath" && watermark.is_none() {
                    if let Some(s) = get_attr(&e, "string") {
                        let trimmed = s.trim();
                        if !trimmed.is_empty() {
                            watermark = Some(Watermark::preset(trimmed));
                        }
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                let ln = local_name_str(e.name().as_ref());
                if ln == "fldSimple" && fld_simple_depth == 0 {
                    if let Some(instr) = get_attr(&e, "instr") {
                        map_instr_token(&instr, &mut out, &mut saw_page_field);
                    }
                } else if ln == "fldChar" {
                    if let Some(ft) = get_attr(&e, "fldCharType") {
                        if ft == "begin" {
                            in_complex_field = true;
                            complex_instr.clear();
                        } else if ft == "end" {
                            if in_complex_field {
                                map_instr_token(&complex_instr, &mut out, &mut saw_page_field);
                            }
                            in_complex_field = false;
                            in_instr = false;
                            complex_instr.clear();
                        }
                    }
                } else if ln == "textpath" && watermark.is_none() {
                    if let Some(s) = get_attr(&e, "string") {
                        let trimmed = s.trim();
                        if !trimmed.is_empty() {
                            watermark = Some(Watermark::preset(trimmed));
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                let ln = local_name_str(e.name().as_ref());
                if ln == "fldSimple" {
                    fld_simple_depth = fld_simple_depth.saturating_sub(1);
                } else if ln == "instrText" {
                    in_instr = false;
                } else if ln == "t" {
                    in_t = false;
                }
            }
            Ok(Event::Text(t)) => {
                if in_instr && in_complex_field {
                    if let Ok(s) = t.unescape() {
                        complex_instr.push_str(&s);
                    }
                } else if in_t && fld_simple_depth == 0 && !in_complex_field {
                    if let Ok(s) = t.unescape() {
                        out.push_str(&s);
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    (out.trim().to_string(), saw_page_field, watermark)
}

#[derive(Clone, Debug)]
struct ParsedDrawing {
    rid: Option<String>,
    ext: Option<(f32, f32)>,
    is_anchor: bool,
    pos_x_pt: f32,
    pos_y_pt: f32,
    flip_h: bool,
    flip_v: bool,
    rot_deg: u16,
    border_style: ImageBorderStyle,
    border_color: ColorRgb,
    drop_shadow: bool,
    corner_radius: f32,
}

impl Default for ParsedDrawing {
    fn default() -> Self {
        Self {
            rid: None,
            ext: None,
            is_anchor: false,
            pos_x_pt: 72.0,
            pos_y_pt: 120.0,
            flip_h: false,
            flip_v: false,
            rot_deg: 0,
            border_style: ImageBorderStyle::None,
            border_color: ColorRgb::new(51, 65, 85),
            drop_shadow: false,
            corner_radius: 0.0,
        }
    }
}

struct TableFrame {
    table: TableBlock,
    cur_row: Option<Vec<TableCell>>,
    cur_cell: Option<TableCell>,
    cur_cell_vmerge_cont: bool,
    in_tcpr: bool,
    grid_col_twips: Vec<f32>,
}

struct ParaFrame {
    para: Paragraph,
    num_id: Option<String>,
    in_ppr: bool,
    in_r: bool,
    in_rpr: bool,
    in_t: bool,
    in_math: bool,
    cur_math_text: String,
    active_hyperlink: Option<String>,
    cur_run_text: String,
    cur_run_style: TextStyle,
    para_saw_page_break: bool,
    drawings: Vec<ParsedDrawing>,
    active_drawing: Option<ParsedDrawing>,
    in_pos_h: bool,
    in_pos_v: bool,
    in_pos_offset: bool,
    in_pic_ln: bool,
}

impl ParaFrame {
    fn new(id: u64) -> Self {
        let mut p = Paragraph::new(id);
        p.runs.clear();
        Self {
            para: p,
            num_id: None,
            in_ppr: false,
            in_r: false,
            in_rpr: false,
            in_t: false,
            in_math: false,
            cur_math_text: String::new(),
            active_hyperlink: None,
            cur_run_text: String::new(),
            cur_run_style: TextStyle::default(),
            para_saw_page_break: false,
            drawings: Vec::new(),
            active_drawing: None,
            in_pos_h: false,
            in_pos_v: false,
            in_pos_offset: false,
            in_pic_ln: false,
        }
    }

    fn ensure_drawing_mut(&mut self) -> &mut ParsedDrawing {
        if self.active_drawing.is_none() {
            self.active_drawing = Some(ParsedDrawing::default());
        }
        self.active_drawing.as_mut().unwrap()
    }
}

fn flatten_table_to_text(tbl: &TableBlock) -> String {
    let mut lines = Vec::with_capacity(tbl.rows.len());
    for row in &tbl.rows {
        let cells: Vec<&str> = row
            .iter()
            .filter(|c| !c.merged_hidden)
            .map(|c| c.text.trim())
            .filter(|s| !s.is_empty())
            .collect();
        if !cells.is_empty() {
            lines.push(cells.join(" | "));
        }
    }
    lines.join("\n")
}

fn emit_drawings_for_para(
    drawings: Vec<ParsedDrawing>,
    p_align: Alignment,
    rels: &HashMap<String, String>,
    media_files: &HashMap<String, Arc<Vec<u8>>>,
    doc: &mut Document,
    out_blocks: &mut Vec<Block>,
) {
    for d in drawings {
        let Some(rid) = d.rid else {
            continue;
        };
        let Some(target) = rels.get(&rid) else {
            continue;
        };
        let Some(bytes) = media_files.get(target) else {
            continue;
        };
        let (w_pt, h_pt) = d.ext.unwrap_or((240.0, 160.0));
        let filename = target
            .rsplit('/')
            .next()
            .unwrap_or("image.png")
            .to_string();
        let lower = filename.to_ascii_lowercase();
        let mime = if lower.ends_with(".jpg") || lower.ends_with(".jpeg") || lower.ends_with(".jfif") {
            "image/jpeg".to_string()
        } else if lower.ends_with(".gif") {
            "image/gif".to_string()
        } else if lower.ends_with(".webp") {
            "image/webp".to_string()
        } else if lower.ends_with(".bmp") {
            "image/bmp".to_string()
        } else if lower.ends_with(".tif") || lower.ends_with(".tiff") {
            "image/tiff".to_string()
        } else if lower.ends_with(".ico") {
            "image/x-icon".to_string()
        } else if lower.ends_with(".png") {
            "image/png".to_string()
        } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            "image/jpeg".to_string()
        } else if bytes.len() >= 6 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
            "image/gif".to_string()
        } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            "image/webp".to_string()
        } else if bytes.starts_with(b"BM") {
            "image/bmp".to_string()
        } else if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
            "image/tiff".to_string()
        } else if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
            "image/x-icon".to_string()
        } else {
            "image/png".to_string()
        };
        let id = doc.alloc_id();
        out_blocks.push(Block::Image(ImageBlock {
            id,
            filename,
            mime,
            bytes: Arc::clone(bytes),
            width_pt: w_pt.clamp(36.0, 520.0),
            height_pt: h_pt.clamp(24.0, 680.0),
            alignment: p_align,
            caption: String::new(),
            position_mode: if d.is_anchor {
                ImagePositionMode::FreeFloating
            } else {
                ImagePositionMode::Inline
            },
            pos_x_pt: d.pos_x_pt,
            pos_y_pt: d.pos_y_pt,
            lock_aspect: true,
            border_style: d.border_style,
            border_color: d.border_color,
            corner_radius_pt: d.corner_radius,
            drop_shadow: d.drop_shadow,
            flip_horizontal: d.flip_h,
            flip_vertical: d.flip_v,
            rotation_deg: d.rot_deg,
            opacity: 1.0,
        }));
    }
}

#[allow(clippy::too_many_arguments)]
fn parse_document_xml(
    xml: &str,
    rels: &HashMap<String, String>,
    numbering_map: &HashMap<(String, u8), ListKind>,
    media_files: &HashMap<String, Arc<Vec<u8>>>,
    footnotes_map: &HashMap<String, String>,
    endnotes_map: &HashMap<String, String>,
    referenced_fn_ids: &mut Vec<(u64, String)>,
    referenced_en_ids: &mut Vec<(u64, String)>,
    comment_anchors: &mut HashMap<String, u64>,
    doc: &mut Document,
) -> Result<(), IoError> {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();

    let mut in_sectpr = false;
    let mut table_stack: Vec<TableFrame> = Vec::new();
    let mut para_stack: Vec<ParaFrame> = Vec::new();
    let mut cur_pf: Option<ParaFrame> = None;
    let mut txbx_depth: usize = 0;
    let mut deferred_txbx_blocks: Vec<Block> = Vec::new();
    let mut pending_comment_ids: Vec<String> = Vec::new();

    // `<mc:Fallback>` ve izlenen değişiklik geçmişi (`pPrChange`, `rPrChange`, `tblPrChange`, `sectPrChange`, `del`) bloklarını atla
    let mut fallback_depth: usize = 0;
    let mut skip_change_depth: usize = 0;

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
                if skip_change_depth > 0 {
                    skip_change_depth += 1;
                    buf.clear();
                    continue;
                }
                if matches!(
                    tag.as_str(),
                    "pPrChange" | "rPrChange" | "tblPrChange" | "sectPrChange" | "del" | "moveFrom"
                ) {
                    skip_change_depth = 1;
                    buf.clear();
                    continue;
                }
                match tag.as_str() {
                    "txbxContent" => {
                        txbx_depth += 1;
                    }
                    "tbl" => {
                        let id = doc.alloc_id();
                        table_stack.push(TableFrame {
                            table: TableBlock {
                                id,
                                rows: Vec::new(),
                                header_row: false,
                                show_borders: true,
                                caption: String::new(),
                                linked_grid_source: None,
                                col_widths_pct: Vec::new(),
                            },
                            cur_row: None,
                            cur_cell: None,
                            cur_cell_vmerge_cont: false,
                            in_tcpr: false,
                            grid_col_twips: Vec::new(),
                        });
                    }
                    "tr" => {
                        if let Some(tf) = table_stack.last_mut() {
                            tf.cur_row = Some(Vec::new());
                        }
                    }
                    "tc" => {
                        if let Some(tf) = table_stack.last_mut() {
                            if tf.cur_row.is_some() {
                                tf.cur_cell = Some(TableCell::default());
                                tf.cur_cell_vmerge_cont = false;
                            }
                        }
                    }
                    "tcPr" => {
                        if let Some(tf) = table_stack.last_mut() {
                            if tf.cur_cell.is_some() {
                                tf.in_tcpr = true;
                            }
                        }
                    }
                    "commentRangeStart" | "commentReference" => {
                        if let Some(cid) = get_attr(&e, "id") {
                            if let Some(pf) = cur_pf.as_ref() {
                                comment_anchors.entry(cid).or_insert(pf.para.id);
                            } else {
                                pending_comment_ids.push(cid);
                            }
                        }
                    }
                    "oMath" | "oMathPara" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            pf.in_math = true;
                            pf.cur_math_text.clear();
                        }
                    }
                    "p" => {
                        if let Some(outer) = cur_pf.take() {
                            para_stack.push(outer);
                        }
                        let id = doc.alloc_id();
                        for cid in pending_comment_ids.drain(..) {
                            comment_anchors.entry(cid).or_insert(id);
                        }
                        cur_pf = Some(ParaFrame::new(id));
                    }
                    "pPr" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            pf.in_ppr = true;
                        }
                    }
                    "r" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            pf.in_r = true;
                            pf.cur_run_text.clear();
                            let mut st = TextStyle::with_defaults(
                                doc.default_font.clone(),
                                doc.default_font_size,
                            );
                            if pf.para.style != ParagraphStyle::Normal {
                                st.font_size = pf.para.style.default_font_size();
                                st.bold = pf.para.style.default_bold();
                                st.italic = pf.para.style.default_italic();
                                st.color = pf.para.style.default_color();
                            }
                            st.hyperlink = pf.active_hyperlink.clone();
                            pf.cur_run_style = st;
                        }
                    }
                    "rPr" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            if pf.in_r {
                                pf.in_rpr = true;
                            }
                        }
                    }
                    "t" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            if pf.in_r || pf.in_math {
                                pf.in_t = true;
                            }
                        }
                    }
                    "hyperlink" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            if let Some(rid) = get_attr(&e, "id") {
                                pf.active_hyperlink = rels.get(&rid).cloned();
                            }
                        }
                    }
                    "drawing" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            if pf.in_r {
                                pf.active_drawing = Some(ParsedDrawing::default());
                            }
                        }
                    }
                    "anchor" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            if pf.in_r {
                                pf.ensure_drawing_mut().is_anchor = true;
                            }
                        }
                    }
                    "positionH" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            if pf.in_r {
                                pf.in_pos_h = true;
                            }
                        }
                    }
                    "positionV" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            if pf.in_r {
                                pf.in_pos_v = true;
                            }
                        }
                    }
                    "posOffset" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            if pf.in_r && (pf.in_pos_h || pf.in_pos_v) {
                                pf.in_pos_offset = true;
                            }
                        }
                    }
                    "xfrm" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            if pf.in_r {
                                let drw = pf.ensure_drawing_mut();
                                if get_attr(&e, "flipH").as_deref() == Some("1") {
                                    drw.flip_h = true;
                                }
                                if get_attr(&e, "flipV").as_deref() == Some("1") {
                                    drw.flip_v = true;
                                }
                                if let Some(rot) =
                                    get_attr(&e, "rot").and_then(|s| s.parse::<u64>().ok())
                                {
                                    drw.rot_deg = ((rot / 60_000) % 360) as u16;
                                }
                            }
                        }
                    }
                    "extent" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            if pf.in_r {
                                if let (Some(cx), Some(cy)) = (
                                    parse_finite_f64(&e, "cx"),
                                    parse_finite_f64(&e, "cy"),
                                ) {
                                    pf.ensure_drawing_mut().ext =
                                        Some(((cx / 12700.0) as f32, (cy / 12700.0) as f32));
                                }
                            }
                        }
                    }
                    "blip" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            if pf.in_r {
                                if let Some(rid) = get_attr(&e, "embed") {
                                    pf.ensure_drawing_mut().rid = Some(rid);
                                }
                            }
                        }
                    }
                    "ln" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            if pf.in_r {
                                pf.in_pic_ln = true;
                                let w_pt = parse_finite_f64(&e, "w")
                                    .map(|emu| (emu / 12700.0) as f32)
                                    .unwrap_or(1.5);
                                pf.ensure_drawing_mut().border_style = if w_pt >= 3.8 {
                                    ImageBorderStyle::Thick
                                } else if w_pt >= 2.0 {
                                    ImageBorderStyle::Medium
                                } else {
                                    ImageBorderStyle::Thin
                                };
                            }
                        }
                    }
                    "srgbClr" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            if pf.in_pic_ln {
                                if let Some(val) =
                                    get_attr(&e, "val").and_then(|v| ColorRgb::from_hex(&v))
                                {
                                    pf.ensure_drawing_mut().border_color = val;
                                }
                            }
                        }
                    }
                    "outerShdw" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            if pf.in_r {
                                pf.ensure_drawing_mut().drop_shadow = true;
                            }
                        }
                    }
                    "prstGeom" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            if pf.in_r && get_attr(&e, "prst").as_deref() == Some("roundRect") {
                                pf.ensure_drawing_mut().corner_radius = 8.0;
                            }
                        }
                    }
                    "background" => {
                        if let Some(col) = get_attr(&e, "color") {
                            doc.page_setup.page_color = ColorRgb::from_hex(&col);
                        }
                    }
                    "sectPr" => in_sectpr = true,
                    _ => {
                        if let Some(tf) = table_stack.last_mut().filter(|t| t.in_tcpr) {
                            apply_tcpr_element(&tag, &e, tf);
                        } else if let Some(pf) = cur_pf.as_mut().filter(|p| p.in_ppr) {
                            apply_ppr_element(&tag, &e, pf);
                        } else if let Some(pf) = cur_pf.as_mut().filter(|p| p.in_rpr) {
                            apply_rpr_element(&tag, &e, &mut pf.cur_run_style);
                        } else if in_sectpr {
                            apply_sectpr_element(&tag, &e, &mut doc.page_setup);
                        }
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                if fallback_depth > 0 || skip_change_depth > 0 {
                    buf.clear();
                    continue;
                }
                let tag = local_name_str(e.name().as_ref());
                if matches!(
                    tag.as_str(),
                    "pPrChange" | "rPrChange" | "tblPrChange" | "sectPrChange" | "del" | "moveFrom"
                ) {
                    buf.clear();
                    continue;
                }
                if tag == "commentRangeStart" || tag == "commentReference" {
                    if let Some(cid) = get_attr(&e, "id") {
                        if let Some(pf) = cur_pf.as_ref() {
                            comment_anchors.entry(cid).or_insert(pf.para.id);
                        } else {
                            pending_comment_ids.push(cid);
                        }
                    }
                } else if tag == "p" {
                    if let Some(cell) =
                        table_stack.last_mut().and_then(|tf| tf.cur_cell.as_mut())
                    {
                        if !cell.text.is_empty() {
                            cell.text.push('\n');
                        }
                    } else if cur_pf.is_none() && para_stack.is_empty() {
                        let id = doc.alloc_id();
                        for cid in pending_comment_ids.drain(..) {
                            comment_anchors.entry(cid).or_insert(id);
                        }
                        let st = TextStyle::with_defaults(
                            doc.default_font.clone(),
                            doc.default_font_size,
                        );
                        let empty_para = Paragraph::with_text(id, "", st);
                        if txbx_depth > 0 {
                            deferred_txbx_blocks.push(Block::Paragraph(empty_para));
                        } else {
                            doc.blocks.push(Block::Paragraph(empty_para));
                        }
                    }
                } else if tag == "gridCol" {
                    if let Some(tf) = table_stack.last_mut() {
                        if let Some(w_val) = parse_finite_f64(&e, "w") {
                            if w_val > 10.0 {
                                tf.grid_col_twips.push(w_val as f32);
                            }
                        }
                    }
                } else if tag == "tblHeader" {
                    if let Some(tf) = table_stack.last_mut() {
                        tf.table.header_row = true;
                    }
                } else if let Some(tf) = table_stack.last_mut().filter(|t| t.in_tcpr) {
                    apply_tcpr_element(&tag, &e, tf);
                } else if let Some(pf) = cur_pf.as_mut().filter(|p| p.in_ppr) {
                    apply_ppr_element(&tag, &e, pf);
                } else if let Some(pf) = cur_pf.as_mut().filter(|p| p.in_rpr) {
                    apply_rpr_element(&tag, &e, &mut pf.cur_run_style);
                } else if in_sectpr {
                    apply_sectpr_element(&tag, &e, &mut doc.page_setup);
                } else if tag == "background" {
                    if let Some(col) = get_attr(&e, "color") {
                        doc.page_setup.page_color = ColorRgb::from_hex(&col);
                    }
                } else if let Some(pf) = cur_pf.as_mut().filter(|p| p.in_r) {
                    if tag == "br" {
                        match get_attr(&e, "type").as_deref() {
                            Some("page") => pf.para_saw_page_break = true,
                            Some("column") => {
                                pf.para.column_break_before = true;
                            }
                            _ => pf.cur_run_text.push('\n'),
                        }
                    } else if tag == "tab" {
                        pf.cur_run_text.push('\t');
                    } else if tag == "footnoteReference" {
                        if let Some(fn_id) = get_attr(&e, "id") {
                            if footnotes_map.contains_key(&fn_id) {
                                if !pf.cur_run_text.is_empty() {
                                    pf.para.runs.push(TextRun::new(
                                        std::mem::take(&mut pf.cur_run_text),
                                        pf.cur_run_style.clone(),
                                    ));
                                }
                                referenced_fn_ids.push((pf.para.id, fn_id));
                                let num = referenced_fn_ids.len();
                                let mut fn_st = pf.para.primary_style();
                                fn_st.superscript = true;
                                fn_st.color = Some(ColorRgb::WORD_BLUE);
                                pf.para.runs.push(TextRun::new(format!("[{}]", num), fn_st));
                            }
                        }
                    } else if tag == "endnoteReference" {
                        if let Some(en_id) = get_attr(&e, "id") {
                            if endnotes_map.contains_key(&en_id) {
                                if !pf.cur_run_text.is_empty() {
                                    pf.para.runs.push(TextRun::new(
                                        std::mem::take(&mut pf.cur_run_text),
                                        pf.cur_run_style.clone(),
                                    ));
                                }
                                referenced_en_ids.push((pf.para.id, en_id));
                                let num = referenced_en_ids.len();
                                let mut en_st = pf.para.primary_style();
                                en_st.superscript = true;
                                en_st.color = Some(ColorRgb::WORD_BLUE);
                                pf.para.runs.push(TextRun::new(
                                    format!("[{}]", anvilwrite_core::format_roman_lower(num)),
                                    en_st,
                                ));
                            }
                        }
                    } else if tag == "extent" {
                        if let (Some(cx), Some(cy)) = (
                            parse_finite_f64(&e, "cx"),
                            parse_finite_f64(&e, "cy"),
                        ) {
                            pf.ensure_drawing_mut().ext =
                                Some(((cx / 12700.0) as f32, (cy / 12700.0) as f32));
                        }
                    } else if tag == "blip" {
                        if let Some(rid) = get_attr(&e, "embed") {
                            pf.ensure_drawing_mut().rid = Some(rid);
                        }
                    } else if tag == "srgbClr" && pf.in_pic_ln {
                        if let Some(val) =
                            get_attr(&e, "val").and_then(|v| ColorRgb::from_hex(&v))
                        {
                            pf.ensure_drawing_mut().border_color = val;
                        }
                    } else if tag == "outerShdw" {
                        pf.ensure_drawing_mut().drop_shadow = true;
                    } else if tag == "prstGeom" {
                        if get_attr(&e, "prst").as_deref() == Some("roundRect") {
                            pf.ensure_drawing_mut().corner_radius = 8.0;
                        }
                    }
                }
            }
            Ok(Event::Text(t)) => {
                if fallback_depth > 0 || skip_change_depth > 0 {
                    buf.clear();
                    continue;
                }
                if let Some(pf) = cur_pf.as_mut() {
                    if pf.in_pos_offset {
                        if let Ok(s) = t.unescape() {
                            if let Some(emu) = s.trim().parse::<f64>().ok().filter(|v| v.is_finite()) {
                                let pt = (emu / 12700.0) as f32;
                                if pf.in_pos_h {
                                    pf.ensure_drawing_mut().pos_x_pt = pt.clamp(0.0, 540.0);
                                } else if pf.in_pos_v {
                                    pf.ensure_drawing_mut().pos_y_pt = pt.clamp(0.0, 760.0);
                                }
                            }
                        }
                    } else if pf.in_t {
                        if let Ok(s) = t.unescape() {
                            if pf.in_math {
                                pf.cur_math_text.push_str(&s);
                            } else {
                                pf.cur_run_text.push_str(&s);
                            }
                        }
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
                if skip_change_depth > 0 {
                    skip_change_depth -= 1;
                    buf.clear();
                    continue;
                }
                match tag.as_str() {
                    "txbxContent" => {
                        txbx_depth = txbx_depth.saturating_sub(1);
                    }
                    "t" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            pf.in_t = false;
                        }
                    }
                    "ln" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            pf.in_pic_ln = false;
                        }
                    }
                    "positionH" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            pf.in_pos_h = false;
                        }
                    }
                    "positionV" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            pf.in_pos_v = false;
                        }
                    }
                    "posOffset" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            pf.in_pos_offset = false;
                        }
                    }
                    "drawing" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            if let Some(d) = pf.active_drawing.take() {
                                if d.rid.is_some() {
                                    pf.drawings.push(d);
                                }
                            }
                        }
                    }
                    "rPr" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            pf.in_rpr = false;
                        }
                    }
                    "r" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            if !pf.cur_run_text.is_empty() {
                                pf.para.runs.push(TextRun::new(
                                    std::mem::take(&mut pf.cur_run_text),
                                    pf.cur_run_style.clone(),
                                ));
                            }
                            if let Some(d) = pf.active_drawing.take() {
                                if d.rid.is_some() {
                                    pf.drawings.push(d);
                                }
                            }
                            pf.in_r = false;
                        }
                    }
                    "pPr" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            if let Some(nid) = pf.num_id.take() {
                                if nid != "0" {
                                    pf.para.list_kind = numbering_map
                                        .get(&(nid.clone(), pf.para.list_level))
                                        .or_else(|| numbering_map.get(&(nid, 0)))
                                        .copied()
                                        .unwrap_or(ListKind::Bullet);
                                }
                            }
                            if pf.para.style.heading_level().is_some()
                                && pf.para.list_kind == ListKind::Numbered
                            {
                                doc.auto_number_headings = true;
                                pf.para.list_kind = ListKind::None;
                                pf.para.list_level = 0;
                            }
                            pf.in_ppr = false;
                        }
                    }
                    "tcPr" => {
                        if let Some(tf) = table_stack.last_mut() {
                            tf.in_tcpr = false;
                        }
                    }
                    "oMath" | "oMathPara" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            pf.in_math = false;
                        }
                    }
                    "hyperlink" => {
                        if let Some(pf) = cur_pf.as_mut() {
                            pf.active_hyperlink = None;
                        }
                    }
                    "sectPr" => in_sectpr = false,
                    "tc" => {
                        if let Some(tf) = table_stack.last_mut() {
                            if let (Some(row), Some(mut cell)) = (tf.cur_row.as_mut(), tf.cur_cell.take()) {
                                let c_span = cell.col_span.max(1);
                                let col_idx = row.len();
                                if tf.cur_cell_vmerge_cont {
                                    cell.merged_hidden = true;
                                    cell.col_span = 1;
                                    for pr in (0..tf.table.rows.len()).rev() {
                                        if let Some(above) = tf.table.rows[pr].get_mut(col_idx) {
                                            if !above.merged_hidden {
                                                above.row_span = above.row_span.max(1) + 1;
                                                break;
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
                            tf.cur_cell_vmerge_cont = false;
                        }
                    }
                    "tr" => {
                        if let Some(tf) = table_stack.last_mut() {
                            if let Some(row) = tf.cur_row.take() {
                                if !row.is_empty() {
                                    tf.table.rows.push(row);
                                }
                            }
                        }
                    }
                    "tbl" => {
                        if let Some(mut tf) = table_stack.pop() {
                            if !tf.table.rows.is_empty() {
                                // Düzensiz satırları en geniş sütun sayısına normalize et ve birleştirmeleri doğrula!
                                let max_cols = tf
                                    .table
                                    .rows
                                    .iter()
                                    .map(|r| r.len())
                                    .max()
                                    .unwrap_or(0);
                                for row in &mut tf.table.rows {
                                    if row.len() < max_cols {
                                        row.resize(max_cols, TableCell::default());
                                    }
                                }
                                if tf.grid_col_twips.len() == max_cols && max_cols > 0 {
                                    let sum: f32 = tf.grid_col_twips.iter().sum();
                                    if sum > 10.0 && sum.is_finite() {
                                        tf.table.col_widths_pct = tf
                                            .grid_col_twips
                                            .iter()
                                            .map(|w| (*w / sum).max(0.03))
                                            .collect();
                                    }
                                }
                                tf.table.sanitize_merges();

                                if let Some(parent_tf) = table_stack.last_mut() {
                                    // İç içe tablo: dış tabloyu asla bozma, içeriğini üst hücreye ekle
                                    let flat = flatten_table_to_text(&tf.table);
                                    if !flat.is_empty() {
                                        if let Some(cell) = parent_tf.cur_cell.as_mut() {
                                            if !cell.text.is_empty() {
                                                cell.text.push('\n');
                                            }
                                            cell.text.push_str(&flat);
                                        }
                                    }
                                } else if txbx_depth > 0 || cur_pf.is_some() {
                                    deferred_txbx_blocks.push(Block::Table(tf.table));
                                } else {
                                    doc.blocks.push(Block::Table(tf.table));
                                }
                            }
                        }
                    }
                    "p" => {
                        if let Some(mut pf) = cur_pf.take() {
                            if let Some(d) = pf.active_drawing.take() {
                                if d.rid.is_some() {
                                    pf.drawings.push(d);
                                }
                            }
                            let is_nested_para = !para_stack.is_empty();
                            if let Some(cell) =
                                table_stack.last_mut().and_then(|tf| tf.cur_cell.as_mut())
                            {
                                let txt = pf.para.plain_text();
                                if !cell.text.is_empty() && !txt.is_empty() {
                                    cell.text.push('\n');
                                }
                                cell.text.push_str(&txt);
                                cell.alignment = pf.para.alignment;
                                if pf.para.runs.iter().any(|r| r.style.bold) {
                                    cell.bold = true;
                                }
                                if is_nested_para {
                                    cur_pf = para_stack.pop();
                                }
                            } else if is_nested_para {
                                // `<w:txbxContent>` içindeki paragraf: dış paragrafı asla ezme, metni gecikmeli blok olarak koru
                                if !pf.para.plain_text().trim().is_empty() {
                                    pf.para.merge_adjacent_runs();
                                    deferred_txbx_blocks.push(Block::Paragraph(pf.para));
                                } else if !pf.drawings.is_empty() {
                                    emit_drawings_for_para(
                                        pf.drawings,
                                        pf.para.alignment,
                                        rels,
                                        media_files,
                                        doc,
                                        &mut deferred_txbx_blocks,
                                    );
                                }
                                cur_pf = para_stack.pop();
                            } else if !pf.drawings.is_empty() {
                                // Metin + birden çok görsel + isteğe bağlı sayfa sonu: hepsini sırayla koru!
                                let has_para_text = !pf.para.plain_text().trim().is_empty();
                                let p_align = pf.para.alignment;
                                if has_para_text {
                                    pf.para.merge_adjacent_runs();
                                    doc.blocks.push(Block::Paragraph(pf.para));
                                }
                                let mut img_blocks = Vec::new();
                                emit_drawings_for_para(
                                    pf.drawings,
                                    p_align,
                                    rels,
                                    media_files,
                                    doc,
                                    &mut img_blocks,
                                );
                                doc.blocks.extend(img_blocks);
                                if pf.para_saw_page_break {
                                    doc.blocks.push(Block::PageBreak);
                                }
                                if table_stack.is_empty() && !deferred_txbx_blocks.is_empty() {
                                    doc.blocks.append(&mut deferred_txbx_blocks);
                                }
                            } else if !pf.cur_math_text.trim().is_empty() && pf.para.runs.is_empty() {
                                let raw_math = std::mem::take(&mut pf.cur_math_text);
                                let cleaned = raw_math.trim();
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
                                if pf.para_saw_page_break {
                                    doc.blocks.push(Block::PageBreak);
                                }
                                if table_stack.is_empty() && !deferred_txbx_blocks.is_empty() {
                                    doc.blocks.append(&mut deferred_txbx_blocks);
                                }
                            } else {
                                // Satır içi `<m:oMath>` (metin + denklem aynı paragrafta): metni silmeden italik run olarak ekle!
                                if !pf.cur_math_text.trim().is_empty() {
                                    let math_str = pf.cur_math_text.trim().to_string();
                                    let mut mst = pf.para.primary_style();
                                    mst.italic = true;
                                    if !pf.para.plain_text().ends_with(' ') {
                                        pf.para.runs.push(TextRun::new(" ".to_string(), mst.clone()));
                                    }
                                    pf.para.runs.push(TextRun::new(math_str, mst));
                                }
                                let para_has_only_page_break =
                                    pf.para_saw_page_break && pf.para.runs.is_empty();
                                if para_has_only_page_break {
                                    doc.blocks.push(Block::PageBreak);
                                } else if pf.para.border_bottom && pf.para.is_empty() {
                                    doc.blocks.push(Block::HorizontalRule);
                                } else {
                                    if pf.para.runs.is_empty() {
                                        let mut st = TextStyle::with_defaults(
                                            doc.default_font.clone(),
                                            doc.default_font_size,
                                        );
                                        if pf.para.style != ParagraphStyle::Normal {
                                            st.font_size = pf.para.style.default_font_size();
                                            st.bold = pf.para.style.default_bold();
                                            st.italic = pf.para.style.default_italic();
                                            st.color = pf.para.style.default_color();
                                        }
                                        pf.para.runs.push(TextRun::new("", st));
                                    }
                                    pf.para.merge_adjacent_runs();
                                    doc.blocks.push(Block::Paragraph(pf.para));
                                    if pf.para_saw_page_break {
                                        doc.blocks.push(Block::PageBreak);
                                    }
                                }
                                if table_stack.is_empty() && !deferred_txbx_blocks.is_empty() {
                                    doc.blocks.append(&mut deferred_txbx_blocks);
                                }
                            }
                        }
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

    if !deferred_txbx_blocks.is_empty() {
        doc.blocks.append(&mut deferred_txbx_blocks);
    }

    Ok(())
}

fn apply_tcpr_element(
    tag: &str,
    e: &quick_xml::events::BytesStart<'_>,
    tf: &mut TableFrame,
) {
    if tag == "shd" {
        if let (Some(c), Some(fill)) = (tf.cur_cell.as_mut(), get_attr(e, "fill")) {
            if !fill.eq_ignore_ascii_case("auto") && !fill.eq_ignore_ascii_case("none") {
                c.shading = ColorRgb::from_hex(&fill);
            }
        }
    } else if tag == "gridSpan" {
        if let (Some(c), Some(n)) = (
            tf.cur_cell.as_mut(),
            get_attr(e, "val").and_then(|v| v.parse::<usize>().ok()),
        ) {
            c.col_span = n.clamp(1, 64);
        }
    } else if tag == "vMerge" && get_attr(e, "val").as_deref() != Some("restart") {
        tf.cur_cell_vmerge_cont = true;
    }
}

fn parse_finite_f32(e: &quick_xml::events::BytesStart<'_>, attr: &str) -> Option<f32> {
    get_attr(e, attr)
        .and_then(|s| s.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite())
}

fn parse_finite_f64(e: &quick_xml::events::BytesStart<'_>, attr: &str) -> Option<f64> {
    get_attr(e, attr)
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
}

fn apply_ppr_element(
    tag: &str,
    e: &quick_xml::events::BytesStart<'_>,
    pf: &mut ParaFrame,
) {
    let p = &mut pf.para;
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
            if let Some(before) = parse_finite_f32(e, "before") {
                p.space_before_pt = (before / 20.0).clamp(0.0, 144.0);
            }
            if let Some(after) = parse_finite_f32(e, "after") {
                p.space_after_pt = (after / 20.0).clamp(0.0, 144.0);
            }
            if let Some(line) = parse_finite_f32(e, "line") {
                let rule = get_attr(e, "lineRule").unwrap_or_else(|| "auto".to_string());
                if rule.eq_ignore_ascii_case("auto") {
                    p.line_spacing = (line / 240.0).clamp(0.8, 4.0);
                }
            }
        }
        "ind" => {
            if let Some(left) = parse_finite_f32(e, "left").or_else(|| parse_finite_f32(e, "start")) {
                p.indent_left_pt = (left / 20.0).clamp(0.0, 360.0);
            }
            if let Some(first) = parse_finite_f32(e, "firstLine") {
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
        "framePr" => {
            if let Some(dc) = get_attr(e, "dropCap") {
                if !dc.eq_ignore_ascii_case("none") {
                    p.drop_cap = true;
                }
            }
        }
        "ilvl" => {
            if let Some(lvl) = get_attr(e, "val").and_then(|s| s.parse::<u8>().ok()) {
                p.list_level = lvl.min(4);
            }
        }
        "numId" => {
            if let Some(nid) = get_attr(e, "val") {
                pf.num_id = Some(nid);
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
            if let Some(half_pt) = parse_finite_f32(e, "val") {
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
            if let Some(v) = parse_finite_f32(e, "top") {
                m.top_mm = (v / k).clamp(5.0, 100.0);
            }
            if let Some(v) = parse_finite_f32(e, "bottom") {
                m.bottom_mm = (v / k).clamp(5.0, 100.0);
            }
            if let Some(v) = parse_finite_f32(e, "left") {
                m.left_mm = (v / k).clamp(5.0, 100.0);
            }
            if let Some(v) = parse_finite_f32(e, "right") {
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
            if let Some(sp) = parse_finite_f32(e, "space") {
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
