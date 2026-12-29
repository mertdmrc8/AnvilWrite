//! Yüksek hızlı OOXML `.docx` yazıcı.

use std::io::{BufWriter, Cursor, Seek, Write};
use std::path::Path;

use anvilwrite_core::{
    Alignment, Block, Bookmark, ChartBlock, ChartKind, CitationSource, CitationStyle, ColorRgb,
    CrossRef, Document, EquationBlock, ImageBlock, ImageBorderStyle, ImagePositionMode,
    ListKind, Orientation, PageBorderStyle, Paragraph, ParagraphStyle, ShapeBlock, ShapeKind,
    TableBlock, TextRun, TextStyle, TrackedChange, Watermark,
};
use serde::Serialize;
use std::sync::Arc;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::{atomic_fs, IoError};

#[derive(Serialize)]
struct AnvilBibliographyPart<'a> {
    citation_style: CitationStyle,
    sources: &'a [CitationSource],
}

#[derive(Serialize)]
struct AnvilMetaPart<'a> {
    bookmarks: &'a [Bookmark],
    tracked_changes: &'a [TrackedChange],
    cross_refs: &'a [CrossRef],
    cross_ref_target_indices: Vec<Option<usize>>,
    comment_resolved: Vec<bool>,
    track_changes_enabled: bool,
    read_only: bool,
    auto_number_headings: bool,
}

/// Belgeyi tam uyumlu OOXML `.docx` dosyasına atomik olarak yazar.
pub fn write_docx(doc: &Document, path: &Path) -> Result<(), IoError> {
    let file_name = path.file_name().and_then(|s| s.to_str());
    atomic_fs::write_atomic_with(path, |file| {
        let mut writer = BufWriter::with_capacity(256 * 1024, file);
        write_docx_to_writer(doc, &mut writer, file_name)?;
        writer.flush()?;
        Ok(())
    })
}

/// Belgeyi bellek içi `.docx` bayt dizisi olarak üretir (şifreli `.awdoc` kaydı için).
pub fn write_docx_to_bytes(doc: &Document) -> Result<Vec<u8>, IoError> {
    let mut cursor = Cursor::new(Vec::with_capacity(32 * 1024));
    write_docx_to_writer(doc, &mut cursor, None)?;
    Ok(cursor.into_inner())
}

