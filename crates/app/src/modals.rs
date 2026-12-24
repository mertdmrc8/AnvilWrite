//! AnvilWrite Modalları: Bul & Değiştir, Sözcük Sayımı, Üst/Alt Bilgi, Köprü, Ayarlar (Ctrl+,), Güncelleme ve Kapanış Onayı.

use anvilwrite_core::{
    merge_all_rows_into_document, merge_document_for_row, Alignment, Block, CalloutKind,
    CitationStyle, ColorRgb, DiffLine, DocumentTemplate, MailMergeData, PageSize, ParagraphStyle,
    TextRun, TextStyle, Watermark,
};
use egui::{Align2, Color32, CornerRadius, Frame, Margin, Pos2, Rect, Sense, Stroke, Vec2};

use crate::app::{AnvilWriteApp, SettingsCategory, ViewMode};
use crate::icons::{paint_checkmark, paint_chevron_left, paint_chevron_right};
use crate::theme::{
    bold_font, fluent_danger_btn, fluent_primary_btn, fluent_secondary_btn, regular_font,
    ThemeMode, WordPalette,
};
use crate::updater::{self, CURRENT_VERSION};

pub fn draw_all_modals(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    app.telemetry.last_modal_rect = None;
    draw_find_replace_modal(app, ctx);
    draw_word_count_modal(app, ctx);
    draw_header_footer_modal(app, ctx);
    draw_hyperlink_modal(app, ctx);
    draw_templates_modal(app, ctx);
    draw_watermark_modal(app, ctx);
    draw_comment_modal(app, ctx);
    draw_footnote_modal(app, ctx);
    draw_endnote_modal(app, ctx);
    draw_citation_modal(app, ctx);
    draw_style_editor_modal(app, ctx);
    draw_spellcheck_modal(app, ctx);
    draw_mail_merge_modal(app, ctx);
    draw_doc_info_modal(app, ctx);
    draw_cross_ref_modal(app, ctx);
    draw_tell_me_palette(app, ctx);
    draw_shortcuts_modal(app, ctx);
    draw_bookmark_modal(app, ctx);
    draw_diff_modal(app, ctx);
    draw_password_modals(app, ctx);
    draw_print_modal(app, ctx);
    draw_settings_modal(app, ctx);
    draw_update_modal(app, ctx);
    draw_autorecover_modal(app, ctx);
    draw_close_confirm_modal(app, ctx);
}

/// Modal alt düğme çubuğu: sabit `34 px` yatay satır içinde sağa yaslar,
/// böylece pencere yüksekliği ASLA ekran boyuna gereksizce uzamaz!
fn modal_footer_row(ui: &mut egui::Ui, add_buttons: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.set_height(34.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add_buttons);
    });
}

fn draw_find_replace_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_find_replace {
        return;
    }
    let pal = app.palette();
    let mut open = true;
    egui::Window::new("Bul ve Değiştir (Ctrl+H)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::RIGHT_TOP, Vec2::new(-18.0, 134.0))
        .show(ctx, |ui| {
            ui.set_width(380.0);
            let mut changed = false;
            let mut trigger_next = false;
            egui::Grid::new("anvilwrite_find_grid")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Aranan:");
                    let fr = ui.add(egui::TextEdit::singleline(&mut app.find_query).desired_width(276.0));
                    changed |= fr.changed();
                    if fr.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        trigger_next = true;
                    }
                    ui.end_row();
                    ui.label("Yeni:");
                    ui.add(egui::TextEdit::singleline(&mut app.replace_query).desired_width(276.0));
                    ui.end_row();
                });
            ui.horizontal(|ui| {
                changed |= ui
                    .checkbox(&mut app.find_opts.match_case, "Büyük/küçük harf")
                    .changed();
                changed |= ui
                    .checkbox(&mut app.find_opts.whole_word, "Tam sözcük")
                    .changed();
            });
            if changed {
                app.refresh_search();
            }

            let count = app.search_matches.len();
            let info = if app.find_query.is_empty() {
                "Aramak istediğiniz metni yazın.".to_string()
            } else if count == 0 {
                "Eşleşme bulunamadı.".to_string()
            } else {
                format!("Eşleşme: {} / {}", app.active_match_idx + 1, count)
            };
            ui.label(
                egui::RichText::new(info)
                    .font(regular_font(11.5))
                    .color(pal.word_blue_bright),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if fluent_secondary_btn(ui, &pal, "Önceki").clicked() && count > 0 {
                    app.active_match_idx = (app.active_match_idx + count - 1) % count;
                    let b = app.search_matches[app.active_match_idx].block_index;
                    app.active_block = b;
                    app.scroll_to_block = Some(b);
                }
                if (fluent_secondary_btn(ui, &pal, "Sonraki").clicked() || trigger_next) && count > 0 {
                    app.active_match_idx = (app.active_match_idx + 1) % count;
                    let b = app.search_matches[app.active_match_idx].block_index;
                    app.active_block = b;
                    app.scroll_to_block = Some(b);
                }
                ui.add_enabled_ui(!app.doc.read_only && count > 0, |ui| {
                    if fluent_secondary_btn(ui, &pal, "Değiştir").clicked() {
                        let m = app.search_matches[app.active_match_idx];
                        app.snapshot_before_edit();
                        let rep = app.replace_query.clone();
                        app.doc.replace_match(m, &rep);
                        app.refresh_search();
                    }
                    if fluent_primary_btn(ui, &pal, "Tümünü Değiştir").clicked() {
                        app.snapshot_before_edit();
                        let q = app.find_query.clone();
                        let r = app.replace_query.clone();
                        let opts = app.find_opts.clone();
                        let n = app.doc.replace_all(&q, &r, &opts);
                        app.refresh_search();
                        app.status_message = format!("{} eşleşme değiştirildi.", n);
                    }
                });
            });
        });
    if !open {
        app.show_find_replace = false;
    }
}

fn draw_word_count_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_word_count {
        return;
    }
    let pal = app.palette();
    let st = app.stats;
    let mins = st.reading_time_secs / 60;
    let secs = st.reading_time_secs % 60;
    let mut open = true;
    let resp = egui::Window::new("Sözcük Sayımı ve Belge İstatistikleri")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(320.0);
            egui::Grid::new("wc_grid")
                .num_columns(2)
                .spacing([20.0, 8.0])
                .striped(true)
                .show(ui, |ui| {
                    for (k, v) in [
                        ("Sayfalar (tahmini)", format!("{}", st.estimated_pages)),
                        ("Sözcükler", format!("{}", st.words)),
                        ("Karakterler (boşluksuz)", format!("{}", st.chars_no_spaces)),
                        ("Karakterler (boşluklu)", format!("{}", st.chars_with_spaces)),
                        ("Paragraflar", format!("{}", st.paragraphs)),
                        ("Dolu Paragraflar", format!("{}", st.non_empty_paragraphs)),
                        ("Tahmini Okuma Süresi", format!("{} dk {} sn", mins, secs)),
                    ] {
                        ui.label(egui::RichText::new(k).font(regular_font(12.0)));
                        ui.label(egui::RichText::new(v).font(bold_font(12.5)).color(pal.word_blue_bright));
                        ui.end_row();
                    }
                });
            ui.add_space(10.0);
            modal_footer_row(ui, |ui| {
                if fluent_primary_btn(ui, &pal, "Kapat").clicked() {
                    app.show_word_count = false;
                }
            });
        });
    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    if !open {
        app.show_word_count = false;
    }
}

fn draw_header_footer_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_header_footer {
        return;
    }
    let pal = app.palette();
    let mut open = true;
    let resp = egui::Window::new("Üstbilgi ve Altbilgi Düzenle")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(380.0);
            let before_ps = app.doc.page_setup.clone();
            let mut changed = false;
            ui.label(egui::RichText::new("Üstbilgi Metni:").font(bold_font(11.5)));
            changed |= ui
                .add(
                    egui::TextEdit::singleline(&mut app.doc.page_setup.header_text)
                        .hint_text("Ör: Anvil Forge — Kurumsal Rapor")
                        .desired_width(360.0),
                )
                .changed();
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Altbilgi Metni:").font(bold_font(11.5)));
            changed |= ui
                .add(
                    egui::TextEdit::singleline(&mut app.doc.page_setup.footer_text)
                        .hint_text("Ör: Gizli Belge")
                        .desired_width(360.0),
                )
                .changed();
            ui.add_space(6.0);
            changed |= ui
                .checkbox(
                    &mut app.doc.page_setup.show_page_numbers,
                    "Altbilgide sayfa numarası göster",
                )
                .changed();
            changed |= ui
                .checkbox(
                    &mut app.doc.page_setup.different_first_page,
                    "İlk sayfada farklı üstbilgi/altbilgi (.docx uyumlu)",
                )
                .changed();
            if changed {
                let after_ps = std::mem::replace(&mut app.doc.page_setup, before_ps);
                app.snapshot_before_edit();
                app.doc.page_setup = after_ps;
            }
            ui.add_space(10.0);
            modal_footer_row(ui, |ui| {
                if fluent_primary_btn(ui, &pal, "Tamam").clicked() {
                    app.show_header_footer = false;
                }
            });
        });
    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    if !open {
        app.show_header_footer = false;
    }
}

fn draw_hyperlink_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_hyperlink {
        return;
    }
    let pal = app.palette();
    let mut open = true;
    let resp = egui::Window::new("Köprü (Bağlantı) Ekle")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label("Görünen Metin:");
            ui.add(
                egui::TextEdit::singleline(&mut app.hyperlink_label)
                    .hint_text("Ör: AnvilWrite GitHub")
                    .desired_width(340.0),
            );
            ui.add_space(6.0);
            ui.label("Adres (URL):");
            ui.add(
                egui::TextEdit::singleline(&mut app.hyperlink_url)
                    .hint_text("https://...")
                    .desired_width(340.0),
            );
            ui.add_space(10.0);
            modal_footer_row(ui, |ui| {
                if fluent_primary_btn(ui, &pal, "Ekle").clicked()
                    && !app.hyperlink_url.trim().is_empty()
                {
                    let url = app.hyperlink_url.trim().to_string();
                    let label = if app.hyperlink_label.trim().is_empty() {
                        url.clone()
                    } else {
                        app.hyperlink_label.trim().to_string()
                    };
                    if let Some(Block::Paragraph(_)) = app.doc.blocks.get(app.active_block) {
                        app.snapshot_before_edit();
                        let mut st = TextStyle::with_defaults(
                            app.doc.default_font.clone(),
                            app.doc.default_font_size,
                        );
                        st.underline = true;
                        st.hyperlink = Some(url);
                        if let Some(p) = app.doc.blocks[app.active_block].as_paragraph_mut() {
                            if p.is_empty() {
                                p.runs = vec![TextRun::new(label, st)];
                            } else {
                                p.runs.push(TextRun::new(format!(" {}", label), st));
                            }
                        }
                    }
                    app.hyperlink_url.clear();
                    app.hyperlink_label.clear();
                    app.show_hyperlink = false;
                }
                if fluent_secondary_btn(ui, &pal, "İptal").clicked() {
                    app.show_hyperlink = false;
                }
            });
        });
    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    if !open {
        app.show_hyperlink = false;
    }
}

fn draw_templates_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_templates {
        return;
    }
    let pal = app.palette();
    let mut open = true;
    let mut chosen = None;

    // Seçili şablonun gerçek belgesini yalnızca değiştiğinde üret ve önbellekle (sıfır kare başı yük!)
    let sel = app.selected_template;
    let needs_rebuild = app
        .template_preview_cache
        .as_ref()
        .map(|(cached_t, _)| *cached_t != sel)
        .unwrap_or(true);
    if needs_rebuild {
        let preview_doc = sel.build(&app.settings.default_font, &app.settings.author_name);
        app.template_preview_cache = Some((sel, preview_doc));
    }

    let resp = egui::Window::new("Hazır Belge Şablonları Galerisi")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(824.0);
            ui.label(
                egui::RichText::new(
                    "Bir şablon seçerek canlı A4 önizlemesini inceleyin; çift tıklayarak veya 'Bu Şablonla Oluştur' ile yeni sekmede açın:",
                )
                .font(regular_font(11.5))
                .color(pal.text_muted),
            );
            ui.add_space(8.0);

            ui.horizontal_top(|ui| {
                // SOL SÜTUN: 2×3 MS Word 365 Görsel A4 Küçük Resim (Thumbnail) Kartları
                ui.vertical(|ui| {
                    ui.set_width(422.0);
                    let all = DocumentTemplate::ALL;
                    for pair in all.chunks(2) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            for &tpl in pair {
                                let is_sel = app.selected_template == tpl;
                                let (card_rect, card_resp) = ui.allocate_exact_size(
                                    Vec2::new(204.0, 142.0),
                                    Sense::click(),
                                );
                                if card_resp.hovered() {
                                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                let p = ui.painter();
                                let bg = if is_sel {
                                    pal.btn_active_bg
                                } else if card_resp.hovered() {
                                    pal.btn_hover_bg
                                } else {
                                    pal.input_bg
                                };
                                let border = if is_sel {
                                    Stroke::new(1.8_f32, pal.word_blue_bright)
                                } else {
                                    Stroke::new(1.0_f32, pal.ribbon_border)
                                };
                                p.rect_filled(card_rect, CornerRadius::same(7), bg);
                                p.rect_stroke(
                                    card_rect,
                                    CornerRadius::same(7),
                                    border,
                                    egui::StrokeKind::Inside,
                                );

                                // Mini A4 Kağıt Önizlemesi (74 × 98 px — şablona özel gerçek mizanpaj!)
                                let paper_rect = Rect::from_center_size(
                                    Pos2::new(card_rect.center().x, card_rect.min.y + 58.0),
                                    Vec2::new(74.0, 98.0),
                                );
                                // Kağıt gölgesi
                                p.rect_filled(
                                    paper_rect.translate(Vec2::new(1.5, 2.0)),
                                    CornerRadius::same(2),
                                    Color32::from_black_alpha(if pal.dark { 75 } else { 28 }),
                                );
                                p.rect_filled(paper_rect, CornerRadius::same(2), Color32::WHITE);
                                p.rect_stroke(
                                    paper_rect,
                                    CornerRadius::same(2),
                                    Stroke::new(0.8_f32, Color32::from_rgb(196, 204, 216)),
                                    egui::StrokeKind::Inside,
                                );
                                paint_template_mini_thumb(p, paper_rect, tpl);

                                // Alt başlık (sıfır taşma, ortalı)
                                p.text(
                                    Pos2::new(card_rect.center().x, card_rect.max.y - 16.0),
                                    Align2::CENTER_CENTER,
                                    tpl.label_tr(),
                                    if is_sel { bold_font(11.4) } else { regular_font(11.2) },
                                    if is_sel { pal.word_blue_bright } else { pal.text_primary },
                                );

                                if card_resp.clicked() {
                                    app.selected_template = tpl;
                                }
                                if card_resp.double_clicked() {
                                    app.selected_template = tpl;
                                    chosen = Some(tpl);
                                }
                            }
                        });
                        ui.add_space(8.0);
                    }
                });

                ui.add_space(10.0);

                // SAĞ SÜTUN: Seçili Şablonun Canlı A4 Sayfa Önizlemesi & Detayları
                ui.vertical(|ui| {
                    ui.set_width(374.0);
                    let sel_tpl = app.selected_template;
                    let preview_doc_ref = app.template_preview_cache.as_ref().map(|(_, d)| d);
                    let (pages_cnt, words_cnt, has_tbl, has_bib) = preview_doc_ref
                        .map(|d| {
                            let (_, pg) = d.compute_block_page_map();
                            let st = d.compute_stats();
                            let tbl = d.blocks.iter().any(|b| matches!(b, Block::Table(_)));
                            let bib = !d.sources.is_empty();
                            (pg.max(1), st.words, tbl, bib)
                        })
                        .unwrap_or((1, 0, false, false));

                    ui.label(
                        egui::RichText::new(sel_tpl.label_tr())
                            .font(bold_font(14.0))
                            .color(pal.word_blue_bright),
                    );
                    ui.label(
                        egui::RichText::new(sel_tpl.desc_tr())
                            .font(regular_font(11.0))
                            .color(pal.text_muted),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(5.0, 3.0);
                        let mut badges = vec![
                            format!("{} Sayfa", pages_cnt),
                            format!("{} Sözcük", words_cnt),
                        ];
                        if has_tbl {
                            badges.push("Tablo".to_string());
                        }
                        if has_bib {
                            badges.push("APA 7 Kaynakça".to_string());
                        }
                        if sel_tpl == DocumentTemplate::AcademicArticle {
                            badges.push("Otomatik İçindekiler".to_string());
                        }
                        for b in badges {
                            Frame::new()
                                .fill(pal.btn_active_bg)
                                .stroke(Stroke::new(0.8_f32, pal.ribbon_border))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(7, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(b)
                                            .font(bold_font(9.8))
                                            .color(pal.word_blue_bright),
                                    );
                                });
                        }
                    });
                    ui.add_space(6.0);

                    // Gerçek Belge Bloklarından Canlı A4 Sayfa Önizleme Tuvali
                    Frame::new()
                        .fill(pal.canvas_bg)
                        .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(352.0);
                            ui.set_height(344.0);
                            egui::ScrollArea::vertical()
                                .id_salt(("anvilwrite_tpl_live_preview", sel_tpl as usize))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    if let Some(pdoc) = preview_doc_ref {
                                        draw_live_template_a4_preview(ui, pdoc);
                                    }
                                });
                        });
                });
            });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.set_height(34.0);
                ui.label(
                    egui::RichText::new("İpucu: Bir şablona çift tıklayarak anında yeni sekmede açabilirsiniz.")
                        .font(regular_font(10.8))
                        .color(pal.text_muted),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if fluent_primary_btn(ui, &pal, "Bu Şablonla Oluştur").clicked() {
                        chosen = Some(app.selected_template);
                    }
                    if fluent_secondary_btn(ui, &pal, "Kapat").clicked() {
                        app.show_templates = false;
                    }
                });
            });
        });

    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    if let Some(tpl) = chosen {
        app.open_template_tab(tpl);
        app.show_templates = false;
    }
    if !open {
        app.show_templates = false;
    }
}

