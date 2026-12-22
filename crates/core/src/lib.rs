//! `anvilwrite-core` — AnvilWrite zengin metin belge modeli ve sayfa motoru.

pub mod document;
pub mod page;
pub mod review;
pub mod style;
pub mod templates;

pub use document::{
    Block, Document, DocumentStats, FindReplaceOptions, HeadingOutlineItem, ImageBlock, Paragraph,
    SearchMatch, TableBlock, TableCell, TextRun, UndoHistory,
};
pub use templates::DocumentTemplate;
pub use page::{
    Orientation, PageBorderStyle, PageMargins, PageSetup, PageSize, Watermark, PT_PER_MM,
    PX_PER_PT, TWIPS_PER_PT,
};
pub use review::{
    diff_documents, Bookmark, ChangeKind, DiffLine, DocumentComment, Footnote, TrackedChange,
};
pub use style::{
    to_lower_tr, to_upper_tr, transform_text_tr, Alignment, CaseTransform, ColorRgb, ListKind,
    ParagraphStyle, TextStyle,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_turkish_case_transforms() {
        assert_eq!(
            transform_text_tr("istanbul ışık", CaseTransform::Uppercase),
            "İSTANBUL IŞIK"
        );
        assert_eq!(
            transform_text_tr("İSTANBUL IŞIK", CaseTransform::Lowercase),
            "istanbul ışık"
        );
        assert_eq!(
            transform_text_tr("istanbul ve ığdır", CaseTransform::TitleCase),
            "İstanbul Ve Iğdır"
        );
        assert_eq!(
            transform_text_tr("merhaba dünya. ikinci cümle!", CaseTransform::SentenceCase),
            "Merhaba dünya. İkinci cümle!"
        );
    }

    #[test]
    fn test_run_range_styling_and_merging() {
        let mut p = Paragraph::with_text(1, "Merhaba Dünya", TextStyle::default());
        p.apply_style_range(8, 13, |st| {
            st.bold = true;
            st.color = Some(ColorRgb::WORD_BLUE);
        });
        assert_eq!(p.runs.len(), 2);
        assert_eq!(p.runs[0].text, "Merhaba ");
        assert!(!p.runs[0].style.bold);
        assert_eq!(p.runs[1].text, "Dünya");
        assert!(p.runs[1].style.bold);

        // Tekrar aynı stile getirildiğinde tek run'a birleşmeli
        p.apply_style_all(|st| {
            st.bold = false;
            st.color = None;
        });
        assert_eq!(p.runs.len(), 1);
        assert_eq!(p.plain_text(), "Merhaba Dünya");
    }

    #[test]
    fn test_find_and_replace_turkish_and_whole_word() {
        let mut doc = Document::new_blank("Test", "Calibri", 11.0);
        doc.blocks[0]
            .as_paragraph_mut()
            .unwrap()
            .set_plain_text_preserving_style("İstanbul ve istanbulspor güzeldir.".to_string());

        let m_all = doc.find_all(
            "istanbul",
            &FindReplaceOptions {
                match_case: false,
                whole_word: false,
            },
        );
        assert_eq!(m_all.len(), 2);

        let m_whole = doc.find_all(
            "istanbul",
            &FindReplaceOptions {
                match_case: false,
                whole_word: true,
            },
        );
        assert_eq!(m_whole.len(), 1);

        let replaced = doc.replace_all(
            "istanbul",
            "Ankara",
            &FindReplaceOptions {
                match_case: false,
                whole_word: true,
            },
        );
        assert_eq!(replaced, 1);
        assert_eq!(
            doc.blocks[0].as_paragraph().unwrap().plain_text(),
            "Ankara ve istanbulspor güzeldir."
        );
    }

    #[test]
    fn test_undo_redo_and_heading_outline() {
        let mut doc = Document::default();
        let mut history = UndoHistory::default();

        history.push(doc.clone());
        doc.push_paragraph("Giriş", ParagraphStyle::Heading1);
        doc.push_paragraph("Alt Bölüm", ParagraphStyle::Heading2);

        let outline = doc.heading_outline();
        assert_eq!(outline.len(), 2);
        assert_eq!(outline[0].level, 1);
        assert_eq!(outline[0].text, "Giriş");
        assert_eq!(outline[1].level, 2);

        doc = history.undo(&doc).unwrap();
        assert_eq!(doc.heading_outline().len(), 0);
        doc = history.redo(&doc).unwrap();
        assert_eq!(doc.heading_outline().len(), 2);
    }

    #[test]
    fn test_numbered_list_counter() {
        let mut doc = Document::default();
        doc.blocks.clear();
        for txt in ["Birinci", "İkinci", "Üçüncü"] {
            let idx = doc.push_paragraph(txt, ParagraphStyle::Normal);
            doc.blocks[idx].as_paragraph_mut().unwrap().list_kind = ListKind::Numbered;
        }
        assert_eq!(doc.numbered_list_index(0), 1);
        assert_eq!(doc.numbered_list_index(1), 2);
        assert_eq!(doc.numbered_list_index(2), 3);
    }

    #[test]
    fn test_table_and_templates_operations() {
        let mut doc = DocumentTemplate::CorporateReport.build("Calibri", "mertdmrc8");
        assert!(doc.blocks.iter().any(|b| matches!(b, Block::Table(_))));
        assert!(doc.heading_outline().len() >= 3);

        let tidx = doc.insert_table_after(0, 2, 3);
        let tbl = doc.blocks[tidx].as_table_mut().unwrap();
        assert_eq!(tbl.rows.len(), 2);
        assert_eq!(tbl.col_count(), 3);
        tbl.add_row();
        tbl.add_col();
        assert_eq!(tbl.rows.len(), 3);
        assert_eq!(tbl.col_count(), 4);
        tbl.remove_last_row();
        tbl.remove_last_col();
        assert_eq!(tbl.rows.len(), 2);
        assert_eq!(tbl.col_count(), 3);

        for &tpl in DocumentTemplate::ALL {
            let built = tpl.build("Calibri", "Test");
            assert!(!built.blocks.is_empty());
        }
    }

    #[test]
    fn test_phase3_toc_cover_comments_footnotes_track_changes_and_diff() {
        let mut doc = Document::new_blank("Rapor", "Calibri", 11.0);
        doc.blocks.clear();
        doc.push_paragraph("Giriş Bölümü", ParagraphStyle::Heading1);
        let p1_idx = doc.push_paragraph("İlk paragraf metni.", ParagraphStyle::Normal);
        doc.push_paragraph("Sonuç Bölümü", ParagraphStyle::Heading1);

        let toc_count = doc.insert_or_update_toc();
        assert_eq!(toc_count, 2);
        assert_eq!(doc.blocks[0].as_paragraph().unwrap().plain_text(), "İÇİNDEKİLER");

        doc.insert_cover_page("AnvilWrite Raporu", "2026 Değerlendirmesi", "mertdmrc8");
        assert!(doc.blocks.iter().any(|b| matches!(b, Block::PageBreak)));

        let pid = doc.blocks[p1_idx].as_paragraph().map(|p| p.id).unwrap_or(1);
        doc.add_comment(pid, "mertdmrc8".into(), "22.12.2026".into(), "Kontrol edildi.".into());
        assert_eq!(doc.comments.len(), 1);
        let fn_num = doc.add_footnote(pid, "Kaynak: Anvil Teknik Notu".into());
        assert_eq!(fn_num, 1);
        doc.add_bookmark("ozet".into(), 0);
        assert_eq!(doc.bookmarks.len(), 1);

        doc.track_changes_enabled = true;
        let idx = doc.push_paragraph("Yeni metin", ParagraphStyle::Normal);
        doc.record_tracked_change(idx, "mertdmrc8".into(), ChangeKind::Edit, "Eski metin".into(), "Yeni metin".into());
        assert_eq!(doc.tracked_changes.len(), 1);
        let cid = doc.tracked_changes[0].id;
        doc.reject_tracked_change(cid);
        assert_eq!(doc.blocks[idx].as_paragraph().unwrap().plain_text(), "Eski metin");

        let mut doc_b = doc.clone();
        doc_b.push_paragraph("Eklenen yeni satır", ParagraphStyle::Normal);
        let diff = diff_documents(&doc, &doc_b);
        assert!(diff.iter().any(|d| matches!(d, DiffLine::Added(s) if s == "Eklenen yeni satır")));
    }
}
