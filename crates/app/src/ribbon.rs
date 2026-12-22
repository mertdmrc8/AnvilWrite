//! MS Word 365 Responsive Üst Bar, 8 Sekmeli Ribbon Şeridi ve Açılır Seçiciler.

use anvilwrite_core::{
    Alignment, Block, CaseTransform, ListKind, Orientation, PageBorderStyle, PageMargins, PageSize,
    ParagraphStyle,
};
use egui::{
    Color32, CornerRadius, FontId, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2,
};

use crate::app::{ActivePopup, AnvilWriteApp, RibbonTab};
use crate::icons::{paint_chevron_down, paint_icon, IconKind};
use crate::theme::{
    bold_font, regular_font, rgb_to_c32, WordPalette, HIGHLIGHT_PALETTE, OFFICE_COLOR_PALETTE,
};
use crate::updater::CURRENT_VERSION;

pub fn draw_top_and_ribbon(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    let pal = app.palette();
    let light_title = app.settings.theme.has_light_title_bar();
    let title_text_col = if light_title {
        pal.text_primary
    } else {
        Color32::WHITE
    };
    let title_muted_col = if light_title {
        pal.text_muted
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 195)
    };
    let title_icon_col = if light_title {
        pal.icon_stroke
    } else {
        Color32::from_rgb(235, 242, 255)
    };

    // 1. Üst Sekme ve Hızlı Erişim Çubuğu (Responsive, sıfır çakışmalı!)
    egui::TopBottomPanel::top("anvilwrite_top_bar")
        .exact_height(36.0)
        .frame(
            egui::Frame::new()
                .fill(pal.title_bg)
                .inner_margin(egui::Margin::symmetric(8, 3)),
        )
        .show(ctx, |ui| {
            let full_rect = ui.max_rect();
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;

                // Hızlı erişim düğmeleri: Kaydet, Geri Al, Yinele
                if top_icon_btn(ui, IconKind::Save, title_icon_col, pal.word_blue_bright, "Kaydet (Ctrl+S)").clicked() {
                    app.save_current();
                }
                if top_icon_btn(
                    ui,
                    IconKind::Undo,
                    if app.history.can_undo() { title_icon_col } else { title_muted_col },
                    pal.word_blue_bright,
                    "Geri Al (Ctrl+Z)",
                )
                .clicked()
                {
                    app.undo();
                }
                if top_icon_btn(
                    ui,
                    IconKind::Redo,
                    if app.history.can_redo() { title_icon_col } else { title_muted_col },
                    pal.word_blue_bright,
                    "Yinele (Ctrl+Y)",
                )
                .clicked()
                {
                    app.redo();
                }

                ui.add_space(6.0);

                // 8 MS Word Ribbon Sekmesi (dar pencerede kompakt iç boşluk)
                let compact_tabs = full_rect.width() < 1040.0;
                for &tab in RibbonTab::ALL {
                    let selected = app.active_tab == tab;
                    let font = if selected {
                        bold_font(if compact_tabs { 11.0 } else { 11.8 })
                    } else {
                        regular_font(if compact_tabs { 11.0 } else { 11.8 })
                    };
                    let txt_col = if selected { title_text_col } else { title_muted_col };
                    let galley = ui
                        .painter()
                        .layout_no_wrap(tab.label_tr().to_string(), font, txt_col);
                    let pad_x = if compact_tabs { 6.0 } else { 9.0 };
                    let (rect, resp) = ui.allocate_exact_size(
                        Vec2::new(galley.size().x + pad_x * 2.0, 28.0),
                        Sense::click(),
                    );
                    if resp.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        let hover_bg = if light_title {
                            pal.btn_hover_bg
                        } else {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 28)
                        };
                        ui.painter().rect_filled(rect, CornerRadius::same(5), hover_bg);
                    }
                    if selected {
                        let sel_bg = if light_title {
                            pal.btn_active_bg
                        } else {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 34)
                        };
                        ui.painter().rect_filled(rect, CornerRadius::same(5), sel_bg);
                        let bar = Rect::from_min_max(
                            Pos2::new(rect.min.x + 6.0, rect.max.y - 2.5),
                            Pos2::new(rect.max.x - 6.0, rect.max.y - 0.5),
                        );
                        ui.painter().rect_filled(
                            bar,
                            CornerRadius::same(2),
                            if light_title { pal.word_blue } else { Color32::WHITE },
                        );
                    }
                    let pos = Pos2::new(
                        (rect.center().x - galley.size().x * 0.5).round(),
                        (rect.center().y - galley.size().y * 0.5).round(),
                    );
                    ui.painter().galley(pos, galley, txt_col);
                    if resp.clicked() {
                        app.active_tab = tab;
                        app.active_popup = ActivePopup::None;
                    }
                }

                let left_end_x = ui.cursor().min.x;
                app.telemetry.top_bar_left_end_x = left_end_x;

                // Sağ taraf: yalnızca kalan boşluğa sığan elemanları çiz (sıfır çakışma garantisi!)
                let avail_right = (full_rect.max.x - left_end_x - 8.0).max(0.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let mut used = 0.0f32;

                    // Ayarlar çarkı (her zaman sığar, ~28px)
                    if avail_right > 32.0 {
                        if top_icon_btn(
                            ui,
                            IconKind::Settings,
                            title_icon_col,
                            pal.word_blue_bright,
                            "Ayarlar / Seçenekler (Ctrl+,)",
                        )
                        .clicked()
                        {
                            app.show_settings = true;
                        }
                        used += 32.0;
                    }

                    // Hızlı tema geçiş simgesi (~32px)
                    if avail_right - used > 34.0 {
                        if top_icon_btn(
                            ui,
                            IconKind::Theme,
                            title_icon_col,
                            pal.word_blue_bright,
                            &format!("Tema Değiştir (Şu an: {})", app.settings.theme.label_tr()),
                        )
                        .clicked()
                        {
                            app.settings.theme = app.settings.theme.next();
                            app.settings.save();
                        }
                        used += 34.0;
                    }

                    // Güncellemeleri Denetle (genişte tam metin, darda kompakt simge!)
                    if avail_right - used > 152.0 {
                        let upd_label = if app.update_checking {
                            "Denetleniyor..."
                        } else if app.update_release.is_some() {
                            "Yeni Sürüm Var!"
                        } else {
                            "Güncellemeleri Denetle"
                        };
                        let pill_bg = if app.update_release.is_some() {
                            Color32::from_rgb(217, 119, 6)
                        } else if light_title {
                            pal.btn_hover_bg
                        } else {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 28)
                        };
                        let resp = pill_btn(ui, upd_label, pill_bg, title_text_col);
                        if resp.clicked() {
                            app.trigger_update_check(ctx, true);
                        }
                        used += resp.rect.width() + 6.0;
                    } else if avail_right - used > 34.0 {
                        if top_icon_btn(
                            ui,
                            IconKind::Update,
                            title_icon_col,
                            pal.word_blue_bright,
                            "Güncellemeleri Denetle",
                        )
                        .clicked()
                        {
                            app.trigger_update_check(ctx, true);
                        }
                        used += 34.0;
                    }

                    // Belge adı + sürüm (sadece ferah boşluk varken)
                    if avail_right - used > 155.0 {
                        let max_chars = (((avail_right - used - 20.0) / 7.0) as usize).clamp(10, 28);
                        let raw_name = app
                            .file_path
                            .as_ref()
                            .and_then(|p| p.file_name())
                            .and_then(|s| s.to_str())
                            .unwrap_or(&app.doc.title);
                        let shown = if raw_name.chars().count() > max_chars {
                            format!("{}…", raw_name.chars().take(max_chars - 1).collect::<String>())
                        } else {
                            raw_name.to_string()
                        };
                        let label = format!("{} | v{}", shown, CURRENT_VERSION);
                        let r = ui.label(
                            egui::RichText::new(label)
                                .font(regular_font(11.0))
                                .color(title_muted_col),
                        );
                        used += r.rect.width() + 8.0;
                    }

                    app.telemetry.top_bar_right_start_x = (full_rect.max.x - used).max(left_end_x);
                });
            });
        });

    // 2. MS Word 365 Ribbon Kartı (yalnızca gerekirse yatay kaydırma çubuğu!)
    egui::TopBottomPanel::top("anvilwrite_ribbon")
        .exact_height(88.0)
        .frame(
            egui::Frame::new()
                .fill(pal.ribbon_outer_bg)
                .inner_margin(egui::Margin::symmetric(8, 5)),
        )
        .show(ctx, |ui| {
            let card = egui::Frame::new()
                .fill(pal.ribbon_card_bg)
                .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(8, 5));

            card.show(ui, |ui| {
                egui::ScrollArea::horizontal()
                    .id_salt("anvilwrite_ribbon_scroll")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                    .show(ui, |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            match app.active_tab {
                                RibbonTab::File => draw_file_ribbon(app, ui, ctx, &pal),
                                RibbonTab::Home => draw_home_ribbon(app, ui, &pal),
                                RibbonTab::Insert => draw_insert_ribbon(app, ui, &pal),
                                RibbonTab::Design => draw_design_ribbon(app, ui, &pal),
                                RibbonTab::Layout => draw_layout_ribbon(app, ui, &pal),
                                RibbonTab::References => draw_references_ribbon(app, ui, &pal),
                                RibbonTab::Review => draw_review_ribbon(app, ui, &pal),
                                RibbonTab::View => draw_view_ribbon(app, ui, &pal),
                            }
                        });
                    });
            });
        });
}