/// Her şablon kartının içindeki mini A4 kağıdına şablona özgü vektör sayfa önizlemesi çizer.
fn paint_template_mini_thumb(p: &egui::Painter, r: Rect, tpl: DocumentTemplate) {
    let x0 = r.min.x + 8.0;
    let x1 = r.max.x - 8.0;
    let w = (x1 - x0).max(20.0);
    let y = r.min.y + 8.0;
    let ink = Color32::from_rgb(51, 65, 85);
    let muted = Color32::from_rgb(176, 186, 200);
    let soft = Color32::from_rgb(218, 226, 236);
    let blue = Color32::from_rgb(24, 90, 189);
    let navy = Color32::from_rgb(27, 54, 93);

    match tpl {
        DocumentTemplate::Blank => {
            // Temiz A4 kenar boşluğu köşeleri + mavi imleç çizgisi
            p.rect_stroke(
                r.shrink(8.0),
                CornerRadius::ZERO,
                Stroke::new(0.6_f32, soft),
                egui::StrokeKind::Inside,
            );
            p.line_segment(
                [Pos2::new(x0 + 3.0, y + 4.0), Pos2::new(x0 + 3.0, y + 14.0)],
                Stroke::new(1.4_f32, blue),
            );
        }
        DocumentTemplate::AcademicArticle => {
            // Akademik kapak / başlık + ÖZET + 1. Giriş + mini tablo
            p.rect_filled(Rect::from_min_size(Pos2::new(x0 + 6.0, y), Vec2::new(w - 12.0, 4.5)), CornerRadius::same(1), navy);
            p.rect_filled(Rect::from_min_size(Pos2::new(x0 + 14.0, y + 7.5), Vec2::new(w - 28.0, 2.5)), CornerRadius::same(1), muted);
            p.line_segment([Pos2::new(x0, y + 14.0), Pos2::new(x1, y + 14.0)], Stroke::new(0.8_f32, blue));
            p.rect_filled(Rect::from_min_size(Pos2::new(x0 + 18.0, y + 18.0), Vec2::new(w - 36.0, 3.0)), CornerRadius::same(1), blue);
            for i in 0..3 {
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(x0, y + 24.0 + i as f32 * 5.0), Vec2::new(w, 2.2)),
                    CornerRadius::same(1),
                    muted,
                );
            }
            p.rect_filled(Rect::from_min_size(Pos2::new(x0, y + 43.0), Vec2::new(w * 0.52, 3.2)), CornerRadius::same(1), blue);
            for i in 0..2 {
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(x0, y + 49.0 + i as f32 * 4.5), Vec2::new(w, 2.2)),
                    CornerRadius::same(1),
                    muted,
                );
            }
            // Mini akademik tablo
            let tbl_r = Rect::from_min_size(Pos2::new(x0, y + 61.0), Vec2::new(w, 16.0));
            p.rect_filled(Rect::from_min_size(tbl_r.min, Vec2::new(w, 5.0)), CornerRadius::ZERO, Color32::from_rgb(228, 238, 250));
            p.rect_stroke(tbl_r, CornerRadius::ZERO, Stroke::new(0.6_f32, muted), egui::StrokeKind::Inside);
            p.line_segment([Pos2::new(tbl_r.center().x, tbl_r.min.y), Pos2::new(tbl_r.center().x, tbl_r.max.y)], Stroke::new(0.5_f32, muted));
            p.rect_filled(Rect::from_min_size(Pos2::new(r.center().x - 6.0, r.max.y - 7.0), Vec2::new(12.0, 2.0)), CornerRadius::same(1), soft);
        }
        DocumentTemplate::Petition => {
            // Resmi Dilekçe: ortalı kurum başlığı + sağ tarih + girintili paragraflar + sağ imza
            p.rect_filled(Rect::from_min_size(Pos2::new(x0 + 8.0, y + 2.0), Vec2::new(w - 16.0, 3.5)), CornerRadius::same(1), ink);
            p.rect_filled(Rect::from_min_size(Pos2::new(x1 - 18.0, y + 10.0), Vec2::new(18.0, 2.2)), CornerRadius::same(1), muted);
            for row in 0..5 {
                let indent = if row == 0 || row == 3 { 8.0 } else { 0.0 };
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(x0 + indent, y + 20.0 + row as f32 * 6.0), Vec2::new(w - indent, 2.3)),
                    CornerRadius::same(1),
                    muted,
                );
            }
            // Sağ alt imza + sol alt iletişim
            p.rect_filled(Rect::from_min_size(Pos2::new(x1 - 22.0, y + 58.0), Vec2::new(22.0, 2.5)), CornerRadius::same(1), ink);
            p.rect_filled(Rect::from_min_size(Pos2::new(x1 - 18.0, y + 63.0), Vec2::new(18.0, 2.0)), CornerRadius::same(1), muted);
            p.rect_filled(Rect::from_min_size(Pos2::new(x0, y + 73.0), Vec2::new(24.0, 2.0)), CornerRadius::same(1), soft);
            p.rect_filled(Rect::from_min_size(Pos2::new(x0, y + 77.0), Vec2::new(20.0, 2.0)), CornerRadius::same(1), soft);
        }
        DocumentTemplate::Resume => {
            // Modern CV: üst mavi şerit + isim + bölümler ve madde işaretleri
            p.rect_filled(
                Rect::from_min_size(r.min, Vec2::new(r.width(), 19.0)),
                CornerRadius { nw: 2, ne: 2, sw: 0, se: 0 },
                blue,
            );
            p.rect_filled(Rect::from_min_size(Pos2::new(x0, r.min.y + 5.0), Vec2::new(w * 0.62, 4.0)), CornerRadius::same(1), Color32::WHITE);
            p.rect_filled(Rect::from_min_size(Pos2::new(x0, r.min.y + 11.5), Vec2::new(w * 0.48, 2.0)), CornerRadius::same(1), Color32::from_rgb(196, 222, 255));
            let mut cy = r.min.y + 25.0;
            for _ in 0..3 {
                p.rect_filled(Rect::from_min_size(Pos2::new(x0, cy), Vec2::new(w * 0.42, 3.0)), CornerRadius::same(1), blue);
                p.line_segment([Pos2::new(x0, cy + 4.5), Pos2::new(x1, cy + 4.5)], Stroke::new(0.6_f32, soft));
                for b in 0..2 {
                    p.circle_filled(Pos2::new(x0 + 2.0, cy + 9.0 + b as f32 * 5.5), 1.3, ink);
                    p.rect_filled(Rect::from_min_size(Pos2::new(x0 + 6.0, cy + 8.0 + b as f32 * 5.5), Vec2::new(w - 8.0, 2.2)), CornerRadius::same(1), muted);
                }
                cy += 22.0;
            }
        }
        DocumentTemplate::MeetingMinutes => {
            // Toplantı Tutanağı: başlık + bilgi kutusu + karar tablosu
            p.rect_filled(Rect::from_min_size(Pos2::new(x0, y), Vec2::new(w * 0.68, 4.2)), CornerRadius::same(1), navy);
            p.rect_filled(Rect::from_min_size(Pos2::new(x0, y + 8.0), Vec2::new(w, 14.0)), CornerRadius::same(2), Color32::from_rgb(241, 245, 249));
            p.rect_filled(Rect::from_min_size(Pos2::new(x0 + 3.0, y + 11.0), Vec2::new(w * 0.55, 2.2)), CornerRadius::same(1), muted);
            p.rect_filled(Rect::from_min_size(Pos2::new(x0 + 3.0, y + 16.0), Vec2::new(w * 0.72, 2.2)), CornerRadius::same(1), muted);
            for i in 0..3 {
                p.circle_filled(Pos2::new(x0 + 2.0, y + 29.0 + i as f32 * 6.0), 1.3, blue);
                p.rect_filled(Rect::from_min_size(Pos2::new(x0 + 6.0, y + 28.0 + i as f32 * 6.0), Vec2::new(w - 8.0, 2.2)), CornerRadius::same(1), muted);
            }
            let tbl_r = Rect::from_min_size(Pos2::new(x0, y + 48.0), Vec2::new(w, 28.0));
            p.rect_filled(Rect::from_min_size(tbl_r.min, Vec2::new(w, 7.0)), CornerRadius::ZERO, blue);
            p.rect_stroke(tbl_r, CornerRadius::ZERO, Stroke::new(0.7_f32, muted), egui::StrokeKind::Inside);
            for r_i in 1..3 {
                let ry = tbl_r.min.y + 7.0 + r_i as f32 * 7.0;
                p.line_segment([Pos2::new(tbl_r.min.x, ry), Pos2::new(tbl_r.max.x, ry)], Stroke::new(0.5_f32, soft));
            }
        }
        DocumentTemplate::CorporateReport => {
            // Kurumsal Rapor: lacivert kapak bandı + KPI vurgusu + özet tablo
            p.rect_filled(
                Rect::from_min_size(r.min, Vec2::new(r.width(), 22.0)),
                CornerRadius { nw: 2, ne: 2, sw: 0, se: 0 },
                navy,
            );
            p.rect_filled(Rect::from_min_size(Pos2::new(x0, r.min.y + 7.0), Vec2::new(w * 0.76, 4.2)), CornerRadius::same(1), Color32::WHITE);
            p.rect_filled(Rect::from_min_size(Pos2::new(x0, r.min.y + 14.0), Vec2::new(w * 0.44, 2.0)), CornerRadius::same(1), Color32::from_rgb(147, 197, 253));
            // Vurgu kutusu
            p.rect_filled(Rect::from_min_size(Pos2::new(x0, r.min.y + 28.0), Vec2::new(w, 12.0)), CornerRadius::same(2), Color32::from_rgb(236, 243, 252));
            p.rect_filled(Rect::from_min_size(Pos2::new(x0, r.min.y + 28.0), Vec2::new(2.5, 12.0)), CornerRadius::same(1), blue);
            for i in 0..3 {
                p.rect_filled(Rect::from_min_size(Pos2::new(x0, r.min.y + 45.0 + i as f32 * 5.0), Vec2::new(w, 2.2)), CornerRadius::same(1), muted);
            }
            let tbl_r = Rect::from_min_size(Pos2::new(x0, r.min.y + 64.0), Vec2::new(w, 22.0));
            p.rect_filled(Rect::from_min_size(tbl_r.min, Vec2::new(w, 6.0)), CornerRadius::ZERO, Color32::from_rgb(219, 234, 254));
            p.rect_stroke(tbl_r, CornerRadius::ZERO, Stroke::new(0.7_f32, muted), egui::StrokeKind::Inside);
        }
    }
}

/// Sağ önizleme bölmesinde seçili şablonun GERÇEK `Document` içeriğini ölçekli beyaz A4 kağıdında gösterir.
fn draw_live_template_a4_preview(ui: &mut egui::Ui, doc: &anvilwrite_core::Document) {
    let paper_w = 320.0;
    let paper_bg = doc
        .page_setup
        .page_color
        .map(|c| Color32::from_rgb(c.r, c.g, c.b))
        .unwrap_or(Color32::WHITE);
    let ink = Color32::from_rgb(24, 28, 36);
    let muted = Color32::from_rgb(100, 116, 139);

    ui.vertical_centered(|ui| {
        Frame::new()
            .fill(paper_bg)
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(196, 204, 216)))
            .shadow(egui::Shadow {
                offset: [0, 3],
                blur: 10,
                spread: 0,
                color: Color32::from_black_alpha(38),
            })
            .inner_margin(Margin::symmetric(18, 16))
            .show(ui, |ui| {
                ui.set_width(paper_w - 36.0);
                ui.set_min_height(310.0);

                if !doc.page_setup.header_text.trim().is_empty() {
                    ui.with_layout(egui::Layout::top_down(egui::Align::RIGHT), |ui| {
                        ui.label(
                            egui::RichText::new(doc.page_setup.header_text.trim())
                                .font(regular_font(7.8))
                                .color(muted),
                        );
                    });
                    ui.add_space(4.0);
                }

                let mut page_num = 1usize;
                let max_blocks = 34usize;
                for (idx, block) in doc.blocks.iter().take(max_blocks).enumerate() {
                    match block {
                        Block::PageBreak => {
                            page_num += 1;
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(format!("——————  Sayfa {}  ——————", page_num))
                                    .font(regular_font(7.5))
                                    .color(Color32::from_rgb(148, 163, 184)),
                            );
                            ui.add_space(6.0);
                        }
                        Block::HorizontalRule => {
                            let (hr_r, _) =
                                ui.allocate_exact_size(Vec2::new(paper_w - 40.0, 6.0), Sense::hover());
                            ui.painter().line_segment(
                                [
                                    Pos2::new(hr_r.min.x, hr_r.center().y),
                                    Pos2::new(hr_r.max.x, hr_r.center().y),
                                ],
                                Stroke::new(0.8_f32, Color32::from_rgb(203, 213, 225)),
                            );
                        }
                        Block::Paragraph(p) => {
                            let raw = p.plain_text();
                            if raw.trim().is_empty() && doc.blocks.len() == 1 {
                                ui.add_space(12.0);
                                ui.label(
                                    egui::RichText::new("Temiz A4 sayfası — doğrudan yazmaya başlayabilirsiniz.")
                                        .font(regular_font(9.2))
                                        .color(muted),
                                );
                                continue;
                            }
                            if raw.trim().is_empty() {
                                ui.add_space(4.0);
                                continue;
                            }
                            let st = p.primary_style();
                            let sz = (st.font_size * 0.68).clamp(7.8, 15.0);
                            let font = if st.bold { bold_font(sz) } else { regular_font(sz) };
                            let col = st
                                .color
                                .map(|c| Color32::from_rgb(c.r, c.g, c.b))
                                .unwrap_or(ink);
                            let hp = doc.heading_number_prefix(idx);
                            let bullet = match p.list_kind {
                                anvilwrite_core::ListKind::Bullet => "• ",
                                anvilwrite_core::ListKind::Numbered => "1. ",
                                anvilwrite_core::ListKind::None => "",
                            };
                            let display_txt = if !hp.is_empty() && !raw.trim_start().starts_with(hp.trim()) {
                                format!("{}{}{}", bullet, hp, raw)
                            } else {
                                format!("{}{}", bullet, raw)
                            };
                            let preview_txt = if display_txt.chars().count() > 160 {
                                format!("{}…", display_txt.chars().take(158).collect::<String>())
                            } else {
                                display_txt
                            };
                            let align = match p.alignment {
                                Alignment::Center => egui::Align::Center,
                                Alignment::Right => egui::Align::RIGHT,
                                Alignment::Left | Alignment::Justify => egui::Align::LEFT,
                            };
                            let shd = p
                                .shading
                                .map(|c| Color32::from_rgb(c.r, c.g, c.b))
                                .unwrap_or(Color32::TRANSPARENT);
                            Frame::new()
                                .fill(shd)
                                .corner_radius(CornerRadius::same(2))
                                .inner_margin(if p.shading.is_some() {
                                    Margin::symmetric(4, 2)
                                } else {
                                    Margin::ZERO
                                })
                                .show(ui, |ui| {
                                    ui.with_layout(egui::Layout::top_down(align), |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(preview_txt).font(font).color(col),
                                            )
                                            .wrap(),
                                        );
                                    });
                                });
                            ui.add_space(2.0);
                        }
                        Block::Table(tbl) => {
                            if !tbl.caption.trim().is_empty() {
                                ui.label(
                                    egui::RichText::new(tbl.caption.trim())
                                        .font(bold_font(8.0))
                                        .color(ink),
                                );
                            }
                            let cols = tbl.col_count().max(1);
                            let cw = ((paper_w - 44.0) / cols as f32).max(32.0);
                            Frame::new()
                                .stroke(Stroke::new(0.7_f32, Color32::from_rgb(186, 196, 210)))
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                                    for (ri, row) in tbl.rows.iter().take(5).enumerate() {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing = Vec2::ZERO;
                                            for cell in row {
                                                if cell.merged_hidden {
                                                    continue;
                                                }
                                                let bg = cell
                                                    .shading
                                                    .map(|c| Color32::from_rgb(c.r, c.g, c.b))
                                                    .unwrap_or(if ri == 0 && tbl.header_row {
                                                        Color32::from_rgb(236, 243, 252)
                                                    } else {
                                                        Color32::WHITE
                                                    });
                                                Frame::new()
                                                    .fill(bg)
                                                    .stroke(Stroke::new(
                                                        0.4_f32,
                                                        Color32::from_rgb(208, 216, 226),
                                                    ))
                                                    .inner_margin(Margin::symmetric(3, 2))
                                                    .show(ui, |ui| {
                                                        ui.set_width(cw * cell.col_span.max(1) as f32);
                                                        let t_short: String = cell.text.chars().take(16).collect();
                                                        ui.label(
                                                            egui::RichText::new(t_short)
                                                                .font(if ri == 0 && tbl.header_row {
                                                                    bold_font(7.6)
                                                                } else {
                                                                    regular_font(7.4)
                                                                })
                                                                .color(ink),
                                                        );
                                                    });
                                            }
                                        });
                                    }
                                });
                            ui.add_space(4.0);
                        }
                        Block::Image(im) => {
                            Frame::new()
                                .fill(Color32::from_rgb(241, 245, 249))
                                .stroke(Stroke::new(0.8_f32, Color32::from_rgb(203, 213, 225)))
                                .corner_radius(CornerRadius::same(3))
                                .inner_margin(Margin::symmetric(8, 10))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(if im.caption.is_empty() {
                                            format!("[Görsel: {}]", im.filename)
                                        } else {
                                            im.caption.clone()
                                        })
                                        .font(regular_font(8.0))
                                        .color(muted),
                                    );
                                });
                            ui.add_space(4.0);
                        }
                        Block::Callout(cb) => {
                            let acc = cb.kind.accent_color();
                            let bg = cb.kind.bg_color();
                            Frame::new()
                                .fill(Color32::from_rgb(bg.r, bg.g, bg.b))
                                .stroke(Stroke::new(0.8_f32, Color32::from_rgb(acc.r, acc.g, acc.b)))
                                .corner_radius(CornerRadius::same(3))
                                .inner_margin(Margin::symmetric(6, 4))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(&cb.title)
                                            .font(bold_font(8.2))
                                            .color(Color32::from_rgb(acc.r, acc.g, acc.b)),
                                    );
                                    ui.label(
                                        egui::RichText::new(&cb.body)
                                            .font(regular_font(7.6))
                                            .color(ink),
                                    );
                                });
                            ui.add_space(4.0);
                        }
                        Block::Chart(ch) => {
                            ui.label(
                                egui::RichText::new(format!("[Grafik: {}]", ch.title))
                                    .font(bold_font(8.0))
                                    .color(Color32::from_rgb(24, 90, 189)),
                            );
                        }
                        Block::Equation(eq) => {
                            ui.label(
                                egui::RichText::new(eq.pretty_unicode())
                                    .font(bold_font(9.0))
                                    .color(ink),
                            );
                        }
                    }
                }
                if doc.blocks.len() > max_blocks {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "… ve {} blok daha (belgeyi oluşturduğunuzda tamamı açılır)",
                            doc.blocks.len() - max_blocks
                        ))
                        .font(regular_font(7.8))
                        .color(muted),
                    );
                }

                if doc.page_setup.show_page_numbers || !doc.page_setup.footer_text.trim().is_empty() {
                    ui.add_space(10.0);
                    ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                        let ft = if doc.page_setup.footer_text.trim().is_empty() {
                            "Sayfa 1".to_string()
                        } else {
                            format!("{} — Sayfa 1", doc.page_setup.footer_text.trim())
                        };
                        ui.label(egui::RichText::new(ft).font(regular_font(7.5)).color(muted));
                    });
                }
            });
    });
}

fn draw_watermark_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_watermark_modal {
        return;
    }
    let pal = app.palette();
    let mut open = true;
    let resp = egui::Window::new("Filigran (Watermark) Ayarları")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label(egui::RichText::new("Hazır Filigranlar:").font(bold_font(11.5)));
            ui.horizontal(|ui| {
                for preset in ["TASLAK", "GİZLİ", "ÖRNEK", "KOPYALAMAYIN"] {
                    if ui.button(preset).clicked() {
                        app.watermark_draft = preset.to_string();
                    }
                }
            });
            ui.add_space(6.0);
            ui.label("Özel Filigran Metni:");
            ui.add(egui::TextEdit::singleline(&mut app.watermark_draft).desired_width(340.0));
            ui.add_space(10.0);
            modal_footer_row(ui, |ui| {
                if fluent_primary_btn(ui, &pal, "Uygula").clicked() {
                    let txt = app.watermark_draft.trim().to_string();
                    app.snapshot_before_edit();
                    app.doc.page_setup.watermark = if txt.is_empty() {
                        None
                    } else {
                        Some(Watermark::preset(txt))
                    };
                    app.show_watermark_modal = false;
                }
                if fluent_danger_btn(ui, &pal, "Kaldır").clicked() {
                    app.snapshot_before_edit();
                    app.doc.page_setup.watermark = None;
                    app.show_watermark_modal = false;
                }
            });
        });
    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    if !open {
        app.show_watermark_modal = false;
    }
}

