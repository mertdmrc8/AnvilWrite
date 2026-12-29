//! Headless `egui` arayüz, sıfır-çakışma, bağlam menüsü, Geri Al/Yinele, tema ve ayarlar test paketi.

use anvilwrite_core::{Alignment, CaseTransform, ListKind, ParagraphStyle};
use egui::{Pos2, RawInput, Rect, Vec2};

use crate::app::{AnvilWriteApp, RibbonTab};
use crate::theme::ThemeMode;

fn run_frame_at(app: &mut AnvilWriteApp, ctx: &egui::Context, size: Vec2) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        ..Default::default()
    };
    let _ = ctx.run(input, |c| app.render_frame(c));
}

#[test]
fn test_responsive_zero_overlap_all_tabs_and_themes() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    app.doc.push_paragraph("Başlık 1 Denemesi", ParagraphStyle::Heading1);
    app.doc.push_paragraph(
        "AnvilWrite dar ve geniş pencere düzeni sıfır çakışma regresyon testi.",
        ParagraphStyle::Normal,
    );

    for &mode in ThemeMode::ALL {
        app.settings.theme = mode;
        for &(w, h) in &[(920.0, 560.0), (1040.0, 660.0), (1360.0, 820.0)] {
            for &tab in RibbonTab::ALL {
                app.active_tab = tab;
                run_frame_at(&mut app, &ctx, Vec2::new(w, h));
                assert_eq!(app.applied_theme, mode);
                assert!(
                    app.telemetry.top_bar_left_end_x <= app.telemetry.top_bar_right_start_x + 1.0,
                    "Üst bar çakışması! size={}x{}, tab={:?}, mode={:?}, left={:.1}, right={:.1}",
                    w,
                    h,
                    tab,
                    mode,
                    app.telemetry.top_bar_left_end_x,
                    app.telemetry.top_bar_right_start_x
                );
                assert!(
                    app.telemetry.status_left_end_x <= app.telemetry.status_right_start_x + 1.0,
                    "Durum çubuğu çakışması! size={}x{}, left={:.1}, right={:.1}",
                    w,
                    h,
                    app.telemetry.status_left_end_x,
                    app.telemetry.status_right_start_x
                );
            }
        }
    }
}

#[test]
fn test_context_menu_and_mini_toolbar_never_overlap() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    for &(w, h) in &[(920.0, 560.0), (1360.0, 820.0)] {
        for anchor in [
            Pos2::new(100.0, 180.0),
            Pos2::new(w * 0.5, h * 0.5),
            Pos2::new(w - 40.0, h - 40.0),
        ] {
            app.context_menu_pos = Some(anchor);
            app.context_menu_block = 0;
            run_frame_at(&mut app, &ctx, Vec2::new(w, h));
            run_frame_at(&mut app, &ctx, Vec2::new(w, h));

            let mini = app
                .telemetry
                .mini_toolbar_rect
                .expect("Mini araç çubuğu çizilmeli");
            let menu = app
                .telemetry
                .context_menu_rect
                .expect("Bağlam menüsü çizilmeli");

            assert!(
                mini.max.y <= menu.min.y + 0.5,
                "Mini araç çubuğu ve bağlam menüsü üst üste bindi! mini={:?}, menu={:?}, anchor={:?}",
                mini,
                menu,
                anchor
            );
            assert!(
                !mini.intersects(menu),
                "Dikdörtgenler kesişiyor: mini={:?}, menu={:?}",
                mini,
                menu
            );
        }
    }
}

#[test]
fn test_blank_document_dirty_state_and_save_lifecycle() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    run_frame_at(&mut app, &ctx, Vec2::new(1200.0, 760.0));

    // Boş belgede değişiklik sormamalı!
    assert!(!app.has_unsaved_changes());

    // Metin eklenince kirli olmalı
    app.snapshot_before_edit();
    app.doc.blocks[0]
        .as_paragraph_mut()
        .unwrap()
        .set_plain_text_preserving_style("Merhaba AnvilWrite!".to_string());
    assert!(app.has_unsaved_changes());

    // Kaydedince tekrar temiz olmalı
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("kayit_testi.docx");
    assert!(app.save_to_path(path.clone()));
    assert!(!app.has_unsaved_changes());
    assert!(path.exists());
}

#[test]
fn test_undo_redo_formatting_alignment_lists_and_turkish_case() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    app.doc.blocks[0]
        .as_paragraph_mut()
        .unwrap()
        .set_plain_text_preserving_style("istanbul ofis".to_string());

    app.mutate_active_paragraph_style(|st| st.bold = true);
    app.set_active_alignment(Alignment::Center);
    app.toggle_active_list(ListKind::Bullet);
    app.transform_active_case(CaseTransform::Uppercase);

    let p = app.doc.blocks[0].as_paragraph().unwrap();
    assert_eq!(p.plain_text(), "İSTANBUL OFİS");
    assert!(p.primary_style().bold);
    assert_eq!(p.alignment, Alignment::Center);
    assert_eq!(p.list_kind, ListKind::Bullet);

    // 4 kez Geri Al tüm işlemleri geri sarmalı
    for _ in 0..4 {
        app.undo();
    }
    let p_back = app.doc.blocks[0].as_paragraph().unwrap();
    assert_eq!(p_back.plain_text(), "istanbul ofis");
    assert!(!p_back.primary_style().bold);
    assert_eq!(p_back.alignment, Alignment::Left);
    assert_eq!(p_back.list_kind, ListKind::None);

    // 4 kez Yinele her şeyi geri getirmeli
    for _ in 0..4 {
        app.redo();
    }
    assert_eq!(
        app.doc.blocks[0].as_paragraph().unwrap().plain_text(),
        "İSTANBUL OFİS"
    );
}

#[test]
fn test_all_modals_and_system_fonts_render_cleanly() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    assert!(
        app.font_mgr.family_names.len() >= 15,
        "Windows sistem fontları taranmalıydı, bulunan: {}",
        app.font_mgr.family_names.len()
    );

    // Tüm modalları açıp kare çizerek panik olmadığını doğrula
    app.show_find_replace = true;
    app.show_word_count = true;
    app.show_header_footer = true;
    app.show_hyperlink = true;
    app.show_settings = true;
    app.show_templates = true;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
}

#[test]
fn test_phase2_multitab_templates_tables_images_and_symbols() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // 1. Çoklu sekme oluşturma, geçiş ve izolasyon
    app.doc.blocks[0]
        .as_paragraph_mut()
        .unwrap()
        .set_plain_text_preserving_style("Sekme 1 İçeriği".to_string());
    app.mark_modified();

    app.open_new_tab();
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.active_doc_tab, 1);
    app.insert_symbol("₺");
    assert_eq!(app.doc.blocks[0].as_paragraph().unwrap().plain_text(), "₺");

    // 1. sekmeye geri dönünce verisi bozulmadan durmalı
    app.switch_doc_tab(0);
    assert_eq!(
        app.doc.blocks[0].as_paragraph().unwrap().plain_text(),
        "Sekme 1 İçeriği"
    );

    // 2. Şablon galerisinden Tablolu Kurumsal Rapor aç + görsel ekle + headless çiz!
    app.open_template_tab(anvilwrite_core::DocumentTemplate::CorporateReport);
    assert_eq!(app.tabs.len(), 3);
    assert!(app
        .doc
        .blocks
        .iter()
        .any(|b| matches!(b, anvilwrite_core::Block::Table(_))));

    let real_png = include_bytes!("../assets/anvilwrite_icon.png").to_vec();
    let img_idx = app
        .doc
        .insert_image_after(0, "anvilwrite_icon.png".to_string(), "image/png".to_string(), real_png, 120.0, 120.0);
    app.active_block = img_idx;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    assert!(!app.image_textures.is_empty(), "Görsel GPU dokusu yüklenmeliydi");

    // Sekme kapatma güvenliği
    app.close_doc_tab(2);
    assert_eq!(app.tabs.len(), 2);
}

#[test]
fn test_phase3_design_toc_review_panel_and_diff_ui() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    app.doc.push_paragraph("Bölüm 1", ParagraphStyle::Heading1);
    app.doc.push_paragraph("Detay paragrafı.", ParagraphStyle::Normal);
    app.doc.insert_or_update_toc();
    app.doc.insert_cover_page("Test Kapak", "Alt Başlık", "mertdmrc8");
    app.doc.page_setup.watermark = Some(anvilwrite_core::Watermark::preset("TASLAK"));
    app.doc.page_setup.page_color = Some(anvilwrite_core::ColorRgb::new(250, 252, 255));
    app.doc.page_setup.page_border = anvilwrite_core::PageBorderStyle::Double;
    app.doc.page_setup.columns = 2;

    let pid = app.doc.blocks[0].as_paragraph().unwrap().id;
    app.doc.add_comment(pid, "mertdmrc8".into(), "22.12.2026".into(), "Harika".into());
    app.doc.add_footnote(pid, "Kaynak 1".into());
    app.doc.add_bookmark("Giris".into(), 0);
    app.doc.track_changes_enabled = true;
    app.record_para_edit_if_tracked(0, "Eski".into(), "Yeni".into());

    app.show_review_panel = true;
    app.show_watermark_modal = true;
    app.show_comment_modal = true;
    app.show_footnote_modal = true;
    app.show_bookmark_modal = true;
    app.diff_other_name = "karsilastirma.docx".into();
    app.diff_lines = anvilwrite_core::diff_documents(&app.doc, &app.doc);
    app.show_diff_modal = true;

    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    run_frame_at(&mut app, &ctx, Vec2::new(920.0, 560.0));
    assert!(app.telemetry.top_bar_left_end_x <= app.telemetry.top_bar_right_start_x + 1.0);
}

#[test]
fn test_phase4_focus_mode_split_view_and_autorecover_ui() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    app.open_template_tab(anvilwrite_core::DocumentTemplate::CorporateReport);

    // Bölünmüş Görünüm + Odak Modu + Kurtarma modalı
    app.split_view = true;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));

    app.focus_mode = true;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    app.focus_mode = false;

    app.pending_recovery = Some(app.doc.clone());
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
}

#[test]
fn test_ribbon_groups_compact_never_stretch_offscreen() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    for &tab in RibbonTab::ALL {
        app.active_tab = tab;
        run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
        assert!(
            !app.telemetry.ribbon_group_rects.is_empty(),
            "{:?} sekmesinde ribbon grupları ölçülmeliydi",
            tab
        );
        for (name, rect) in &app.telemetry.ribbon_group_rects {
            assert!(
                rect.width() < 520.0,
                "Ribbon grubu ekran genişliğine taşmış! tab={:?}, group='{}', width={:.1}",
                tab,
                name,
                rect.width()
            );
            assert!(
                rect.max.x <= 1355.0,
                "Ribbon grubu 1360px pencerede sağa taşmış! tab={:?}, group='{}', max_x={:.1}",
                tab,
                name,
                rect.max.x
            );
        }
        // Ardışık gruplar birbirinin üstüne binmemeli ve aralarında dev boşluk olmamalı (< 24px)
        for pair in app.telemetry.ribbon_group_rects.windows(2) {
            let gap = pair[1].1.min.x - pair[0].1.max.x;
            assert!(
                (0.0..=24.0).contains(&gap),
                "Ribbon grupları arası boşluk hatalı! tab={:?}, '{}' -> '{}': gap={:.1}",
                tab,
                pair[0].0,
                pair[1].0,
                gap
            );
        }
    }

    // Tüm 5 Ayarlar kategorisi (AnvilGrid ile birebir sol kenar çubuğu) hatasız çizilmeli
    app.show_settings = true;
    for &cat in crate::app::SettingsCategory::ALL {
        app.settings_cat = cat;
        run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    }

    // MS Word Giriş → Paragraf Sırala (A→Z / Z→A) & Belge Satır Aralığı doğrulaması
    app.doc.blocks.clear();
    app.doc.push_paragraph("Zeytin", ParagraphStyle::Normal);
    app.doc.push_paragraph("Armut", ParagraphStyle::Normal);
    app.doc.push_paragraph("Elma", ParagraphStyle::Normal);
    app.active_block = 0;
    app.sort_paragraphs(true);
    assert_eq!(app.doc.blocks[0].as_paragraph().unwrap().plain_text(), "Armut");
    assert_eq!(app.doc.blocks[2].as_paragraph().unwrap().plain_text(), "Zeytin");
    app.apply_document_line_spacing(1.5, 10.0);
    assert!((app.doc.blocks[0].as_paragraph().unwrap().line_spacing - 1.5).abs() < 0.01);
}

#[test]
fn test_small_modals_compact_and_page_footer_horizontal_below_blocks() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // 1. Sayfa altbilgisi ("Sayfa 1 / 1") paragrafın SAĞINA değil ALTINA tek yatay satır olarak çizilmeli!
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    let blocks_r = app
        .telemetry
        .page_blocks_rect
        .expect("Belge blok alanı ölçülmeliydi");
    let footer_r = app
        .telemetry
        .page_footer_rect
        .expect("Sayfa altbilgisi ölçülmeliydi");
    assert!(
        footer_r.min.y >= blocks_r.max.y - 1.0,
        "Altbilgi paragrafın altında olmalı (sağına taşmamalı)! blocks={:?}, footer={:?}",
        blocks_r,
        footer_r
    );
    assert!(
        footer_r.height() <= 28.0 && footer_r.width() >= 200.0,
        "Altbilgi tek yatay satırda olmalı (harf harf dikey kırılmamalı)! footer={:?}",
        footer_r
    );

    // 2. Güncelleme Kontrolü ve diğer küçük modallar ASLA 480px dev boşlukla uzamamalı!
    app.update_dialog_open = true;
    app.update_message = Some("AnvilWrite v1.3.2 zaten en güncel sürüm.".to_string());
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    let upd_r = app
        .telemetry
        .last_modal_rect
        .expect("Güncelleme penceresi ölçülmeliydi");
    assert!(
        upd_r.height() <= 170.0,
        "Güncelleme penceresi gereksiz uzun! height={:.1}, rect={:?}",
        upd_r.height(),
        upd_r
    );
    app.update_dialog_open = false;

    app.show_close_confirm = true;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    let close_r = app.telemetry.last_modal_rect.unwrap();
    assert!(
        close_r.height() <= 200.0,
        "Kapanış onayı penceresi gereksiz uzun! height={:.1}",
        close_r.height()
    );
}

#[test]
fn test_inline_header_footer_click_multipage_academic_article_and_citation_modal() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // 1. Akademik Makale (APA 7 / YÖK) şablonu gerçek çoklu A4 yaprakları olarak çizilmeli!
    app.open_template_tab(anvilwrite_core::DocumentTemplate::AcademicArticle);
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    assert!(
        app.telemetry.rendered_page_count >= 4,
        "Akademik makale en az 4 ayrı A4 yaprağı çizmeliydi, çizilen: {}",
        app.telemetry.rendered_page_count
    );

    // 2. Sayfa üstbilgi alanına doğrudan fare tıklaması -> inline Üstbilgi düzenleme modunu açmalı!
    let hdr_r = app
        .telemetry
        .page_header_rect
        .expect("Üstbilgi tıklama bölgesi ölçülmeliydi");
    let click_hdr = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 820.0))),
        events: vec![
            egui::Event::PointerMoved(hdr_r.center()),
            egui::Event::PointerButton {
                pos: hdr_r.center(),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos: hdr_r.center(),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        ..Default::default()
    };
    let _ = ctx.run(click_hdr, |c| app.render_frame(c));
    assert!(
        app.editing_header && !app.editing_footer,
        "Üstbilgiye tıklayınca doğrudan inline düzenleme açılmalıydı!"
    );
    // Inline üstbilgi aktifken de hatasız çizilmeli
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));

    // 3. Altbilgi alanına doğrudan fare tıklaması -> inline Altbilgi düzenleme moduna geçmeli!
    // (1 sayfalık boş belgede altbilgi görünür ekranda olacak şekilde bağımsız Context ile test edelim)
    let ctx_s = egui::Context::default();
    let mut app_s = AnvilWriteApp::new(&ctx_s, None);
    run_frame_at(&mut app_s, &ctx_s, Vec2::new(1360.0, 1280.0));
    run_frame_at(&mut app_s, &ctx_s, Vec2::new(1360.0, 1280.0));
    let ftr_r = app_s
        .telemetry
        .page_footer_rect
        .expect("Altbilgi tıklama bölgesi ölçülmeliydi");
    let click_ftr = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 1280.0))),
        events: vec![
            egui::Event::PointerMoved(ftr_r.center()),
            egui::Event::PointerButton {
                pos: ftr_r.center(),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos: ftr_r.center(),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        ..Default::default()
    };
    let _ = ctx_s.run(click_ftr, |c| app_s.render_frame(c));
    assert!(
        app_s.editing_footer && !app_s.editing_header,
        "Altbilgiye tıklayınca doğrudan inline düzenleme açılmalıydı!"
    );
    run_frame_at(&mut app_s, &ctx_s, Vec2::new(1360.0, 1280.0));

    // 4. Hiçbir Ribbon sekmesinde tekrarlanan çirkin 'Paragraf Aralığı' grubu olmamalı!
    for &tab in RibbonTab::ALL {
        app.active_tab = tab;
        run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
        assert!(
            !app.telemetry
                .ribbon_group_rects
                .iter()
                .any(|(name, _)| name == "Paragraf Aralığı"),
            "{:?} sekmesinde tekrarlanan 'Paragraf Aralığı' kutu grubu olmamalı!",
            tab
        );
    }

    // 5. Yeni Tasarım / Görünüm açılır menüleri ve Akademik Alıntı & Kaynakça modalı hatasız ve kompakt çizilmeli
    for popup in [
        crate::app::ActivePopup::DocThemePicker,
        crate::app::ActivePopup::DocFontSetPicker,
        crate::app::ActivePopup::DocSpacingPicker,
        crate::app::ActivePopup::ZoomPicker,
    ] {
        app.active_popup = popup;
        app.popup_anchor = Pos2::new(120.0, 130.0);
        run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    }
    app.active_popup = crate::app::ActivePopup::None;

    app.show_citation_modal = true;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    let cite_r = app
        .telemetry
        .last_modal_rect
        .expect("Akademik Alıntı & Kaynakça modalı ölçülmeliydi");
    assert!(
        cite_r.height() <= 560.0,
        "Kaynakça modalı gereksiz uzun! height={:.1}",
        cite_r.height()
    );
    app.show_citation_modal = false;

    // 6. v1.5.0: 16 Stilli Canlı AaBbCc Stiller Galerisi + MS Word "Stili Değiştir" Modalı doğrulaması!
    app.active_popup = crate::app::ActivePopup::StylesGalleryPicker;
    app.popup_anchor = Pos2::new(120.0, 130.0);
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    app.active_popup = crate::app::ActivePopup::None;

    app.open_style_editor(ParagraphStyle::Heading1);
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    let style_r = app
        .telemetry
        .last_modal_rect
        .expect("Stili Değiştir modalı ölçülmeliydi");
    assert!(
        style_r.height() <= 540.0,
        "Stili Değiştir modalı gereksiz uzun! height={:.1}",
        style_r.height()
    );

    // Başlık 1 stilini düzenleyip tüm belgeye yansıttığımızda anında uygulanmalı
    app.editing_style_draft.font_size = 20.0;
    app.editing_style_draft.color = Some(anvilwrite_core::ColorRgb::new(153, 27, 27));
    let updated = app.doc.update_style_definition(
        ParagraphStyle::Heading1,
        app.editing_style_draft.clone(),
        true,
    );
    assert!(updated >= 1, "Akademik makalede en az 1 Heading1 güncellenmeliydi");
}

#[test]
fn test_v3_ui_ux_full_suite_views_modals_partial_selection_and_heavy_canvas() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // 1. Kısmi seçim (run-level) biçimlendirme doğrulaması: sadece "Dünya" kalın olmalı!
    app.doc.blocks[0]
        .as_paragraph_mut()
        .unwrap()
        .set_plain_text_preserving_style("Merhaba Dünya Rust".into());
    app.active_block = 0;
    app.active_selection = Some((8, 13));
    app.mutate_active_paragraph_style(|st| st.bold = true);
    let p0 = app.doc.blocks[0].as_paragraph().unwrap();
    assert_eq!(p0.runs.len(), 3);
    assert!(!p0.runs[0].style.bold && p0.runs[1].style.bold && !p0.runs[2].style.bold);

    // 2. Salt Okunur koruma testi: read_only=true iken biçimlendirme reddedilmeli!
    app.doc.read_only = true;
    app.active_selection = None;
    app.mutate_active_paragraph_style(|st| st.italic = true);
    assert!(!app.doc.blocks[0].as_paragraph().unwrap().runs[0].style.italic);
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    app.doc.read_only = false;

    // 3. Callout + Tüm 4 Görünüm Modu (Print / Read / Web / Side-by-Side) hatasız çizilmeli
    app.doc.insert_callout_after(0, anvilwrite_core::CalloutKind::Note, "Not", "v3.0 test");
    app.doc.insert_page_break_after(1);
    for mode in [
        crate::app::ViewMode::PrintLayout,
        crate::app::ViewMode::ReadMode,
        crate::app::ViewMode::WebLayout,
        crate::app::ViewMode::SideBySide,
    ] {
        app.view_mode = mode;
        run_frame_at(&mut app, &ctx, Vec2::new(1440.0, 860.0));
        assert!(app.telemetry.top_bar_left_end_x <= app.telemetry.top_bar_right_start_x + 1.0);
    }
    app.view_mode = crate::app::ViewMode::PrintLayout;

    // 4. Tüm v3.0 modalları (Tell Me Alt+Q, Spellcheck F7, Mail Merge, Doc Info, Cross-Ref, Shortcuts F1) kompakt ve hatasız çizilmeli!
    app.doc.blocks[0]
        .as_paragraph_mut()
        .unwrap()
        .set_plain_text_preserving_style("Herkez yalnıs rapro yazdı.".into());
    app.run_spellcheck_and_open();
    assert!(!app.spell_issues.is_empty());
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    app.show_spellcheck_modal = false;

    for flag in 0..6 {
        app.show_tell_me_palette = flag == 0;
        app.show_mail_merge_modal = flag == 1;
        app.show_doc_info_modal = flag == 2;
        app.show_cross_ref_modal = flag == 3;
        app.show_shortcuts_modal = flag == 4;
        app.active_popup = if flag == 5 {
            crate::app::ActivePopup::CalloutPicker
        } else {
            crate::app::ActivePopup::None
        };
        app.popup_anchor = Pos2::new(150.0, 130.0);
        run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
        run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    }
    app.active_popup = crate::app::ActivePopup::None;

    // 5. Ağır Yük Tuval Stres Testi: 120 sayfalık (240+ blok) belgede Sanal Viewport Kırpma akıcılığı!
    let ctx_heavy = egui::Context::default();
    let mut app_heavy = AnvilWriteApp::new(&ctx_heavy, None);
    app_heavy.doc.blocks.clear();
    for pg in 0..120 {
        app_heavy.doc.push_paragraph(format!("Bölüm {}", pg + 1), ParagraphStyle::Heading1);
        app_heavy.doc.push_paragraph(
            "AnvilWrite v3.0 sanal viewport kırpma stres testi paragrafı.",
            ParagraphStyle::Normal,
        );
        if pg + 1 < 120 {
            app_heavy.doc.blocks.push(anvilwrite_core::Block::PageBreak);
        }
    }
    let t_frame = std::time::Instant::now();
    run_frame_at(&mut app_heavy, &ctx_heavy, Vec2::new(1360.0, 820.0));
    run_frame_at(&mut app_heavy, &ctx_heavy, Vec2::new(1360.0, 820.0));
    let elapsed_ms = t_frame.elapsed().as_millis();
    assert_eq!(app_heavy.telemetry.rendered_page_count, 120);
    println!("HEAVY UI CANVAS STRESS (120 A4 sheets): 2 frames in {} ms", elapsed_ms);
    assert!(
        elapsed_ms < 800,
        "120 sayfalık belgede arayüz karesi yavaşladı: {} ms",
        elapsed_ms
    );
}

