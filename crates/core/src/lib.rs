//! `anvilwrite-core` — AnvilWrite zengin metin belge modeli ve sayfa motoru.

pub mod autoformat;
pub mod document;
pub mod equation;
pub mod mail_merge;
pub mod page;
pub mod review;
pub mod spellcheck;
pub mod style;
pub mod templates;

pub use autoformat::{apply_smart_typography, evaluate_autoformat, is_horizontal_rule_trigger, AutoFormatAction};
pub use document::{
    current_date_dd_mm_yyyy_tr, format_roman_lower, turkish_sort_key, Block, CalloutBlock,
    CalloutKind, ChartBlock, ChartKind, CrossRef, CrossRefKind, Document, DocumentStats,
    DocumentStyleSet, FindReplaceOptions, HeadingOutlineItem, ImageBlock, ImageBorderStyle,
    ImagePositionMode, LinkedGridSource, Paragraph, ReadabilityReport, SearchMatch, ShapeBlock,
    ShapeKind, StaleFieldsReport, TableBlock, TableCell, TableStylePreset, TextRun,
    TypographyAuditReport, TypographyCleanOptions, UndoHistory,
};
pub use equation::{format_latex_to_unicode, EquationBlock, EQUATION_PRESETS};
pub use mail_merge::{merge_all_rows_into_document, merge_document_for_row, MailMergeData};
pub use spellcheck::{SpellChecker, SpellIssue};
pub use templates::DocumentTemplate;
pub use page::{
    Orientation, PageBorderStyle, PageMargins, PageSetup, PageSize, Watermark, PT_PER_MM,
    PX_PER_PT, TWIPS_PER_PT,
};
pub use review::{
    diff_documents, Bookmark, ChangeKind, CitationSource, CitationStyle, DiffLine,
    DocumentComment, Footnote, TrackedChange,
};
pub use style::{
    to_lower_tr, to_upper_tr, transform_text_tr, Alignment, CaseTransform, ColorRgb, ListKind,
    ParagraphStyle, StyleDefinition, TextStyle,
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

    #[test]
    fn test_academic_article_auto_numbering_two_pass_toc_and_apa_ieee_citations() {
        let mut doc = DocumentTemplate::AcademicArticle.build("Times New Roman", "Dr. Mert Demirci");
        assert!(doc.page_setup.different_first_page);
        assert!(doc.auto_number_headings);
        assert!(doc.sources.len() >= 2);

        let (_pmap, total_pages) = doc.compute_block_page_map();
        assert!(
            total_pages >= 4,
            "Akademik makale şablonu en az 4 sayfa olmalı, mevcut: {}",
            total_pages
        );

        let outline = doc.heading_outline();
        assert!(
            outline.iter().any(|h| h.text.starts_with("1. Giriş")),
            "Otomatik 1. Giriş numaralandırması eksik: {:?}",
            outline
        );
        assert!(
            outline.iter().any(|h| h.text.starts_with("2.1. Veri Seti")),
            "Otomatik 2.1. alt başlık numaralandırması eksik: {:?}",
            outline
        );
        // ÖZET ve KAYNAKÇA numara almamalı
        assert!(
            outline.iter().any(|h| h.text == "ÖZET"),
            "ÖZET başlığı numarasız korunmalı: {:?}",
            outline
        );
        assert!(
            outline.iter().any(|h| h.text == "KAYNAKÇA"),
            "KAYNAKÇA başlığı numarasız korunmalı: {:?}",
            outline
        );

        // İki geçişli TOC her başlığın gerçek sayfa numarasını içermeli!
        let plain = doc.to_plain_text();
        assert!(plain.contains("İÇİNDEKİLER"));
        for h in &outline {
            let expected_tail = format!("\t{}", h.page_number);
            assert!(
                plain.lines().any(|l| l.contains(&h.text) && l.ends_with(&expected_tail)),
                "İçindekiler satırı gerçek sayfa numarasını ({}) içermiyor: başlık='{}'",
                h.page_number,
                h.text
            );
        }

        // Yeni kaynak ekle + metin içi APA 7 atıf + IEEE geçişi + Kaynakça güncelleme
        let sid = doc.add_source(
            "Demirci, M.",
            "2026",
            "AnvilWrite Belge Motoru",
            "Anvil Yayınları",
            "https://github.com/mertdmrc8/AnvilWrite",
        );
        let target_idx = doc.push_paragraph("Bu çalışmada bellek yönetimi incelenmiştir", ParagraphStyle::Normal);
        let apa_cite = doc.insert_citation(target_idx, sid).unwrap();
        assert_eq!(apa_cite, "(Demirci, 2026)");

        doc.citation_style = CitationStyle::Ieee;
        let ieee_cite = doc.insert_citation(target_idx, sid).unwrap();
        assert_eq!(ieee_cite, "[3]");

        let bib_count = doc.insert_or_update_bibliography();
        assert_eq!(bib_count, 3);
        assert!(doc.to_plain_text().contains("[3] Demirci, M., \"AnvilWrite Belge Motoru,\""));
    }

    #[test]
    fn test_16_styles_heading_1_to_6_and_live_editable_style_definitions() {
        assert_eq!(ParagraphStyle::ALL.len(), 16);
        assert_eq!(ParagraphStyle::HEADINGS.len(), 6);

        let mut doc = Document::new_blank("Stil Testi", "Times New Roman", 12.0);
        doc.auto_number_headings = true;
        doc.blocks.clear();

        let h1 = doc.push_paragraph("Ana Bölüm", ParagraphStyle::Heading1);
        let h2 = doc.push_paragraph("Alt Bölüm", ParagraphStyle::Heading2);
        let h5 = doc.push_paragraph("Derin Alt Başlık", ParagraphStyle::Heading5);
        let h6 = doc.push_paragraph("En Alt Başlık", ParagraphStyle::Heading6);
        let h1_b = doc.push_paragraph("İkinci Ana Bölüm", ParagraphStyle::Heading1);

        assert_eq!(doc.heading_number_prefix(h1), "1. ");
        assert_eq!(doc.heading_number_prefix(h2), "1.1. ");
        assert!(doc.heading_number_prefix(h5).ends_with(".1. "));
        assert!(doc.heading_number_prefix(h6).ends_with(".1.1. "));
        assert_eq!(doc.heading_number_prefix(h1_b), "2. ");

        // MS Word "Stili Değiştir": Heading1'i kırmızı, 22pt, ortalı ve TÜMÜ BÜYÜK yap -> her iki Heading1 anında güncellenmeli!
        let mut custom_h1 = doc.resolve_style_def(ParagraphStyle::Heading1);
        custom_h1.font_size = 22.0;
        custom_h1.color = Some(ColorRgb::new(153, 27, 27));
        custom_h1.alignment = Alignment::Center;
        custom_h1.all_caps = true;
        custom_h1.border_bottom = true;

        let updated = doc.update_style_definition(ParagraphStyle::Heading1, custom_h1, true);
        assert_eq!(updated, 2);

        let p1 = doc.blocks[h1].as_paragraph().unwrap();
        assert_eq!(p1.plain_text(), "ANA BÖLÜM");
        assert_eq!(p1.alignment, Alignment::Center);
        assert!(p1.border_bottom);
        assert_eq!(p1.primary_style().color, Some(ColorRgb::new(153, 27, 27)));
        assert!((p1.primary_style().font_size - 22.0).abs() < 0.01);

        // Varsayılana sıfırlama her iki Heading1'i geri almalı
        let reset_cnt = doc.reset_style_definition(ParagraphStyle::Heading1, true);
        assert_eq!(reset_cnt, 2);
        assert_eq!(
            doc.blocks[h1].as_paragraph().unwrap().primary_style().color,
            ParagraphStyle::Heading1.default_color()
        );
    }

    #[test]
    fn test_v3_smart_run_sync_partial_selection_and_cursor_split() {
        let mut doc = Document::new_blank("Akıcılık Testi", "Calibri", 11.0);
        doc.blocks[0]
            .as_paragraph_mut()
            .unwrap()
            .set_plain_text_preserving_style("Merhaba Dünya Rust".to_string());

        // Yalnızca "Dünya" (8..13) kalın ve mavi olsun
        doc.blocks[0]
            .as_paragraph_mut()
            .unwrap()
            .apply_style_range(8, 13, |st| {
                st.bold = true;
                st.color = Some(ColorRgb::WORD_BLUE);
            });

        // Sona metin eklendiğinde "Dünya" hâlâ kalın + mavi kalmalı!
        doc.blocks[0]
            .as_paragraph_mut()
            .unwrap()
            .sync_plain_text_smart("Merhaba Dünya Rust v3.0".to_string());
        let p0 = doc.blocks[0].as_paragraph().unwrap();
        assert_eq!(p0.runs.len(), 3);
        assert!(p0.runs[1].style.bold && p0.runs[1].text == "Dünya");
        assert!(!p0.runs[2].style.bold && p0.runs[2].text == " Rust v3.0");

        // İmleç "Dünya"nın ortasındayken (char 10) Enter -> iki paragrafa run stilleri korunarak bölünmeli!
        let next_idx = doc.split_paragraph_at(0, 10);
        assert_eq!(next_idx, 1);
        assert_eq!(doc.blocks[0].as_paragraph().unwrap().plain_text(), "Merhaba Dü");
        assert_eq!(doc.blocks[1].as_paragraph().unwrap().plain_text(), "nya Rust v3.0");
        assert!(doc.blocks[1].as_paragraph().unwrap().runs[0].style.bold);
    }

    #[test]
    fn test_v3_autoformat_table_formulas_callouts_spellcheck_and_mail_merge() {
        // 1. AutoFormat As You Type
        assert_eq!(
            evaluate_autoformat("- Birinci madde", ListKind::None),
            AutoFormatAction::ConvertToList {
                kind: ListKind::Bullet,
                remaining_text: "Birinci madde".into()
            }
        );
        assert_eq!(
            evaluate_autoformat("1. İlk adım", ListKind::None),
            AutoFormatAction::ConvertToList {
                kind: ListKind::Numbered,
                remaining_text: "İlk adım".into()
            }
        );
        assert_eq!(apply_smart_typography("Anvil (c) 2026 -> v3.0..."), "Anvil © 2026 → v3.0…");
        assert!(is_horizontal_rule_trigger("---"));

        // 2. Tablo Formülleri, Sıralama ve Hazır Stiller
        let mut tbl = TableBlock::new(1, 4, 2);
        tbl.rows[0][0].text = "Kalem".into();
        tbl.rows[0][1].text = "Tutar".into();
        tbl.rows[1][0].text = "Zeytin".into();
        tbl.rows[1][1].text = "100".into();
        tbl.rows[2][0].text = "Armut".into();
        tbl.rows[2][1].text = "250".into();
        tbl.rows[3][0].text = "Toplam".into();
        assert_eq!(tbl.evaluate_formula(3, 1, "=TOPLA(YUKARI)").as_deref(), Some("350"));
        assert_eq!(tbl.evaluate_formula(3, 1, "=ORTALAMA(YUKARI)").as_deref(), Some("175"));
        assert_eq!(tbl.evaluate_formula(3, 1, "=SAY(YUKARI)").as_deref(), Some("2"));
        tbl.sort_by_column(0, true);
        assert_eq!(tbl.rows[1][0].text, "Armut");
        tbl.apply_preset(TableStylePreset::AcademicApa7);
        assert!(!tbl.show_borders);

        // 3. Callout, Tablolar/Şekiller Listesi ve Çapraz Başvuru
        let mut doc = Document::new_blank("V3", "Calibri", 11.0);
        let cidx = doc.insert_callout_after(0, CalloutKind::Warning, "Dikkat", "Önemli kontrol");
        assert!(matches!(doc.blocks[cidx], Block::Callout(_)));
        let tidx = doc.insert_table_after(cidx, 2, 2);
        doc.blocks[tidx].as_table_mut().unwrap().caption = "Tablo 1: Bütçe".into();
        assert_eq!(doc.insert_or_update_list_of_tables(), 1);
        assert!(doc.to_plain_text().contains("TABLOLAR LİSTESİ"));
        assert!(!doc.cross_reference_targets().is_empty());

        // 4. Türkçe + İngilizce Yazım Denetimi (Spell Checker)
        let mut sc = SpellChecker::new();
        let issues = sc.check_text("Herkez yalnıs perfromans raporu yazdı.");
        assert!(issues.iter().any(|(w, _, _, s)| w == "Herkez" && s.iter().any(|x| x == "Herkes")));
        assert!(issues.iter().any(|(w, _, _, s)| w == "yalnıs" && s.iter().any(|x| x == "yanlış")));
        assert!(issues.iter().any(|(w, _, _, s)| w == "perfromans" && s.iter().any(|x| x == "performans")));
        sc.add_user_word("yalnıs");
        assert!(sc.is_word_valid("yalnıs"));

        // 5. Adres Mektup Birleştirme (Mail Merge — Türkçe `;` CSV)
        let csv = "Ad;Kurum\nAyşe;Anvil A.Ş.\nMehmet;Bilişim Ltd.";
        let data = MailMergeData::parse_csv(csv);
        assert_eq!(data.rows.len(), 2);
        let mut tpl = Document::new_blank("Davetiye", "Calibri", 11.0);
        tpl.blocks[0]
            .as_paragraph_mut()
            .unwrap()
            .set_plain_text_preserving_style("Sayın «Ad», «Kurum» adına davetlisiniz.".into());
        let merged = merge_all_rows_into_document(&tpl, &data);
        let mtxt = merged.to_plain_text();
        assert!(mtxt.contains("Sayın Ayşe, Anvil A.Ş. adına davetlisiniz."));
        assert!(mtxt.contains("Sayın Mehmet, Bilişim Ltd. adına davetlisiniz."));
        assert!(merged.blocks.iter().any(|b| matches!(b, Block::PageBreak)));
    }

    #[test]
    fn test_v31_cell_merge_split_charts_equations_and_tdk_dictionary() {
        // 1. Tablo hücre birleştirme (sağa + aşağı) ve tekrar bölme
        let mut tbl = TableBlock::new(10, 3, 3);
        tbl.rows[0][0].text = "Başlık A".into();
        tbl.rows[0][1].text = "Başlık B".into();
        tbl.rows[1][0].text = "Satır 1".into();
        tbl.rows[2][0].text = "Satır 2".into();
        assert!(tbl.merge_right(0, 0));
        assert_eq!(tbl.rows[0][0].col_span, 2);
        assert!(tbl.rows[0][1].merged_hidden);
        assert!(tbl.rows[0][0].text.contains("Başlık A") && tbl.rows[0][0].text.contains("Başlık B"));

        assert!(tbl.merge_down(1, 0));
        assert_eq!(tbl.rows[1][0].row_span, 2);
        assert!(tbl.rows[2][0].merged_hidden);

        assert!(tbl.split_cell(0, 0));
        assert_eq!(tbl.rows[0][0].col_span, 1);
        assert!(!tbl.rows[0][1].merged_hidden);

        // 2. LaTeX -> Unicode Akademik Denklem Motoru + Otomatik Denklem Numaralandırma
        let quad = format_latex_to_unicode(EQUATION_PRESETS[0].1);
        assert!(quad.contains("±") && quad.contains("√(") && quad.contains("²"));
        let euler = format_latex_to_unicode(r"e^{i\pi} + 1 = 0");
        assert!(euler.contains("π"));

        let mut doc = Document::new_blank("v3.1 Test", "Calibri", 11.0);
        let c_idx = doc.insert_chart_after(0, ChartKind::Pie);
        assert!(doc.blocks[c_idx].as_chart().is_some());
        let eq1 = doc.insert_equation_after(c_idx, EQUATION_PRESETS[0].1, "Kuadratik");
        let eq2 = doc.insert_equation_after(eq1, EQUATION_PRESETS[2].1, "Euler");
        assert_eq!(doc.equation_number(eq1), 1);
        assert_eq!(doc.equation_number(eq2), 2);
        assert_eq!(doc.insert_or_update_list_of_figures(), 1);
        assert!(doc.to_plain_text().contains("ŞEKİLLER LİSTESİ"));

        // 3. Genişletilmiş TDK Türkçe Sözlük + 2 Aşamalı Ek Kök Bulucu + Yeni Yazım Düzeltmeleri
        let sc = SpellChecker::new();
        assert!(sc.is_word_valid("mühendisliklerinden"));
        assert!(sc.is_word_valid("üniversitelerimizde"));
        assert!(sc.is_word_valid("bilgisayarlarımızın"));
        let issues = sc.check_text("Yeni mühendsilik ve akedemik progam hazırlandı.");
        assert!(issues.iter().any(|(w, _, _, s)| w == "mühendsilik" && s.iter().any(|x| x == "mühendislik")));
        assert!(issues.iter().any(|(w, _, _, s)| w == "akedemik" && s.iter().any(|x| x == "akademik")));
        assert!(issues.iter().any(|(w, _, _, s)| w == "progam" && s.iter().any(|x| x == "program")));
    }

    #[test]
    fn test_v360_spellcheck_suggest_style_sets_table_ops_figures_and_endnotes() {
        // 1. SpellChecker::suggest(word, max) — Levenshtein <= 2 + custom_words + Türkçe küçük harf
        let mut sc = SpellChecker::new();
        let s1 = sc.suggest("yalnıs", 4);
        assert!(!s1.is_empty() && s1.len() <= 4);
        assert_eq!(s1[0], "yanlış");
        let s_cap = sc.suggest("İstanbuls", 3);
        assert!(s_cap.iter().any(|w| w == "İstanbul"), "s_cap={:?}", s_cap);
        sc.custom_words.insert("anvilwrite".to_string());
        let s_custom = sc.suggest("anvilwrit", 3);
        assert!(
            s_custom.iter().any(|w| w == "anvilwrite"),
            "Özel sözlük önerisi bekleniyordu: {:?}",
            s_custom
        );
        assert_eq!(sc.suggest("yalnıs", 2).len(), 2);

        // 2. Belge Stil Setleri (4 önayar)
        let mut doc = Document::new_blank("Stil Seti", "Calibri", 11.0);
        doc.blocks.clear();
        let h_idx = doc.push_paragraph("Giriş", ParagraphStyle::Heading1);
        let b_idx = doc.push_paragraph("Gövde metni.", ParagraphStyle::Normal);
        for &set in DocumentStyleSet::ALL {
            let updated = doc.apply_style_set(set);
            assert_eq!(updated, 2);
            assert_eq!(doc.default_font, set.body_font());
            let hp = doc.blocks[h_idx].as_paragraph().unwrap();
            let bp = doc.blocks[b_idx].as_paragraph().unwrap();
            assert_eq!(hp.primary_style().font_family, set.heading_font());
            assert_eq!(hp.primary_style().color, Some(set.accent_color()));
            assert_eq!(bp.primary_style().font_family, set.body_font());
            assert!((bp.line_spacing - set.line_spacing()).abs() < 0.01);
        }

        // 3. Metin <-> Tablo dönüşümü (otomatik ayırıcı algılama) ve sütun sıralama (sayısal + Türkçe alfabe)
        let mut tdoc = Document::new_blank("Tablo Ops", "Calibri", 11.0);
        tdoc.blocks.clear();
        tdoc.push_paragraph(
            "Şehir;Nüfus\nŞanlıurfa;2100\nÇankaya;940\nAdana;2200\nCeyhan;160",
            ParagraphStyle::Normal,
        );
        assert!(tdoc.convert_paragraph_to_table(0, None));
        assert!(matches!(tdoc.blocks[0], Block::Table(_)));
        {
            let tbl = tdoc.blocks[0].as_table().unwrap();
            assert_eq!(tbl.rows.len(), 5);
            assert_eq!(tbl.col_count(), 2);
            assert!(tbl.header_row && tbl.rows[0][0].bold);
        }

        // Sayısal sütun artan sıralama (başlık satırı korunur!)
        assert!(tdoc.sort_table_by_column(0, 1, true, true));
        {
            let tbl = tdoc.blocks[0].as_table().unwrap();
            assert_eq!(tbl.rows[0][0].text, "Şehir");
            assert_eq!(tbl.rows[1][1].text, "160");
            assert_eq!(tbl.rows[2][1].text, "940");
            assert_eq!(tbl.rows[3][1].text, "2100");
            assert_eq!(tbl.rows[4][1].text, "2200");
        }

        // Türkçe alfabe sırası (A < C < Ç < Ş)
        assert!(tdoc.sort_table_by_column(0, 0, true, true));
        {
            let tbl = tdoc.blocks[0].as_table().unwrap();
            assert_eq!(tbl.rows[1][0].text, "Adana");
            assert_eq!(tbl.rows[2][0].text, "Ceyhan");
            assert_eq!(tbl.rows[3][0].text, "Çankaya");
            assert_eq!(tbl.rows[4][0].text, "Şanlıurfa");
        }

        // Tabloyu tekrar metne çevir
        assert!(tdoc.convert_table_to_text(0, "\t"));
        assert_eq!(tdoc.blocks.len(), 5);
        assert_eq!(tdoc.blocks[0].as_paragraph().unwrap().plain_text(), "Şehir\tNüfus");
        assert_eq!(tdoc.blocks[1].as_paragraph().unwrap().plain_text(), "Adana\t2200");

        // 4. Şekiller ve Tablolar Dizini + Sonnotlar (Roma rakamları)
        let mut fdoc = Document::new_blank("Akademik", "Times New Roman", 12.0);
        fdoc.blocks.clear();
        let p0 = fdoc.push_paragraph("İlk bulgu paragrafı.", ParagraphStyle::Normal);
        let t0 = fdoc.insert_table_after(p0, 2, 2);
        fdoc.blocks[t0].as_table_mut().unwrap().caption = "Tablo 1: Deney Sonuçları".into();
        let ch0 = fdoc.insert_chart_after(t0, ChartKind::Bar);
        fdoc.blocks[ch0].as_chart_mut().unwrap().caption = "Şekil 1: Performans Grafiği".into();
        let cap_p = fdoc.push_paragraph("Figure 2: Architecture Overview", ParagraphStyle::Caption);

        let en1 = fdoc.add_endnote(p0, "Birinci sonnot açıklaması.".into());
        let en2 = fdoc.add_endnote(cap_p, "İkinci sonnot kaynağı.".into());
        assert_eq!(en1, 1);
        assert_eq!(en2, 2);
        assert_eq!(fdoc.endnotes.len(), 2);
        assert_eq!(format_roman_lower(1), "i");
        assert_eq!(format_roman_lower(4), "iv");
        assert!(fdoc.blocks[p0].as_paragraph().unwrap().plain_text().contains("[i]"));
        assert!(fdoc.blocks[cap_p].as_paragraph().unwrap().plain_text().contains("[ii]"));
        assert!(fdoc.to_plain_text().contains("SONNOTLAR"));

        let tof_count = fdoc.generate_table_of_figures(0);
        assert_eq!(tof_count, 3, "Tablo + Grafik + Figure altyazı = 3 öğe olmalı");
        assert_eq!(
            fdoc.blocks[0].as_paragraph().unwrap().plain_text(),
            "ŞEKİLLER VE TABLOLAR DİZİNİ"
        );
        assert!(fdoc.is_toc_entry_at(1), "Şekiller Dizini satırı tıklanabilir olmalı!");
        let target = fdoc.find_figure_or_table_target("Tablo 1: Deney Sonuçları");
        assert!(target.is_some(), "Tablo hedefi bulunmalı!");
    }

    #[test]
    fn test_v370_multicolumn_crossref_atesman_and_linked_table_core() {
        // 1. PageSetup multi-column defaults & serde backward-compat + Paragraph::column_break_before
        let mut doc = Document::new_blank("v3.7.0 Core", "Calibri", 11.0);
        assert_eq!(doc.page_setup.columns, 1);
        assert!((doc.page_setup.column_gap_mm - 8.0).abs() < 0.01);
        doc.page_setup.columns = 3;
        doc.page_setup.column_gap_mm = 10.0;
        doc.blocks.clear();

        let h1_idx = doc.push_paragraph("Giriş", ParagraphStyle::Heading1);
        let p_intro = doc.push_paragraph(
            "AnvilWrite yerel performans ve Türkçe okunabilirlik için tasarlandı. Kısa cümleler okunabilirliği artırır. Performans analizi önemlidir.",
            ParagraphStyle::Normal,
        );
        let p_col2 = doc.push_paragraph("İkinci sütun başlangıcı.", ParagraphStyle::Normal);
        doc.blocks[p_col2].as_paragraph_mut().unwrap().column_break_before = true;
        assert!(doc.blocks[p_col2].as_paragraph().unwrap().column_break_before);

        // 2. Smart Cross-References (Heading, Figure, Table) + dynamic renumbering via refresh_cross_references!
        let tbl1 = doc.insert_table_after(p_col2, 2, 2);
        let tbl1_id = doc.blocks[tbl1].block_id().unwrap();
        let ch1 = doc.insert_chart_after(tbl1, ChartKind::Bar);
        let ch1_id = doc.blocks[ch1].block_id().unwrap();
        let h1_id = doc.blocks[h1_idx].block_id().unwrap();

        let ref_h = doc
            .insert_cross_reference(p_intro, h1_id, CrossRefKind::Heading)
            .unwrap();
        let ref_t = doc
            .insert_cross_reference(p_intro, tbl1_id, CrossRefKind::Table)
            .unwrap();
        let ref_f = doc
            .insert_cross_reference(p_intro, ch1_id, CrossRefKind::Figure)
            .unwrap();
        assert_eq!(ref_h, "Bkz. Bölüm 1");
        assert_eq!(ref_t, "Bkz. Tablo 1");
        assert_eq!(ref_f, "Bkz. Şekil 1");
        assert_eq!(doc.cross_refs.len(), 3);

        // Insert a new Table and a new Chart BEFORE the original ones so numbering shifts 1 -> 2!
        let early_tbl = doc.insert_table_after(p_intro, 2, 2);
        doc.insert_chart_after(early_tbl, ChartKind::Pie);
        let updated = doc.refresh_cross_references();
        assert_eq!(updated, 2, "Tablo 1 -> Tablo 2 ve Şekil 1 -> Şekil 2 güncellenmeli");
        let refreshed_text = doc.blocks[p_intro].as_paragraph().unwrap().plain_text();
        assert!(refreshed_text.contains("Bkz. Tablo 2"), "refreshed={}", refreshed_text);
        assert!(refreshed_text.contains("Bkz. Şekil 2"), "refreshed={}", refreshed_text);
        assert!(refreshed_text.contains("Bkz. Bölüm 1"), "refreshed={}", refreshed_text);

        // 3. Ateşman (1997) Turkish Readability Analysis
        let mut rdoc = Document::new_blank("Okunabilirlik", "Calibri", 11.0);
        rdoc.blocks.clear();
        rdoc.push_paragraph(
            "Ali eve gel. Top oyna. Güzel hava var. Türkçe yazılım hızlı çalışır. Yazılım kalitesi yazılım başarısını artırır.",
            ParagraphStyle::Normal,
        );
        let report = rdoc.analyze_readability();
        assert!(report.words >= 15);
        assert!(report.sentences >= 5);
        assert!(report.syllables >= report.words);
        assert!((0.0..=100.0).contains(&report.atesman_score));
        assert!(
            matches!(
                report.level_label_tr.as_str(),
                "Çok Kolay" | "Kolay" | "Orta" | "Zor" | "Çok Zor"
            ),
            "level={}",
            report.level_label_tr
        );
        assert!(report.speaking_time_secs >= report.reading_time_secs);
        assert!(
            report.top_words.iter().any(|(w, c)| w == "yazılım" && *c == 3),
            "top_words={:?}",
            report.top_words
        );

        // 4. LinkedGridSource on TableBlock
        let mut tbl = TableBlock::new(99, 2, 2);
        tbl.linked_grid_source = Some(LinkedGridSource {
            source_path: "C:\\Data\\butce.csv".to_string(),
            sheet_name: "Gelir".to_string(),
            range_a1: "A1:C5".to_string(),
        });
        assert_eq!(tbl.linked_grid_source.as_ref().unwrap().sheet_name, "Gelir");
        assert_eq!(tbl.linked_grid_source.as_ref().unwrap().range_a1, "A1:C5");
    }

    #[test]
    fn test_v380_versions_typography_cleaner_dynamic_hf_tokens_and_shapes() {
        // 1. Akıllı Belge & Tipografi Temizleyici (audit + clean + Kod paragrafı koruması + zengin run koruması)
        let mut doc = Document::new_blank("v3.8.0 Raporu", "Calibri", 11.0);
        doc.author = "Dr. Ayşe Yılmaz".to_string();
        doc.blocks.clear();

        let p1 = doc.push_paragraph(
            "Bu  metin   \"tipografik\" -- harika...   ",
            ParagraphStyle::Normal,
        );
        // Zengin run stilini bozmadan temizlendiğini doğrula
        doc.blocks[p1]
            .as_paragraph_mut()
            .unwrap()
            .apply_style_range(0, 2, |st| st.bold = true);

        // 3 ardışık boş paragraf -> en fazla 1 kalmalı (2 fazlalık)
        doc.push_paragraph("", ParagraphStyle::Normal);
        doc.push_paragraph("   ", ParagraphStyle::Normal);
        doc.push_paragraph("", ParagraphStyle::Normal);
        // Kod paragrafına asla dokunulmamalı!
        let p_code = doc.push_paragraph("let s = \"a  --  ...\";  ", ParagraphStyle::Code);

        let audit = doc.audit_typography();
        assert!(audit.multiple_spaces >= 2, "multiple_spaces={}", audit.multiple_spaces);
        assert!(audit.trailing_whitespace >= 2, "trailing={}", audit.trailing_whitespace);
        assert_eq!(audit.straight_quotes, 2);
        assert_eq!(audit.dashes_and_ellipsis, 2);
        assert_eq!(audit.consecutive_empty_paragraphs, 2);
        assert!(audit.total_issues() >= 8);

        let fixed = doc.clean_typography(&TypographyCleanOptions::default());
        assert!(fixed >= 8, "fixed={}", fixed);

        let cleaned_p1 = doc.blocks[p1].as_paragraph().unwrap();
        assert_eq!(cleaned_p1.plain_text(), "Bu metin “tipografik” — harika…");
        assert!(cleaned_p1.runs[0].style.bold, "Zengin run stili korunmalı!");

        // Kod bloğu dokunulmamış olmalı
        let code_txt = doc
            .blocks
            .iter()
            .filter_map(|b| b.as_paragraph())
            .find(|p| p.style == ParagraphStyle::Code)
            .unwrap()
            .plain_text();
        assert_eq!(code_txt, "let s = \"a  --  ...\";  ");
        let _ = p_code;

        let audit_after = doc.audit_typography();
        assert_eq!(
            audit_after.total_issues(),
            0,
            "Temizlik sonrası 0 sorun kalmalı, kalan: {:?}",
            audit_after
        );

        // 2. Dinamik Üstbilgi / Altbilgi Alan Tokenları (TR + EN takma adlar)
        let resolved_tr = doc.resolve_header_footer_tokens(
            "{{BASLIK}} | {{YAZAR}} | {{TARIH}} | {{DOSYA}} — Sayfa {{SAYFA}} / {{TOPLAM_SAYFA}}",
            2,
            7,
            Some("tez_taslak.docx"),
        );
        assert!(resolved_tr.contains("v3.8.0 Raporu"));
        assert!(resolved_tr.contains("Dr. Ayşe Yılmaz"));
        assert!(resolved_tr.contains("tez_taslak.docx"));
        assert!(resolved_tr.contains("Sayfa 2 / 7"));
        assert!(!resolved_tr.contains("{{"));
        assert!(Document::template_has_page_token("Sayfa {{SAYFA}}"));
        assert!(Document::template_has_page_token("Page {{PAGE}}"));
        assert!(!Document::template_has_page_token("{{BASLIK}}"));

        let resolved_en = doc.resolve_header_footer_tokens(
            "Page {{PAGE}} of {{TOTAL_PAGES}} ({{DATE}})",
            3,
            9,
            None,
        );
        assert!(resolved_en.starts_with("Page 3 of 9 ("));
        assert!(!resolved_en.contains("{{"));

        // 3. Vektörel Şekil & Diyagram Blokları (5 tür + process_steps + stats + plain text)
        let mut last = doc.blocks.len() - 1;
        for &kind in ShapeKind::ALL {
            last = doc.insert_shape_after(last, kind);
            let sh = doc.blocks[last].as_shape().unwrap();
            assert_eq!(sh.kind, kind);
            assert!(!sh.title.is_empty());
            assert!(doc.blocks[last].block_id().is_some());
        }
        let steps_shape = doc
            .blocks
            .iter()
            .filter_map(|b| b.as_shape())
            .find(|s| s.kind == ShapeKind::ProcessSteps3)
            .unwrap();
        let steps = steps_shape.process_steps();
        assert_eq!(steps[0], "1. Planlama");
        assert_eq!(steps[1], "2. Uygulama");
        assert_eq!(steps[2], "3. Değerlendirme");

        let plain = doc.to_plain_text();
        assert!(plain.contains("[Şekil: Süreç Kutusu]"));
        assert!(plain.contains("[Şekil: Karar Baklavası]"));
        assert!(plain.contains("[Şekil: Akış Oku]"));
        assert!(plain.contains("[Şekil: Bilgi Şeridi]"));
        assert!(plain.contains("[Şekil: 3 Adımlı Süreç]"));

        let stats = doc.compute_stats();
        assert!(stats.words > 15);
    }

    #[test]
    fn test_round8_undo_dirty_after_saved_dup_bookmark_remap_and_turkish_bib_sort() {
        // 1. UndoHistory: kaydetme sonrası aynı anlık görüntüyle yeni düzenleme yapıldığında
        // `is_at_saved_state()` false olmalı ve redo yığını temizlenmeli!
        let mut doc = Document::new_blank("UndoGuard", "Calibri", 11.0);
        let mut hist = UndoHistory::default();
        hist.push(doc.clone()); // no-op simülasyonu (cur_rev=1, undo_stack=[A])
        hist.mark_saved(); // saved_rev=Some(1)
        assert!(hist.is_at_saved_state());
        hist.push(doc.clone()); // A -> B gerçek düzenleme öncesi push(A)
        doc.push_paragraph("Yeni paragraf", ParagraphStyle::Normal);
        assert!(
            !hist.is_at_saved_state(),
            "Kaydedilmiş durumdan sonra yapılan gerçek düzenleme kirli işaretlenmeli!"
        );
        let restored = hist.undo(&doc).expect("Undo geri dönebilmeli");
        assert!(
            hist.is_at_saved_state(),
            "Geri alma sonrası tekrar kaydedilmiş duruma dönülmeli!"
        );
        assert_eq!(restored.blocks.len(), 1);

        // 2. Bookmark ve TrackedChange indeksleri ekleme/bölme/birleştirme/tipografi temizliğinde kaymamalı!
        let mut bdoc = Document::new_blank("IndexRemap", "Calibri", 11.0);
        bdoc.blocks.clear();
        let i0 = bdoc.push_paragraph("Birinci", ParagraphStyle::Normal);
        let i1 = bdoc.push_paragraph("İkinci", ParagraphStyle::Normal);
        let i2 = bdoc.push_paragraph("Üçüncü", ParagraphStyle::Normal);
        bdoc.add_bookmark("hedef".into(), i2);
        bdoc.track_changes_enabled = true;
        bdoc.record_tracked_change(
            i2,
            "Test".into(),
            ChangeKind::Edit,
            "Eski".into(),
            "Üçüncü".into(),
        );
        let ins = bdoc.insert_paragraph_after(i0, false);
        assert_eq!(ins, 1);
        assert_eq!(bdoc.bookmarks[0].block_index, 3);
        assert_eq!(bdoc.tracked_changes[0].block_index, 3);

        // Paragraf birleştirme (1 -> 0) sonrası indeks tekrar 2 olmalı
        assert_eq!(bdoc.merge_paragraph_with_previous(1), Some(0));
        assert_eq!(bdoc.bookmarks[0].block_index, 2);
        assert_eq!(bdoc.tracked_changes[0].block_index, 2);

        // Boş paragrafta yorum varsa `clean_typography` onu silmemeli; yorumsız ardışık boşu silerken bookmark güncellenmeli!
        let e1 = bdoc.push_paragraph("", ParagraphStyle::Normal);
        let e2 = bdoc.push_paragraph("", ParagraphStyle::Normal);
        let e3 = bdoc.push_paragraph("", ParagraphStyle::Normal);
        let e2_pid = bdoc.blocks[e2].as_paragraph().unwrap().id;
        bdoc.add_comment(e2_pid, "Test".into(), "25.12.2026".into(), "Boş satır yorumu".into());
        let tail = bdoc.push_paragraph("Son paragraf", ParagraphStyle::Normal);
        bdoc.add_bookmark("son".into(), tail);
        let _ = (i1, e1, e3);
        let before_audit = bdoc.audit_typography();
        let cleaned = bdoc.clean_typography(&TypographyCleanOptions::default());
        assert_eq!(cleaned, before_audit.total_issues());
        assert!(
            bdoc.blocks
                .iter()
                .any(|b| b.as_paragraph().map(|p| p.id == e2_pid).unwrap_or(false)),
            "Yorum bağlı boş paragraf tipografi temizliğinde silinmemeli!"
        );
        let son_bm = bdoc.bookmarks.iter().find(|b| b.name == "son").unwrap();
        assert_eq!(
            bdoc.blocks[son_bm.block_index].as_paragraph().unwrap().plain_text(),
            "Son paragraf"
        );

        // 3. APA 7 Kaynakça Türkçe alfabe sırasına göre sıralanmalı (Ç < D, I < İ, Ş < T)
        let mut adoc = Document::new_blank("TR Bib", "Times New Roman", 12.0);
        adoc.citation_style = CitationStyle::Apa7;
        adoc.add_source("Turan, A.", "2024", "T", "Yay", "");
        adoc.add_source("Şahin, B.", "2024", "S", "Yay", "");
        adoc.add_source("İnan, C.", "2024", "I2", "Yay", "");
        adoc.add_source("Işık, D.", "2024", "I1", "Yay", "");
        adoc.add_source("Çelik, E.", "2024", "C", "Yay", "");
        adoc.add_source("Demir, F.", "2024", "D", "Yay", "");
        assert_eq!(adoc.insert_or_update_bibliography(), 6);
        let plain = adoc.to_plain_text();
        let pos_celik = plain.find("Çelik, E.").unwrap();
        let pos_demir = plain.find("Demir, F.").unwrap();
        let pos_isik = plain.find("Işık, D.").unwrap();
        let pos_inan = plain.find("İnan, C.").unwrap();
        let pos_sahin = plain.find("Şahin, B.").unwrap();
        let pos_turan = plain.find("Turan, A.").unwrap();
        assert!(pos_celik < pos_demir && pos_demir < pos_isik && pos_isik < pos_inan && pos_inan < pos_sahin && pos_sahin < pos_turan);
    }

    #[test]
    fn test_v312_table_col_widths_and_stale_fields_detection_update_all() {
        // 1. Tablo sütun genişlik yüzdeleri sürükleme + sütun ekleme/silme değişmezleri
        let mut tbl = TableBlock::new(1, 3, 3);
        let eq = tbl.normalized_col_widths();
        assert_eq!(eq.len(), 3);
        assert!((eq.iter().sum::<f32>() - 1.0).abs() < 1e-4);
        assert!(tbl.adjust_col_divider(0, 0.15));
        let after = tbl.normalized_col_widths();
        assert!(after[0] > after[1] + 0.20, "0. sütun genişlemeli: {:?}", after);
        assert!((after.iter().sum::<f32>() - 1.0).abs() < 1e-4);
        // Aşırı sürükleme sütunu sıfıra indiremez (min %8 koruması)
        assert!(tbl.adjust_col_divider(0, -0.95));
        assert!(tbl.normalized_col_widths()[0] >= 0.079);
        tbl.add_col();
        assert_eq!(tbl.normalized_col_widths().len(), 4);
        assert!((tbl.normalized_col_widths().iter().sum::<f32>() - 1.0).abs() < 1e-4);
        tbl.remove_col_at(1);
        assert_eq!(tbl.normalized_col_widths().len(), 3);
        assert!((tbl.normalized_col_widths().iter().sum::<f32>() - 1.0).abs() < 1e-4);

        // 2. Akıllı F9 eskimiş alan tespiti ve tek komutta `update_all_fields()`
        let mut doc = Document::new_blank("F9 Testi", "Calibri", 11.0);
        doc.blocks.clear();
        doc.push_paragraph("Giriş", ParagraphStyle::Heading1);
        let t_idx = doc.insert_table_after(0, 2, 2);
        doc.blocks[t_idx].as_table_mut().unwrap().caption = "Tablo 1: İlk Veriler".into();
        let t_id = doc.blocks[t_idx].as_table().unwrap().id;
        let p_ref = doc.push_paragraph("Ayrıntılar için bkz. ", ParagraphStyle::Normal);
        let ref_txt = doc.insert_cross_reference(p_ref, t_id, CrossRefKind::Table).unwrap();
        assert!(ref_txt.contains("Tablo 1"));
        assert!(doc.generate_table_of_figures(doc.blocks.len()) >= 1);
        assert!(doc.insert_or_update_toc() >= 1);
        assert!(!doc.detect_stale_fields().any(), "Yeni üretilen alanlar güncel olmalı: {:?}", doc.detect_stale_fields());

        // Yeni başlık + tablo önüne başka tablo eklenince TOC, Dizin ve Çapraz Başvuru eskimeli!
        doc.push_paragraph("Sonuç ve Tartışma", ParagraphStyle::Heading1);
        let t0_idx = doc.insert_table_after(0, 2, 2);
        doc.blocks[t0_idx].as_table_mut().unwrap().caption = "Tablo 0: Öncül".into();
        let stale = doc.detect_stale_fields();
        assert!(stale.stale_toc, "Yeni başlık sonrası TOC eskimeli!");
        assert!(stale.stale_tof, "Yeni tablo sonrası Şekiller/Tablolar Dizini eskimeli!");
        assert!(stale.stale_cross_refs >= 1, "Tablo sırası kayınca çapraz başvuru eskimeli!");
        assert!(stale.summary_tr().contains("İçindekiler"));

        let updated = doc.update_all_fields();
        assert!(updated >= 2);
        assert!(
            !doc.detect_stale_fields().any(),
            "update_all_fields sonrası tüm alanlar güncel olmalı: {:?}",
            doc.detect_stale_fields()
        );
    }

    #[test]
    fn test_v3121_round9_remove_block_cleans_notes_and_crossrefs() {
        let mut doc = Document::new_blank("R9 Cleanup", "Calibri", 11.0);
        let p0_id = doc.blocks[0].as_paragraph().unwrap().id;
        doc.add_footnote(p0_id, "Tek blok dipnotu".into());
        doc.add_endnote(0, "Tek blok sonnotu".into());
        doc.add_comment(p0_id, "Yazar".into(), "25.12.2026".into(), "Yorum".into());
        // Tek bloklu belgede `remove_block(0)` paragrafı temizlerken bağlı dipnot/sonnot/yorumları da temizlemeli!
        assert_eq!(doc.remove_block(0), 0);
        assert_eq!(doc.blocks.len(), 1);
        assert!(doc.footnotes.is_empty());
        assert!(doc.endnotes.is_empty());
        assert!(doc.comments.is_empty());

        // Hedef tablo silindiğinde ona işaret eden çapraz başvuru öksüz kalmamalı!
        let tidx = doc.insert_table_after(0, 2, 2);
        let tid = doc.blocks[tidx].as_table().unwrap().id;
        assert!(doc.insert_cross_reference(0, tid, CrossRefKind::Table).is_some());
        assert_eq!(doc.cross_refs.len(), 1);
        doc.remove_block(tidx);
        assert!(doc.cross_refs.is_empty(), "Silinen tabloya ait çapraz başvuru temizlenmeli!");
    }

    #[test]
    fn test_v3122_round10_turkish_find_replace_all_scopes_and_run_style_preservation() {
        let mut doc = Document::new_blank("R10 FindReplace", "Calibri", 11.0);
        doc.blocks.clear();

        // 1. Çoklu-run paragraf içinde Türkçe İ/i ve I/ı eşleştirme + run stilini koruyan replace_match!
        let p0 = doc.push_paragraph("", ParagraphStyle::Normal);
        if let Some(pm) = doc.blocks[p0].as_paragraph_mut() {
            pm.runs.clear();
            let base = TextStyle::with_defaults("Calibri", 11.0);
            let mut bold_red = base.clone();
            bold_red.bold = true;
            bold_red.color = Some(ColorRgb::new(220, 38, 38));
            pm.runs.push(TextRun::new("İstanbul ", bold_red));
            pm.runs.push(TextRun::new("ışık ve Işıklandırma", base));
        }
        let p0_id = doc.blocks[p0].as_paragraph().unwrap().id;
        // Tablo, dipnot, sonnot, üstbilgi ve altbilgiye aynı kelimeyi yerleştir
        let tidx = doc.insert_table_after(p0, 2, 2);
        doc.blocks[tidx].as_table_mut().unwrap().rows[0][0].text = "IŞIK tablosu".into();
        doc.add_footnote(p0_id, "Dipnotta ışık notu".into());
        doc.add_endnote(p0, "Sonnotta Işık kaydı".into());
        doc.page_setup.header_text = "Işık Üstbilgi".into();
        doc.page_setup.footer_text = "ışık Altbilgi".into();

        // whole_word = true iken "ışık" yalnızca tam sözcük olanları eşleştirmeli ("Işıklandırma" hariç!)
        let opts_ww = FindReplaceOptions {
            match_case: false,
            whole_word: true,
        };
        assert_eq!(doc.count_all_matches("ışık", &opts_ww), 6);
        let replaced = doc.replace_all("ışık", "nur", &opts_ww);
        assert_eq!(replaced, 6);

        let p0_after = doc.blocks[0].as_paragraph().unwrap();
        assert_eq!(p0_after.plain_text(), "İstanbul nur ve Işıklandırma[1][i]");
        // Paragrafın ilk run'ındaki Kalın+Kırmızı stil korunmuş olmalı!
        assert!(p0_after.runs[0].style.bold);
        assert_eq!(p0_after.runs[0].style.color, Some(ColorRgb::new(220, 38, 38)));
        assert_eq!(doc.blocks[tidx].as_table().unwrap().rows[0][0].text, "nur tablosu");
        assert_eq!(doc.footnotes[0].text, "Dipnotta nur notu");
        assert_eq!(doc.endnotes[0].text, "Sonnotta nur kaydı");
        assert_eq!(doc.page_setup.header_text, "nur Üstbilgi");
        assert_eq!(doc.page_setup.footer_text, "nur Altbilgi");

        // İ/i büyük-küçük harf duyarsız eşleştirme ("istanbul" -> "İstanbul")
        let m_ist = doc.find_all("istanbul", &opts_ww);
        assert_eq!(m_ist.len(), 1);
    }

    #[test]
    fn test_round11_p0_perf_undo_budget_and_p1_indices_note_renumber() {
        // 1. P0-1: SpellChecker::check_text_spans matches check_text without suggestions
        let sc = SpellChecker::new();
        let sample = "Merhaba dünya xyzzzyy bilinmeyenkelimeqwe test";
        let spans = sc.check_text_spans(sample);
        let full = sc.check_text(sample);
        assert_eq!(spans.len(), full.len());
        for ((w1, s1, e1), (w2, s2, e2, _)) in spans.iter().zip(full.iter()) {
            assert_eq!((w1, s1, e1), (w2, s2, e2));
        }

        // 2. P0-1: O(n) precompute_block_numbering matches O(n) per-block helpers on 120 blocks
        let mut big = Document::new_blank("Numbering", "Calibri", 11.0);
        big.blocks.clear();
        big.auto_number_headings = true;
        for i in 0..120 {
            let st = match i % 10 {
                0 => ParagraphStyle::Heading1,
                3 => ParagraphStyle::Heading2,
                6 => ParagraphStyle::Heading3,
                _ => ParagraphStyle::Normal,
            };
            let idx = big.push_paragraph(format!("Blok {}", i), st);
            if matches!(i % 10, 1 | 2 | 4 | 5) {
                if let Some(p) = big.blocks[idx].as_paragraph_mut() {
                    p.list_kind = ListKind::Numbered;
                }
            }
        }
        let (h_pref, l_idx) = big.precompute_block_numbering();
        assert_eq!(h_pref.len(), big.blocks.len());
        assert_eq!(l_idx.len(), big.blocks.len());
        for i in 0..big.blocks.len() {
            assert_eq!(h_pref[i], big.heading_number_prefix(i));
            assert_eq!(l_idx[i], big.numbered_list_index(i));
        }

        // 3. P0-2: ImageBlock.bytes Arc sharing + UndoHistory byte-budget enforcement
        let mut doc = Document::new_blank("ArcImg", "Calibri", 11.0);
        let raw_img = vec![0xABu8; 64 * 1024];
        let img_idx = doc.insert_image_after(0, "big.png".into(), "image/png".into(), raw_img, 100.0, 80.0);
        let cloned = doc.clone();
        assert!(
            std::sync::Arc::ptr_eq(
                &doc.blocks[img_idx].as_image().unwrap().bytes,
                &cloned.blocks[img_idx].as_image().unwrap().bytes
            ),
            "Document::clone() görsel baytlarını kopyalamadan Arc ile paylaşmalı!"
        );

        let mut hist = UndoHistory::with_limits(80, 64 * 1024);
        for i in 0..20 {
            let mut d = Document::new_blank(format!("S{}", i), "Calibri", 11.0);
            d.push_paragraph("A".repeat(10_000), ParagraphStyle::Normal);
            hist.push(d);
        }
        assert!(hist.undo_len() >= 1);
        assert!(hist.undo_len() < 20, "Bellek bütçesi eski Undo kayıtlarını budamalı!");
        assert!(hist.estimated_bytes() <= 64 * 1024);

        // 4. P1: Bookmark & TrackedChange indeksleri TOC/TOF/Kaynakça ekleme-güncellemede korunmalı
        let mut rdoc = Document::new_blank("Indices", "Calibri", 11.0);
        rdoc.blocks.clear();
        rdoc.track_changes_enabled = true;
        let h1 = rdoc.push_paragraph("Giriş", ParagraphStyle::Heading1);
        let body = rdoc.push_paragraph("Hedef paragraf", ParagraphStyle::Normal);
        rdoc.add_bookmark("hedef_bm".into(), body);
        rdoc.record_tracked_change(
            body,
            "Yazar".into(),
            ChangeKind::Edit,
            "Eski".into(),
            "Hedef paragraf".into(),
        );
        let _ = h1;
        rdoc.insert_or_update_toc();
        let bm_idx = rdoc.bookmarks[0].block_index;
        let tc_idx = rdoc.tracked_changes[0].block_index;
        assert_eq!(
            rdoc.blocks[bm_idx].as_paragraph().unwrap().plain_text(),
            "Hedef paragraf",
            "TOC eklendikten sonra yer imi hâlâ aynı paragrafa işaret etmeli!"
        );
        assert_eq!(
            rdoc.blocks[tc_idx].as_paragraph().unwrap().plain_text(),
            "Hedef paragraf",
            "TOC eklendikten sonra değişiklik izleme hâlâ aynı paragrafa işaret etmeli!"
        );

        // 5. P1: Paragraf silindiğinde hayatta kalan dipnot [2]->[1] ve sonnot [ii]->[i] işaretleri yeniden numaralanmalı
        let mut ndoc = Document::new_blank("Notes", "Calibri", 11.0);
        ndoc.blocks.clear();
        let b0 = ndoc.push_paragraph("Birinci", ParagraphStyle::Normal);
        let b1 = ndoc.push_paragraph("İkinci", ParagraphStyle::Normal);
        let pid0 = ndoc.blocks[b0].as_paragraph().unwrap().id;
        let pid1 = ndoc.blocks[b1].as_paragraph().unwrap().id;
        ndoc.add_footnote(pid0, "İlk dipnot".into());
        ndoc.add_footnote(pid1, "İkinci dipnot".into());
        ndoc.add_endnote(b0, "İlk sonnot".into());
        ndoc.add_endnote(b1, "İkinci sonnot".into());
        assert_eq!(ndoc.blocks[b1].as_paragraph().unwrap().plain_text(), "İkinci[2][ii]");

        ndoc.remove_block(b0);
        assert_eq!(ndoc.footnotes.len(), 1);
        assert_eq!(ndoc.endnotes.len(), 1);
        assert_eq!(
            ndoc.blocks[0].as_paragraph().unwrap().plain_text(),
            "İkinci[1][i]",
            "Silinen dipnot/sonnot sonrası kalan üst-simge işaretleri yeniden numaralanmalı!"
        );
    }

    #[test]
    fn test_wave2_table_merge_remove_xref_boundary_lof_mailmerge_equation() {
        // 1. TableBlock::remove_col_at / remove_row_at birleşik aralık koruma + resolve_visible_cell
        let mut tbl = TableBlock::new(1, 3, 4);
        tbl.rows[0][0].text = "Başlık".into();
        tbl.rows[0][3].text = "Toplam".into();
        assert!(tbl.merge_right(0, 0));
        assert!(tbl.merge_right(0, 0));
        assert_eq!(tbl.rows[0][0].col_span, 3);
        assert!(tbl.rows[0][1].merged_hidden);
        assert_eq!(tbl.resolve_visible_cell(0, 1), (0, 0));
        tbl.remove_col_at(1);
        assert_eq!(tbl.col_count(), 3);
        assert_eq!(tbl.rows[0][0].col_span, 2, "Birleşik aralık içinden sütun silinince span 1 küçülmeli!");
        assert!(!tbl.rows[0][2].merged_hidden, "Komşu birleşmemiş hücre yutulmamalı!");
        assert_eq!(tbl.rows[0][2].text, "Toplam");

        // 2. refresh_cross_references rakam sınırı: "Bkz. Şekil 1" değişimi "Bkz. Şekil 10"u "Bkz. Şekil 20" yapmamalı!
        let mut xdoc = Document::new_blank("XRef", "Calibri", 11.0);
        xdoc.blocks.clear();
        let mut img_ids = Vec::new();
        for i in 0..10 {
            let idx = xdoc.insert_image_after(
                xdoc.blocks.len().saturating_sub(1),
                format!("f{}.png", i + 1),
                "image/png".into(),
                vec![1, 2, 3],
                40.0,
                40.0,
            );
            img_ids.push(xdoc.blocks[idx].as_image().unwrap().id);
        }
        let ref_p = xdoc.push_paragraph("Karşılaştır: ", ParagraphStyle::Normal);
        xdoc.insert_cross_reference(ref_p, img_ids[0], CrossRefKind::Figure);
        let ref_cur = xdoc.blocks[ref_p].as_paragraph().unwrap().plain_text();
        xdoc.blocks[ref_p]
            .as_paragraph_mut()
            .unwrap()
            .sync_plain_text_smart(format!("{} ve ", ref_cur));
        xdoc.insert_cross_reference(ref_p, img_ids[9], CrossRefKind::Figure);
        // Başa yeni bir şekil ekle -> Şekil 1 -> Şekil 2, Şekil 10 -> Şekil 11 olmalı!
        let new_id = xdoc.alloc_id();
        xdoc.blocks.insert(
            0,
            Block::Image(ImageBlock {
                id: new_id,
                filename: "f0.png".into(),
                mime: "image/png".into(),
                bytes: std::sync::Arc::new(vec![1, 2, 3]),
                width_pt: 40.0,
                height_pt: 40.0,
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
            }),
        );
        xdoc.refresh_cross_references();
        let ref_txt = xdoc.blocks.last().unwrap().as_paragraph().unwrap().plain_text();
        assert!(ref_txt.contains("Şekil 2"), "Şekil 1 -> Şekil 2 olmalı: {}", ref_txt);
        assert!(ref_txt.contains("Şekil 11"), "Şekil 10 -> Şekil 11 olmalı (Şekil 20 değil!): {}", ref_txt);
        assert!(!ref_txt.contains("Şekil 20"));

        // 3. ŞEKİLLER LİSTESİ detect_stale_fields + update_all_fields desteği
        xdoc.insert_or_update_list_of_figures();
        assert!(!xdoc.detect_stale_fields().stale_tof);
        xdoc.insert_image_after(xdoc.blocks.len() - 1, "extra.png".into(), "image/png".into(), vec![1], 40.0, 40.0);
        assert!(xdoc.detect_stale_fields().stale_tof, "Yeni şekil eklenince ŞEKİLLER LİSTESİ eskimiş algılanmalı!");
        xdoc.update_all_fields();
        assert!(!xdoc.detect_stale_fields().stale_tof, "F9 sonrası ŞEKİLLER LİSTESİ güncel olmalı!");

        // 4. Mail Merge: 2..N kayıtlarda dipnot/sonnot işaretleri yeniden numaralanmalı & yorumlar taşınmalı
        let mut tmpl = Document::new_blank("MM", "Calibri", 11.0);
        tmpl.blocks.clear();
        let mp = tmpl.push_paragraph("Sayın {{AD}}", ParagraphStyle::Normal);
        let mpid = tmpl.blocks[mp].as_paragraph().unwrap().id;
        tmpl.add_footnote(mpid, "Not {{AD}}".into());
        tmpl.add_endnote(mp, "Sonnot {{AD}}".into());
        tmpl.add_comment(mpid, "Yazar".into(), "2026".into(), "Yorum {{AD}}".into());
        let data = MailMergeData {
            headers: vec!["AD".into()],
            rows: vec![vec!["Ali".into()], vec!["Veli".into()], vec!["Ayşe".into()]],
        };
        let merged = merge_all_rows_into_document(&tmpl, &data);
        assert_eq!(merged.footnotes.len(), 3);
        assert_eq!(merged.endnotes.len(), 3);
        assert_eq!(merged.comments.len(), 3, "Mail Merge 2..N kayıtların yorumlarını korumalı!");
        let paras: Vec<String> = merged
            .blocks
            .iter()
            .filter_map(|b| b.as_paragraph().map(|p| p.plain_text()))
            .collect();
        assert_eq!(paras[0], "Sayın Ali[1][i]");
        assert_eq!(paras[1], "Sayın Veli[2][ii]");
        assert_eq!(paras[2], "Sayın Ayşe[3][iii]");

        // 5. Equation word-boundary LaTeX dönüştürme
        let eq = format_latex_to_unicode(r"\left(x \le y\right) + \inf S + \cdots + \in A");
        assert!(!eq.contains("≤ft"), "\\left( asla ≤ft( olmamalı: {}", eq);
        assert!(!eq.contains("∈f"), "\\inf asla ∈f olmamalı: {}", eq);
        assert!(eq.contains('≤') && eq.contains('∈') && eq.contains('⋯'), "Geçerli semboller dönüşmeli: {}", eq);
    }
}