fn draw_comment_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_comment_modal {
        return;
    }
    let pal = app.palette();
    let mut open = true;
    let resp = egui::Window::new("Yeni Yorum Ekle")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label("Aktif paragraf için yorumunuz:");
            ui.add(
                egui::TextEdit::multiline(&mut app.comment_draft)
                    .desired_width(340.0)
                    .desired_rows(3),
            );
            ui.add_space(8.0);
            modal_footer_row(ui, |ui| {
                if fluent_primary_btn(ui, &pal, "Yorum Ekle").clicked()
                    && !app.comment_draft.trim().is_empty()
                {
                    let pid = app
                        .doc
                        .blocks
                        .get(app.active_block)
                        .and_then(|b| b.as_paragraph())
                        .map(|p| p.id)
                        .unwrap_or(1);
                    let txt = app.comment_draft.trim().to_string();
                    let author = app.settings.author_name.clone();
                    app.snapshot_before_edit();
                    app.doc.add_comment(pid, author, crate::app::current_date_tr(), txt);
                    app.show_review_panel = true;
                    app.show_comment_modal = false;
                }
                if fluent_secondary_btn(ui, &pal, "İptal").clicked() {
                    app.show_comment_modal = false;
                }
            });
        });
    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    if !open {
        app.show_comment_modal = false;
    }
}

fn draw_footnote_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_footnote_modal {
        return;
    }
    let pal = app.palette();
    let mut open = true;
    let resp = egui::Window::new("Dipnot Ekle")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label("Dipnot metni (sayfa altında numaralanır):");
            ui.add(egui::TextEdit::singleline(&mut app.footnote_draft).desired_width(340.0));
            ui.add_space(8.0);
            modal_footer_row(ui, |ui| {
                if fluent_primary_btn(ui, &pal, "Ekle").clicked()
                    && !app.footnote_draft.trim().is_empty()
                {
                    let pid = app
                        .doc
                        .blocks
                        .get(app.active_block)
                        .and_then(|b| b.as_paragraph())
                        .map(|p| p.id)
                        .unwrap_or(1);
                    let txt = app.footnote_draft.trim().to_string();
                    app.snapshot_before_edit();
                    let n = app.doc.add_footnote(pid, txt);
                    app.status_message = format!("Dipnot [{}] eklendi.", n);
                    app.show_footnote_modal = false;
                }
                if fluent_secondary_btn(ui, &pal, "İptal").clicked() {
                    app.show_footnote_modal = false;
                }
            });
        });
    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    if !open {
        app.show_footnote_modal = false;
    }
}

fn draw_endnote_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_endnote_modal {
        return;
    }
    let pal = app.palette();
    let mut open = true;
    let resp = egui::Window::new("Sonnot Ekle")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label("Sonnot metni (belge sonunda Roma rakamıyla listelenir):");
            ui.add(egui::TextEdit::singleline(&mut app.endnote_draft).desired_width(340.0));
            ui.add_space(8.0);
            modal_footer_row(ui, |ui| {
                if fluent_primary_btn(ui, &pal, "Ekle").clicked()
                    && !app.endnote_draft.trim().is_empty()
                {
                    let txt = app.endnote_draft.trim().to_string();
                    app.snapshot_before_edit();
                    let n = app.doc.add_endnote(app.active_block, txt);
                    app.status_message = format!(
                        "Sonnot [{}] eklendi.",
                        anvilwrite_core::format_roman_lower(n)
                    );
                    app.show_endnote_modal = false;
                }
                if fluent_secondary_btn(ui, &pal, "İptal").clicked() {
                    app.show_endnote_modal = false;
                }
            });
        });
    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    if !open {
        app.show_endnote_modal = false;
    }
}

fn draw_citation_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_citation_modal {
        return;
    }
    let pal = app.palette();
    let mut open = true;
    let mut insert_source_id: Option<u64> = None;
    let mut delete_source_id: Option<u64> = None;

    let resp = egui::Window::new("Akademik Kaynak ve Alıntı Yöneticisi (APA 7 / IEEE)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(510.0);

            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Atıf Biçimi:").font(bold_font(11.5)));
                for &st in &[CitationStyle::Apa7, CitationStyle::Ieee] {
                    if ui
                        .selectable_label(app.doc.citation_style == st, st.label_tr())
                        .clicked()
                    {
                        app.snapshot_before_edit();
                        app.doc.citation_style = st;
                    }
                }
            });
            ui.separator();

            // Mevcut kaynaklar listesi
            ui.label(
                egui::RichText::new(format!("Belgedeki Kaynaklar ({})", app.doc.sources.len()))
                    .font(bold_font(11.5))
                    .color(pal.word_blue_bright),
            );
            if app.doc.sources.is_empty() {
                ui.label(
                    egui::RichText::new(
                        "Henüz kaynak eklenmedi. Aşağıdaki formdan yeni akademik kaynak ekleyebilirsiniz.",
                    )
                    .font(regular_font(11.0))
                    .color(pal.text_muted),
                );
            } else {
                let style = app.doc.citation_style;
                let sources_snapshot = app.doc.sources.clone();
                egui::ScrollArea::vertical().max_height(155.0).show(ui, |ui| {
                    for (idx, src) in sources_snapshot.iter().enumerate() {
                        let card = Frame::new()
                            .fill(pal.input_bg)
                            .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(8, 6));
                        card.show(ui, |ui| {
                            ui.set_width(480.0);
                            ui.label(
                                egui::RichText::new(src.format_bibliography_entry(style, idx + 1))
                                    .font(regular_font(11.0))
                                    .color(pal.text_primary),
                            );
                            ui.horizontal(|ui| {
                                let cite_preview = src.format_in_text(style, idx + 1);
                                if ui
                                    .small_button(format!("Metne Atıf Ekle {}", cite_preview))
                                    .clicked()
                                {
                                    insert_source_id = Some(src.id);
                                }
                                if ui.small_button("Sil").clicked() {
                                    delete_source_id = Some(src.id);
                                }
                            });
                        });
                        ui.add_space(4.0);
                    }
                });
            }

            ui.add_space(6.0);
            ui.separator();
            ui.label(
                egui::RichText::new("Yeni Akademik Kaynak Ekle")
                    .font(bold_font(11.5))
                    .color(pal.word_blue_bright),
            );
            ui.add_space(4.0);
            egui::Grid::new("anvilwrite_cite_grid")
                .num_columns(2)
                .spacing([8.0, 5.0])
                .show(ui, |ui| {
                    ui.label("Yazar(lar):");
                    ui.add(
                        egui::TextEdit::singleline(&mut app.cite_author)
                            .hint_text("Ör: Yılmaz, A. ve Kaya, M.")
                            .desired_width(370.0),
                    );
                    ui.end_row();
                    ui.label("Yıl:");
                    ui.add(
                        egui::TextEdit::singleline(&mut app.cite_year)
                            .hint_text("2026")
                            .desired_width(100.0),
                    );
                    ui.end_row();
                    ui.label("Eser / Makale Adı:");
                    ui.add(
                        egui::TextEdit::singleline(&mut app.cite_title)
                            .hint_text("Ör: Bellek Güvenli Kelime İşlemci Mimarisi")
                            .desired_width(370.0),
                    );
                    ui.end_row();
                    ui.label("Dergi / Yayınevi:");
                    ui.add(
                        egui::TextEdit::singleline(&mut app.cite_publisher)
                            .hint_text("Ör: Türk Bilgisayar Mühendisliği Dergisi, 14(2), 45-62")
                            .desired_width(370.0),
                    );
                    ui.end_row();
                    ui.label("DOI / URL (ops.):");
                    ui.add(
                        egui::TextEdit::singleline(&mut app.cite_url)
                            .hint_text("https://doi.org/10.xxxx/...")
                            .desired_width(370.0),
                    );
                    ui.end_row();
                });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if fluent_primary_btn(ui, &pal, "+ Kaynağı Listeye Ekle").clicked()
                    && !app.cite_author.trim().is_empty()
                    && !app.cite_title.trim().is_empty()
                {
                    let a = app.cite_author.trim().to_string();
                    let y = app.cite_year.trim().to_string();
                    let t = app.cite_title.trim().to_string();
                    let p = app.cite_publisher.trim().to_string();
                    let u = app.cite_url.trim().to_string();
                    app.snapshot_before_edit();
                    app.doc.add_source(a, y, t, p, u);
                    app.cite_author.clear();
                    app.cite_title.clear();
                    app.cite_publisher.clear();
                    app.cite_url.clear();
                    app.status_message = "Yeni akademik kaynak eklendi.".to_string();
                }
            });

            ui.add_space(8.0);
            modal_footer_row(ui, |ui| {
                if fluent_secondary_btn(ui, &pal, "Kapat").clicked() {
                    app.show_citation_modal = false;
                }
                if fluent_primary_btn(ui, &pal, "Kaynakçayı Oluştur / Güncelle").clicked() {
                    app.snapshot_before_edit();
                    let n = app.doc.insert_or_update_bibliography();
                    app.status_message = format!(
                        "Kaynakça güncellendi ({} kaynak — {}).",
                        n,
                        app.doc.citation_style.label_tr()
                    );
                    app.show_citation_modal = false;
                }
            });
        });

    if let Some(sid) = insert_source_id {
        app.snapshot_before_edit();
        let b_idx = app.active_block;
        if let Some(cited) = app.doc.insert_citation(b_idx, sid) {
            app.status_message = format!("Metin içi atıf eklendi: {}", cited);
        }
    }
    if let Some(sid) = delete_source_id {
        app.snapshot_before_edit();
        app.doc.sources.retain(|s| s.id != sid);
    }
    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    if !open {
        app.show_citation_modal = false;
    }
}

/// MS Word "Stili Değiştir..." (Modify Style) modalı — canlı WYSIWYG önizlemeli ve tüm belgeye anında yansır!
fn draw_style_editor_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_style_editor {
        return;
    }
    let pal = app.palette();
    let mut open = true;
    let mut save_clicked = false;
    let mut reset_clicked = false;

    let resp = egui::Window::new(format!(
        "Stili Değiştir — {}",
        app.editing_style_kind.label_tr()
    ))
    .open(&mut open)
    .collapsible(false)
    .resizable(false)
    .auto_sized()
    .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
    .show(ctx, |ui| {
        ui.set_width(530.0);

        // 1. Düzenlenecek stili hızlıca değiştirme seçicisi (16 stil)
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Düzenlenen Stil:").font(bold_font(11.5)));
            let mut next_kind = app.editing_style_kind;
            egui::ComboBox::from_id_salt("anvilwrite_style_editor_kind")
                .width(190.0)
                .selected_text(app.editing_style_kind.label_tr())
                .show_ui(ui, |ui| {
                    for &ps in ParagraphStyle::ALL {
                        let tag = if app.doc.style_overrides.contains_key(&ps) {
                            format!("{} (Özel)", ps.label_tr())
                        } else {
                            ps.label_tr().to_string()
                        };
                        if ui.selectable_label(app.editing_style_kind == ps, tag).clicked() {
                            next_kind = ps;
                        }
                    }
                });
            if next_kind != app.editing_style_kind {
                app.editing_style_kind = next_kind;
                app.editing_style_draft = app.doc.resolve_style_def(next_kind);
            }
            ui.label(
                egui::RichText::new(format!("OOXML: {}", app.editing_style_kind.ooxml_style_id()))
                    .font(regular_font(10.5))
                    .color(pal.text_muted),
            );
        });

        ui.add_space(6.0);
        ui.separator();
        ui.add_space(4.0);

        // 2. Yazı Tipi, Boyut ve Karakter Biçimlendirme Satırı
        ui.label(
            egui::RichText::new("Biçimlendirme")
                .font(bold_font(11.5))
                .color(pal.word_blue_bright),
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("Yazı Tipi:");
            let font_label = if app.editing_style_draft.font_family.trim().is_empty() {
                format!("Belge Varsayılanı ({})", app.doc.default_font)
            } else {
                app.editing_style_draft.font_family.clone()
            };
            egui::ComboBox::from_id_salt("anvilwrite_style_font_combo")
                .width(185.0)
                .selected_text(font_label)
                .show_ui(ui, |ui| {
                    let mut budget = 8usize;
                    let def_fid = app.font_mgr.resolve_preview_font(&app.doc.default_font, 13.0, &mut budget);
                    if ui
                        .selectable_label(
                            app.editing_style_draft.font_family.is_empty(),
                            egui::RichText::new(format!("Belge Varsayılanı ({})", app.doc.default_font))
                                .font(def_fid),
                        )
                        .clicked()
                    {
                        app.editing_style_draft.font_family.clear();
                    }
                    for f in [
                        "Aptos",
                        "Calibri",
                        "Times New Roman",
                        "Segoe UI",
                        "Georgia",
                        "Arial",
                        "Cambria",
                        "Consolas",
                    ] {
                        let fid = app.font_mgr.resolve_preview_font(f, 13.5, &mut budget);
                        if ui
                            .selectable_label(
                                app.editing_style_draft.font_family.eq_ignore_ascii_case(f),
                                egui::RichText::new(format!("{}  (AaBb)", f)).font(fid),
                            )
                            .clicked()
                        {
                            app.editing_style_draft.font_family = f.to_string();
                        }
                    }
                });

            ui.label("Boyut:");
            ui.add(
                egui::DragValue::new(&mut app.editing_style_draft.font_size)
                    .range(8.0..=72.0)
                    .speed(0.5)
                    .suffix(" pt"),
            );

            ui.toggle_value(&mut app.editing_style_draft.bold, egui::RichText::new("K").font(bold_font(12.0)));
            ui.toggle_value(&mut app.editing_style_draft.italic, egui::RichText::new("İ").italics());
            ui.toggle_value(&mut app.editing_style_draft.underline, egui::RichText::new("A_").underline());
            ui.toggle_value(&mut app.editing_style_draft.all_caps, "BÜYÜK")
                .on_hover_text("Başlığı otomatik TÜMÜ BÜYÜK HARF yap (YÖK / APA 7)");
        });

        ui.add_space(6.0);

        // 3. Yazı Rengi & Hizalama
        ui.horizontal(|ui| {
            ui.label("Renk:");
            if ui
                .selectable_label(app.editing_style_draft.color.is_none(), "Otomatik")
                .clicked()
            {
                app.editing_style_draft.color = None;
            }
            for &col in &[
                ColorRgb::BLACK,
                ColorRgb::HEADING_BLUE,
                ColorRgb::WORD_BLUE,
                ColorRgb::new(31, 55, 99),
                ColorRgb::MUTED_GRAY,
                ColorRgb::new(15, 118, 110),
                ColorRgb::new(153, 27, 27),
                ColorRgb::new(107, 33, 168),
            ] {
                let is_sel = app.editing_style_draft.color == Some(col);
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                ui.painter().rect_filled(r, CornerRadius::same(3), crate::theme::rgb_to_c32(col));
                ui.painter().rect_stroke(
                    r,
                    CornerRadius::same(3),
                    Stroke::new(
                        if is_sel { 2.0_f32 } else { 1.0_f32 },
                        if is_sel { pal.word_blue_bright } else { pal.ribbon_border },
                    ),
                    egui::StrokeKind::Inside,
                );
                if resp.clicked() {
                    app.editing_style_draft.color = Some(col);
                }
            }
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Hizalama:");
            for (lbl, al) in [
                ("Sola", Alignment::Left),
                ("Ortala", Alignment::Center),
                ("Sağa", Alignment::Right),
                ("İki Yana", Alignment::Justify),
            ] {
                if ui
                    .selectable_label(app.editing_style_draft.alignment == al, lbl)
                    .clicked()
                {
                    app.editing_style_draft.alignment = al;
                }
            }
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Satır Aralığı:");
            for &(lbl, sp) in &[("1.0", 1.0_f32), ("1.15", 1.15_f32), ("1.5", 1.5_f32), ("2.0", 2.0_f32)] {
                if ui
                    .selectable_label((app.editing_style_draft.line_spacing - sp).abs() < 0.04, lbl)
                    .clicked()
                {
                    app.editing_style_draft.line_spacing = sp;
                }
            }
            ui.add_space(8.0);
            ui.label("Önce:");
            ui.add(
                egui::DragValue::new(&mut app.editing_style_draft.space_before_pt)
                    .range(0.0..=72.0)
                    .speed(1.0)
                    .suffix(" pt"),
            );
            ui.label("Sonra:");
            ui.add(
                egui::DragValue::new(&mut app.editing_style_draft.space_after_pt)
                    .range(0.0..=72.0)
                    .speed(1.0)
                    .suffix(" pt"),
            );
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.checkbox(&mut app.editing_style_draft.border_bottom, "Alt Çizgi (Kenarlık)");
            ui.add_space(8.0);
            ui.label("Arka Plan Dolgusu:");
            for (lbl, shd) in [
                ("Yok", None),
                ("Açık Mavi", Some(ColorRgb::new(236, 243, 252))),
                ("Açık Gri", Some(ColorRgb::new(244, 246, 249))),
                ("Krem", Some(ColorRgb::new(254, 249, 231))),
            ] {
                if ui
                    .selectable_label(app.editing_style_draft.shading == shd, lbl)
                    .clicked()
                {
                    app.editing_style_draft.shading = shd;
                }
            }
        });

        ui.add_space(8.0);

        // 4. CANLI WYSIWYG KAĞIT ÖNİZLEME KUTUSU (MS Word Stili Değiştir Önizleme Alanı!)
        ui.label(
            egui::RichText::new("Canlı Kağıt Önizlemesi")
                .font(bold_font(11.0))
                .color(pal.word_blue_bright),
        );
        let prev_bg = app
            .editing_style_draft
            .shading
            .map(crate::theme::rgb_to_c32)
            .unwrap_or(Color32::WHITE);
        Frame::new()
            .fill(Color32::WHITE)
            .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width(484.0);
                let sample_raw = if let Some(lvl) = app.editing_style_kind.heading_level() {
                    format!(
                        "{} Örnek {} Metni — AaBbCcÇçĞğİıÖöŞşÜü",
                        if lvl == 1 {
                            "1."
                        } else if lvl == 2 {
                            "1.1."
                        } else {
                            "1.1.1."
                        },
                        app.editing_style_kind.label_tr()
                    )
                } else {
                    format!(
                        "{} — Örnek belge paragrafı önizlemesi (AaBbCcÇçĞğİıÖöŞşÜü).",
                        app.editing_style_kind.label_tr()
                    )
                };
                let sample = if app.editing_style_draft.all_caps {
                    anvilwrite_core::transform_text_tr(&sample_raw, anvilwrite_core::CaseTransform::Uppercase)
                } else {
                    sample_raw
                };
                let prev_col = app
                    .editing_style_draft
                    .color
                    .map(crate::theme::rgb_to_c32)
                    .unwrap_or(Color32::from_rgb(24, 28, 34));
                let prev_sz = app.editing_style_draft.font_size.clamp(9.0, 28.0);
                let mut rt = egui::RichText::new(sample)
                    .font(if app.editing_style_draft.bold {
                        bold_font(prev_sz)
                    } else {
                        regular_font(prev_sz)
                    })
                    .color(prev_col);
                if app.editing_style_draft.italic {
                    rt = rt.italics();
                }
                if app.editing_style_draft.underline {
                    rt = rt.underline();
                }

                Frame::new()
                    .fill(prev_bg)
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.set_width(464.0);
                        match app.editing_style_draft.alignment {
                            Alignment::Center => {
                                ui.vertical_centered(|ui| {
                                    ui.label(rt);
                                });
                            }
                            Alignment::Right => {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(rt);
                                });
                            }
                            Alignment::Left | Alignment::Justify => {
                                ui.label(rt);
                            }
                        }
                        if app.editing_style_draft.border_bottom {
                            let (lr, _) = ui.allocate_exact_size(Vec2::new(460.0, 4.0), Sense::hover());
                            ui.painter().line_segment(
                                [Pos2::new(lr.min.x, lr.center().y), Pos2::new(lr.max.x, lr.center().y)],
                                Stroke::new(1.5_f32, pal.word_blue_bright),
                            );
                        }
                    });
            });

        ui.add_space(6.0);
        ui.checkbox(
            &mut app.style_editor_update_existing,
            "Belgedeki bu stile sahip tüm paragrafları anında güncelle (Otomatik Güncelle)",
        );

        ui.add_space(8.0);
        modal_footer_row(ui, |ui| {
            if fluent_primary_btn(ui, &pal, "Uygula ve Kaydet").clicked() {
                save_clicked = true;
            }
            if fluent_secondary_btn(ui, &pal, "İptal").clicked() {
                app.show_style_editor = false;
            }
            if fluent_danger_btn(ui, &pal, "Varsayılana Sıfırla").clicked() {
                reset_clicked = true;
            }
        });
    });

    if save_clicked {
        app.snapshot_before_edit();
        let kind = app.editing_style_kind;
        let draft = app.editing_style_draft.clone();
        let upd = app.style_editor_update_existing;
        let count = app.doc.update_style_definition(kind, draft, upd);
        app.status_message = format!(
            "'{}' stili güncellendi ({} paragrafa anında yansıtıldı).",
            kind.label_tr(),
            count
        );
        app.show_style_editor = false;
    } else if reset_clicked {
        app.snapshot_before_edit();
        let kind = app.editing_style_kind;
        let count = app
            .doc
            .reset_style_definition(kind, app.style_editor_update_existing);
        app.editing_style_draft = app.doc.resolve_style_def(kind);
        app.status_message = format!(
            "'{}' stili varsayılan ayarlarına sıfırlandı ({} paragraf güncellendi).",
            kind.label_tr(),
            count
        );
    }

    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    if !open {
        app.show_style_editor = false;
    }
}