/// 20. v3.1.0 UI + İşlev Testi: Grafik (Bar/Pie), Akademik Denklem, Birleştirilmiş Tablo,
/// Parolalı Kaydet/Aç Modalları, Chart/Equation Popup'ları ve Doğrudan Yazdır akışı.
#[test]
fn test_v31_chart_equation_merged_table_password_modals_and_print_ui() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // Birleştirilmiş tablo + Grafik + Denklem ekle ve aktif ederek tüm araç çubuklarını çiz
    let t_idx = app.doc.insert_table_after(0, 3, 3);
    app.doc.blocks[t_idx].as_table_mut().unwrap().merge_right(0, 0);
    let c_idx = app.doc.insert_chart_after(t_idx, anvilwrite_core::ChartKind::Pie);
    let e_idx = app.doc.insert_equation_after(
        c_idx,
        anvilwrite_core::EQUATION_PRESETS[0].1,
        "Kuadratik",
    );

    for active in [t_idx, c_idx, e_idx] {
        app.active_block = active;
        run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    }

    // Grafik ve Denklem açılır seçicileri + Parolalı Kaydet/Aç modalları kompakt ve sorunsuz çizilmeli
    app.active_popup = crate::app::ActivePopup::ChartPicker;
    app.popup_anchor = Pos2::new(260.0, 130.0);
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));

    app.active_popup = crate::app::ActivePopup::EquationPicker;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    app.active_popup = crate::app::ActivePopup::None;

    app.show_password_save_modal = true;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    let pw_rect = app.telemetry.last_modal_rect.expect("Parola kaydet modalı çizilmeli");
    assert!(pw_rect.height() < 340.0, "Parola modalı aşırı uzadı: {:.0}px", pw_rect.height());
    app.show_password_save_modal = false;

    // Doğrudan Yazdır (test modunda tarayıcı açmadan yazdırmaya hazır HTML + PDF üretir)
    let printed = app.print_current_document().expect("Doğrudan Yazdır HTML üretmeli");
    assert!(printed.exists());
    let printed_html = std::fs::read_to_string(&printed).unwrap();
    assert!(printed_html.contains("window.print()"));
    assert!(printed_html.contains("<svg viewBox="));

    // Şifreli `.awdoc` dosyasını `open_path` ile açmak parola istemeli ve `unlock_encrypted_path` ile açılmalı
    let dir = tempfile::tempdir().unwrap();
    let enc_file = dir.path().join("ui_test.awdoc");
    anvilwrite_io::save_encrypted_docx(&app.doc, &enc_file, "Test1234").unwrap();
    app.open_path(enc_file.clone());
    assert_eq!(app.pending_encrypted_path.as_deref(), Some(enc_file.as_path()));
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    assert!(!app.unlock_encrypted_path(enc_file.clone(), "Hatali"));
    assert!(app.password_error.is_some());
    assert!(app.unlock_encrypted_path(enc_file, "Test1234"));
    assert!(app.pending_encrypted_path.is_none());
}

/// 21. Şablon Galerisi Görsel Önizleme Testi: tüm 6 şablonun mini A4 kartları ve canlı A4 belge önizlemesi
/// taşma/çakışma olmadan pencerede sorunsuz çizilir ve önbellek güncellenir.
#[test]
fn test_template_gallery_visual_thumbnails_and_live_a4_preview() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    app.show_templates = true;

    for &tpl in anvilwrite_core::DocumentTemplate::ALL {
        app.selected_template = tpl;
        run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
        let rect = app
            .telemetry
            .last_modal_rect
            .expect("Şablon galerisi penceresi çizilmeli");
        assert!(
            rect.width() >= 760.0 && rect.width() <= 920.0,
            "Şablon galerisi beklenen 2 sütunlu genişlikte olmalı: {:.0}px",
            rect.width()
        );
        assert!(
            rect.height() <= 680.0,
            "Şablon galerisi ekrandan taşmamalı: {:.0}px",
            rect.height()
        );
        let (cached_tpl, cached_doc) = app
            .template_preview_cache
            .as_ref()
            .expect("Seçili şablon canlı önizleme belgesi önbelleklenmeli");
        assert_eq!(*cached_tpl, tpl);
        assert!(!cached_doc.blocks.is_empty());
    }
}

/// 22. Görsel Sürükle-Bırak (dosya + ham bayt) ve Pano RGBA Yapıştırma Testi.
#[test]
fn test_image_drag_and_drop_and_clipboard_rgba_paste() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // 1. Geçici PNG oluştur ve pencereye sürükle-bırak (`dropped_files`) simüle et
    let dir = tempfile::tempdir().unwrap();
    let png_path = dir.path().join("ekran_goruntusu.png");
    let mut png_bytes = Vec::new();
    let sample_img = image::RgbImage::from_fn(12, 10, |x, y| {
        image::Rgb([(x * 20) as u8, (y * 22) as u8, 220])
    });
    image::DynamicImage::ImageRgb8(sample_img)
        .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
        .unwrap();
    std::fs::write(&png_path, &png_bytes).unwrap();

    let mut raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 820.0))),
        ..Default::default()
    };
    raw.dropped_files.push(egui::DroppedFile {
        path: Some(png_path.clone()),
        name: "ekran_goruntusu.png".to_string(),
        ..Default::default()
    });
    let _ = ctx.run(raw, |c| app.render_frame(c));
    let img_count_after_drop = app
        .doc
        .blocks
        .iter()
        .filter(|b| matches!(b, anvilwrite_core::Block::Image(_)))
        .count();
    assert_eq!(img_count_after_drop, 1, "PNG sürükle-bırak belgeye görsel gömmeli!");

    // 2. Ham bayt sürükle-bırak desteği
    let mut raw_bytes_drop = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 820.0))),
        ..Default::default()
    };
    raw_bytes_drop.dropped_files.push(egui::DroppedFile {
        name: "tarayici_resmi.png".to_string(),
        bytes: Some(std::sync::Arc::from(png_bytes.into_boxed_slice())),
        ..Default::default()
    });
    let _ = ctx.run(raw_bytes_drop, |c| app.render_frame(c));
    let img_count_after_bytes = app
        .doc
        .blocks
        .iter()
        .filter(|b| matches!(b, anvilwrite_core::Block::Image(_)))
        .count();
    assert_eq!(img_count_after_bytes, 2, "Ham bayt sürükle-bırak belgeye görsel gömmeli!");

    // 3. Pano RGBA ekran görüntüsü yapıştırma (`insert_image_from_rgba`)
    let rgba = vec![255u8; 16 * 12 * 4];
    assert!(app.insert_image_from_rgba(16, 12, rgba, "pano_gorsel"));
    let img_count_after_paste = app
        .doc
        .blocks
        .iter()
        .filter(|b| matches!(b, anvilwrite_core::Block::Image(_)))
        .count();
    assert_eq!(img_count_after_paste, 3, "Pano RGBA görseli PNG'ye çevrilip gömülmeli!");
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
}

/// 23. Boş A4 Kağıdının Herhangi Bir Yerine Tıklama (odaklama + sağ tık menüsü) ve Odaksız `Ctrl+V` (`Event::Paste`) Testi.
#[test]
fn test_blank_a4_paper_click_anywhere_and_unfocused_ctrl_v_paste() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));

    // Önce odağı temizle ve kağıdın ortasına (Yazmaya başlayın satırının 240px altına) tıkla!
    app.focus_block = None;
    let blocks_r = app.telemetry.page_blocks_rect.expect("Blok dikdörtgeni ölçülmeli");
    let mid_paper = Pos2::new(blocks_r.center().x, blocks_r.max.y + 240.0);

    // Sol tık: aktif bloğu odaklamalı!
    let mut click_down = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 820.0))),
        events: vec![
            egui::Event::PointerMoved(mid_paper),
            egui::Event::PointerButton {
                pos: mid_paper,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        ..Default::default()
    };
    let _ = ctx.run(click_down.clone(), |c| app.render_frame(c));
    click_down.events = vec![egui::Event::PointerButton {
        pos: mid_paper,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    }];
    let _ = ctx.run(click_down, |c| app.render_frame(c));
    assert_eq!(app.active_block, 0);
    assert_eq!(app.focus_block, Some(0), "Boş A4 kağıdın ortasına tıklamak düzenleyiciyi odaklamalı!");

    // Sağ tık: boş A4 kağıdın ortasında sağ tık menüsü açılmalı!
    let mut rclick = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 820.0))),
        events: vec![
            egui::Event::PointerMoved(mid_paper),
            egui::Event::PointerButton {
                pos: mid_paper,
                button: egui::PointerButton::Secondary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        ..Default::default()
    };
    let _ = ctx.run(rclick.clone(), |c| app.render_frame(c));
    rclick.events = vec![egui::Event::PointerButton {
        pos: mid_paper,
        button: egui::PointerButton::Secondary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    }];
    let _ = ctx.run(rclick, |c| app.render_frame(c));
    assert!(
        app.context_menu_pos.is_some(),
        "Boş A4 kağıdın ortasında sağ tık menüsü açılmalı!"
    );
    app.context_menu_pos = None;

    // Odak dışındayken `Event::Paste` (`Ctrl+V`) doğrudan belgeye yapıştırmalı!
    let ctx2 = egui::Context::default();
    let mut app2 = AnvilWriteApp::new(&ctx2, None);
    app2.focus_block = None;
    let paste_in = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 820.0))),
        events: vec![egui::Event::Paste("AnvilWrite Ctrl+V Test Metni".to_string())],
        ..Default::default()
    };
    let _ = ctx2.run(paste_in, |c| app2.render_frame(c));
    assert!(
        app2.doc.to_plain_text().contains("AnvilWrite Ctrl+V Test Metni"),
        "Odak dışındayken Ctrl+V (Event::Paste) belgeye yapıştırmalı!"
    );
}

/// 24. v3.2.0 Serbest Görsel Hareketi & 8 Tutamaçlı Boyutlandırma UI Testi.
#[test]
fn test_v32_free_floating_image_8_handle_resize_and_move_ui() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    let rgba = vec![200u8; 20 * 14 * 4];
    assert!(app.insert_image_from_rgba(20, 14, rgba, "serbest_test"));
    let img_idx = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, anvilwrite_core::Block::Image(_)))
        .expect("Görsel bloğu eklenmeli");
    app.active_block = img_idx;

    // 1. Satır içi modda 8 tutamaç ve araç çubuğu sorunsuz çizilmeli
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));

    // 2. Serbest Taşı (Metnin Önünde) moduna geçirip özel X/Y + serbest boyutla çiz!
    app.snapshot_before_edit();
    if let Some(im) = app.doc.blocks[img_idx].as_image_mut() {
        im.position_mode = anvilwrite_core::ImagePositionMode::FreeFloating;
        im.pos_x_pt = 180.0;
        im.pos_y_pt = 220.0;
        im.width_pt = 240.0;
        im.height_pt = 150.0;
        im.lock_aspect = false;
    }
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    let cur_im = app.doc.blocks[img_idx].as_image().unwrap();
    assert_eq!(cur_im.position_mode, anvilwrite_core::ImagePositionMode::FreeFloating);
    assert_eq!(cur_im.pos_x_pt, 180.0);
    assert_eq!(cur_im.width_pt, 240.0);

    // 3. Ctrl+Z ile eski Satır İçi konuma tek adımda geri dönülebilmeli
    app.undo();
    let undone_im = app.doc.blocks[img_idx].as_image().unwrap();
    assert_eq!(undone_im.position_mode, anvilwrite_core::ImagePositionMode::Inline);

    // 4. v3.2.1 Koyu Tema + Beyaz A4 Kağıt üzerinde görsel araç çubuğu + efektler + sağ tık menüsü sıfır çakışma!
    app.settings.theme = ThemeMode::Dark;
    app.settings.dark_page_in_dark_mode = false;
    app.applied_theme = ThemeMode::Light;
    if let Some(im) = app.doc.blocks[img_idx].as_image_mut() {
        im.border_style = anvilwrite_core::ImageBorderStyle::Polaroid;
        im.drop_shadow = true;
        im.flip_horizontal = true;
        im.rotation_deg = 90;
        im.opacity = 0.85;
    }
    app.context_menu_block = img_idx;
    app.context_menu_pos = Some(Pos2::new(520.0, 340.0));
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    let mini_r = app
        .telemetry
        .mini_toolbar_rect
        .expect("Görsel sağ tık mini araç çubuğu çizilmeliydi");
    let menu_r = app
        .telemetry
        .context_menu_rect
        .expect("Görsel sağ tık MS Word biçimlendirme menüsü çizilmeliydi");
    assert!(
        mini_r.max.y <= menu_r.min.y + 0.5,
        "Görsel mini çubuk ve sağ tık menüsü üst üste binmemeli! mini={:?}, menu={:?}",
        mini_r,
        menu_r
    );
    // Ayna/döndürme GPU doku önbelleği dönüşüm anahtarıyla güncellenmeli!
    let im_id = app.doc.blocks[img_idx].as_image().unwrap().id;
    assert!(
        app.image_textures.contains_key(&(im_id, true, false, 90)),
        "Yatay ayna + 90 derece döndürülmüş GPU doku önbelleğe alınmalıydı!"
    );
}

/// 25. Üniversite Öğretim Görevlisi Gözüyle 90+ Puanlık Akademik Makale Tam UI/UX Denetimi.
#[test]
fn test_v321_faculty_academic_article_full_ui_audit() {
    let ctx = egui::Context::default();
    let sample_docx = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("samples")
        .join("Akademik_Makale_APA7_Rust_Belge_Motoru.docx");

    let mut app = if sample_docx.exists() {
        AnvilWriteApp::new(&ctx, Some(sample_docx))
    } else {
        let mut a = AnvilWriteApp::new(&ctx, None);
        a.open_template_tab(anvilwrite_core::DocumentTemplate::AcademicArticle);
        a
    };

    // 1. Koyu Tema + Beyaz A4 Kağıt üzerinde tüm 8 sekme, Gezinti Bölmesi, Yazım Denetimi ve Bul/Değiştir sıfır çakışmayla çizilmeli!
    app.settings.theme = ThemeMode::Dark;
    app.settings.dark_page_in_dark_mode = false;
    app.settings.show_navigation_pane = true;
    app.settings.show_ruler = true;
    app.applied_theme = ThemeMode::Light;

    for &tab in RibbonTab::ALL {
        app.active_tab = tab;
        run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
        assert!(
            app.telemetry.top_bar_left_end_x <= app.telemetry.top_bar_right_start_x + 1.0,
            "{:?} sekmesinde üst bar çakışması!",
            tab
        );
    }

    // 2. İlk bilimsel görseli aktif et + Sağ Tık Menüsünü aç -> sıfır çakışma + yüksek kontrast!
    if let Some(img_idx) = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, anvilwrite_core::Block::Image(_)))
    {
        app.active_block = img_idx;
        app.context_menu_block = img_idx;
        app.context_menu_pos = Some(Pos2::new(560.0, 320.0));
        run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
        run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
        let mini = app.telemetry.mini_toolbar_rect.expect("Görsel mini bar çizilmeli");
        let menu = app.telemetry.context_menu_rect.expect("Görsel bağlam menüsü çizilmeli");
        assert!(mini.max.y <= menu.min.y + 0.5);
        app.context_menu_pos = None;
    }

    // 3. Yazım Denetimi + Sözcük Sayımı + Açık Tema geçişi hatasız çalışmalı!
    app.run_spellcheck_and_open();
    app.show_word_count = true;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    app.show_spellcheck_modal = false;
    app.show_word_count = false;

    app.settings.theme = ThemeMode::Light;
    app.applied_theme = ThemeMode::Dark;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    assert!(
        app.telemetry.rendered_page_count >= 4,
        "Akademik makale çoklu A4 yaprakları olarak çizilmeliydi, çizilen: {}",
        app.telemetry.rendered_page_count
    );
}

/// 26. v3.2.2 Del Tuşuyla Görsel Silme (Satır İçi + Serbest) & Temiz İçindekiler Tek-Tık Başlığa Atlama Testi!
#[test]
fn test_v322_delete_key_removes_images_and_toc_click_jumps_to_heading() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // 1. Satır İçi görseli ekle, aktif et ve gerçek Del tuşuyla sil + Ctrl+Z ile geri al!
    let rgba = vec![160u8; 16 * 12 * 4];
    assert!(app.insert_image_from_rgba(16, 12, rgba, "del_test"));
    let img_idx = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, anvilwrite_core::Block::Image(_)))
        .expect("Görsel eklenmeliydi");
    app.active_block = img_idx;
    app.focus_block = None;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));

    let del_in = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 820.0))),
        events: vec![egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: Some(egui::Key::Delete),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };
    let _ = ctx.run(del_in, |c| app.render_frame(c));
    assert!(
        !app.doc.blocks.iter().any(|b| matches!(b, anvilwrite_core::Block::Image(_))),
        "Satır içi görsel Del tuşu ile silinmeliydi!"
    );

    // Ctrl+Z ile geri getir -> Serbest Taşı moduna al -> tekrar Del tuşuyla sil!
    app.undo();
    let float_idx = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, anvilwrite_core::Block::Image(_)))
        .expect("Ctrl+Z görseli geri getirmeliydi");
    if let Some(im) = app.doc.blocks[float_idx].as_image_mut() {
        im.position_mode = anvilwrite_core::ImagePositionMode::FreeFloating;
        im.pos_x_pt = 120.0;
        im.pos_y_pt = 140.0;
    }
    app.active_block = float_idx;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));

    let del_float = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 820.0))),
        events: vec![egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: Some(egui::Key::Delete),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };
    let _ = ctx.run(del_float, |c| app.render_frame(c));
    assert!(
        !app.doc.blocks.iter().any(|b| matches!(b, anvilwrite_core::Block::Image(_))),
        "Serbest konumlandırılmış görsel de Del tuşu ile silinmeliydi!"
    );

    // 2. Temiz İçindekiler (gri kutu yok, tab-hizalı noktalı lider) + tek tıkla başlığa atlama!
    let ctx2 = egui::Context::default();
    let mut app2 = AnvilWriteApp::new(&ctx2, None);
    app2.doc.blocks.clear();
    app2.doc.auto_number_headings = true;
    app2.doc.push_paragraph("Giriş", ParagraphStyle::Heading1);
    app2.doc.push_paragraph("Metin paragrafı.", ParagraphStyle::Normal);
    app2.doc.blocks.push(anvilwrite_core::Block::PageBreak);
    let yontem_orig_heading = "Yöntem ve Bulgular";
    app2.doc.push_paragraph(yontem_orig_heading, ParagraphStyle::Heading1);
    app2.doc.push_paragraph("Yöntem detayı.", ParagraphStyle::Normal);
    let toc_n = app2.doc.insert_or_update_toc();
    assert_eq!(toc_n, 2);

    // Hiçbir TOC satırında eski gri kutu (shading) olmamalı ve parse_toc_entry çalışmalı!
    let toc_rows: Vec<(usize, String, String)> = app2
        .doc
        .blocks
        .iter()
        .enumerate()
        .filter_map(|(i, b)| {
            let p = b.as_paragraph()?;
            let (t, pg) = p.parse_toc_entry()?;
            assert!(p.shading.is_none(), "İçindekiler satırında gri kutu olmamalı!");
            Some((i, t, pg))
        })
        .collect();
    assert_eq!(toc_rows.len(), 2, "2 temiz TOC satırı olmalı");

    // İlk kareyi çiz -> "1. Giriş" TOC satırının üstüne tek sol tıkla -> ilgili başlığa atlamalı!
    app2.active_block = 0;
    run_frame_at(&mut app2, &ctx2, Vec2::new(1360.0, 820.0));
    run_frame_at(&mut app2, &ctx2, Vec2::new(1360.0, 820.0));
    let blocks_r = app2.telemetry.page_blocks_rect.expect("Blok alanı ölçülmeliydi");
    let click_row1 = Pos2::new(blocks_r.min.x + 120.0, blocks_r.min.y + 74.0);
    let press_in = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 820.0))),
        events: vec![
            egui::Event::PointerMoved(click_row1),
            egui::Event::PointerButton {
                pos: click_row1,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        ..Default::default()
    };
    let _ = ctx2.run(press_in, |c| app2.render_frame(c));
    let release_in = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 820.0))),
        events: vec![egui::Event::PointerButton {
            pos: click_row1,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };
    let _ = ctx2.run(release_in, |c| app2.render_frame(c));

    let giris_idx = app2
        .doc
        .blocks
        .iter()
        .position(|b| {
            b.as_paragraph()
                .map(|p| p.plain_text().trim() == "Giriş")
                .unwrap_or(false)
        })
        .expect("Giriş başlığı bulunmalıydı");
    assert_eq!(
        app2.active_block, giris_idx,
        "İçindekiler satırına tek tıklandığında ilgili başlığa atlamalı! active={}, target={}",
        app2.active_block, giris_idx
    );
    let _ = yontem_orig_heading;
}

/// 27. v3.2.4 Ctrl+P Yazdır Penceresi + Serbest Görsel 'Biçim' Butonunun Açık Kalması Testi!
#[test]
fn test_v324_ctrl_p_opens_print_modal_and_bicim_button_opens_image_menu() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // 1. Ctrl+P tuşuna basınca anında Yazdır (Önizleme + Yazıcı Seçimi) penceresi açılmalı!
    let ctrl_p = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 820.0))),
        modifiers: egui::Modifiers::CTRL,
        events: vec![egui::Event::Key {
            key: egui::Key::P,
            physical_key: Some(egui::Key::P),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::CTRL,
        }],
        ..Default::default()
    };
    let _ = ctx.run(ctrl_p, |c| app.render_frame(c));
    assert!(app.show_print_modal, "Ctrl+P Yazdır penceresini açmalıydı!");
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    let pr_rect = app
        .telemetry
        .last_modal_rect
        .expect("Yazdır penceresi ekranda çizilmeliydi");
    assert!(
        pr_rect.height() <= 600.0 && pr_rect.width() >= 820.0,
        "Yazdır penceresi sabit ve dengeli oranda olmalı (ekran boyuna uzamamalı): {:?}",
        pr_rect
    );
    app.show_print_modal = false;

    // 2. Serbest görselin 'Biçim' butonuna sol tıklanınca menü aynı karede kendi kendini kapatmamalı!
    let rgba = vec![140u8; 24 * 16 * 4];
    assert!(app.insert_image_from_rgba(24, 16, rgba, "bicim_btn_test"));
    let img_idx = app
        .doc
        .blocks
        .iter()
        .position(|b| matches!(b, anvilwrite_core::Block::Image(_)))
        .expect("Görsel eklenmeliydi");
    if let Some(im) = app.doc.blocks[img_idx].as_image_mut() {
        im.position_mode = anvilwrite_core::ImagePositionMode::FreeFloating;
        im.pos_x_pt = 110.0;
        im.pos_y_pt = 160.0;
    }
    app.active_block = img_idx;
    // Simüle: Biçim butonuna sol tıklandığında `context_menu_just_opened = true` set edilir ve aynı karede primary_clicked dışarıda olsa bile kapanmaz!
    app.context_menu_block = img_idx;
    app.context_menu_pos = Some(Pos2::new(500.0, 320.0));
    app.context_menu_just_opened = true;
    let same_frame_click = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 820.0))),
        events: vec![
            egui::Event::PointerMoved(Pos2::new(480.0, 290.0)),
            egui::Event::PointerButton {
                pos: Pos2::new(480.0, 290.0),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos: Pos2::new(480.0, 290.0),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        ..Default::default()
    };
    let _ = ctx.run(same_frame_click, |c| app.render_frame(c));
    assert!(
        app.context_menu_pos.is_some(),
        "Biçim butonuna sol tıklandığında menü aynı karede kapanmamalı!"
    );
    assert!(
        app.telemetry.context_menu_rect.is_some(),
        "Biçim menüsü ekranda görünür olmalı!"
    );
}