fn draw_file_ribbon(
    app: &mut AnvilWriteApp,
    ui: &mut Ui,
    ctx: &egui::Context,
    pal: &WordPalette,
) {
    ribbon_group(ui, pal, "Belge", |ui| {
        if big_ribbon_btn(ui, pal, IconKind::NewDoc, "Yeni\nBelge", false).clicked() {
            app.open_new_tab();
        }
        if big_ribbon_btn(ui, pal, IconKind::Template, "Hazır\nŞablonlar", app.show_templates).clicked() {
            app.show_templates = true;
        }
        if big_ribbon_btn(ui, pal, IconKind::OpenFolder, "Dosya\nAç", false).clicked() {
            app.open_dialog();
        }
        if big_ribbon_btn(ui, pal, IconKind::Save, "Kaydet", false).clicked() {
            app.save_current();
        }
        if big_ribbon_btn(ui, pal, IconKind::SaveAs, "Farklı\nKaydet", false).clicked() {
            app.save_as_dialog();
        }
    });
    ribbon_group(ui, pal, "Dışa Aktar", |ui| {
        if big_ribbon_btn(ui, pal, IconKind::Print, "Doğrudan\nPDF Kaydet", false).clicked() {
            app.export_pdf_dialog();
        }
        if big_ribbon_btn(ui, pal, IconKind::SaveAs, "HTML\nYazdır", false).clicked() {
            app.export_printable_html();
        }
    });
    ribbon_group(ui, pal, "Uygulama", |ui| {
        if big_ribbon_btn(ui, pal, IconKind::Settings, "Seçenekler\nAyarlar", false).clicked() {
            app.show_settings = true;
        }
        if big_ribbon_btn(ui, pal, IconKind::Update, "Güncelleme\nDenetle", false).clicked() {
            app.trigger_update_check(ctx, true);
        }
    });
    if !app.settings.recent_files.is_empty() {
        let recents: Vec<String> = app.settings.recent_files.iter().take(3).cloned().collect();
        ribbon_group(ui, pal, "Son Kullanılanlar", |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for path_str in recents {
                    let name = std::path::Path::new(&path_str)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&path_str);
                    if small_ribbon_row_btn(ui, pal, name, false)
                        .on_hover_text(&path_str)
                        .clicked()
                    {
                        app.open_path(std::path::PathBuf::from(path_str));
                    }
                }
            });
        });
    }
}