/// F7 — Türkçe & İngilizce Yazım Denetimi (Spell Check) modalı.
fn draw_spellcheck_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_spellcheck_modal {
        return;
    }
    let pal = app.palette();
    let mut open = true;
    let mut fix_req: Option<(usize, String)> = None;
    let mut ignore_word: Option<String> = None;
    let mut add_word: Option<String> = None;
    let mut jump_block: Option<usize> = None;

    let resp = egui::Window::new("Yazım ve Dilbilgisi Denetimi (F7)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(470.0);
            if app.spell_issues.is_empty() {
                ui.horizontal(|ui| {
                    let (cr, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                    paint_checkmark(
                        ui.painter(),
                        cr.center(),
                        12.0,
                        Color32::from_rgb(22, 163, 74),
                    );
                    ui.label(
                        egui::RichText::new("Harika! Belgede bilinen bir yazım hatası bulunmadı.")
                            .font(bold_font(12.5))
                            .color(Color32::from_rgb(22, 163, 74)),
                    );
                });
            } else {
                ui.label(
                    egui::RichText::new(format!(
                        "{} olası yazım sorunu bulundu:",
                        app.spell_issues.len()
                    ))
                    .font(bold_font(12.0))
                    .color(pal.word_blue_bright),
                );
                ui.add_space(6.0);
                let issues_snap = app.spell_issues.clone();
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for (i_idx, issue) in issues_snap.iter().enumerate() {
                        Frame::new()
                            .fill(pal.input_bg)
                            .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(10, 6))
                            .show(ui, |ui| {
                                ui.set_width(440.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(&issue.word)
                                            .font(bold_font(12.0))
                                            .color(Color32::from_rgb(220, 38, 38)),
                                    );
                                    ui.label(
                                        egui::RichText::new(format!("(Paragraf #{})", issue.block_index + 1))
                                            .font(regular_font(10.5))
                                            .color(pal.text_muted),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button("Git").clicked() {
                                            jump_block = Some(issue.block_index);
                                        }
                                        if ui.small_button("Sözlüğe Ekle").clicked() {
                                            add_word = Some(issue.word.clone());
                                        }
                                        if ui.small_button("Yoksay").clicked() {
                                            ignore_word = Some(issue.word.clone());
                                        }
                                    });
                                });
                                if !issue.suggestions.is_empty() {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(egui::RichText::new("Öneriler:").font(regular_font(10.5)).color(pal.text_muted));
                                        for sug in &issue.suggestions {
                                            if ui.small_button(sug).clicked() {
                                                fix_req = Some((i_idx, sug.clone()));
                                            }
                                        }
                                    });
                                }
                            });
                        ui.add_space(4.0);
                    }
                });
            }
            ui.add_space(8.0);
            modal_footer_row(ui, |ui| {
                if fluent_primary_btn(ui, &pal, "Kapat").clicked() {
                    app.show_spellcheck_modal = false;
                }
                if fluent_secondary_btn(ui, &pal, "Yeniden Tara").clicked() {
                    app.spell_issues = app.spell_checker.check_document(&app.doc);
                }
            });
        });

    if let Some((idx, rep)) = fix_req {
        app.apply_spell_fix(idx, &rep);
    } else if let Some(w) = ignore_word {
        app.spell_checker.ignore_word(&w);
        app.spell_issues = app.spell_checker.check_document(&app.doc);
    } else if let Some(w) = add_word {
        app.spell_checker.add_user_word(&w);
        crate::settings::AppSettings::save_user_dictionary(&app.spell_checker.user_words());
        app.spell_issues = app.spell_checker.check_document(&app.doc);
        app.status_message = format!("'{}' kişisel sözlüğe eklendi.", w);
    }
    if let Some(b) = jump_block {
        app.active_block = b;
        app.scroll_to_block = Some(b);
        app.focus_block = Some(b);
    }
    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    if !open {
        app.show_spellcheck_modal = false;
    }
}

/// MS Word Postalar / Adres Mektup Birleştirme (Mail Merge — CSV veri kaynağı ile toplu belge üretimi).
fn draw_mail_merge_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_mail_merge_modal {
        return;
    }
    let pal = app.palette();
    let mut open = true;
    let mut insert_field: Option<String> = None;
    let mut create_merged_tab = false;
    let mut load_csv = false;
    let mut export_batch_docx = false;

    let resp = egui::Window::new("Adres Mektup Birleştirme (Mail Merge — CSV)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(540.0);
            ui.horizontal(|ui| {
                if fluent_secondary_btn(ui, &pal, "CSV Dosyası Yükle...").clicked() {
                    load_csv = true;
                }
                if fluent_secondary_btn(ui, &pal, "Örnek Alıcı Listesi").clicked() {
                    app.mail_merge_data = MailMergeData::sample();
                    app.mail_merge_preview_idx = 0;
                }
                ui.label(
                    egui::RichText::new(format!(
                        "{} kayıt • {} alan",
                        app.mail_merge_data.rows.len(),
                        app.mail_merge_data.headers.len()
                    ))
                    .font(bold_font(11.0))
                    .color(pal.word_blue_bright),
                );
            });
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Birleştirme Alanı Ekle (belgedeki aktif paragrafa «Alan» ekler):")
                    .font(bold_font(11.2)),
            );
            ui.horizontal_wrapped(|ui| {
                for h in &app.mail_merge_data.headers {
                    if ui.small_button(format!("+ «{}»", h)).clicked() {
                        insert_field = Some(format!("«{}»", h));
                    }
                }
            });

            ui.add_space(6.0);
            ui.separator();
            if !app.mail_merge_data.is_empty() {
                let total = app.mail_merge_data.rows.len();
                let idx = app.mail_merge_preview_idx.min(total - 1);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Kayıt Önizleme:").font(bold_font(11.2)));
                    let (lr, lresp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                    if lresp.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        ui.painter().rect_filled(lr, CornerRadius::same(4), pal.btn_hover_bg);
                    }
                    paint_chevron_left(ui.painter(), lr.center(), pal.text_primary);
                    if lresp.on_hover_text("Önceki Kayıt").clicked() && idx > 0 {
                        app.mail_merge_preview_idx = idx - 1;
                    }
                    ui.label(format!("{} / {}", idx + 1, total));
                    let (rr, rresp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                    if rresp.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        ui.painter().rect_filled(rr, CornerRadius::same(4), pal.btn_hover_bg);
                    }
                    paint_chevron_right(ui.painter(), rr.center(), pal.text_primary);
                    if rresp.on_hover_text("Sonraki Kayıt").clicked() && idx + 1 < total {
                        app.mail_merge_preview_idx = idx + 1;
                    }
                });
                let row_preview: Vec<String> = app
                    .mail_merge_data
                    .headers
                    .iter()
                    .enumerate()
                    .map(|(i, h)| {
                        format!(
                            "{}: {}",
                            h,
                            app.mail_merge_data.rows[idx].get(i).map(String::as_str).unwrap_or("")
                        )
                    })
                    .collect();
                Frame::new()
                    .fill(pal.input_bg)
                    .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(510.0);
                        ui.label(egui::RichText::new(row_preview.join("  |  ")).font(regular_font(11.0)));
                    });
            }

            ui.add_space(10.0);
            modal_footer_row(ui, |ui| {
                if fluent_primary_btn(ui, &pal, "Tüm Kayıtları Tek Belgede Birleştir").clicked() {
                    create_merged_tab = true;
                }
                if fluent_secondary_btn(ui, &pal, "Toplu .docx Dışa Aktar...").clicked() {
                    export_batch_docx = true;
                }
                if fluent_secondary_btn(ui, &pal, "Kapat").clicked() {
                    app.show_mail_merge_modal = false;
                }
            });
        });

    if load_csv {
        app.load_mail_merge_csv_dialog();
    }
    if let Some(fld) = insert_field {
        app.insert_symbol(&fld);
    }
    if create_merged_tab && !app.mail_merge_data.is_empty() {
        let merged = merge_all_rows_into_document(&app.doc, &app.mail_merge_data);
        app.open_new_tab();
        app.doc = merged;
        app.is_dirty = true;
        app.stats_dirty = true;
        app.show_mail_merge_modal = false;
        app.status_message = format!(
            "Mail Merge tamamlandı: {} kayıt yeni sekmede birleştirildi.",
            app.mail_merge_data.rows.len()
        );
    }
    if export_batch_docx && !app.mail_merge_data.is_empty() {
        if let Some(dir) = rfd::FileDialog::new()
            .set_title("Birleştirilmiş DOCX Dosyalarının Kaydedileceği Klasörü Seç")
            .pick_folder()
        {
            let mut ok_cnt = 0usize;
            for r in 0..app.mail_merge_data.rows.len() {
                let single = merge_document_for_row(&app.doc, &app.mail_merge_data, r);
                let out_path = dir.join(format!("mektup_{:03}.docx", r + 1));
                if anvilwrite_io::save_document(&single, &out_path).is_ok() {
                    ok_cnt += 1;
                }
            }
            app.status_message = format!("{} adet birleştirilmiş .docx dosyası dışa aktarıldı.", ok_cnt);
            app.show_mail_merge_modal = false;
        }
    }
    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    if !open {
        app.show_mail_merge_modal = false;
    }
}

/// Dosya → Belge Bilgisi, Meta Veri (`core.xml`) & Salt Okunur Koruma modalı.
fn draw_doc_info_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_doc_info_modal {
        return;
    }
    let pal = app.palette();
    let mut open = true;
    let resp = egui::Window::new("Belge Özellikleri ve Koruma (OOXML core.xml)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(430.0);
            let before_meta = (
                app.doc.title.clone(),
                app.doc.author.clone(),
                app.doc.subject.clone(),
                app.doc.keywords.clone(),
                app.doc.read_only,
            );
            let mut changed = false;
            egui::Grid::new("anvilwrite_doc_info_grid")
                .num_columns(2)
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Belge Başlığı:");
                    changed |= ui.add(egui::TextEdit::singleline(&mut app.doc.title).desired_width(290.0)).changed();
                    ui.end_row();
                    ui.label("Yazar:");
                    changed |= ui.add(egui::TextEdit::singleline(&mut app.doc.author).desired_width(290.0)).changed();
                    ui.end_row();
                    ui.label("Konu:");
                    changed |= ui.add(egui::TextEdit::singleline(&mut app.doc.subject).desired_width(290.0)).changed();
                    ui.end_row();
                    ui.label("Anahtar Kelimeler:");
                    changed |= ui.add(egui::TextEdit::singleline(&mut app.doc.keywords).desired_width(290.0)).changed();
                    ui.end_row();
                });
            ui.add_space(6.0);
            changed |= ui
                .checkbox(
                    &mut app.doc.read_only,
                    "Belgeyi Salt Okunur (Read-Only) olarak koru",
                )
                .changed();
            if changed {
                let after_meta = (
                    std::mem::replace(&mut app.doc.title, before_meta.0),
                    std::mem::replace(&mut app.doc.author, before_meta.1),
                    std::mem::replace(&mut app.doc.subject, before_meta.2),
                    std::mem::replace(&mut app.doc.keywords, before_meta.3),
                    std::mem::replace(&mut app.doc.read_only, before_meta.4),
                );
                app.snapshot_before_edit();
                app.doc.title = after_meta.0;
                app.doc.author = after_meta.1;
                app.doc.subject = after_meta.2;
                app.doc.keywords = after_meta.3;
                app.doc.read_only = after_meta.4;
            }
            ui.add_space(10.0);
            modal_footer_row(ui, |ui| {
                if fluent_primary_btn(ui, &pal, "Tamam").clicked() {
                    app.show_doc_info_modal = false;
                }
            });
        });
    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    if !open {
        app.show_doc_info_modal = false;
    }
}

/// Başvurular → Çapraz Başvuru (Cross-Reference) modalı.
fn draw_cross_ref_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_cross_ref_modal {
        return;
    }
    let pal = app.palette();
    let mut open = true;
    let mut insert_ref: Option<String> = None;
    let targets = app.doc.cross_reference_targets();

    let resp = egui::Window::new("Çapraz Başvuru Ekle (Cross-Reference)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(440.0);
            if targets.is_empty() {
                ui.label("Belgede henüz çapraz başvuru yapılabilecek Başlık, Tablo veya Şekil yok.");
            } else {
                ui.label(
                    egui::RichText::new("Belgedeki Başlık, Tablo ve Şekiller (eklemek için tıklayın):")
                        .font(bold_font(11.2)),
                );
                ui.add_space(4.0);
                egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                    for (label, page) in &targets {
                        let btn_txt = format!("{}  (Sayfa {})", label, page);
                        if ui.selectable_label(false, btn_txt).clicked() {
                            insert_ref = Some(format!(" (Bkz. {}, s. {})", label, page));
                        }
                    }
                });
            }
            ui.add_space(8.0);
            modal_footer_row(ui, |ui| {
                if fluent_secondary_btn(ui, &pal, "Kapat").clicked() {
                    app.show_cross_ref_modal = false;
                }
            });
        });

    if let Some(rtxt) = insert_ref {
        app.insert_symbol(&rtxt);
        app.show_cross_ref_modal = false;
    }
    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    if !open {
        app.show_cross_ref_modal = false;
    }
}