#[test]
fn test_v326_print_preview_centered_and_multipage_filtering() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // 1. Dikey ve Yatay modda Yazdır önizleme kağıdı sahne içine %100 sığmalı ve tam ortalanmalı!
    app.open_print_modal();
    for orient in [
        anvilwrite_core::Orientation::Portrait,
        anvilwrite_core::Orientation::Landscape,
    ] {
        app.doc.page_setup.orientation = orient;
        run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
        run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
        let stage = app
            .telemetry
            .last_print_stage_rect
            .expect("AnvilWrite baskı önizleme sahnesi kaydedilmeliydi");
        let paper = app
            .telemetry
            .last_print_paper_rect
            .expect("AnvilWrite baskı önizleme kağıdı kaydedilmeliydi");
        assert!(
            stage.contains_rect(paper),
            "AnvilWrite kağıt ({:?}) sahneden taşmamalı! stage={:?}, paper={:?}",
            orient,
            stage,
            paper
        );
        assert!(
            (paper.center().x - stage.center().x).abs() <= 1.5,
            "AnvilWrite kağıt yatayda tam ortalanmalı! stage_cx={}, paper_cx={}",
            stage.center().x,
            paper.center().x
        );
        assert!(
            (paper.center().y - stage.center().y).abs() <= 1.5,
            "AnvilWrite kağıt dikeyde tam ortalanmalı! stage_cy={}, paper_cy={}",
            stage.center().y,
            paper.center().y
        );
        assert!(paper.width() >= 240.0, "Kağıt genişliği makul olmalı: {}", paper.width());
    }

    // 2. Sayfa aralığı ayrıştırıcı doğrulaması ("1, 3, 5-6" ve geçersiz aralık)
    assert_eq!(
        AnvilWriteApp::parse_print_page_range("1, 3, 5-6", 8).unwrap(),
        vec![1, 3, 5, 6]
    );
    assert_eq!(
        AnvilWriteApp::format_print_page_selection(&[1, 2, 3, 5, 7, 8]),
        "1-3, 5, 7-8"
    );
    assert!(AnvilWriteApp::parse_print_page_range("9", 4).is_err());

    // 3. 4 sayfalık belgede "1, 3-4" seçilince Sayfa 2 kesinlikle yazdırma çıktısında olmamalı!
    app.doc.blocks.clear();
    for p in 1..=4 {
        if p > 1 {
            app.doc.blocks.push(anvilwrite_core::Block::PageBreak);
        }
        let para = anvilwrite_core::Paragraph::with_text(
            p as u64,
            format!("BELGE_SAYFA_{}_ICERIK", p),
            anvilwrite_core::TextStyle::default(),
        );
        app.doc.blocks.push(anvilwrite_core::Block::Paragraph(para));
    }
    let pages = AnvilWriteApp::split_doc_into_print_pages(&app.doc);
    assert_eq!(pages.len(), 4, "4 sayfa tespit edilmeliydi");

    app.print_range_mode = 2;
    app.print_page_range = "1, 3-4".to_string();
    let html_path = app
        .print_current_document()
        .expect("Çoklu sayfa HTML yazdırma çıktısı üretilmeliydi");
    let html = std::fs::read_to_string(&html_path).unwrap();
    assert!(html.contains("BELGE_SAYFA_1_ICERIK"), "Sayfa 1 çıktıda olmalı");
    assert!(!html.contains("BELGE_SAYFA_2_ICERIK"), "Sayfa 2 çıktıda olmamalı!");
    assert!(html.contains("BELGE_SAYFA_3_ICERIK"), "Sayfa 3 çıktıda olmalı");
    assert!(html.contains("BELGE_SAYFA_4_ICERIK"), "Sayfa 4 çıktıda olmalı");

    // 4. "Geçerli Sayfa" modu (Sayfa 2 önizlenirken yalnızca Sayfa 2 yazdırılmalı!)
    app.print_range_mode = 1;
    app.print_preview_page = 1;
    let html_path2 = app
        .print_current_document()
        .expect("Geçerli sayfa yazdırma çıktısı üretilmeliydi");
    let html2 = std::fs::read_to_string(&html_path2).unwrap();
    assert!(!html2.contains("BELGE_SAYFA_1_ICERIK"), "Sayfa 1 dışlanmalı");
    assert!(html2.contains("BELGE_SAYFA_2_ICERIK"), "Yalnızca Sayfa 2 basılmalı");
    assert!(!html2.contains("BELGE_SAYFA_3_ICERIK"), "Sayfa 3 dışlanmalı");
}

#[test]
fn test_v327_edge_autoscroll_and_full_ui_consistency_audit() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // 1. 4 sayfalık belge oluştur
    app.doc.blocks.clear();
    for p in 1..=4 {
        if p > 1 {
            app.doc.blocks.push(anvilwrite_core::Block::PageBreak);
        }
        for line in 0..8 {
            app.doc.blocks.push(anvilwrite_core::Block::Paragraph(
                anvilwrite_core::Paragraph::with_text(
                    (p * 100 + line) as u64,
                    format!("Sayfa {} satır {} — otomatik kaydırma testi metni.", p, line + 1),
                    anvilwrite_core::TextStyle::default(),
                ),
            ));
        }
    }
    let vp_size = Vec2::new(1360.0, 820.0);
    run_frame_at(&mut app, &ctx, vp_size);
    run_frame_at(&mut app, &ctx, vp_size);
    let initial_scroll = app.telemetry.last_scroll_offset_y;

    // 2. Sayfa içinde sol tuşa basıp alt kenara (sayfa sonuna) yaklaşınca otomatik aşağı kaymalı!
    let start_pos = Pos2::new(680.0, 320.0);
    let bottom_edge = Pos2::new(680.0, 770.0); // durum çubuğunun hemen üstü (alt kenar bölgesi)
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vp_size)),
            events: vec![
                egui::Event::PointerMoved(start_pos),
                egui::Event::PointerButton {
                    pos: start_pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        },
        |c| app.render_frame(c),
    );
    for _ in 0..5 {
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vp_size)),
                events: vec![egui::Event::PointerMoved(bottom_edge)],
                ..Default::default()
            },
            |c| app.render_frame(c),
        );
    }
    assert!(
        app.telemetry.last_auto_scroll_delta < 0.0,
        "Alt kenara gelince aşağı otomatik kaydırma tetiklenmeli! delta={}",
        app.telemetry.last_auto_scroll_delta
    );
    assert!(
        app.telemetry.last_scroll_offset_y > initial_scroll,
        "ScrollArea gerçekten aşağı kaymalı! before={}, after={}",
        initial_scroll,
        app.telemetry.last_scroll_offset_y
    );

    // 3. Üst kenara gelince yukarı otomatik kaydırma tetiklenmeli!
    let top_edge = Pos2::new(680.0, 178.0);
    for _ in 0..3 {
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vp_size)),
                events: vec![egui::Event::PointerMoved(top_edge)],
                ..Default::default()
            },
            |c| app.render_frame(c),
        );
    }
    assert!(
        app.telemetry.last_auto_scroll_delta > 0.0,
        "Üst kenara gelince yukarı otomatik kaydırma tetiklenmeli! delta={}",
        app.telemetry.last_auto_scroll_delta
    );

    // Bırakınca otomatik kaydırma durmalı
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vp_size)),
            events: vec![egui::Event::PointerButton {
                pos: top_edge,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        },
        |c| app.render_frame(c),
    );
    assert!(!app.canvas_drag_active);

    // 4. Açık ve Koyu tema + Yazdır penceresi (Dikey & Yatay) uçtan uca UI/UX uyumluluk denetimi
    app.open_print_modal();
    for tm in [ThemeMode::Dark, ThemeMode::Light] {
        app.settings.theme = tm;
        for orient in [
            anvilwrite_core::Orientation::Portrait,
            anvilwrite_core::Orientation::Landscape,
        ] {
            app.doc.page_setup.orientation = orient;
            run_frame_at(&mut app, &ctx, vp_size);
            run_frame_at(&mut app, &ctx, vp_size);
            let stage = app.telemetry.last_print_stage_rect.expect("stage");
            let paper = app.telemetry.last_print_paper_rect.expect("paper");
            assert!(stage.contains_rect(paper));
            assert!((paper.center().x - stage.center().x).abs() <= 1.5);
        }
    }
}

#[test]
fn test_v330_audit_fixes_and_ctrl_wheel_zoom() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    let vp_size = Vec2::new(1360.0, 820.0);
    run_frame_at(&mut app, &ctx, vp_size);

    // 1. Ctrl + Fare Tekerleği ile Zoom In / Zoom Out (tek çentik tam ±%10; 25 kare sonra %250'ye zıplamamalı!)
    let z0 = app.zoom;
    let _ = ctx.run(
        egui::RawInput {
            time: Some(1.0),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vp_size)),
            modifiers: egui::Modifiers::CTRL,
            events: vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: Vec2::new(0.0, 3.0),
                modifiers: egui::Modifiers::CTRL,
            }],
            ..Default::default()
        },
        |c| app.render_frame(c),
    );
    for k in 1..=25 {
        let _ = ctx.run(
            egui::RawInput {
                time: Some(1.0 + k as f64 * 0.016),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vp_size)),
                modifiers: egui::Modifiers::CTRL,
                events: vec![],
                ..Default::default()
            },
            |c| app.render_frame(c),
        );
    }
    assert!(
        (app.zoom - (z0 + 0.1)).abs() < 0.001,
        "AnvilWrite tek Ctrl+Tekerlek çentiği tam +%10 yapmalı (250%'ye zıplamamalı)! z0={}, now={}",
        z0,
        app.zoom
    );
    let z1 = app.zoom;
    let _ = ctx.run(
        egui::RawInput {
            time: Some(2.0),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vp_size)),
            modifiers: egui::Modifiers::CTRL,
            events: vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: Vec2::new(0.0, -3.0),
                modifiers: egui::Modifiers::CTRL,
            }],
            ..Default::default()
        },
        |c| app.render_frame(c),
    );
    for k in 1..=15 {
        let _ = ctx.run(
            egui::RawInput {
                time: Some(2.0 + k as f64 * 0.016),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vp_size)),
                modifiers: egui::Modifiers::CTRL,
                events: vec![],
                ..Default::default()
            },
            |c| app.render_frame(c),
        );
    }
    assert!(
        (app.zoom - (z1 - 0.1)).abs() < 0.001,
        "AnvilWrite tek Ctrl+Tekerlek aşağı tam -%10 yapmalı! z1={}, now={}",
        z1,
        app.zoom
    );

    // 2. [#1 & #2] Sekme değişiminde görsel doku önbelleği ve yazdırma aralığı sızmamalı!
    let rgba = vec![200u8; 16 * 16 * 4];
    assert!(app.insert_image_from_rgba(16, 16, rgba, "tab1_img"));
    app.print_range_mode = 2;
    app.print_page_range = "1".to_string();
    app.open_new_tab();
    assert!(app.image_textures.is_empty(), "Yeni sekmede eski sekmenin görsel önbelleği temizlenmeli!");
    assert_eq!(app.print_range_mode, 0, "Yeni sekmede eski yazdırma aralığı sıfırlanmalı!");

    // 3. [#4] PDF çıktısında Euro (€) ve Türkçe Ğ harfi asla çakışmamalı!
    let mut pdf_doc = anvilwrite_core::Document::new_blank("EuroTest", "Calibri", 11.0);
    pdf_doc.blocks[0] = anvilwrite_core::Block::Paragraph(anvilwrite_core::Paragraph::with_text(
        1,
        "Fiyat: 100 € — Ğğ Şş İı",
        anvilwrite_core::TextStyle::default(),
    ));
    let tmp_pdf = std::env::temp_dir().join("anvilwrite_v330_euro_test.pdf");
    anvilwrite_io::pdf_writer::write_pdf(&pdf_doc, &tmp_pdf).expect("PDF yazılabilmeli");
    let pdf_bytes = std::fs::read(&tmp_pdf).unwrap();
    let pdf_str = String::from_utf8_lossy(&pdf_bytes);
    assert!(pdf_str.contains("129 /Gbreve"), "Ğ artık 129 yuvasında olmalı (0x80 Euro korunmalı!)");
    assert!(pdf_str.contains("\\200"), "Euro 0x80 (octal 200) olarak yazılmalı");
    assert!(pdf_str.contains("\\201"), "Ğ 129 (octal 201) olarak yazılmalı");

    // 4. [Round-2 #1] save_document .awdoc uzantısını asla düz metin olarak yazmamalı!
    let fake_awdoc = std::env::temp_dir().join("should_not_plaintext.awdoc");
    assert!(
        anvilwrite_io::save_document(&pdf_doc, &fake_awdoc).is_err(),
        "save_document .awdoc dosyasını düz metin kaydetmeyi reddetmeli!"
    );

    // 5. [Round-2 #6] Yazım denetleyicisi 10 geçerli Türkçe sözcüğü asla hata saymamalı!
    let mut sp_doc = anvilwrite_core::Document::new_blank("SpTest", "Calibri", 11.0);
    sp_doc.blocks[0] = anvilwrite_core::Block::Paragraph(anvilwrite_core::Paragraph::with_text(
        1,
        "yalnızca şarj müdürlük ingilizce güncelleme psikolog şefkat tespit mevzuat yönetmelik",
        anvilwrite_core::TextStyle::default(),
    ));
    let checker = anvilwrite_core::SpellChecker::new();
    let issues = checker.check_document(&sp_doc);
    assert!(issues.is_empty(), "Geçerli Türkçe sözcükler yanlış işaretlendi: {:?}", issues);

    // 6. [Round-2 #10 & #14 & #17] Türkçe 1.250,50 tablo toplamı, Türkçe İ arama ve İçindekiler dışlama!
    let mut tbl = anvilwrite_core::TableBlock::new(10, 3, 1);
    tbl.rows[0][0].text = "1.250,50".to_string();
    tbl.rows[1][0].text = "250,50".to_string();
    tbl.rows[2][0].text = "=SUM(ABOVE)".to_string();
    let sum_res = tbl
        .evaluate_formula(2, 0, "=SUM(ABOVE)")
        .expect("Tablo formülü değerlendirilmeli");
    assert!(
        sum_res.starts_with("1501"),
        "Türkçe 1.250,50 + 250,50 toplamı 1501 olmalıydı, gelen: {}",
        sum_res
    );

    let mut tr_doc = anvilwrite_core::Document::new_blank("TrFind", "Calibri", 11.0);
    tr_doc.blocks.clear();
    let mut toc_h = anvilwrite_core::Paragraph::with_text(1, "İçindekiler", anvilwrite_core::TextStyle::default());
    toc_h.style = anvilwrite_core::ParagraphStyle::Heading1;
    tr_doc.blocks.push(anvilwrite_core::Block::Paragraph(toc_h));
    let mut h1 = anvilwrite_core::Paragraph::with_text(2, "İstanbul Şubesi Işık Raporu", anvilwrite_core::TextStyle::default());
    h1.style = anvilwrite_core::ParagraphStyle::Heading1;
    tr_doc.blocks.push(anvilwrite_core::Block::Paragraph(h1));
    let outline = tr_doc.heading_outline();
    assert_eq!(outline.len(), 1, "'İçindekiler' başlığı kendisini TOC'a almamalı!");
    let hits = tr_doc.find_all("İSTANBUL", &anvilwrite_core::FindReplaceOptions::default());
    assert_eq!(hits.len(), 1, "Büyük/küçük harf duyarsız Türkçe İ araması eşleşmeli!");

    // 7. [#5 & #6] Modal açıkken Ctrl+Enter arkaya sayfa sonu eklememeli, Escape modalı kapatmalı & Kopya=2!
    let before_blocks = app.doc.blocks.len();
    app.show_find_replace = true;
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vp_size)),
            modifiers: egui::Modifiers::CTRL,
            events: vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: Some(egui::Key::Enter),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::CTRL,
            }],
            ..Default::default()
        },
        |c| app.render_frame(c),
    );
    assert_eq!(app.doc.blocks.len(), before_blocks, "Modal açıkken Ctrl+Enter arkaya sayfa sonu ekledi!");
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vp_size)),
            events: vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: Some(egui::Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        },
        |c| app.render_frame(c),
    );
    assert!(!app.show_find_replace, "Escape açık Bul/Değiştir modalını kapatmalı!");

    app.print_copies = 2;
    let multi_copy_doc = app.build_filtered_print_document();
    assert_eq!(
        AnvilWriteApp::split_doc_into_print_pages(&multi_copy_doc).len(),
        2,
        "Kopya sayısı 2 iken 2 harmanlanmış kopya sayfası üretilmeli!"
    );
}

#[test]
fn test_v330_print_and_round3_audit_regressions() {
    use anvilwrite_core::{Block, Document, TextStyle};
    let dir = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // 1. [Print #2, #5, #22] Geçerli CSS `@page`, çoklu sayfa üst/altbilgi, farklı ilk sayfa ve CSS enjeksiyon koruması!
    app.doc.page_setup.orientation = anvilwrite_core::Orientation::Landscape;
    app.doc.page_setup.different_first_page = true;
    app.doc.page_setup.show_page_numbers = true;
    app.doc.page_setup.header_text = "Üst Başlık".into();
    app.doc.page_setup.footer_text = "Alt Bilgi".into();
    app.doc.default_font = "Arial';}</style><script>alert(1)</script>".into();
    app.doc.blocks.clear();
    app.doc.push_paragraph("Kapak Sayfası", ParagraphStyle::Title);
    app.doc.blocks.push(Block::PageBreak);
    app.doc.push_paragraph("İkinci Sayfa İçeriği", ParagraphStyle::Normal);
    app.doc.blocks.push(Block::PageBreak);
    app.doc.push_paragraph("Üçüncü Sayfa İçeriği", ParagraphStyle::Normal);

    let html_p = dir.path().join("print_check.html");
    let meta = anvilwrite_io::text_formats::HtmlPrintMeta {
        page_numbers: vec![1, 2, 3],
        total_original_pages: 3,
        printer_name: "TestPrinter".into(),
        copies: 1,
        ..Default::default()
    };
    anvilwrite_io::text_formats::write_printable_html_with_meta(&app.doc, &html_p, false, &meta)
        .expect("HTML baskı yazılmalı");
    let html = std::fs::read_to_string(&html_p).unwrap();
    assert!(html.contains("@page { size: 297.0mm 210.0mm;"), "Geçerli CSS Paged Media size üretilmeli!");
    assert!(!html.contains("210.0mm landscape"), "Geçersiz mm + landscape birleşimi olmamalı!");
    assert!(!html.contains("<script>alert(1)</script>"), "Font adı CSS/HTML enjeksiyonundan arındırılmalı!");
    assert!(html.contains("Sayfa 2 / 3") && html.contains("Sayfa 3 / 3"));
    assert!(!html.contains("Sayfa 1 / 3"), "different_first_page 1. sayfada sayfa numarasını gizlemeli!");

    // 2. [Print #4] Sadece Sayfa 2 yazdırıldığında orijinal sayfa numarası (2 / 3) ve üst/altbilgi korunmalı!
    app.print_range_mode = 2;
    app.print_page_range = "2".into();
    let (filt_doc, pnums, tot_orig) = app.build_filtered_print_package();
    assert_eq!(pnums, vec![2]);
    assert_eq!(tot_orig, 3);
    let pdf_p = dir.path().join("only_page_2.pdf");
    anvilwrite_io::pdf_writer::write_pdf_with_meta(
        &filt_doc,
        &pdf_p,
        &anvilwrite_io::pdf_writer::PdfPrintMeta {
            page_numbers: pnums,
            total_original_pages: tot_orig,
            ..Default::default()
        },
    )
    .expect("PDF yazılmalı");
    let pdf_bytes = std::fs::read(&pdf_p).unwrap();
    let pdf_str = String::from_utf8_lossy(&pdf_bytes);
    assert!(pdf_str.contains("Sayfa 2 / 3"), "Sadece Sayfa 2 PDF'inde 'Sayfa 2 / 3' yazmalı!");

    // 3. [Print #10] Geçersiz aralık boş sayfa basmamalı ve new_document() print durumunu sıfırlamalı!
    app.print_page_range = "99".into();
    assert!(app.print_current_document().is_none(), "Geçersiz aralık boş sayfa basmamalı!");
    app.print_copies = 4;
    app.new_document();
    assert_eq!(app.print_range_mode, 0);
    assert_eq!(app.print_copies, 1);
    assert!(app.print_page_range.is_empty());

    // 4. [Round-3 C1] Denklem düzenleyicide `x^{` veya `a_{` yazarken ASLA paniklememeli!
    let eq_unclosed = anvilwrite_core::EquationBlock {
        id: 1,
        latex: "x^{".into(),
        label: String::new(),
        display_centered: true,
    };
    let _ = eq_unclosed.pretty_unicode();

    // 5. [Round-3 C2] RTF `\u305\xFD` paniklememeli ve `\u287\'f0` çift `ğğ` üretmemeli!
    let rtf_p = dir.path().join("tr_word.rtf");
    std::fs::write(&rtf_p, b"{\\rtf1\\ansi\\ansicpg1254\\uc1 \\u287\\'f0\\u305\xfd}").unwrap();
    let rtf_doc = anvilwrite_io::open_document(&rtf_p).expect("RTF güvenle açılmalı");
    assert_eq!(rtf_doc.to_plain_text().trim(), "ğı", "RTF Türkçe karakterler çiftlenmemeli ve paniklememeli!");

    // 6. [Round-3 C3] ColorRgb::from_hex UTF-8 çok baytlı dizelerde paniklememeli!
    assert_eq!(anvilwrite_core::ColorRgb::from_hex("€€"), None);
    assert_eq!(anvilwrite_core::ColorRgb::from_hex("ağğa"), None);

    // 7. [Round-3 C5] DOCX altbilgi kaydet-aç döngüsünde bozulmamalı & show_page_numbers=false korunmalı!
    let mut blank = Document::new_blank("Test", "Calibri", 11.0);
    blank.page_setup.footer_text.clear();
    blank.page_setup.show_page_numbers = true;
    let docx_p = dir.path().join("footer_idempotent.docx");
    anvilwrite_io::save_document(&blank, &docx_p).unwrap();
    let reopened1 = anvilwrite_io::open_document(&docx_p).unwrap();
    assert_eq!(reopened1.page_setup.footer_text, "", "Boş altbilgi '1' olmamalı!");
    assert!(reopened1.page_setup.show_page_numbers);
    let mut no_pnum = reopened1;
    no_pnum.page_setup.show_page_numbers = false;
    anvilwrite_io::save_document(&no_pnum, &docx_p).unwrap();
    let reopened2 = anvilwrite_io::open_document(&docx_p).unwrap();
    assert!(!reopened2.page_setup.show_page_numbers, "show_page_numbers=false korunmalı!");

    // 8. [Round-3 C8] Büyük/küçük harf duyarlı replace_all çakışan eşleşme üretmemeli!
    let mut rep_doc = Document::new_blank("Rep", "Calibri", 11.0);
    rep_doc.blocks.clear();
    rep_doc.push_paragraph("aaaa", ParagraphStyle::Normal);
    let cnt = rep_doc.replace_all(
        "aa",
        "bc",
        &anvilwrite_core::FindReplaceOptions {
            match_case: true,
            whole_word: false,
        },
    );
    assert_eq!(cnt, 2);
    assert_eq!(rep_doc.to_plain_text(), "bcbc");

    // 9. [Round-3 H8 & M6] Run bölünmüş Mail Merge & genişleyen büyük harf (`ß` -> `SS`) kırpılmamalı!
    let mut mm_doc = Document::new_blank("MM", "Calibri", 11.0);
    mm_doc.blocks.clear();
    let st = TextStyle::default();
    let mut p = anvilwrite_core::Paragraph::new(1);
    p.runs = vec![
        anvilwrite_core::TextRun::new("Sayın «", st.clone()),
        anvilwrite_core::TextRun::new("Ad", TextStyle { bold: true, ..st.clone() }),
        anvilwrite_core::TextRun::new("»", st.clone()),
    ];
    mm_doc.blocks.push(Block::Paragraph(p));
    let data = anvilwrite_core::MailMergeData {
        headers: vec!["Ad".into()],
        rows: vec![vec!["Mert".into()]],
    };
    let merged = anvilwrite_core::merge_document_for_row(&mm_doc, &data, 0);
    assert_eq!(merged.to_plain_text(), "Sayın Mert");

    let mut p_case = anvilwrite_core::Paragraph::new(2);
    p_case.runs = vec![
        anvilwrite_core::TextRun::new("Straße ", st.clone()),
        anvilwrite_core::TextRun::new("Berlin", st),
    ];
    p_case.transform_case(CaseTransform::Uppercase);
    assert_eq!(p_case.plain_text(), "STRASSE BERLİN");
}