fn draw_home_ribbon(app: &mut AnvilWriteApp, ui: &mut Ui, pal: &WordPalette) {
    let cur_style = app.active_paragraph_style();
    let cur_para_meta = app
        .doc
        .blocks
        .get(app.active_block)
        .and_then(|b| b.as_paragraph())
        .map(|p| (p.alignment, p.list_kind, p.style, p.line_spacing));

    // Pano grubu
    ribbon_group(ui, pal, "Pano", |ui| {
        if big_ribbon_btn(ui, pal, IconKind::Paste, "Yapıştır", false).clicked() {
            app.paste_from_clipboard();
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            if small_icon_text_btn(ui, pal, IconKind::Cut, "Kes", false).clicked() {
                app.cut_active_paragraph();
            }
            if small_icon_text_btn(ui, pal, IconKind::Copy, "Kopyala", false).clicked() {
                app.copy_active_paragraph();
            }
            let fp_active = app.format_painter.is_some();
            if small_icon_text_btn(ui, pal, IconKind::FormatPainter, "Biçim Boyacısı", fp_active)
                .clicked()
            {
                if fp_active {
                    app.format_painter = None;
                } else {
                    app.format_painter = Some(cur_style.clone());
                    app.status_message =
                        "Biçim Boyacısı etkin — hedef paragrafa tıklayın.".to_string();
                }
            }
        });
    });

    // Yazı Tipi grubu
    ribbon_group(ui, pal, "Yazı Tipi", |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            // Üst satır: Font seçici, boyut, büyüt/küçült, Aa, temizle
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let font_resp = dropdown_chip(ui, pal, &cur_style.font_family, 118.0);
                if font_resp.clicked() {
                    toggle_popup(app, ActivePopup::FontPicker, font_resp.rect.left_bottom());
                    app.font_search.clear();
                }
                let sz_resp = dropdown_chip(
                    ui,
                    pal,
                    &format!("{}", cur_style.font_size.round() as i32),
                    44.0,
                );
                if sz_resp.clicked() {
                    toggle_popup(app, ActivePopup::FontSizePicker, sz_resp.rect.left_bottom());
                }
                if fmt_toggle_btn(ui, pal, "A^", false, "Yazı Tipi Boyutunu Büyüt").clicked() {
                    let next = (cur_style.font_size + 1.0).min(72.0);
                    app.mutate_active_paragraph_style(|st| st.font_size = next);
                }
                if fmt_toggle_btn(ui, pal, "Av", false, "Yazı Tipi Boyutunu Küçült").clicked() {
                    let next = (cur_style.font_size - 1.0).max(8.0);
                    app.mutate_active_paragraph_style(|st| st.font_size = next);
                }
                let case_resp = fmt_toggle_btn(
                    ui,
                    pal,
                    "Aa",
                    app.active_popup == ActivePopup::CasePicker,
                    "Büyük/Küçük Harf Değiştir (Türkçe)",
                );
                if case_resp.clicked() {
                    toggle_popup(app, ActivePopup::CasePicker, case_resp.rect.left_bottom());
                }
                if small_icon_btn(ui, pal, IconKind::ClearFormat, false, "Tüm Biçimlendirmeyi Temizle").clicked() {
                    if let Some(Block::Paragraph(_)) = app.doc.blocks.get(app.active_block) {
                        app.snapshot_before_edit();
                        let df = app.doc.default_font.clone();
                        let ds = app.doc.default_font_size;
                        if let Some(p) = app.doc.blocks[app.active_block].as_paragraph_mut() {
                            p.clear_formatting(&df, ds);
                        }
                    }
                }
            });

            // Alt satır: K İ A S x2 x^2 Vurgu Renk
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if fmt_toggle_btn(ui, pal, "K", cur_style.bold, "Kalın (Ctrl+B)").clicked() {
                    let v = !cur_style.bold;
                    app.mutate_active_paragraph_style(|st| st.bold = v);
                }
                if fmt_toggle_btn(ui, pal, "İ", cur_style.italic, "İtalik (Ctrl+I)").clicked() {
                    let v = !cur_style.italic;
                    app.mutate_active_paragraph_style(|st| st.italic = v);
                }
                if fmt_toggle_btn(ui, pal, "A_", cur_style.underline, "Altı Çizili (Ctrl+U)").clicked() {
                    let v = !cur_style.underline;
                    app.mutate_active_paragraph_style(|st| st.underline = v);
                }
                if fmt_toggle_btn(ui, pal, "ab", cur_style.strikethrough, "Üstü Çizili").clicked() {
                    let v = !cur_style.strikethrough;
                    app.mutate_active_paragraph_style(|st| st.strikethrough = v);
                }
                if fmt_toggle_btn(ui, pal, "x₂", cur_style.subscript, "Alt Simge").clicked() {
                    let v = !cur_style.subscript;
                    app.mutate_active_paragraph_style(|st| {
                        st.subscript = v;
                        if v {
                            st.superscript = false;
                        }
                    });
                }
                if fmt_toggle_btn(ui, pal, "x²", cur_style.superscript, "Üst Simge").clicked() {
                    let v = !cur_style.superscript;
                    app.mutate_active_paragraph_style(|st| {
                        st.superscript = v;
                        if v {
                            st.subscript = false;
                        }
                    });
                }
                let hi_col = cur_style
                    .highlight
                    .map(rgb_to_c32)
                    .unwrap_or(Color32::from_rgb(255, 235, 59));
                let hi_resp = color_swatch_btn(ui, pal, "ab", hi_col, "Metin Vurgu Rengi");
                if hi_resp.clicked() {
                    toggle_popup(app, ActivePopup::HighlightPicker, hi_resp.rect.left_bottom());
                }
                let txt_col = cur_style
                    .color
                    .map(rgb_to_c32)
                    .unwrap_or(Color32::from_rgb(192, 0, 0));
                let tc_resp = color_swatch_btn(ui, pal, "A", txt_col, "Yazı Tipi Rengi");
                if tc_resp.clicked() {
                    toggle_popup(app, ActivePopup::TextColorPicker, tc_resp.rect.left_bottom());
                }
            });
        });
    });

    // Paragraf grubu
    let (align, list_kind, cur_p_style, _) =
        cur_para_meta.unwrap_or((Alignment::Left, ListKind::None, ParagraphStyle::Normal, 1.15));
    ribbon_group(ui, pal, "Paragraf", |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if small_icon_btn(ui, pal, IconKind::BulletList, list_kind == ListKind::Bullet, "Madde İşaretli Liste").clicked() {
                    app.toggle_active_list(ListKind::Bullet);
                }
                if small_icon_btn(ui, pal, IconKind::NumberList, list_kind == ListKind::Numbered, "Numaralandırma").clicked() {
                    app.toggle_active_list(ListKind::Numbered);
                }
                if small_icon_btn(ui, pal, IconKind::IndentDec, false, "Girintiyi Azalt").clicked() {
                    if let Some(Block::Paragraph(_)) = app.doc.blocks.get(app.active_block) {
                        app.snapshot_before_edit();
                        if let Some(p) = app.doc.blocks[app.active_block].as_paragraph_mut() {
                            p.indent_left_pt = (p.indent_left_pt - 18.0).max(0.0);
                            p.list_level = p.list_level.saturating_sub(1);
                        }
                    }
                }
                if small_icon_btn(ui, pal, IconKind::IndentInc, false, "Girintiyi Artır").clicked() {
                    if let Some(Block::Paragraph(_)) = app.doc.blocks.get(app.active_block) {
                        app.snapshot_before_edit();
                        if let Some(p) = app.doc.blocks[app.active_block].as_paragraph_mut() {
                            p.indent_left_pt = (p.indent_left_pt + 18.0).min(180.0);
                            if p.list_kind != ListKind::None {
                                p.list_level = (p.list_level + 1).min(4);
                            }
                        }
                    }
                }
                if small_icon_btn(
                    ui,
                    pal,
                    IconKind::Pilcrow,
                    app.settings.show_formatting_marks,
                    "Biçimlendirme İşaretlerini Göster/Gizle (¶)",
                )
                .clicked()
                {
                    app.settings.show_formatting_marks = !app.settings.show_formatting_marks;
                    app.settings.save();
                }
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if small_icon_btn(ui, pal, IconKind::AlignLeft, align == Alignment::Left, "Sola Hizala (Ctrl+L)").clicked() {
                    app.set_active_alignment(Alignment::Left);
                }
                if small_icon_btn(ui, pal, IconKind::AlignCenter, align == Alignment::Center, "Ortala (Ctrl+E)").clicked() {
                    app.set_active_alignment(Alignment::Center);
                }
                if small_icon_btn(ui, pal, IconKind::AlignRight, align == Alignment::Right, "Sağa Hizala (Ctrl+R)").clicked() {
                    app.set_active_alignment(Alignment::Right);
                }
                if small_icon_btn(ui, pal, IconKind::AlignJustify, align == Alignment::Justify, "İki Yana Yasla (Ctrl+J)").clicked() {
                    app.set_active_alignment(Alignment::Justify);
                }
                let ls_resp = small_icon_btn(
                    ui,
                    pal,
                    IconKind::LineSpacing,
                    app.active_popup == ActivePopup::LineSpacingPicker,
                    "Satır ve Paragraf Aralığı",
                );
                if ls_resp.clicked() {
                    toggle_popup(app, ActivePopup::LineSpacingPicker, ls_resp.rect.left_bottom());
                }
                let sh_resp = color_swatch_btn(
                    ui,
                    pal,
                    "BG",
                    Color32::from_rgb(217, 232, 248),
                    "Paragraf Gölgelendirme",
                );
                if sh_resp.clicked() {
                    toggle_popup(app, ActivePopup::ShadingPicker, sh_resp.rect.left_bottom());
                }
            });
        });
    });

    // Stiller grubu
    ribbon_group(ui, pal, "Stiller", |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for &ps in &[
                ParagraphStyle::Normal,
                ParagraphStyle::Heading1,
                ParagraphStyle::Heading2,
                ParagraphStyle::Heading3,
                ParagraphStyle::Quote,
                ParagraphStyle::Code,
            ] {
                if style_gallery_card(ui, pal, ps, cur_p_style == ps).clicked() {
                    app.apply_paragraph_named_style(ps);
                }
            }
        });
    });

    // Düzenleme grubu
    ribbon_group(ui, pal, "Düzenleme", |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            if small_icon_text_btn(ui, pal, IconKind::Search, "Bul (Ctrl+F)", app.show_find_replace).clicked() {
                app.show_find_replace = true;
                app.refresh_search();
            }
            if small_icon_text_btn(ui, pal, IconKind::Replace, "Değiştir (Ctrl+H)", false).clicked() {
                app.show_find_replace = true;
                app.refresh_search();
            }
        });
    });
}