/// MS Word "Ne yapmak istiyorsunuz?" (`Alt+Q` Tell Me) Akıllı Komut Paleti!
fn draw_tell_me_palette(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_tell_me_palette {
        return;
    }
    let pal = app.palette();
    let mut open = true;
    let mut exec_id: Option<&'static str> = None;

    const COMMANDS: &[(&str, &str, &str)] = &[
        ("new_tab", "Yeni Belge Sekmesi Aç", "Ctrl+T"),
        ("templates", "Hazır Belge Şablonları (Akademik Makale, CV, Dilekçe...)", "Şablon"),
        ("open", "Dosya Aç (.docx / .rtf / .md / .txt)", "Ctrl+O"),
        ("save", "Belgeyi Kaydet", "Ctrl+S"),
        ("pdf", "Doğrudan PDF Olarak Dışa Aktar", "Ctrl+P"),
        ("toc", "İçindekiler Tablosu (TOC) Oluştur / Güncelle", "Başvurular"),
        ("auto_num", "Otomatik Akademik Başlık Numaralandırma (1. / 1.1.)", "Başvurular"),
        ("citation", "Akademik Kaynak & Alıntı Ekle (APA 7 / IEEE)", "Başvurular"),
        ("bib", "Otomatik KAYNAKÇA Oluştur / Güncelle", "Başvurular"),
        ("lot", "Tablolar Listesi Oluştur", "Başvurular"),
        ("lof", "Şekiller Listesi Oluştur", "Başvurular"),
        ("cross_ref", "Çapraz Başvuru Ekle (Cross-Reference)", "Başvurular"),
        ("style_edit", "Stili Değiştir... (Başlık / Stil Düzenleyici)", "Giriş"),
        ("table", "3×3 Etkileşimli Tablo Ekle", "Ekle"),
        ("chart", "Etkileşimli Grafik (Sütun / Çizgi / Pasta) Ekle", "Ekle"),
        ("equation", "Akademik Matematiksel Denklem Ekle (LaTeX)", "Ekle"),
        ("print", "Doğrudan Yazdır (Windows Yazdır Penceresi)", "Ctrl+Shift+P"),
        ("encrypt", "Parola ile Şifreli Kaydet (AES-256 .awdoc)", "Dosya"),
        ("image", "Görsel (PNG/JPG) Ekle", "Ekle"),
        ("callout", "Bilgi / Metin Kutusu (Callout) Ekle", "Ekle"),
        ("cover", "Kapak Sayfası Ekle", "Ekle"),
        ("page_break", "Sayfa Sonu Ekle", "Ctrl+Enter"),
        ("header", "Üstbilgiyi Kağıt Üzerinde Düzenle", "Ekle"),
        ("footer", "Altbilgiyi Kağıt Üzerinde Düzenle", "Ekle"),
        ("watermark", "Filigran (TASLAK / GİZLİ) Ayarla", "Tasarım"),
        ("spellcheck", "Yazım ve Dilbilgisi Denetimi Çalıştır", "F7"),
        ("mail_merge", "Adres Mektup Birleştirme (Mail Merge — CSV)", "Gözden Geçir"),
        ("find", "Bul ve Değiştir", "Ctrl+H"),
        ("word_count", "Sözcük Sayımı ve İstatistikler", "Gözden Geçir"),
        ("track", "Değişiklikleri İzlemeyi Aç / Kapat", "Ctrl+Shift+E"),
        ("readonly", "Salt Okunur Belge Korumasını Aç / Kapat", "Gözden Geçir"),
        ("doc_info", "Belge Özellikleri & Meta Veri", "Dosya"),
        ("read_mode", "Okuma Moduna Geç", "Görünüm"),
        ("web_mode", "Web Düzenine Geç", "Görünüm"),
        ("side_by_side", "Yan Yana 2 Sayfa Görünümü", "Görünüm"),
        ("print_mode", "Yazdırma Düzenine Dön (A4)", "Görünüm"),
        ("focus_mode", "Odak Modu (Tam Sayfa)", "F11"),
        ("settings", "AnvilWrite Seçenekleri ve Temalar", "Ctrl+,"),
        ("shortcuts", "Klavye Kısayolları Rehberi", "F1"),
    ];

    let q = app.tell_me_query.to_lowercase();
    let filtered: Vec<&(&str, &str, &str)> = COMMANDS
        .iter()
        .filter(|(_, label, cat)| {
            q.is_empty()
                || label.to_lowercase().contains(&q)
                || cat.to_lowercase().contains(&q)
        })
        .collect();

    if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown)) && !filtered.is_empty() {
        app.tell_me_selected = (app.tell_me_selected + 1) % filtered.len();
    }
    if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp)) && !filtered.is_empty() {
        app.tell_me_selected = (app.tell_me_selected + filtered.len() - 1) % filtered.len();
    }
    if app.tell_me_selected >= filtered.len() {
        app.tell_me_selected = 0;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
        if let Some(item) = filtered.get(app.tell_me_selected) {
            exec_id = Some(item.0);
        }
    }

    let resp = egui::Window::new("Ne yapmak istiyorsunuz? (Alt+Q)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 56.0))
        .show(ctx, |ui| {
            ui.set_width(470.0);
            let te_resp = ui.add(
                egui::TextEdit::singleline(&mut app.tell_me_query)
                    .desired_width(452.0)
                    .hint_text("Komut ara: ör. 'içindekiler', 'tablo', 'pdf', 'yazım', 'stil', 'mektup'..."),
            );
            te_resp.request_focus();
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                for (i, &&(id, label, shortcut)) in filtered.iter().enumerate() {
                    let sel = i == app.tell_me_selected;
                    let row_resp = ui.horizontal(|ui| {
                        if ui.selectable_label(sel, label).clicked() {
                            exec_id = Some(id);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(shortcut)
                                    .font(regular_font(10.5))
                                    .color(pal.text_muted),
                            );
                        });
                    });
                    if row_resp.response.hovered() {
                        app.tell_me_selected = i;
                    }
                }
            });
        });

    if let Some(cmd) = exec_id {
        app.show_tell_me_palette = false;
        match cmd {
            "new_tab" => app.open_new_tab(),
            "templates" => app.show_templates = true,
            "open" => app.open_dialog(),
            "save" => {
                app.save_current();
            }
            "pdf" => app.export_pdf_dialog(false),
            "toc" => {
                app.snapshot_before_edit();
                let n = app.doc.insert_or_update_toc();
                app.status_message = format!("İçindekiler güncellendi ({} başlık).", n);
            }
            "auto_num" => {
                app.snapshot_before_edit();
                app.doc.auto_number_headings = !app.doc.auto_number_headings;
            }
            "citation" => app.show_citation_modal = true,
            "bib" => {
                app.snapshot_before_edit();
                app.doc.insert_or_update_bibliography();
            }
            "lot" => {
                app.snapshot_before_edit();
                app.doc.insert_or_update_list_of_tables();
            }
            "lof" => {
                app.snapshot_before_edit();
                app.doc.insert_or_update_list_of_figures();
            }
            "cross_ref" => app.show_cross_ref_modal = true,
            "style_edit" => {
                let ps = app
                    .doc
                    .blocks
                    .get(app.active_block)
                    .and_then(|b| b.as_paragraph())
                    .map(|p| p.style)
                    .unwrap_or(ParagraphStyle::Heading1);
                app.open_style_editor(ps);
            }
            "table" => {
                app.snapshot_before_edit();
                let idx = app.doc.insert_table_after(app.active_block, 3, 3);
                app.active_block = idx;
            }
            "chart" => {
                app.snapshot_before_edit();
                let idx = app
                    .doc
                    .insert_chart_after(app.active_block, anvilwrite_core::ChartKind::Bar);
                app.active_block = idx;
                app.status_message = "Sütun Grafik eklendi.".to_string();
            }
            "equation" => {
                app.snapshot_before_edit();
                let (lbl, tex) = anvilwrite_core::EQUATION_PRESETS[0];
                let idx = app.doc.insert_equation_after(app.active_block, tex, lbl);
                app.active_block = idx;
                app.status_message = format!("Denklem eklendi: {}", lbl);
            }
            "print" => {
                app.print_current_document();
            }
            "encrypt" => {
                app.password_draft.clear();
                app.password_confirm.clear();
                app.password_error = None;
                app.show_password_save_modal = true;
            }
            "image" => app.insert_image_dialog(),
            "callout" => {
                app.snapshot_before_edit();
                let idx = app.doc.insert_callout_after(
                    app.active_block,
                    CalloutKind::Note,
                    "Bilgi Notu",
                    "Önemli notunuzu buraya yazın.",
                );
                app.active_block = idx;
            }
            "cover" => {
                app.snapshot_before_edit();
                let t = app.doc.title.clone();
                let a = app.settings.author_name.clone();
                app.doc.insert_cover_page(&t, "AnvilWrite Belgesi", &a);
            }
            "page_break" => {
                app.snapshot_before_edit();
                let n = app.doc.insert_page_break_after(app.active_block);
                app.active_block = n;
            }
            "header" => {
                app.editing_header = true;
                app.editing_footer = false;
            }
            "footer" => {
                app.editing_footer = true;
                app.editing_header = false;
            }
            "watermark" => app.show_watermark_modal = true,
            "spellcheck" => app.run_spellcheck_and_open(),
            "mail_merge" => app.show_mail_merge_modal = true,
            "find" => {
                app.show_find_replace = true;
                app.refresh_search();
            }
            "word_count" => app.show_word_count = true,
            "track" => {
                app.doc.track_changes_enabled = !app.doc.track_changes_enabled;
                if app.doc.track_changes_enabled {
                    app.show_review_panel = true;
                }
            }
            "readonly" => app.doc.read_only = !app.doc.read_only,
            "doc_info" => app.show_doc_info_modal = true,
            "read_mode" => app.view_mode = ViewMode::ReadMode,
            "web_mode" => app.view_mode = ViewMode::WebLayout,
            "side_by_side" => app.view_mode = ViewMode::SideBySide,
            "print_mode" => app.view_mode = ViewMode::PrintLayout,
            "focus_mode" => app.focus_mode = !app.focus_mode,
            "settings" => app.show_settings = true,
            "shortcuts" => app.show_shortcuts_modal = true,
            _ => {}
        }
    }
    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    if !open {
        app.show_tell_me_palette = false;
    }
}

/// F1 — Tam MS Word 365 Kısayol Rehberi modalı.
fn draw_shortcuts_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_shortcuts_modal {
        return;
    }
    let pal = app.palette();
    let mut open = true;
    let resp = egui::Window::new(format!("AnvilWrite v{} — Klavye Kısayolları (F1)", CURRENT_VERSION))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(470.0);
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                egui::Grid::new("anvilwrite_shortcuts_grid")
                    .num_columns(2)
                    .spacing([18.0, 5.0])
                    .striped(true)
                    .show(ui, |ui| {
                        for (k, d) in [
                            ("Alt (bas-bırak)", "Şerit klavye ipuçları (KeyTips: D, G, E, T, Z, B, O, R)"),
                            ("Alt+Q", "Ne yapmak istiyorsunuz? (Akıllı Komut Paleti)"),
                            ("F7 / F5", "Yazım Denetimi / Bul ve Git (Ctrl+G)"),
                            ("F11", "Odak Modu (Tam Sayfa)"),
                            ("F12 / Ctrl+Shift+S", "Farklı Kaydet"),
                            ("Ctrl+N / Ctrl+O / Ctrl+S", "Yeni Belge / Aç / Kaydet"),
                            ("Ctrl+P", "Yazdır (Yazıcı Seçimi, PDF ve Canlı Önizleme)"),
                            ("Ctrl+T / Ctrl+W", "Yeni Belge Sekmesi / Sekmeyi Kapat"),
                            ("Ctrl+Z / Ctrl+Y", "Geri Al / Yinele (Ctrl+Shift+Z)"),
                            ("Ctrl+B / Ctrl+I / Ctrl+U", "Kalın / İtalik / Altı Çizili"),
                            ("Ctrl+D", "Yazı Tipi ve Stil Düzenleyici"),
                            ("Ctrl+M / Ctrl+Shift+M", "Girintiyi Artır / Azalt"),
                            ("Ctrl+Shift+C / V", "Biçimi Kopyala / Biçimi Yapıştır"),
                            ("Ctrl+Shift+A / Shift+F3", "TÜMÜ BÜYÜK HARF / Büyük-Küçük Harf Döngüsü"),
                            ("Ctrl+L / E / R / J", "Sola / Ortala / Sağa / İki Yana Hizala"),
                            ("Ctrl+Alt+1 .. 6", "Başlık 1 – Başlık 6 Uygula"),
                            ("Ctrl+Shift+N", "Normal Stile Döndür"),
                            ("Ctrl+Shift+L", "Madde İşaretli Liste (veya satır başında '- ')"),
                            ("Ctrl+1 / Ctrl+5 / Ctrl+2", "Satır Aralığı: Tek / 1.5 / Çift"),
                            ("Ctrl+Enter", "Sayfa Sonu Ekle"),
                            ("Ctrl+K / Ctrl+Alt+M / F", "Köprü / Yorum / Dipnot Ekle"),
                            ("Ctrl+Shift+E / G", "Değişiklikleri İzle / Sözcük Sayımı"),
                            ("Ctrl+F / Ctrl+H", "Bul / Bul ve Değiştir"),
                            ("Ctrl+Space", "Biçimlendirmeyi Temizle"),
                            ("Ctrl+] / [ (Shift+> / <)", "Yazı Boyutu Büyüt / Küçült"),
                            ("Ctrl++ / Ctrl+- / Ctrl+0", "Yakınlaştır / Uzaklaştır / %100"),
                            ("Ctrl+,", "Ayarlar / Seçenekler"),
                        ] {
                            ui.label(egui::RichText::new(k).font(bold_font(11.0)).color(pal.word_blue_bright));
                            ui.label(egui::RichText::new(d).font(regular_font(11.0)));
                            ui.end_row();
                        }
                    });
            });
            ui.add_space(8.0);
            modal_footer_row(ui, |ui| {
                if fluent_primary_btn(ui, &pal, "Kapat").clicked() {
                    app.show_shortcuts_modal = false;
                }
            });
        });
    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    if !open {
        app.show_shortcuts_modal = false;
    }
}

fn draw_bookmark_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_bookmark_modal {
        return;
    }
    let pal = app.palette();
    let mut open = true;
    let resp = egui::Window::new("Yer İşareti (Bookmark) Ekle")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label("Yer işareti adı:");
            ui.add(
                egui::TextEdit::singleline(&mut app.bookmark_draft)
                    .hint_text("Ör: YoneticiOzeti")
                    .desired_width(320.0),
            );
            ui.add_space(8.0);
            modal_footer_row(ui, |ui| {
                if fluent_primary_btn(ui, &pal, "Ekle").clicked()
                    && !app.bookmark_draft.trim().is_empty()
                {
                    let name = app.bookmark_draft.trim().to_string();
                    let idx = app.active_block;
                    app.snapshot_before_edit();
                    app.doc.add_bookmark(name.clone(), idx);
                    app.settings.show_navigation_pane = true;
                    app.status_message = format!("Yer işareti eklendi: {}", name);
                    app.show_bookmark_modal = false;
                }
                if fluent_secondary_btn(ui, &pal, "İptal").clicked() {
                    app.show_bookmark_modal = false;
                }
            });
        });
    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    if !open {
        app.show_bookmark_modal = false;
    }
}

fn draw_diff_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_diff_modal {
        return;
    }
    let pal = app.palette();
    let mut open = true;
    egui::Window::new(format!("Belge Karşılaştırma — {}", app.diff_other_name))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(580.0);
            let added = app
                .diff_lines
                .iter()
                .filter(|d| matches!(d, DiffLine::Added(_) | DiffLine::Modified { .. }))
                .count();
            let removed = app
                .diff_lines
                .iter()
                .filter(|d| matches!(d, DiffLine::Removed(_) | DiffLine::Modified { .. }))
                .count();
            ui.label(
                egui::RichText::new(format!(
                    "Fark Özeti: +{} ekleme/değişiklik, -{} silme/eski satır",
                    added, removed
                ))
                .font(bold_font(12.0))
                .color(pal.word_blue_bright),
            );
            ui.separator();
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                for line in &app.diff_lines {
                    match line {
                        DiffLine::Unchanged(s) => {
                            ui.label(egui::RichText::new(format!("  {}", s)).color(pal.text_muted));
                        }
                        DiffLine::Added(s) => {
                            ui.label(
                                egui::RichText::new(format!("+ {}", s))
                                    .color(Color32::from_rgb(34, 197, 94)),
                            );
                        }
                        DiffLine::Removed(s) => {
                            ui.label(
                                egui::RichText::new(format!("- {}", s))
                                    .color(Color32::from_rgb(239, 68, 68)),
                            );
                        }
                        DiffLine::Modified { left, right } => {
                            ui.label(
                                egui::RichText::new(format!("- {}", left))
                                    .color(Color32::from_rgb(239, 68, 68)),
                            );
                            ui.label(
                                egui::RichText::new(format!("+ {}", right))
                                    .color(Color32::from_rgb(34, 197, 94)),
                            );
                        }
                    }
                }
            });
            ui.add_space(8.0);
            modal_footer_row(ui, |ui| {
                if fluent_primary_btn(ui, &pal, "Kapat").clicked() {
                    app.show_diff_modal = false;
                }
            });
        });
    if !open {
        app.show_diff_modal = false;
    }
}