#[test]
fn test_v330_round4_deep_audit_regressions() {
    use anvilwrite_core::{Block, Document, TextStyle};

    // 1. [Round-4 H2] Sıradan "<metin>\t<sayı>" satırları TOC bağlantısı olarak kilitlenmemeli; gerçek TOC satırları tanınmalı!
    let mut toc_doc = Document::new_blank("TOC Test", "Calibri", 11.0);
    toc_doc.blocks.clear();
    let idx_plain = toc_doc.push_paragraph("Toplam\t1500", ParagraphStyle::Normal);
    assert!(
        !toc_doc.is_toc_entry_at(idx_plain),
        "Normal sekmeli satır TOC olarak kilitlenmemeli!"
    );
    toc_doc.push_paragraph("İÇİNDEKİLER", ParagraphStyle::Heading1);
    let idx_toc = toc_doc.push_paragraph("1. Giriş\t2", ParagraphStyle::Normal);
    assert!(
        toc_doc.is_toc_entry_at(idx_toc),
        "İÇİNDEKİLER altındaki satır tıklanabilir TOC satırı olmalı!"
    );
    let idx_dots = toc_doc.push_paragraph("Özet ········ 1", ParagraphStyle::Normal);
    assert!(
        toc_doc.is_toc_entry_at(idx_dots),
        "Açık noktalı liderli satır TOC satırı olarak tanınmalı!"
    );

    // 2. [Round-4 H7] Değişiklikleri İzle (Track Changes) yukarı paragraf eklense bile paragraph_id ile doğru paragrafı reddetmeli!
    let mut tc_doc = Document::new_blank("TC", "Calibri", 11.0);
    tc_doc.blocks.clear();
    tc_doc.push_paragraph("Birinci", ParagraphStyle::Normal);
    tc_doc.push_paragraph("İkinci", ParagraphStyle::Normal);
    tc_doc.track_changes_enabled = true;
    if let Some(p) = tc_doc.blocks[1].as_paragraph_mut() {
        p.set_plain_text_preserving_style("İkinci Düzenlendi".into());
    }
    tc_doc.record_tracked_change(
        1,
        "Yazar".into(),
        anvilwrite_core::ChangeKind::Edit,
        "İkinci".into(),
        "İkinci Düzenlendi".into(),
    );
    let ch_id = tc_doc.tracked_changes[0].id;
    // Yukarı yeni paragraf ekle -> eski blok 1 artık blok 2 oldu!
    let new_p_id = tc_doc.alloc_id();
    let mut top_p = anvilwrite_core::Paragraph::new(new_p_id);
    top_p.set_plain_text_preserving_style("Yeni Üst Paragraf".into());
    tc_doc.blocks.insert(0, Block::Paragraph(top_p));

    tc_doc.reject_tracked_change(ch_id);
    assert_eq!(tc_doc.blocks[0].as_paragraph().unwrap().plain_text(), "Yeni Üst Paragraf");
    assert_eq!(tc_doc.blocks[1].as_paragraph().unwrap().plain_text(), "Birinci");
    assert_eq!(
        tc_doc.blocks[2].as_paragraph().unwrap().plain_text(),
        "İkinci",
        "Track Changes reddi paragraph_id üzerinden doğru paragrafı geri almalı!"
    );

    // 3. [Round-4 M5] paste_text_into_active imleç/seçim konumuna tek ve çok satırlı yapıştırmalı!
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    app.doc.blocks.clear();
    app.doc.push_paragraph("Merhaba Dünya", ParagraphStyle::Normal);
    app.active_block = 0;
    app.active_cursor_char = 8; // "Merhaba |Dünya"
    app.active_selection = None;
    app.paste_text_into_active("Güzel ");
    assert_eq!(
        app.doc.blocks[0].as_paragraph().unwrap().plain_text(),
        "Merhaba Güzel Dünya"
    );
    app.active_selection = Some((8, 13)); // "Güzel" seçili
    app.paste_text_into_active("Harika");
    assert_eq!(
        app.doc.blocks[0].as_paragraph().unwrap().plain_text(),
        "Merhaba Harika Dünya"
    );
    app.active_cursor_char = 7; // "Merhaba| Harika Dünya"
    app.active_selection = None;
    app.paste_text_into_active("!\nİkinci Satır");
    assert_eq!(app.doc.blocks[0].as_paragraph().unwrap().plain_text(), "Merhaba!");
    assert_eq!(
        app.doc.blocks[1].as_paragraph().unwrap().plain_text(),
        "İkinci Satır Harika Dünya"
    );

    // 4. [Round-4 M8] merge_adjacent_runs baştaki boş hayalet run'ı temizlemeli!
    let mut p_ghost = anvilwrite_core::Paragraph::new(99);
    let mut bold_st = TextStyle::default();
    bold_st.bold = true;
    p_ghost.runs = vec![
        anvilwrite_core::TextRun::plain(""),
        anvilwrite_core::TextRun::new("Metin", bold_st),
    ];
    p_ghost.merge_adjacent_runs();
    assert_eq!(p_ghost.runs.len(), 1);
    assert_eq!(p_ghost.runs[0].text, "Metin");

    // 5. [Round-4 M10] Kaynakça yer tutucu paragrafı kaynak eklenip güncellenince temizlenmeli!
    let mut bib_doc = Document::new_blank("Bib", "Calibri", 11.0);
    bib_doc.insert_or_update_bibliography();
    assert!(bib_doc.to_plain_text().contains("Henüz kaynak eklenmedi"));
    bib_doc.add_source("Demirci, M.", "2026", "Anvil Office", "Anvil Press", "");
    let bib_cnt = bib_doc.insert_or_update_bibliography();
    assert_eq!(bib_cnt, 1);
    assert!(
        !bib_doc.to_plain_text().contains("Henüz kaynak eklenmedi"),
        "Kaynakça güncellenince eski yer tutucu temizlenmeli!"
    );
    assert!(bib_doc.to_plain_text().contains("Demirci, M."));

    // 6. [Round-4 M1/M3] SideBySide 2 sayfa yan yana görünüm + Geniş kenar boşluğu 200% zoom paniksiz çizilmeli!
    app.doc = Document::new_blank("SBS", "Calibri", 11.0);
    app.doc.push_paragraph("Sayfa 1 İçeriği", ParagraphStyle::Normal);
    app.doc.blocks.push(Block::PageBreak);
    app.doc.push_paragraph("Sayfa 2 İçeriği", ParagraphStyle::Normal);
    app.doc.page_setup.margins.left_mm = 50.8;
    app.doc.page_setup.margins.right_mm = 50.8;
    app.view_mode = crate::app::ViewMode::SideBySide;
    app.zoom = 2.0;
    run_frame_at(&mut app, &ctx, Vec2::new(1600.0, 900.0));
}

#[test]
fn test_v330_ui_ux_audit_polish_regressions() {
    use crate::theme::ThemeMode;
    use anvilwrite_core::{Block, ColorRgb, Document};

    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    app.doc = Document::new_blank("UIUX Test", "Calibri", 11.0);
    app.doc.blocks.clear();
    let p_idx = app.doc.push_paragraph("Birinci satır girintili ve geniş aralıklı paragraf.", ParagraphStyle::Normal);
    if let Some(p) = app.doc.blocks[p_idx].as_paragraph_mut() {
        p.first_line_indent_pt = 24.0;
        p.line_spacing = 2.0;
        p.apply_style_all(|st| st.superscript = true);
    }
    app.doc.insert_table_after(p_idx, 2, 2);

    // 1. Katmanlı Escape: Odak Modu açıkken Find/Replace kapatıldığında Odak Modu AÇIK kalmalı; ikinci Esc Odak Modu'ndan çıkmalı!
    app.focus_mode = true;
    app.show_find_replace = true;
    let esc_ev = vec![egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }];
    let run_ev = |app: &mut AnvilWriteApp, evs: Vec<egui::Event>| {
        let inp = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
            events: evs,
            ..Default::default()
        };
        let _ = ctx.run(inp, |c| app.render_frame(c));
    };
    run_ev(&mut app, esc_ev.clone());
    assert!(!app.show_find_replace, "İlk Esc Bul/Değiştir modalını kapatmalı!");
    assert!(app.focus_mode, "İlk Esc Odak Modu'ndan çıkarmamalı!");
    run_ev(&mut app, esc_ev);
    assert!(!app.focus_mode, "İkinci Esc Odak Modu'ndan çıkmalı!");

    // 2. Tüm 5 tema + Koyu Sayfa + Koyu Özel Kağıt + Yazdır + Ayarlar + Üstbilgi + Dar ekran (1024×680) paniksiz çizilmeli!
    for &tm in ThemeMode::ALL {
        app.settings.theme = tm;
        app.settings.dark_page_in_dark_mode = matches!(tm, ThemeMode::Dark | ThemeMode::Midnight);
        app.editing_header = true;
        run_frame_at(&mut app, &ctx, Vec2::new(1024.0, 680.0));
        app.editing_header = false;

        app.show_print_modal = true;
        run_frame_at(&mut app, &ctx, Vec2::new(1024.0, 680.0));
        app.show_print_modal = false;

        app.show_settings = true;
        run_frame_at(&mut app, &ctx, Vec2::new(1024.0, 680.0));
        app.show_settings = false;
    }

    // 3. Koyu özel sayfa rengi + Salt Okunur modda çizim paniksiz olmalı!
    app.doc.page_setup.page_color = Some(ColorRgb::new(18, 24, 38));
    app.doc.read_only = true;
    app.doc.blocks.push(Block::HorizontalRule);
    run_frame_at(&mut app, &ctx, Vec2::new(1024.0, 680.0));
}

#[test]
fn test_v331_titlebar_theme_colors_and_zero_brand_strings() {
    fn rel_lum(rgb: [u8; 3]) -> f64 {
        let lin = |c: u8| {
            let s = c as f64 / 255.0;
            if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2])
    }
    fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
        let la = rel_lum(a);
        let lb = rel_lum(b);
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    for &tm in ThemeMode::ALL {
        let pal = crate::theme::WordPalette::for_mode(tm);
        let (cap, txt, brd, dark) = tm.window_titlebar_colors();
        assert_eq!(cap, [pal.title_bg.r(), pal.title_bg.g(), pal.title_bg.b()]);
        assert_eq!(brd, [pal.ribbon_border.r(), pal.ribbon_border.g(), pal.ribbon_border.b()]);
        assert_eq!(dark, !tm.has_light_title_bar());
        let cr = contrast(cap, txt);
        assert!(cr >= 4.5, "{:?} başlık çubuğu kontrastı yetersiz: {:.2}", tm, cr);

        let combined = format!("{} {} {}", tm.label_tr(), tm.desc_tr(), tm.short_label_tr()).to_lowercase();
        for forbidden in ["ms word", "ms excel", "microsoft", "word", "excel", "ms office"] {
            assert!(!combined.contains(forbidden), "Tema metninde yasaklı ibare '{}': {}", forbidden, combined);
        }
    }

    // Tüm hazır şablonlarda "MS Word" / "MS Excel" geçmemeli!
    for &tpl in anvilwrite_core::DocumentTemplate::ALL {
        let doc = tpl.build("Aptos", "Test");
        let text = doc.to_plain_text().to_lowercase();
        for forbidden in ["ms word", "ms excel", "microsoft word", "microsoft excel"] {
            assert!(!text.contains(forbidden), "{:?} şablonunda yasaklı ibare '{}'", tpl, forbidden);
        }
    }
}

#[test]
fn test_v340_office_shortcuts_and_ribbon_keytips() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    if let Some(p) = app.doc.blocks[0].as_paragraph_mut() {
        p.runs[0].text = "merhaba istanbul".to_string();
    }
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));

    let send_key = |app: &mut AnvilWriteApp, key: egui::Key, modifiers: egui::Modifiers| {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 820.0))),
            modifiers,
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        let _ = ctx.run(raw, |c| app.render_frame(c));
    };

    let ctrl = egui::Modifiers { ctrl: true, ..Default::default() };
    let ctrl_shift = egui::Modifiers { ctrl: true, shift: true, ..Default::default() };
    let ctrl_alt = egui::Modifiers { ctrl: true, alt: true, ..Default::default() };

    // 1. Ctrl+M / Ctrl+Shift+M (Girinti artır / azalt)
    send_key(&mut app, egui::Key::M, ctrl);
    assert!(app.doc.blocks[0].as_paragraph().unwrap().indent_left_pt >= 18.0);
    send_key(&mut app, egui::Key::M, ctrl_shift);
    assert!(app.doc.blocks[0].as_paragraph().unwrap().indent_left_pt < 1.0);

    // 2. Ctrl+Shift+A (TÜMÜ BÜYÜK HARF — Türkçe İ!)
    send_key(&mut app, egui::Key::A, ctrl_shift);
    assert_eq!(app.doc.blocks[0].as_paragraph().unwrap().plain_text(), "MERHABA İSTANBUL");

    // 3. Ctrl+Shift+C / V (Biçim Boyacısı kısayolu)
    app.mutate_active_paragraph_style(|st| st.bold = true);
    send_key(&mut app, egui::Key::C, ctrl_shift);
    assert!(app.format_painter.is_some());

    // 4. Ctrl+Shift+G (Sözcük Sayımı) & Esc kapatma
    send_key(&mut app, egui::Key::G, ctrl_shift);
    assert!(app.show_word_count);
    send_key(&mut app, egui::Key::Escape, egui::Modifiers::NONE);
    assert!(!app.show_word_count);

    // 5. Ctrl+Alt+F (Dipnot Ekle) & Esc
    send_key(&mut app, egui::Key::F, ctrl_alt);
    assert!(app.show_footnote_modal);
    send_key(&mut app, egui::Key::Escape, egui::Modifiers::NONE);

    // 6. Ctrl+D (Stil / Yazı Tipi Düzenleyici) & Esc
    send_key(&mut app, egui::Key::D, ctrl);
    assert!(app.show_style_editor);
    send_key(&mut app, egui::Key::Escape, egui::Modifiers::NONE);

    // 7. KeyTips aktifken 'E' basınca Ekle sekmesine geçmeli
    app.keytips_active = true;
    send_key(&mut app, egui::Key::E, egui::Modifiers::NONE);
    assert_eq!(app.active_tab, crate::app::RibbonTab::Insert);
    assert!(!app.keytips_active);
}

#[test]
fn test_v350_odt_roundtrip_margin_balloons_drop_cap_and_line_numbers() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    if let Some(p) = app.doc.blocks[0].as_paragraph_mut() {
        p.runs[0].text = "İstanbul Üniversitesi Akademik Raporu".to_string();
        p.drop_cap = true;
    }
    app.doc.page_setup.show_line_numbers = true;
    let pid = app.doc.blocks[0].as_paragraph().unwrap().id;
    app.doc.comments.push(anvilwrite_core::DocumentComment {
        id: 1,
        paragraph_id: pid,
        author: "Mert".to_string(),
        date: "24.12.2026".to_string(),
        text: "Bu başlık harika olmuş!".to_string(),
        resolved: false,
    });
    // Geniş tuvalde Drop Cap + Satır Numaraları + Sağ Kenar Yorum Balonu sıfır panikle çizilmeli
    run_frame_at(&mut app, &ctx, Vec2::new(1440.0, 900.0));

    // ODT tam gidiş-dönüş (Başlık + Paragraf + Tablo + Türkçe karakterler!)
    let dir = tempfile::tempdir().unwrap();
    let odt_path = dir.path().join("deneme_rapor.odt");
    anvilwrite_io::save_document(&app.doc, &odt_path).unwrap();
    assert!(odt_path.is_file());
    let loaded = anvilwrite_io::open_document(&odt_path).unwrap();
    assert!(
        loaded.to_plain_text().contains("İstanbul Üniversitesi Akademik Raporu"),
        "ODT gidiş-dönüş Türkçe metni korumalı!"
    );
}

#[test]
fn test_v360_spellcheck_suggest_style_sets_table_ops_figures_and_endnotes() {
    use anvilwrite_core::{Block, ChartKind, DocumentStyleSet};

    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // 1. Canlı yazım denetimi varsayılan true + kırmızı dalgalı çizgi + sağ tık öneri menüsü + Undo!
    assert!(app.live_spellcheck, "live_spellcheck varsayılan true olmalı");
    app.doc.blocks[0]
        .as_paragraph_mut()
        .unwrap()
        .set_plain_text_preserving_style("Herkez yalnıs rapro hazırladı.".to_string());
    app.active_block = 0;
    app.active_cursor_char = 2; // "Herkez" üzerinde
    let sugs = app.spell_checker.suggest("Herkez", 4);
    assert!(!sugs.is_empty() && sugs[0] == "Herkes");

    // Aktif & pasif paragraf canlı kırmızı dalgalı çizgi + sağ tık bağlam menüsü sıfır çakışma
    app.context_menu_block = 0;
    app.context_menu_pos = Some(Pos2::new(260.0, 260.0));
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    let mini = app.telemetry.mini_toolbar_rect.expect("Mini araç çubuğu çizilmeli");
    let menu = app.telemetry.context_menu_rect.expect("Önerili bağlam menüsü çizilmeli");
    assert!(mini.max.y <= menu.min.y + 0.5 && !mini.intersects(menu));
    app.context_menu_pos = None;

    // Öneriyi uygula ve Geri Al (Undo) doğrula
    assert!(app.replace_misspelled_word_in_block(0, 0, 6, "Herkes"));
    assert!(app.doc.blocks[0].as_paragraph().unwrap().plain_text().starts_with("Herkes "));
    app.undo();
    assert!(app.doc.blocks[0].as_paragraph().unwrap().plain_text().starts_with("Herkez "));

    // Sözlüğe ekleme -> custom_words içinde olmalı
    app.spell_checker.add_user_word("ozelkelime");
    assert!(app.spell_checker.custom_words.contains("ozelkelime"));
    assert!(app.spell_checker.is_word_valid("ozelkelime"));

    // 2. Tasarım sekmesi 4 Belge Stil Seti + Undo + Kompakt şerit kontrolü
    app.doc.push_paragraph("Ana Bölüm", ParagraphStyle::Heading1);
    app.active_tab = RibbonTab::Design;
    for &set in DocumentStyleSet::ALL {
        app.apply_document_style_set(set);
        assert_eq!(app.active_style_set, Some(set));
        assert_eq!(app.doc.default_font, set.body_font());
        run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
        for (name, rect) in &app.telemetry.ribbon_group_rects {
            assert!(rect.width() < 520.0, "Tasarım grubu '{}' geniş: {:.1}", name, rect.width());
            assert!(rect.max.x <= 1355.0, "Tasarım grubu '{}' taştı: {:.1}", name, rect.max.x);
        }
    }
    app.undo();
    assert_eq!(app.doc.default_font, DocumentStyleSet::MinimalistTechnical.body_font());

    // 3. Metin <-> Tablo dönüşümü ve sütun sıralama (Undo destekli)
    let p_tbl = app.doc.push_paragraph(
        "Ürün|Fiyat\nZeytin|120\nÇay|45\nBadem|210",
        ParagraphStyle::Normal,
    );
    app.active_block = p_tbl;
    assert!(app.convert_active_paragraph_to_table());
    assert!(matches!(app.doc.blocks[p_tbl], Block::Table(_)));
    app.active_table_cell = Some((p_tbl, 1, 1));
    assert!(app.sort_active_table_column(true));
    assert_eq!(app.doc.blocks[p_tbl].as_table().unwrap().rows[1][0].text, "Çay");
    assert_eq!(app.doc.blocks[p_tbl].as_table().unwrap().rows[3][0].text, "Badem");
    assert!(app.convert_active_table_to_text("\t"));
    assert!(matches!(app.doc.blocks[p_tbl], Block::Paragraph(_)));

    // 4. Şekiller ve Tablolar Dizini + Sonnotlar (A4 tuval + modal + DOCX/PDF/HTML/MD/ODT dışa aktarma!)
    let ch_idx = app.doc.insert_chart_after(0, ChartKind::Pie);
    app.doc.blocks[ch_idx].as_chart_mut().unwrap().caption = "Şekil 1: Gelir Dağılımı".into();
    let en_num = app.doc.add_endnote(0, "AnvilWrite v3.6.0 sonnot doğrulama kaydı.".into());
    assert_eq!(en_num, 1);
    let tof_n = app.doc.generate_table_of_figures(0);
    assert!(tof_n >= 1);
    assert!(app.doc.to_plain_text().contains("ŞEKİLLER VE TABLOLAR DİZİNİ"));

    app.show_endnote_modal = true;
    app.active_tab = RibbonTab::References;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    run_frame_at(&mut app, &ctx, Vec2::new(920.0, 560.0));
    app.show_endnote_modal = false;

    // Tüm dışa aktarma formatlarında SONNOTLAR yer almalı!
    let dir = tempfile::tempdir().unwrap();
    let docx_p = dir.path().join("v360_endnotes.docx");
    let pdf_p = dir.path().join("v360_endnotes.pdf");
    let html_p = dir.path().join("v360_endnotes.html");
    let md_p = dir.path().join("v360_endnotes.md");
    let odt_p = dir.path().join("v360_endnotes.odt");

    anvilwrite_io::save_document(&app.doc, &docx_p).unwrap();
    anvilwrite_io::save_document(&app.doc, &pdf_p).unwrap();
    anvilwrite_io::save_document(&app.doc, &html_p).unwrap();
    anvilwrite_io::save_document(&app.doc, &md_p).unwrap();
    anvilwrite_io::save_document(&app.doc, &odt_p).unwrap();

    let html_s = std::fs::read_to_string(&html_p).unwrap();
    assert!(html_s.contains("SONNOTLAR") && html_s.contains("v3.6.0 sonnot"));
    let md_s = std::fs::read_to_string(&md_p).unwrap();
    assert!(md_s.contains("## SONNOTLAR") && md_s.contains("[i]"));
    let pdf_s = String::from_utf8_lossy(&std::fs::read(&pdf_p).unwrap()).into_owned();
    assert!(pdf_s.contains("SONNOTLAR"));
    let odt_reopened = anvilwrite_io::open_document(&odt_p).unwrap();
    assert!(odt_reopened.to_plain_text().contains("SONNOTLAR"));
    let docx_reopened = anvilwrite_io::open_document(&docx_p).unwrap();
    assert!(docx_reopened.to_plain_text().contains("SONNOTLAR"));
}