fn write_docx_to_writer<W: Write + Seek>(
    doc: &Document,
    writer: W,
    file_name: Option<&str>,
) -> Result<(), IoError> {
    let mut zip = ZipWriter::new(writer);
    let opts = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(1));

    let has_header = !doc.page_setup.header_text.trim().is_empty()
        || doc.page_setup.watermark.is_some();
    let has_footer =
        !doc.page_setup.footer_text.trim().is_empty() || doc.page_setup.show_page_numbers;
    let has_comments = !doc.comments.is_empty();
    let has_footnotes = !doc.footnotes.is_empty();
    let has_endnotes = !doc.endnotes.is_empty();
    let has_ooxml_sources = !doc.sources.is_empty();
    let has_bibliography_part =
        has_ooxml_sources || doc.citation_style != CitationStyle::Apa7;
    let has_meta_part = !doc.bookmarks.is_empty()
        || !doc.tracked_changes.is_empty()
        || !doc.cross_refs.is_empty()
        || doc.comments.iter().any(|c| c.resolved)
        || doc.track_changes_enabled
        || doc.read_only
        || doc.auto_number_headings;

    // Köprü (hyperlink), gömülü görsel ve rasterize grafik ilişkilerini önceden topla
    let mut hyperlinks: Vec<(String, String)> = Vec::new();
    // (rId, media_target, block_idx, optional_generated_png)
    let mut images: Vec<(String, String, usize, Option<Vec<u8>>)> = Vec::new();
    let mut next_rel = 10usize;
    let mut img_counter = 1usize;
    for (b_idx, block) in doc.blocks.iter().enumerate() {
        match block {
            Block::Paragraph(p) => {
                for r in &p.runs {
                    if let Some(url) = &r.style.hyperlink {
                        if !url.trim().is_empty()
                            && !hyperlinks.iter().any(|(_, existing)| existing == url)
                        {
                            hyperlinks.push((format!("rId{}", next_rel), url.clone()));
                            next_rel += 1;
                        }
                    }
                }
            }
            Block::Image(im) => {
                let (ext, transcoded_png) = prepare_docx_image(im);
                let target = format!("media/image{}.{}", img_counter, ext);
                images.push((format!("rId{}", next_rel), target, b_idx, transcoded_png));
                next_rel += 1;
                img_counter += 1;
            }
            Block::Chart(ch) => {
                let target = format!("media/image{}.png", img_counter);
                let png_bytes = rasterize_chart_png(ch);
                images.push((format!("rId{}", next_rel), target, b_idx, Some(png_bytes)));
                next_rel += 1;
                img_counter += 1;
            }
            _ => {}
        }
    }

    // 1. `[Content_Types].xml`
    zip.start_file("[Content_Types].xml", opts)?;
    zip.write_all(
        build_content_types(
            has_header,
            has_footer,
            !images.is_empty(),
            has_comments,
            has_footnotes,
            has_endnotes,
            has_bibliography_part || has_meta_part,
            has_ooxml_sources,
        )
        .as_bytes(),
    )?;

    // 2. `_rels/.rels`
    zip.start_file("_rels/.rels", opts)?;
    zip.write_all(ROOT_RELS_XML.as_bytes())?;

    // 3. `docProps/core.xml`, `docProps/app.xml` ve isteğe bağlı `docProps/anvil_bibliography.json`
    zip.start_file("docProps/core.xml", opts)?;
    zip.write_all(build_core_props(doc).as_bytes())?;
    zip.start_file("docProps/app.xml", opts)?;
    zip.write_all(APP_PROPS_XML.as_bytes())?;
    if has_bibliography_part {
        let bib_part = AnvilBibliographyPart {
            citation_style: doc.citation_style,
            sources: &doc.sources,
        };
        if let Ok(json_bytes) = serde_json::to_vec(&bib_part) {
            zip.start_file("docProps/anvil_bibliography.json", opts)?;
            zip.write_all(&json_bytes)?;
        }
    }
    if has_meta_part {
        // DOCX yazıcısının başlık/altyazı için ürettiği ekstra `<w:p>` bloklarını hesaplayarak
        // her kaynak bloğun yeniden okunduğunda alacağı gerçek indeks eşlemesini üret!
        let mut emitted_index: Vec<usize> = Vec::with_capacity(doc.blocks.len());
        let mut cur_emitted = 0usize;
        for b in &doc.blocks {
            match b {
                Block::Table(t) => {
                    let has_cap = usize::from(!t.caption.trim().is_empty());
                    emitted_index.push(cur_emitted + has_cap);
                    cur_emitted += 1 + has_cap;
                }
                Block::Image(im) => {
                    let has_cap = usize::from(!im.caption.trim().is_empty());
                    emitted_index.push(cur_emitted);
                    cur_emitted += 1 + has_cap;
                }
                Block::Chart(ch) => {
                    let has_title = usize::from(!ch.title.trim().is_empty());
                    let has_cap = usize::from(!ch.caption.trim().is_empty());
                    emitted_index.push(cur_emitted + has_title);
                    cur_emitted += 1 + has_title + has_cap;
                }
                Block::Shape(sh) => {
                    let has_title = usize::from(sh.kind == ShapeKind::ProcessSteps3);
                    emitted_index.push(cur_emitted + has_title);
                    cur_emitted += 1 + has_title;
                }
                Block::Paragraph(_)
                | Block::Callout(_)
                | Block::Equation(_)
                | Block::PageBreak
                | Block::HorizontalRule => {
                    emitted_index.push(cur_emitted);
                    cur_emitted += 1;
                }
            }
        }
        let map_idx = |orig: usize| -> usize {
            emitted_index
                .get(orig)
                .copied()
                .unwrap_or_else(|| cur_emitted.saturating_sub(1))
        };
        let block_id_of = |b: &Block| -> Option<u64> {
            match b {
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
        let remapped_bookmarks: Vec<Bookmark> = doc
            .bookmarks
            .iter()
            .cloned()
            .map(|mut bm| {
                bm.block_index = map_idx(bm.block_index);
                bm
            })
            .collect();
        let remapped_changes: Vec<TrackedChange> = doc
            .tracked_changes
            .iter()
            .cloned()
            .map(|mut tc| {
                tc.block_index = map_idx(tc.block_index);
                tc
            })
            .collect();
        let cross_ref_target_indices: Vec<Option<usize>> = doc
            .cross_refs
            .iter()
            .map(|cr| {
                doc.blocks
                    .iter()
                    .position(|b| block_id_of(b) == Some(cr.target_block_id))
                    .map(&map_idx)
            })
            .collect();
        let meta_part = AnvilMetaPart {
            bookmarks: &remapped_bookmarks,
            tracked_changes: &remapped_changes,
            cross_refs: &doc.cross_refs,
            cross_ref_target_indices,
            comment_resolved: doc.comments.iter().map(|c| c.resolved).collect(),
            track_changes_enabled: doc.track_changes_enabled,
            read_only: doc.read_only,
            auto_number_headings: doc.auto_number_headings,
        };
        if let Ok(json_bytes) = serde_json::to_vec(&meta_part) {
            zip.start_file("docProps/anvil_meta.json", opts)?;
            zip.write_all(&json_bytes)?;
        }
    }
    if has_ooxml_sources {
        zip.start_file("customXml/item1.xml", opts)?;
        zip.write_all(build_ooxml_bibliography_sources_xml(doc).as_bytes())?;
        zip.start_file("customXml/itemProps1.xml", opts)?;
        zip.write_all(CUSTOM_XML_ITEM_PROPS_XML.as_bytes())?;
        zip.start_file("customXml/_rels/item1.xml.rels", opts)?;
        zip.write_all(CUSTOM_XML_ITEM_RELS_XML.as_bytes())?;
    }

    // 4. `word/_rels/document.xml.rels`
    zip.start_file("word/_rels/document.xml.rels", opts)?;
    zip.write_all(
        build_document_rels(
            has_header,
            has_footer,
            has_comments,
            has_footnotes,
            has_endnotes,
            has_ooxml_sources,
            &hyperlinks,
            &images,
        )
        .as_bytes(),
    )?;

    // 4b. Gömülü görseller ve rasterize edilmiş grafik PNG'leri (`word/media/*`)
    let store_opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (_, target, b_idx, gen_png) in &images {
        if let Some(png) = gen_png {
            zip.start_file(format!("word/{}", target), store_opts)?;
            zip.write_all(png)?;
        } else if let Some(Block::Image(im)) = doc.blocks.get(*b_idx) {
            zip.start_file(format!("word/{}", target), store_opts)?;
            zip.write_all(&im.bytes)?;
        }
    }

    // 5. `word/styles.xml`
    zip.start_file("word/styles.xml", opts)?;
    zip.write_all(build_styles_xml(doc).as_bytes())?;

    // 6. `word/numbering.xml`
    zip.start_file("word/numbering.xml", opts)?;
    zip.write_all(NUMBERING_XML.as_bytes())?;

    // 7. İsteğe bağlı `word/header1.xml`, `word/footer1.xml` ve `word/comments.xml`
    let total_pages = doc.compute_block_page_map().1.max(1);
    if has_header {
        zip.start_file("word/header1.xml", opts)?;
        zip.write_all(
            build_header_xml(
                doc,
                &doc.page_setup.header_text,
                doc.page_setup.watermark.as_ref(),
                total_pages,
                file_name,
            )
            .as_bytes(),
        )?;
    }
    if has_footer {
        zip.start_file("word/footer1.xml", opts)?;
        zip.write_all(
            build_footer_xml(
                doc,
                &doc.page_setup.footer_text,
                doc.page_setup.show_page_numbers,
                total_pages,
                file_name,
            )
            .as_bytes(),
        )?;
    }
    if has_comments {
        zip.start_file("word/comments.xml", opts)?;
        zip.write_all(build_comments_xml(doc).as_bytes())?;
    }
    if has_footnotes {
        zip.start_file("word/footnotes.xml", opts)?;
        zip.write_all(build_footnotes_xml(doc).as_bytes())?;
    }
    if has_endnotes {
        zip.start_file("word/endnotes.xml", opts)?;
        zip.write_all(build_endnotes_xml(doc).as_bytes())?;
    }

    // 8. `word/document.xml` (doğrudan akış halinde yaz — büyük belgelerde RAM sıfıra yakın!)
    zip.start_file("word/document.xml", opts)?;
    write_document_xml(&mut zip, doc, has_header, has_footer, &hyperlinks, &images)?;

    zip.finish()?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn build_content_types(
    has_header: bool,
    has_footer: bool,
    has_images: bool,
    has_comments: bool,
    has_footnotes: bool,
    has_endnotes: bool,
    has_bibliography_part: bool,
    has_ooxml_sources: bool,
) -> String {
    let mut s = String::with_capacity(1600);
    s.push_str(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#);
    s.push_str(r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#);
    s.push_str(r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#);
    s.push_str(r#"<Default Extension="xml" ContentType="application/xml"/>"#);
    if has_bibliography_part {
        s.push_str(r#"<Default Extension="json" ContentType="application/json"/>"#);
    }
    if has_images {
        s.push_str(r#"<Default Extension="png" ContentType="image/png"/>"#);
        s.push_str(r#"<Default Extension="jpg" ContentType="image/jpeg"/>"#);
        s.push_str(r#"<Default Extension="jpeg" ContentType="image/jpeg"/>"#);
        s.push_str(r#"<Default Extension="jfif" ContentType="image/jpeg"/>"#);
        s.push_str(r#"<Default Extension="bmp" ContentType="image/bmp"/>"#);
        s.push_str(r#"<Default Extension="gif" ContentType="image/gif"/>"#);
        s.push_str(r#"<Default Extension="webp" ContentType="image/webp"/>"#);
        s.push_str(r#"<Default Extension="tif" ContentType="image/tiff"/>"#);
        s.push_str(r#"<Default Extension="tiff" ContentType="image/tiff"/>"#);
        s.push_str(r#"<Default Extension="ico" ContentType="image/x-icon"/>"#);
    }
    s.push_str(r#"<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>"#);
    s.push_str(r#"<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>"#);
    s.push_str(r#"<Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/>"#);
    if has_header {
        s.push_str(r#"<Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/>"#);
    }
    if has_footer {
        s.push_str(r#"<Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/>"#);
    }
    if has_comments {
        s.push_str(r#"<Override PartName="/word/comments.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml"/>"#);
    }
    if has_footnotes {
        s.push_str(r#"<Override PartName="/word/footnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml"/>"#);
    }
    if has_endnotes {
        s.push_str(r#"<Override PartName="/word/endnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.endnotes+xml"/>"#);
    }
    if has_ooxml_sources {
        s.push_str(r#"<Override PartName="/customXml/itemProps1.xml" ContentType="application/vnd.openxmlformats-officedocument.customXmlProperties+xml"/>"#);
    }
    s.push_str(r#"<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>"#);
    s.push_str(r#"<Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/>"#);
    s.push_str("</Types>");
    s
}

const ROOT_RELS_XML: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>"#,
    r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>"#,
    r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/>"#,
    r#"</Relationships>"#,
);

const APP_PROPS_XML: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties">"#,
    r#"<Application>AnvilWrite</Application>"#,
    r#"</Properties>"#,
);

fn build_core_props(doc: &Document) -> String {
    let mut s = String::with_capacity(512);
    s.push_str(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#);
    s.push_str(r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/">"#);
    s.push_str("<dc:title>");
    push_xml_escaped(&mut s, &doc.title);
    s.push_str("</dc:title><dc:subject>");
    push_xml_escaped(&mut s, &doc.subject);
    s.push_str("</dc:subject><dc:creator>");
    push_xml_escaped(&mut s, &doc.author);
    s.push_str("</dc:creator><cp:keywords>");
    push_xml_escaped(&mut s, &doc.keywords);
    s.push_str("</cp:keywords></cp:coreProperties>");
    s
}

const CUSTOM_XML_ITEM_PROPS_XML: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>"#,
    r#"<ds:datastoreItem ds:itemID="{A1B2C3D4-E5F6-4789-ABCD-0123456789AB}" xmlns:ds="http://schemas.openxmlformats.org/officeDocument/2006/customXml">"#,
    r#"<ds:schemaRefs><ds:schemaRef ds:uri="http://schemas.openxmlformats.org/officeDocument/2006/bibliography"/></ds:schemaRefs>"#,
    r#"</ds:datastoreItem>"#,
);

const CUSTOM_XML_ITEM_RELS_XML: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXmlProps" Target="itemProps1.xml"/>"#,
    r#"</Relationships>"#,
);

/// ISO/IEC 29500-1 §22.6 uyumlu OOXML `customXml/item1.xml` (`b:Sources`) kaynakça deposu.
/// Böylece `CITATION {source_id} \l 1055` alanları harici ofis paketlerinde canlı kaynak olarak çözümlenir.
fn build_ooxml_bibliography_sources_xml(doc: &Document) -> String {
    let (sel_style, style_name) = match doc.citation_style {
        CitationStyle::Apa7 => (r"\APASixthEditionOfficeOnline.xsl", "APA"),
        CitationStyle::Ieee => (r"\IEEE2006OfficeOnline.xsl", "IEEE"),
    };
    let mut s = String::with_capacity(1024 + doc.sources.len() * 320);
    s.push_str(r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>"#);
    s.push_str(&format!(
        r#"<b:Sources SelectedStyle="{}" StyleName="{}" xmlns:b="http://schemas.openxmlformats.org/officeDocument/2006/bibliography" xmlns="http://schemas.openxmlformats.org/officeDocument/2006/bibliography">"#,
        sel_style, style_name
    ));
    for (idx, src) in doc.sources.iter().enumerate() {
        s.push_str("<b:Source>");
        s.push_str(&format!("<b:Tag>{}</b:Tag>", src.id));
        s.push_str("<b:SourceType>Book</b:SourceType>");
        s.push_str(&format!(
            "<b:Guid>{{10550000-0000-4000-8000-{:012X}}}</b:Guid>",
            src.id.wrapping_add((idx as u64 + 1).wrapping_mul(16)) & 0x0000_FFFF_FFFF_FFFF
        ));
        s.push_str("<b:Author><b:Author>");
        let surnames = anvilwrite_core::review::parse_author_surnames(&src.author);
        if surnames.is_empty() {
            s.push_str("<b:Corporate>");
            push_xml_escaped(&mut s, src.author.trim());
            s.push_str("</b:Corporate>");
        } else {
            s.push_str("<b:NameList>");
            for sn in &surnames {
                s.push_str("<b:Person><b:Last>");
                push_xml_escaped(&mut s, sn);
                s.push_str("</b:Last></b:Person>");
            }
            s.push_str("</b:NameList>");
        }
        s.push_str("</b:Author></b:Author>");
        s.push_str("<b:Title>");
        push_xml_escaped(&mut s, src.title.trim());
        s.push_str("</b:Title>");
        if !src.year.trim().is_empty() {
            s.push_str("<b:Year>");
            push_xml_escaped(&mut s, src.year.trim());
            s.push_str("</b:Year>");
        }
        if !src.publisher.trim().is_empty() {
            s.push_str("<b:Publisher>");
            push_xml_escaped(&mut s, src.publisher.trim());
            s.push_str("</b:Publisher>");
        }
        if !src.url.trim().is_empty() {
            s.push_str("<b:URL>");
            push_xml_escaped(&mut s, src.url.trim());
            s.push_str("</b:URL>");
        }
        s.push_str("</b:Source>");
    }
    s.push_str("</b:Sources>");
    s
}

#[allow(clippy::too_many_arguments)]
fn build_document_rels(
    has_header: bool,
    has_footer: bool,
    has_comments: bool,
    has_footnotes: bool,
    has_endnotes: bool,
    has_ooxml_sources: bool,
    hyperlinks: &[(String, String)],
    images: &[(String, String, usize, Option<Vec<u8>>)],
) -> String {
    let mut s = String::with_capacity(1600);
    s.push_str(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#);
    s.push_str(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#);
    s.push_str(r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#);
    s.push_str(r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/>"#);
    if has_header {
        s.push_str(r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>"#);
    }
    if has_footer {
        s.push_str(r#"<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>"#);
    }
    if has_comments {
        s.push_str(r#"<Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/>"#);
    }
    if has_footnotes {
        s.push_str(r#"<Relationship Id="rId6" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/>"#);
    }
    if has_ooxml_sources {
        s.push_str(r#"<Relationship Id="rId7" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml" Target="../customXml/item1.xml"/>"#);
    }
    if has_endnotes {
        s.push_str(r#"<Relationship Id="rId8" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/endnotes" Target="endnotes.xml"/>"#);
    }
    for (rid, url) in hyperlinks {
        s.push_str(r#"<Relationship Id=""#);
        s.push_str(rid);
        s.push_str(r#"" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target=""#);
        push_xml_escaped(&mut s, url);
        s.push_str(r#"" TargetMode="External"/>"#);
    }
    for (rid, target, _, _) in images {
        s.push_str(r#"<Relationship Id=""#);
        s.push_str(rid);
        s.push_str(r#"" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target=""#);
        s.push_str(target);
        s.push_str(r#""/>"#);
    }
    s.push_str("</Relationships>");
    s
}

fn build_styles_xml(doc: &Document) -> String {
    let sz_half = (doc.default_font_size * 2.0).round() as u32;
    let mut s = String::with_capacity(4096);
    s.push_str(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#);
    s.push_str(r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#);
    s.push_str(r#"<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=""#);
    push_xml_escaped(&mut s, &doc.default_font);
    s.push_str(r#"" w:hAnsi=""#);
    push_xml_escaped(&mut s, &doc.default_font);
    s.push_str(r#"" w:cs=""#);
    push_xml_escaped(&mut s, &doc.default_font);
    s.push_str(&format!(
        r#""/><w:sz w:val="{}"/><w:szCs w:val="{}"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="160" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>"#,
        sz_half, sz_half
    ));

    for &ps in ParagraphStyle::ALL {
        let id = ps.ooxml_style_id();
        let def = doc.resolve_style_def(ps);
        let default_attr = if ps == ParagraphStyle::Normal {
            r#" w:default="1""#
        } else {
            ""
        };
        s.push_str(&format!(
            r#"<w:style w:type="paragraph"{} w:styleId="{}"><w:name w:val="{}"/>"#,
            default_attr, id, id
        ));
        if ps != ParagraphStyle::Normal {
            s.push_str(r#"<w:basedOn w:val="Normal"/><w:next w:val="Normal"/>"#);
        }
        s.push_str("<w:pPr>");
        s.push_str(&format!(
            r#"<w:spacing w:before="{}" w:after="{}" w:line="{}" w:lineRule="auto"/>"#,
            (def.space_before_pt * 20.0).round() as u32,
            (def.space_after_pt * 20.0).round() as u32,
            (def.line_spacing * 240.0).round() as u32
        ));
        if def.alignment != Alignment::Left {
            s.push_str(&format!(r#"<w:jc w:val="{}"/>"#, def.alignment.ooxml_val()));
        }
        if let Some(shd) = def.shading {
            s.push_str(&format!(
                r#"<w:shd w:val="clear" w:color="auto" w:fill="{}"/>"#,
                shd.to_hex()
            ));
        }
        if def.border_bottom {
            s.push_str(r#"<w:pBdr><w:bottom w:val="single" w:sz="6" w:space="4" w:color="2F5496"/></w:pBdr>"#);
        }
        if let Some(lvl) = ps.heading_level() {
            s.push_str(&format!(r#"<w:outlineLvl w:val="{}"/>"#, lvl - 1));
        }
        s.push_str("</w:pPr><w:rPr>");
        if !def.font_family.trim().is_empty() {
            s.push_str(r#"<w:rFonts w:ascii=""#);
            push_xml_escaped(&mut s, def.font_family.trim());
            s.push_str(r#"" w:hAnsi=""#);
            push_xml_escaped(&mut s, def.font_family.trim());
            s.push_str(r#"" w:cs=""#);
            push_xml_escaped(&mut s, def.font_family.trim());
            s.push_str(r#""/>"#);
        }
        if def.bold {
            s.push_str("<w:b/>");
        }
        if def.italic {
            s.push_str("<w:i/>");
        }
        if def.underline {
            s.push_str(r#"<w:u w:val="single"/>"#);
        }
        if def.all_caps {
            s.push_str("<w:caps/>");
        }
        if let Some(c) = def.color {
            s.push_str(&format!(r#"<w:color w:val="{}"/>"#, c.to_hex()));
        }
        let sh = (def.font_size * 2.0).round().max(12.0) as u32;
        s.push_str(&format!(r#"<w:sz w:val="{}"/><w:szCs w:val="{}"/>"#, sh, sh));
        s.push_str("</w:rPr></w:style>");
    }

    s.push_str("</w:styles>");
    s
}

const NUMBERING_XML: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<w:abstractNum w:abstractNumId="0">"#,
    r#"<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="•"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl>"#,
    r#"<w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="◦"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="1440" w:hanging="360"/></w:pPr></w:lvl>"#,
    r#"<w:lvl w:ilvl="2"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="▪"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="2160" w:hanging="360"/></w:pPr></w:lvl>"#,
    r#"</w:abstractNum>"#,
    r#"<w:abstractNum w:abstractNumId="1">"#,
    r#"<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl>"#,
    r#"<w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="lowerLetter"/><w:lvlText w:val="%2)"/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="1440" w:hanging="360"/></w:pPr></w:lvl>"#,
    r#"<w:lvl w:ilvl="2"><w:start w:val="1"/><w:numFmt w:val="lowerRoman"/><w:lvlText w:val="%3."/><w:lvlJc w:val="left"/><w:pPr><w:ind w:left="2160" w:hanging="360"/></w:pPr></w:lvl>"#,
    r#"</w:abstractNum>"#,
    r#"<w:abstractNum w:abstractNumId="2">"#,
    r#"<w:multiLevelType w:val="multilevel"/>"#,
    r#"<w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:suff w:val="space"/><w:lvlText w:val="%1."/><w:lvlJc w:val="left"/></w:lvl>"#,
    r#"<w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:suff w:val="space"/><w:lvlText w:val="%1.%2."/><w:lvlJc w:val="left"/></w:lvl>"#,
    r#"<w:lvl w:ilvl="2"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:suff w:val="space"/><w:lvlText w:val="%1.%2.%3."/><w:lvlJc w:val="left"/></w:lvl>"#,
    r#"<w:lvl w:ilvl="3"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:suff w:val="space"/><w:lvlText w:val="%1.%2.%3.%4."/><w:lvlJc w:val="left"/></w:lvl>"#,
    r#"<w:lvl w:ilvl="4"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:suff w:val="space"/><w:lvlText w:val="%1.%2.%3.%4.%5."/><w:lvlJc w:val="left"/></w:lvl>"#,
    r#"<w:lvl w:ilvl="5"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:suff w:val="space"/><w:lvlText w:val="%1.%2.%3.%4.%5.%6."/><w:lvlJc w:val="left"/></w:lvl>"#,
    r#"</w:abstractNum>"#,
    r#"<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#,
    r#"<w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>"#,
    r#"<w:num w:numId="3"><w:abstractNumId w:val="2"/></w:num>"#,
    r#"</w:numbering>"#,
);

fn write_hf_template_runs_xml(
    s: &mut String,
    doc: &Document,
    template: &str,
    total_pages: usize,
    file_name: Option<&str>,
) {
    // Önce statik tokenları ({{TARIH}}, {{BASLIK}}, {{YAZAR}}, {{DOSYA}}) çöz,
    // {{SAYFA}}/{{PAGE}} ve {{TOPLAM_SAYFA}}/{{TOTAL_PAGES}} alanlarını yerel OOXML alan koduna çevir!
    let mut rest = template
        .replace("{{PAGE}}", "{{SAYFA}}")
        .replace("{{TOTAL_PAGES}}", "{{TOPLAM_SAYFA}}");
    // Statik alanları (sayfa tokenlarına dokunmadan) çözümle
    let resolved_static = {
        let placeholder_p = "\u{E000}SAYFA\u{E000}";
        let placeholder_t = "\u{E000}TOPLAM\u{E000}";
        let masked = rest
            .replace("{{SAYFA}}", placeholder_p)
            .replace("{{TOPLAM_SAYFA}}", placeholder_t);
        doc.resolve_header_footer_tokens(&masked, 1, total_pages, file_name)
            .replace(placeholder_p, "{{SAYFA}}")
            .replace(placeholder_t, "{{TOPLAM_SAYFA}}")
    };
    rest = resolved_static;

    while !rest.is_empty() {
        let pos_p = rest.find("{{SAYFA}}");
        let pos_t = rest.find("{{TOPLAM_SAYFA}}");
        let next = match (pos_p, pos_t) {
            (Some(a), Some(b)) => {
                if a <= b {
                    Some((a, "{{SAYFA}}", " PAGE ", "1".to_string()))
                } else {
                    Some((b, "{{TOPLAM_SAYFA}}", " NUMPAGES ", total_pages.to_string()))
                }
            }
            (Some(a), None) => Some((a, "{{SAYFA}}", " PAGE ", "1".to_string())),
            (None, Some(b)) => Some((b, "{{TOPLAM_SAYFA}}", " NUMPAGES ", total_pages.to_string())),
            (None, None) => None,
        };
        if let Some((idx, tok, instr, fallback)) = next {
            let prefix = &rest[..idx];
            if !prefix.is_empty() {
                s.push_str(r#"<w:r><w:rPr><w:color w:val="7F7F7F"/><w:sz w:val="18"/></w:rPr><w:t xml:space="preserve">"#);
                push_xml_escaped(s, prefix);
                s.push_str("</w:t></w:r>");
            }
            s.push_str(&format!(
                r#"<w:fldSimple w:instr="{}"><w:r><w:rPr><w:color w:val="7F7F7F"/><w:sz w:val="18"/></w:rPr><w:t>{}</w:t></w:r></w:fldSimple>"#,
                instr, fallback
            ));
            rest = rest[idx + tok.len()..].to_string();
        } else {
            s.push_str(r#"<w:r><w:rPr><w:color w:val="7F7F7F"/><w:sz w:val="18"/></w:rPr><w:t xml:space="preserve">"#);
            push_xml_escaped(s, &rest);
            s.push_str("</w:t></w:r>");
            break;
        }
    }
}

fn prepare_docx_image(im: &ImageBlock) -> (&'static str, Option<Vec<u8>>) {
    let bytes = &im.bytes;
    let is_png = bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n";
    let is_jpeg = bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF;
    let is_gif = bytes.len() >= 6 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a");
    let is_webp = bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP";
    if is_png {
        return ("png", None);
    }
    if is_jpeg {
        return ("jpg", None);
    }
    if is_gif {
        return ("gif", None);
    }
    if is_webp {
        return ("webp", None);
    }
    // BMP / TIFF / ICO ve diğer ham biçimler en geniş DOCX okuyucu uyumluluğu için kayıpsız PNG'ye dönüştürülür.
    if let Ok(img) = image::load_from_memory(bytes) {
        let mut png_buf = Cursor::new(Vec::new());
        if img.write_to(&mut png_buf, image::ImageFormat::Png).is_ok() {
            return ("png", Some(png_buf.into_inner()));
        }
    }
    let low_mime = im.mime.to_ascii_lowercase();
    if low_mime.contains("gif") {
        return ("gif", None);
    }
    if low_mime.contains("webp") {
        return ("webp", None);
    }
    if low_mime.contains("bmp") {
        return ("bmp", None);
    }
    if low_mime.contains("tiff") {
        return ("tiff", None);
    }
    if low_mime.contains("icon") {
        return ("ico", None);
    }
    (im.extension(), None)
}

fn build_header_xml(
    doc: &Document,
    text: &str,
    watermark: Option<&Watermark>,
    total_pages: usize,
    file_name: Option<&str>,
) -> String {
    let mut s = String::with_capacity(512);
    s.push_str(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#);
    s.push_str(r#"<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#);
    if let Some(wm) = watermark {
        if let Ok(json) = serde_json::to_string(wm) {
            let xml_safe = json.replace("--", r"\u002d\u002d");
            s.push_str("<!--anvil-watermark:");
            s.push_str(&xml_safe);
            s.push_str("-->");
        }
    }
    s.push_str(r#"<w:p><w:pPr><w:jc w:val="right"/></w:pPr>"#);
    if !text.trim().is_empty() {
        write_hf_template_runs_xml(&mut s, doc, text, total_pages, file_name);
    }
    s.push_str("</w:p></w:hdr>");
    s
}

fn build_footer_xml(
    doc: &Document,
    text: &str,
    show_page_numbers: bool,
    total_pages: usize,
    file_name: Option<&str>,
) -> String {
    let mut s = String::with_capacity(768);
    s.push_str(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#);
    s.push_str(r#"<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:pPr><w:jc w:val="center"/></w:pPr>"#);
    let has_page_tok = Document::template_has_page_token(text);
    if !text.trim().is_empty() {
        write_hf_template_runs_xml(&mut s, doc, text, total_pages, file_name);
        if show_page_numbers && !has_page_tok {
            s.push_str(r#"<w:r><w:rPr><w:color w:val="7F7F7F"/><w:sz w:val="18"/></w:rPr><w:t xml:space="preserve">  —  Sayfa </w:t></w:r>"#);
        }
    }
    if show_page_numbers && !has_page_tok {
        s.push_str(r#"<w:fldSimple w:instr=" PAGE "><w:r><w:rPr><w:color w:val="7F7F7F"/><w:sz w:val="18"/></w:rPr><w:t>1</w:t></w:r></w:fldSimple>"#);
    }
    s.push_str("</w:p></w:ftr>");
    s
}

fn format_ooxml_comment_date(raw: &str) -> String {
    let t = raw.trim();
    let b = t.as_bytes();
    // ISO-8601 (`YYYY-MM-DD`, `YYYY-MM-DD HH:MM`, `YYYY-MM-DDTHH:MM[:SS][Z|±HH:MM]`) — yalnızca geçerli ASCII tarihleri kabul et
    if b.len() >= 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b[0..4].iter().all(u8::is_ascii_digit)
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[8..10].iter().all(u8::is_ascii_digit)
    {
        if let (Ok(y), Ok(m), Ok(d)) = (
            t[0..4].parse::<u32>(),
            t[5..7].parse::<u32>(),
            t[8..10].parse::<u32>(),
        ) {
            if (1900..=9999).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d) {
                let rest = &t[10..];
                if rest.is_empty() {
                    return format!("{:04}-{:02}-{:02}T12:00:00Z", y, m, d);
                }
                if let Some(time_str) = rest.strip_prefix('T').or_else(|| rest.strip_prefix(' ')) {
                    let tb = time_str.as_bytes();
                    if tb.len() >= 5
                        && tb[2] == b':'
                        && tb[0..2].iter().all(u8::is_ascii_digit)
                        && tb[3..5].iter().all(u8::is_ascii_digit)
                    {
                        if let (Ok(hh), Ok(mm)) =
                            (time_str[0..2].parse::<u32>(), time_str[3..5].parse::<u32>())
                        {
                            if hh < 24 && mm < 60 {
                                let (ss, tz_part) = if tb.len() >= 8
                                    && tb[5] == b':'
                                    && tb[6..8].iter().all(u8::is_ascii_digit)
                                {
                                    let s = time_str[6..8].parse::<u32>().unwrap_or(99);
                                    (s, &time_str[8..])
                                } else {
                                    (0, &time_str[5..])
                                };
                                if ss < 60 {
                                    let tz_valid = tz_part.is_empty()
                                        || tz_part == "Z"
                                        || (tz_part.len() == 6
                                            && matches!(tz_part.as_bytes()[0], b'+' | b'-')
                                            && tz_part.as_bytes()[3] == b':'
                                            && tz_part.as_bytes()[1..3]
                                                .iter()
                                                .all(u8::is_ascii_digit)
                                            && tz_part.as_bytes()[4..6]
                                                .iter()
                                                .all(u8::is_ascii_digit)
                                            && tz_part[1..3].parse::<u32>().unwrap_or(99) < 24
                                            && tz_part[4..6].parse::<u32>().unwrap_or(99) < 60);
                                    if tz_valid {
                                        let tz = if tz_part.is_empty() { "Z" } else { tz_part };
                                        return format!(
                                            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{}",
                                            y, m, d, hh, mm, ss, tz
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    // Türkçe `GG.AA.YYYY` veya `GG.AA.YYYY SS:DD` biçimini OOXML ISO-8601'e çevir
    let mut parts = t.split_whitespace();
    if let Some(date_part) = parts.next() {
        let segs: Vec<&str> = date_part.split('.').collect();
        if segs.len() == 3 {
            if let (Ok(d), Ok(m), Ok(y)) = (
                segs[0].parse::<u32>(),
                segs[1].parse::<u32>(),
                segs[2].parse::<u32>(),
            ) {
                if (1..=31).contains(&d) && (1..=12).contains(&m) && (1900..=9999).contains(&y) {
                    let (hh, mm) = parts
                        .next()
                        .and_then(|tm| tm.split_once(':'))
                        .and_then(|(h, m)| Some((h.parse::<u32>().ok()?, m.parse::<u32>().ok()?)))
                        .filter(|&(h, m)| h < 24 && m < 60)
                        .unwrap_or((12, 0));
                    return format!("{:04}-{:02}-{:02}T{:02}:{:02}:00Z", y, m, d, hh, mm);
                }
            }
        }
    }
    "2026-12-22T12:00:00Z".to_string()
}

fn write_ooxml_text_with_breaks(out: &mut String, text: &str) {
    let mut parts = text.split('\n').peekable();
    while let Some(line) = parts.next() {
        let mut tab_parts = line.split('\t').peekable();
        while let Some(seg) = tab_parts.next() {
            if !seg.is_empty() {
                out.push_str(r#"<w:t xml:space="preserve">"#);
                push_xml_escaped(out, seg);
                out.push_str("</w:t>");
            }
            if tab_parts.peek().is_some() {
                out.push_str("<w:tab/>");
            }
        }
        if parts.peek().is_some() {
            out.push_str("<w:br/>");
        }
    }
}

fn build_comments_xml(doc: &Document) -> String {
    let mut s = String::with_capacity(1024);
    s.push_str(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#);
    s.push_str(r#"<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#);
    for (idx, c) in doc.comments.iter().enumerate() {
        let iso_date = format_ooxml_comment_date(&c.date);
        s.push_str(&format!(r#"<w:comment w:id="{}" w:author=""#, idx + 1));
        push_xml_escaped(&mut s, &c.author);
        s.push_str(r#"" w:date=""#);
        push_xml_escaped(&mut s, &iso_date);
        s.push_str(r#""><w:p><w:r>"#);
        write_ooxml_text_with_breaks(&mut s, &c.text);
        s.push_str("</w:r></w:p></w:comment>");
    }
    s.push_str("</w:comments>");
    s
}

/// Gerçek OOXML `word/footnotes.xml` parçası (ISO/IEC 29500 uyumlu ayırıcılar + dipnot kayıtları).
fn build_footnotes_xml(doc: &Document) -> String {
    let mut s = String::with_capacity(1024);
    s.push_str(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#);
    s.push_str(r#"<w:footnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#);
    s.push_str(r#"<w:footnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:footnote>"#);
    s.push_str(r#"<w:footnote w:type="continuationSeparator" w:id="0"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:footnote>"#);
    for (idx, f) in doc.footnotes.iter().enumerate() {
        let fn_id = idx + 1;
        s.push_str(&format!(r#"<w:footnote w:id="{}">"#, fn_id));
        let lines: Vec<&str> = f.text.split('\n').collect();
        for (li, line) in lines.iter().enumerate() {
            s.push_str(r#"<w:p><w:pPr><w:spacing w:before="0" w:after="40"/></w:pPr>"#);
            if li == 0 {
                s.push_str(r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:footnoteRef/></w:r>"#);
            }
            s.push_str(r#"<w:r><w:rPr><w:sz w:val="18"/><w:szCs w:val="18"/><w:color w:val="595959"/></w:rPr>"#);
            let mut tab_parts = line.split('\t').peekable();
            let mut first_seg = true;
            while let Some(seg) = tab_parts.next() {
                if first_seg && li == 0 {
                    s.push_str(r#"<w:t xml:space="preserve"> "#);
                    push_xml_escaped(&mut s, seg);
                    s.push_str("</w:t>");
                } else if !seg.is_empty() {
                    s.push_str(r#"<w:t xml:space="preserve">"#);
                    push_xml_escaped(&mut s, seg);
                    s.push_str("</w:t>");
                }
                first_seg = false;
                if tab_parts.peek().is_some() {
                    s.push_str("<w:tab/>");
                }
            }
            s.push_str("</w:r></w:p>");
        }
        s.push_str("</w:footnote>");
    }
    s.push_str("</w:footnotes>");
    s
}

/// Gerçek OOXML `word/endnotes.xml` parçası (ISO/IEC 29500 uyumlu ayırıcılar + sonnot kayıtları).
fn build_endnotes_xml(doc: &Document) -> String {
    let mut s = String::with_capacity(1024);
    s.push_str(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#);
    s.push_str(r#"<w:endnotes xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#);
    s.push_str(r#"<w:endnote w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:endnote>"#);
    s.push_str(r#"<w:endnote w:type="continuationSeparator" w:id="0"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:endnote>"#);
    for (idx, en) in doc.endnotes.iter().enumerate() {
        let en_id = idx + 1;
        s.push_str(&format!(r#"<w:endnote w:id="{}">"#, en_id));
        let lines: Vec<&str> = en.text.split('\n').collect();
        for (li, line) in lines.iter().enumerate() {
            s.push_str(r#"<w:p><w:pPr><w:spacing w:before="0" w:after="40"/></w:pPr>"#);
            if li == 0 {
                s.push_str(r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:endnoteRef/></w:r>"#);
            }
            s.push_str(r#"<w:r><w:rPr><w:sz w:val="18"/><w:szCs w:val="18"/><w:color w:val="475569"/></w:rPr>"#);
            let mut tab_parts = line.split('\t').peekable();
            let mut first_seg = true;
            while let Some(seg) = tab_parts.next() {
                if first_seg && li == 0 {
                    s.push_str(r#"<w:t xml:space="preserve"> "#);
                    push_xml_escaped(&mut s, seg);
                    s.push_str("</w:t>");
                } else if !seg.is_empty() {
                    s.push_str(r#"<w:t xml:space="preserve">"#);
                    push_xml_escaped(&mut s, seg);
                    s.push_str("</w:t>");
                }
                first_seg = false;
                if tab_parts.peek().is_some() {
                    s.push_str("<w:tab/>");
                }
            }
            s.push_str("</w:r></w:p>");
        }
        s.push_str("</w:endnote>");
    }
    s.push_str("</w:endnotes>");
    s
}

fn write_document_xml<W: Write>(
    w: &mut W,
    doc: &Document,
    has_header: bool,
    has_footer: bool,
    hyperlinks: &[(String, String)],
    images: &[(String, String, usize, Option<Vec<u8>>)],
) -> Result<(), IoError> {
    w.write_all(br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#)?;
    w.write_all(br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math">"#)?;
    if let Some(bg) = doc.page_setup.page_color {
        w.write_all(format!(r#"<w:background w:color="{}"/>"#, bg.to_hex()).as_bytes())?;
    }
    w.write_all(b"<w:body>")?;

    // Kaynakça başlangıç indeksi (KAYNAKÇA satırlarında `[1]` önekini yanlışlıkla CITATION alanına sarma!)
    let bib_start = doc.blocks.iter().position(|b| {
        b.as_paragraph()
            .map(|p| {
                let low = p
                    .plain_text()
                    .trim()
                    .replace('İ', "i")
                    .replace('I', "ı")
                    .to_lowercase();
                low == "kaynakça" || low == "references"
            })
            .unwrap_or(false)
    });

    // Metin içi atıf eşleştirme kalıpları (`(Örnek & Çelik, 2026)` / `[1]` -> `CITATION {source_id} \l 1055`)
    let mut citation_patterns: Vec<(String, u64)> = Vec::with_capacity(doc.sources.len());
    for (idx, src) in doc.sources.iter().enumerate() {
        let primary = src.format_in_text(doc.citation_style, idx + 1);
        if !primary.is_empty() && !citation_patterns.iter().any(|(pat, _)| pat == &primary) {
            citation_patterns.push((primary, src.id));
        }
        if doc.citation_style == CitationStyle::Apa7 {
            let legacy = src.legacy_single_author_apa7();
            if !legacy.is_empty() && !citation_patterns.iter().any(|(pat, _)| pat == &legacy) {
                citation_patterns.push((legacy, src.id));
            }
        }
    }
    citation_patterns.sort_by(|a, b| b.0.len().cmp(&a.0.len()));

    let mut chunk = String::with_capacity(64 * 1024);
    for (b_idx, block) in doc.blocks.iter().enumerate() {
        match block {
            Block::Paragraph(p) => {
                let c_ids: Vec<usize> = doc
                    .comments
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.paragraph_id == p.id)
                    .map(|(i, _)| i + 1)
                    .collect();
                let fn_ids: Vec<usize> = doc
                    .footnotes
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.paragraph_id == p.id)
                    .map(|(i, _)| i + 1)
                    .collect();
                let en_ids: Vec<usize> = doc
                    .endnotes
                    .iter()
                    .enumerate()
                    .filter(|(_, en)| en.paragraph_id == p.id)
                    .map(|(i, _)| i + 1)
                    .collect();
                let heading_prefix = doc.heading_number_prefix(b_idx);
                let is_toc = doc.is_toc_entry_at(b_idx);
                let prev_is_toc = b_idx
                    .checked_sub(1)
                    .map(|i| doc.is_toc_entry_at(i))
                    .unwrap_or(false);
                let next_is_toc = b_idx + 1 < doc.blocks.len() && doc.is_toc_entry_at(b_idx + 1);
                let toc_begin = is_toc && !prev_is_toc;
                let toc_end = is_toc && !next_is_toc;
                let in_bib = bib_start.map(|bs| b_idx >= bs).unwrap_or(false);
                let active_cites: &[(String, u64)] = if in_bib {
                    &[]
                } else {
                    &citation_patterns
                };
                write_paragraph_xml(
                    &mut chunk,
                    p,
                    hyperlinks,
                    &c_ids,
                    &fn_ids,
                    &en_ids,
                    &heading_prefix,
                    is_toc,
                    toc_begin,
                    toc_end,
                    active_cites,
                );
            }
            Block::PageBreak => {
                chunk.push_str(r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#);
            }
            Block::HorizontalRule => {
                chunk.push_str(r#"<w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="1" w:color="BFBFBF"/></w:pBdr></w:pPr></w:p>"#);
            }
            Block::Table(tbl) => write_table_xml(&mut chunk, tbl),
            Block::Image(im) => {
                if let Some((rid, _, _, _)) = images.iter().find(|(_, _, i, _)| *i == b_idx) {
                    write_image_xml(&mut chunk, im, rid, (b_idx + 1) as u32);
                }
            }
            Block::Callout(cb) => write_callout_xml(&mut chunk, cb),
            Block::Chart(ch) => {
                if let Some((rid, _, _, _)) = images.iter().find(|(_, _, i, _)| *i == b_idx) {
                    write_chart_xml(&mut chunk, ch, rid, (b_idx + 1) as u32);
                }
            }
            Block::Equation(eq) => {
                let eq_num = if eq.display_centered {
                    Some(doc.equation_number(b_idx))
                } else {
                    None
                };
                write_equation_xml(&mut chunk, eq, eq_num);
            }
            Block::Shape(sh) => write_shape_xml(&mut chunk, sh),
        }
        if chunk.len() >= 48 * 1024 {
            w.write_all(chunk.as_bytes())?;
            chunk.clear();
        }
    }

    // Sonnotlar artık gerçek OOXML `word/endnotes.xml` parçası ve `<w:endnoteReference>` olarak dışa aktarılır.

    // Bölüm ve sayfa ayarları (`w:sectPr`)
    let (pg_w, pg_h) = doc.page_setup.dimensions_twips();
    let (mt, mr, mb, ml) = doc.page_setup.margins_twips();
    chunk.push_str("<w:sectPr>");
    if has_header {
        chunk.push_str(r#"<w:headerReference w:type="default" r:id="rId3"/>"#);
    }
    if has_footer {
        chunk.push_str(r#"<w:footerReference w:type="default" r:id="rId4"/>"#);
    }
    if doc.page_setup.orientation == Orientation::Landscape {
        chunk.push_str(&format!(
            r#"<w:pgSz w:w="{}" w:h="{}" w:orient="landscape"/>"#,
            pg_w, pg_h
        ));
    } else {
        chunk.push_str(&format!(r#"<w:pgSz w:w="{}" w:h="{}"/>"#, pg_w, pg_h));
    }
    chunk.push_str(&format!(
        r#"<w:pgMar w:top="{}" w:right="{}" w:bottom="{}" w:left="{}" w:header="708" w:footer="708" w:gutter="0"/>"#,
        mt, mr, mb, ml
    ));
    if doc.page_setup.page_border != PageBorderStyle::None {
        let (val, sz) = match doc.page_setup.page_border {
            PageBorderStyle::Thin => ("single", "6"),
            PageBorderStyle::Double => ("double", "8"),
            PageBorderStyle::Accent => ("single", "18"),
            PageBorderStyle::None => ("none", "0"),
        };
        let col = doc.page_setup.page_border_color.to_hex();
        chunk.push_str(&format!(
            r#"<w:pgBorders w:offsetFrom="page"><w:top w:val="{v}" w:sz="{s}" w:space="24" w:color="{c}"/><w:left w:val="{v}" w:sz="{s}" w:space="24" w:color="{c}"/><w:bottom w:val="{v}" w:sz="{s}" w:space="24" w:color="{c}"/><w:right w:val="{v}" w:sz="{s}" w:space="24" w:color="{c}"/></w:pgBorders>"#,
            v = val, s = sz, c = col
        ));
    }
    if doc.page_setup.columns > 1 {
        let gap_twips = (doc.page_setup.column_gap_mm.clamp(2.0, 30.0)
            * anvilwrite_core::PT_PER_MM
            * anvilwrite_core::TWIPS_PER_PT)
            .round() as u32;
        chunk.push_str(&format!(
            r#"<w:cols w:num="{}" w:space="{}"/>"#,
            doc.page_setup.columns.clamp(1, 3),
            gap_twips
        ));
    }
    if doc.page_setup.different_first_page {
        chunk.push_str("<w:titlePg/>");
    }
    chunk.push_str("</w:sectPr></w:body></w:document>");
    w.write_all(chunk.as_bytes())?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn write_paragraph_xml(
    out: &mut String,
    p: &Paragraph,
    hyperlinks: &[(String, String)],
    comment_ids: &[usize],
    footnote_ids: &[usize],
    endnote_ids: &[usize],
    heading_prefix: &str,
    is_toc: bool,
    toc_begin: bool,
    toc_end: bool,
    citation_patterns: &[(String, u64)],
) {
    let mut ibuf = itoa::Buffer::new();
    let heading_num_ilvl: Option<u8> = if p.list_kind == ListKind::None
        && !heading_prefix.is_empty()
        && !p.plain_text().trim_start().starts_with(heading_prefix.trim())
    {
        p.style.heading_level().map(|lvl| lvl.saturating_sub(1).min(5))
    } else {
        None
    };

    out.push_str("<w:p><w:pPr>");
    if p.style != ParagraphStyle::Normal {
        out.push_str(r#"<w:pStyle w:val=""#);
        out.push_str(p.style.ooxml_style_id());
        out.push_str(r#""/>"#);
    }
    if p.page_break_before {
        out.push_str("<w:pageBreakBefore/>");
    }
    if p.drop_cap {
        out.push_str(r#"<w:framePr w:dropCap="drop" w:lines="3"/>"#);
    }
    if p.list_kind != ListKind::None {
        let num_id = match p.list_kind {
            ListKind::Bullet => "1",
            ListKind::Numbered => "2",
            ListKind::None => "0",
        };
        out.push_str(r#"<w:numPr><w:ilvl w:val=""#);
        out.push_str(ibuf.format(p.list_level));
        out.push_str(r#""/><w:numId w:val=""#);
        out.push_str(num_id);
        out.push_str(r#""/></w:numPr>"#);
    } else if let Some(ilvl) = heading_num_ilvl {
        out.push_str(r#"<w:numPr><w:ilvl w:val=""#);
        out.push_str(ibuf.format(ilvl));
        out.push_str(r#""/><w:numId w:val="3"/></w:numPr>"#);
    }
    if p.border_bottom {
        out.push_str(r#"<w:pBdr><w:bottom w:val="single" w:sz="6" w:space="4" w:color="BFBFBF"/></w:pBdr>"#);
    }
    if let Some(shd) = p.shading {
        out.push_str(r#"<w:shd w:val="clear" w:color="auto" w:fill=""#);
        out.push_str(&shd.to_hex());
        out.push_str(r#""/>"#);
    }

    // Boşluk ve satır aralığı
    let before = (p.space_before_pt * 20.0).round() as u32;
    let after = (p.space_after_pt * 20.0).round() as u32;
    let line = (p.line_spacing * 240.0).round() as u32;
    out.push_str(r#"<w:spacing w:before=""#);
    out.push_str(ibuf.format(before));
    out.push_str(r#"" w:after=""#);
    out.push_str(ibuf.format(after));
    out.push_str(r#"" w:line=""#);
    out.push_str(ibuf.format(line));
    out.push_str(r#"" w:lineRule="auto"/>"#);

    if p.indent_left_pt > 0.1 || p.first_line_indent_pt > 0.1 {
        out.push_str("<w:ind");
        if p.indent_left_pt > 0.1 {
            out.push_str(r#" w:left=""#);
            out.push_str(ibuf.format((p.indent_left_pt * 20.0).round() as u32));
            out.push('"');
        }
        if p.first_line_indent_pt > 0.1 {
            out.push_str(r#" w:firstLine=""#);
            out.push_str(ibuf.format((p.first_line_indent_pt * 20.0).round() as u32));
            out.push('"');
        }
        out.push_str("/>");
    }

    if is_toc {
        // Sağa hizalı noktalı sekme durağı (A4 2.54cm kenar boşluğu = 9026 twips)
        out.push_str(r#"<w:tabs><w:tab w:val="right" w:leader="dot" w:pos="9026"/></w:tabs>"#);
    }
    if p.alignment != Alignment::Left {
        out.push_str(r#"<w:jc w:val=""#);
        out.push_str(p.alignment.ooxml_val());
        out.push_str(r#""/>"#);
    }
    out.push_str("</w:pPr>");

    if p.column_break_before {
        out.push_str(r#"<w:r><w:br w:type="column"/></w:r>"#);
    }

    for &cid in comment_ids {
        out.push_str(&format!(r#"<w:commentRangeStart w:id="{}"/>"#, cid));
    }
    if toc_begin {
        out.push_str(
            r#"<w:r><w:fldChar w:fldCharType="begin" w:dirty="true"/></w:r><w:r><w:instrText xml:space="preserve"> TOC \o "1-3" \h \z \u </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
        );
    }
    let sup_fn_ids: Vec<usize> = footnote_ids
        .iter()
        .copied()
        .filter(|&fid| {
            let marker = format!("[{}]", fid);
            p.runs
                .iter()
                .any(|r| r.style.superscript && r.text.contains(&marker))
        })
        .collect();
    let emit_sub_run = |out: &mut String,
                        seg: &str,
                        style: &TextStyle,
                        link_rid: Option<&str>,
                        citation_patterns: &[(String, u64)]| {
        if seg.is_empty() {
            return;
        }
        let sub_run = TextRun::new(seg.to_string(), style.clone());
        if let Some(rid) = link_rid {
            out.push_str(r#"<w:hyperlink r:id=""#);
            out.push_str(rid);
            out.push_str(r#"">"#);
            write_run_xml(out, &sub_run, true);
            out.push_str("</w:hyperlink>");
        } else if !citation_patterns.is_empty() {
            write_run_with_citations_xml(out, &sub_run, citation_patterns);
        } else {
            write_run_xml(out, &sub_run, false);
        }
    };
    let sup_en_ids: Vec<usize> = endnote_ids
        .iter()
        .copied()
        .filter(|&eid| {
            let marker = format!("[{}]", anvilwrite_core::format_roman_lower(eid));
            p.runs
                .iter()
                .any(|r| r.style.superscript && r.text.contains(&marker))
        })
        .collect();
    let mut emitted_fn_ids: Vec<usize> = Vec::new();
    let mut emitted_en_ids: Vec<usize> = Vec::new();
    for run in &p.runs {
        if run.text.is_empty() {
            continue;
        }
        let link_rid = run.style.hyperlink.as_deref().and_then(|u| {
            hyperlinks
                .iter()
                .find(|(_, target)| target == u)
                .map(|(rid, _)| rid.as_str())
        });
        // Paragraftaki üst simge (veya yedek düz) run içindeki her `[N]` dipnot ve `[i]` sonnot işaretini
        // gerçek OOXML `<w:footnoteReference>` / `<w:endnoteReference>` olarak yaz!
        if (!footnote_ids.is_empty() && emitted_fn_ids.len() < footnote_ids.len())
            || (!endnote_ids.is_empty() && emitted_en_ids.len() < endnote_ids.len())
        {
            let mut rem = run.text.as_str();
            let mut matched_any = false;
            while !rem.is_empty() {
                // (pos, id, mlen, is_endnote)
                let mut best: Option<(usize, usize, usize, bool)> = None;
                for &fid in footnote_ids {
                    if emitted_fn_ids.contains(&fid) {
                        continue;
                    }
                    if !run.style.superscript && sup_fn_ids.contains(&fid) {
                        continue;
                    }
                    let marker = format!("[{}]", fid);
                    if let Some(pos) = rem.find(&marker) {
                        if best.map(|(bp, _, _, _)| pos < bp).unwrap_or(true) {
                            best = Some((pos, fid, marker.len(), false));
                        }
                    }
                }
                for &eid in endnote_ids {
                    if emitted_en_ids.contains(&eid) {
                        continue;
                    }
                    if !run.style.superscript && sup_en_ids.contains(&eid) {
                        continue;
                    }
                    let marker = format!("[{}]", anvilwrite_core::format_roman_lower(eid));
                    if let Some(pos) = rem.find(&marker) {
                        if best.map(|(bp, _, _, _)| pos < bp).unwrap_or(true) {
                            best = Some((pos, eid, marker.len(), true));
                        }
                    }
                }
                if let Some((pos, nid, mlen, is_en)) = best {
                    matched_any = true;
                    if pos > 0 {
                        emit_sub_run(out, &rem[..pos], &run.style, link_rid, citation_patterns);
                    }
                    if is_en {
                        emitted_en_ids.push(nid);
                        out.push_str(&format!(
                            r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:endnoteReference w:id="{}"/></w:r>"#,
                            nid
                        ));
                    } else {
                        emitted_fn_ids.push(nid);
                        out.push_str(&format!(
                            r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:footnoteReference w:id="{}"/></w:r>"#,
                            nid
                        ));
                    }
                    rem = &rem[pos + mlen..];
                } else {
                    break;
                }
            }
            if matched_any {
                if !rem.is_empty() {
                    emit_sub_run(out, rem, &run.style, link_rid, citation_patterns);
                }
                continue;
            }
        }
        if let Some(rid) = link_rid {
            out.push_str(r#"<w:hyperlink r:id=""#);
            out.push_str(rid);
            out.push_str(r#"">"#);
            write_run_xml(out, run, true);
            out.push_str("</w:hyperlink>");
        } else if !citation_patterns.is_empty() {
            write_run_with_citations_xml(out, run, citation_patterns);
        } else {
            write_run_xml(out, run, false);
        }
    }
    // Paragraf run'larında açık `[N]` / `[i]` işareti bulunmayan dipnot/sonnot referanslarını paragraf sonuna ekle
    for &fid in footnote_ids {
        if !emitted_fn_ids.contains(&fid) {
            out.push_str(&format!(
                r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:footnoteReference w:id="{}"/></w:r>"#,
                fid
            ));
        }
    }
    for &eid in endnote_ids {
        if !emitted_en_ids.contains(&eid) {
            out.push_str(&format!(
                r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:endnoteReference w:id="{}"/></w:r>"#,
                eid
            ));
        }
    }
    for &cid in comment_ids {
        out.push_str(&format!(
            r#"<w:commentRangeEnd w:id="{}"/><w:r><w:commentReference w:id="{}"/></w:r>"#,
            cid, cid
        ));
    }
    if toc_end {
        out.push_str(r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#);
    }
    out.push_str("</w:p>");
}

/// Paragraf run'ı içindeki metin içi atıfları (`(Örnek & Çelik, 2026)`, `[1]` vb.) standart OOXML
/// karmaşık `CITATION` alanına sarar (`begin` + `instrText` + `separate` + görünür metin + `end`).
fn write_run_with_citations_xml(
    out: &mut String,
    run: &TextRun,
    citation_patterns: &[(String, u64)],
) {
    let mut rem = run.text.as_str();
    let mut matched_any = false;
    while !rem.is_empty() {
        let mut best: Option<(usize, &str, u64)> = None;
        for (pat, src_id) in citation_patterns {
            if run.style.superscript && pat.starts_with('[') {
                continue;
            }
            if let Some(pos) = rem.find(pat.as_str()) {
                let better = match best {
                    None => true,
                    Some((b_pos, b_pat, _)) => {
                        pos < b_pos || (pos == b_pos && pat.len() > b_pat.len())
                    }
                };
                if better {
                    best = Some((pos, pat.as_str(), *src_id));
                }
            }
        }
        let Some((pos, pat, src_id)) = best else {
            break;
        };
        matched_any = true;
        if pos > 0 {
            let prefix_run = TextRun::new(rem[..pos].to_string(), run.style.clone());
            write_run_xml(out, &prefix_run, false);
        }
        out.push_str(&format!(
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> CITATION {} \l 1055 </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
            src_id
        ));
        let cite_run = TextRun::new(pat.to_string(), run.style.clone());
        write_run_xml(out, &cite_run, false);
        out.push_str(r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#);
        rem = &rem[pos + pat.len()..];
    }
    if !matched_any {
        write_run_xml(out, run, false);
    } else if !rem.is_empty() {
        let tail_run = TextRun::new(rem.to_string(), run.style.clone());
        write_run_xml(out, &tail_run, false);
    }
}

fn write_table_xml(out: &mut String, tbl: &TableBlock) {
    if !tbl.caption.trim().is_empty() {
        out.push_str(r#"<w:p><w:pPr><w:spacing w:before="120" w:after="40"/></w:pPr><w:r><w:rPr><w:i/><w:b/><w:color w:val="334155"/><w:sz w:val="20"/></w:rPr><w:t xml:space="preserve">"#);
        push_xml_escaped(out, tbl.caption.trim());
        out.push_str("</w:t></w:r></w:p>");
    }
    let col_weights = tbl.normalized_col_widths();
    let total_twips = 9000.0_f32;
    let col_twips: Vec<usize> = col_weights
        .iter()
        .map(|w| (w * total_twips).round().max(360.0) as usize)
        .collect();
    let span_twips = |start_c: usize, span: usize| -> usize {
        (start_c..(start_c + span).min(col_twips.len()))
            .map(|i| col_twips[i])
            .sum::<usize>()
            .max(360)
    };
    out.push_str("<w:tbl><w:tblPr><w:tblW w:w=\"5000\" w:type=\"pct\"/>");
    if tbl.show_borders {
        out.push_str(
            r#"<w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="BFBFBF"/><w:left w:val="single" w:sz="4" w:space="0" w:color="BFBFBF"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="BFBFBF"/><w:right w:val="single" w:sz="4" w:space="0" w:color="BFBFBF"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="D9D9D9"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="D9D9D9"/></w:tblBorders>"#,
        );
    }
    out.push_str(r#"<w:tblCellMar><w:top w:w="80" w:type="dxa"/><w:left w:w="120" w:type="dxa"/><w:bottom w:w="80" w:type="dxa"/><w:right w:w="120" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid>"#);
    for &tw in &col_twips {
        out.push_str(&format!(r#"<w:gridCol w:w="{}"/>"#, tw));
    }
    out.push_str("</w:tblGrid>");

    for (r_idx, row) in tbl.rows.iter().enumerate() {
        out.push_str("<w:tr>");
        if r_idx == 0 && tbl.header_row {
            out.push_str("<w:trPr><w:tblHeader/></w:trPr>");
        }
        let mut skip_until_col = 0usize;
        for (c_idx, cell) in row.iter().enumerate() {
            if c_idx < skip_until_col {
                continue;
            }
            if cell.merged_hidden {
                // Dikey birleştirme (vMerge devam hücresi): yukarıdaki ana hücrenin col_span'ini bul
                let mut v_span = 1usize;
                for pr in (0..r_idx).rev() {
                    if let Some(above) = tbl.rows[pr].get(c_idx) {
                        if !above.merged_hidden {
                            v_span = above.col_span.max(1);
                            break;
                        }
                    }
                }
                skip_until_col = c_idx + v_span;
                out.push_str("<w:tc><w:tcPr>");
                out.push_str(&format!(
                    r#"<w:tcW w:w="{}" w:type="dxa"/>"#,
                    span_twips(c_idx, v_span)
                ));
                if v_span > 1 {
                    out.push_str(&format!(r#"<w:gridSpan w:val="{}"/>"#, v_span));
                }
                out.push_str("<w:vMerge/></w:tcPr><w:p/></w:tc>");
                continue;
            }
            let c_span = cell.col_span.max(1);
            let r_span = cell.row_span.max(1);
            skip_until_col = c_idx + c_span;
            out.push_str("<w:tc><w:tcPr>");
            out.push_str(&format!(
                r#"<w:tcW w:w="{}" w:type="dxa"/>"#,
                span_twips(c_idx, c_span)
            ));
            if c_span > 1 {
                out.push_str(&format!(r#"<w:gridSpan w:val="{}"/>"#, c_span));
            }
            if r_span > 1 {
                out.push_str(r#"<w:vMerge w:val="restart"/>"#);
            }
            if let Some(shd) = cell.shading {
                out.push_str(&format!(
                    r#"<w:shd w:val="clear" w:color="auto" w:fill="{}"/>"#,
                    shd.to_hex()
                ));
            }
            out.push_str("</w:tcPr><w:p><w:pPr>");
            if cell.alignment != Alignment::Left {
                out.push_str(&format!(r#"<w:jc w:val="{}"/>"#, cell.alignment.ooxml_val()));
            }
            out.push_str(r#"<w:spacing w:before="0" w:after="40"/></w:pPr><w:r><w:rPr>"#);
            if cell.bold {
                out.push_str("<w:b/>");
            }
            out.push_str(r#"<w:sz w:val="21"/><w:szCs w:val="21"/></w:rPr>"#);
            write_ooxml_text_with_breaks(out, &cell.text);
            out.push_str("</w:r></w:p></w:tc>");
        }
        out.push_str("</w:tr>");
    }
    out.push_str("</w:tbl>");
}

fn write_image_xml(out: &mut String, im: &ImageBlock, rid: &str, doc_pr_id: u32) {
    // 1 pt = 12700 EMU (OOXML DrawingML standardı)
    let cx = (im.width_pt * 12700.0).round() as u64;
    let cy = (im.height_pt * 12700.0).round() as u64;
    out.push_str("<w:p><w:pPr>");
    out.push_str(&format!(r#"<w:jc w:val="{}"/>"#, im.alignment.ooxml_val()));
    out.push_str("</w:pPr><w:r><w:drawing>");
    if im.position_mode == ImagePositionMode::FreeFloating {
        let x_emu = (im.pos_x_pt.max(0.0) * 12700.0).round() as i64;
        let y_emu = (im.pos_y_pt.max(0.0) * 12700.0).round() as i64;
        out.push_str(
            r#"<wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="251658240" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1">"#,
        );
        out.push_str(r#"<wp:simplePos x="0" y="0"/>"#);
        out.push_str(&format!(
            r#"<wp:positionH relativeFrom="page"><wp:posOffset>{}</wp:posOffset></wp:positionH>"#,
            x_emu
        ));
        out.push_str(&format!(
            r#"<wp:positionV relativeFrom="page"><wp:posOffset>{}</wp:posOffset></wp:positionV>"#,
            y_emu
        ));
        out.push_str(&format!(r#"<wp:extent cx="{}" cy="{}"/>"#, cx, cy));
        out.push_str(r#"<wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/>"#);
    } else {
        out.push_str(r#"<wp:inline distT="0" distB="0" distL="0" distR="0">"#);
        out.push_str(&format!(r#"<wp:extent cx="{}" cy="{}"/>"#, cx, cy));
        out.push_str(r#"<wp:effectExtent l="0" t="0" r="0" b="0"/>"#);
    }
    out.push_str(&format!(r#"<wp:docPr id="{}" name=""#, doc_pr_id));
    push_xml_escaped(out, &im.filename);
    out.push_str(r#""/><wp:cNvGraphicFramePr><a:graphicFrameLocks xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" noChangeAspect="1"/></wp:cNvGraphicFramePr><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="0" name=""#);
    push_xml_escaped(out, &im.filename);
    out.push_str(r#""/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=""#);
    out.push_str(rid);
    out.push_str(r#""/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm"#);
    if im.flip_horizontal {
        out.push_str(r#" flipH="1""#);
    }
    if im.flip_vertical {
        out.push_str(r#" flipV="1""#);
    }
    if im.rotation_deg % 360 != 0 {
        let rot_emu = (im.rotation_deg as u64 % 360) * 60_000;
        out.push_str(&format!(r#" rot="{}""#, rot_emu));
    }
    let geom = if im.corner_radius_pt > 0.5 { "roundRect" } else { "rect" };
    out.push_str(&format!(
        r#"><a:off x="0" y="0"/><a:ext cx="{}" cy="{}"/></a:xfrm><a:prstGeom prst="{}"><a:avLst/></a:prstGeom>"#,
        cx, cy, geom
    ));
    if im.border_style != ImageBorderStyle::None {
        let ln_w = (im.border_style.stroke_pt() * 12700.0).round() as u64;
        out.push_str(&format!(
            r#"<a:ln w="{}"><a:solidFill><a:srgbClr val="{}"/></a:solidFill></a:ln>"#,
            ln_w,
            im.border_color.to_hex()
        ));
    }
    if im.drop_shadow || matches!(im.border_style, ImageBorderStyle::ShadowCard | ImageBorderStyle::Polaroid) {
        out.push_str(r#"<a:effectLst><a:outerShdw blurRad="63500" dist="38100" dir="2700000" algn="tl"><a:srgbClr val="000000"><a:alpha val="35000"/></a:srgbClr></a:outerShdw></a:effectLst>"#);
    }
    out.push_str("</pic:spPr></pic:pic></a:graphicData></a:graphic>");
    if im.position_mode == ImagePositionMode::FreeFloating {
        out.push_str("</wp:anchor></w:drawing></w:r></w:p>");
    } else {
        out.push_str("</wp:inline></w:drawing></w:r></w:p>");
    }

    if !im.caption.trim().is_empty() {
        out.push_str(r#"<w:p><w:pPr><w:jc w:val="center"/><w:spacing w:before="40" w:after="120"/></w:pPr><w:r><w:rPr><w:i/><w:color w:val="595959"/><w:sz w:val="19"/></w:rPr><w:t xml:space="preserve">"#);
        push_xml_escaped(out, im.caption.trim());
        out.push_str("</w:t></w:r></w:p>");
    }
}

fn write_callout_xml(out: &mut String, cb: &anvilwrite_core::CalloutBlock) {
    let acc = cb.kind.accent_color().to_hex();
    let bg = cb.kind.bg_color().to_hex();
    out.push_str(&format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/><w:tblBorders><w:top w:val="single" w:sz="6" w:space="0" w:color="{a}"/><w:left w:val="single" w:sz="24" w:space="0" w:color="{a}"/><w:bottom w:val="single" w:sz="6" w:space="0" w:color="{a}"/><w:right w:val="single" w:sz="6" w:space="0" w:color="{a}"/></w:tblBorders><w:tblCellMar><w:top w:w="120" w:type="dxa"/><w:left w:w="180" w:type="dxa"/><w:bottom w:w="120" w:type="dxa"/><w:right w:w="180" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid><w:gridCol w:w="9000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="9000" w:type="dxa"/><w:shd w:val="clear" w:color="auto" w:fill="{b}"/></w:tcPr><w:p><w:pPr><w:spacing w:before="0" w:after="60"/></w:pPr><w:r><w:rPr><w:b/><w:color w:val="{a}"/><w:sz w:val="22"/></w:rPr><w:t xml:space="preserve">"#,
        a = acc, b = bg
    ));
    push_xml_escaped(out, if cb.title.trim().is_empty() { cb.kind.label_tr() } else { cb.title.trim() });
    out.push_str(r#"</w:t></w:r></w:p><w:p><w:pPr><w:spacing w:before="0" w:after="0"/></w:pPr><w:r><w:rPr><w:sz w:val="21"/></w:rPr>"#);
    write_ooxml_text_with_breaks(out, &cb.body);
    out.push_str("</w:r></w:p></w:tc></w:tr></w:tbl>");
}

fn write_shape_xml(out: &mut String, sh: &ShapeBlock) {
    let acc = sh.accent.to_hex();
    let tint = ColorRgb::new(
        (225u16 + (sh.accent.r as u16 * 30 / 255)).min(255) as u8,
        (225u16 + (sh.accent.g as u16 * 30 / 255)).min(255) as u8,
        (225u16 + (sh.accent.b as u16 * 30 / 255)).min(255) as u8,
    )
    .to_hex();
    let title = if sh.title.trim().is_empty() {
        sh.kind.label_tr()
    } else {
        sh.title.trim()
    };

    if sh.kind == ShapeKind::ProcessSteps3 {
        let steps = sh.process_steps();
        out.push_str(&format!(
            r#"<w:p><w:pPr><w:jc w:val="center"/><w:spacing w:before="120" w:after="40"/></w:pPr><w:r><w:rPr><w:b/><w:color w:val="{a}"/><w:sz w:val="22"/></w:rPr><w:t xml:space="preserve">"#,
            a = acc
        ));
        push_xml_escaped(out, title);
        out.push_str("</w:t></w:r></w:p>");
        out.push_str(&format!(
            r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/><w:tblBorders><w:top w:val="single" w:sz="12" w:space="0" w:color="{a}"/><w:left w:val="single" w:sz="6" w:space="0" w:color="{a}"/><w:bottom w:val="single" w:sz="6" w:space="0" w:color="{a}"/><w:right w:val="single" w:sz="6" w:space="0" w:color="{a}"/><w:insideV w:val="single" w:sz="8" w:space="0" w:color="{a}"/></w:tblBorders><w:tblCellMar><w:top w:w="120" w:type="dxa"/><w:left w:w="140" w:type="dxa"/><w:bottom w:w="120" w:type="dxa"/><w:right w:w="140" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid><w:tr>"#,
            a = acc
        ));
        for st in &steps {
            out.push_str(&format!(
                r#"<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/><w:shd w:val="clear" w:color="auto" w:fill="{b}"/></w:tcPr><w:p><w:pPr><w:jc w:val="center"/><w:spacing w:before="0" w:after="0"/></w:pPr><w:r><w:rPr><w:b/><w:color w:val="1E293B"/><w:sz w:val="20"/></w:rPr><w:t xml:space="preserve">"#,
                b = tint
            ));
            push_xml_escaped(out, st);
            out.push_str("</w:t></w:r></w:p></w:tc>");
        }
        out.push_str("</w:tr></w:tbl>");
        return;
    }

    let left_sz = match sh.kind {
        ShapeKind::InfoBanner | ShapeKind::ProcessBox => "24",
        ShapeKind::FlowArrow | ShapeKind::DecisionDiamond => "12",
        ShapeKind::ProcessSteps3 => "12",
    };
    let jc = match sh.kind {
        ShapeKind::DecisionDiamond | ShapeKind::ProcessBox => "center",
        ShapeKind::FlowArrow | ShapeKind::InfoBanner | ShapeKind::ProcessSteps3 => "left",
    };
    out.push_str(&format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/><w:tblBorders><w:top w:val="single" w:sz="8" w:space="0" w:color="{a}"/><w:left w:val="single" w:sz="{lsz}" w:space="0" w:color="{a}"/><w:bottom w:val="single" w:sz="8" w:space="0" w:color="{a}"/><w:right w:val="single" w:sz="8" w:space="0" w:color="{a}"/></w:tblBorders><w:tblCellMar><w:top w:w="140" w:type="dxa"/><w:left w:w="200" w:type="dxa"/><w:bottom w:w="140" w:type="dxa"/><w:right w:w="200" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid><w:gridCol w:w="9000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="9000" w:type="dxa"/><w:shd w:val="clear" w:color="auto" w:fill="{b}"/></w:tcPr><w:p><w:pPr><w:jc w:val="{jc}"/><w:spacing w:before="0" w:after="40"/></w:pPr><w:r><w:rPr><w:b/><w:color w:val="{a}"/><w:sz w:val="22"/></w:rPr><w:t xml:space="preserve">"#,
        a = acc,
        lsz = left_sz,
        b = tint,
        jc = jc
    ));
    push_xml_escaped(out, title);
    out.push_str(&format!(
        r#"</w:t></w:r></w:p><w:p><w:pPr><w:jc w:val="{jc}"/><w:spacing w:before="0" w:after="0"/></w:pPr><w:r><w:rPr><w:color w:val="334155"/><w:sz w:val="20"/></w:rPr><w:t xml:space="preserve">"#,
        jc = jc
    ));
    push_xml_escaped(out, sh.subtitle.trim());
    out.push_str("</w:t></w:r></w:p></w:tc></w:tr></w:tbl>");
}

fn write_chart_xml(out: &mut String, ch: &ChartBlock, rid: &str, doc_pr_id: u32) {
    // Başlık paragrafı
    if !ch.title.trim().is_empty() {
        out.push_str(r#"<w:p><w:pPr><w:jc w:val="center"/><w:spacing w:before="120" w:after="40"/></w:pPr><w:r><w:rPr><w:b/><w:color w:val="1E293B"/><w:sz w:val="22"/></w:rPr><w:t xml:space="preserve">"#);
        push_xml_escaped(out, ch.title.trim());
        out.push_str("</w:t></w:r></w:p>");
    }
    // Rasterize edilmiş yüksek kaliteli grafik PNG'sini DrawingML olarak göm
    let fake_img = ImageBlock {
        id: ch.id,
        filename: format!("chart_{}.png", ch.id),
        mime: "image/png".to_string(),
        bytes: Arc::new(Vec::new()),
        width_pt: 380.0,
        height_pt: 218.0,
        alignment: Alignment::Center,
        caption: ch.caption.clone(),
        position_mode: ImagePositionMode::Inline,
        pos_x_pt: 72.0,
        pos_y_pt: 120.0,
        lock_aspect: true,
        border_style: ImageBorderStyle::None,
        border_color: ColorRgb::new(51, 65, 85),
        corner_radius_pt: 0.0,
        drop_shadow: false,
        flip_horizontal: false,
        flip_vertical: false,
        rotation_deg: 0,
        opacity: 1.0,
    };
    write_image_xml(out, &fake_img, rid, doc_pr_id);
}

fn write_equation_xml(out: &mut String, eq: &EquationBlock, eq_num: Option<usize>) {
    out.push_str(r#"<w:p><w:pPr><w:jc w:val="center"/><w:spacing w:before="120" w:after="120"/></w:pPr><m:oMathPara><m:oMath><m:r><m:t xml:space="preserve">"#);
    push_xml_escaped(out, &eq.pretty_unicode());
    out.push_str("</m:t></m:r>");
    if let Some(n) = eq_num {
        out.push_str(&format!(
            r#"<m:r><m:t xml:space="preserve">    ({})</m:t></m:r>"#,
            n
        ));
    }
    out.push_str("</m:oMath></m:oMathPara></w:p>");
}

/// Grafik bloğunu MS Word `.docx` içine gömülmek üzere temiz 560x320 RGB PNG'ye rasterize eder.
fn rasterize_chart_png(ch: &ChartBlock) -> Vec<u8> {
    let w = 560u32;
    let h = 320u32;
    let mut img = image::RgbImage::from_pixel(w, h, image::Rgb([255, 255, 255]));
    let border = image::Rgb([214, 222, 232]);
    let grid = image::Rgb([236, 241, 247]);
    let axis = image::Rgb([148, 163, 184]);
    let palette: [[u8; 3]; 6] = [
        [37, 99, 235],
        [14, 165, 233],
        [16, 185, 129],
        [245, 158, 11],
        [139, 92, 246],
        [236, 72, 153],
    ];

    let fill_rect = |im: &mut image::RgbImage, x0: i32, y0: i32, rw: i32, rh: i32, col: [u8; 3]| {
        let rgb = image::Rgb(col);
        for yy in y0.max(0)..(y0 + rh).min(h as i32) {
            for xx in x0.max(0)..(x0 + rw).min(w as i32) {
                im.put_pixel(xx as u32, yy as u32, rgb);
            }
        }
    };

    // Dış çerçeve
    for x in 0..w {
        img.put_pixel(x, 0, border);
        img.put_pixel(x, h - 1, border);
    }
    for y in 0..h {
        img.put_pixel(0, y, border);
        img.put_pixel(w - 1, y, border);
    }

    let safe_val = |v: f64| if v.is_finite() { v } else { 0.0 };
    let max_v = ch
        .values
        .iter()
        .map(|&v| safe_val(v).abs())
        .fold(0.0_f64, f64::max)
        .max(1e-9);
    let n = ch.values.len().max(1);

    match ch.kind {
        ChartKind::Bar => {
            for step in 0..=4 {
                let gy = 36 + step * 58;
                fill_rect(&mut img, 48, gy, 480, 1, grid.0);
            }
            fill_rect(&mut img, 48, 268, 480, 2, axis.0);
            fill_rect(&mut img, 48, 36, 2, 234, axis.0);
            let slot = 460.0 / n as f64;
            let bar_w = (slot * 0.62).clamp(14.0, 68.0) as i32;
            for (i, &raw_val) in ch.values.iter().enumerate() {
                let val = safe_val(raw_val);
                let bh = ((val.max(0.0) / max_v) * 222.0).round() as i32;
                let bx = (58.0 + i as f64 * slot + (slot - bar_w as f64) * 0.5).round() as i32;
                fill_rect(&mut img, bx, 268 - bh, bar_w, bh, palette[i % palette.len()]);
            }
        }
        ChartKind::HorizontalBar => {
            fill_rect(&mut img, 84, 28, 2, 264, axis.0);
            let slot = (252.0 / n as f64).min(54.0);
            let bar_h = (slot * 0.62).clamp(12.0, 34.0) as i32;
            for (i, &raw_val) in ch.values.iter().enumerate() {
                let val = safe_val(raw_val);
                let bw = ((val.max(0.0) / max_v) * 420.0).round() as i32;
                let by = (36.0 + i as f64 * slot).round() as i32;
                fill_rect(&mut img, 86, by, bw, bar_h, palette[i % palette.len()]);
            }
        }
        ChartKind::Line => {
            for step in 0..=4 {
                let gy = 36 + step * 58;
                fill_rect(&mut img, 48, gy, 480, 1, grid.0);
            }
            fill_rect(&mut img, 48, 268, 480, 2, axis.0);
            let step_x = if n > 1 { 440.0 / (n - 1) as f64 } else { 0.0 };
            let pts: Vec<(i32, i32)> = ch
                .values
                .iter()
                .enumerate()
                .map(|(i, &raw_val)| {
                    let val = safe_val(raw_val);
                    let x = (68.0 + i as f64 * step_x).round() as i32;
                    let y = (268.0 - (val.max(0.0) / max_v) * 220.0).round() as i32;
                    (x, y)
                })
                .collect();
            for win in pts.windows(2) {
                let (x0, y0) = win[0];
                let (x1, y1) = win[1];
                let steps = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
                for s in 0..=steps {
                    let t = s as f32 / steps as f32;
                    let px = (x0 as f32 + (x1 - x0) as f32 * t).round() as i32;
                    let py = (y0 as f32 + (y1 - y0) as f32 * t).round() as i32;
                    fill_rect(&mut img, px - 1, py - 1, 3, 3, palette[0]);
                }
            }
            for &(px, py) in &pts {
                fill_rect(&mut img, px - 4, py - 4, 9, 9, palette[0]);
            }
        }
        ChartKind::Pie => {
            let total: f64 = ch
                .values
                .iter()
                .map(|&v| safe_val(v).max(0.0))
                .sum::<f64>()
                .max(1e-9);
            let cx = 200.0_f64;
            let cy = 160.0_f64;
            let r = 112.0_f64;
            let mut cuts = Vec::with_capacity(ch.values.len() + 1);
            let mut acc = 0.0_f64;
            cuts.push(0.0_f64);
            for &raw_v in &ch.values {
                acc += safe_val(raw_v).max(0.0) / total;
                cuts.push(acc);
            }
            for py in 44..276 {
                for px in 84..316 {
                    let dx = px as f64 - cx;
                    let dy = py as f64 - cy;
                    if dx * dx + dy * dy <= r * r {
                        let mut ang = dy.atan2(dx) + std::f64::consts::FRAC_PI_2;
                        if ang < 0.0 {
                            ang += std::f64::consts::TAU;
                        }
                        let frac = ang / std::f64::consts::TAU;
                        let slice_idx = cuts
                            .windows(2)
                            .position(|w| frac >= w[0] && frac <= w[1])
                            .unwrap_or(0);
                        img.put_pixel(px, py, image::Rgb(palette[slice_idx % palette.len()]));
                    }
                }
            }
            // Sağda renk anahtarı kutuları
            for i in 0..ch.values.len().min(8) {
                let ly = 56 + (i as i32) * 28;
                fill_rect(&mut img, 356, ly, 18, 18, palette[i % palette.len()]);
                fill_rect(&mut img, 382, ly + 6, 120, 6, [203, 213, 225]);
            }
        }
    }

    let mut out = Vec::with_capacity(8192);
    let _ = image::DynamicImage::ImageRgb8(img)
        .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png);
    out
}

fn write_run_xml(out: &mut String, run: &TextRun, is_hyperlink: bool) {
    let mut ibuf = itoa::Buffer::new();
    let st = &run.style;
    out.push_str("<w:r><w:rPr>");
    if !st.font_family.is_empty() {
        out.push_str(r#"<w:rFonts w:ascii=""#);
        push_xml_escaped(out, &st.font_family);
        out.push_str(r#"" w:hAnsi=""#);
        push_xml_escaped(out, &st.font_family);
        out.push_str(r#"" w:cs=""#);
        push_xml_escaped(out, &st.font_family);
        out.push_str(r#""/>"#);
    }
    if st.bold {
        out.push_str("<w:b/>");
    } else {
        out.push_str(r#"<w:b w:val="0"/>"#);
    }
    if st.italic {
        out.push_str("<w:i/>");
    } else {
        out.push_str(r#"<w:i w:val="0"/>"#);
    }
    if st.underline || is_hyperlink {
        out.push_str(r#"<w:u w:val="single"/>"#);
    }
    if st.strikethrough {
        out.push_str("<w:strike/>");
    }
    if st.superscript {
        out.push_str(r#"<w:vertAlign w:val="superscript"/>"#);
    } else if st.subscript {
        out.push_str(r#"<w:vertAlign w:val="subscript"/>"#);
    }
    if let Some(c) = st.color {
        out.push_str(r#"<w:color w:val=""#);
        out.push_str(&c.to_hex());
        out.push_str(r#""/>"#);
    } else if is_hyperlink {
        out.push_str(r#"<w:color w:val="0563C1"/>"#);
    }
    if let Some(hi) = st.highlight {
        if let Some(named) = rgb_to_ooxml_highlight(hi) {
            out.push_str(r#"<w:highlight w:val=""#);
            out.push_str(named);
            out.push_str(r#""/>"#);
        } else {
            out.push_str(r#"<w:shd w:val="clear" w:color="auto" w:fill=""#);
            out.push_str(&hi.to_hex());
            out.push_str(r#""/>"#);
        }
    }
    let sz_half = (st.font_size * 2.0).round().max(12.0) as u32;
    out.push_str(r#"<w:sz w:val=""#);
    out.push_str(ibuf.format(sz_half));
    out.push_str(r#""/><w:szCs w:val=""#);
    out.push_str(ibuf.format(sz_half));
    out.push_str(r#""/></w:rPr>"#);

    // Satır sonları (`\n`) ve sekmeler (`\t`) için gerçek OOXML etiketleri kullan
    let mut parts = run.text.split('\n').peekable();
    while let Some(line) = parts.next() {
        let mut tab_parts = line.split('\t').peekable();
        while let Some(seg) = tab_parts.next() {
            if !seg.is_empty() {
                out.push_str(r#"<w:t xml:space="preserve">"#);
                push_xml_escaped(out, seg);
                out.push_str("</w:t>");
            }
            if tab_parts.peek().is_some() {
                out.push_str("<w:tab/>");
            }
        }
        if parts.peek().is_some() {
            out.push_str("<w:br/>");
        }
    }
    out.push_str("</w:r>");
}

fn rgb_to_ooxml_highlight(c: ColorRgb) -> Option<&'static str> {
    match (c.r, c.g, c.b) {
        (255, 255, 0) => Some("yellow"),
        (0, 255, 0) => Some("green"),
        (0, 255, 255) => Some("cyan"),
        (255, 0, 255) => Some("magenta"),
        (255, 0, 0) => Some("red"),
        (0, 0, 255) => Some("blue"),
        (211, 211, 211) => Some("lightGray"),
        _ => None,
    }
}

pub fn push_xml_escaped(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // XML 1.0 geçersiz kontrol karakterlerini temizle
            '\x00'..='\x08' | '\x0B' | '\x0C' | '\x0E'..='\x1F' => {}
            _ => out.push(c),
        }
    }
}