fn draw_settings_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_settings {
        return;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.show_settings = false;
        return;
    }

    let pal = app.palette();
    let mut open = app.show_settings;
    let mut close_clicked = false;
    let mut changed = false;

    // Ekran boyutuna göre kesin sabit pencere boyutu — egui geri-besleme döngüsüyle
    // kendi kendine büyüme hatasını %100 engeller!
    let screen = ctx.screen_rect();
    let win_w = (screen.width() - 48.0).clamp(560.0, 740.0).floor();
    let win_h = (screen.height() - 72.0).clamp(400.0, 540.0).floor();
    let body_h = (win_h - 94.0).max(220.0);
    let right_w = (win_w - 174.0 - 44.0).max(320.0);

    egui::Window::new("AnvilWrite Seçenekleri (Ayarlar)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(win_w, win_h))
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(
            Frame::window(&ctx.style())
                .fill(pal.ribbon_card_bg)
                .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(12)),
        )
        .show(ctx, |ui| {
            ui.set_min_size(Vec2::new(win_w - 24.0, win_h - 48.0));
            ui.set_max_size(Vec2::new(win_w - 24.0, win_h - 48.0));
            ui.horizontal(|ui| {
                // SOL KATEGORİ KENAR ÇUBUĞU (AnvilGrid ile birebir 174px!)
                ui.vertical(|ui| {
                    ui.set_width(174.0);
                    ui.set_min_height(body_h);
                    Frame::new()
                        .fill(pal.ribbon_outer_bg)
                        .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(6))
                        .show(ui, |ui| {
                            ui.set_width(160.0);
                            ui.set_min_height((body_h - 12.0).max(188.0));
                            ui.label(
                                egui::RichText::new("Kategoriler")
                                    .font(bold_font(11.0))
                                    .color(pal.text_muted),
                            );
                            ui.add_space(6.0);
                            for &cat in SettingsCategory::ALL {
                                let selected = app.settings_cat == cat;
                                let (r, resp) =
                                    ui.allocate_exact_size(Vec2::new(158.0, 30.0), Sense::click());
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if selected {
                                    ui.painter().rect_filled(
                                        r,
                                        CornerRadius::same(6),
                                        pal.btn_active_bg,
                                    );
                                    let bar = Rect::from_min_size(
                                        Pos2::new(r.min.x + 2.0, r.min.y + 5.0),
                                        Vec2::new(3.0, r.height() - 10.0),
                                    );
                                    ui.painter().rect_filled(bar, 1.5, pal.word_blue_bright);
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(
                                        r,
                                        CornerRadius::same(6),
                                        pal.btn_hover_bg,
                                    );
                                }
                                ui.painter().text(
                                    Pos2::new(r.min.x + 12.0, r.center().y.round()),
                                    Align2::LEFT_CENTER,
                                    cat.label_tr(),
                                    if selected {
                                        bold_font(12.0)
                                    } else {
                                        regular_font(12.0)
                                    },
                                    if selected {
                                        pal.word_blue_bright
                                    } else {
                                        pal.text_primary
                                    },
                                );
                                if resp.clicked() {
                                    app.settings_cat = cat;
                                }
                                ui.add_space(2.0);
                            }
                        });
                });

                ui.add_space(10.0);

                // SAĞ İÇERİK PANELİ (sabit hesaplı genişlik — pencereyi itip büyütmez!)
                ui.vertical(|ui| {
                    ui.set_width(right_w);
                    egui::ScrollArea::vertical()
                        .id_salt("anvilwrite_settings_body")
                        .max_height(body_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width((right_w - 14.0).max(280.0));
                            match app.settings_cat {
                                SettingsCategory::General => {
                                    settings_heading(ui, &pal, "Arayüz Teması (Anvil Forge)");
                                    ui.label(
                                        egui::RichText::new(
                                            "AnvilWrite arayüzü için AnvilGrid ile birebir uyumlu 5 Anvil temasından birini seçin:",
                                        )
                                        .font(regular_font(11.5))
                                        .color(pal.text_muted),
                                    );
                                    ui.add_space(6.0);

                                    // 5 Canlı Önizlemeli Tema Kartı (AnvilGrid ile birebir 48×30 px mini pencere!)
                                    for &mode in ThemeMode::ALL {
                                        let selected = app.settings.theme == mode;
                                        let preview = WordPalette::for_mode(mode);
                                        let card_w = (ui.available_width() - 4.0).max(320.0);
                                        let (rect, resp) = ui.allocate_exact_size(
                                            Vec2::new(card_w, 46.0),
                                            Sense::click(),
                                        );
                                        if resp.hovered() {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        let bg = if selected {
                                            pal.btn_active_bg
                                        } else if resp.hovered() {
                                            pal.btn_hover_bg
                                        } else {
                                            pal.ribbon_outer_bg
                                        };
                                        let stroke_col = if selected {
                                            pal.word_blue_bright
                                        } else {
                                            pal.ribbon_border
                                        };
                                        ui.painter().rect_filled(rect, CornerRadius::same(7), bg);
                                        ui.painter().rect_stroke(
                                            rect,
                                            CornerRadius::same(7),
                                            Stroke::new(
                                                if selected { 1.6_f32 } else { 1.0_f32 },
                                                stroke_col,
                                            ),
                                            egui::StrokeKind::Inside,
                                        );

                                        // Mini canlı tema pencere önizlemesi (48×30 px)
                                        let sw = Rect::from_min_size(
                                            Pos2::new(rect.min.x + 10.0, rect.min.y + 8.0),
                                            Vec2::new(48.0, 30.0),
                                        );
                                        ui.painter().rect_filled(
                                            sw,
                                            CornerRadius::same(4),
                                            preview.canvas_bg,
                                        );
                                        let sw_top = Rect::from_min_max(
                                            sw.min,
                                            Pos2::new(sw.max.x, sw.min.y + 8.0),
                                        );
                                        ui.painter().rect_filled(
                                            sw_top,
                                            CornerRadius::same(2),
                                            preview.title_bg,
                                        );
                                        let sw_rib = Rect::from_min_max(
                                            Pos2::new(sw.min.x + 2.0, sw.min.y + 9.0),
                                            Pos2::new(sw.max.x - 2.0, sw.min.y + 15.0),
                                        );
                                        ui.painter().rect_filled(
                                            sw_rib,
                                            CornerRadius::same(2),
                                            preview.ribbon_card_bg,
                                        );
                                        let sw_page = Rect::from_min_size(
                                            Pos2::new(sw.min.x + 12.0, sw.min.y + 17.0),
                                            Vec2::new(24.0, 11.0),
                                        );
                                        ui.painter().rect_filled(sw_page, 1.0, Color32::WHITE);
                                        ui.painter().rect_stroke(
                                            sw,
                                            CornerRadius::same(4),
                                            Stroke::new(1.0_f32, preview.ribbon_border),
                                            egui::StrokeKind::Inside,
                                        );

                                        ui.painter().text(
                                            Pos2::new(sw.max.x + 12.0, rect.min.y + 15.0),
                                            Align2::LEFT_CENTER,
                                            mode.label_tr(),
                                            bold_font(12.0),
                                            if selected {
                                                pal.word_blue_bright
                                            } else {
                                                pal.text_primary
                                            },
                                        );
                                        let desc_clip = Rect::from_min_max(
                                            Pos2::new(sw.max.x + 12.0, rect.min.y),
                                            Pos2::new((rect.max.x - 56.0).max(sw.max.x + 24.0), rect.max.y),
                                        );
                                        ui.painter().with_clip_rect(desc_clip).text(
                                            Pos2::new(sw.max.x + 12.0, rect.min.y + 32.0),
                                            Align2::LEFT_CENTER,
                                            mode.desc_tr(),
                                            regular_font(10.5),
                                            pal.text_muted,
                                        );
                                        if selected {
                                            ui.painter().text(
                                                Pos2::new(rect.max.x - 14.0, rect.center().y),
                                                Align2::RIGHT_CENTER,
                                                "Aktif",
                                                bold_font(11.0),
                                                pal.word_blue_bright,
                                            );
                                        }
                                        if resp.clicked() && !selected {
                                            app.settings.theme = mode;
                                            changed = true;
                                        }
                                        ui.add_space(4.0);
                                    }

                                    ui.add_space(8.0);
                                    settings_heading(ui, &pal, "Kullanıcı Kimliği");
                                    ui.horizontal(|ui| {
                                        ui.label("Varsayılan Yazar Adı:");
                                        changed |= ui
                                            .add(
                                                egui::TextEdit::singleline(
                                                    &mut app.settings.author_name,
                                                )
                                                .desired_width(220.0),
                                            )
                                            .changed();
                                    });
                                }
                                SettingsCategory::Display => {
                                    settings_heading(ui, &pal, "Çalışma Alanı ve Sayfa Görünümü");
                                    changed |= ui
                                        .checkbox(
                                            &mut app.settings.show_ruler,
                                            "Üst santimetre cetvelini (Ruler) göster",
                                        )
                                        .changed();
                                    changed |= ui
                                        .checkbox(
                                            &mut app.settings.show_navigation_pane,
                                            "Sol Gezinti Bölmesini (Başlıklar ve Yer İşaretleri) göster",
                                        )
                                        .changed();
                                    changed |= ui
                                        .checkbox(
                                            &mut app.settings.show_formatting_marks,
                                            "Paragraf biçimlendirme işaretlerini (¶) her zaman göster",
                                        )
                                        .changed();
                                    changed |= ui
                                        .checkbox(
                                            &mut app.settings.show_status_bar,
                                            "Alt durum çubuğunu (sayfa, sözcük, RAM, yakınlaştırma) göster",
                                        )
                                        .changed();
                                    changed |= ui
                                        .checkbox(
                                            &mut app.settings.dark_page_in_dark_mode,
                                            "Koyu temalarda sayfa kağıdını da koyu göster (Koyu Sayfa Modu)",
                                        )
                                        .changed();
                                }
                                SettingsCategory::Writing => {
                                    settings_heading(ui, &pal, "Yeni Belge Yazı Tipi ve Sayfa Ayarı");
                                    ui.label(
                                        egui::RichText::new(
                                            "Yeni oluşturulan belgelerin varsayılan yazı tipini ve boyutunu belirleyin (varsayılan: Aptos 12pt / Calibri 11pt):",
                                        )
                                        .font(regular_font(11.0))
                                        .color(pal.text_muted),
                                    );
                                    ui.add_space(6.0);
                                    ui.horizontal_wrapped(|ui| {
                                        let mut budget = 6usize;
                                        for &(lbl, fname, fsz) in &[
                                            ("Aptos 12pt (Modern)", "Aptos", 12.0),
                                            ("Calibri 11pt (Klasik)", "Calibri", 11.0),
                                            ("Segoe UI 11pt", "Segoe UI", 11.0),
                                            ("Times 12pt", "Times New Roman", 12.0),
                                            ("Georgia 11pt", "Georgia", 11.0),
                                        ] {
                                            let active = app
                                                .settings
                                                .default_font
                                                .eq_ignore_ascii_case(fname);
                                            let fid = app.font_mgr.resolve_preview_font(
                                                fname,
                                                12.5,
                                                &mut budget,
                                            );
                                            if ui
                                                .selectable_label(
                                                    active,
                                                    egui::RichText::new(lbl).font(fid),
                                                )
                                                .clicked()
                                            {
                                                app.settings.default_font = fname.to_string();
                                                app.settings.default_font_size = fsz;
                                                changed = true;
                                            }
                                        }
                                    });
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        ui.label("Özel Font:");
                                        changed |= ui
                                            .add(
                                                egui::TextEdit::singleline(
                                                    &mut app.settings.default_font,
                                                )
                                                .desired_width(160.0),
                                            )
                                            .changed();
                                        ui.label("Boyut (pt):");
                                        changed |= ui
                                            .add(
                                                egui::DragValue::new(
                                                    &mut app.settings.default_font_size,
                                                )
                                                .range(8.0..=36.0)
                                                .speed(0.5),
                                            )
                                            .changed();
                                    });
                                    // Canlı varsayılan yazı tipi önizleme kartı
                                    ui.add_space(6.0);
                                    let mut p_budget = 2usize;
                                    let preview_px =
                                        (app.settings.default_font_size * 1.25).clamp(11.0, 22.0);
                                    let preview_fid = app.font_mgr.resolve_preview_font(
                                        &app.settings.default_font,
                                        preview_px,
                                        &mut p_budget,
                                    );
                                    egui::Frame::new()
                                        .fill(pal.input_bg)
                                        .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(egui::Margin::symmetric(10, 7))
                                        .show(ui, |ui| {
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "Canlı Önizleme — {} ({:.0} pt)",
                                                    app.settings.default_font,
                                                    app.settings.default_font_size
                                                ))
                                                .font(regular_font(10.0))
                                                .color(pal.text_muted),
                                            );
                                            ui.add_space(2.0);
                                            ui.label(
                                                egui::RichText::new(
                                                    "AaBbCcÇçĞğİıÖöŞşÜü — Hızlı, temiz belge düzenleme 0123456789",
                                                )
                                                .font(preview_fid)
                                                .color(pal.text_primary),
                                            );
                                        });
                                    ui.add_space(10.0);
                                    changed |= ui
                                        .checkbox(
                                            &mut app.settings.auto_format_as_you_type,
                                            "Yazarken Otomatik Biçimlendir (- / 1. listeler, --- çizgi, © / → akıllı tipografi)",
                                        )
                                        .changed();
                                    if ui
                                        .checkbox(
                                            &mut app.settings.live_spellcheck,
                                            "Canlı Yazım Denetimi (olası yazım hatalarının altını kırmızı dalgalı çiz — F7)",
                                        )
                                        .changed()
                                    {
                                        app.live_spellcheck = app.settings.live_spellcheck;
                                        changed = true;
                                    }
                                    ui.add_space(10.0);
                                    ui.horizontal(|ui| {
                                        ui.label("Varsayılan Sayfa Boyutu:");
                                        for &sz in PageSize::ALL {
                                            if ui
                                                .selectable_label(
                                                    app.settings.default_page_size == sz,
                                                    format!("{:?}", sz),
                                                )
                                                .clicked()
                                            {
                                                app.settings.default_page_size = sz;
                                                changed = true;
                                            }
                                        }
                                    });
                                }
                                SettingsCategory::Save => {
                                    settings_heading(ui, &pal, "Kaydetme ve Otomatik Kurtarma");
                                    changed |= ui
                                        .checkbox(
                                            &mut app.settings.confirm_unsaved_on_close,
                                            "Kaydedilmemiş değişiklik varsa kapatırken kaydetme onayı sor",
                                        )
                                        .changed();
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        ui.label("Otomatik kurtarma (Auto-Recover) yedeği aralığı (dakika):");
                                        changed |= ui
                                            .add(
                                                egui::DragValue::new(
                                                    &mut app.settings.auto_recover_minutes,
                                                )
                                                .range(1..=60),
                                            )
                                            .changed();
                                    });
                                    ui.add_space(6.0);
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Kurtarma yolu: {}",
                                            crate::app::autorecover_path().display()
                                        ))
                                        .font(regular_font(10.5))
                                        .color(pal.text_muted),
                                    );
                                }
                                SettingsCategory::About => {
                                    settings_heading(ui, &pal, "AnvilWrite — Anvil Forge");
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Sürüm: v{}",
                                            CURRENT_VERSION
                                        ))
                                        .font(bold_font(14.0))
                                        .color(pal.word_blue_bright),
                                    );
                                    ui.label("Saf Rust (eframe/egui/glow) — Ultra hafif, yüksek performanslı yerel kelime işlemci.");
                                    ui.add_space(6.0);
                                    changed |= ui
                                        .checkbox(
                                            &mut app.settings.auto_check_updates,
                                            "Başlangıçta GitHub Releases güncellemelerini otomatik denetle",
                                        )
                                        .changed();
                                    ui.add_space(6.0);
                                    ui.label(format!(
                                        "Ayar dosyası: {}",
                                        crate::settings::AppSettings::config_path().display()
                                    ));
                                    ui.label(format!(
                                        "Algılanan sistem yazı tipi: {} aile (tembel yükleme)",
                                        app.font_mgr.family_names.len()
                                    ));
                                    ui.label(format!("Anlık Bellek (RAM): {:.1} MB", app.ram_mb));
                                    ui.add_space(8.0);
                                    if fluent_secondary_btn(ui, &pal, "Şimdi Güncellemeleri Denetle")
                                        .clicked()
                                    {
                                        app.trigger_update_check(ctx, true);
                                    }
                                }
                            }
                        });
                });
            });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if fluent_danger_btn(ui, &pal, "Varsayılanlara Sıfırla").clicked() {
                    app.settings = crate::settings::AppSettings::default();
                    app.settings.save();
                    changed = false;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if fluent_primary_btn(ui, &pal, "Tamam").clicked() {
                        close_clicked = true;
                    }
                    ui.label(
                        egui::RichText::new("Değişiklikler otomatik kaydedilir")
                            .font(regular_font(11.0))
                            .color(pal.text_muted),
                    );
                });
            });
        });

    if changed {
        app.settings.save();
    }
    app.show_settings = open && !close_clicked;
}

fn settings_heading(ui: &mut egui::Ui, pal: &WordPalette, title: &str) {
    ui.label(
        egui::RichText::new(title)
            .font(bold_font(13.0))
            .color(pal.word_blue_bright),
    );
    ui.add_space(4.0);
}

fn draw_update_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.update_dialog_open {
        return;
    }
    let pal = app.palette();
    let mut open = true;
    let resp = egui::Window::new("AnvilWrite — Güncelleme Kontrolü")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(380.0);
            if let Some(msg) = &app.update_message {
                ui.label(egui::RichText::new(msg).font(bold_font(12.5)));
            }
            if let Some(rel) = app.update_release.clone() {
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .id_salt("anvilwrite_update_notes_scroll")
                    .max_height(220.0)
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new(&rel.notes).color(pal.text_muted));
                    });
                ui.add_space(12.0);
                modal_footer_row(ui, |ui| {
                    if let Some(url) = rel.download_url {
                        if !app.update_downloading
                            && fluent_primary_btn(ui, &pal, "İndir ve Güncelle").clicked()
                        {
                            app.update_downloading = true;
                            app.update_message =
                                Some("Yeni sürüm indiriliyor, lütfen bekleyin...".to_string());
                            updater::download_and_install_async(
                                url,
                                rel.is_setup_installer,
                                app.update_tx.clone(),
                                ctx.clone(),
                            );
                        }
                    }
                    if fluent_secondary_btn(ui, &pal, "Daha Sonra").clicked() {
                        app.update_dialog_open = false;
                    }
                });
            } else {
                ui.add_space(14.0);
                modal_footer_row(ui, |ui| {
                    if fluent_primary_btn(ui, &pal, "Tamam").clicked() {
                        app.update_dialog_open = false;
                    }
                });
            }
        });
    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    if !open {
        app.update_dialog_open = false;
    }
}

fn draw_close_confirm_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_close_confirm {
        return;
    }
    let pal = app.palette();
    let resp = egui::Window::new("AnvilWrite — Değişiklikleri Kaydet")
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(390.0);
            let dirty_count = (if app.is_dirty { 1usize } else { 0 })
                + app
                    .tabs
                    .iter()
                    .enumerate()
                    .filter(|(i, t)| *i != app.active_doc_tab && t.is_dirty)
                    .count();
            let prompt = if dirty_count > 1 {
                format!(
                    "{} açık belgede kaydedilmemiş değişiklikler var. Kapatmadan önce tümünü kaydetmek istiyor musunuz?",
                    dirty_count
                )
            } else if !app.is_dirty {
                let bg_title = app
                    .tabs
                    .iter()
                    .enumerate()
                    .find(|(i, t)| *i != app.active_doc_tab && t.is_dirty)
                    .map(|(_, t)| t.doc.title.clone())
                    .unwrap_or_else(|| app.doc.title.clone());
                format!(
                    "\"{}\" sekmesindeki değişiklikleri kaydetmek istiyor musunuz?",
                    bg_title
                )
            } else {
                format!(
                    "\"{}\" belgesindeki değişiklikleri kaydetmek istiyor musunuz?",
                    app.doc.title
                )
            };
            ui.label(egui::RichText::new(prompt).font(bold_font(13.0)));
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("Kaydetmezseniz son yaptığınız düzenlemeler kaybolacaktır.")
                    .color(pal.text_muted),
            );
            ui.add_space(12.0);
            modal_footer_row(ui, |ui| {
                if fluent_secondary_btn(ui, &pal, "İptal").clicked() {
                    app.show_close_confirm = false;
                }
                if fluent_danger_btn(ui, &pal, "Kaydetme").clicked() {
                    crate::app::clear_autorecover_snapshot();
                    app.allow_close = true;
                    app.show_close_confirm = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                let save_lbl = if dirty_count > 1 { "Tümünü Kaydet" } else { "Kaydet" };
                if fluent_primary_btn(ui, &pal, save_lbl).clicked() {
                    let mut all_saved = true;
                    if app.is_dirty && !app.save_current() {
                        all_saved = false;
                    }
                    if all_saved {
                        let dirty_bg: Vec<usize> = app
                            .tabs
                            .iter()
                            .enumerate()
                            .filter(|(i, t)| *i != app.active_doc_tab && t.is_dirty)
                            .map(|(i, _)| i)
                            .collect();
                        for ti in dirty_bg {
                            app.switch_doc_tab(ti);
                            if app.is_dirty && !app.save_current() {
                                all_saved = false;
                                break;
                            }
                        }
                    }
                    if all_saved {
                        app.allow_close = true;
                        app.show_close_confirm = false;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            });
        });
    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    let _ = Color32::TRANSPARENT;
}

fn draw_autorecover_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    let Some(recovered) = app.pending_recovery.clone() else {
        return;
    };
    let pal = app.palette();
    let resp = egui::Window::new("AnvilWrite — Otomatik Belge Kurtarma")
        .collapsible(false)
        .resizable(false)
        .auto_sized()
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(400.0);
            ui.label(
                egui::RichText::new(format!(
                    "\"{}\" için kaydedilmemiş otomatik kurtarma yedeği bulundu.",
                    recovered.title
                ))
                .font(bold_font(12.8)),
            );
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("Bu belgeyi kaldığınız yerden geri yüklemek ister misiniz?")
                    .color(pal.text_muted),
            );
            ui.add_space(12.0);
            modal_footer_row(ui, |ui| {
                if fluent_primary_btn(ui, &pal, "Belgeyi Kurtar").clicked() {
                    app.doc = recovered;
                    app.is_dirty = true;
                    app.stats_dirty = true;
                    app.pending_recovery = None;
                    crate::app::clear_autorecover_snapshot();
                    app.status_message = "Otomatik kurtarma belgesi geri yüklendi.".to_string();
                }
                if fluent_danger_btn(ui, &pal, "Yedeği Sil").clicked() {
                    app.pending_recovery = None;
                    crate::app::clear_autorecover_snapshot();
                }
            });
        });
    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
}

/// AES-256-CTR + HMAC-SHA256 parola korumalı `.awdoc` kaydetme ve açma modalları.
fn draw_password_modals(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    let pal = app.palette();

    // 1. Parolalı Şifreli Kaydet Modalı
    if app.show_password_save_modal {
        let mut open = true;
        let resp = egui::Window::new("Parolalı Şifreli Kaydet (AES-256 .awdoc)")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .auto_sized()
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(390.0);
                ui.label(
                    egui::RichText::new("Belge AES-256-CTR + PBKDF2-HMAC-SHA256 + HMAC-SHA256 ile korunur.")
                        .font(regular_font(11.0))
                        .color(pal.text_muted),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Parola:         ");
                    ui.add(
                        egui::TextEdit::singleline(&mut app.password_draft)
                            .password(true)
                            .desired_width(240.0),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Parola Tekrar:");
                    ui.add(
                        egui::TextEdit::singleline(&mut app.password_confirm)
                            .password(true)
                            .desired_width(240.0),
                    );
                });
                if let Some(err) = &app.password_error {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(err)
                            .font(bold_font(11.0))
                            .color(Color32::from_rgb(220, 38, 38)),
                    );
                }
                ui.add_space(10.0);
                modal_footer_row(ui, |ui| {
                    if fluent_primary_btn(ui, &pal, "Şifreli Kaydet").clicked() {
                        if app.password_draft.len() < 4 {
                            app.password_error = Some("Parola en az 4 karakter olmalıdır.".to_string());
                        } else if app.password_draft != app.password_confirm {
                            app.password_error = Some("Parolalar eşleşmiyor.".to_string());
                        } else {
                            let suggested = format!("{}.awdoc", app.doc.title.replace(' ', "_"));
                            if let Some(path) = rfd::FileDialog::new()
                                .set_title("Şifreli Belge Kaydet (.awdoc)")
                                .set_file_name(&suggested)
                                .add_filter("Şifreli AnvilWrite (*.awdoc)", &["awdoc"])
                                .save_file()
                            {
                                match anvilwrite_io::save_encrypted_docx(
                                    &app.doc,
                                    &path,
                                    &app.password_draft,
                                ) {
                                    Ok(()) => {
                                        app.file_path = Some(path.clone());
                                        app.is_dirty = false;
                                        crate::app::clear_autorecover_snapshot();
                                        app.show_password_save_modal = false;
                                        app.password_draft.clear();
                                        app.password_confirm.clear();
                                        app.password_error = None;
                                        app.status_message = format!(
                                            "AES-256 şifreli belge kaydedildi: {}",
                                            path.display()
                                        );
                                    }
                                    Err(e) => {
                                        app.password_error = Some(format!("Kaydetme hatası: {}", e));
                                    }
                                }
                            }
                        }
                    }
                    if fluent_secondary_btn(ui, &pal, "İptal").clicked() {
                        app.show_password_save_modal = false;
                        app.password_draft.clear();
                        app.password_confirm.clear();
                        app.password_error = None;
                    }
                });
            });
        if let Some(r) = resp {
            app.telemetry.last_modal_rect = Some(r.response.rect);
        }
        if !open {
            app.show_password_save_modal = false;
        }
    }

    // 2. Şifreli `.awdoc` Dosyasını Açma Parola Modalı
    if let Some(enc_path) = app.pending_encrypted_path.clone() {
        let mut open = true;
        let fname = enc_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("Belge.awdoc");
        let resp = egui::Window::new(format!("Şifreli Belgeyi Aç — {}", fname))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .auto_sized()
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(370.0);
                ui.label("Bu belge AES-256 ile korunmaktadır. Açmak için parolayı girin:");
                ui.add_space(6.0);
                let te = ui.add(
                    egui::TextEdit::singleline(&mut app.password_draft)
                        .password(true)
                        .desired_width(346.0),
                );
                let enter_submit = te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if let Some(err) = &app.password_error {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(err)
                            .font(bold_font(11.0))
                            .color(Color32::from_rgb(220, 38, 38)),
                    );
                }
                ui.add_space(10.0);
                modal_footer_row(ui, |ui| {
                    if fluent_primary_btn(ui, &pal, "Kilidi Aç").clicked() || enter_submit {
                        let pw = app.password_draft.clone();
                        app.unlock_encrypted_path(enc_path.clone(), &pw);
                    }
                    if fluent_secondary_btn(ui, &pal, "İptal").clicked() {
                        app.pending_encrypted_path = None;
                        app.password_draft.clear();
                        app.password_error = None;
                    }
                });
            });
        if let Some(r) = resp {
            app.telemetry.last_modal_rect = Some(r.response.rect);
        }
        if !open {
            app.pending_encrypted_path = None;
            app.password_draft.clear();
            app.password_error = None;
        }
    }
}