#[test]
fn test_v370_multicolumn_snippets_crossref_atesman_grid_bridge_and_feedback() {
    use anvilwrite_core::{Block, ChartKind, CrossRefKind, PageMargins};

    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // 1. Canlı Çok Sütunlu Düzen (1 / 2 / 3 Sütun + Sütun Sonu + DOCX/PDF/HTML export!)
    app.doc.blocks.clear();
    let h1 = app.doc.push_paragraph("Yönetici Özeti", ParagraphStyle::Heading1);
    let p1 = app.doc.push_paragraph(
        "İlk sütunda yer alan Türkçe rapor paragrafı. Yazılım performansı yüksektir.",
        ParagraphStyle::Normal,
    );
    let p2 = app.doc.push_paragraph(
        "İkinci sütun başlangıcı burada yer alır ve sütun sonu özelliğini doğrular.",
        ParagraphStyle::Normal,
    );
    app.active_block = p2;
    assert!(app.toggle_active_column_break());
    assert!(app.doc.blocks[p2].as_paragraph().unwrap().column_break_before);

    for cols in [1u8, 2u8, 3u8] {
        app.doc.page_setup.columns = cols;
        app.doc.page_setup.column_gap_mm = 9.0;
        app.active_tab = RibbonTab::Layout;
        run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
        run_frame_at(&mut app, &ctx, Vec2::new(920.0, 560.0));
    }

    let dir = tempfile::tempdir().unwrap();
    app.doc.page_setup.columns = 2;
    app.doc.page_setup.column_gap_mm = 10.0;
    let docx_col = dir.path().join("v370_cols.docx");
    let html_col = dir.path().join("v370_cols.html");
    let pdf_col = dir.path().join("v370_cols.pdf");
    anvilwrite_io::save_document(&app.doc, &docx_col).unwrap();
    anvilwrite_io::save_document(&app.doc, &html_col).unwrap();
    app.export_pdf_to_path(pdf_col.clone(), false).unwrap();

    let reopened = anvilwrite_io::open_document(&docx_col).unwrap();
    assert_eq!(reopened.page_setup.columns, 2);
    assert!((reopened.page_setup.column_gap_mm - 10.0).abs() < 0.8);
    assert!(
        reopened
            .blocks
            .iter()
            .filter_map(|b| b.as_paragraph())
            .any(|p| p.column_break_before),
        "DOCX roundtrip column_break_before korunmalı!"
    );
    let html_str = std::fs::read_to_string(&html_col).unwrap();
    assert!(html_str.contains("column-count:2;"), "HTML column-count eksik!");
    assert!(html_str.contains("break-before:column;"), "HTML column break eksik!");
    assert!(pdf_col.is_file() && std::fs::metadata(&pdf_col).unwrap().len() > 800);
    assert_eq!(app.last_exported_pdf_path.as_deref(), Some(pdf_col.as_path()));

    // 2. Özelleştirilebilir Kısayollar + Hızlı Parçalar (Snippets: /imza, /adres, /gizli, /tarih + Undo)
    assert!(app.settings.snippets.iter().any(|s| s.trigger == "/imza"));
    assert!(app.settings.snippets.iter().any(|s| s.trigger == "/adres"));
    assert!(app.settings.snippets.iter().any(|s| s.trigger == "/gizli"));
    assert!(app.settings.snippets.iter().any(|s| s.trigger == "/tarih"));

    let (exp_imza, trig) = app.try_expand_snippet_in_text("Not: /imza ").unwrap();
    assert_eq!(trig, "/imza");
    assert!(exp_imza.contains("Saygılarımla"));
    let (exp_tarih, _) = app.try_expand_snippet_in_text("/tarih\t").unwrap();
    assert!(!exp_tarih.contains("{TARIH}") && exp_tarih.contains('.'));

    app.active_block = p1;
    app.insert_snippet_content("Test Parçacık", "Özel");
    assert!(app.doc.blocks[p1].as_paragraph().unwrap().plain_text().contains("Test Parçacık"));
    app.undo();
    assert!(!app.doc.blocks[p1].as_paragraph().unwrap().plain_text().contains("Test Parçacık"));

    // Özel kısayol: focus_mode -> Ctrl+Shift+K
    app.settings
        .custom_shortcuts
        .insert("focus_mode".to_string(), "Ctrl+Shift+K".to_string());
    let ctrl_shift = egui::Modifiers {
        ctrl: true,
        shift: true,
        ..Default::default()
    };
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 820.0))),
        modifiers: ctrl_shift,
        events: vec![egui::Event::Key {
            key: egui::Key::K,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: ctrl_shift,
        }],
        ..Default::default()
    };
    assert!(!app.focus_mode);
    let _ = ctx.run(raw, |c| app.render_frame(c));
    assert!(app.focus_mode, "Özelleştirilmiş Ctrl+Shift+K Odak Modu'nu açmalı!");
    app.focus_mode = false;
    app.settings.custom_shortcuts.clear();

    // 3. Akıllı Çapraz Başvuru (`insert_cross_reference` + `refresh_cross_references`) + Modal render
    let t_idx = app.doc.insert_table_after(p2, 2, 2);
    let t_id = app.doc.blocks[t_idx].block_id().unwrap();
    let ch_idx = app.doc.insert_chart_after(t_idx, ChartKind::Bar);
    let ch_id = app.doc.blocks[ch_idx].block_id().unwrap();
    let h1_id = app.doc.blocks[h1].block_id().unwrap();
    assert_eq!(
        app.doc.insert_cross_reference(p1, h1_id, CrossRefKind::Heading).as_deref(),
        Some("Bkz. Bölüm 1")
    );
    assert_eq!(
        app.doc.insert_cross_reference(p1, t_id, CrossRefKind::Table).as_deref(),
        Some("Bkz. Tablo 1")
    );
    assert_eq!(
        app.doc.insert_cross_reference(p1, ch_id, CrossRefKind::Figure).as_deref(),
        Some("Bkz. Şekil 1")
    );
    app.doc.insert_table_after(p1, 2, 2);
    assert_eq!(app.doc.refresh_cross_references(), 1);
    assert!(app.doc.blocks[p1].as_paragraph().unwrap().plain_text().contains("Bkz. Tablo 2"));

    app.show_cross_ref_modal = true;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    app.show_cross_ref_modal = false;

    // 4. Ateşman Okunabilirlik + Belge İstatistikleri Modalı
    let rep = app.doc.analyze_readability();
    assert!(rep.words > 10 && rep.syllables > rep.words);
    assert!((0.0..=100.0).contains(&rep.atesman_score));
    app.show_word_count = true;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    app.show_word_count = false;

    // 5. Cross-Suite Köprü (`import_bridge_table_from_path` + `refresh_linked_table` + `AnvilPress'te Aç`)
    let csv_src = dir.path().join("satis.csv");
    std::fs::write(&csv_src, "Ürün;Adet;Gelir\nDefter;10;500\nKalem;25;250\n").unwrap();
    let bridge_json = dir.path().join("bridge_last_table.json");
    let payload = serde_json::json!({
        "source_path": csv_src.display().to_string(),
        "sheet_name": "Satışlar",
        "range_a1": "A1:C3",
        "title": "Q4 Satış Özeti",
        "rows": [
            ["Ürün", "Adet", "Gelir"],
            ["Defter", "10", "500"],
            ["Kalem", "25", "250"]
        ]
    });
    std::fs::write(&bridge_json, serde_json::to_string_pretty(&payload).unwrap()).unwrap();
    let linked_idx = app.import_bridge_table_from_path(&bridge_json).unwrap();
    assert!(matches!(app.doc.blocks[linked_idx], Block::Table(_)));
    assert_eq!(
        app.doc.blocks[linked_idx]
            .as_table()
            .unwrap()
            .linked_grid_source
            .as_ref()
            .unwrap()
            .sheet_name,
        "Satışlar"
    );
    // CSV kaynağını güncelle ve `refresh_linked_table` ile canlı yenile!
    std::fs::write(&csv_src, "Ürün;Adet;Gelir\nDefter;20;1000\nKalem;40;400\n").unwrap();
    let refreshed_rows = app.refresh_linked_table(linked_idx).unwrap();
    assert_eq!(refreshed_rows, 3);
    assert_eq!(app.doc.blocks[linked_idx].as_table().unwrap().rows[1][2].text, "1000");

    // 6. Sorun Bildir / Geri Bildirim (`FeedbackModal`, `build_feedback_markdown`, `build_github_issue_url`)
    let fb_md = crate::modals::build_feedback_markdown(
        crate::app::FeedbackCategory::Bug,
        "Çok sütun testi",
        "Örnek açıklama",
        true,
        app.settings.theme.label_tr(),
        app.ram_mb,
    );
    assert!(
        fb_md.contains(&format!("AnvilWrite v{}", crate::updater::CURRENT_VERSION)),
        "fb_md={}",
        fb_md
    );
    assert!(fb_md.contains("Windows"));
    assert!(fb_md.contains("multisampling=0"));
    let gh_url = crate::modals::build_github_issue_url(
        crate::app::FeedbackCategory::Bug,
        "Çok sütun testi",
        &fb_md,
    );
    assert!(gh_url.starts_with("https://github.com/mertdmrc8/AnvilWrite/issues/new?title="));
    assert!(gh_url.contains("&labels=bug"));
    app.show_feedback_modal = true;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    app.show_feedback_modal = false;

    // 7. Manuel Şerit Yazı Tipi Boyutu (10.5, 42, clamp 6..=144 + Undo!)
    app.active_block = p1;
    app.ribbon_font_size_text = "10.5".to_string();
    assert_eq!(app.apply_ribbon_font_size_input(), Some(10.5));
    assert!((app.active_paragraph_style().font_size - 10.5).abs() < 0.01);
    app.ribbon_font_size_text = "200".to_string();
    assert_eq!(app.apply_ribbon_font_size_input(), Some(144.0));
    app.undo();
    assert!((app.active_paragraph_style().font_size - 10.5).abs() < 0.01);

    // 8. Baskı Modalı Görsel Kenar Boşluğu Önizlemeleri + Manuel mm Girişleri + AnvilPress'te Aç
    app.doc.page_setup.margins = PageMargins {
        top_mm: 18.0,
        bottom_mm: 22.0,
        left_mm: 15.0,
        right_mm: 30.0,
    };
    app.show_print_modal = true;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    assert!(app.telemetry.last_print_paper_rect.is_some());
    app.show_print_modal = false;

    // 9. Varsayılan Program (HKCU) Kayıt Defteri Girdileri (host kayıt defterine dokunmadan!)
    let fake_exe = std::path::Path::new(r"C:\Program Files\AnvilWrite\AnvilWrite.exe");
    let reg_entries = crate::settings::default_app_registry_entries(fake_exe);
    assert!(reg_entries.iter().any(|e| {
        e.key == r"HKCU\Software\Classes\AnvilWrite.Document\shell\open\command"
            && e.value_data == r#""C:\Program Files\AnvilWrite\AnvilWrite.exe" "%1""#
    }));
    assert!(reg_entries.iter().any(|e| {
        e.key == r"HKCU\Software\RegisteredApplications"
            && e.value_name == "AnvilWrite"
            && e.value_data == r"Software\AnvilWrite\Capabilities"
    }));
    for ext in [".docx", ".odt", ".rtf", ".md", ".txt"] {
        assert!(
            reg_entries.iter().any(|e| e.key == format!(r"HKCU\Software\Classes\{}\OpenWithProgids", ext)),
            "OpenWithProgids eksik: {}",
            ext
        );
        assert!(
            reg_entries.iter().any(|e| {
                e.key == r"HKCU\Software\AnvilWrite\Capabilities\FileAssociations"
                    && e.value_name == ext
                    && e.value_data == "AnvilWrite.Document"
            }),
            "FileAssociations eksik: {}",
            ext
        );
    }

    // 10. Ayarlar modalı tüm kategoriler (Kısayollar + Hızlı Parçalar + Varsayılan Program + Hakkında) paniksiz çizilmeli
    app.show_settings = true;
    for &cat in crate::app::SettingsCategory::ALL {
        app.settings_cat = cat;
        run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
        run_frame_at(&mut app, &ctx, Vec2::new(920.0, 560.0));
    }
    app.show_settings = false;
}

#[test]
fn test_v380_versions_typography_cleaner_dynamic_hf_tokens_and_shapes() {
    use anvilwrite_core::{Block, DiffLine, ShapeKind};
    use crate::app::ActivePopup;
    use crate::versions::{
        delete_version_snapshot, list_version_snapshots_in_dir, load_version_snapshot_from_path,
        save_version_snapshot_to_dir, MAX_VERSION_SNAPSHOTS,
    };

    assert_eq!(crate::updater::CURRENT_VERSION, "3.12.4");

    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    let tmp_dir = tempfile::tempdir().unwrap();
    let ver_dir = tmp_dir.path().join("versions_test");
    app.version_dir_override = Some(ver_dir.clone());

    // ── 1. Canlı Belge Sürüm Geçmişi / Anlık Görüntüler (Max 25 budama + canlı diff + Undo destekli geri dönüş) ──
    app.doc.title = "AnvilWrite v3.8.0 Raporu".to_string();
    app.doc.author = "Dr. Mert Kaya".to_string();
    app.doc.blocks.clear();
    app.doc.push_paragraph("Birinci taslak satırı.", ParagraphStyle::Normal);

    let snap1 = app.save_current_version_snapshot("Taslak 1").unwrap();
    assert_eq!(snap1.label, "Taslak 1");
    assert_eq!(snap1.block_count, 1);

    // Belgeyi değiştirip ikinci anlık görüntü al ve canlı diff'i doğrula
    app.doc.push_paragraph("Hakem sonrası eklenen ikinci satır.", ParagraphStyle::Normal);
    app.open_versions_modal();
    app.select_version_snapshot(&snap1.id);
    assert!(
        app.version_diff_cache
            .iter()
            .any(|d| matches!(d, DiffLine::Added(s) if s.contains("Hakem sonrası"))),
        "Canlı diff eklenen satırı göstermeli: {:?}",
        app.version_diff_cache
    );
    // Sürüm Geçmişi modalı hem 1360x820 hem 920x560 boyutunda paniksiz çizilmeli
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    run_frame_at(&mut app, &ctx, Vec2::new(920.0, 560.0));
    assert!(app.telemetry.last_modal_rect.is_some());

    // Geri dön -> belge eski haline dönmeli, Ctrl+Z (undo) ile geri alınabilmeli!
    assert!(app.restore_version_snapshot(&snap1.id));
    assert_eq!(app.doc.blocks.len(), 1);
    assert!(!app.doc.to_plain_text().contains("Hakem sonrası"));
    app.undo();
    assert_eq!(app.doc.blocks.len(), 2, "Sürüm geri yükleme işlemi Undo ile geri alınabilmeli!");
    assert!(app.doc.to_plain_text().contains("Hakem sonrası"));

    // Tek tek yükle + sil + 27 anlık görüntüde max 25 sınırı testi
    let listed = list_version_snapshots_in_dir(&ver_dir);
    assert_eq!(listed.len(), 1);
    let loaded_snap = load_version_snapshot_from_path(&listed[0].0).unwrap();
    assert_eq!(loaded_snap.id, snap1.id);
    delete_version_snapshot(&listed[0].0).unwrap();
    assert!(list_version_snapshots_in_dir(&ver_dir).is_empty());

    for i in 1..=(MAX_VERSION_SNAPSHOTS + 3) {
        save_version_snapshot_to_dir(&ver_dir, &app.doc, &format!("Sürüm {}", i)).unwrap();
    }
    let after_cap = list_version_snapshots_in_dir(&ver_dir);
    assert_eq!(
        after_cap.len(),
        MAX_VERSION_SNAPSHOTS,
        "Klasörde en fazla {} anlık görüntü tutulmalı",
        MAX_VERSION_SNAPSHOTS
    );
    assert_eq!(after_cap[0].1.label, format!("Sürüm {}", MAX_VERSION_SNAPSHOTS + 3));
    app.show_versions_modal = false;

    // ── 2. Akıllı Belge & Tipografi Temizleyici + Modal + Undo ──
    app.doc.blocks.clear();
    app.doc.push_paragraph(
        "Akıllı  temizlik   \"harika\" -- çalışıyor...   ",
        ParagraphStyle::Normal,
    );
    app.doc.push_paragraph("", ParagraphStyle::Normal);
    app.doc.push_paragraph("", ParagraphStyle::Normal);
    app.doc.push_paragraph("İkinci paragraf.", ParagraphStyle::Normal);

    let audit_before = app.doc.audit_typography();
    assert!(audit_before.total_issues() >= 6);

    app.show_typography_cleaner_modal = true;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    run_frame_at(&mut app, &ctx, Vec2::new(920.0, 560.0));
    assert!(app.telemetry.last_modal_rect.is_some());

    let fixed_cnt = app.apply_typography_cleanup();
    assert!(fixed_cnt >= 6);
    assert_eq!(
        app.doc.blocks[0].as_paragraph().unwrap().plain_text(),
        "Akıllı temizlik “harika” — çalışıyor…"
    );
    assert_eq!(app.doc.audit_typography().total_issues(), 0);
    // Undo ile eski kirli metne dönebilmeli!
    app.undo();
    assert!(app.doc.audit_typography().total_issues() >= 6);
    app.redo();
    assert_eq!(app.doc.audit_typography().total_issues(), 0);
    app.show_typography_cleaner_modal = false;

    // ── 3. Dinamik Üstbilgi / Altbilgi Alan Tokenları (Tuval, Baskı Önizleme, PDF, DOCX, HTML) ──
    app.doc.page_setup.header_text = "{{BASLIK}} | {{YAZAR}} | {{TARIH}}".to_string();
    app.doc.page_setup.footer_text = "{{DOSYA}} — Sayfa {{SAYFA}} / {{TOPLAM_SAYFA}}".to_string();
    app.editing_header = true;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    app.editing_header = false;
    app.editing_footer = true;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    app.editing_footer = false;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));

    // ── 4. Vektörel Şekil & Diyagram Blokları (5 tür + tuval + ShapePicker + Del + PDF/DOCX/ODT/HTML/RTF) ──
    app.active_tab = RibbonTab::Insert;
    app.active_popup = ActivePopup::ShapePicker;
    app.popup_anchor = Pos2::new(360.0, 130.0);
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    app.active_popup = ActivePopup::None;

    let mut last_shape_idx = 0usize;
    for &kind in ShapeKind::ALL {
        let idx = app.doc.insert_shape_after(app.doc.blocks.len() - 1, kind);
        assert!(matches!(app.doc.blocks[idx], Block::Shape(_)));
        app.active_block = idx;
        last_shape_idx = idx;
        run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    }

    // Print Preview (dinamik üst/altbilgi + vektörel şekiller)
    app.show_print_modal = true;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    assert!(app.telemetry.last_print_paper_rect.is_some());
    app.show_print_modal = false;

    // PDF, DOCX, ODT, HTML ve RTF dışa aktarma doğrulaması
    let pdf_p = tmp_dir.path().join("v380_export.pdf");
    let docx_p = tmp_dir.path().join("v380_export.docx");
    let odt_p = tmp_dir.path().join("v380_export.odt");
    let html_p = tmp_dir.path().join("v380_export.html");
    let rtf_p = tmp_dir.path().join("v380_export.rtf");

    anvilwrite_io::save_document(&app.doc, &pdf_p).unwrap();
    anvilwrite_io::save_document(&app.doc, &docx_p).unwrap();
    anvilwrite_io::save_document(&app.doc, &odt_p).unwrap();
    anvilwrite_io::save_document(&app.doc, &html_p).unwrap();
    anvilwrite_io::save_document(&app.doc, &rtf_p).unwrap();

    // PDF: dinamik tokenlar çözümlenmiş olmalı ve şekil metinleri yer almalı
    let pdf_raw = String::from_utf8_lossy(&std::fs::read(&pdf_p).unwrap()).into_owned();
    assert!(!pdf_raw.contains("{{BASLIK}}") && !pdf_raw.contains("{{SAYFA}}"));
    assert!(pdf_raw.contains("v3.8.0_export.pdf") || pdf_raw.contains("v380_export.pdf"));
    assert!(pdf_raw.contains("AnvilWrite v3.8.0 Raporu"));

    // HTML: dinamik tokenlar çözümlenmiş + 5 SVG şekil blokları yer almalı
    let html_s = std::fs::read_to_string(&html_p).unwrap();
    assert!(!html_s.contains("{{BASLIK}}") && !html_s.contains("{{SAYFA}}"));
    assert!(html_s.contains("AnvilWrite v3.8.0 Raporu"));
    assert!(html_s.contains("Dr. Mert Kaya"));
    assert!(html_s.contains("v380_export.html"));
    assert!(html_s.contains("<svg viewBox=\"0 0 520 120\""));
    assert!(html_s.contains("1. Planlama") && html_s.contains("3. Değerlendirme"));

    // ODT: şekil blokları ODT'de okunabilir olmalı
    let odt_doc = anvilwrite_io::open_document(&odt_p).unwrap();
    let odt_txt = odt_doc.to_plain_text();
    assert!(odt_txt.contains("Süreç Adımı") && odt_txt.contains("1. Planlama"));

    // DOCX: dinamik üstbilgi/altbilgi + şekil çerçeve tabloları bozulmadan açılmalı
    let docx_doc = anvilwrite_io::open_document(&docx_p).unwrap();
    let docx_txt = docx_doc.to_plain_text();
    assert!(docx_txt.contains("Süreç Adımı") && docx_txt.contains("1. Planlama"));
    assert!(docx_doc.page_setup.header_text.contains("AnvilWrite v3.8.0 Raporu"));
    assert!(!docx_doc.page_setup.header_text.contains("{{BASLIK}}"));

    // Del tuşu aktif şekil bloğunu silebilmeli
    let count_before_del = app.doc.blocks.len();
    app.active_block = last_shape_idx;
    let del_raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 820.0))),
        events: vec![egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: Some(egui::Key::Delete),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };
    let _ = ctx.run(del_raw, |c| app.render_frame(c));
    assert_eq!(app.doc.blocks.len(), count_before_del - 1, "Del tuşu seçili şekli silmeli!");

    // Tüm sekmelerde 920x560 ve 1360x820 sıfır çakışma + kompakt şerit doğrulaması
    for &tab in RibbonTab::ALL {
        app.active_tab = tab;
        run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
        for (name, rect) in &app.telemetry.ribbon_group_rects {
            assert!(rect.width() < 520.0, "tab={:?} group='{}' width={:.1}", tab, name, rect.width());
            assert!(rect.max.x <= 1355.0, "tab={:?} group='{}' max_x={:.1}", tab, name, rect.max.x);
        }
        run_frame_at(&mut app, &ctx, Vec2::new(920.0, 560.0));
        assert!(app.telemetry.top_bar_left_end_x <= app.telemetry.top_bar_right_start_x + 1.0);
        assert!(app.telemetry.status_left_end_x <= app.telemetry.status_right_start_x + 1.0);
    }
}