fn draw_insert_ribbon(app: &mut AnvilWriteApp, ui: &mut Ui, pal: &WordPalette) {
    ribbon_group(ui, pal, "Tablo ve Görsel", |ui| {
        let t_resp = big_ribbon_btn(
            ui,
            pal,
            IconKind::Table,
            "Tablo\nEkle",
            app.active_popup == ActivePopup::TablePicker,
        );
        if t_resp.clicked() {
            toggle_popup(app, ActivePopup::TablePicker, t_resp.rect.left_bottom());
        }
        if big_ribbon_btn(ui, pal, IconKind::Image, "Resim\nEkle", false).clicked() {
            app.insert_image_dialog();
        }
    });
    ribbon_group(ui, pal, "Sayfalar", |ui| {
        if big_ribbon_btn(ui, pal, IconKind::PageBreak, "Sayfa\nSonu", false).clicked() {
            app.snapshot_before_edit();
            let next = app.doc.insert_page_break_after(app.active_block);
            app.active_block = next;
            app.focus_block = Some(next);
            app.status_message = "Sayfa sonu eklendi.".to_string();
        }
        if big_ribbon_btn(ui, pal, IconKind::HorizontalRule, "Yatay\nÇizgi", false).clicked() {
            app.snapshot_before_edit();
            let next = app.doc.insert_horizontal_rule_after(app.active_block);
            app.active_block = next;
            app.focus_block = Some(next);
            app.status_message = "Yatay ayırıcı çizgi eklendi.".to_string();
        }
    });
    ribbon_group(ui, pal, "Üstbilgi ve Altbilgi", |ui| {
        if big_ribbon_btn(ui, pal, IconKind::HeaderFooter, "Üst / Alt\nBilgi", app.show_header_footer).clicked() {
            app.show_header_footer = true;
        }
        if big_ribbon_btn(
            ui,
            pal,
            IconKind::WordCount,
            "Sayfa\nNumarası",
            app.doc.page_setup.show_page_numbers,
        )
        .clicked()
        {
            app.snapshot_before_edit();
            app.doc.page_setup.show_page_numbers = !app.doc.page_setup.show_page_numbers;
        }
    });
    ribbon_group(ui, pal, "Bağlantılar ve Simgeler", |ui| {
        if big_ribbon_btn(ui, pal, IconKind::Hyperlink, "Köprü\n(Ctrl+K)", app.show_hyperlink).clicked() {
            app.show_hyperlink = true;
        }
        if big_ribbon_btn(ui, pal, IconKind::Calendar, "Tarih ve\nSaat", false).clicked() {
            app.insert_current_date_time();
        }
        let s_resp = big_ribbon_btn(
            ui,
            pal,
            IconKind::Symbol,
            "Özel\nSimge",
            app.active_popup == ActivePopup::SymbolPicker,
        );
        if s_resp.clicked() {
            toggle_popup(app, ActivePopup::SymbolPicker, s_resp.rect.left_bottom());
        }
    });
}

fn draw_design_ribbon(app: &mut AnvilWriteApp, ui: &mut Ui, pal: &WordPalette) {
    ribbon_group(ui, pal, "Sayfa Arka Planı", |ui| {
        if big_ribbon_btn(
            ui,
            pal,
            IconKind::HeaderFooter,
            "Filigran",
            app.doc.page_setup.watermark.is_some(),
        )
        .clicked()
        {
            app.watermark_draft = app
                .doc
                .page_setup
                .watermark
                .as_ref()
                .map(|w| w.text.clone())
                .unwrap_or_else(|| "TASLAK".to_string());
            app.show_watermark_modal = true;
        }
        let pc_resp = big_ribbon_btn(
            ui,
            pal,
            IconKind::Theme,
            "Sayfa\nRengi",
            app.doc.page_setup.page_color.is_some(),
        );
        if pc_resp.clicked() {
            toggle_popup(app, ActivePopup::PageColorPicker, pc_resp.rect.left_bottom());
        }
        let pb_resp = big_ribbon_btn(
            ui,
            pal,
            IconKind::Margins,
            "Sayfa\nKenarlığı",
            app.doc.page_setup.page_border != PageBorderStyle::None,
        );
        if pb_resp.clicked() {
            toggle_popup(app, ActivePopup::PageBorderPicker, pb_resp.rect.left_bottom());
        }
        if big_ribbon_btn(ui, pal, IconKind::Template, "Kapak\nSayfası", false).clicked() {
            app.snapshot_before_edit();
            let title = app.doc.title.clone();
            let author = app.settings.author_name.clone();
            app.doc
                .insert_cover_page(&title, "Anvil Office Suite Belgesi", &author);
            app.active_block = 0;
            app.scroll_to_block = Some(0);
            app.status_message = "Kapak sayfası belge başına eklendi.".to_string();
        }
    });
    ribbon_group(ui, pal, "Uygulama Teması", |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for &mode in crate::theme::ThemeMode::ALL {
                let active = app.settings.theme == mode;
                if small_ribbon_row_btn(ui, pal, mode.label_tr(), active).clicked() {
                    app.settings.theme = mode;
                    app.settings.save();
                }
            }
        });
    });
    ribbon_group(ui, pal, "Belge Yazı Tipi", |ui| {
        ui.horizontal(|ui| {
            for &(label, font) in &[
                ("Office (Calibri)", "Calibri"),
                ("Modern (Segoe UI)", "Segoe UI"),
                ("Akademik (Times)", "Times New Roman"),
                ("Klasik (Georgia)", "Georgia"),
            ] {
                let active = app.doc.default_font.eq_ignore_ascii_case(font);
                if small_ribbon_row_btn(ui, pal, label, active).clicked() {
                    app.snapshot_before_edit();
                    app.doc.default_font = font.to_string();
                    for b in &mut app.doc.blocks {
                        if let anvilwrite_core::Block::Paragraph(p) = b {
                            if p.style != ParagraphStyle::Code {
                                p.apply_style_all(|st| st.font_family = font.to_string());
                            }
                        }
                    }
                    app.status_message = format!("Belge yazı tipi güncellendi: {}", font);
                }
            }
        });
    });
}

fn draw_layout_ribbon(app: &mut AnvilWriteApp, ui: &mut Ui, pal: &WordPalette) {
    ribbon_group(ui, pal, "Sayfa Yapısı", |ui| {
        let m_resp = big_ribbon_btn(
            ui,
            pal,
            IconKind::Margins,
            &format!("Kenar\n({})", app.doc.page_setup.margins.preset_label()),
            app.active_popup == ActivePopup::MarginsPicker,
        );
        if m_resp.clicked() {
            toggle_popup(app, ActivePopup::MarginsPicker, m_resp.rect.left_bottom());
        }

        let o_label = format!("Yön\n({})", app.doc.page_setup.orientation.label_tr());
        if big_ribbon_btn(ui, pal, IconKind::Orientation, &o_label, false).clicked() {
            app.snapshot_before_edit();
            app.doc.page_setup.orientation = match app.doc.page_setup.orientation {
                Orientation::Portrait => Orientation::Landscape,
                Orientation::Landscape => Orientation::Portrait,
            };
        }

        let s_resp = big_ribbon_btn(
            ui,
            pal,
            IconKind::PageSize,
            &format!("Boyut\n({:?})", app.doc.page_setup.size),
            app.active_popup == ActivePopup::PageSizePicker,
        );
        if s_resp.clicked() {
            toggle_popup(app, ActivePopup::PageSizePicker, s_resp.rect.left_bottom());
        }
    });

    ribbon_group(ui, pal, "Sütunlar", |ui| {
        ui.horizontal(|ui| {
            for (lbl, cols) in [("1 Sütun", 1u8), ("2 Sütun", 2u8), ("3 Sütun", 3u8)] {
                if small_ribbon_row_btn(ui, pal, lbl, app.doc.page_setup.column_count == cols).clicked() {
                    app.snapshot_before_edit();
                    app.doc.page_setup.column_count = cols;
                    app.status_message = format!("Sayfa düzeni {} sütun olarak ayarlandı.", cols);
                }
            }
        });
    });

    ribbon_group(ui, pal, "Paragraf Aralığı", |ui| {
        if let Some(p) = app
            .doc
            .blocks
            .get(app.active_block)
            .and_then(|b| b.as_paragraph())
        {
            let mut before = p.space_before_pt;
            let mut after = p.space_after_pt;
            let mut changed = false;
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Önce (pt):").font(regular_font(11.0)));
                    changed |= ui
                        .add(egui::DragValue::new(&mut before).range(0.0..=72.0).speed(1.0))
                        .changed();
                });
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Sonra (pt):").font(regular_font(11.0)));
                    changed |= ui
                        .add(egui::DragValue::new(&mut after).range(0.0..=72.0).speed(1.0))
                        .changed();
                });
            });
            if changed {
                app.snapshot_before_edit();
                if let Some(pm) = app.doc.blocks[app.active_block].as_paragraph_mut() {
                    pm.space_before_pt = before;
                    pm.space_after_pt = after;
                }
            }
        }
    });
}