/// UI/UX Pro Max — MS Word 365 tarzı Yazdır Penceresi (`Ctrl+P`):
/// AnvilGrid ile birebir uyumlu iki sütunlu tasarım, tam ortalanmış gerçek Dikey/Yatay kağıt baskı önizlemesi
/// ve etkileşimli çoklu sayfa / sayfa aralığı seçici (`1, 3, 5-8` + tıklanabilir sayfa çipleri)!
fn draw_print_modal(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if !app.show_print_modal {
        return;
    }
    app.poll_async_printers();
    let pal = app.palette();
    let mut open = app.show_print_modal;
    let page_slices = AnvilWriteApp::split_doc_into_print_pages(&app.doc);
    let total_pages = page_slices.len().max(1);
    app.print_preview_page = app.print_preview_page.min(total_pages - 1);

    let custom_parse = if app.print_range_mode == 2 {
        Some(AnvilWriteApp::parse_print_page_range(
            &app.print_page_range,
            total_pages,
        ))
    } else {
        None
    };
    let selected_pages = app.resolved_selected_print_pages(total_pages);
    let can_print = !selected_pages.is_empty();

    let screen = ctx.screen_rect();
    let modal_w = (screen.width() - 36.0).clamp(760.0, 892.0);
    let modal_h = (screen.height() - 64.0).clamp(440.0, 534.0);
    let left_w = 344.0_f32;
    let scroll_h = (modal_h - 86.0).max(260.0);
    let stage_w = (modal_w - left_w - 46.0).max(360.0);
    let stage_h = (modal_h - 42.0).max(320.0);

    let resp = egui::Window::new("Yazdır — AnvilWrite (Ctrl+P)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(modal_w, modal_h))
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                // ── SOL SÜTUN: MS Word 365 Yazdırma Ayarları ──
                ui.vertical(|ui| {
                    ui.set_width(left_w);
                    egui::ScrollArea::vertical()
                        .id_salt("anvilwrite_print_settings_scroll")
                        .max_height(scroll_h)
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new("Yazıcı ve Kopya")
                                    .font(bold_font(12.2))
                                    .color(pal.word_blue_bright),
                            );
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                egui::ComboBox::from_id_salt("anvilwrite_print_printer_combo")
                                    .width(266.0)
                                    .selected_text(&app.print_selected_printer)
                                    .show_ui(ui, |ui| {
                                        let list = app.print_printers.clone();
                                        for pr in list {
                                            if ui
                                                .selectable_label(app.print_selected_printer == pr, &pr)
                                                .clicked()
                                            {
                                                app.print_selected_printer = pr;
                                            }
                                        }
                                    });
                                let ref_lbl = if app.print_printers_loading { "..." } else { "Yenile" };
                                if ui
                                    .add_enabled(
                                        !app.print_printers_loading,
                                        egui::Button::new(ref_lbl).small(),
                                    )
                                    .on_hover_text("Windows yazıcı listesini yeniden tara")
                                    .clicked()
                                {
                                    app.start_async_printer_discovery();
                                }
                            });
                            ui.add_space(5.0);
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Kopya Sayısı:").font(bold_font(11.0)));
                                ui.add(
                                    egui::DragValue::new(&mut app.print_copies)
                                        .range(1..=99)
                                        .speed(0.2),
                                );
                            });

                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(6.0);

                            // ── SAYFA ARALIĞI VE ÇOKLU SAYFA SEÇİMİ ──
                            ui.label(
                                egui::RichText::new("Sayfa Aralığı ve Seçimi")
                                    .font(bold_font(12.2))
                                    .color(pal.word_blue_bright),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new("Baskı Sayfaları:")
                                    .font(bold_font(10.5))
                                    .color(pal.text_muted),
                            );
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                if print_seg_btn(ui, &pal, "Tüm Sayfalar", app.print_range_mode == 0)
                                    .clicked()
                                {
                                    app.print_range_mode = 0;
                                }
                                if print_seg_btn(ui, &pal, "Geçerli Sayfa", app.print_range_mode == 1)
                                    .clicked()
                                {
                                    app.print_range_mode = 1;
                                }
                                if print_seg_btn(ui, &pal, "Özel / Seç", app.print_range_mode == 2)
                                    .clicked()
                                {
                                    app.print_range_mode = 2;
                                    if app.print_page_range.trim().is_empty() {
                                        app.print_page_range = if total_pages > 1 {
                                            format!("1-{}", total_pages)
                                        } else {
                                            "1".to_string()
                                        };
                                    }
                                }
                            });

                            if app.print_range_mode == 2 {
                                ui.add_space(4.0);
                                ui.add(
                                    egui::TextEdit::singleline(&mut app.print_page_range)
                                        .desired_width(328.0)
                                        .hint_text(format!(
                                            "Ör: 1, 3, 5-{} (veya sağdan sayfa tıklayın)",
                                            total_pages
                                        )),
                                );
                                match &custom_parse {
                                    Some(Ok(v)) => {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "Yazdırılacak ({} sayfa): {}",
                                                v.len(),
                                                AnvilWriteApp::format_print_page_selection(v)
                                            ))
                                            .font(regular_font(10.2))
                                            .color(pal.word_blue_bright),
                                        );
                                    }
                                    Some(Err(err)) => {
                                        ui.label(
                                            egui::RichText::new(err)
                                                .font(regular_font(10.2))
                                                .color(Color32::from_rgb(220, 68, 68)),
                                        );
                                    }
                                    None => {}
                                }
                            } else {
                                let info = if app.print_range_mode == 1 {
                                    format!(
                                        "Yalnızca geçerli sayfa ({} / {}) yazdırılacak.",
                                        app.print_preview_page + 1,
                                        total_pages
                                    )
                                } else {
                                    format!("Toplam {} sayfanın tamamı yazdırılacak.", total_pages)
                                };
                                ui.label(
                                    egui::RichText::new(info)
                                        .font(regular_font(10.2))
                                        .color(pal.text_muted),
                                );
                            }

                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(6.0);

                            ui.label(
                                egui::RichText::new("Düzen ve Kağıt")
                                    .font(bold_font(12.2))
                                    .color(pal.word_blue_bright),
                            );
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("Yönlendirme:").font(bold_font(11.0)));
                                let is_port = app.doc.page_setup.orientation
                                    == anvilwrite_core::Orientation::Portrait;
                                if print_seg_btn(ui, &pal, "Dikey", is_port).clicked() {
                                    app.snapshot_before_edit();
                                    app.doc.page_setup.orientation =
                                        anvilwrite_core::Orientation::Portrait;
                                    app.print_range_mode = 0;
                                    app.print_page_range.clear();
                                    app.mark_modified();
                                }
                                if print_seg_btn(ui, &pal, "Yatay", !is_port).clicked() {
                                    app.snapshot_before_edit();
                                    app.doc.page_setup.orientation =
                                        anvilwrite_core::Orientation::Landscape;
                                    app.print_range_mode = 0;
                                    app.print_page_range.clear();
                                    app.mark_modified();
                                }
                            });

                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                egui::ComboBox::from_id_salt("anvilwrite_print_pagesize")
                                    .width(168.0)
                                    .selected_text(app.doc.page_setup.size.label_tr())
                                    .show_ui(ui, |ui| {
                                        for &ps in PageSize::ALL {
                                            if ui
                                                .selectable_label(
                                                    app.doc.page_setup.size == ps,
                                                    ps.label_tr(),
                                                )
                                                .clicked()
                                            {
                                                app.snapshot_before_edit();
                                                app.doc.page_setup.size = ps;
                                                app.print_range_mode = 0;
                                                app.print_page_range.clear();
                                                app.mark_modified();
                                            }
                                        }
                                    });
                                let m = app.doc.page_setup.margins;
                                let active_preset_idx = if m.left_mm < 15.0 {
                                    1usize
                                } else if m.left_mm < 22.0 {
                                    2usize
                                } else if m.left_mm > 36.0 {
                                    3usize
                                } else {
                                    0usize
                                };
                                let m_lbl = match active_preset_idx {
                                    1 => "Kenar: Dar",
                                    2 => "Kenar: Orta",
                                    3 => "Kenar: Geniş",
                                    _ => "Kenar: Normal",
                                };
                                egui::ComboBox::from_id_salt("anvilwrite_print_margins")
                                    .width(134.0)
                                    .selected_text(m_lbl)
                                    .show_ui(ui, |ui| {
                                        for (pi, (lbl, preset)) in [
                                            ("Normal (2.54 cm)", anvilwrite_core::PageMargins::normal()),
                                            ("Dar (1.27 cm)", anvilwrite_core::PageMargins::narrow()),
                                            ("Orta (1.91 cm)", anvilwrite_core::PageMargins::moderate()),
                                            ("Geniş (5.08 cm)", anvilwrite_core::PageMargins::wide()),
                                        ]
                                        .into_iter()
                                        .enumerate()
                                        {
                                            if ui.selectable_label(active_preset_idx == pi, lbl).clicked() {
                                                app.snapshot_before_edit();
                                                app.doc.page_setup.margins = preset;
                                                app.print_range_mode = 0;
                                                app.print_page_range.clear();
                                                app.mark_modified();
                                            }
                                        }
                                    });
                            });

                            ui.add_space(8.0);
                            let mut show_pnum = app.doc.page_setup.show_page_numbers;
                            if ui.checkbox(&mut show_pnum, "Altbilgide Sayfa Numarası Göster").changed() {
                                app.snapshot_before_edit();
                                app.doc.page_setup.show_page_numbers = show_pnum;
                                app.mark_modified();
                            }
                            let mut diff_first = app.doc.page_setup.different_first_page;
                            if ui.checkbox(&mut diff_first, "İlk Sayfada Üst/Alt Bilgiyi Gizle").changed() {
                                app.snapshot_before_edit();
                                app.doc.page_setup.different_first_page = diff_first;
                                app.mark_modified();
                            }

                            ui.add_space(8.0);
                            Frame::new()
                                .fill(pal.input_bg)
                                .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{} sayfa ({} seçili) • {} sözcük • {}",
                                            total_pages,
                                            selected_pages.len(),
                                            app.stats.words,
                                            app.doc.page_setup.size.label_tr()
                                        ))
                                        .font(regular_font(10.5))
                                        .color(pal.text_muted),
                                    );
                                });
                        });

                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);
                    let is_pdf_printer = app.print_selected_printer.contains("PDF");
                    ui.horizontal(|ui| {
                        let primary_lbl = if is_pdf_printer {
                            "PDF Kaydet"
                        } else {
                            "Yazdır"
                        };
                        ui.add_enabled_ui(can_print, |ui| {
                            if fluent_primary_btn(ui, &pal, primary_lbl).clicked() {
                                app.show_print_modal = false;
                                if is_pdf_printer {
                                    app.export_pdf_dialog(true);
                                } else {
                                    app.print_current_document();
                                }
                            }
                            if !is_pdf_printer && fluent_secondary_btn(ui, &pal, "PDF Kaydet...").clicked() {
                                app.show_print_modal = false;
                                app.export_pdf_dialog(true);
                            }
                        });
                        if fluent_secondary_btn(ui, &pal, "Kapat").clicked() {
                            app.show_print_modal = false;
                        }
                    });
                });

                ui.add_space(10.0);

                // ── SAĞ SÜTUN: Gerçek Kağıt Baskı Önizlemesi (Şablon İpucu Metni YOK!) ──
                // KRİTİK: `horizontal_top` içinde `Frame::show` yatay düzeni miras alır;
                // içini mutlaka `ui.vertical(...)` ile sarmalayarak başlık + ortalanmış kağıt + sayfa çiplerini dikey diz!
                Frame::new()
                    .fill(if pal.dark {
                        pal.canvas_bg
                    } else {
                        Color32::from_rgb(226, 232, 240)
                    })
                    .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_min_size(Vec2::new(stage_w, stage_h));
                            ui.set_max_size(Vec2::new(stage_w, stage_h));
                            draw_real_print_page_preview(
                                ui,
                                &pal,
                                app,
                                &page_slices,
                                &selected_pages,
                            );
                        });
                    });
            });
        });
    if let Some(r) = resp {
        app.telemetry.last_modal_rect = Some(r.response.rect);
    }
    if !open {
        app.show_print_modal = false;
    }
}

fn print_seg_btn(ui: &mut egui::Ui, pal: &WordPalette, label: &str, active: bool) -> egui::Response {
    let w = (label.chars().count() as f32 * 6.8 + 18.0).max(52.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let fill = if active {
        pal.word_blue
    } else if resp.hovered() {
        pal.btn_hover_bg
    } else {
        pal.input_bg
    };
    ui.painter().rect_filled(rect, CornerRadius::same(5), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0_f32, if active { pal.word_blue_bright } else { pal.ribbon_border }),
        egui::StrokeKind::Inside,
    );
    let fg = if active { Color32::WHITE } else { pal.text_primary };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        bold_font(10.6),
        fg,
    );
    resp
}

fn toggle_writer_print_page(
    app: &mut AnvilWriteApp,
    page_num: usize,
    total_pages: usize,
    current_selected: &[usize],
    exclusive_start_from_all: bool,
) {
    let mut set: std::collections::BTreeSet<usize> = current_selected.iter().copied().collect();
    if app.print_range_mode == 0 && exclusive_start_from_all {
        set.clear();
        set.insert(page_num);
    } else if set.contains(&page_num) {
        if set.len() > 1 {
            set.remove(&page_num);
        }
    } else {
        set.insert(page_num);
    }
    let list: Vec<usize> = set.into_iter().collect();
    if list.len() == total_pages {
        app.print_range_mode = 0;
        app.print_page_range.clear();
    } else {
        app.print_range_mode = 2;
        app.print_page_range = AnvilWriteApp::format_print_page_selection(&list);
    }
}