#[test]
fn test_v390_audit_w01_to_w09_paste_pdf_minus_ctrl_h_citations_footnotes_tabs_and_spellcheck() {
    assert_eq!(crate::updater::CURRENT_VERSION, "3.12.4");
    let dir = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // ── W01 & W08: 34 satırlı (~780 sözcük) çok satırlı yapıştırma -> 34 ayrı paragraf + 1 Undo + Sayfa 1 / 2+ ──
    assert!(app.settings.paste_split_lines_as_paragraphs, "Varsayılan olarak satırlar paragrafa bölünmeli");
    let mut article_lines: Vec<String> = Vec::with_capacity(34);
    article_lines.push("Türkçe Kurumsal Belge Motoru Denetim Makalesi".to_string());
    for i in 1..34 {
        article_lines.push(format!(
            "Paragraf {}: Yerel Rust belge motoru yüksek hız, düşük bellek tüketimi, güvenilir OOXML dışa aktarım ve eksiksiz Türkçe yazım denetimi hedefler. Bu bölümdeki değerlendirmeler ölçüm verileriyle doğrulanmıştır.",
            i
        ));
    }
    let multi_line_article = article_lines.join("\r\n");

    // Aktif paragraf TextEdit odaklıyken bile `Event::Paste` yakalanıp 34 ayrı paragrafa bölünmeli!
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    let paste_raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 820.0))),
        events: vec![egui::Event::Paste(multi_line_article.clone())],
        ..Default::default()
    };
    let _ = ctx.run(paste_raw, |c| app.render_frame(c));
    assert_eq!(app.doc.blocks.len(), 34, "W01: 34 satırlı metin 34 ayrı paragraf olmalı!");
    assert_eq!(app.active_block, 33, "W01: İmleç son yapıştırılan paragrafta olmalı!");
    assert_eq!(
        app.active_cursor_char,
        article_lines[33].chars().count(),
        "W01: İmleç son paragrafın sonunda olmalı!"
    );

    // Satır 1'e Başlık 1 uygulamak YALNIZCA satır 1'i stillendirmeli (tüm makaleyi değil!)
    app.active_block = 0;
    app.apply_paragraph_named_style(anvilwrite_core::ParagraphStyle::Heading1);
    assert_eq!(
        app.doc.blocks[0].as_paragraph().unwrap().style,
        anvilwrite_core::ParagraphStyle::Heading1
    );
    assert_eq!(
        app.doc.blocks[1].as_paragraph().unwrap().style,
        anvilwrite_core::ParagraphStyle::Normal,
        "W01: Başlık 1 yalnızca 1. paragrafa uygulanmalı!"
    );

    // W08: 778+ sözcüklü 34 paragraflı makale en az 2 A4 sayfası olarak raporlanmalı!
    let (page_map, total_pages) = app.doc.compute_block_page_map();
    assert!(
        total_pages >= 2,
        "W08: 34 paragraflı (~780 sözcük) makale en az 2 sayfa göstermeli, gelen: {}",
        total_pages
    );
    assert_eq!(page_map[0], 1);
    assert!(*page_map.last().unwrap() >= 2);

    // Tek Undo (Başlık 1 geri), 2. Undo (tüm 34 paragraflık yapıştırma tek adımda geri!)
    app.undo();
    assert_eq!(
        app.doc.blocks[0].as_paragraph().unwrap().style,
        anvilwrite_core::ParagraphStyle::Normal
    );
    app.undo();
    assert_eq!(app.doc.blocks.len(), 1, "W01: Çok satırlı yapıştırma tek Undo adımında geri alınmalı!");

    // Tercih kapatılınca (`Satır sonlarını koru`) tek paragraf içinde \n korunmalı
    app.settings.paste_split_lines_as_paragraphs = false;
    app.paste_text_into_active("Satır A\nSatır B");
    assert_eq!(app.doc.blocks.len(), 1);
    assert_eq!(app.doc.blocks[0].as_paragraph().unwrap().plain_text(), "Satır A\nSatır B");
    app.settings.paste_split_lines_as_paragraphs = true;

    // ── W02: PDF dışa aktarımında Unicode eksi (U+2212) asla düşmemeli ──
    let pdf_path = dir.path().join("w02_app_minus.pdf");
    app.new_document();
    app.paste_text_into_active("Sonuç: −263.020,34 TL\nFormül: N = R(q × p × (1 − d))");
    app.export_pdf_to_path(pdf_path.clone(), false).unwrap();
    let pdf_lossy = String::from_utf8_lossy(&std::fs::read(&pdf_path).unwrap()).into_owned();
    assert!(pdf_lossy.contains("-263.020,34 TL"), "W02: PDF eksi işareti kayboldu!");
    assert!(pdf_lossy.contains("1 - d"), "W02: Formüldeki eksi işareti kayboldu!");

    // ── W03: Ctrl+H metin silmemeli, Dosya sekmesinde Ctrl+F çalışmalı, Bul vurguları senkron olmalı ──
    app.new_document();
    app.doc.blocks[0]
        .as_paragraph_mut()
        .unwrap()
        .set_plain_text_preserving_style("Bakiye 1200".to_string());
    app.active_block = 0;
    app.active_cursor_char = 11;
    app.focus_block = Some(0);
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));

    let ctrl_h_raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 820.0))),
        modifiers: egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        },
        events: vec![
            egui::Event::Key {
                key: egui::Key::H,
                physical_key: Some(egui::Key::H),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers {
                    ctrl: true,
                    command: true,
                    ..Default::default()
                },
            },
            egui::Event::Text("\x08".to_string()),
        ],
        ..Default::default()
    };
    let _ = ctx.run(ctrl_h_raw, |c| app.render_frame(c));
    assert!(app.show_find_replace && app.find_replace_mode, "W03: Ctrl+H Bul ve Değiştir'i açmalı!");
    assert_eq!(
        app.doc.blocks[0].as_paragraph().unwrap().plain_text(),
        "Bakiye 1200",
        "W03: Ctrl+H asla '0' karakterini silmemeli!"
    );

    // Dosya (File) sekmesi aktifken Ctrl+F güvenilir şekilde Bul'u açmalı
    app.show_find_replace = false;
    app.active_tab = RibbonTab::File;
    let ctrl_f_raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 820.0))),
        modifiers: egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        },
        events: vec![egui::Event::Key {
            key: egui::Key::F,
            physical_key: Some(egui::Key::F),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                ctrl: true,
                command: true,
                ..Default::default()
            },
        }],
        ..Default::default()
    };
    let _ = ctx.run(ctrl_f_raw, |c| app.render_frame(c));
    assert!(app.show_find_replace, "W03: Dosya sekmesinde Ctrl+F Bul panelini açmalı!");

    // Tam sözcük / Büyük-küçük harf değişiminde search_matches hemen 0'a düşmeli
    app.find_query = "Baki".to_string();
    app.find_opts.whole_word = false;
    app.refresh_search();
    assert_eq!(app.search_matches.len(), 1);
    app.find_opts.whole_word = true;
    app.refresh_search();
    assert!(
        app.search_matches.is_empty(),
        "W03: Tam sözcük etkinken kısmi eşleşme 0 olmalı (bayat sarı vurgu kalmamalı)!"
    );
    app.show_find_replace = false;

    // ── W04 & W05: Çok yazarlı APA 7 / IEEE atıfları + otomatik metin içi güncelleme + .docx roundtrip ──
    app.new_document();
    app.doc.blocks[0]
        .as_paragraph_mut()
        .unwrap()
        .set_plain_text_preserving_style("Akademik değerlendirme sonuçları".to_string());
    let s1 = app.doc.add_source(
        "Örnek, İ. ve Çelik, Ş.",
        "2026",
        "Ofis Denetimi",
        "Bilim Yayınları",
        "",
    );
    let _s2 = app.doc.add_source(
        "Örnek, İ., Çelik, Ş. ve Kaya, M.",
        "2026",
        "Üç Yazarlı Çalışma",
        "Bilim Yayınları",
        "",
    );
    assert_eq!(
        app.doc.sources[0].format_in_text(anvilwrite_core::CitationStyle::Apa7, 1),
        "(Örnek & Çelik, 2026)"
    );
    assert_eq!(
        app.doc.sources[1].format_in_text(anvilwrite_core::CitationStyle::Apa7, 2),
        "(Örnek vd., 2026)"
    );
    let c1 = app.doc.insert_citation(0, s1).unwrap();
    assert_eq!(c1, "(Örnek & Çelik, 2026)");
    app.doc.insert_or_update_bibliography();
    let (in_n, bib_n) = app.doc.set_citation_style_and_update(anvilwrite_core::CitationStyle::Ieee);
    assert_eq!(in_n, 1, "W04: APA7 -> IEEE geçişi metin içi atıfı [1] yapmalı!");
    assert_eq!(bib_n, 2);
    assert!(
        app.doc.blocks[0].as_paragraph().unwrap().plain_text().contains("[1]"),
        "W04: Paragraftaki atıf [1] olarak güncellenmeliydi!"
    );
    let pid0 = app.doc.blocks[0].as_paragraph().unwrap().id;
    app.doc.add_footnote(pid0, "Dipnot metni ayrı XML parçasında saklanır.".to_string());

    let cite_docx = dir.path().join("w05_cite_fn.docx");
    assert!(app.save_to_path(cite_docx.clone()));
    let reloaded_doc = anvilwrite_io::open_document(&cite_docx).unwrap();
    assert_eq!(reloaded_doc.sources.len(), 2);
    assert_eq!(reloaded_doc.citation_style, anvilwrite_core::CitationStyle::Ieee);
    assert_eq!(reloaded_doc.footnotes.len(), 1);

    // ── W06 & W09: Kirli taslak koruma, belge-izole Undo (Ctrl+Z no-op) ve kirli sekme kapatma onayı ──
    app.new_document();
    app.doc.title = "Belge2".to_string();
    app.paste_text_into_active("Kirli taslak metni kesinlikle korunmalı!");
    assert!(app.active_tab_is_dirty());
    let tabs_before_open = app.tabs.len();

    // Kirli taslak aktifken diskten dosya açınca taslağı EZMEMELİ, YENİ SEKMERE açmalı!
    app.open_path(cite_docx.clone());
    assert_eq!(
        app.tabs.len(),
        tabs_before_open + 1,
        "W06: Kirli sekme varken dosya açmak yeni sekme açmalı, taslağı ezmemeli!"
    );
    assert!(!app.active_tab_is_dirty(), "Yeni açılan dosya temiz başlamalı!");
    assert!(!app.history.can_undo(), "W06: Yeni açılan dosyanın Undo geçmişi boş olmalı!");

    // Yeni açılan dosyada Ctrl+Z TAMAMEN NO-OP olmalı (içeriği silmemeli!)
    let words_opened = app.doc.compute_stats().words;
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    let ctrl_z_raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1360.0, 820.0))),
        modifiers: egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        },
        events: vec![egui::Event::Key {
            key: egui::Key::Z,
            physical_key: Some(egui::Key::Z),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                ctrl: true,
                command: true,
                ..Default::default()
            },
        }],
        ..Default::default()
    };
    let _ = ctx.run(ctrl_z_raw, |c| app.render_frame(c));
    assert_eq!(
        app.doc.compute_stats().words,
        words_opened,
        "W06: Yeni açılan belgede Ctrl+Z içeriği asla silmemeli!"
    );

    // W09: Kirli taslak sekmesini (`idx = 0`) kapatmaya çalışmak sessizce kapatmamalı, onay modalı açmalı!
    let tab_count_before_close = app.tabs.len();
    app.close_doc_tab(0);
    assert_eq!(
        app.pending_tab_close,
        Some(0),
        "W09: Kirli sekmede × tıklamak onay modalını açmalı!"
    );
    assert_eq!(
        app.tabs.len(),
        tab_count_before_close,
        "W09: Onay verilmeden kirli sekme kapatılmamalı!"
    );
    // Modal başlığı ve çizimi sıfır hata vermeli
    run_frame_at(&mut app, &ctx, Vec2::new(1360.0, 820.0));
    assert!(app.telemetry.last_modal_rect.is_some());

    // İptal (Esc) sekmeyi ve içeriğini korur
    app.pending_tab_close = None;
    app.switch_doc_tab(0);
    assert!(
        app.doc.to_plain_text().contains("Kirli taslak metni"),
        "W06/W09: Kirli taslak metni bozulmadan korunmalı!"
    );

    // Kaydetmeden Kapat (`force_close_doc_tab`) sekmeyi kapatır ve eski durum mesajını temizler
    app.status_message = "Eski sekmeye ait mesaj".to_string();
    app.force_close_doc_tab(0);
    assert!(
        app.status_message.is_empty(),
        "W09: Kapatılan sekmeye ait eski durum mesajı temizlenmeli!"
    );

    // ── W07: Türkçe Yazım Denetleyicisi Doğruluğu (Sayfa 47 tam 3 satırlık test) ──
    let checker = anvilwrite_core::SpellChecker::new();
    let audit_text = "Kuruş farkı sıfır oldu.\nKruuş farkı sıfr oldu.\nBu hesaplama liste üzerinden yapıldı.";
    let issues = checker.check_text(audit_text);
    let flagged_words: Vec<&str> = issues.iter().map(|(w, _, _, _)| w.as_str()).collect();
    assert_eq!(
        flagged_words,
        vec!["Kruuş", "sıfr"],
        "W07: Yalnızca 'Kruuş' ve 'sıfr' işaretlenmeliydi! İşaretlenenler: {:?}",
        issues
    );
    assert!(
        issues[0].3.iter().any(|s| s == "Kuruş"),
        "W07: 'Kruuş' önerileri 'Kuruş' içermeli! öneriler={:?}",
        issues[0].3
    );
    assert!(
        issues[1].3.iter().any(|s| s == "sıfır"),
        "W07: 'sıfr' önerileri 'sıfır' içermeli! öneriler={:?}",
        issues[1].3
    );
}

#[test]
fn test_v310_spellcheck_sentence_context_and_plain_export_warning() {
    assert_eq!(crate::updater::CURRENT_VERSION, "3.12.4");
    let dir = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // 1. Yazım Denetimi tam cümle bağlamı (`sentence_context`) ve satır numarası (`line_in_para`)
    app.doc.blocks.clear();
    app.doc.push_paragraph(
        "Kuruş farkı sıfır oldu.\nKruuş farkı sıfr oldu.\nBu hesaplama liste üzerinden yapıldı.",
        ParagraphStyle::Normal,
    );
    app.doc.push_paragraph(
        "İlk cümle doğru yazıldı. Bu cümlede Kruuş farkı sıfr oldu! Son cümle temiz.",
        ParagraphStyle::Normal,
    );

    let issues = app.spell_checker.check_document(&app.doc);
    assert_eq!(issues.len(), 4, "Tam 4 yazım sorunu bekleniyordu: {:?}", issues);

    // Paragraf 1, Satır 2: `Kruuş` ve `sıfr` -> tam cümle bağlamı "Kruuş farkı sıfr oldu."
    assert_eq!(issues[0].block_index, 0);
    assert_eq!(issues[0].word, "Kruuş");
    assert_eq!(issues[0].line_in_para, 2);
    assert_eq!(issues[0].sentence_context, "Kruuş farkı sıfr oldu.");
    let s0_chars: Vec<char> = issues[0].sentence_context.chars().collect();
    let sliced0: String = s0_chars[issues[0].word_start_in_sentence..issues[0].word_end_in_sentence]
        .iter()
        .collect();
    assert_eq!(sliced0, "Kruuş");

    assert_eq!(issues[1].block_index, 0);
    assert_eq!(issues[1].word, "sıfr");
    assert_eq!(issues[1].line_in_para, 2);
    assert_eq!(issues[1].sentence_context, "Kruuş farkı sıfr oldu.");
    let s1_chars: Vec<char> = issues[1].sentence_context.chars().collect();
    let sliced1: String = s1_chars[issues[1].word_start_in_sentence..issues[1].word_end_in_sentence]
        .iter()
        .collect();
    assert_eq!(sliced1, "sıfr");

    // Paragraf 2, Satır 1: yalnızca ortadaki cümle ayıklanmalı!
    assert_eq!(issues[2].block_index, 1);
    assert_eq!(issues[2].word, "Kruuş");
    assert_eq!(issues[2].line_in_para, 1);
    assert_eq!(issues[2].sentence_context, "Bu cümlede Kruuş farkı sıfr oldu!");
    assert_eq!(issues[3].word, "sıfr");
    assert_eq!(issues[3].sentence_context, "Bu cümlede Kruuş farkı sıfr oldu!");

    // Yazım Denetimi modalı hem 1360x820 hem 920x560 boyutunda ve Açık/Koyu temada sıfır çakışmayla çizilmeli!
    app.run_spellcheck_and_open();
    assert!(app.show_spellcheck_modal);
    for tm in [ThemeMode::Light, ThemeMode::Dark] {
        app.settings.theme = tm;
        for vp in [Vec2::new(1360.0, 820.0), Vec2::new(920.0, 560.0)] {
            run_frame_at(&mut app, &ctx, vp);
            let modal_r = app
                .telemetry
                .last_modal_rect
                .expect("Yazım denetimi modalı çizilmeliydi");
            assert!(
                modal_r.width() <= vp.x && modal_r.height() <= vp.y,
                "Yazım denetimi modalı ekrana sığmalı! vp={:?}, modal={:?}",
                vp,
                modal_r
            );
            assert!(app.telemetry.top_bar_left_end_x <= app.telemetry.top_bar_right_start_x + 1.0);
            assert!(app.telemetry.status_left_end_x <= app.telemetry.status_right_start_x + 1.0);
        }
    }
    app.show_spellcheck_modal = false;

    // 2. Düz Metin (.txt) ve Markdown (.md) Kayıplı Aktarım Uyarısı (Sayfa 35)
    app.new_document();
    app.doc.blocks[0]
        .as_paragraph_mut()
        .unwrap()
        .set_plain_text_preserving_style("Akademik belge gövdesi.".to_string());
    let pid0 = app.doc.blocks[0].as_paragraph().unwrap().id;
    app.doc.add_footnote(pid0, "Önemli akademik dipnot.".to_string());
    let sid = app.doc.add_source("Örnek, İ. ve Çelik, Ş.", "2026", "Denetim", "Yayın", "");
    app.doc.insert_citation(0, sid);
    let t_idx = app.doc.insert_table_after(0, 2, 2);
    app.doc.insert_equation_after(t_idx, "E = mc^2", "eq:einstein");

    let orig_docx = dir.path().join("orijinal_akademik.docx");
    assert!(app.save_to_path(orig_docx.clone()));
    assert_eq!(app.file_path.as_ref(), Some(&orig_docx));
    assert!(
        app.plain_export_warning.is_none(),
        ".docx kaydında düz metin uyarısı çıkmamalı!"
    );

    // .txt dışa aktarımı -> uyarı şeridi + durum mesajı tüm zengin yapıları listelemeli ve orijinal .docx sekmesi açık kalmalı!
    let txt_path = dir.path().join("aktarim.txt");
    assert!(app.save_to_path(txt_path.clone()));
    assert!(txt_path.exists());
    assert_eq!(
        app.file_path.as_ref(),
        Some(&orig_docx),
        ".txt dışa aktarımı orijinal .docx sekmesinin yolunu ezmemeli!"
    );
    let warn_txt = app
        .plain_export_warning
        .as_deref()
        .expect(".txt kayıplı dışa aktarımında uyarı şeridi görünmeli!");
    assert!(
        warn_txt.contains("dipnotlar")
            && warn_txt.contains("atıf ve kaynakça")
            && warn_txt.contains("tablolar")
            && warn_txt.contains("denklemler"),
        "Uyarı tüm dönüştürülen akademik/zengin yapıları listelemeli: {}",
        warn_txt
    );
    assert!(app.status_message.contains("dipnotlar"));

    // .md dışa aktarımı da aynı şekilde engelleyici olmayan uyarı üretmeli ve orijinal sekmeyi korumalı!
    let md_path = dir.path().join("aktarim.md");
    assert!(app.save_to_path(md_path.clone()));
    assert!(md_path.exists());
    assert_eq!(app.file_path.as_ref(), Some(&orig_docx));
    let warn_md = app
        .plain_export_warning
        .as_deref()
        .expect(".md kayıplı dışa aktarımında uyarı şeridi görünmeli!");
    assert!(warn_md.contains("Markdown (.md)") && warn_md.contains("dipnotlar"));

    // Uyarı şeridi açıkken hem 1360x820 hem 920x560 boyutunda Açık/Koyu temada sıfır çakışma!
    for tm in [ThemeMode::Light, ThemeMode::Dark] {
        app.settings.theme = tm;
        for vp in [Vec2::new(1360.0, 820.0), Vec2::new(920.0, 560.0)] {
            run_frame_at(&mut app, &ctx, vp);
            assert!(app.telemetry.top_bar_left_end_x <= app.telemetry.top_bar_right_start_x + 1.0);
            assert!(app.telemetry.status_left_end_x <= app.telemetry.status_right_start_x + 1.0);
        }
    }
}

#[test]
fn test_r5_spellcheck_turkish_proper_nouns_and_shortcut_isolation() {
    use anvilwrite_core::{Block, SpellChecker};

    // 1. Türkçe kesme işaretli özel isimler yanlış pozitif vermemeli, gerçek hatalar yakalanmalı!
    let sc = SpellChecker::new();
    let proper_issues = sc.check_text("Hatay'da ve Çorum'da ayrıca Boran’ın defteri incelendi.");
    assert!(
        proper_issues.is_empty(),
        "Türkçe kesme işaretli özel isimler hatalı sayılmamalı: {:?}",
        proper_issues
    );
    let typo_issues = sc.check_text("Kruuş farkı sıfr oldu ve Hatayyy'da kaldı.");
    let flagged: Vec<&str> = typo_issues.iter().map(|(w, _, _, _)| w.as_str()).collect();
    assert!(flagged.contains(&"Kruuş"), "Kruuş yakalanmalı: {:?}", flagged);
    assert!(flagged.contains(&"sıfr"), "sıfr yakalanmalı: {:?}", flagged);
    assert!(flagged.contains(&"Hatayyy"), "Üçlü harf tekrarı yakalanmalı: {:?}", flagged);

    // 2. Gövde dışındaki metin kutusu (ör. tablo hücresi veya gezinti arama) odaklıyken Ctrl+Z/B/Enter belgeyi bozmamalı!
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    app.doc.blocks.clear();
    app.doc.push_paragraph("Gövde paragrafı", ParagraphStyle::Normal);
    let tbl_idx = app.doc.insert_table_after(0, 2, 2);
    let tbl_id = app.doc.blocks[tbl_idx].as_table().unwrap().id;
    app.active_block = 0;
    app.snapshot_before_edit();
    app.doc.blocks[0]
        .as_paragraph_mut()
        .unwrap()
        .set_plain_text_preserving_style("Güncel metin".to_string());
    let blocks_before = app.doc.blocks.len();
    let bold_before = app.active_paragraph_style().bold;

    // İlk kareyi çiz ve odağı tablo hücresine ver
    run_frame_at(&mut app, &ctx, Vec2::new(1280.0, 800.0));
    let cell_id = egui::Id::new(("anvilwrite_tbl", app.doc_session_id, tbl_id, 0usize, 0usize));
    ctx.memory_mut(|m| m.request_focus(cell_id));
    run_frame_at(&mut app, &ctx, Vec2::new(1280.0, 800.0));
    assert_eq!(ctx.memory(|m| m.focused()), Some(cell_id));

    // Ctrl+Z, Ctrl+B, Ctrl+Enter gönder -> hiçbiri gövde paragrafını geri almamalı/kalınlaştırmamalı/sayfa sonu eklememeli!
    for key in [egui::Key::Z, egui::Key::B, egui::Key::Enter] {
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
            modifiers: egui::Modifiers {
                ctrl: true,
                command: true,
                ..egui::Modifiers::NONE
            },
            ..Default::default()
        };
        raw.events.push(egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: raw.modifiers,
        });
        ctx.begin_pass(raw);
        app.render_frame(&ctx);
        let _ = ctx.end_pass();
    }
    assert_eq!(
        app.doc.blocks[0].as_paragraph().unwrap().plain_text(),
        "Güncel metin",
        "Tablo hücresi odaklıyken Ctrl+Z gövde paragrafını geri almamalı!"
    );
    assert_eq!(
        app.active_paragraph_style().bold,
        bold_before,
        "Tablo hücresi odaklıyken Ctrl+B gövde paragrafını kalınlaştırmamalı!"
    );
    assert_eq!(
        app.doc.blocks.len(),
        blocks_before,
        "Tablo hücresi odaklıyken Ctrl+Enter sayfa sonu eklememeli!"
    );

    // 3. Hızlı parça ekleme sonrası imleç ve odak aktif paragrafa senkronlanmalı
    app.active_block = 0;
    app.active_cursor_char = app.doc.blocks[0].as_paragraph().unwrap().plain_text().chars().count();
    app.insert_snippet_content(" [EKLENDI]", "Test");
    let expected_len = app.doc.blocks[0].as_paragraph().unwrap().plain_text().chars().count();
    assert_eq!(app.active_cursor_char, expected_len);
    assert_eq!(app.focus_block, Some(0));

    // 4. Çoklu sekme kirli durum + pencere kapanış onayı `pending_tab_close` temizliği
    let mut clean_app = AnvilWriteApp::new(&ctx, None);
    clean_app.is_dirty = true; // Boş adsız belge gerçekte kirli değil!
    assert!(!clean_app.active_tab_is_dirty());
    clean_app.open_new_tab();
    assert!(
        !clean_app.tabs[0].is_dirty,
        "park_active_into boş adsız sekmeyi kirli olarak saklamamalı!"
    );
    let _ = Block::PageBreak;
}

#[test]
fn test_round6_updater_allowlist_pe_validation_and_unsaved_guard() {
    use crate::updater::{
        is_allowed_download_url, is_allowed_final_host, validate_pe_installer, UpdateEvent,
        MIN_INSTALLER_BYTES,
    };

    // 1. İndirme URL ve yönlendirme sonrası alan adı izin listesi
    assert!(is_allowed_download_url(
        "https://github.com/mertdmrc8/AnvilWrite/releases/download/v3.10.2/AnvilWrite-Setup-v3.10.2.exe"
    ));
    assert!(!is_allowed_download_url(
        "https://evil.example.com/AnvilWrite-Setup.exe"
    ));
    assert!(!is_allowed_download_url(
        "http://github.com/mertdmrc8/AnvilWrite/releases/download/v3.10.2/a.exe"
    ));
    assert!(is_allowed_final_host("https://github.com/mertdmrc8/AnvilWrite"));
    assert!(is_allowed_final_host(
        "https://objects.githubusercontent.com/github-production-release-asset/123"
    ));
    assert!(is_allowed_final_host(
        "https://release-assets.githubusercontent.com/abc"
    ));
    assert!(!is_allowed_final_host("https://evilgithub.com/file.exe"));
    assert!(!is_allowed_final_host(
        "https://githubusercontent.com.evil.com/file.exe"
    ));
    assert!(!is_allowed_final_host("http://objects.githubusercontent.com/file.exe"));

    // 2. PE 'MZ' başlığı ve minimum 64 KiB boyut doğrulaması
    let dir = tempfile::tempdir().unwrap();
    let small_p = dir.path().join("small.exe");
    std::fs::write(&small_p, b"MZtiny").unwrap();
    assert!(validate_pe_installer(&small_p).is_err());

    let bad_magic_p = dir.path().join("html_error.exe");
    std::fs::write(&bad_magic_p, vec![b'<'; MIN_INSTALLER_BYTES as usize + 128]).unwrap();
    assert!(validate_pe_installer(&bad_magic_p).is_err());

    let valid_pe_p = dir.path().join("valid.exe");
    let mut pe_bytes = vec![0u8; MIN_INSTALLER_BYTES as usize + 128];
    pe_bytes[0] = b'M';
    pe_bytes[1] = b'Z';
    std::fs::write(&valid_pe_p, &pe_bytes).unwrap();
    assert!(validate_pe_installer(&valid_pe_p).is_ok());

    // 3. Kaydedilmemiş sekme varken güncelleme olayı uygulamayı zorla kapatmamalı!
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    app.doc.blocks[0]
        .as_paragraph_mut()
        .unwrap()
        .sync_plain_text_smart("Kaydedilmemis kritik taslak".to_string());
    app.is_dirty = true;
    assert!(app.has_unsaved_changes());
    app.update_tx.send(UpdateEvent::InstallerLaunched).unwrap();
    run_frame_at(&mut app, &ctx, Vec2::new(1024.0, 640.0));
    assert!(
        !app.allow_close,
        "Kaydedilmemiş değişiklik varken güncelleyici uygulamayı zorla kapatmamalı!"
    );
    assert!(app.update_dialog_open);
}