fn draw_references_ribbon(app: &mut AnvilWriteApp, ui: &mut Ui, pal: &WordPalette) {
    ribbon_group(ui, pal, "İçindekiler Tablosu", |ui| {
        if big_ribbon_btn(ui, pal, IconKind::Template, "İçindekiler\n(TOC)", false).clicked() {
            app.snapshot_before_edit();
            let n = app.doc.insert_or_update_toc();
            app.active_block = 0;
            app.scroll_to_block = Some(0);
            app.status_message = format!("İçindekiler tablosu güncellendi ({} başlık).", n);
        }
        if big_ribbon_btn(
            ui,
            pal,
            IconKind::NavPane,
            "Başlık\nGezgini",
            app.settings.show_navigation_pane,
        )
        .clicked()
        {
            app.settings.show_navigation_pane = !app.settings.show_navigation_pane;
            app.settings.save();
        }
    });
    ribbon_group(ui, pal, "Dipnot ve Yer İşareti", |ui| {
        if big_ribbon_btn(ui, pal, IconKind::WordCount, "Dipnot\nEkle", app.show_footnote_modal).clicked() {
            app.footnote_draft.clear();
            app.show_footnote_modal = true;
        }
        if big_ribbon_btn(ui, pal, IconKind::Hyperlink, "Yer\nİşareti", app.show_bookmark_modal).clicked() {
            app.bookmark_draft.clear();
            app.show_bookmark_modal = true;
        }
    });
    ribbon_group(ui, pal, "Hızlı Başlık Ekle", |ui| {
        ui.horizontal(|ui| {
            for &ps in &[
                ParagraphStyle::Heading1,
                ParagraphStyle::Heading2,
                ParagraphStyle::Heading3,
            ] {
                if small_ribbon_row_btn(ui, pal, ps.label_tr(), false).clicked() {
                    app.apply_paragraph_named_style(ps);
                }
            }
        });
    });
}

fn draw_review_ribbon(app: &mut AnvilWriteApp, ui: &mut Ui, pal: &WordPalette) {
    ribbon_group(ui, pal, "Yorumlar", |ui| {
        if big_ribbon_btn(ui, pal, IconKind::NewDoc, "Yeni\nYorum", app.show_comment_modal).clicked() {
            app.comment_draft.clear();
            app.show_comment_modal = true;
        }
        if big_ribbon_btn(
            ui,
            pal,
            IconKind::NavPane,
            &format!("Panel\n({})", app.doc.comments.len() + app.doc.tracked_changes.len()),
            app.show_review_panel,
        )
        .clicked()
        {
            app.show_review_panel = !app.show_review_panel;
        }
    });
    ribbon_group(ui, pal, "Değişiklikleri İzle", |ui| {
        if big_ribbon_btn(
            ui,
            pal,
            IconKind::Replace,
            if app.doc.track_changes_enabled { "İzleme:\nAÇIK" } else { "İzleme:\nKapalı" },
            app.doc.track_changes_enabled,
        )
        .clicked()
        {
            app.doc.track_changes_enabled = !app.doc.track_changes_enabled;
            if app.doc.track_changes_enabled {
                app.show_review_panel = true;
            }
            app.status_message = if app.doc.track_changes_enabled {
                "Değişiklikleri İzle etkinleştirildi.".to_string()
            } else {
                "Değişiklikleri İzle kapatıldı.".to_string()
            };
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            if small_ribbon_row_btn(ui, pal, "Tümünü Kabul Et", false).clicked() {
                app.snapshot_before_edit();
                app.doc.accept_all_tracked_changes();
                app.status_message = "Tüm izlenen değişiklikler kabul edildi.".to_string();
            }
            if small_ribbon_row_btn(ui, pal, "Tümünü Reddet", false).clicked() {
                app.snapshot_before_edit();
                app.doc.reject_all_tracked_changes();
                app.status_message = "Tüm izlenen değişiklikler geri alındı.".to_string();
            }
        });
    });
    ribbon_group(ui, pal, "Karşılaştır ve Say", |ui| {
        if big_ribbon_btn(ui, pal, IconKind::OpenFolder, "Belge\nKarşılaştır", app.show_diff_modal).clicked() {
            app.compare_with_file_dialog();
        }
        if big_ribbon_btn(ui, pal, IconKind::WordCount, "Sözcük\nSayımı", app.show_word_count).clicked() {
            app.show_word_count = true;
        }
    });
    ribbon_group(ui, pal, "Türkçe Harf", |ui| {
        ui.horizontal(|ui| {
            for &(label, mode) in &[
                ("BÜYÜK", CaseTransform::Uppercase),
                ("küçük", CaseTransform::Lowercase),
                ("Başlık", CaseTransform::TitleCase),
                ("Tümce", CaseTransform::SentenceCase),
            ] {
                if small_ribbon_row_btn(ui, pal, label, false).clicked() {
                    app.transform_active_case(mode);
                }
            }
        });
    });
}

fn draw_view_ribbon(app: &mut AnvilWriteApp, ui: &mut Ui, pal: &WordPalette) {
    ribbon_group(ui, pal, "Görünümler", |ui| {
        if big_ribbon_btn(ui, pal, IconKind::PageSize, "Odak Modu\n(F11)", app.focus_mode).clicked() {
            app.focus_mode = !app.focus_mode;
        }
        if big_ribbon_btn(ui, pal, IconKind::Table, "Bölünmüş\nGörünüm", app.split_view).clicked() {
            app.split_view = !app.split_view;
        }
    });
    ribbon_group(ui, pal, "Göster", |ui| {
        if big_ribbon_btn(ui, pal, IconKind::Ruler, "Cetvel", app.settings.show_ruler).clicked() {
            app.settings.show_ruler = !app.settings.show_ruler;
            app.settings.save();
        }
        if big_ribbon_btn(
            ui,
            pal,
            IconKind::NavPane,
            "Gezinti\nBölmesi",
            app.settings.show_navigation_pane,
        )
        .clicked()
        {
            app.settings.show_navigation_pane = !app.settings.show_navigation_pane;
            app.settings.save();
        }
        if big_ribbon_btn(
            ui,
            pal,
            IconKind::Pilcrow,
            "Biçim\nİşaretleri",
            app.settings.show_formatting_marks,
        )
        .clicked()
        {
            app.settings.show_formatting_marks = !app.settings.show_formatting_marks;
            app.settings.save();
        }
    });
    ribbon_group(ui, pal, "Yakınlaştır", |ui| {
        ui.horizontal(|ui| {
            for &(label, z) in &[("75%", 0.75), ("100%", 1.0), ("125%", 1.25), ("150%", 1.5)] {
                let active = (app.zoom - z).abs() < 0.03;
                if small_ribbon_row_btn(ui, pal, label, active).clicked() {
                    app.zoom = z;
                }
            }
        });
    });
}