/// Gerçek baskı önizlemesi: boş belgede hiçbir şablon ipucu yazısı göstermez;
/// tam ortalanmış gerçek A4/Letter/A5/Legal Dikey/Yatay kağıt, kenar boşluğu, üst/alt bilgi,
/// belge blokları ve etkileşimli çoklu sayfa seçici çubuğunu çizer!
fn draw_real_print_page_preview(
    ui: &mut egui::Ui,
    pal: &WordPalette,
    app: &mut AnvilWriteApp,
    page_slices: &[Vec<usize>],
    selected_pages: &[usize],
) {
    let total_pages = page_slices.len().max(1);
    let cur_idx = app.print_preview_page.min(total_pages - 1);
    let page_num = cur_idx + 1;
    let landscape = app.doc.page_setup.orientation == anvilwrite_core::Orientation::Landscape;
    let is_selected = selected_pages.contains(&page_num);

    // 1. Üst Önizleme Başlık Çubuğu (tam genişlik 492px)
    ui.horizontal(|ui| {
        ui.set_width(492.0);
        ui.label(
            egui::RichText::new(format!(
                "Baskı Önizleme — {} ({})",
                app.doc.page_setup.size.label_tr().split(' ').next().unwrap_or("A4"),
                if landscape { "Yatay" } else { "Dikey" }
            ))
            .font(bold_font(11.6))
            .color(pal.text_primary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Geçerli sayfayı yazdırmaya dahil et / çıkar hapı
            let inc_lbl = if is_selected { "Seçili" } else { "Atla" };
            let (tr, tresp) = ui.allocate_exact_size(Vec2::new(52.0, 22.0), Sense::click());
            if tresp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            ui.painter().rect_filled(
                tr,
                CornerRadius::same(11),
                if is_selected { pal.word_blue } else { pal.input_bg },
            );
            ui.painter().rect_stroke(
                tr,
                CornerRadius::same(11),
                Stroke::new(
                    1.0_f32,
                    if is_selected { pal.word_blue_bright } else { pal.ribbon_border },
                ),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                tr.center(),
                Align2::CENTER_CENTER,
                inc_lbl,
                bold_font(9.8),
                if is_selected { Color32::WHITE } else { pal.text_muted },
            );
            if tresp
                .on_hover_text("Bu sayfayı yazdırma listesine ekle / çıkar")
                .clicked()
            {
                toggle_writer_print_page(app, page_num, total_pages, selected_pages, false);
            }

            ui.add_space(4.0);
            let (rr, rresp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
            if rresp.hovered() && cur_idx + 1 < total_pages {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                ui.painter().rect_filled(rr, CornerRadius::same(4), pal.btn_hover_bg);
            }
            paint_chevron_right(
                ui.painter(),
                rr.center(),
                if cur_idx + 1 < total_pages { pal.text_primary } else { pal.text_muted },
            );
            if rresp.on_hover_text("Sonraki Sayfa").clicked() && cur_idx + 1 < total_pages {
                app.print_preview_page = cur_idx + 1;
            }

            ui.label(
                egui::RichText::new(format!("Sayfa {} / {}", page_num, total_pages))
                    .font(bold_font(10.6))
                    .color(pal.text_muted),
            );

            let (lr, lresp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
            if lresp.hovered() && cur_idx > 0 {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                ui.painter().rect_filled(lr, CornerRadius::same(4), pal.btn_hover_bg);
            }
            paint_chevron_left(
                ui.painter(),
                lr.center(),
                if cur_idx > 0 { pal.text_primary } else { pal.text_muted },
            );
            if lresp.on_hover_text("Önceki Sayfa").clicked() && cur_idx > 0 {
                app.print_preview_page = cur_idx - 1;
            }
        });
    });

    ui.add_space(8.0);

    // 2. Ortalanmış Kağıt Önizleme Sahnesi (tam genişlik 492px, sıfır taşma!)
    let stage_w = 492.0_f32;
    let stage_h = 412.0_f32;
    let (stage_rect, _) = ui.allocate_exact_size(Vec2::new(stage_w, stage_h), Sense::hover());

    // Gerçek belge kağıt oranına göre sahneye kusursuz sığdır
    let (mm_w, mm_h) = app.doc.page_setup.dimensions_mm();
    let max_pw = stage_w - 28.0;
    let max_ph = stage_h - 22.0;
    let fit = (max_pw / mm_w.max(1.0)).min(max_ph / mm_h.max(1.0));
    let paper_w = (mm_w * fit).round();
    let paper_h = (mm_h * fit).round();
    let paper_rect = Rect::from_center_size(stage_rect.center(), Vec2::new(paper_w, paper_h));

    // Telemetri: testler kağıdın sahne içine tam oturduğunu ve ortalandığını doğrular!
    app.telemetry.last_print_stage_rect = Some(stage_rect);
    app.telemetry.last_print_paper_rect = Some(paper_rect);

    let paper_bg = app
        .doc
        .page_setup
        .page_color
        .map(|c| Color32::from_rgb(c.r, c.g, c.b))
        .unwrap_or(Color32::WHITE);

    let painter = ui.painter();
    painter.rect_filled(
        paper_rect.translate(Vec2::new(3.0, 5.0)),
        CornerRadius::same(2),
        Color32::from_black_alpha(65),
    );
    painter.rect_filled(paper_rect, CornerRadius::same(2), paper_bg);
    painter.rect_stroke(
        paper_rect,
        CornerRadius::same(2),
        Stroke::new(
            1.2_f32,
            if is_selected {
                Color32::from_rgb(192, 200, 210)
            } else {
                Color32::from_rgb(200, 120, 120)
            },
        ),
        egui::StrokeKind::Inside,
    );

    let scale = (paper_w / (mm_w * 3.7795).max(300.0)).clamp(0.28, 0.65);
    let pad_l = (app.doc.page_setup.margins.left_mm * 2.834 * scale).clamp(12.0, 42.0);
    let pad_r = (app.doc.page_setup.margins.right_mm * 2.834 * scale).clamp(12.0, 42.0);
    let pad_t = (app.doc.page_setup.margins.top_mm * 2.834 * scale).clamp(12.0, 40.0);
    let pad_b = (app.doc.page_setup.margins.bottom_mm * 2.834 * scale).clamp(12.0, 40.0);
    let pad_y = pad_t;
    let inner = Rect::from_min_max(
        Pos2::new(paper_rect.min.x + pad_l, paper_rect.min.y + pad_t),
        Pos2::new(paper_rect.max.x - pad_r, paper_rect.max.y - pad_b),
    );
    // Sayfa kenarlığı ve filigran önizlemesi
    match app.doc.page_setup.page_border {
        anvilwrite_core::PageBorderStyle::None => {}
        bstyle => {
            let bc = app.doc.page_setup.page_border_color;
            let bw = match bstyle {
                anvilwrite_core::PageBorderStyle::Thin => 0.8_f32,
                anvilwrite_core::PageBorderStyle::Double => 1.4_f32,
                _ => 2.0_f32,
            };
            painter.rect_stroke(
                paper_rect.shrink(4.0),
                CornerRadius::ZERO,
                Stroke::new(bw, Color32::from_rgb(bc.r, bc.g, bc.b)),
                egui::StrokeKind::Inside,
            );
        }
    }
    if let Some(wm) = &app.doc.page_setup.watermark {
        let a = (wm.opacity.clamp(0.08, 0.4) * 255.0).round() as u8;
        painter.text(
            paper_rect.center(),
            Align2::CENTER_CENTER,
            &wm.text,
            bold_font(22.0),
            Color32::from_rgba_unmultiplied(wm.color.r, wm.color.g, wm.color.b, a),
        );
    }
    let suppress_hf = page_num == 1 && app.doc.page_setup.different_first_page;

    // Gerçek Üstbilgi (yalnızca belgede varsa!)
    if !suppress_hf && !app.doc.page_setup.header_text.trim().is_empty() {
        painter.text(
            Pos2::new(inner.max.x, paper_rect.min.y + pad_y * 0.48),
            Align2::RIGHT_CENTER,
            app.doc.page_setup.header_text.trim(),
            regular_font(6.8),
            Color32::from_gray(120),
        );
    }

    // Sayfadaki henüz açılmamış görsellerin GPU dokularını baskı önizlemeden önce tembel yükle!
    let slice = &page_slices[cur_idx];
    let pending_imgs: Vec<anvilwrite_core::ImageBlock> = slice
        .iter()
        .filter_map(|&b_idx| match &app.doc.blocks[b_idx] {
            Block::Image(im) => {
                let k = (im.id, im.flip_horizontal, im.flip_vertical, im.rotation_deg % 360);
                if !app.image_textures.contains_key(&k) {
                    Some(im.clone())
                } else {
                    None
                }
            }
            _ => None,
        })
        .collect();
    for im in &pending_imgs {
        crate::editor::ensure_image_texture(app, ui.ctx(), im);
    }

    // Sayfadaki gerçek belge bloklarını kağıt içine kırparak ölçekli çiz (boşsa tertemiz beyaz sayfa!)
    let inner_painter = painter.with_clip_rect(inner);
    let mut y = inner.min.y;
    for &b_idx in slice {
        if y >= inner.max.y - 4.0 {
            break;
        }
        match &app.doc.blocks[b_idx] {
            Block::Paragraph(p) => {
                let txt = p.plain_text();
                if txt.trim().is_empty() {
                    y += 7.0;
                    continue;
                }
                let st = p.primary_style();
                let fs = (st.font_size * scale * 1.12).clamp(5.8, 14.5);
                let col = st
                    .color
                    .map(|c| Color32::from_rgb(c.r, c.g, c.b))
                    .unwrap_or(Color32::from_rgb(24, 28, 34));
                let font = if st.bold { bold_font(fs) } else { regular_font(fs) };
                if let Some((toc_t, toc_p)) = p.parse_toc_entry() {
                    let ind = (p.indent_left_pt * scale).min(30.0);
                    inner_painter.text(
                        Pos2::new(inner.min.x + ind, y),
                        Align2::LEFT_TOP,
                        toc_t,
                        font.clone(),
                        col,
                    );
                    inner_painter.text(
                        Pos2::new(inner.max.x, y),
                        Align2::RIGHT_TOP,
                        toc_p,
                        font,
                        col,
                    );
                    y += fs * 1.45;
                    continue;
                }
                let hp = app.doc.heading_number_prefix(b_idx);
                let display = if !hp.is_empty() && !txt.trim_start().starts_with(hp.trim()) {
                    format!("{}{}", hp, txt)
                } else {
                    txt
                };
                let ind = (p.indent_left_pt * scale).min(24.0);
                let wrap_w = match p.alignment {
                    Alignment::Left | Alignment::Justify => (inner.width() - ind).max(40.0),
                    _ => inner.width(),
                };
                let galley = inner_painter.layout(display, font, col, wrap_w);
                let gx = match p.alignment {
                    Alignment::Center => inner.min.x + ((inner.width() - galley.size().x) * 0.5).max(0.0),
                    Alignment::Right => (inner.max.x - galley.size().x).max(inner.min.x),
                    Alignment::Left | Alignment::Justify => inner.min.x + ind,
                };
                let gh = galley.size().y;
                if let Some(shd) = p.shading {
                    inner_painter.rect_filled(
                        Rect::from_min_size(Pos2::new(inner.min.x + ind, y), Vec2::new(wrap_w, gh + 2.0)),
                        CornerRadius::same(1),
                        Color32::from_rgb(shd.r, shd.g, shd.b),
                    );
                }
                inner_painter.galley(Pos2::new(gx, y), galley, col);
                y += gh + (p.space_after_pt * scale).clamp(2.5, 8.0);
            }
            Block::HorizontalRule => {
                inner_painter.line_segment(
                    [Pos2::new(inner.min.x, y + 3.0), Pos2::new(inner.max.x, y + 3.0)],
                    Stroke::new(0.7_f32, Color32::from_gray(175)),
                );
                y += 8.0;
            }
            Block::Table(t) => {
                let rows = t.rows.len().min(12).max(1);
                let cols = t.col_count().min(8).max(1);
                let rh = 10.5_f32;
                let cw = inner.width() / cols as f32;
                for r in 0..rows {
                    if y + rh > inner.max.y {
                        break;
                    }
                    for c in 0..cols {
                        let Some(cell) = t.rows.get(r).and_then(|rw| rw.get(c)) else {
                            continue;
                        };
                        if cell.merged_hidden {
                            continue;
                        }
                        let cs = cell.col_span.max(1).min(cols - c);
                        let rs = cell.row_span.max(1).min(rows - r);
                        let cr = Rect::from_min_size(
                            Pos2::new(inner.min.x + c as f32 * cw, y),
                            Vec2::new(cw * cs as f32, rh * rs as f32),
                        );
                        if let Some(shd) = cell.shading {
                            inner_painter.rect_filled(cr, CornerRadius::ZERO, Color32::from_rgb(shd.r, shd.g, shd.b));
                        } else if r == 0 && t.header_row {
                            inner_painter.rect_filled(cr, CornerRadius::ZERO, Color32::from_rgb(235, 241, 250));
                        }
                        if t.show_borders {
                            inner_painter.rect_stroke(cr, CornerRadius::ZERO, Stroke::new(0.5_f32, Color32::from_gray(185)), egui::StrokeKind::Inside);
                        }
                        let cell_p = inner_painter.with_clip_rect(cr.shrink(1.0));
                        let f = if cell.bold || (r == 0 && t.header_row) {
                            bold_font(5.6)
                        } else {
                            regular_font(5.6)
                        };
                        cell_p.text(Pos2::new(cr.min.x + 2.0, cr.center().y), Align2::LEFT_CENTER, &cell.text, f, Color32::from_gray(35));
                    }
                    y += rh;
                }
                y += 5.0;
            }
            Block::Image(im) => {
                let rotated_90 = (im.rotation_deg % 180) == 90;
                let (bw, bh) = if rotated_90 {
                    (im.height_pt.max(24.0), im.width_pt.max(24.0))
                } else {
                    (im.width_pt.max(24.0), im.height_pt.max(24.0))
                };
                let raw_w = (bw * 1.333 * scale).max(20.0);
                let raw_h = (bh * 1.333 * scale).max(16.0);
                let ir = if im.position_mode == anvilwrite_core::ImagePositionMode::FreeFloating {
                    let fk = ((paper_rect.width() - 8.0) / raw_w)
                        .min((paper_rect.height() - 8.0) / raw_h)
                        .min(1.0);
                    let w = (raw_w * fk).max(18.0);
                    let h = (raw_h * fk).max(14.0);
                    let fx = (paper_rect.min.x + im.pos_x_pt * 1.333 * scale)
                        .clamp(paper_rect.min.x + 4.0, (paper_rect.max.x - w - 4.0).max(paper_rect.min.x + 4.0));
                    let fy = (paper_rect.min.y + im.pos_y_pt * 1.333 * scale)
                        .clamp(paper_rect.min.y + 4.0, (paper_rect.max.y - h - 4.0).max(paper_rect.min.y + 4.0));
                    Rect::from_min_size(Pos2::new(fx, fy), Vec2::new(w, h))
                } else {
                    let avail_h = (inner.max.y - y).max(18.0);
                    let fit_k = (inner.width() / raw_w).min(avail_h / raw_h).min(1.0);
                    let w = (raw_w * fit_k).max(18.0);
                    let h = (raw_h * fit_k).max(14.0);
                    let x = match im.alignment {
                        Alignment::Center => inner.min.x + ((inner.width() - w) * 0.5).max(0.0),
                        Alignment::Right => (inner.max.x - w).max(inner.min.x),
                        _ => inner.min.x,
                    };
                    let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
                    y += h + 6.0;
                    rect
                };
                let key = (im.id, im.flip_horizontal, im.flip_vertical, im.rotation_deg % 360);
                let img_p = if im.position_mode == anvilwrite_core::ImagePositionMode::FreeFloating {
                    painter.with_clip_rect(paper_rect)
                } else {
                    inner_painter.clone()
                };
                if let Some(tex) = app.image_textures.get(&key) {
                    img_p.image(tex.id(), ir, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                } else {
                    img_p.rect_filled(ir, CornerRadius::same(2), Color32::from_rgb(236, 242, 250));
                    img_p.rect_stroke(ir, CornerRadius::same(2), Stroke::new(0.6_f32, Color32::from_gray(170)), egui::StrokeKind::Inside);
                }
            }
            Block::Callout(cb) => {
                let body_galley = inner_painter.layout(
                    cb.body.clone(),
                    regular_font(5.6),
                    Color32::from_rgb(30, 41, 59),
                    (inner.width() - 12.0).max(40.0),
                );
                let h = (15.0 + body_galley.size().y.min(34.0) + 5.0).max(22.0);
                let cr = Rect::from_min_size(Pos2::new(inner.min.x, y), Vec2::new(inner.width(), h));
                let bg = cb.kind.bg_color();
                let acc = cb.kind.accent_color();
                inner_painter.rect_filled(cr, CornerRadius::same(2), Color32::from_rgb(bg.r, bg.g, bg.b));
                inner_painter.rect_filled(
                    Rect::from_min_size(cr.min, Vec2::new(2.5, h)),
                    CornerRadius::ZERO,
                    Color32::from_rgb(acc.r, acc.g, acc.b),
                );
                inner_painter.text(Pos2::new(cr.min.x + 6.0, cr.min.y + 4.0), Align2::LEFT_TOP, &cb.title, bold_font(6.2), Color32::from_rgb(acc.r, acc.g, acc.b));
                inner_painter
                    .with_clip_rect(cr.shrink(2.0))
                    .galley(Pos2::new(cr.min.x + 6.0, cr.min.y + 14.0), body_galley, Color32::from_rgb(30, 41, 59));
                y += h + 5.0;
            }
            Block::Chart(ch) => {
                let h = 44.0;
                let cr = Rect::from_min_size(Pos2::new(inner.min.x, y), Vec2::new(inner.width(), h));
                inner_painter.rect_filled(cr, CornerRadius::same(2), Color32::from_rgb(248, 250, 252));
                inner_painter.rect_stroke(cr, CornerRadius::same(2), Stroke::new(0.6_f32, Color32::from_gray(195)), egui::StrokeKind::Inside);
                inner_painter.text(Pos2::new(cr.min.x + 5.0, cr.min.y + 3.0), Align2::LEFT_TOP, &ch.title, bold_font(6.0), Color32::from_rgb(24, 90, 189));
                // Mini grafik çubukları önizlemesi
                let max_v = ch.values.iter().map(|v| v.abs()).fold(1.0_f64, f64::max) as f32;
                let n = ch.values.len().min(8).max(1);
                let plot_w = (cr.width() - 16.0).max(20.0);
                let slot = plot_w / n as f32;
                let bw = (slot * 0.6).min(14.0);
                let bar_colors = [
                    Color32::from_rgb(37, 99, 235),
                    Color32::from_rgb(14, 165, 233),
                    Color32::from_rgb(16, 185, 129),
                    Color32::from_rgb(245, 158, 11),
                ];
                for (i, &v) in ch.values.iter().take(n).enumerate() {
                    let bh = ((v.max(0.0) as f32 / max_v) * 24.0).max(2.0);
                    let bx = cr.min.x + 8.0 + i as f32 * slot + (slot - bw) * 0.5;
                    inner_painter.rect_filled(
                        Rect::from_min_size(Pos2::new(bx, cr.max.y - 4.0 - bh), Vec2::new(bw, bh)),
                        CornerRadius::same(1),
                        bar_colors[i % bar_colors.len()],
                    );
                }
                y += h + 5.0;
            }
            Block::Equation(eq) => {
                let h = 16.0;
                let er = Rect::from_min_size(Pos2::new(inner.min.x, y), Vec2::new(inner.width(), h));
                inner_painter.rect_filled(er, CornerRadius::same(2), Color32::from_rgb(244, 247, 252));
                inner_painter.text(er.center(), Align2::CENTER_CENTER, eq.pretty_unicode(), bold_font(7.0), Color32::from_rgb(24, 28, 34));
                y += h + 5.0;
            }
            Block::PageBreak => {}
        }
    }

    // Gerçek Altbilgi ve Sayfa Numarası (pad_b kullanarak alt kenara tam hizalı!)
    if !suppress_hf {
        let ftr = match (
            app.doc.page_setup.footer_text.trim().is_empty(),
            app.doc.page_setup.show_page_numbers,
        ) {
            (false, true) => format!("{} — Sayfa {} / {}", app.doc.page_setup.footer_text.trim(), page_num, total_pages),
            (false, false) => app.doc.page_setup.footer_text.trim().to_string(),
            (true, true) => format!("Sayfa {} / {}", page_num, total_pages),
            (true, false) => String::new(),
        };
        if !ftr.is_empty() {
            painter.text(
                Pos2::new(paper_rect.center().x, paper_rect.max.y - pad_b * 0.45),
                Align2::CENTER_CENTER,
                ftr,
                regular_font(6.8),
                Color32::from_gray(125),
            );
        }
    }

    // Sayfa yazdırma kapsamı dışındaysa açık görsel uyarı rozeti göster
    if !is_selected {
        painter.rect_filled(
            paper_rect,
            CornerRadius::same(2),
            Color32::from_rgba_unmultiplied(15, 23, 42, 42),
        );
        let badge = Rect::from_center_size(
            Pos2::new(paper_rect.center().x, paper_rect.min.y + 18.0),
            Vec2::new(174.0, 22.0),
        );
        painter.rect_filled(badge, CornerRadius::same(11), Color32::from_rgb(185, 56, 56));
        painter.text(
            badge.center(),
            Align2::CENTER_CENTER,
            "Bu sayfa yazdırılmayacak",
            bold_font(10.0),
            Color32::WHITE,
        );
    }

    ui.add_space(6.0);

    // 3. Alt Çoklu Sayfa Seçici Çubuğu (UI/UX Pro Max — tek tıkla birden fazla sayfa seç!)
    ui.horizontal(|ui| {
        ui.set_width(492.0);
        ui.label(
            egui::RichText::new("Sayfalar:")
                .font(bold_font(10.2))
                .color(pal.text_muted),
        );
        egui::ScrollArea::horizontal()
            .id_salt("anvilwrite_print_page_chips")
            .max_width(370.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for p in 1..=total_pages {
                        let p_sel = selected_pages.contains(&p);
                        let p_cur = p == page_num;
                        let p_lbl = p.to_string();
                        let chip_w = (p_lbl.len() as f32 * 7.0 + 14.0).max(26.0);
                        let (cr, cresp) = ui.allocate_exact_size(Vec2::new(chip_w, 22.0), Sense::click());
                        if cresp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        let fill = if p_sel {
                            pal.word_blue
                        } else if cresp.hovered() {
                            pal.btn_hover_bg
                        } else {
                            pal.input_bg
                        };
                        let stroke_col = if p_cur {
                            if pal.dark {
                                Color32::WHITE
                            } else {
                                Color32::from_rgb(15, 23, 42)
                            }
                        } else if p_sel {
                            pal.word_blue_bright
                        } else {
                            pal.ribbon_border
                        };
                        ui.painter().rect_filled(cr, CornerRadius::same(5), fill);
                        ui.painter().rect_stroke(
                            cr,
                            CornerRadius::same(5),
                            Stroke::new(if p_cur { 1.6_f32 } else { 1.0_f32 }, stroke_col),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().text(
                            cr.center(),
                            Align2::CENTER_CENTER,
                            &p_lbl,
                            bold_font(10.2),
                            if p_sel { Color32::WHITE } else { pal.text_primary },
                        );
                        let tip = if app.print_range_mode == 1 {
                            format!("Sayfa {}'i geçerli sayfa olarak görüntüle", p)
                        } else if app.print_range_mode == 0 {
                            format!("Sayfa {}'i seç (çoklu seçim için diğer sayfalara da tıklayın)", p)
                        } else if p_sel {
                            format!("Sayfa {} seçili — kaldırmak için tıklayın", p)
                        } else {
                            format!("Sayfa {}'i yazdırmaya ekle", p)
                        };
                        if cresp.on_hover_text(tip).clicked() {
                            app.print_preview_page = p - 1;
                            if app.print_range_mode != 1 {
                                toggle_writer_print_page(app, p, total_pages, selected_pages, true);
                            }
                        }
                    }
                });
            });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if app.print_range_mode != 0 && ui.small_button("Tümü").clicked() {
                app.print_range_mode = 0;
                app.print_page_range.clear();
            }
        });
    });
}