#[test]
fn test_round6_password_modal_clears_on_escape_and_code_style_exists() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    app.show_password_save_modal = true;
    app.password_draft = "Gizli123!".to_string();
    app.password_confirm = "Gizli123!".to_string();
    app.password_error = Some("hata".to_string());

    // Escape tuşu parola tamponlarını temizleyip modalı kapatmalı
    let mut raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1024.0, 640.0))),
        ..Default::default()
    };
    raw.events.push(egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    ctx.begin_pass(raw);
    app.render_frame(&ctx);
    let _ = ctx.end_pass();

    assert!(!app.show_password_save_modal);
    assert!(app.password_draft.is_empty());
    assert!(app.password_confirm.is_empty());
    assert!(app.password_error.is_none());

    // Kod Bloğu paragrafında AutoFormat tetiklenmemeli (test: Code stili korunur)
    app.doc.blocks.clear();
    app.doc.push_paragraph("a -> b -- c", ParagraphStyle::Code);
    assert_eq!(app.doc.blocks[0].as_paragraph().unwrap().style, ParagraphStyle::Code);
    assert_eq!(app.doc.blocks[0].as_paragraph().unwrap().plain_text(), "a -> b -- c");
}

#[test]
fn test_round7_table_sort_vertical_merges_and_remove_block_cleanup() {
    let mut doc = anvilwrite_core::Document::new_blank("R7 Core", "Calibri", 11.0);
    doc.blocks.clear();
    let mut tbl = anvilwrite_core::TableBlock::new(doc.alloc_id(), 4, 2);
    tbl.rows[0][0].text = "Ad".into();
    tbl.rows[0][1].text = "Puan".into();
    tbl.rows[1][0].text = "Zeynep".into();
    tbl.rows[1][1].text = "30".into();
    tbl.rows[2][0].text = "Ahmet".into();
    tbl.rows[2][1].text = "10".into();
    tbl.rows[3][0].text = "Mehmet".into();
    tbl.rows[3][1].text = "20".into();
    assert!(tbl.merge_down(1, 0));
    tbl.sort_by_column_opts(1, true, true);
    for row in &tbl.rows {
        for cell in row {
            assert!(!cell.merged_hidden, "Sıralama sonrası sahipsiz merged_hidden kalmamalı!");
            assert_eq!(cell.row_span, 1, "Sıralama öncesi dikey birleştirmeler çözülmüş olmalı!");
        }
    }
    assert_eq!(tbl.rows[1][1].text, "10");
    assert_eq!(tbl.rows[3][1].text, "30");

    // Document::remove_block dipnot/sonnot/yorum temizliği + bookmark/tracked_change indeks kaydırma
    let mut doc2 = anvilwrite_core::Document::new_blank("R7 Remove", "Calibri", 11.0);
    doc2.blocks.clear();
    doc2.push_paragraph("P0", ParagraphStyle::Normal);
    doc2.push_paragraph("P1 Silinecek", ParagraphStyle::Normal);
    doc2.push_paragraph("P2 Kalacak", ParagraphStyle::Normal);
    let pid1 = doc2.blocks[1].as_paragraph().unwrap().id;
    let pid2 = doc2.blocks[2].as_paragraph().unwrap().id;
    doc2.add_footnote(pid1, "FN1".into());
    doc2.add_footnote(pid2, "FN2".into());
    doc2.add_endnote(1, "EN1".into());
    doc2.add_endnote(2, "EN2".into());
    doc2.add_comment(pid1, "Yazar".into(), "2026".into(), "C1".into());
    doc2.add_comment(pid2, "Yazar".into(), "2026".into(), "C2".into());
    doc2.add_bookmark("BM1".into(), 1);
    doc2.add_bookmark("BM2".into(), 2);
    doc2.track_changes_enabled = true;
    doc2.record_tracked_change(1, "Yazar".into(), anvilwrite_core::ChangeKind::Edit, "a".into(), "b".into());
    doc2.record_tracked_change(2, "Yazar".into(), anvilwrite_core::ChangeKind::Edit, "c".into(), "d".into());

    doc2.remove_block(1);
    assert_eq!(doc2.footnotes.len(), 1);
    assert_eq!(doc2.footnotes[0].paragraph_id, pid2);
    assert_eq!(doc2.endnotes.len(), 1);
    assert_eq!(doc2.endnotes[0].paragraph_id, pid2);
    assert_eq!(doc2.comments.len(), 1);
    assert_eq!(doc2.comments[0].paragraph_id, pid2);
    assert_eq!(doc2.bookmarks.len(), 1);
    assert_eq!(doc2.bookmarks[0].name, "BM2");
    assert_eq!(doc2.bookmarks[0].block_index, 1, "BM2 indeksi 2 -> 1 kaymalı!");
    assert_eq!(doc2.tracked_changes.len(), 1);
    assert_eq!(doc2.tracked_changes[0].block_index, 1, "TrackedChange indeksi 2 -> 1 kaymalı!");
}

#[test]
fn test_round7_drop_cap_turkish_and_shape_narrow_column_no_panic() {
    use anvilwrite_core::Block;
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    app.doc.blocks.clear();
    app.doc.push_paragraph("istanbul boğazı eşsizdir.", ParagraphStyle::Normal);
    app.doc.blocks[0].as_paragraph_mut().unwrap().drop_cap = true;

    // Dar A5 + 3 sütun + %50 zoom'da tüm ShapeKind türleri paniklemeden çizilmeli!
    app.doc.page_setup.size = anvilwrite_core::PageSize::A5;
    app.doc.page_setup.columns = 3;
    app.zoom = 0.5;
    for &kind in anvilwrite_core::ShapeKind::ALL {
        let id = app.doc.alloc_id();
        app.doc.blocks.push(Block::Shape(anvilwrite_core::ShapeBlock::sample(id, kind)));
    }
    app.active_block = 1;
    run_frame_at(&mut app, &ctx, Vec2::new(920.0, 560.0));
}

#[test]
fn test_round7_undo_readonly_selection_cut_findbar_and_filtered_notes() {
    use anvilwrite_core::Block;
    let dir = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // 1. Non-modal Find Bar bloklayıcı modal sayılmamalı
    app.show_find_replace = true;
    assert!(!app.any_blocking_modal_open(), "Bul çubuğu blocking modal olmamalı!");
    assert!(app.any_modal_open());
    app.show_find_replace = false;

    // 2. Selection-aware cut_active_paragraph
    app.doc.blocks.clear();
    app.doc.push_paragraph("Merhaba Dünya!", ParagraphStyle::Normal);
    app.active_block = 0;
    app.active_selection = Some((8, 13)); // "Dünya"
    app.cut_active_paragraph();
    assert_eq!(app.doc.blocks.len(), 1);
    assert_eq!(app.doc.blocks[0].as_paragraph().unwrap().plain_text(), "Merhaba !");
    assert_eq!(app.active_cursor_char, 8);
    app.undo();
    assert_eq!(app.doc.blocks[0].as_paragraph().unwrap().plain_text(), "Merhaba Dünya!");

    // 3. Read-only koruma
    app.doc.read_only = true;
    app.insert_symbol("€");
    app.insert_snippet_content("Parça", "Test");
    app.insert_current_date_time();
    app.cut_active_paragraph();
    assert_eq!(app.doc.blocks[0].as_paragraph().unwrap().plain_text(), "Merhaba Dünya!");
    app.doc.read_only = false;

    // 4. apply_typography_cleanup sonrası Undo saved_rev'i korumalı (is_dirty == false!)
    app.doc.blocks.clear();
    app.doc.push_paragraph("İki  boşluk var.", ParagraphStyle::Normal);
    app.history.clear();
    app.is_dirty = false;
    assert!(app.apply_typography_cleanup() > 0);
    assert!(app.is_dirty);
    app.undo();
    assert!(!app.is_dirty, "snapshot_before_edit sonrası mark_modified kaldırıldığı için Undo temiz duruma dönmeli!");

    // 5. Filtreli baskıda orijinal dipnot numarası ([2]) korunmalı ve sayfa dışı sonnotlar elenmeli!
    app.doc.blocks.clear();
    app.doc.push_paragraph("Sayfa bir [1]", ParagraphStyle::Normal);
    let pid_p1 = app.doc.blocks[0].as_paragraph().unwrap().id;
    app.doc.add_footnote(pid_p1, "Birinci dipnot".into());
    app.doc.add_endnote(0, "Birinci sonnot".into());
    app.doc.blocks.push(Block::PageBreak);
    app.doc.push_paragraph("Sayfa iki [2]", ParagraphStyle::Normal);
    let pid_p2 = app.doc.blocks[2].as_paragraph().unwrap().id;
    app.doc.add_footnote(pid_p2, "İkinci dipnot".into());
    app.print_range_mode = 2;
    app.print_page_range = "2".into();
    let pdf_p2 = dir.path().join("filtered_fn2.pdf");
    app.export_pdf_to_path(pdf_p2.clone(), true).unwrap();
    let pdf_s = String::from_utf8_lossy(&std::fs::read(&pdf_p2).unwrap()).into_owned();
    assert!(pdf_s.contains("[2]"), "Sayfa 2 baskısında orijinal [2] dipnot numarası korunmalı!");
    assert!(!pdf_s.contains("Birinci sonnot"), "Sayfa 1 sonnotu Sayfa 2 baskısına sızmamalı!");
}

#[test]
fn test_v311_obsidian_alabaster_bento_studio_and_geometric_fold_icon() {
    use crate::theme::WordPalette;

    assert_eq!(crate::updater::CURRENT_VERSION, "3.12.4");

    // 1. Obsidian Bento (Dark) exact palette tokens
    let dark = WordPalette::for_mode(ThemeMode::Dark);
    assert_eq!(dark.canvas_bg, egui::Color32::from_rgb(14, 17, 23));
    assert_eq!(dark.title_bg, egui::Color32::from_rgb(18, 22, 32));
    assert_eq!(dark.status_bg, egui::Color32::from_rgb(18, 22, 32));
    assert_eq!(dark.ribbon_card_bg, egui::Color32::from_rgb(21, 26, 37));
    assert_eq!(dark.nav_bg, egui::Color32::from_rgb(21, 26, 37));
    assert_eq!(dark.input_bg, egui::Color32::from_rgb(26, 32, 46));
    assert_eq!(dark.btn_hover_bg, egui::Color32::from_rgb(34, 41, 58));
    assert_eq!(dark.ribbon_border, egui::Color32::from_rgb(38, 48, 68));
    assert_eq!(dark.text_primary, egui::Color32::from_rgb(241, 245, 249));
    assert_eq!(dark.text_muted, egui::Color32::from_rgb(139, 149, 167));
    assert_eq!(dark.icon_stroke, egui::Color32::from_rgb(154, 164, 184));
    assert_eq!(dark.word_blue, egui::Color32::from_rgb(59, 130, 246));

    // 2. Alabaster Bento (Light) exact palette tokens
    let light = WordPalette::for_mode(ThemeMode::Light);
    assert_eq!(light.canvas_bg, egui::Color32::from_rgb(237, 241, 247));
    assert_eq!(light.title_bg, egui::Color32::from_rgb(248, 250, 252));
    assert_eq!(light.status_bg, egui::Color32::from_rgb(248, 250, 252));
    assert_eq!(light.ribbon_card_bg, egui::Color32::WHITE);
    assert_eq!(light.nav_bg, egui::Color32::WHITE);
    assert_eq!(light.input_bg, egui::Color32::from_rgb(244, 247, 251));
    assert_eq!(light.btn_hover_bg, egui::Color32::from_rgb(233, 239, 247));
    assert_eq!(light.ribbon_border, egui::Color32::from_rgb(216, 224, 236));
    assert_eq!(light.text_primary, egui::Color32::from_rgb(15, 23, 42));
    assert_eq!(light.text_muted, egui::Color32::from_rgb(71, 85, 105));
    assert_eq!(light.icon_stroke, egui::Color32::from_rgb(71, 85, 105));
    assert_eq!(light.word_blue, egui::Color32::from_rgb(37, 99, 235));
    assert!(ThemeMode::Light.has_light_title_bar());

    // 3. Geometric Fold Anvil app icon loads cleanly as GPU texture + Outline/Review/Balloons render cleanly
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    assert!(
        app.app_icon_texture.is_some(),
        "assets/anvilwrite_icon.png must load into app_icon_texture"
    );
    app.doc.push_paragraph("Bölüm 1: Bento Arayüz", ParagraphStyle::Heading1);
    app.doc.push_paragraph("İnceleme paragrafı.", ParagraphStyle::Normal);
    let pid = app.doc.blocks[1].as_paragraph().unwrap().id;
    app.doc.add_comment(pid, "Denetçi".into(), "25.12.2026".into(), "Kenar yorumu testi".into());
    app.settings.show_navigation_pane = true;
    app.show_review_panel = true;

    for tm in [ThemeMode::Dark, ThemeMode::Light] {
        app.settings.theme = tm;
        for vp in [Vec2::new(920.0, 560.0), Vec2::new(1440.0, 860.0)] {
            run_frame_at(&mut app, &ctx, vp);
            assert!(app.telemetry.top_bar_left_end_x <= app.telemetry.top_bar_right_start_x + 1.0);
            assert!(app.telemetry.status_left_end_x <= app.telemetry.status_right_start_x + 1.0);
        }
    }
}

#[test]
fn test_round8_readonly_guards_ctrl_n_tab_safety_turkish_sort_wcag_contrast_and_high_zoom_paper() {
    fn rel_lum(c: egui::Color32) -> f64 {
        let lin = |u: u8| {
            let s = u as f64 / 255.0;
            if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    }
    fn contrast(a: egui::Color32, b: egui::Color32) -> f64 {
        let (l1, l2) = (rel_lum(a), rel_lum(b));
        (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05)
    }

    // 1. WCAG AA kontrast: tüm temalarda dolgun safir düğme (`solid_accent_bg`) beyaz metinle >= 4.5:1 olmalı!
    for &mode in crate::theme::ThemeMode::ALL {
        let pal = crate::theme::WordPalette::for_mode(mode);
        let cr = contrast(pal.solid_accent_bg(), egui::Color32::WHITE);
        assert!(
            cr >= 4.5,
            "{:?} temasında solid_accent_bg WCAG AA (4.5:1) altında: {:.2}",
            mode,
            cr
        );
    }

    // 2. Salt Okunur (read_only) koruması hizalama/liste/stil/büyük-küçük harf/sütun sonunu engellemeli!
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    app.doc.blocks[0]
        .as_paragraph_mut()
        .unwrap()
        .set_plain_text_preserving_style("merhaba istanbul".into());
    app.doc.read_only = true;
    app.set_active_alignment(anvilwrite_core::Alignment::Right);
    app.toggle_active_list(anvilwrite_core::ListKind::Bullet);
    app.apply_paragraph_named_style(anvilwrite_core::ParagraphStyle::Heading1);
    app.transform_active_case(anvilwrite_core::CaseTransform::Uppercase);
    assert!(!app.toggle_active_column_break());
    assert!(!app.guard_editable());
    let p0 = app.doc.blocks[0].as_paragraph().unwrap();
    assert_eq!(p0.alignment, anvilwrite_core::Alignment::Left);
    assert_eq!(p0.list_kind, anvilwrite_core::ListKind::None);
    assert_eq!(p0.style, anvilwrite_core::ParagraphStyle::Normal);
    assert_eq!(p0.plain_text(), "merhaba istanbul");
    assert!(!p0.column_break_before);
    app.doc.read_only = false;

    // 3. Ctrl+N kaydedilmemiş aktif belgeyi silmek yerine yeni sekme açmalı!
    app.snapshot_before_edit();
    app.doc.blocks[0]
        .as_paragraph_mut()
        .unwrap()
        .set_plain_text_preserving_style("Kaydedilmemiş taslak".into());
    assert!(app.active_tab_is_dirty());
    let mut raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::Vec2::new(1280.0, 800.0),
        )),
        modifiers: egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        },
        events: vec![egui::Event::Key {
            key: egui::Key::N,
            physical_key: Some(egui::Key::N),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                ctrl: true,
                command: true,
                ..Default::default()
            },
        }],
        ..Default::default()
    };
    let _ = ctx.run(raw.take(), |c| app.render_frame(c));
    assert_eq!(app.tabs.len(), 2, "Ctrl+N kirli belgeyi ezmeden yeni sekme açmalı!");
    app.switch_doc_tab(0);
    assert_eq!(
        app.doc.blocks[0].as_paragraph().unwrap().plain_text(),
        "Kaydedilmemiş taslak"
    );

    // 4. Türkçe paragraf sıralaması: Ç < D, I < İ, Ş < T
    app.doc.blocks.clear();
    for w in ["Tarla", "Şehir", "İzmir", "Işık", "Derya", "Çiçek"] {
        app.doc.push_paragraph(w, anvilwrite_core::ParagraphStyle::Normal);
    }
    app.active_block = 0;
    app.sort_paragraphs(true);
    let sorted: Vec<String> = app
        .doc
        .blocks
        .iter()
        .map(|b| b.as_paragraph().unwrap().plain_text())
        .collect();
    assert_eq!(sorted, vec!["Çiçek", "Derya", "Işık", "İzmir", "Şehir", "Tarla"]);

    // 5. Geçersiz özel sayfa aralığı ile PDF dışa aktarım boş PDF üretmek yerine hata döndürmeli!
    let dir = tempfile::tempdir().unwrap();
    app.print_range_mode = 2;
    app.print_page_range = "99".to_string();
    assert!(
        app.export_pdf_to_path(dir.path().join("invalid_range.pdf"), true)
            .is_err(),
        "Geçersiz sayfa aralığında PDF dışa aktarım hata döndürmeli!"
    );

    // 6. Yüksek yakınlaştırma (%250) + Geniş kenar boşlukları (50.8mm) + >50% pasta grafiği + Drop Cap yazım denetimi paniksiz çizilmeli!
    app.zoom = 2.5;
    app.doc.page_setup.margins = anvilwrite_core::PageMargins::wide();
    let dc_idx = app.doc.push_paragraph("istanbul herkez yalnıs yazdi", anvilwrite_core::ParagraphStyle::Normal);
    app.doc.blocks[dc_idx].as_paragraph_mut().unwrap().drop_cap = true;
    let ch_idx = app.doc.insert_chart_after(dc_idx, anvilwrite_core::ChartKind::Pie);
    if let Some(ch) = app.doc.blocks[ch_idx].as_chart_mut() {
        ch.categories = vec!["Büyük Dilim".into(), "Küçük Dilim".into()];
        ch.values = vec![80.0, 20.0];
    }
    app.active_block = 0;
    app.live_spellcheck = true;
    run_frame_at(&mut app, &ctx, egui::Vec2::new(1280.0, 800.0));
    assert!(app.telemetry.page_blocks_rect.is_some());
}