/// Açılır Ribbon seçici pencereleri (Font, Boyut, Renkler, Satır Aralığı, Kenar Boşluğu vb.).
pub fn draw_active_popup(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if app.active_popup == ActivePopup::None {
        return;
    }
    let pal = app.palette();
    let screen = ctx.screen_rect();
    let popup_id = egui::Id::new("anvilwrite_ribbon_popup");

    let area_resp = egui::Area::new(popup_id)
        .order(egui::Order::Foreground)
        .fixed_pos(app.popup_anchor + Vec2::new(0.0, 4.0))
        .constrain_to(screen.shrink(8.0))
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style())
                .fill(pal.ribbon_card_bg)
                .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| match app.active_popup {
                    ActivePopup::FontPicker => {
                        ui.set_width(220.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut app.font_search)
                                .hint_text("Yazı tipi ara (177+ sistem fontu)...")
                                .desired_width(204.0),
                        );
                        ui.add_space(4.0);
                        let q = app.font_search.to_lowercase();
                        let cur_font = app.active_paragraph_style().font_family;
                        let names: Vec<String> = app
                            .font_mgr
                            .family_names
                            .iter()
                            .filter(|n| q.is_empty() || n.to_lowercase().contains(&q))
                            .cloned()
                            .collect();
                        let mut picked = None;
                        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                            for name in names {
                                let sel = name.eq_ignore_ascii_case(&cur_font);
                                if ui.selectable_label(sel, &name).clicked() {
                                    picked = Some(name);
                                }
                            }
                        });
                        if let Some(f) = picked {
                            app.mutate_active_paragraph_style(|st| st.font_family = f.clone());
                            app.active_popup = ActivePopup::None;
                        }
                    }
                    ActivePopup::FontSizePicker => {
                        ui.set_width(72.0);
                        let cur_sz = app.active_paragraph_style().font_size;
                        let mut picked = None;
                        egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                            for sz in [8, 9, 10, 11, 12, 14, 16, 18, 20, 22, 24, 28, 32, 36, 48, 72] {
                                let sel = (cur_sz - sz as f32).abs() < 0.4;
                                if ui.selectable_label(sel, format!("{}", sz)).clicked() {
                                    picked = Some(sz as f32);
                                }
                            }
                        });
                        if let Some(s) = picked {
                            app.mutate_active_paragraph_style(|st| st.font_size = s);
                            app.active_popup = ActivePopup::None;
                        }
                    }
                    ActivePopup::TextColorPicker => {
                        ui.label(egui::RichText::new("Yazı Tipi Rengi").font(bold_font(11.5)));
                        ui.add_space(4.0);
                        if ui.button("Otomatik (Varsayılan)").clicked() {
                            app.mutate_active_paragraph_style(|st| st.color = None);
                            app.active_popup = ActivePopup::None;
                        }
                        ui.add_space(4.0);
                        if let Some(col) = draw_color_grid(ui) {
                            app.mutate_active_paragraph_style(|st| st.color = Some(col));
                            app.active_popup = ActivePopup::None;
                        }
                    }
                    ActivePopup::HighlightPicker => {
                        ui.label(egui::RichText::new("Metin Vurgu Rengi").font(bold_font(11.5)));
                        ui.add_space(4.0);
                        if ui.button("Vurgu Yok").clicked() {
                            app.mutate_active_paragraph_style(|st| st.highlight = None);
                            app.active_popup = ActivePopup::None;
                        }
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.set_max_width(180.0);
                            for &(name, col) in HIGHLIGHT_PALETTE {
                                let (r, resp) =
                                    ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                                ui.painter().rect_filled(r, CornerRadius::same(4), rgb_to_c32(col));
                                ui.painter().rect_stroke(
                                    r,
                                    CornerRadius::same(4),
                                    Stroke::new(1.0_f32, pal.ribbon_border),
                                    egui::StrokeKind::Inside,
                                );
                                if resp.on_hover_text(name).clicked() {
                                    app.mutate_active_paragraph_style(|st| st.highlight = Some(col));
                                    app.active_popup = ActivePopup::None;
                                }
                            }
                        });
                    }
                    ActivePopup::ShadingPicker => {
                        ui.label(egui::RichText::new("Paragraf Gölgelendirme").font(bold_font(11.5)));
                        ui.add_space(4.0);
                        if ui.button("Dolgu Yok").clicked() {
                            if let Some(anvilwrite_core::Block::Paragraph(_)) =
                                app.doc.blocks.get(app.active_block)
                            {
                                app.snapshot_before_edit();
                                if let Some(p) =
                                    app.doc.blocks[app.active_block].as_paragraph_mut()
                                {
                                    p.shading = None;
                                }
                            }
                            app.active_popup = ActivePopup::None;
                        }
                        ui.add_space(4.0);
                        if let Some(col) = draw_color_grid(ui) {
                            if let Some(anvilwrite_core::Block::Paragraph(_)) =
                                app.doc.blocks.get(app.active_block)
                            {
                                app.snapshot_before_edit();
                                if let Some(p) =
                                    app.doc.blocks[app.active_block].as_paragraph_mut()
                                {
                                    p.shading = Some(col);
                                }
                            }
                            app.active_popup = ActivePopup::None;
                        }
                    }
                    ActivePopup::LineSpacingPicker => {
                        ui.label(egui::RichText::new("Satır Aralığı").font(bold_font(11.5)));
                        for &(label, val) in &[
                            ("1.0 (Tek)", 1.0),
                            ("1.15 (Word Varsayılan)", 1.15),
                            ("1.5", 1.5),
                            ("2.0 (Çift)", 2.0),
                            ("2.5", 2.5),
                        ] {
                            if ui.button(label).clicked() {
                                if let Some(anvilwrite_core::Block::Paragraph(_)) =
                                    app.doc.blocks.get(app.active_block)
                                {
                                    app.snapshot_before_edit();
                                    if let Some(p) =
                                        app.doc.blocks[app.active_block].as_paragraph_mut()
                                    {
                                        p.line_spacing = val;
                                    }
                                }
                                app.active_popup = ActivePopup::None;
                            }
                        }
                    }
                    ActivePopup::CasePicker => {
                        ui.label(egui::RichText::new("Harf Dönüştür (TR)").font(bold_font(11.5)));
                        for &(label, mode) in &[
                            ("Tümce düzeni.", CaseTransform::SentenceCase),
                            ("tümü küçük harf", CaseTransform::Lowercase),
                            ("TÜMÜ BÜYÜK HARF", CaseTransform::Uppercase),
                            ("Her Sözcüğü Büyük Harfe Çevir", CaseTransform::TitleCase),
                            ("bÜYÜK/kÜÇÜK dÖNÜŞTÜR", CaseTransform::ToggleCase),
                        ] {
                            if ui.button(label).clicked() {
                                app.transform_active_case(mode);
                                app.active_popup = ActivePopup::None;
                            }
                        }
                    }
                    ActivePopup::MarginsPicker => {
                        ui.label(egui::RichText::new("Kenar Boşlukları").font(bold_font(11.5)));
                        for &(label, m) in &[
                            ("Normal (2.54 cm)", PageMargins::normal()),
                            ("Dar (1.27 cm)", PageMargins::narrow()),
                            ("Orta (2.54 / 1.91 cm)", PageMargins::moderate()),
                            ("Geniş (2.54 / 5.08 cm)", PageMargins::wide()),
                        ] {
                            if ui.button(label).clicked() {
                                app.snapshot_before_edit();
                                app.doc.page_setup.margins = m;
                                app.active_popup = ActivePopup::None;
                            }
                        }
                    }
                    ActivePopup::PageSizePicker => {
                        ui.label(egui::RichText::new("Sayfa Boyutu").font(bold_font(11.5)));
                        for &sz in PageSize::ALL {
                            if ui
                                .selectable_label(app.doc.page_setup.size == sz, sz.label_tr())
                                .clicked()
                            {
                                app.snapshot_before_edit();
                                app.doc.page_setup.size = sz;
                                app.active_popup = ActivePopup::None;
                            }
                        }
                    }
                    ActivePopup::TablePicker => {
                        ui.label(egui::RichText::new("Tablo Boyutu Seçin").font(bold_font(11.5)));
                        ui.add_space(4.0);
                        let mut hover_rc = (0usize, 0usize);
                        let mut clicked_rc = None;
                        for r in 1..=6 {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                for c in 1..=6 {
                                    let (rect, resp) =
                                        ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                                    if resp.hovered() {
                                        hover_rc = (r, c);
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if resp.clicked() {
                                        clicked_rc = Some((r, c));
                                    }
                                    let lit = resp.hovered();
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::same(3),
                                        if lit { pal.btn_active_bg } else { pal.input_bg },
                                    );
                                    ui.painter().rect_stroke(
                                        rect,
                                        CornerRadius::same(3),
                                        Stroke::new(
                                            1.0_f32,
                                            if lit { pal.word_blue_bright } else { pal.ribbon_border },
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                            });
                        }
                        if hover_rc.0 > 0 {
                            ui.label(
                                egui::RichText::new(format!("{} satır × {} sütun", hover_rc.0, hover_rc.1))
                                    .font(regular_font(10.8))
                                    .color(pal.word_blue_bright),
                            );
                        }
                        if let Some((r, c)) = clicked_rc {
                            app.snapshot_before_edit();
                            let tidx = app.doc.insert_table_after(app.active_block, r, c);
                            app.active_block = tidx;
                            app.active_popup = ActivePopup::None;
                            app.status_message = format!("{}×{} tablo eklendi.", r, c);
                        }
                    }
                    ActivePopup::SymbolPicker => {
                        ui.label(egui::RichText::new("Özel Simgeler ve Karakterler").font(bold_font(11.5)));
                        ui.add_space(4.0);
                        const SYMBOLS: &[&str] = &[
                            "₺", "€", "£", "$", "©", "®", "™", "§",
                            "±", "×", "÷", "≤", "≥", "≠", "≈", "∞",
                            "°", "‰", "→", "←", "↑", "↓", "↔", "⇒",
                            "•", "★", "✓", "✗", "…", "—", "«", "»",
                        ];
                        let mut picked = None;
                        for row in SYMBOLS.chunks(8) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                for &sym in row {
                                    if ui
                                        .add(
                                            egui::Button::new(egui::RichText::new(sym).font(bold_font(13.0)))
                                                .min_size(Vec2::splat(26.0)),
                                        )
                                        .clicked()
                                    {
                                        picked = Some(sym);
                                    }
                                }
                            });
                        }
                        if let Some(s) = picked {
                            app.insert_symbol(s);
                            app.active_popup = ActivePopup::None;
                        }
                    }
                    ActivePopup::PageColorPicker => {
                        ui.label(egui::RichText::new("Sayfa Arka Plan Rengi").font(bold_font(11.5)));
                        ui.add_space(4.0);
                        if ui.button("Varsayılan (Beyaz)").clicked() {
                            app.snapshot_before_edit();
                            app.doc.page_setup.page_color = None;
                            app.active_popup = ActivePopup::None;
                        }
                        ui.add_space(4.0);
                        if let Some(col) = draw_color_grid(ui) {
                            app.snapshot_before_edit();
                            app.doc.page_setup.page_color = Some(col);
                            app.active_popup = ActivePopup::None;
                        }
                    }
                    ActivePopup::PageBorderPicker => {
                        ui.label(egui::RichText::new("Sayfa Kenarlığı").font(bold_font(11.5)));
                        for &st in &[
                            PageBorderStyle::None,
                            PageBorderStyle::Thin,
                            PageBorderStyle::Double,
                            PageBorderStyle::Accent,
                        ] {
                            if ui
                                .selectable_label(app.doc.page_setup.page_border == st, st.label_tr())
                                .clicked()
                            {
                                app.snapshot_before_edit();
                                app.doc.page_setup.page_border = st;
                                app.active_popup = ActivePopup::None;
                            }
                        }
                        ui.separator();
                        ui.label(egui::RichText::new("Kenarlık Rengi").font(regular_font(10.5)));
                        if let Some(col) = draw_color_grid(ui) {
                            app.snapshot_before_edit();
                            app.doc.page_setup.page_border_color = col;
                            if app.doc.page_setup.page_border == PageBorderStyle::None {
                                app.doc.page_setup.page_border = PageBorderStyle::Thin;
                            }
                            app.active_popup = ActivePopup::None;
                        }
                    }
                    ActivePopup::None => {}
                });
        });

    // Dışarı tıklanırsa açılır pencereyi kapat
    if ctx.input(|i| i.pointer.primary_clicked()) {
        if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
            if !area_resp.response.rect.contains(pos) && pos.y > 124.0 {
                app.active_popup = ActivePopup::None;
            }
        }
    }
}