#[test]
fn test_v312_all_5_features_ui_multisel_rich_paste_table_drag_split_edit_and_f9_banner() {
    assert_eq!(crate::updater::CURRENT_VERSION, "3.12.4");
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // 1. Çoklu paragraf sürekli seçimi + biçimlendirme + UTF-8 Türkçe kesme/silme + Geri Al
    app.doc.blocks.clear();
    app.doc.push_paragraph("Birinci İstanbul paragrafı", ParagraphStyle::Normal);
    app.doc.push_paragraph("İkinci Şanlıurfa paragrafı", ParagraphStyle::Normal);
    app.doc.push_paragraph("Üçüncü Çağlayan paragrafı", ParagraphStyle::Normal);
    app.active_block = 0;
    app.active_cursor_char = 0;
    assert!(app.extend_multi_selection_vertical(1));
    assert!(app.extend_multi_selection_vertical(1));
    let norm = app.normalized_multi_selection().expect("Çoklu seçim oluşmalı");
    assert_eq!(norm.0.0, 0);
    assert_eq!(norm.1.0, 2);

    // Çoklu seçim üzerinden toplu Kalın + Ortala uygula
    app.mutate_active_paragraph_style(|st| st.bold = true);
    app.set_active_alignment(Alignment::Center);
    for bi in 0..=2 {
        let p = app.doc.blocks[bi].as_paragraph().unwrap();
        assert!(p.runs.iter().all(|r| r.style.bold));
        assert_eq!(p.alignment, Alignment::Center);
    }

    // Seçili 2..3. paragrafları kısmen sil ve Geri Al ile eksiksiz geri getir
    app.multi_para_selection = Some(((0, 8), (2, 7)));
    assert!(app.delete_multi_selection());
    assert_eq!(app.doc.blocks.len(), 1);
    assert_eq!(
        app.doc.blocks[0].as_paragraph().unwrap().plain_text(),
        "Birinci Çağlayan paragrafı"
    );
    app.undo();
    assert_eq!(app.doc.blocks.len(), 3);

    // 2. Zengin HTML & RTF yapıştırma (kalın, italik, başlık, köprü) + read_only koruması
    app.doc.read_only = true;
    assert!(!app.paste_rich_html("<h2>Engelli</h2>"));
    app.doc.read_only = false;
    assert!(app.paste_rich_html(
        "<h2>Zengin Başlık</h2><p><strong>Kalın</strong> ve <em>İtalik</em> <a href=\"https://anvilwrite.dev\">Link</a></p>"
    ));
    assert!(app
        .doc
        .blocks
        .iter()
        .any(|b| b.as_paragraph().map(|p| p.style == ParagraphStyle::Heading2 && p.plain_text() == "Zengin Başlık").unwrap_or(false)));
    assert!(app.doc.blocks.iter().any(|b| {
        b.as_paragraph()
            .map(|p| p.runs.iter().any(|r| r.style.hyperlink.as_deref() == Some("https://anvilwrite.dev")))
            .unwrap_or(false)
    }));
    assert!(app.paste_rich_rtf(br"{\rtf1\ansi {\b RTF Kalin}}"));
    assert!(app.doc.to_plain_text().contains("RTF Kalin"));

    // 3. Canlı tablo sütun genişliği ayarlama + w:tblHeader + sayfa altı dipnot + Bölünmüş Görünüm canlı düzenleme + F9 Akıllı Şerit
    let p_fn1 = app.doc.push_paragraph("Sayfa 1 dipnotlu paragraf.", ParagraphStyle::Normal);
    let p_fn1_id = app.doc.blocks[p_fn1].as_paragraph().unwrap().id;
    app.doc.add_footnote(p_fn1_id, "Birinci sayfa dipnotu".into());
    app.doc.insert_page_break_after(p_fn1);
    let p_fn2 = app.doc.push_paragraph("Sayfa 2 dipnotlu paragraf.", ParagraphStyle::Normal);
    let p_fn2_id = app.doc.blocks[p_fn2].as_paragraph().unwrap().id;
    app.doc.add_footnote(p_fn2_id, "İkinci sayfa dipnotu".into());
    let tbl_i = app.doc.insert_table_after(p_fn2, 16, 3);
    assert!(app.doc.blocks[tbl_i].as_table_mut().unwrap().adjust_col_divider(0, 0.18));

    // TOC oluşturup sonra yeni başlık ekleyerek eskimiş alan şeridini tetikle ve F9 ile güncelle!
    assert!(app.doc.insert_or_update_toc() >= 1);
    app.doc.push_paragraph("Yeni Sonuç Bölümü", ParagraphStyle::Heading1);
    assert!(app.doc.detect_stale_fields().stale_toc, "Yeni başlık sonrası TOC eskimeli!");

    app.split_view = true;
    app.show_print_modal = false;
    for tm in [ThemeMode::Dark, ThemeMode::Light] {
        app.settings.theme = tm;
        for vp in [Vec2::new(920.0, 560.0), Vec2::new(1360.0, 820.0)] {
            run_frame_at(&mut app, &ctx, vp);
            assert!(app.telemetry.top_bar_left_end_x <= app.telemetry.top_bar_right_start_x + 1.0);
            assert!(app.telemetry.status_left_end_x <= app.telemetry.status_right_start_x + 1.0);
        }
    }

    // F9 kısayolu eskimiş alanları güncellemeli (read_only iken engellenmeli!)
    app.doc.read_only = true;
    assert_eq!(app.update_all_fields_action(), 0);
    assert!(app.doc.detect_stale_fields().stale_toc);
    app.doc.read_only = false;
    let mut raw_f9 = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        events: vec![egui::Event::Key {
            key: egui::Key::F9,
            physical_key: Some(egui::Key::F9),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };
    let _ = ctx.run(raw_f9.take(), |c| app.render_frame(c));
    assert!(!app.doc.detect_stale_fields().any(), "F9 tüm eskimiş alanları güncellemiş olmalı!");

    // Yazdır önizlemesinde özel sütun genişlikleri + sayfa altı dipnotlar paniksiz çizilmeli!
    app.open_print_modal();
    run_frame_at(&mut app, &ctx, Vec2::new(1280.0, 800.0));
}

#[test]
fn test_v3121_round9_stability_delete_all_paras_20col_table_split_sync_and_undo() {
    assert_eq!(crate::updater::CURRENT_VERSION, "3.12.4");
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // 1. Tüm paragrafları seçip silme: belge asla 0 bloğa düşmemeli, dipnotlar temizlenmeli, Ctrl+Z eksiksiz geri almalı!
    app.doc.blocks.clear();
    let b0 = app.doc.push_paragraph("İlk paragraf Şğİı", ParagraphStyle::Heading1);
    let b0_id = app.doc.blocks[b0].as_paragraph().unwrap().id;
    app.doc.add_footnote(b0_id, "Silinecek dipnot".into());
    app.doc.push_paragraph("İkinci paragraf ÇçÖö", ParagraphStyle::Normal);
    app.doc.push_paragraph("Son paragraf Üü", ParagraphStyle::Normal);
    app.split_view = true;
    app.split_active_block = 2;
    assert!(app.select_all_document_paragraphs());
    assert!(app.delete_multi_selection());
    assert_eq!(app.doc.blocks.len(), 1, "Tüm paragraflar silinse de en az 1 boş paragraf kalmalı!");
    assert!(app.doc.footnotes.is_empty());
    assert!(app.split_active_block < app.doc.blocks.len());
    app.undo();
    assert_eq!(app.doc.blocks.len(), 3);
    assert!(app.multi_para_selection.is_none());

    // 2. 1 sütunlu ve 20 sütunlu tablolar + Bölünmüş Görünüm Açık/Koyu temada sıfır panik & sıfır çakışma!
    let t1 = app.doc.insert_table_after(0, 2, 1);
    assert!(!app.doc.blocks[t1].as_table_mut().unwrap().adjust_col_divider(0, 0.2));
    let t20 = app.doc.insert_table_after(1, 3, 20);
    assert!(app.doc.blocks[t20].as_table_mut().unwrap().adjust_col_divider(0, 0.05));
    let w20 = app.doc.blocks[t20].as_table().unwrap().normalized_col_widths();
    assert_eq!(w20.len(), 20);
    assert!(w20.iter().all(|w| w.is_finite() && *w > 0.0));
    assert!((w20.iter().sum::<f32>() - 1.0).abs() < 1e-4);

    for tm in [ThemeMode::Dark, ThemeMode::Light] {
        app.settings.theme = tm;
        run_frame_at(&mut app, &ctx, Vec2::new(1040.0, 680.0));
        assert!(app.telemetry.top_bar_left_end_x <= app.telemetry.top_bar_right_start_x + 1.0);
        assert!(app.telemetry.status_left_end_x <= app.telemetry.status_right_start_x + 1.0);
    }

    // 3. Boş belgede F9 eskimiş alan tespiti paniksiz `false` dönmeli!
    app.new_document();
    assert!(!app.doc.detect_stale_fields().any());
}

#[test]
fn test_v3122_round10_keyboard_nav_autorecover_corrupt_cleanup_and_find_replace_ui() {
    assert_eq!(crate::updater::CURRENT_VERSION, "3.12.4");
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // 1. Ctrl+Home / Ctrl+End / Ctrl+Shift+End / PageDown / PageUp belge gezinmesi
    app.doc.blocks.clear();
    let p1_idx = app.doc.push_paragraph("Sayfa 1 Başlangıcı", ParagraphStyle::Heading1);
    app.doc.blocks.push(anvilwrite_core::Block::PageBreak);
    let p2_idx = app.doc.push_paragraph("Sayfa 2 Orta", ParagraphStyle::Normal);
    app.doc.blocks.push(anvilwrite_core::Block::PageBreak);
    let p3_idx = app.doc.push_paragraph("Sayfa 3 Bitişi", ParagraphStyle::Normal);
    app.active_block = p1_idx;

    app.navigate_page_step(1);
    assert_eq!(app.active_block, p2_idx, "PageDown 2. sayfaya atlamalı!");
    app.navigate_page_step(1);
    assert_eq!(app.active_block, p3_idx, "PageDown 3. sayfaya atlamalı!");
    app.navigate_page_step(-1);
    assert_eq!(app.active_block, p2_idx, "PageUp 2. sayfaya geri dönmeli!");
    app.navigate_document_home(false);
    assert_eq!(app.active_block, p1_idx);
    assert_eq!(app.active_cursor_char, 0);
    app.navigate_document_end(true);
    assert_eq!(app.active_block, p3_idx);
    let ms = app.normalized_multi_selection().expect("Ctrl+Shift+End belge sonuna kadar seçmeli!");
    assert_eq!(ms.0.0, p1_idx);
    assert_eq!(ms.1.0, p3_idx);

    // 2. Ctrl+W kirli sekme koruma onayı
    app.snapshot_before_edit();
    app.doc.blocks[0]
        .as_paragraph_mut()
        .unwrap()
        .set_plain_text_preserving_style("Kaydedilmemiş R10 içeriği".into());
    assert!(app.active_tab_is_dirty());
    let mut raw_w = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        modifiers: egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        },
        events: vec![egui::Event::Key {
            key: egui::Key::W,
            physical_key: Some(egui::Key::W),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                ctrl: true,
                command: true,
                ..Default::default()
            },
        }],
        ..Default::default()
    };
    let _ = ctx.run(raw_w.take(), |c| app.render_frame(c));
    assert_eq!(
        app.pending_tab_close,
        Some(0),
        "Ctrl+W kirli sekmeyi sessizce kapatmak yerine onay modalı açmalı!"
    );
    app.pending_tab_close = None;

    // 3. AutoRecover: geçerli anlık görüntü kurtarma + bozuk/0-bayt dosya otomatik temizliği!
    let dir = tempfile::tempdir().unwrap();
    let ok_rec = dir.path().join("ok_autorecover.json");
    let json = serde_json::to_string(&app.doc).unwrap();
    std::fs::write(&ok_rec, json).unwrap();
    let loaded = crate::app::load_autorecover_snapshot_from(&ok_rec).expect("Geçerli kurtarma yüklenmeli");
    assert_eq!(loaded.blocks.len(), app.doc.blocks.len());

    let corrupt_rec = dir.path().join("corrupt_autorecover.json");
    std::fs::write(&corrupt_rec, "{bozuk json!!!").unwrap();
    assert!(crate::app::load_autorecover_snapshot_from(&corrupt_rec).is_none());
    assert!(!corrupt_rec.exists(), "Bozuk autorecover dosyası otomatik temizlenmeli!");

    let empty_rec = dir.path().join("empty_autorecover.json");
    std::fs::write(&empty_rec, "").unwrap();
    assert!(crate::app::load_autorecover_snapshot_from(&empty_rec).is_none());
    assert!(!empty_rec.exists(), "0-bayt autorecover dosyası otomatik temizlenmeli!");

    // 4. Bul & Değiştir modalı Açık/Koyu temada ve Salt Okunur modda güvenli çizilmeli
    app.show_find_replace = true;
    app.find_replace_mode = true;
    app.find_query = "sayfa".into();
    app.replace_query = "bölüm".into();
    app.refresh_search();
    app.doc.read_only = true;
    for tm in [ThemeMode::Dark, ThemeMode::Light] {
        app.settings.theme = tm;
        run_frame_at(&mut app, &ctx, Vec2::new(1120.0, 720.0));
    }
    app.doc.read_only = false;
}

#[test]
fn test_round11_p0_typing_coalesce_and_p1_paste_selection_updater_settings_ui() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    run_frame_at(&mut app, &ctx, Vec2::new(1280.0, 800.0));

    // 1. P0-2: Sözcük bazlı yazım Undo birleştirme (aynı sözcük tek adım, boşluk sonrası yeni adım)
    let u0 = app.history.undo_len();
    app.snapshot_before_typing_edit(0, "", "m");
    app.doc.blocks[0].as_paragraph_mut().unwrap().sync_plain_text_smart("m".into());
    app.snapshot_before_typing_edit(0, "m", "me");
    app.doc.blocks[0].as_paragraph_mut().unwrap().sync_plain_text_smart("me".into());
    app.snapshot_before_typing_edit(0, "me", "mer");
    app.doc.blocks[0].as_paragraph_mut().unwrap().sync_plain_text_smart("mer".into());
    assert_eq!(app.history.undo_len(), u0 + 1, "Aynı sözcükteki ardışık tuşlar tek Undo adımında birleşmeli!");
    app.snapshot_before_typing_edit(0, "mer", "mer ");
    app.doc.blocks[0].as_paragraph_mut().unwrap().sync_plain_text_smart("mer ".into());
    app.snapshot_before_typing_edit(0, "mer ", "mer d");
    app.doc.blocks[0].as_paragraph_mut().unwrap().sync_plain_text_smart("mer d".into());
    assert_eq!(app.history.undo_len(), u0 + 2, "Boşluk sonrası yeni sözcük yeni Undo adımı açmalı!");

    // 2. P1: paste_text_into_active çoklu paragraf seçimini temizlemeli ve inline run stilini korumalı
    app.new_document();
    app.doc.blocks.clear();
    let p0 = app.doc.push_paragraph("", ParagraphStyle::Normal);
    if let Some(pm) = app.doc.blocks[p0].as_paragraph_mut() {
        let mut bold_st = anvilwrite_core::TextStyle::default();
        bold_st.bold = true;
        pm.runs = vec![
            anvilwrite_core::TextRun::new("Kalın ", bold_st),
            anvilwrite_core::TextRun::new("Normal", anvilwrite_core::TextStyle::default()),
        ];
    }
    let _p1 = app.doc.push_paragraph("İkinci paragraf", ParagraphStyle::Normal);
    app.active_block = 0;
    app.active_cursor_char = 6;
    app.paste_text_into_active("EK ");
    let p0_runs = &app.doc.blocks[0].as_paragraph().unwrap().runs;
    assert!(p0_runs[0].style.bold, "paste_text_into_active inline kalın run stilini korumalı!");

    // Çoklu paragraf seçimi üzerine düz metin yapıştırma -> seçili aralık silinmeli!
    app.multi_para_selection = Some(((0, 0), (1, 15)));
    app.paste_text_into_active("TekYerine");
    assert_eq!(app.doc.blocks.len(), 1);
    assert_eq!(app.doc.blocks[0].as_paragraph().unwrap().plain_text(), "TekYerine");

    // 3. P1: paste_rich_paragraphs çoklu paragraf seçimi üzerinde TEK Undo adımı almalı!
    app.new_document();
    app.doc.blocks.clear();
    app.doc.push_paragraph("Birinci", ParagraphStyle::Normal);
    app.doc.push_paragraph("İkinci", ParagraphStyle::Normal);
    app.multi_para_selection = Some(((0, 0), (1, 6)));
    let before_u = app.history.undo_len();
    assert!(app.paste_rich_html("<p><b>Zengin</b></p>"));
    assert_eq!(
        app.history.undo_len(),
        before_u + 1,
        "Çoklu seçim üzerine zengin yapıştırma tek Ctrl+Z ile geri alınabilmeli!"
    );
    app.undo();
    assert_eq!(app.doc.blocks.len(), 2);
    assert_eq!(app.doc.blocks[1].as_paragraph().unwrap().plain_text(), "İkinci");

    // 4. P1: Tek paragrafta Ctrl+Shift+Home / Ctrl+Shift+End seçimi render karesinden sonra korunmalı!
    app.new_document();
    app.doc.blocks[0]
        .as_paragraph_mut()
        .unwrap()
        .sync_plain_text_smart("Merhaba AnvilWrite".into());
    app.active_block = 0;
    app.active_cursor_char = 7;
    app.navigate_document_home(true);
    assert_eq!(app.active_selection, Some((0, 7)));
    run_frame_at(&mut app, &ctx, Vec2::new(1280.0, 800.0));
    run_frame_at(&mut app, &ctx, Vec2::new(1280.0, 800.0));
    assert_eq!(
        app.active_selection,
        Some((0, 7)),
        "Tek paragrafta Ctrl+Shift+Home seçimi bir sonraki karede silinmemeli!"
    );

    // 5. P1: sort_paragraphs out-of-bounds active_block güvenliği + cached_page_map/outline
    app.doc.push_paragraph("Zeytin", ParagraphStyle::Normal);
    app.doc.push_paragraph("Armut", ParagraphStyle::Normal);
    app.active_block = 99;
    app.sort_paragraphs(true);
    assert!(app.active_block < app.doc.blocks.len());
    let (pm, total_p) = app.cached_page_map();
    assert_eq!(pm.len(), app.doc.blocks.len());
    assert!(total_p >= 1);

    // 6. P1: pending_recovery engelleyici modal sayılmalı ve Escape ile kapanabilmeli
    app.pending_recovery = Some(anvilwrite_core::Document::new_blank("Kurtarma", "Calibri", 11.0));
    assert!(app.any_blocking_modal_open());
    let mut raw_esc = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        events: vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: Some(egui::Key::Escape),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };
    let _ = ctx.run(raw_esc.take(), |c| app.render_frame(c));
    assert!(app.pending_recovery.is_none(), "Esc tuşu pending_recovery modalını kapatmalı!");

    // 7. P1: Updater URL path-traversal + Content-Length sınırları + Settings UTF-8 BOM
    assert!(!crate::updater::is_allowed_download_url(
        "https://github.com/mertdmrc8/AnvilWrite/releases/download/v3.12.2/../../evil.exe"
    ));
    assert!(!crate::updater::is_allowed_download_url(
        "https://github.com/mertdmrc8/AnvilWrite/releases/download/v3.12.2/%2e%2e/evil.exe"
    ));
    assert!(crate::updater::is_allowed_download_url(
        "https://github.com/mertdmrc8/AnvilWrite/releases/download/v3.12.2/AnvilWrite-Setup-v3.12.2.exe"
    ));
    assert!(crate::updater::is_allowed_final_host(
        "https://github-releases.githubusercontent.com/12345/AnvilWrite-Setup.exe"
    ));
    let mut sink = Vec::new();
    let payload = vec![b'X'; 64];
    assert!(crate::updater::copy_bounded_installer(&payload[..], &mut sink, Some(64), 128).is_ok());
    sink.clear();
    assert!(crate::updater::copy_bounded_installer(&payload[..], &mut sink, Some(100), 128).is_err());
    sink.clear();
    assert!(crate::updater::copy_bounded_installer(&payload[..], &mut sink, None, 32).is_err());

    let bom_json = "\u{FEFF}{\"default_font_size\": 14.0, \"auto_recover_minutes\": 7}";
    let parsed_settings = crate::settings::AppSettings::parse_json_str(bom_json)
        .expect("UTF-8 BOM içeren settings.json temiz yüklenmeli!");
    assert_eq!(parsed_settings.default_font_size, 14.0);
    assert_eq!(parsed_settings.auto_recover_minutes, 7);

    // 8. Global interact_cursor == PointingHand + Dark/Light tema sıfır hata
    for tm in [ThemeMode::Dark, ThemeMode::Light] {
        app.settings.theme = tm;
        run_frame_at(&mut app, &ctx, Vec2::new(1280.0, 800.0));
        assert_eq!(ctx.style().visuals.interact_cursor, Some(egui::CursorIcon::PointingHand));
    }
}

#[test]
fn test_wave2_p0_f9_clamp_paste_behind_modal_esc_registry_themes_spell_cache() {
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);
    run_frame_at(&mut app, &ctx, Vec2::new(1280.0, 800.0));

    // 1. P0 (#195 #1): F9 sonrası blok sayısı azaldığında Shift+Yukarı (extend_multi_selection_vertical) paniklememeli!
    app.doc.blocks.clear();
    let h1 = app.doc.push_paragraph("Bölüm 1", ParagraphStyle::Heading1);
    let h2 = app.doc.push_paragraph("Bölüm 2", ParagraphStyle::Heading1);
    let h3 = app.doc.push_paragraph("Bölüm 3", ParagraphStyle::Heading1);
    let _ = (h1, h2, h3);
    app.doc.insert_or_update_toc();
    // 2 başlığı Normal'e indir ki F9 TOC'u küçültsün!
    for b in &mut app.doc.blocks {
        if let Some(p) = b.as_paragraph_mut() {
            if p.plain_text() == "Bölüm 2" || p.plain_text() == "Bölüm 3" {
                p.style = ParagraphStyle::Normal;
            }
        }
    }
    app.active_block = app.doc.blocks.len() - 1;
    app.update_all_fields_action();
    assert!(app.active_block < app.doc.blocks.len(), "F9 sonrası active_block sıkıştırılmalı!");
    let _ = app.extend_multi_selection_vertical(-1);
    assert!(app.active_block < app.doc.blocks.len());

    // 2. P1 (#190 #1): Engelleyici modal açıkken Event::Paste arka plan belgesine yapıştırmamalı!
    app.new_document();
    app.doc.blocks[0]
        .as_paragraph_mut()
        .unwrap()
        .sync_plain_text_smart("Dokunulmamali".into());
    app.show_word_count = true;
    let mut raw_paste = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        events: vec![egui::Event::Paste("SIZAN_METIN".to_string())],
        ..Default::default()
    };
    let _ = ctx.run(raw_paste.take(), |c| app.render_frame(c));
    assert_eq!(
        app.doc.blocks[0].as_paragraph().unwrap().plain_text(),
        "Dokunulmamali",
        "Engelleyici modal açıkken Paste arka plan belgesini değiştirmemeli!"
    );
    app.show_word_count = false;

    // 3. P1 (#190 #2): Çoklu modal açıkken tek Esc yalnızca en üstteki modalı kapatmalı!
    app.show_settings = true;
    app.show_close_confirm = true;
    let mut raw_esc = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
        events: vec![egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: Some(egui::Key::Escape),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };
    let _ = ctx.run(raw_esc.take(), |c| app.render_frame(c));
    assert!(!app.show_close_confirm, "Üstteki kapatma onayı modalı kapanmalı");
    assert!(app.show_settings, "Alttaki Ayarlar modalı tek Esc ile kapanmamalı!");
    app.show_settings = false;

    // 4. P1 (#189 #4): default_app_registry_entries \\?\ temizliği ve RegisteredApplications en sonda
    let entries = crate::settings::default_app_registry_entries(std::path::Path::new(
        r"\\?\C:\Program Files\AnvilWrite\AnvilWrite.exe",
    ));
    assert!(
        entries.iter().all(|e| !e.value_data.contains(r"\\?\")),
        "Kayıt defteri değerlerinde \\\\?\\ öneki kalmamalı!"
    );
    assert_eq!(
        entries.last().unwrap().key,
        r"HKCU\Software\RegisteredApplications",
        "RegisteredApplications girdisi en son yazılmalı!"
    );

    // 5. P2 (#191 #6): Tablo seçiliyken nearest_paragraph_id_for_active gerçek paragraf ID bulmalı
    app.new_document();
    let tidx = app.doc.insert_table_after(0, 2, 2);
    let p0_id = app.doc.blocks[0].as_paragraph().unwrap().id;
    app.active_block = tidx;
    assert_eq!(app.nearest_paragraph_id_for_active(), Some(p0_id));

    // 6. P2 (#190 #8): 5 tema adı hizalanması + serde geriye uyumluluğu
    assert_eq!(ThemeMode::Dark.label_tr(), "Koyu");
    assert_eq!(ThemeMode::DarkGray.label_tr(), "Koyu Gri");
    assert_eq!(ThemeMode::Light.label_tr(), "Açık");
    assert_eq!(ThemeMode::White.label_tr(), "Beyaz");
    assert_eq!(ThemeMode::Midnight.label_tr(), "Renkli");
    let parsed_c: ThemeMode = serde_json::from_str("\"Colorful\"").unwrap();
    assert_eq!(parsed_c, ThemeMode::Midnight);
}

#[test]
fn test_v3124_native_image_codecs_gpu_clamp_and_extensions() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    let mut app = AnvilWriteApp::new(&ctx, None);

    // 1. Yerel GIF, WebP, ICO ve JPEG görselleri PowerShell olmadan doğrudan eklenebilmeli!
    let tiny = image::RgbaImage::from_pixel(12, 8, image::Rgba([30, 120, 210, 255]));
    let formats: [(&str, image::ImageFormat, &str); 4] = [
        ("anim.gif", image::ImageFormat::Gif, "image/gif"),
        ("modern.webp", image::ImageFormat::WebP, "image/webp"),
        ("icon.ico", image::ImageFormat::Ico, "image/png"),
        ("photo.jpg", image::ImageFormat::Jpeg, "image/jpeg"),
    ];
    for (fname, fmt, expected_mime) in formats {
        let path = dir.path().join(fname);
        let mut buf = std::io::Cursor::new(Vec::new());
        if fmt == image::ImageFormat::Jpeg {
            image::DynamicImage::ImageRgba8(tiny.clone())
                .to_rgb8()
                .write_to(&mut buf, fmt)
                .unwrap();
        } else {
            image::DynamicImage::ImageRgba8(tiny.clone())
                .write_to(&mut buf, fmt)
                .unwrap();
        }
        std::fs::write(&path, buf.into_inner()).unwrap();
        assert!(
            app.insert_image_from_path(&path),
            "{} yerel olarak eklenebilmeli: {}",
            fname,
            app.status_message
        );
        let anvilwrite_core::Block::Image(im) = &app.doc.blocks[app.active_block] else {
            panic!("Eklenen blok Image olmalı");
        };
        assert_eq!(im.mime, expected_mime, "{} MIME uyuşmalı", fname);
    }

    // 2. 2048px üstü büyük görsellerde GPU dokusu güvenli sınırlanırken `im.bytes` kayıpsız kalmalı!
    let huge = image::RgbaImage::from_pixel(2600, 100, image::Rgba([80, 90, 100, 255]));
    let mut huge_png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(huge)
        .write_to(&mut huge_png, image::ImageFormat::Png)
        .unwrap();
    assert!(app.insert_image_from_bytes(
        "huge_banner.png".to_string(),
        "image/png".to_string(),
        huge_png.into_inner()
    ));
    let huge_im = match &app.doc.blocks[app.active_block] {
        anvilwrite_core::Block::Image(im) => im.clone(),
        _ => panic!("Büyük görsel bloğu bulunmalı"),
    };
    crate::editor::ensure_image_texture(&mut app, &ctx, &huge_im);
    let tex = app
        .image_textures
        .get(&(huge_im.id, false, false, 0))
        .expect("GPU dokusu yüklenmiş olmalı");
    let [tw, th] = tex.size();
    assert!(tw <= 2048 && th <= 2048, "GPU doku kenarı <= 2048px olmalı, gelen: {}x{}", tw, th);
    let lossless = image::load_from_memory(&huge_im.bytes).unwrap();
    assert_eq!(
        (lossless.width(), lossless.height()),
        (2600, 100),
        "Belge içi ham im.bytes tam 2600x100 çözünürlüğü kayıpsız korumalı!"
    );

    // 3. DEFAULT_APP_EXTENSIONS yeni Word & UYAP uzantılarını içermeli!
    for ext in [".docm", ".dotx", ".dotm", ".doc", ".udf"] {
        assert!(
            crate::settings::DEFAULT_APP_EXTENSIONS.contains(&ext),
            "DEFAULT_APP_EXTENSIONS içinde {} olmalı",
            ext
        );
    }

    // 4. İçe aktarma/şablon biçimleri (.dotx, .udf) açıldığında file_path bağlanmamalı (Ctrl+S özgün dosyayı ezmemeli!)
    let mut base_doc = anvilwrite_core::Document::new_blank("Sablon", "Calibri", 11.0);
    base_doc.push_paragraph("Şablon metni", ParagraphStyle::Normal);
    let raw_docx = anvilwrite_io::docx_writer::write_docx_to_bytes(&base_doc).unwrap();
    let dotx_path = dir.path().join("kurumsal.dotx");
    std::fs::write(&dotx_path, &raw_docx).unwrap();
    app.open_path(dotx_path.clone());
    assert!(
        app.file_path.is_none(),
        ".dotx şablonu açıldığında file_path None kalmalı ki Ctrl+S şablonu ezmesin!"
    );

    let docx_path = dir.path().join("normal.docx");
    std::fs::write(&docx_path, &raw_docx).unwrap();
    app.open_path(docx_path.clone());
    assert_eq!(
        app.file_path.as_ref(),
        Some(&docx_path),
        "Normal .docx açıldığında file_path korunmalı"
    );
}