fn draw_color_grid(ui: &mut Ui) -> Option<anvilwrite_core::ColorRgb> {
    let mut picked = None;
    for row in OFFICE_COLOR_PALETTE {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for &col in *row {
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(19.0), Sense::click());
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(3), rgb_to_c32(col));
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(3),
                    Stroke::new(
                        if resp.hovered() { 1.5_f32 } else { 0.8_f32 },
                        if resp.hovered() {
                            Color32::from_rgb(24, 90, 189)
                        } else {
                            Color32::from_gray(120)
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
                if resp.clicked() {
                    picked = Some(col);
                }
            }
        });
    }
    picked
}

fn toggle_popup(app: &mut AnvilWriteApp, kind: ActivePopup, anchor: Pos2) {
    if app.active_popup == kind {
        app.active_popup = ActivePopup::None;
    } else {
        app.active_popup = kind;
        app.popup_anchor = anchor;
    }
}

fn top_icon_btn(
    ui: &mut Ui,
    kind: IconKind,
    color: Color32,
    accent: Color32,
    tooltip: &str,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(5),
            Color32::from_rgba_unmultiplied(255, 255, 255, 30),
        );
    }
    paint_icon(ui.painter(), rect.shrink(4.0), kind, color, accent);
    resp.on_hover_text(tooltip)
}

fn pill_btn(ui: &mut Ui, text: &str, fill: Color32, text_col: Color32) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), bold_font(11.0), text_col);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(galley.size().x + 18.0, 24.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().rect_filled(rect, CornerRadius::same(12), fill);
    let pos = Pos2::new(
        (rect.center().x - galley.size().x * 0.5).round(),
        (rect.center().y - galley.size().y * 0.5).round(),
    );
    ui.painter().galley(pos, galley, text_col);
    resp
}

fn ribbon_group(ui: &mut Ui, pal: &WordPalette, title: &str, content: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            content(ui);
        });
        ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(title)
                    .font(regular_font(9.8))
                    .color(pal.ribbon_group_label),
            );
        });
    });
    let (div_r, _) = ui.allocate_exact_size(Vec2::new(2.0, 62.0), Sense::hover());
    ui.painter().line_segment(
        [
            Pos2::new(div_r.center().x, div_r.min.y + 4.0),
            Pos2::new(div_r.center().x, div_r.max.y - 4.0),
        ],
        Stroke::new(1.0_f32, pal.ribbon_divider),
    );
}

fn big_ribbon_btn(
    ui: &mut Ui,
    pal: &WordPalette,
    kind: IconKind,
    label: &str,
    active: bool,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(56.0, 52.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), pal.btn_active_bg);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.0_f32, pal.word_blue_bright),
            egui::StrokeKind::Inside,
        );
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), pal.btn_hover_bg);
    }
    let icon_r = Rect::from_center_size(Pos2::new(rect.center().x, rect.min.y + 15.0), Vec2::splat(20.0));
    paint_icon(ui.painter(), icon_r, kind, pal.icon_stroke, pal.word_blue_bright);
    let galley = ui.painter().layout(
        label.to_string(),
        regular_font(10.0),
        pal.text_primary,
        rect.width() - 4.0,
    );
    let pos = Pos2::new(
        (rect.center().x - galley.size().x * 0.5).round(),
        (rect.min.y + 27.0).round(),
    );
    ui.painter().galley(pos, galley, pal.text_primary);
    resp
}

fn small_icon_text_btn(
    ui: &mut Ui,
    pal: &WordPalette,
    kind: IconKind,
    label: &str,
    active: bool,
) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), regular_font(10.8), pal.text_primary);
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(galley.size().x + 26.0, 18.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), pal.btn_active_bg);
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), pal.btn_hover_bg);
    }
    let icon_r = Rect::from_center_size(Pos2::new(rect.min.x + 11.0, rect.center().y), Vec2::splat(13.0));
    paint_icon(ui.painter(), icon_r, kind, pal.icon_stroke, pal.word_blue_bright);
    let pos = Pos2::new(
        (rect.min.x + 21.0).round(),
        (rect.center().y - galley.size().y * 0.5).round(),
    );
    ui.painter().galley(pos, galley, pal.text_primary);
    resp
}

fn small_ribbon_row_btn(ui: &mut Ui, pal: &WordPalette, label: &str, active: bool) -> Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        if active { bold_font(11.0) } else { regular_font(11.0) },
        pal.text_primary,
    );
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(galley.size().x + 14.0, 24.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), pal.btn_active_bg);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(5),
            Stroke::new(1.0_f32, pal.word_blue_bright),
            egui::StrokeKind::Inside,
        );
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), pal.btn_hover_bg);
    }
    let pos = Pos2::new(
        (rect.center().x - galley.size().x * 0.5).round(),
        (rect.center().y - galley.size().y * 0.5).round(),
    );
    ui.painter().galley(pos, galley, pal.text_primary);
    resp
}

fn dropdown_chip(ui: &mut Ui, pal: &WordPalette, label: &str, width: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 23.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter()
        .rect_filled(rect, CornerRadius::same(4), pal.input_bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(
            1.0_f32,
            if resp.hovered() {
                pal.word_blue_bright
            } else {
                pal.input_border
            },
        ),
        egui::StrokeKind::Inside,
    );
    let clip = ui.painter().with_clip_rect(Rect::from_min_max(
        Pos2::new(rect.min.x + 5.0, rect.min.y),
        Pos2::new(rect.max.x - 16.0, rect.max.y),
    ));
    let galley = clip.layout_no_wrap(label.to_string(), regular_font(11.0), pal.text_primary);
    clip.galley(
        Pos2::new(rect.min.x + 6.0, (rect.center().y - galley.size().y * 0.5).round()),
        galley,
        pal.text_primary,
    );
    paint_chevron_down(ui.painter(), Pos2::new(rect.max.x - 9.0, rect.center().y), pal.text_muted);
    resp
}

fn fmt_toggle_btn(
    ui: &mut Ui,
    pal: &WordPalette,
    label: &str,
    active: bool,
    tooltip: &str,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(24.0, 23.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), pal.btn_active_bg);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, pal.word_blue_bright),
            egui::StrokeKind::Inside,
        );
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), pal.btn_hover_bg);
    }
    let font = if label == "K" {
        bold_font(11.5)
    } else {
        regular_font(11.0)
    };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, pal.text_primary);
    let pos = Pos2::new(
        (rect.center().x - galley.size().x * 0.5).round(),
        (rect.center().y - galley.size().y * 0.5).round(),
    );
    ui.painter().galley(pos, galley, pal.text_primary);
    resp.on_hover_text(tooltip)
}

fn small_icon_btn(
    ui: &mut Ui,
    pal: &WordPalette,
    kind: IconKind,
    active: bool,
    tooltip: &str,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(24.0, 23.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), pal.btn_active_bg);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, pal.word_blue_bright),
            egui::StrokeKind::Inside,
        );
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), pal.btn_hover_bg);
    }
    paint_icon(ui.painter(), rect.shrink(4.0), kind, pal.icon_stroke, pal.word_blue_bright);
    resp.on_hover_text(tooltip)
}

fn color_swatch_btn(
    ui: &mut Ui,
    pal: &WordPalette,
    label: &str,
    bar_color: Color32,
    tooltip: &str,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(26.0, 23.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), pal.btn_hover_bg);
    }
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), bold_font(10.5), pal.text_primary);
    ui.painter().galley(
        Pos2::new(
            (rect.center().x - galley.size().x * 0.5).round(),
            (rect.min.y + 2.0).round(),
        ),
        galley,
        pal.text_primary,
    );
    let bar = Rect::from_min_max(
        Pos2::new(rect.min.x + 4.0, rect.max.y - 5.0),
        Pos2::new(rect.max.x - 4.0, rect.max.y - 2.0),
    );
    ui.painter().rect_filled(bar, CornerRadius::same(1), bar_color);
    resp.on_hover_text(tooltip)
}

fn style_gallery_card(
    ui: &mut Ui,
    pal: &WordPalette,
    ps: ParagraphStyle,
    active: bool,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(68.0, 48.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let bg = if active {
        pal.btn_active_bg
    } else if resp.hovered() {
        pal.btn_hover_bg
    } else {
        pal.input_bg
    };
    let border = if active {
        pal.word_blue_bright
    } else {
        pal.ribbon_border
    };
    ui.painter().rect_filled(rect, CornerRadius::same(5), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(if active { 1.4_f32 } else { 1.0_f32 }, border),
        egui::StrokeKind::Inside,
    );
    let preview_col = ps
        .default_color()
        .map(rgb_to_c32)
        .unwrap_or(pal.text_primary);
    let preview_font = FontId::new(
        (ps.default_font_size() * 0.72).clamp(10.0, 15.0),
        if ps.default_bold() {
            egui::FontFamily::Name("semibold".into())
        } else {
            egui::FontFamily::Proportional
        },
    );
    let g1 = ui
        .painter()
        .layout_no_wrap("AaBb".to_string(), preview_font, preview_col);
    ui.painter().galley(
        Pos2::new(
            (rect.center().x - g1.size().x * 0.5).round(),
            (rect.min.y + 7.0).round(),
        ),
        g1,
        preview_col,
    );
    let g2 = ui
        .painter()
        .layout_no_wrap(ps.label_tr().to_string(), regular_font(9.5), pal.text_muted);
    ui.painter().galley(
        Pos2::new(
            (rect.center().x - g2.size().x * 0.5).round(),
            (rect.max.y - 15.0).round(),
        ),
        g2,
        pal.text_muted,
    );
    resp
}
