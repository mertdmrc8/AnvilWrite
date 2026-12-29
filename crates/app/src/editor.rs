//! Gerçek sayfalanmış A4/Letter WYSIWYG Belge Tuvali, Üst Cetvel, Gezinti Bölmesi ve Sıfır-Çakışmalı Sağ Tık Menüsü.

use anvilwrite_core::{
    evaluate_autoformat, is_horizontal_rule_trigger, Alignment, AutoFormatAction, Block,
    CalloutKind, ColorRgb, Document, FindReplaceOptions, ImageBorderStyle, ImagePositionMode,
    ListKind, PageBorderStyle, ParagraphStyle, ShapeKind, TableStylePreset, PT_PER_MM, PX_PER_PT,
};
use egui::{
    text::{LayoutJob, TextFormat},
    Color32, CornerRadius, Key, Pos2, Rect, Sense, Stroke, Ui, Vec2,
};

use crate::app::{AnvilWriteApp, ViewMode};
use crate::icons::{
    paint_checkmark, paint_chevron_down, paint_close_x, paint_flip_horizontal,
    paint_flip_vertical, paint_icon, paint_rotate_90, IconKind,
};
use crate::theme::{bold_font, regular_font, rgb_to_c32, WordPalette};

/// Sol Gezinti Bölmesi (Başlıklar 1–4 ağacı — Obsidian / Alabaster Bento kartı).
pub fn draw_navigation_pane(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    let pal = app.palette();
    egui::SidePanel::left("anvilwrite_nav_pane")
        .resizable(true)
        .default_width(216.0)
        .min_width(155.0)
        .max_width(340.0)
        .frame(
            egui::Frame::new()
                .fill(pal.canvas_bg)
                .inner_margin(egui::Margin {
                    left: 8,
                    right: 4,
                    top: 6,
                    bottom: 6,
                }),
        )
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(pal.nav_bg)
                .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    ui.horizontal(|ui| {
                        let (stripe_r, _) = ui.allocate_exact_size(Vec2::new(3.0, 14.0), Sense::hover());
                        ui.painter().rect_filled(stripe_r, CornerRadius::same(2), pal.word_blue_bright);
                        ui.label(
                            egui::RichText::new("Gezinti")
                                .font(bold_font(12.5))
                                .color(pal.text_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_close_btn(ui, &pal, "Gezinti Bölmesini Kapat").clicked() {
                                app.settings.show_navigation_pane = false;
                                app.settings.save();
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);

                    // Gezinti Bölmesi Canlı Belge Arama Kutusu
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut app.nav_search_query)
                                .hint_text("Belgede ara...")
                                .desired_width((ui.available_width() - 26.0).max(80.0)),
                        );
                        if !app.nav_search_query.is_empty()
                            && icon_close_btn(ui, &pal, "Aramayı Temizle").clicked()
                        {
                            app.nav_search_query.clear();
                        }
                    });
                    ui.add_space(6.0);

                    if !app.nav_search_query.trim().is_empty() {
                        let q = app.nav_search_query.trim().to_string();
                        let hits = app.doc.find_all(&q, &FindReplaceOptions::default());
                        ui.label(
                            egui::RichText::new(format!("Sonuçlar ({} eşleşme)", hits.len()))
                                .font(bold_font(11.0))
                                .color(pal.word_blue_bright),
                        );
                        egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                            for hit in hits.iter().take(40) {
                                if let Some(p) = app.doc.blocks.get(hit.block_index).and_then(|b| b.as_paragraph()) {
                                    let plain = p.plain_text();
                                    let snippet: String = plain.chars().take(46).collect();
                                    let resp = ui.selectable_label(
                                        app.active_block == hit.block_index,
                                        format!("• {}", snippet),
                                    );
                                    if resp.hovered() {
                                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if resp.clicked() {
                                        app.clear_multi_selection();
                                        app.active_selection = None;
                                        app.active_cursor_char = 0;
                                        app.active_block = hit.block_index;
                                        app.scroll_to_block = Some(hit.block_index);
                                        app.focus_block = Some(hit.block_index);
                                    }
                                }
                            }
                        });
                        ui.separator();
                    }

                    let outline = app.cached_heading_outline().to_vec();
                    if outline.is_empty() {
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(
                                "Henüz başlık yok.\n\nGiriş → Stiller bölümünden 'Başlık 1–4' uyguladığınızda burada otomatik içindekiler haritası oluşur.",
                            )
                            .font(regular_font(11.0))
                            .color(pal.text_muted),
                        );
                    } else {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for item in outline {
                                let indent = (item.level.saturating_sub(1) as f32) * 10.0;
                                let is_active = app.active_block == item.block_index;
                                let row_w = ui.available_width();
                                let (row_r, row_resp) = ui.allocate_exact_size(
                                    Vec2::new(row_w, 24.0),
                                    Sense::click(),
                                );
                                if row_resp.hovered() {
                                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                let p = ui.painter();
                                if is_active {
                                    p.rect_filled(row_r, CornerRadius::same(6), pal.accent_pill_fill());
                                    p.rect_stroke(
                                        row_r,
                                        CornerRadius::same(6),
                                        Stroke::new(1.0_f32, pal.accent_pill_border()),
                                        egui::StrokeKind::Inside,
                                    );
                                    let bar = Rect::from_min_size(
                                        Pos2::new(row_r.min.x + 1.0, row_r.min.y + 4.0),
                                        Vec2::new(3.0, row_r.height() - 8.0),
                                    );
                                    p.rect_filled(bar, CornerRadius::same(2), pal.word_blue_bright);
                                } else if row_resp.hovered() {
                                    p.rect_filled(row_r, CornerRadius::same(6), pal.btn_hover_bg);
                                }
                                let text_x = row_r.min.x + 8.0 + indent;
                                let pg_reserve = 28.0;
                                let text_clip = Rect::from_min_max(
                                    Pos2::new(text_x, row_r.min.y),
                                    Pos2::new((row_r.max.x - pg_reserve).max(text_x + 16.0), row_r.max.y),
                                )
                                .intersect(ui.clip_rect());
                                p.with_clip_rect(text_clip).text(
                                    Pos2::new(text_x, row_r.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    &item.text,
                                    if item.level == 1 {
                                        bold_font(11.3)
                                    } else {
                                        regular_font(11.0)
                                    },
                                    if is_active {
                                        pal.word_blue_bright
                                    } else {
                                        pal.text_primary
                                    },
                                );
                                p.with_clip_rect(row_r.intersect(ui.clip_rect())).text(
                                    Pos2::new(row_r.max.x - 6.0, row_r.center().y),
                                    egui::Align2::RIGHT_CENTER,
                                    format!("s.{}", item.page_number),
                                    regular_font(9.5),
                                    pal.text_muted,
                                );
                                if row_resp.clicked() {
                                    app.clear_multi_selection();
                                    app.active_selection = None;
                                    app.active_cursor_char = 0;
                                    app.active_block = item.block_index;
                                    app.scroll_to_block = Some(item.block_index);
                                    app.focus_block = Some(item.block_index);
                                    app.editing_header = false;
                                    app.editing_footer = false;
                                }
                                ui.add_space(2.0);
                            }
                        });
                    }

                    if !app.doc.bookmarks.is_empty() {
                        ui.add_space(10.0);
                        ui.separator();
                        ui.label(
                            egui::RichText::new("Yer İşaretleri")
                                .font(bold_font(11.8))
                                .color(pal.word_blue_bright),
                        );
                        let bms = app.doc.bookmarks.clone();
                        for bm in bms {
                            let resp = ui.selectable_label(false, format!("• {}", bm.name));
                            if resp.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() {
                                let target = bm.block_index.min(app.doc.blocks.len().saturating_sub(1));
                                app.clear_multi_selection();
                                app.active_selection = None;
                                app.active_cursor_char = 0;
                                app.active_block = target;
                                app.scroll_to_block = Some(target);
                                app.focus_block = Some(target);
                            }
                        }
                    }
                });
        });
}

/// Sağ Gözden Geçir Paneli: Belge İçi Yorumlar (`comments.xml`) ve İzlenen Değişiklikler (Bento kartları).
pub fn draw_review_panel(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    let pal = app.palette();
    egui::SidePanel::right("anvilwrite_review_panel")
        .resizable(true)
        .default_width(256.0)
        .min_width(190.0)
        .max_width(360.0)
        .frame(
            egui::Frame::new()
                .fill(pal.canvas_bg)
                .inner_margin(egui::Margin {
                    left: 4,
                    right: 8,
                    top: 6,
                    bottom: 6,
                }),
        )
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(pal.nav_bg)
                .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    ui.horizontal(|ui| {
                        let (stripe_r, _) = ui.allocate_exact_size(Vec2::new(3.0, 14.0), Sense::hover());
                        ui.painter().rect_filled(stripe_r, CornerRadius::same(2), pal.word_blue_bright);
                        ui.label(
                            egui::RichText::new("Gözden Geçir")
                                .font(bold_font(12.5))
                                .color(pal.text_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_close_btn(ui, &pal, "Gözden Geçir Panelini Kapat").clicked() {
                                app.show_review_panel = false;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);

                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(format!("Yorumlar ({})", app.doc.comments.len()))
                                .font(bold_font(11.5))
                                .color(pal.word_blue_bright),
                        );
                        ui.add_space(5.0);
                        let mut resolve_id = None;
                        let mut delete_comment_id = None;
                        for c in &app.doc.comments {
                            let card_res = egui::Frame::new()
                                .fill(pal.input_bg)
                                .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                                .corner_radius(CornerRadius::same(7))
                                .inner_margin(egui::Margin {
                                    left: 11,
                                    right: 8,
                                    top: 7,
                                    bottom: 7,
                                })
                                .show(ui, |ui| {
                                    ui.set_width((ui.available_width()).max(120.0));
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(&c.author)
                                                .font(bold_font(11.0))
                                                .color(pal.text_primary),
                                        );
                                        if c.resolved {
                                            ui.label(
                                                egui::RichText::new("(Çözüldü)")
                                                    .font(regular_font(10.0))
                                                    .color(Color32::from_rgb(34, 197, 94)),
                                            );
                                        }
                                    });
                                    ui.label(
                                        egui::RichText::new(&c.text)
                                            .font(regular_font(11.0))
                                            .color(pal.text_primary),
                                    );
                                    if !app.doc.read_only {
                                        ui.add_space(3.0);
                                        ui.horizontal(|ui| {
                                            if ui
                                                .small_button(if c.resolved { "Yeniden Aç" } else { "Çöz" })
                                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                .clicked()
                                            {
                                                resolve_id = Some(c.id);
                                            }
                                            if ui
                                                .small_button("Sil")
                                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                .clicked()
                                            {
                                                delete_comment_id = Some(c.id);
                                            }
                                        });
                                    }
                                });
                            // Sol safir vurgu şeridi (çözüldüyse yeşil)
                            let cr = card_res.response.rect;
                            let stripe = Rect::from_min_size(
                                Pos2::new(cr.min.x + 1.0, cr.min.y + 5.0),
                                Vec2::new(3.0, (cr.height() - 10.0).max(8.0)),
                            );
                            let stripe_col = if c.resolved {
                                Color32::from_rgb(34, 197, 94)
                            } else {
                                pal.word_blue_bright
                            };
                            ui.painter()
                                .with_clip_rect(cr.intersect(ui.clip_rect()))
                                .rect_filled(stripe, CornerRadius::same(2), stripe_col);
                            ui.add_space(5.0);
                        }
                        if !app.doc.read_only {
                            if let Some(cid) = resolve_id {
                                app.snapshot_before_edit();
                                if let Some(c) = app.doc.comments.iter_mut().find(|x| x.id == cid) {
                                    c.resolved = !c.resolved;
                                }
                            }
                            if let Some(cid) = delete_comment_id {
                                app.snapshot_before_edit();
                                app.doc.comments.retain(|x| x.id != cid);
                            }
                        }

                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "İzlenen Değişiklikler ({})",
                                app.doc.tracked_changes.len()
                            ))
                            .font(bold_font(11.5))
                            .color(pal.word_blue_bright),
                        );
                        ui.add_space(5.0);
                        let mut accept_id = None;
                        let mut reject_id = None;
                        for ch in &app.doc.tracked_changes {
                            let ch_res = egui::Frame::new()
                                .fill(pal.input_bg)
                                .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                                .corner_radius(CornerRadius::same(7))
                                .inner_margin(egui::Margin {
                                    left: 11,
                                    right: 8,
                                    top: 7,
                                    bottom: 7,
                                })
                                .show(ui, |ui| {
                                    ui.set_width((ui.available_width()).max(120.0));
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{} — Paragraf #{}",
                                            ch.author,
                                            ch.block_index + 1
                                        ))
                                        .font(bold_font(10.8))
                                        .color(pal.text_primary),
                                    );
                                    if !ch.before_text.is_empty() {
                                        ui.label(
                                            egui::RichText::new(format!("- {}", ch.before_text))
                                                .font(regular_font(10.5))
                                                .color(Color32::from_rgb(239, 68, 68)),
                                        );
                                    }
                                    ui.label(
                                        egui::RichText::new(format!("+ {}", ch.after_text))
                                            .font(regular_font(10.5))
                                            .color(Color32::from_rgb(34, 197, 94)),
                                    );
                                    if !app.doc.read_only {
                                        ui.add_space(3.0);
                                        ui.horizontal(|ui| {
                                            if ui
                                                .small_button("Kabul Et")
                                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                .clicked()
                                            {
                                                accept_id = Some(ch.id);
                                            }
                                            if ui
                                                .small_button("Reddet")
                                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                .clicked()
                                            {
                                                reject_id = Some(ch.id);
                                            }
                                        });
                                    }
                                });
                            let cr = ch_res.response.rect;
                            let stripe = Rect::from_min_size(
                                Pos2::new(cr.min.x + 1.0, cr.min.y + 5.0),
                                Vec2::new(3.0, (cr.height() - 10.0).max(8.0)),
                            );
                            ui.painter()
                                .with_clip_rect(cr.intersect(ui.clip_rect()))
                                .rect_filled(stripe, CornerRadius::same(2), pal.word_blue_bright);
                            ui.add_space(5.0);
                        }
                        if !app.doc.read_only {
                            if let Some(id) = accept_id {
                                app.snapshot_before_edit();
                                app.doc.accept_tracked_change(id);
                            }
                            if let Some(id) = reject_id {
                                app.snapshot_before_edit();
                                app.doc.reject_tracked_change(id);
                            }
                        }
                    });
                });
        });
}

/// Bölünmüş Görünüm (Split View): aynı belgenin bağımsız kaydırılabilir ve canlı düzenlenebilir alt bölmesi.
pub fn draw_split_preview_pane(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    let pal = app.palette();
    let ro = app.doc.read_only;
    egui::TopBottomPanel::bottom("anvilwrite_split_pane")
        .resizable(true)
        .default_height(220.0)
        .min_height(120.0)
        .max_height(420.0)
        .frame(
            egui::Frame::new()
                .fill(pal.nav_bg)
                .stroke(Stroke::new(1.5_f32, pal.word_blue_bright))
                .inner_margin(egui::Margin::same(10)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let mode_tag = if ro {
                    "Bölünmüş Görünüm (Salt Okunur)"
                } else {
                    "Bölünmüş Görünüm (Canlı Düzenleme)"
                };
                ui.label(
                    egui::RichText::new(format!("{} — {}", mode_tag, app.doc.title))
                        .font(bold_font(12.0))
                        .color(pal.word_blue_bright),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let close_btn = ui
                        .small_button("Bölünmüş Görünümü Kapat")
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if close_btn.clicked() {
                        app.split_view = false;
                    }
                });
            });
            ui.separator();
            let mut deferred_edit: Option<(usize, String)> = None;
            let mut jump_to: Option<usize> = None;
            let avail_w = (ui.available_width() - 96.0).max(160.0);
            egui::ScrollArea::vertical()
                .id_salt("anvilwrite_split_scroll")
                .show(ui, |ui| {
                    let block_len = app.doc.blocks.len();
                    if block_len > 0 {
                        app.split_active_block = app.split_active_block.min(block_len - 1);
                    }
                    for idx in 0..block_len {
                        match &app.doc.blocks[idx] {
                            Block::Paragraph(p) => {
                                let p_id = p.id;
                                let mut buf = p.plain_text();
                                let font = if p.style.default_bold() {
                                    bold_font(p.style.default_font_size().clamp(11.0, 15.0))
                                } else {
                                    regular_font(11.5)
                                };
                                let is_split_active = app.split_active_block == idx;
                                let row_fill = if is_split_active {
                                    Color32::from_rgba_unmultiplied(
                                        pal.word_blue_bright.r(),
                                        pal.word_blue_bright.g(),
                                        pal.word_blue_bright.b(),
                                        if pal.dark { 26 } else { 18 },
                                    )
                                } else {
                                    Color32::TRANSPARENT
                                };
                                egui::Frame::new()
                                    .fill(row_fill)
                                    .corner_radius(CornerRadius::same(4))
                                    .inner_margin(egui::Margin::symmetric(6, 2))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            let edit_id = egui::Id::new((
                                                "anvilwrite_split_edit",
                                                app.doc_session_id,
                                                p_id,
                                            ));
                                            let resp = if ro {
                                                let mut ro_slice: &str = buf.as_str();
                                                ui.add(
                                                    egui::TextEdit::multiline(&mut ro_slice)
                                                        .id(edit_id)
                                                        .frame(false)
                                                        .desired_width(avail_w)
                                                        .desired_rows(1)
                                                        .font(font)
                                                        .text_color(pal.text_primary),
                                                )
                                            } else {
                                                ui.add(
                                                    egui::TextEdit::multiline(&mut buf)
                                                        .id(edit_id)
                                                        .frame(false)
                                                        .desired_width(avail_w)
                                                        .desired_rows(1)
                                                        .font(font)
                                                        .text_color(pal.text_primary)
                                                        .hint_text("Paragrafı burada doğrudan düzenleyin..."),
                                                )
                                            };
                                            if resp.gained_focus() || resp.clicked() {
                                                app.split_active_block = idx;
                                            }
                                            if !ro && resp.changed() {
                                                deferred_edit = Some((idx, buf));
                                            }
                                            let jmp = ui
                                                .small_button("Üstte Göster")
                                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                .on_hover_text("Üst çalışma alanını bu paragrafa kaydır");
                                            if jmp.clicked() {
                                                jump_to = Some(idx);
                                            }
                                        });
                                    });
                            }
                            Block::Table(t) => {
                                let r = ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(format!(
                                            "[Tablo: {} satır × {} sütun]",
                                            t.rows.len(),
                                            t.col_count()
                                        ))
                                        .font(regular_font(11.0))
                                        .color(pal.word_blue_bright),
                                    )
                                    .sense(Sense::click()),
                                );
                                if r.hovered() {
                                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if r.clicked() {
                                    jump_to = Some(idx);
                                }
                            }
                            Block::Image(im) => {
                                ui.label(
                                    egui::RichText::new(format!("[Görsel: {}]", im.filename))
                                        .font(regular_font(11.0))
                                        .color(pal.text_muted),
                                );
                            }
                            Block::PageBreak => {
                                ui.label(
                                    egui::RichText::new("——— Sayfa Sonu ———")
                                        .font(regular_font(10.0))
                                        .color(pal.text_muted),
                                );
                            }
                            Block::HorizontalRule => {
                                ui.separator();
                            }
                            Block::Callout(cb) => {
                                ui.label(
                                    egui::RichText::new(format!("[{}] {}", cb.kind.label_tr(), cb.title))
                                        .font(bold_font(11.0))
                                        .color(pal.word_blue_bright),
                                );
                            }
                            Block::Chart(ch) => {
                                ui.label(
                                    egui::RichText::new(format!("[Grafik: {}]", ch.title))
                                        .font(bold_font(11.0))
                                        .color(pal.word_blue_bright),
                                );
                            }
                            Block::Equation(eq) => {
                                ui.label(
                                    egui::RichText::new(format!("[Denklem: {}]", eq.pretty_unicode()))
                                        .font(regular_font(11.0))
                                        .color(pal.text_muted),
                                );
                            }
                            Block::Shape(sh) => {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "[Şekil: {} — {}]",
                                        sh.kind.label_tr(),
                                        sh.title
                                    ))
                                    .font(bold_font(11.0))
                                    .color(pal.word_blue_bright),
                                );
                            }
                        }
                    }
                });
            if let Some((e_idx, new_txt)) = deferred_edit {
                if !app.doc.read_only {
                    let before_txt = app
                        .doc
                        .blocks
                        .get(e_idx)
                        .and_then(|b| b.as_paragraph())
                        .map(|p| p.plain_text())
                        .unwrap_or_default();
                    app.snapshot_before_typing_edit(e_idx, &before_txt, &new_txt);
                    let new_char_len = new_txt.chars().count();
                    if let Some(p) = app.doc.blocks.get_mut(e_idx).and_then(|b| b.as_paragraph_mut()) {
                        p.sync_plain_text_smart(new_txt.clone());
                    }
                    app.record_para_edit_if_tracked(e_idx, before_txt, new_txt);
                    if app.show_find_replace {
                        app.refresh_search();
                    }
                    if app.active_block == e_idx {
                        app.active_cursor_char = app.active_cursor_char.min(new_char_len);
                        app.active_selection = None;
                    }
                }
            }
            if let Some(j_idx) = jump_to {
                app.clear_multi_selection();
                app.active_selection = None;
                app.active_cursor_char = 0;
                app.active_block = j_idx;
                app.scroll_to_block = Some(j_idx);
            }
        });
}

/// Ana çalışma alanı: Üst Cetvel + Ortalanmış Sayfalı A4 Belge + Sağ Tık Menüsü + Mini Araç Çubuğu.
pub fn draw_document_workspace(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    let pal = app.palette();

    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(pal.canvas_bg).inner_margin(egui::Margin::ZERO))
        .show(ctx, |ui| {
            let (base_w, base_h) = app.doc.page_setup.dimensions_px();
            let (ml, mr, mt, mb) = app.doc.page_setup.margins_px();
            let avail_outer = ui.available_width();
            let page_w = match app.view_mode {
                ViewMode::WebLayout => (avail_outer - 36.0).max(480.0).round(),
                ViewMode::ReadMode => ((base_w * 1.15 * app.zoom).min(avail_outer - 40.0)).max(420.0).round(),
                ViewMode::SideBySide => ((base_w * app.zoom).min((avail_outer - 64.0) * 0.5)).max(340.0).round(),
                ViewMode::PrintLayout => (base_w * app.zoom).round(),
            };
            let page_min_h = match app.view_mode {
                ViewMode::WebLayout => 520.0,
                _ => (base_h * app.zoom * (page_w / (base_w * app.zoom).max(1.0)).min(1.0)).round(),
            };
            // egui::Margin i8 (-128..=127) sınırıyla taşma / cetvel kaymasını önlemek için 127px ile sınırla
            let pad_l = (ml * app.zoom * if app.view_mode == ViewMode::WebLayout { 0.55 } else { 1.0 })
                .round()
                .clamp(0.0, 127.0);
            let pad_r = (mr * app.zoom * if app.view_mode == ViewMode::WebLayout { 0.55 } else { 1.0 })
                .round()
                .clamp(0.0, 127.0);
            let pad_t = (mt * app.zoom).round();
            let pad_b = (mb * app.zoom).round();

            // 0. Salt Okunur / Belgeyi Koru Uyarı Şeridi (MS Word Sarı Koruma Çubuğu)
            if app.doc.read_only {
                let (bg_col, brd_col, txt_col) = if pal.dark {
                    (
                        Color32::from_rgb(66, 42, 14),
                        Color32::from_rgb(217, 119, 6),
                        Color32::from_rgb(254, 243, 199),
                    )
                } else {
                    (
                        Color32::from_rgb(254, 243, 199),
                        Color32::from_rgb(217, 119, 6),
                        Color32::from_rgb(120, 53, 15),
                    )
                };
                egui::Frame::new()
                    .fill(bg_col)
                    .stroke(Stroke::new(1.0_f32, brd_col))
                    .inner_margin(egui::Margin::symmetric(12, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("SALT OKUNUR KORUMASI — Bu belge yanlışlıkla düzenlemeyi önlemek için kilitlidir.")
                                    .font(bold_font(11.5))
                                    .color(txt_col),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .small_button("Düzenlemeyi Etkinleştir")
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    app.doc.read_only = false;
                                    app.status_message = "Salt Okunur koruma kaldırıldı — düzenleme aktif.".to_string();
                                }
                            });
                        });
                    });
            }

            // 0b. Yönetici (Elevated) Mod Uyarı Şeridi — Windows UIPI Explorer sürükle-bırakını engellediğinde tek tıkla Normal Moda geçir!
            if crate::win_drop::is_process_elevated() {
                let (bg_col, brd_col, txt_col) = if pal.dark {
                    (
                        Color32::from_rgb(66, 42, 14),
                        Color32::from_rgb(217, 119, 6),
                        Color32::from_rgb(254, 243, 199),
                    )
                } else {
                    (
                        Color32::from_rgb(254, 243, 199),
                        Color32::from_rgb(217, 119, 6),
                        Color32::from_rgb(120, 53, 15),
                    )
                };
                egui::Frame::new()
                    .fill(bg_col)
                    .stroke(Stroke::new(1.0_f32, brd_col))
                    .inner_margin(egui::Margin::symmetric(12, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(
                                    "Yönetici Modu Algılandı — Windows güvenlik kuralı (UIPI) gereği Yönetici penceresine sürükle-bırak engellenir.",
                                )
                                .font(bold_font(11.0))
                                .color(txt_col),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .small_button("Normal Modda Aç (Sürükle-Bırak)")
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                    && crate::win_drop::relaunch_unelevated_via_explorer()
                                {
                                    app.allow_close = true;
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            });
                        });
                    });
            }

            // 0c. Düz Metin (.txt) / Markdown (.md) Kayıplı Aktarım Bilgilendirme Şeridi (Engelleyici Olmayan)
            if let Some(warn_msg) = app.plain_export_warning.clone() {
                let (bg_col, brd_col, txt_col, tri_col) = if pal.dark {
                    (
                        Color32::from_rgb(66, 42, 14),
                        Color32::from_rgb(217, 119, 6),
                        Color32::from_rgb(254, 243, 199),
                        Color32::from_rgb(251, 191, 36),
                    )
                } else {
                    (
                        Color32::from_rgb(255, 251, 235),
                        Color32::from_rgb(217, 119, 6),
                        Color32::from_rgb(120, 53, 15),
                        Color32::from_rgb(217, 119, 6),
                    )
                };
                let mut dismiss = false;
                egui::Frame::new()
                    .fill(bg_col)
                    .stroke(Stroke::new(1.0_f32, brd_col))
                    .inner_margin(egui::Margin::symmetric(12, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (ir, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                            let p = ui.painter();
                            let c = ir.center();
                            p.add(egui::Shape::convex_polygon(
                                vec![
                                    Pos2::new(c.x, c.y - 6.5),
                                    Pos2::new(c.x + 7.0, c.y + 6.0),
                                    Pos2::new(c.x - 7.0, c.y + 6.0),
                                ],
                                tri_col,
                                Stroke::NONE,
                            ));
                            p.line_segment(
                                [Pos2::new(c.x, c.y - 2.5), Pos2::new(c.x, c.y + 2.0)],
                                Stroke::new(1.6_f32, bg_col),
                            );
                            p.circle_filled(Pos2::new(c.x, c.y + 4.0), 1.0, bg_col);

                            let text_w = (ui.available_width() - 68.0).max(160.0);
                            ui.add_sized(
                                Vec2::new(text_w, 16.0),
                                egui::Label::new(
                                    egui::RichText::new(&warn_msg)
                                        .font(bold_font(11.0))
                                        .color(txt_col),
                                )
                                .wrap(),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let btn = ui
                                    .small_button("Kapat")
                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                                if btn.clicked() {
                                    dismiss = true;
                                }
                            });
                        });
                    });
                if dismiss {
                    app.plain_export_warning = None;
                }
            }

            // 0d. Akıllı "Tüm Alanları Güncelle (F9)" Eskimiş Alan Uyarı Şeridi (İçindekiler, Şekiller/Tablolar, Çapraz Başvurular)
            if !app.doc.read_only {
                let stale = app.doc.detect_stale_fields();
                if stale.any() {
                    let sig = (app.doc.blocks.len(), stale.summary_tr());
                    if app.stale_fields_dismissed_sig.as_ref() != Some(&sig) {
                        let (bg_col, brd_col, txt_col) = if pal.dark {
                            (
                                Color32::from_rgb(18, 35, 62),
                                Color32::from_rgb(59, 130, 246),
                                Color32::from_rgb(219, 234, 254),
                            )
                        } else {
                            (
                                Color32::from_rgb(239, 246, 255),
                                Color32::from_rgb(37, 99, 235),
                                Color32::from_rgb(30, 58, 138),
                            )
                        };
                        let mut trigger_f9 = false;
                        let mut dismiss_f9 = false;
                        egui::Frame::new()
                            .fill(bg_col)
                            .stroke(Stroke::new(1.0_f32, brd_col))
                            .inner_margin(egui::Margin::symmetric(12, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Belge alanları güncel değil ({}).",
                                            sig.1
                                        ))
                                        .font(bold_font(11.0))
                                        .color(txt_col),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let cls = ui
                                                .small_button("Kapat")
                                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                                            if cls.clicked() {
                                                dismiss_f9 = true;
                                            }
                                            ui.add_space(4.0);
                                            let upd = ui
                                                .add(
                                                    egui::Button::new(
                                                        egui::RichText::new(
                                                            "Tüm Alanları Güncelle (F9)",
                                                        )
                                                        .font(bold_font(10.8))
                                                        .color(Color32::WHITE),
                                                    )
                                                    .fill(pal.solid_accent_bg())
                                                    .corner_radius(CornerRadius::same(4)),
                                                )
                                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                                            if upd.clicked() {
                                                trigger_f9 = true;
                                            }
                                        },
                                    );
                                });
                            });
                        if trigger_f9 {
                            app.update_all_fields_action();
                        } else if dismiss_f9 {
                            app.stale_fields_dismissed_sig = Some(sig);
                        }
                    }
                } else {
                    app.stale_fields_dismissed_sig = None;
                }
            }

            // 1. Etkileşimli Sürüklenebilir Üst Cetvel (İlk Satır ▽ ve Sol Girinti △ tutamaçları!)
            if app.settings.show_ruler && app.view_mode == ViewMode::PrintLayout {
                draw_top_ruler(app, ui, &pal, page_w, pad_l, pad_r, app.zoom);
            }

            // 2. Kaydırılabilir Çok Sayfalı A4/Letter Kağıt Tuvali (Sayfa Sonlarında Gerçek Ayrı Yapraklar!)
            let scroll_target = app.scroll_to_block.take();
            let page_slices = split_blocks_into_pages(&app.doc);
            let total_pages = page_slices.len().max(1);
            app.telemetry.rendered_page_count = total_pages;
            app.telemetry.page_header_rect = None;
            app.telemetry.page_blocks_rect = None;
            app.telemetry.page_footer_rect = None;

            let mut pending_remove_break: Option<usize> = None;

            // Fare basılıyken sayfa sonuna/başına yaklaşınca otomatik kaydırma (MS Word akıcılığı!)
            let scroll_vp = ui.available_rect_before_wrap();
            ctx.data_mut(|d| {
                d.insert_temp(egui::Id::new("anvilwrite_scroll_vp"), scroll_vp);
            });
            let content_hit_vp = Rect::from_min_max(
                scroll_vp.min,
                Pos2::new(
                    (scroll_vp.max.x - 16.0).max(scroll_vp.min.x + 1.0),
                    (scroll_vp.max.y - 16.0).max(scroll_vp.min.y + 1.0),
                ),
            );
            let modal_blocking = app.any_blocking_modal_open()
                || app.context_menu_pos.is_some()
                || app.active_popup != crate::app::ActivePopup::None;
            let (p_pressed, p_down, p_pos) = ctx.input(|i| {
                (
                    i.pointer.primary_pressed(),
                    i.pointer.primary_down(),
                    i.pointer.interact_pos(),
                )
            });
            if !p_down || modal_blocking {
                app.canvas_drag_active = false;
            } else if p_pressed {
                if let Some(pos) = p_pos {
                    if content_hit_vp.contains(pos) {
                        app.canvas_drag_active = true;
                    }
                }
            }
            app.telemetry.last_auto_scroll_delta = 0.0;

            let scroll_out = egui::ScrollArea::both()
                .id_salt("anvilwrite_page_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if app.canvas_drag_active && p_down {
                        if let Some(pos) = p_pos {
                            let edge_y = 44.0_f32;
                            let edge_x = 36.0_f32;
                            let mut dy = 0.0_f32;
                            let mut dx = 0.0_f32;
                            if pos.y > scroll_vp.max.y - edge_y {
                                let depth = (pos.y - (scroll_vp.max.y - edge_y)).max(0.0);
                                dy = -((depth * 0.45 + 6.0).clamp(5.0, 48.0));
                            } else if pos.y < scroll_vp.min.y + edge_y {
                                let depth = ((scroll_vp.min.y + edge_y) - pos.y).max(0.0);
                                dy = (depth * 0.45 + 6.0).clamp(5.0, 48.0);
                            }
                            if app.zoom > 1.0 {
                                if pos.x > scroll_vp.max.x - edge_x {
                                    let depth = (pos.x - (scroll_vp.max.x - edge_x)).max(0.0);
                                    dx = -((depth * 0.45 + 6.0).clamp(5.0, 40.0));
                                } else if pos.x < scroll_vp.min.x + edge_x {
                                    let depth = ((scroll_vp.min.x + edge_x) - pos.x).max(0.0);
                                    dx = (depth * 0.45 + 6.0).clamp(5.0, 40.0);
                                }
                            }
                            if dx.abs() > 0.01 || dy.abs() > 0.01 {
                                ui.scroll_with_delta(Vec2::new(dx, dy));
                                app.telemetry.last_auto_scroll_delta = dy;
                                ctx.request_repaint();
                            }
                        }
                    }
                    ui.add_space(18.0);
                    let avail_w = ui.available_width();
                    let side_space = ((avail_w - page_w) * 0.5).max(20.0);

                    // Sayfa kağıt rengi (özel sayfa rengi > koyu mod kağıdı > klasik beyaz)
                    let paper_bg = if let Some(custom_bg) = app.doc.page_setup.page_color {
                        rgb_to_c32(custom_bg)
                    } else if pal.dark && app.settings.dark_page_in_dark_mode {
                        Color32::from_rgb(30, 34, 41)
                    } else {
                        Color32::WHITE
                    };
                    let dark_paper = !is_light_c32(paper_bg);
                    let paper_text = if dark_paper {
                        Color32::from_rgb(235, 239, 245)
                    } else {
                        Color32::from_rgb(24, 28, 34)
                    };

                    let (border_w, border_col) = match app.doc.page_setup.page_border {
                        PageBorderStyle::None => (1.0_f32, pal.ribbon_border),
                        PageBorderStyle::Thin => (1.5_f32, rgb_to_c32(app.doc.page_setup.page_border_color)),
                        PageBorderStyle::Double => (2.5_f32, rgb_to_c32(app.doc.page_setup.page_border_color)),
                        PageBorderStyle::Accent => (3.5_f32, rgb_to_c32(app.doc.page_setup.page_border_color)),
                    };

                    let mut deferred_action = BlockAction::None;
                    let side_by_side = app.view_mode == ViewMode::SideBySide
                        && avail_w >= page_w * 2.0 + 48.0
                        && total_pages > 1;
                    let use_virtual_culling = total_pages > 12 && scroll_target.is_none() && !side_by_side;
                    let clip_y_min = ui.clip_rect().min.y - page_min_h * 1.2;
                    let clip_y_max = ui.clip_rect().max.y + page_min_h * 1.2;
                    let row_step = if side_by_side { 2 } else { 1 };
                    let pair_gap = 18.0_f32;

                    for row_start in (0..page_slices.len()).step_by(row_step) {
                        let row_end = (row_start + row_step).min(page_slices.len());

                        if !side_by_side {
                            let slice = &page_slices[row_start];
                            let page_num = row_start + 1;
                            let is_first_page = page_num == 1;
                            // Sanal Viewport Kırpma: 500+ sayfalık devasa belgelerde ekran dışı yapraklar
                            // hafif yer tutucu olarak atlanır -> 60 FPS akıcılık & ultra düşük RAM!
                            let cur_y = ui.cursor().min.y;
                            let contains_active = slice.block_indices.contains(&app.active_block);
                            if use_virtual_culling
                                && !is_first_page
                                && !contains_active
                                && (cur_y + page_min_h < clip_y_min || cur_y > clip_y_max)
                            {
                                ui.allocate_exact_size(Vec2::new(page_w, page_min_h + 18.0), Sense::hover());
                                continue;
                            }

                            if row_start > 0 {
                                ui.add_space(6.0);
                                if let Some(break_idx) = slice.preceding_page_break_idx {
                                    ui.horizontal(|ui| {
                                        ui.add_space(side_space);
                                        let (gap_r, gap_resp) = ui.allocate_exact_size(
                                            Vec2::new(page_w, 16.0),
                                            Sense::click(),
                                        );
                                        if gap_resp.hovered() && !app.doc.read_only {
                                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                            ui.painter().text(
                                                gap_r.center(),
                                                egui::Align2::CENTER_CENTER,
                                                format!(
                                                    "——— Sayfa Sonu (Sayfa {} başlıyor — kaldırmak için tıklayın) ———",
                                                    page_num
                                                ),
                                                regular_font(10.0),
                                                pal.word_blue_bright,
                                            );
                                        }
                                        if gap_resp.clicked() && !app.doc.read_only {
                                            pending_remove_break = Some(break_idx);
                                        }
                                    });
                                } else {
                                    ui.add_space(12.0);
                                }
                                ui.add_space(4.0);
                            }
                        } else if row_start > 0 {
                            ui.add_space(16.0);
                        }

                        let count_in_row = row_end - row_start;
                        let row_side_space = if count_in_row == 2 {
                            ((avail_w - (page_w * 2.0 + pair_gap)) * 0.5).max(16.0)
                        } else {
                            side_space
                        };

                        ui.horizontal_top(|ui| {
                            ui.add_space(row_side_space);
                            for sheet_idx in row_start..row_end {
                                if sheet_idx > row_start {
                                    ui.add_space(pair_gap);
                                }
                                let slice = &page_slices[sheet_idx];
                                let page_num = sheet_idx + 1;
                                let is_first_page = page_num == 1;
                                let is_last_page = page_num == total_pages;
                                let suppress_hf = is_first_page && app.doc.page_setup.different_first_page;

                                // `egui::Margin` alanları `i8` (-128..=127) olduğundan yüksek yakınlaştırma
                                // (%150-%250) veya Geniş (50.8mm) kenar boşluklarında taşmayı önlemek için
                                // `120 px` üzerini iç yatay boşlukla tamamla — kağıt genişliği daima cetvelle birebir hizalı kalır!
                                let frame_ml = pad_l.clamp(0.0, 120.0);
                                let frame_mr = pad_r.clamp(0.0, 120.0);
                                let extra_ml = (pad_l - frame_ml).max(0.0);
                                let extra_mr = (pad_r - frame_mr).max(0.0);
                                let page_frame = egui::Frame::new()
                                    .fill(paper_bg)
                                    .stroke(Stroke::new(border_w, border_col))
                                    .shadow(egui::Shadow {
                                        offset: [0, 4],
                                        blur: 18,
                                        spread: 0,
                                        color: pal.page_shadow,
                                    })
                                    .inner_margin(egui::Margin {
                                        left: frame_ml.round() as i8,
                                        right: frame_mr.round() as i8,
                                        top: (pad_t * 0.55).clamp(0.0, 110.0).round() as i8,
                                        bottom: (pad_b * 0.55).clamp(0.0, 110.0).round() as i8,
                                    });

                                let page_resp = page_frame.show(ui, |ui| {
                                    ui.visuals_mut().override_text_color = Some(paper_text);
                                    // KRİTİK: `page_frame` üstteki `ui.horizontal` içindedir — sayfa içi tüm
                                    // elemanların (Üstbilgi → Paragraflar → Dipnotlar → Altbilgi) dikey dizilmesi
                                    // için mutlaka `ui.vertical` kullanılmalıdır!
                                    ui.horizontal_top(|ui| {
                                        ui.spacing_mut().item_spacing.x = 0.0;
                                        if extra_ml > 0.0 {
                                            ui.add_space(extra_ml);
                                        }
                                        ui.vertical(|ui| {
                                        let base_content_w = (page_w - pad_l - pad_r).max(200.0);
                                        let min_body_h = (page_min_h - pad_t - pad_b).max(360.0);
                                        ui.set_min_width(base_content_w);
                                        ui.set_max_width(base_content_w);
                                        ui.set_min_height(min_body_h);

                                        // Beyaz kağıtta Koyu Tema aktifken bile metin seçimi safir vurgulu net görünsün
                                        if !dark_paper {
                                            ui.visuals_mut().selection.bg_fill =
                                                Color32::from_rgba_unmultiplied(37, 99, 235, 64);
                                            ui.visuals_mut().selection.stroke =
                                                Stroke::new(1.0_f32, Color32::from_rgb(37, 99, 235));
                                        }

                                        // ── DOĞRUDAN TIKLANABİLİR ÜSTBİLGİ ALANI ──
                                        let h_rect = draw_inline_header_zone(
                                            app,
                                            ui,
                                            ctx,
                                            &pal,
                                            base_content_w,
                                            paper_text,
                                            page_num,
                                            total_pages,
                                            suppress_hf,
                                            is_first_page,
                                        );
                                        if is_first_page {
                                            app.telemetry.page_header_rect = Some(h_rect);
                                        }
                                        ui.add_space(6.0);

                                        // Belge bloklarını bu sayfa dilimi için çiz (1 sütunda %100 klasik akış; 2/3 sütunda gerçek çok sütunlu akış!)
                                        let page_origin_est = Pos2::new(
                                            ui.min_rect().min.x - pad_l,
                                            ui.min_rect().min.y - (pad_t * 0.55).min(110.0),
                                        );
                                        let num_cols = app.doc.page_setup.columns.clamp(1, 3) as usize;
                                        let blocks_resp = if num_cols <= 1 {
                                            ui.vertical(|ui| {
                                                ui.set_width(base_content_w);
                                                let act = draw_document_blocks(
                                                    app,
                                                    ui,
                                                    ctx,
                                                    &pal,
                                                    base_content_w,
                                                    paper_text,
                                                    scroll_target,
                                                    &slice.block_indices,
                                                    page_origin_est,
                                                );
                                                if !matches!(act, BlockAction::None) {
                                                    deferred_action = act;
                                                }
                                            })
                                        } else {
                                            let col_gap = (app.doc.page_setup.column_gap_mm.clamp(2.0, 30.0)
                                                * anvilwrite_core::PT_PER_MM
                                                * anvilwrite_core::PX_PER_PT
                                                * app.zoom)
                                                .clamp(10.0, 56.0);
                                            let col_w = ((base_content_w - col_gap * (num_cols - 1) as f32)
                                                / num_cols as f32)
                                                .max(100.0);
                                            let col_buckets = split_blocks_into_columns(
                                                &app.doc,
                                                &slice.block_indices,
                                                num_cols,
                                            );
                                            let mut col_rects: Vec<Rect> = Vec::with_capacity(num_cols);
                                            let hresp = ui.horizontal_top(|ui| {
                                                ui.spacing_mut().item_spacing.x = 0.0;
                                                for (c_i, bucket) in col_buckets.iter().enumerate() {
                                                    if c_i > 0 {
                                                        ui.add_space(col_gap);
                                                    }
                                                    let c_resp = ui.vertical(|ui| {
                                                        ui.set_width(col_w);
                                                        ui.set_max_width(col_w);
                                                        if !bucket.is_empty() {
                                                            let act = draw_document_blocks(
                                                                app,
                                                                ui,
                                                                ctx,
                                                                &pal,
                                                                col_w,
                                                                paper_text,
                                                                scroll_target,
                                                                bucket,
                                                                page_origin_est,
                                                            );
                                                            if !matches!(act, BlockAction::None) {
                                                                deferred_action = act;
                                                            }
                                                        }
                                                    });
                                                    col_rects.push(c_resp.response.rect);
                                                }
                                            });
                                            // Sütunlar arası ince saç kılı dikey ayırıcı çizgileri
                                            let top_y = hresp.response.rect.min.y;
                                            let bot_y = hresp.response.rect.max.y.max(top_y + 40.0);
                                            let div_col = if dark_paper {
                                                Color32::from_rgba_unmultiplied(148, 163, 184, 70)
                                            } else {
                                                Color32::from_rgba_unmultiplied(148, 163, 184, 115)
                                            };
                                            for pair in col_rects.windows(2) {
                                                let div_x = ((pair[0].max.x + pair[1].min.x) * 0.5).round();
                                                ui.painter().line_segment(
                                                    [Pos2::new(div_x, top_y), Pos2::new(div_x, bot_y)],
                                                    Stroke::new(1.0_f32, div_col),
                                                );
                                            }
                                            hresp
                                        };
                                        if is_first_page {
                                            app.telemetry.page_blocks_rect = Some(blocks_resp.response.rect);
                                        }

                                        // Sayfa Altı Otomatik Dipnot Dağıtımı: her sayfa yalnızca kendi paragraflarının dipnotlarını
                                        // (küresel [1], [2], [3] sırasını koruyarak) kendi altında gösterir!
                                        if !app.doc.footnotes.is_empty() {
                                            let page_pids: std::collections::HashSet<u64> = slice
                                                .block_indices
                                                .iter()
                                                .filter_map(|&bi| {
                                                    app.doc
                                                        .blocks
                                                        .get(bi)
                                                        .and_then(|b| b.as_paragraph())
                                                        .map(|p| p.id)
                                                })
                                                .collect();
                                            let all_para_ids: std::collections::HashSet<u64> = if is_last_page {
                                                app.doc
                                                    .blocks
                                                    .iter()
                                                    .filter_map(|b| b.as_paragraph().map(|p| p.id))
                                                    .collect()
                                            } else {
                                                std::collections::HashSet::new()
                                            };
                                            let page_fns: Vec<(usize, &str)> = app
                                                .doc
                                                .footnotes
                                                .iter()
                                                .enumerate()
                                                .filter(|(_, f)| {
                                                    page_pids.contains(&f.paragraph_id)
                                                        || (is_last_page
                                                            && !all_para_ids.contains(&f.paragraph_id))
                                                })
                                                .map(|(fi, f)| (fi + 1, f.text.as_str()))
                                                .collect();
                                            if !page_fns.is_empty() {
                                                ui.add_space(12.0);
                                                ui.separator();
                                                for (fn_num, fn_txt) in page_fns {
                                                    ui.label(
                                                        egui::RichText::new(format!(
                                                            "[{}] {}",
                                                            fn_num, fn_txt
                                                        ))
                                                        .font(regular_font(9.2 * app.zoom))
                                                        .color(Color32::from_gray(105)),
                                                    );
                                                }
                                            }
                                        }

                                        // Son sayfada Sonnotlar (SONNOTLAR) bölümü
                                        if is_last_page && !app.doc.endnotes.is_empty() {
                                            ui.add_space(16.0);
                                            ui.separator();
                                            ui.label(
                                                egui::RichText::new("SONNOTLAR")
                                                    .font(bold_font(10.5 * app.zoom))
                                                    .color(pal.word_blue),
                                            );
                                            ui.add_space(4.0);
                                            for (ei, en_item) in app.doc.endnotes.iter().enumerate() {
                                                let rom = anvilwrite_core::format_roman_lower(ei + 1);
                                                ui.label(
                                                    egui::RichText::new(format!(
                                                        "[{}] {}",
                                                        rom,
                                                        en_item.text
                                                    ))
                                                    .font(regular_font(9.4 * app.zoom))
                                                    .color(Color32::from_gray(95)),
                                                );
                                            }
                                        }

                                        // ── TÜM BOŞ A4 KAĞIT ALANI TIKLANABİLİR + SAĞ TIK MENÜSÜ (MS Word Davranışı!) ──
                                        let used_h = (ui.cursor().min.y - ui.min_rect().min.y).max(0.0);
                                        let footer_reserve = if app.editing_footer { 42.0 } else { 28.0 };
                                        let spacer = (min_body_h - used_h - footer_reserve).max(20.0);
                                        let (_blank_r, blank_resp) = ui.allocate_exact_size(
                                            Vec2::new(base_content_w, spacer),
                                            Sense::click(),
                                        );
                                        if blank_resp.hovered() {
                                            ctx.set_cursor_icon(egui::CursorIcon::Text);
                                        }
                                        let page_last_block = slice
                                            .block_indices
                                            .last()
                                            .copied()
                                            .unwrap_or(app.doc.blocks.len().saturating_sub(1));
                                        if blank_resp.clicked() {
                                            app.editing_header = false;
                                            app.editing_footer = false;
                                            app.context_menu_pos = None;
                                            app.active_block = page_last_block;
                                            app.focus_block = Some(page_last_block);
                                        }
                                        if blank_resp.secondary_clicked() {
                                            app.editing_header = false;
                                            app.editing_footer = false;
                                            app.active_block = page_last_block;
                                            app.context_menu_block = page_last_block;
                                            app.context_menu_pos = blank_resp.interact_pointer_pos();
                                        }

                                        let f_rect = draw_inline_footer_zone(
                                            app,
                                            ui,
                                            ctx,
                                            &pal,
                                            base_content_w,
                                            paper_text,
                                            page_num,
                                            total_pages,
                                            suppress_hf,
                                        );
                                        if is_first_page {
                                            app.telemetry.page_footer_rect = Some(f_rect);
                                        }
                                        });
                                        if extra_mr > 0.0 {
                                            ui.add_space(extra_mr);
                                        }
                                    });
                                });

                                // Çift çizgili kenarlık iç halkası + Yarı saydam Filigran (Watermark) katmanı
                                let pr = page_resp.response.rect;
                                if app.doc.page_setup.page_border == PageBorderStyle::Double {
                                    ui.painter().rect_stroke(
                                        pr.shrink(5.0),
                                        CornerRadius::ZERO,
                                        Stroke::new(1.0_f32, rgb_to_c32(app.doc.page_setup.page_border_color)),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                if let Some(wm) = &app.doc.page_setup.watermark {
                                    let alpha = (wm.opacity.clamp(0.06, 0.55) * 255.0).round() as u8;
                                    let wm_col = Color32::from_rgba_unmultiplied(
                                        wm.color.r,
                                        wm.color.g,
                                        wm.color.b,
                                        alpha,
                                    );
                                    let wm_font = bold_font((54.0 * app.zoom).clamp(24.0, 92.0));
                                    let wm_painter =
                                        ui.painter().with_clip_rect(pr.intersect(ui.clip_rect()));
                                    let g = wm_painter
                                        .layout_no_wrap(wm.text.clone(), wm_font, wm_col);
                                    let shape = egui::epaint::TextShape {
                                        pos: Pos2::new(
                                            (pr.center().x - g.size().x * 0.38).round(),
                                            (pr.min.y + (pr.height().min(720.0) * 0.45)).round(),
                                        ),
                                        galley: g,
                                        underline: Stroke::NONE,
                                        fallback_color: wm_col,
                                        override_text_color: Some(wm_col),
                                        opacity_factor: 1.0,
                                        angle: if wm.diagonal { -0.45 } else { 0.0 },
                                    };
                                    wm_painter.add(shape);
                                }

                                // Serbest konumlandırılmış (Metnin Önünde) görselleri A4 kağıdı üzerinde serbest taşıma + 8 tutamaçla çiz!
                                draw_floating_images_on_page(
                                    app,
                                    ui,
                                    ctx,
                                    &pal,
                                    pr,
                                    paper_text,
                                    &slice.block_indices,
                                    &mut deferred_action,
                                );
                            }
                            ui.add_space(row_side_space);
                        });
                    }

                    if let Some(b_idx) = pending_remove_break {
                        if !app.doc.read_only {
                            app.snapshot_before_edit();
                            let next = app.doc.remove_block(b_idx);
                            app.active_block = next;
                            app.prune_unused_image_textures();
                            app.status_message = "Sayfa sonu kaldırıldı.".to_string();
                        }
                    } else {
                        apply_block_action(app, deferred_action);
                    }

                    ui.add_space(28.0);
                });
            app.telemetry.last_scroll_offset_y = scroll_out.state.offset.y;
            ctx.data_mut(|d| {
                d.insert_temp(egui::Id::new("anvilwrite_scroll_x"), scroll_out.state.offset.x);
                d.insert_temp(egui::Id::new("anvilwrite_scroll_vp"), scroll_vp);
            });
        });

    // 3. Sıfır-Çakışmalı Sağ Tık Menüsü + Mini Biçimlendirme Çubuğu (Tek dikey yığın!)
    draw_context_menu_and_mini_toolbar(app, ctx, &pal);
}

fn draw_top_ruler(
    app: &mut AnvilWriteApp,
    ui: &mut Ui,
    pal: &WordPalette,
    page_w: f32,
    pad_l: f32,
    pad_r: f32,
    zoom: f32,
) {
    let (bar_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
    let p = ui.painter().with_clip_rect(bar_rect.intersect(ui.clip_rect()));
    p.rect_filled(bar_rect, CornerRadius::ZERO, pal.ruler_bg);
    p.line_segment(
        [bar_rect.left_bottom(), bar_rect.right_bottom()],
        Stroke::new(1.0_f32, pal.ribbon_border),
    );

    let scroll_x = ui
        .ctx()
        .data(|d| d.get_temp::<f32>(egui::Id::new("anvilwrite_scroll_x")))
        .unwrap_or(0.0);
    let start_x = ((bar_rect.width() - page_w) * 0.5).max(20.0) + bar_rect.min.x - scroll_x;
    let end_x = start_x + page_w;

    // Sol ve sağ kenar boşluğu bölgeleri
    let left_m = Rect::from_min_max(
        Pos2::new(start_x, bar_rect.min.y + 3.0),
        Pos2::new(start_x + pad_l, bar_rect.max.y - 3.0),
    );
    let right_m = Rect::from_min_max(
        Pos2::new(end_x - pad_r, bar_rect.min.y + 3.0),
        Pos2::new(end_x, bar_rect.max.y - 3.0),
    );
    p.rect_filled(left_m, CornerRadius::ZERO, pal.ruler_margin_bg);
    p.rect_filled(right_m, CornerRadius::ZERO, pal.ruler_margin_bg);

    // Santimetre çizgileri ve rakamlar (1 cm = 10 mm)
    let px_per_cm = 10.0 * PT_PER_MM * PX_PER_PT * zoom;
    let content_start = start_x + pad_l;
    let total_cm = ((page_w - pad_l - pad_r) / px_per_cm).floor().max(1.0) as i32;
    for cm in 0..=total_cm {
        let x = content_start + cm as f32 * px_per_cm;
        if x > end_x - pad_r + 1.0 {
            break;
        }
        p.line_segment(
            [Pos2::new(x, bar_rect.max.y - 7.0), Pos2::new(x, bar_rect.max.y - 2.0)],
            Stroke::new(1.0_f32, pal.text_muted),
        );
        if cm > 0 {
            let g = p.layout_no_wrap(cm.to_string(), regular_font(9.0), pal.text_muted);
            p.galley(
                Pos2::new((x - g.size().x * 0.5).round(), bar_rect.min.y + 2.0),
                g,
                pal.text_muted,
            );
        }
        let half_x = x + px_per_cm * 0.5;
        if half_x < end_x - pad_r {
            p.line_segment(
                [
                    Pos2::new(half_x, bar_rect.max.y - 5.0),
                    Pos2::new(half_x, bar_rect.max.y - 2.0),
                ],
                Stroke::new(0.8_f32, pal.ribbon_divider),
            );
        }
    }

    // MS Word Etkileşimli Girinti Tutamaçları: bağımsız 14×12px tutamaçlar (yanlışlıkla tıklamayı önler!)
    let (indent_l_pt, first_l_pt) = app
        .doc
        .blocks
        .get(app.active_block)
        .and_then(|b| b.as_paragraph())
        .map(|par| (par.indent_left_pt, par.first_line_indent_pt))
        .unwrap_or((0.0, 0.0));
    let px_per_pt = PX_PER_PT * zoom;
    let first_x = (content_start + (indent_l_pt + first_l_pt) * px_per_pt)
        .clamp(content_start, (end_x - pad_r - 20.0).max(content_start));
    let left_x = (content_start + indent_l_pt * px_per_pt)
        .clamp(content_start, (end_x - pad_r - 20.0).max(content_start));

    let first_hit = Rect::from_center_size(Pos2::new(first_x, bar_rect.min.y + 6.0), Vec2::new(14.0, 12.0));
    let left_hit = Rect::from_center_size(Pos2::new(left_x, bar_rect.max.y - 6.0), Vec2::new(14.0, 12.0));
    let first_resp = ui
        .interact(first_hit, ui.id().with("ruler_first_indent"), Sense::drag())
        .on_hover_text("İlk Satır Girintisi (sürükleyin)");
    let left_resp = ui
        .interact(left_hit, ui.id().with("ruler_left_indent"), Sense::drag())
        .on_hover_text("Sol Girinti (sürükleyin)");

    // İlk Satır Üçgeni (▽)
    p.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(first_x - 4.5, bar_rect.min.y + 2.0),
            Pos2::new(first_x + 4.5, bar_rect.min.y + 2.0),
            Pos2::new(first_x, bar_rect.min.y + 9.0),
        ],
        pal.word_blue_bright,
        Stroke::NONE,
    ));
    // Sol Girinti Üçgeni (△)
    p.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(left_x, bar_rect.max.y - 9.0),
            Pos2::new(left_x - 4.5, bar_rect.max.y - 2.0),
            Pos2::new(left_x + 4.5, bar_rect.max.y - 2.0),
        ],
        pal.word_blue,
        Stroke::NONE,
    ));

    if first_resp.hovered() || left_resp.hovered() || first_resp.dragged() || left_resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if (first_resp.drag_started() || left_resp.drag_started()) && !app.doc.read_only {
        app.snapshot_before_edit();
    }
    if first_resp.dragged() && !app.doc.read_only {
        if let Some(pos) = first_resp.interact_pointer_pos() {
            let new_pt = ((pos.x - content_start) / px_per_pt).clamp(0.0, 180.0);
            let snapped = (new_pt / 4.5).round() * 4.5;
            if let Some(par) = app
                .doc
                .blocks
                .get_mut(app.active_block)
                .and_then(|b| b.as_paragraph_mut())
            {
                par.first_line_indent_pt = (snapped - par.indent_left_pt).clamp(0.0, 120.0);
                app.stats_dirty = true;
            }
        }
    } else if left_resp.dragged() && !app.doc.read_only {
        if let Some(pos) = left_resp.interact_pointer_pos() {
            let new_pt = ((pos.x - content_start) / px_per_pt).clamp(0.0, 180.0);
            let snapped = (new_pt / 4.5).round() * 4.5;
            if let Some(par) = app
                .doc
                .blocks
                .get_mut(app.active_block)
                .and_then(|b| b.as_paragraph_mut())
            {
                par.indent_left_pt = snapped;
                app.stats_dirty = true;
            }
        }
    }
}

struct PageSheetSlice {
    block_indices: Vec<usize>,
    preceding_page_break_idx: Option<usize>,
}

/// Belge bloklarını gerçek A4/Letter kağıt yapraklarına böler (`PageBreak` ve `page_break_before`).
fn split_blocks_into_pages(doc: &anvilwrite_core::Document) -> Vec<PageSheetSlice> {
    let mut pages: Vec<PageSheetSlice> = vec![PageSheetSlice {
        block_indices: Vec::new(),
        preceding_page_break_idx: None,
    }];
    for (idx, block) in doc.blocks.iter().enumerate() {
        match block {
            Block::PageBreak => {
                pages.push(PageSheetSlice {
                    block_indices: Vec::new(),
                    preceding_page_break_idx: Some(idx),
                });
            }
            Block::Paragraph(p) if p.page_break_before => {
                if !pages.last().map(|s| s.block_indices.is_empty()).unwrap_or(true) {
                    pages.push(PageSheetSlice {
                        block_indices: Vec::new(),
                        preceding_page_break_idx: None,
                    });
                }
                pages.last_mut().unwrap().block_indices.push(idx);
            }
            _ => {
                pages.last_mut().unwrap().block_indices.push(idx);
            }
        }
    }
    pages
}

/// Dinamik üstbilgi / altbilgi alan tokenları için kompakt hızlı ekleme hapları.
fn draw_hf_token_pills(ui: &mut Ui, pal: &WordPalette, target: &mut String) -> bool {
    let mut inserted = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 2.0);
        ui.label(
            egui::RichText::new("Alan Ekle:")
                .font(regular_font(9.2))
                .color(pal.text_muted),
        );
        for &(label, token, tip) in &[
            ("Sayfa X/Y", "Sayfa {{SAYFA}} / {{TOPLAM_SAYFA}}", "Dinamik sayfa / toplam sayfa numarası ekle"),
            ("Tarih", "{{TARIH}}", "Güncel tarih alanı ({{TARIH}}) ekle"),
            ("Başlık", "{{BASLIK}}", "Belge başlığı alanı ({{BASLIK}}) ekle"),
            ("Yazar", "{{YAZAR}}", "Belge yazarı alanı ({{YAZAR}}) ekle"),
        ] {
            let btn = egui::Button::new(
                egui::RichText::new(label)
                    .font(bold_font(9.2))
                    .color(pal.word_blue_bright),
            )
            .fill(pal.input_bg)
            .stroke(Stroke::new(0.8_f32, pal.ribbon_border))
            .corner_radius(CornerRadius::same(10));
            let resp = ui.add(btn).on_hover_text(tip);
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                if !target.is_empty() && !target.ends_with(' ') {
                    target.push_str("  ");
                }
                target.push_str(token);
                inserted = true;
            }
        }
    });
    inserted
}

/// Sayfa üstüne doğrudan tıklayıp düzenlenebilen Üstbilgi (Header) alanı.
#[allow(clippy::too_many_arguments)]
fn draw_inline_header_zone(
    app: &mut AnvilWriteApp,
    ui: &mut Ui,
    ctx: &egui::Context,
    pal: &WordPalette,
    base_content_w: f32,
    _paper_text: Color32,
    page_num: usize,
    total_pages: usize,
    suppress_hf: bool,
    is_first_page: bool,
) -> Rect {
    if app.editing_header && !app.doc.read_only && (!suppress_hf || is_first_page) {
        let frame_resp = egui::Frame::new()
            .fill(pal.ribbon_card_bg)
            .stroke(Stroke::new(1.2_f32, pal.word_blue_bright))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                // Beyaz sayfa içindeki koyu tema UI girişlerinin siyah-üstüne-siyah olmasını önle!
                ui.visuals_mut().override_text_color = Some(pal.text_primary);
                ui.set_width((base_content_w - 18.0).max(180.0));
                let before_header = app.doc.page_setup.header_text.clone();
                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Üstbilgi")
                            .font(bold_font(10.0))
                            .color(pal.word_blue_bright),
                    );
                    let te_w = (base_content_w - 165.0).max(120.0);
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut app.doc.page_setup.header_text)
                            .id(egui::Id::new(("anvilwrite_inline_header_edit", page_num)))
                            .desired_width(te_w)
                            .font(regular_font(10.0 * app.zoom))
                            .text_color(pal.text_primary)
                            .hint_text("Üstbilgi metni (ör: {{BASLIK}} — {{TARIH}})..."),
                    );
                    changed |= resp.changed();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let close_r = ui.small_button("Kapat (Esc)");
                        if close_r.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if close_r.clicked() {
                            app.editing_header = false;
                        }
                    });
                });
                ui.add_space(3.0);
                changed |= draw_hf_token_pills(ui, pal, &mut app.doc.page_setup.header_text);
                if changed {
                    let after_header =
                        std::mem::replace(&mut app.doc.page_setup.header_text, before_header);
                    app.snapshot_before_edit();
                    app.doc.page_setup.header_text = after_header;
                }
            });
        return frame_resp.response.rect;
    }

    let (h_rect, h_resp) =
        ui.allocate_exact_size(Vec2::new(base_content_w, 24.0), Sense::click());
    if h_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::Text);
        ui.painter().rect_stroke(
            h_rect,
            CornerRadius::same(3),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(24, 90, 189, 130)),
            egui::StrokeKind::Inside,
        );
    }
    if h_resp.clicked() {
        app.editing_header = true;
        app.editing_footer = false;
        app.context_menu_pos = None;
    }

    let file_name = app
        .file_path
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str());
    let hdr_raw = app.doc.page_setup.header_text.trim();
    let hdr_resolved =
        app.doc
            .resolve_header_footer_tokens(hdr_raw, page_num, total_pages, file_name);
    let hdr_trimmed = hdr_resolved.trim();
    if !suppress_hf && !hdr_trimmed.is_empty() {
        ui.painter().text(
            Pos2::new(h_rect.max.x - 4.0, h_rect.center().y),
            egui::Align2::RIGHT_CENTER,
            hdr_trimmed,
            regular_font(9.5 * app.zoom),
            Color32::from_gray(120),
        );
    } else if h_resp.hovered() {
        let hint = if suppress_hf {
            "İlk Sayfa (Kapak) — Üstbilgiyi düzenlemek için tıklayın..."
        } else {
            "Üstbilgi eklemek için tıklayın..."
        };
        ui.painter().text(
            h_rect.center(),
            egui::Align2::CENTER_CENTER,
            hint,
            regular_font(9.5),
            Color32::from_rgba_unmultiplied(24, 90, 189, 175),
        );
    }
    h_rect
}

/// Sayfa altına doğrudan tıklayıp düzenlenebilen Altbilgi (Footer) + Sayfa No alanı.
#[allow(clippy::too_many_arguments)]
fn draw_inline_footer_zone(
    app: &mut AnvilWriteApp,
    ui: &mut Ui,
    ctx: &egui::Context,
    pal: &WordPalette,
    base_content_w: f32,
    _paper_text: Color32,
    page_num: usize,
    total_pages: usize,
    suppress_hf: bool,
) -> Rect {
    if app.editing_footer && !app.doc.read_only {
        let frame_resp = egui::Frame::new()
            .fill(pal.ribbon_card_bg)
            .stroke(Stroke::new(1.2_f32, pal.word_blue_bright))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.visuals_mut().override_text_color = Some(pal.text_primary);
                ui.set_width((base_content_w - 18.0).max(180.0));
                let before_ps = app.doc.page_setup.clone();
                let mut changed = false;
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("Altbilgi")
                            .font(bold_font(10.0))
                            .color(pal.word_blue_bright),
                    );
                    let te_w = (base_content_w - 315.0).clamp(80.0, (base_content_w - 40.0).max(80.0));
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut app.doc.page_setup.footer_text)
                                .id(egui::Id::new(("anvilwrite_inline_footer_edit", page_num)))
                                .desired_width(te_w)
                                .font(regular_font(10.0 * app.zoom))
                                .text_color(pal.text_primary)
                                .hint_text("Altbilgi metni ({{SAYFA}}, {{TARIH}})..."),
                        )
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.doc.page_setup.show_page_numbers, "Sayfa No")
                        .changed();
                    changed |= ui
                        .checkbox(
                            &mut app.doc.page_setup.different_first_page,
                            "İlk Sayfa Farklı",
                        )
                        .changed();
                    let close_r = ui.small_button("Kapat");
                    if close_r.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if close_r.clicked() {
                        app.editing_footer = false;
                    }
                });
                ui.add_space(3.0);
                changed |= draw_hf_token_pills(ui, pal, &mut app.doc.page_setup.footer_text);
                if changed {
                    let after_ps = std::mem::replace(&mut app.doc.page_setup, before_ps);
                    app.snapshot_before_edit();
                    app.doc.page_setup = after_ps;
                }
            });
        return frame_resp.response.rect;
    }

    let (f_rect, f_resp) =
        ui.allocate_exact_size(Vec2::new(base_content_w, 22.0), Sense::click());
    if f_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::Text);
        ui.painter().rect_stroke(
            f_rect,
            CornerRadius::same(3),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(24, 90, 189, 130)),
            egui::StrokeKind::Inside,
        );
    }
    if f_resp.clicked() {
        app.editing_footer = true;
        app.editing_header = false;
        app.context_menu_pos = None;
    }

    let file_name = app
        .file_path
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str());
    let raw_ft = app.doc.page_setup.footer_text.trim();
    let resolved_ft =
        app.doc
            .resolve_header_footer_tokens(raw_ft, page_num, total_pages, file_name);
    let has_page_tok = Document::template_has_page_token(raw_ft);
    let footer_str = if suppress_hf {
        String::new()
    } else {
        match (
            resolved_ft.trim().is_empty(),
            app.doc.page_setup.show_page_numbers && !has_page_tok,
        ) {
            (false, true) => format!(
                "{}  —  Sayfa {} / {}",
                resolved_ft.trim(),
                page_num,
                total_pages
            ),
            (false, false) => resolved_ft.trim().to_string(),
            (true, true) => format!("Sayfa {} / {}", page_num, total_pages),
            (true, false) => String::new(),
        }
    };

    if !footer_str.is_empty() {
        ui.painter().text(
            f_rect.center(),
            egui::Align2::CENTER_CENTER,
            footer_str,
            regular_font(9.5 * app.zoom),
            Color32::from_gray(128),
        );
    } else if f_resp.hovered() {
        let hint = if suppress_hf {
            "İlk Sayfa (Kapak) — Altbilgi / Sayfa Numarasını düzenlemek için tıklayın..."
        } else {
            "Altbilgi veya Sayfa Numarası eklemek için tıklayın..."
        };
        ui.painter().text(
            f_rect.center(),
            egui::Align2::CENTER_CENTER,
            hint,
            regular_font(9.5),
            Color32::from_rgba_unmultiplied(24, 90, 189, 175),
        );
    }
    f_rect
}

enum BlockAction {
    None,
    InsertParagraphAfter(usize),
    SplitAt(usize, usize),
    ReplaceWithHr(usize),
    MergeWithPrev(usize),
    MergeWithNext(usize),
    RemoveBlock(usize),
    MoveBlockUp(usize),
    MoveBlockDown(usize),
    IndentDelta(usize, f32),
    FocusBlock(usize),
    ConvertTableToText(usize),
    RefreshLinkedTable(usize),
}

/// Bir sayfadaki blok indekslerini `num_cols` (2 veya 3) sütuna paylaştırır;
/// `column_break_before` bayrağına kesinlikle uyar, açık sütun sonu yoksa blokları dengeli böler.
fn split_blocks_into_columns(
    doc: &anvilwrite_core::Document,
    block_indices: &[usize],
    num_cols: usize,
) -> Vec<Vec<usize>> {
    let cols = num_cols.clamp(1, 3);
    let mut buckets = vec![Vec::new(); cols];
    if block_indices.is_empty() || cols == 1 {
        if !buckets.is_empty() {
            buckets[0] = block_indices.to_vec();
        }
        return buckets;
    }

    let has_explicit_break = block_indices.iter().skip(1).any(|&idx| {
        doc.blocks
            .get(idx)
            .and_then(|b| b.as_paragraph())
            .map(|p| p.column_break_before)
            .unwrap_or(false)
    });

    if has_explicit_break {
        let mut cur_col = 0usize;
        for &idx in block_indices {
            let is_col_break = doc
                .blocks
                .get(idx)
                .and_then(|b| b.as_paragraph())
                .map(|p| p.column_break_before)
                .unwrap_or(false);
            if is_col_break && !buckets[cur_col].is_empty() && cur_col + 1 < cols {
                cur_col += 1;
            }
            buckets[cur_col].push(idx);
        }
        return buckets;
    }

    let weights: Vec<f32> = block_indices
        .iter()
        .map(|&idx| match doc.blocks.get(idx) {
            Some(Block::Paragraph(p)) => (p.char_count() as f32 / 36.0).ceil().max(1.0),
            Some(Block::Table(t)) => (t.rows.len() as f32 * 1.8).max(3.0),
            Some(Block::Image(im)) => (im.height_pt / 24.0).max(4.0),
            Some(Block::Chart(_)) => 8.0,
            Some(Block::Callout(cb)) => (cb.body.chars().count() as f32 / 40.0).ceil().max(2.5),
            Some(Block::Shape(_)) => 4.5,
            _ => 1.5,
        })
        .collect();
    let total_w: f32 = weights.iter().sum::<f32>().max(1.0);
    let target_per_col = total_w / cols as f32;
    let mut cur_col = 0usize;
    let mut acc = 0.0f32;
    for (pos, (&idx, &w)) in block_indices.iter().zip(weights.iter()).enumerate() {
        let remaining_blocks = block_indices.len() - pos;
        let remaining_cols = cols - cur_col;
        if cur_col + 1 < cols
            && !buckets[cur_col].is_empty()
            && (acc >= target_per_col || remaining_blocks < remaining_cols)
        {
            cur_col += 1;
            acc = 0.0;
        }
        buckets[cur_col].push(idx);
        acc += w;
    }
    buckets
}

#[allow(clippy::too_many_arguments)]
fn draw_document_blocks(
    app: &mut AnvilWriteApp,
    ui: &mut Ui,
    ctx: &egui::Context,
    pal: &WordPalette,
    content_w: f32,
    paper_text: Color32,
    scroll_target: Option<usize>,
    block_indices: &[usize],
    page_origin_est: Pos2,
) -> BlockAction {
    let mut action = BlockAction::None;
    let block_count = app.doc.blocks.len();
    let zoom = app.zoom;
    let show_marks = app.settings.show_formatting_marks;
    app.ensure_cached_block_numbering();
    let zoom_key = (zoom * 100.0).round() as u16;
    let use_block_cull = block_indices.len() > 25 && scroll_target.is_none();
    let blk_clip_min = ui.clip_rect().min.y - 400.0;
    let blk_clip_max = ui.clip_rect().max.y + 400.0;

    for &idx in block_indices {
        let is_active = app.active_block == idx && !app.editing_header && !app.editing_footer;
        // Serbest konumlandırılmış görseller metin akışında 0px yer kaplar — kırpma/yer ayırma dışı!
        if let Block::Image(im) = &app.doc.blocks[idx] {
            if im.position_mode == anvilwrite_core::ImagePositionMode::FreeFloating {
                continue;
            }
        }
        let block_cache_key: u64 = match &app.doc.blocks[idx] {
            Block::Paragraph(p) => p.id,
            Block::Table(t) => t.id,
            Block::Image(im) => im.id,
            Block::Callout(cb) => cb.id,
            Block::Chart(ch) => ch.id,
            Block::Equation(eq) => eq.id,
            Block::Shape(sh) => sh.id,
            Block::PageBreak | Block::HorizontalRule => u64::MAX - (idx as u64),
        };
        if use_block_cull && !is_active {
            let est_h = app
                .block_height_cache
                .get(&(block_cache_key, zoom_key))
                .copied()
                .unwrap_or(28.0);
            let cur_y = ui.cursor().min.y;
            if cur_y + est_h < blk_clip_min || cur_y > blk_clip_max {
                ui.allocate_exact_size(Vec2::new(content_w, est_h), Sense::hover());
                continue;
            }
        }
        let block_y_start = ui.cursor().min.y;

        match &app.doc.blocks[idx] {
            Block::PageBreak => {
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(content_w, 26.0), Sense::click());
                if resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let y = rect.center().y;
                ui.painter().line_segment(
                    [Pos2::new(rect.min.x, y), Pos2::new(rect.max.x, y)],
                    Stroke::new(1.2_f32, pal.word_blue_bright),
                );
                let g = ui.painter().layout_no_wrap(
                    " ——— Sayfa Sonu ——— ".to_string(),
                    bold_font(10.0),
                    pal.word_blue_bright,
                );
                let label_r = Rect::from_center_size(rect.center(), g.size() + Vec2::new(12.0, 4.0));
                ui.painter().rect_filled(label_r, CornerRadius::same(4), pal.ribbon_card_bg);
                ui.painter().galley(
                    Pos2::new(
                        (rect.center().x - g.size().x * 0.5).round(),
                        (rect.center().y - g.size().y * 0.5).round(),
                    ),
                    g,
                    pal.word_blue_bright,
                );
                if resp.clicked() {
                    app.active_block = idx;
                }
                if resp.secondary_clicked() {
                    app.context_menu_pos = resp.interact_pointer_pos();
                    app.context_menu_block = idx;
                }
                if is_active
                    && !app.doc.read_only
                    && !ctx.wants_keyboard_input()
                    && ctx.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace))
                {
                    action = BlockAction::RemoveBlock(idx);
                }
                let measured_h = (ui.cursor().min.y - block_y_start).max(16.0);
                app.block_height_cache.insert((block_cache_key, zoom_key), measured_h);
                continue;
            }
            Block::HorizontalRule => {
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(content_w, 16.0), Sense::click());
                if resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().line_segment(
                    [Pos2::new(rect.min.x, rect.center().y), Pos2::new(rect.max.x, rect.center().y)],
                    Stroke::new(
                        if is_active { 2.0_f32 } else { 1.2_f32 },
                        if is_active {
                            pal.word_blue_bright
                        } else {
                            Color32::from_gray(175)
                        },
                    ),
                );
                if resp.clicked() {
                    app.active_block = idx;
                }
                if is_active
                    && !app.doc.read_only
                    && !ctx.wants_keyboard_input()
                    && ctx.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace))
                {
                    action = BlockAction::RemoveBlock(idx);
                }
                let measured_h = (ui.cursor().min.y - block_y_start).max(16.0);
                app.block_height_cache.insert((block_cache_key, zoom_key), measured_h);
                continue;
            }
            Block::Table(_) => {
                if let Some(rm) = draw_table_block(app, ui, pal, idx, content_w, paper_text, is_active) {
                    action = rm;
                }
                let measured_h = (ui.cursor().min.y - block_y_start).max(16.0);
                app.block_height_cache.insert((block_cache_key, zoom_key), measured_h);
                continue;
            }
            Block::Image(_) => {
                if let Some(rm) = draw_image_block(
                    app,
                    ui,
                    ctx,
                    pal,
                    idx,
                    content_w,
                    paper_text,
                    is_active,
                    page_origin_est,
                ) {
                    action = rm;
                }
                let measured_h = (ui.cursor().min.y - block_y_start).max(16.0);
                app.block_height_cache.insert((block_cache_key, zoom_key), measured_h);
                continue;
            }
            Block::Callout(_) => {
                if let Some(rm) = draw_callout_block(app, ui, pal, idx, content_w, paper_text, is_active) {
                    action = rm;
                }
                let measured_h = (ui.cursor().min.y - block_y_start).max(16.0);
                app.block_height_cache.insert((block_cache_key, zoom_key), measured_h);
                continue;
            }
            Block::Chart(_) => {
                if let Some(rm) = draw_chart_block(app, ui, pal, idx, content_w, paper_text, is_active) {
                    action = rm;
                }
                let measured_h = (ui.cursor().min.y - block_y_start).max(16.0);
                app.block_height_cache.insert((block_cache_key, zoom_key), measured_h);
                continue;
            }
            Block::Equation(_) => {
                if let Some(rm) = draw_equation_block(app, ui, pal, idx, content_w, paper_text, is_active) {
                    action = rm;
                }
                let measured_h = (ui.cursor().min.y - block_y_start).max(16.0);
                app.block_height_cache.insert((block_cache_key, zoom_key), measured_h);
                continue;
            }
            Block::Shape(_) => {
                if let Some(rm) = draw_shape_block(app, ui, ctx, pal, idx, content_w, is_active) {
                    action = rm;
                }
                let measured_h = (ui.cursor().min.y - block_y_start).max(16.0);
                app.block_height_cache.insert((block_cache_key, zoom_key), measured_h);
                continue;
            }
            Block::Paragraph(_) => {}
        }

        // Paragraf verilerini oku (O(1) önbellekli başlık & liste numarası — O(n²) tarama yok!)
        let (list_num, heading_num_prefix) = app
            .cached_numbering
            .as_ref()
            .map(|(_, _, _, h_pref, l_idx)| {
                (
                    l_idx.get(idx).copied().unwrap_or(1),
                    h_pref.get(idx).cloned().unwrap_or_default(),
                )
            })
            .unwrap_or_else(|| {
                (
                    app.doc.numbered_list_index(idx),
                    app.doc.heading_number_prefix(idx),
                )
            });
        let p_clone = app.doc.blocks[idx].as_paragraph().unwrap().clone();
        let space_before = (p_clone.space_before_pt * zoom).max(0.0);
        let space_after = (p_clone.space_after_pt * zoom).max(2.0);
        let list_indent = if p_clone.list_kind != ListKind::None {
            (22.0 + p_clone.list_level as f32 * 18.0) * zoom
        } else {
            0.0
        };
        let indent_px = p_clone.indent_left_pt * PX_PER_PT * zoom + list_indent;

        if space_before > 0.5 {
            ui.add_space(space_before);
        }

        let para_frame = egui::Frame::new()
            .fill(
                p_clone
                    .shading
                    .map(rgb_to_c32)
                    .unwrap_or(Color32::TRANSPARENT),
            )
            .corner_radius(CornerRadius::same(4))
            .inner_margin(if p_clone.shading.is_some() {
                egui::Margin::symmetric(8, 5)
            } else {
                egui::Margin::ZERO
            });

        let row_resp = para_frame.show(ui, |ui| {
            // Alıntı / Yoğun Alıntı sol vurgu çizgisi
            let quote_pad = if matches!(p_clone.style, ParagraphStyle::Quote | ParagraphStyle::IntenseQuote) {
                12.0 * zoom
            } else {
                0.0
            };

            ui.horizontal_top(|ui| {
                if indent_px + quote_pad > 0.5 {
                    ui.add_space(indent_px + quote_pad);
                }

                // Liste işareti veya otomatik akademik başlık numarası (`1.`, `1.1.`, `1.1.1.`)
                let marker_w = if p_clone.list_kind != ListKind::None {
                    let marker = match p_clone.list_kind {
                        ListKind::Bullet => match p_clone.list_level % 3 {
                            0 => "•".to_string(),
                            1 => "◦".to_string(),
                            _ => "▪".to_string(),
                        },
                        ListKind::Numbered => format!("{}.", list_num),
                        ListKind::None => String::new(),
                    };
                    let font_px =
                        (p_clone.primary_style().font_size * PX_PER_PT * zoom).clamp(9.0, 48.0);
                    let r = ui.label(
                        egui::RichText::new(marker)
                            .font(bold_font(font_px))
                            .color(paper_text),
                    );
                    r.rect.width() + 6.0
                } else if !heading_num_prefix.is_empty()
                    && !p_clone
                        .plain_text()
                        .trim_start()
                        .starts_with(heading_num_prefix.trim())
                {
                    let st = p_clone.primary_style();
                    let font_px = (st.font_size * PX_PER_PT * zoom).clamp(9.0, 48.0);
                    let h_col = st.color.map(rgb_to_c32).unwrap_or(paper_text);
                    let r = ui.label(
                        egui::RichText::new(heading_num_prefix.trim_end())
                            .font(bold_font(font_px))
                            .color(h_col),
                    );
                    r.rect.width() + 6.0
                } else {
                    0.0
                };

                // Paragraf Baş Harf Büyütme (Drop Cap — editoryal büyük baş harf, Türkçe İ desteğiyle!)
                let drop_cap_w = if p_clone.drop_cap && !is_active {
                    let plain_dc = p_clone.plain_text();
                    if let Some(first_ch) = plain_dc.trim_start().chars().next() {
                        let dc_px = (p_clone.primary_style().font_size * PX_PER_PT * zoom * 2.15)
                            .clamp(22.0, 62.0);
                        let dc_sz = Vec2::new(dc_px * 0.92, dc_px * 1.05);
                        let (dc_rect, _) = ui.allocate_exact_size(dc_sz, Sense::hover());
                        ui.painter().rect_filled(
                            dc_rect,
                            CornerRadius::same(4),
                            Color32::from_rgba_unmultiplied(
                                pal.word_blue.r(),
                                pal.word_blue.g(),
                                pal.word_blue.b(),
                                20,
                            ),
                        );
                        let dc_glyph = anvilwrite_core::transform_text_tr(
                            &first_ch.to_string(),
                            anvilwrite_core::CaseTransform::Uppercase,
                        );
                        ui.painter().text(
                            dc_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            dc_glyph,
                            bold_font(dc_px),
                            pal.word_blue,
                        );
                        dc_sz.x + 6.0
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };

                let text_w = (content_w - indent_px - quote_pad - marker_w - drop_cap_w - 6.0).max(120.0);

                // ── GERÇEK MS WORD / APA 7 İÇİNDEKİLER (TOC) SATIRI: Sağa hizalı noktalı lider + TEK TIKLA BAŞLIĞA GİT! ──
                // Yalnızca gerçek TOC bölümü altındaki satırlar (veya açık noktalı liderliler) tıklanabilir olur;
                // sıradan "<metin>\t<sayı>" satırları (ör. "Toplam\t1500") düzenlenebilir kalır!
                if let Some((toc_title, toc_page)) = app
                    .doc
                    .is_toc_entry_at(idx)
                    .then(|| p_clone.parse_toc_entry())
                    .flatten()
                {
                    let st = p_clone.primary_style();
                    let font_px = (st.font_size * PX_PER_PT * zoom).clamp(9.0, 26.0);
                    let font_id = app
                        .font_mgr
                        .resolve_font(&st.font_family, st.bold, st.italic, font_px);
                    let row_h = (font_px * 1.48).max(20.0 * zoom);
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(text_w, row_h), Sense::click());

                    let hovered = resp.hovered();
                    if hovered {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        ui.painter().rect_filled(
                            rect.expand2(Vec2::new(4.0, 1.0)),
                            CornerRadius::same(4),
                            Color32::from_rgba_unmultiplied(24, 90, 189, 24),
                        );
                    }
                    let txt_col = if hovered {
                        pal.word_blue
                    } else {
                        st.color.map(rgb_to_c32).unwrap_or(paper_text)
                    };
                    let title_g = ui.painter().layout_no_wrap(toc_title.clone(), font_id.clone(), txt_col);
                    let page_g = ui.painter().layout_no_wrap(toc_page.clone(), font_id, txt_col);
                    let title_end_x = rect.min.x + title_g.size().x;
                    let page_start_x = (rect.max.x - page_g.size().x - 2.0).max(title_end_x + 12.0);
                    let mid_y = rect.center().y;

                    ui.painter().galley(
                        Pos2::new(rect.min.x.round(), (mid_y - title_g.size().y * 0.5).round()),
                        title_g,
                        txt_col,
                    );
                    // Sürekli, piksel-hizalı noktalı kılavuz çizgisi (. . . . .)
                    let dot_start = title_end_x + 8.0;
                    let dot_end = page_start_x - 8.0;
                    if dot_end > dot_start + 4.0 {
                        let dot_col = if hovered {
                            Color32::from_rgba_unmultiplied(24, 90, 189, 150)
                        } else {
                            Color32::from_rgb(148, 163, 184)
                        };
                        let dot_y = (mid_y + font_px * 0.22).round();
                        let step = (5.0 * zoom).max(4.0);
                        let mut x = dot_start;
                        while x <= dot_end {
                            ui.painter().circle_filled(Pos2::new(x, dot_y), (0.85 * zoom).clamp(0.7, 1.25), dot_col);
                            x += step;
                        }
                    }
                    ui.painter().galley(
                        Pos2::new(page_start_x.round(), (mid_y - page_g.size().y * 0.5).round()),
                        page_g,
                        txt_col,
                    );

                    if scroll_target == Some(idx) {
                        resp.scroll_to_me(Some(egui::Align::Center));
                    }
                    let resp = resp.on_hover_text(format!("Hedefe gitmek için tıklayın (Sayfa {})", toc_page));
                    if resp.clicked() {
                        app.editing_header = false;
                        app.editing_footer = false;
                        app.context_menu_pos = None;
                        if let Some(target) = find_toc_target_heading(&app.doc, &toc_title) {
                            app.active_block = target.block_index;
                            app.scroll_to_block = Some(target.block_index);
                            app.focus_block = Some(target.block_index);
                            app.status_message = format!(
                                "Başlığa gidildi: {} (Sayfa {})",
                                target.text, target.page_number
                            );
                        } else if let Some((target_idx, target_pg)) =
                            app.doc.find_figure_or_table_target(&toc_title)
                        {
                            app.active_block = target_idx;
                            app.scroll_to_block = Some(target_idx);
                            app.focus_block = Some(target_idx);
                            app.status_message = format!(
                                "Öğeye gidildi: {} (Sayfa {})",
                                toc_title, target_pg
                            );
                        }
                    }
                    if resp.secondary_clicked() {
                        app.active_block = idx;
                        app.context_menu_pos = resp.interact_pointer_pos();
                        app.context_menu_block = idx;
                    }
                } else if is_active {
                    // Aktif paragraf: CANLI ÇOKLU-RUN ZENGİN METİN (`TextEdit::layouter`) + Kısmi Seçim + Akıcı Klavye!
                    let mut text_buf = p_clone.plain_text();
                    let align = match p_clone.alignment {
                        Alignment::Left | Alignment::Justify => egui::Align::LEFT,
                        Alignment::Center => egui::Align::Center,
                        Alignment::Right => egui::Align::RIGHT,
                    };

                    let enter_pressed = ctx.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift);
                    let tab_pressed = ctx.input(|i| i.key_pressed(Key::Tab));
                    let shift_held = ctx.input(|i| i.modifiers.shift);
                    let backspace_pressed = ctx.input(|i| i.key_pressed(Key::Backspace));
                    let delete_pressed = ctx.input(|i| i.key_pressed(Key::Delete));
                    let up_pressed = ctx.input(|i| i.key_pressed(Key::ArrowUp));
                    let down_pressed = ctx.input(|i| i.key_pressed(Key::ArrowDown));
                    let ctrl_held = ctx.input(|i| i.modifiers.ctrl);

                    // Canlı layouter: yazarken bile çoklu run kalın/italik/renk/vurgu korunur!
                    let live_spell = app.live_spellcheck;
                    let block_search_ranges = if app.show_find_replace && !app.search_matches.is_empty() {
                        collect_block_search_char_ranges(&text_buf, idx, &app.search_matches)
                    } else {
                        Vec::new()
                    };
                    let mark_col = pal.word_blue_bright;
                    let p_for_layout = p_clone.clone();
                    let font_mgr_ptr = &mut app.font_mgr as *mut crate::fonts::SystemFontManager;
                    let eff_default_ink = if let Some(sh) = p_clone.shading {
                        if is_light_c32(rgb_to_c32(sh)) {
                            Color32::from_rgb(24, 28, 34)
                        } else {
                            Color32::from_rgb(235, 239, 245)
                        }
                    } else {
                        paper_text
                    };
                    let mut layouter = move |ui: &egui::Ui, buf: &str, wrap_width: f32| {
                        let mut p_tmp = p_for_layout.clone();
                        if p_tmp.plain_text() != buf {
                            p_tmp.sync_plain_text_smart(buf.to_string());
                        }
                        // Güvenli: layouter sadece bu senkron `show` çağrısı içinde çalışır.
                        let fm = unsafe { &mut *font_mgr_ptr };
                        let job = build_paragraph_layout_job(
                            &p_tmp,
                            fm,
                            zoom,
                            eff_default_ink,
                            wrap_width,
                            false,
                            false,
                            &block_search_ranges,
                            mark_col,
                        );
                        ui.fonts(|f| f.layout_job(job))
                    };

                    let edit_id = egui::Id::new(("anvilwrite_para_edit", app.doc_session_id, p_clone.id));
                    let hint = if idx == 0 && block_count == 1 {
                        egui::RichText::new("Yazmaya başlayın...")
                            .color(Color32::from_rgb(136, 144, 158))
                    } else {
                        egui::RichText::new("")
                    };
                    // Salt Okunur modda kullanıcı yine de metin seçip kopyalayabilsin (&str tamponu)!
                    let output = if app.doc.read_only {
                        let mut ro_slice: &str = text_buf.as_str();
                        egui::TextEdit::multiline(&mut ro_slice)
                            .id(edit_id)
                            .frame(false)
                            .desired_width(text_w)
                            .desired_rows(1)
                            .horizontal_align(align)
                            .layouter(&mut layouter)
                            .hint_text(hint)
                            .show(ui)
                    } else {
                        egui::TextEdit::multiline(&mut text_buf)
                            .id(edit_id)
                            .frame(false)
                            .desired_width(text_w)
                            .desired_rows(1)
                            .horizontal_align(align)
                            .layouter(&mut layouter)
                            .hint_text(hint)
                            .show(ui)
                    };
                    if live_spell {
                        paint_paragraph_spell_squiggles(
                            ui.painter(),
                            &output.galley,
                            output.galley_pos,
                            p_clone.id,
                            &text_buf,
                            0,
                            &app.spell_checker,
                            &mut app.spell_span_cache,
                        );
                    }
                    let resp = output.response;
                    // Çoklu paragraf seçimi görsel vurgusu + fareyle sürekli paragraf sürükleme
                    if let Some(((sb, _), (eb, _))) = app.normalized_multi_selection() {
                        if idx >= sb && idx <= eb {
                            let hl = Color32::from_rgba_unmultiplied(
                                pal.solid_accent_bg().r(),
                                pal.solid_accent_bg().g(),
                                pal.solid_accent_bg().b(),
                                if pal.dark { 72 } else { 52 },
                            );
                            let clip_r = resp.rect.intersect(ui.clip_rect());
                            if clip_r.width() > 0.0 && clip_r.height() > 0.0 {
                                ui.painter().rect_filled(clip_r, CornerRadius::same(2), hl);
                            }
                        }
                    }
                    let ptr_pos = ctx.input(|i| i.pointer.interact_pos());
                    let ptr_pressed = ctx.input(|i| i.pointer.primary_pressed());
                    let ptr_down = ctx.input(|i| i.pointer.primary_down());
                    let ptr_released = ctx.input(|i| i.pointer.primary_released());
                    if ptr_pressed {
                        if let Some(pos) = ptr_pos {
                            if resp.rect.contains(pos) {
                                if !shift_held {
                                    app.clear_multi_selection();
                                }
                                app.mouse_multi_drag_anchor = Some((idx, app.active_cursor_char));
                            }
                        }
                    } else if ptr_down {
                        if let (Some(anchor), Some(pos)) = (app.mouse_multi_drag_anchor, ptr_pos) {
                            if resp.rect.contains(pos) && anchor.0 != idx {
                                let plen = text_buf.chars().count();
                                let fc = if idx > anchor.0 { plen } else { 0 };
                                app.multi_para_selection = Some((anchor, (idx, fc)));
                            }
                        }
                    } else if ptr_released {
                        app.mouse_multi_drag_anchor = None;
                    }
                    if app.focus_block == Some(idx) {
                        resp.request_focus();
                        let text_len = text_buf.chars().count();
                        let desired_c = app.active_cursor_char.min(text_len);
                        if let Some(mut state) = egui::TextEdit::load_state(ctx, edit_id) {
                            let range = if let Some((lo, hi)) = app.active_selection {
                                let clo = lo.min(hi).min(text_len);
                                let chi = lo.max(hi).min(text_len);
                                if clo < chi {
                                    let (sec, pri) =
                                        if desired_c == clo { (chi, clo) } else { (clo, chi) };
                                    egui::text::CCursorRange::two(
                                        egui::text::CCursor::new(sec),
                                        egui::text::CCursor::new(pri),
                                    )
                                } else {
                                    egui::text::CCursorRange::one(egui::text::CCursor::new(
                                        desired_c,
                                    ))
                                }
                            } else {
                                egui::text::CCursorRange::one(egui::text::CCursor::new(desired_c))
                            };
                            state.cursor.set_char_range(Some(range));
                            state.store(ctx, edit_id);
                        }
                        app.focus_block = None;
                    } else if let Some(cr) = output.cursor_range {
                        let a = cr.primary.ccursor.index;
                        let b = cr.secondary.ccursor.index;
                        app.active_cursor_char = a;
                        if a != b {
                            app.active_selection = Some((a.min(b), a.max(b)));
                        } else {
                            app.active_selection = None;
                        }
                    }
                    if scroll_target == Some(idx) {
                        resp.scroll_to_me(Some(egui::Align::Center));
                    }

                    // Biçimlendirme işareti (¶)
                    if show_marks {
                        let p_pos = Pos2::new(resp.rect.max.x - 10.0, resp.rect.min.y + 2.0);
                        ui.painter().text(
                            p_pos,
                            egui::Align2::LEFT_TOP,
                            "¶",
                            regular_font(11.0),
                            pal.word_blue_bright,
                        );
                    }

                    if resp.changed() && !app.doc.read_only {
                        let before_txt = p_clone.plain_text();
                        let is_code_para = p_clone.style == ParagraphStyle::Code;
                        // Enter ile gelen yeni satır -> yumuşak `\n` içeren paragraflarda bile tam YENİ eklenen `\n` konumundan böl!
                        if enter_pressed && text_buf.contains('\n') {
                            if !is_code_para
                                && app.settings.auto_format_as_you_type
                                && is_horizontal_rule_trigger(&before_txt)
                            {
                                action = BlockAction::ReplaceWithHr(idx);
                            } else {
                                // Önceki metin ile yeni metin arasındaki ilk farkı (veya imleç konumunu) bul!
                                let before_chars: Vec<char> = before_txt.chars().collect();
                                let after_chars: Vec<char> = text_buf.chars().collect();
                                let mut nl_char_pos: Option<usize> = None;
                                let mut ci = 0usize;
                                while ci < after_chars.len() {
                                    if ci >= before_chars.len() || after_chars[ci] != before_chars[ci] {
                                        if after_chars[ci] == '\n' {
                                            nl_char_pos = Some(ci);
                                        }
                                        break;
                                    }
                                    ci += 1;
                                }
                                let nl_char_pos = nl_char_pos.or_else(|| {
                                    text_buf.rfind('\n').map(|b| text_buf[..b].chars().count())
                                });
                                if let Some(split_char) = nl_char_pos {
                                    let mut cleaned = String::with_capacity(text_buf.len());
                                    for (i, ch) in after_chars.iter().enumerate() {
                                        if i != split_char {
                                            cleaned.push(*ch);
                                        }
                                    }
                                    app.snapshot_before_edit();
                                    if let Some(p) = app.doc.blocks[idx].as_paragraph_mut() {
                                        p.sync_plain_text_smart(cleaned.clone());
                                    }
                                    app.record_para_edit_if_tracked(idx, before_txt, cleaned);
                                    action = BlockAction::SplitAt(idx, split_char);
                                } else {
                                    action = BlockAction::InsertParagraphAfter(idx);
                                }
                            }
                        } else {
                            // MS Word Yazarken Otomatik Biçimlendir (AutoFormat As You Type) + Hızlı Parçalar (Snippets)
                            let mut final_txt = text_buf.clone();
                            let mut auto_list: Option<ListKind> = None;
                            let mut expanded_snippet_trig: Option<String> = None;
                            if let Some((expanded, trig)) = app.try_expand_snippet_in_text(&final_txt) {
                                final_txt = expanded;
                                expanded_snippet_trig = Some(trig);
                            } else if !is_code_para && app.settings.auto_format_as_you_type {
                                match evaluate_autoformat(&text_buf, p_clone.list_kind) {
                                    AutoFormatAction::ConvertToList { kind, remaining_text } => {
                                        auto_list = Some(kind);
                                        final_txt = remaining_text;
                                    }
                                    AutoFormatAction::ReplaceText(rep) => {
                                        final_txt = rep;
                                    }
                                    AutoFormatAction::None => {}
                                }
                            }
                            if auto_list.is_some() || expanded_snippet_trig.is_some() {
                                app.snapshot_before_edit();
                            } else {
                                app.snapshot_before_typing_edit(idx, &before_txt, &final_txt);
                            }
                            if let Some(p) = app.doc.blocks[idx].as_paragraph_mut() {
                                if let Some(lk) = auto_list {
                                    p.list_kind = lk;
                                }
                                p.sync_plain_text_smart(final_txt.clone());
                            }
                            if let Some(trig) = expanded_snippet_trig {
                                let new_len = final_txt.chars().count();
                                app.active_cursor_char = new_len;
                                app.active_selection = None;
                                app.focus_block = Some(idx);
                                if let Some(mut state) = egui::TextEdit::load_state(ctx, edit_id) {
                                    let ccursor = egui::text::CCursor::new(new_len);
                                    state.cursor.set_char_range(Some(egui::text::CCursorRange::one(ccursor)));
                                    state.store(ctx, edit_id);
                                }
                                app.status_message = format!("Hızlı parça genişletildi: {}", trig);
                            }
                            app.record_para_edit_if_tracked(idx, before_txt, final_txt);
                            if app.show_find_replace {
                                app.refresh_search();
                            }
                        }
                    } else if resp.has_focus() && !app.doc.read_only {
                        let cur_len = text_buf.chars().count();
                        if backspace_pressed && app.active_cursor_char == 0 && app.active_selection.is_none() && idx > 0 {
                            action = BlockAction::MergeWithPrev(idx);
                        } else if delete_pressed
                            && app.active_selection.is_none()
                            && app.active_cursor_char >= cur_len
                            && idx + 1 < block_count
                            && matches!(app.doc.blocks.get(idx + 1), Some(Block::Paragraph(_)))
                        {
                            action = BlockAction::MergeWithNext(idx);
                        } else if tab_pressed {
                            if let Some((expanded, trig)) = app.try_expand_snippet_exact_suffix(&text_buf) {
                                let prev_txt = text_buf.clone();
                                app.snapshot_before_edit();
                                if let Some(p) = app.doc.blocks[idx].as_paragraph_mut() {
                                    p.sync_plain_text_smart(expanded.clone());
                                }
                                let new_len = expanded.chars().count();
                                app.active_cursor_char = new_len;
                                app.active_selection = None;
                                app.focus_block = Some(idx);
                                if let Some(mut state) = egui::TextEdit::load_state(ctx, edit_id) {
                                    let ccursor = egui::text::CCursor::new(new_len);
                                    state.cursor.set_char_range(Some(egui::text::CCursorRange::one(ccursor)));
                                    state.store(ctx, edit_id);
                                }
                                app.status_message = format!("Hızlı parça genişletildi: {}", trig);
                                app.record_para_edit_if_tracked(idx, prev_txt, expanded);
                            } else {
                                action = BlockAction::IndentDelta(idx, if shift_held { -18.0 } else { 18.0 });
                            }
                        } else if up_pressed && (ctrl_held || app.active_cursor_char == 0) && idx > 0 {
                            action = BlockAction::FocusBlock(idx - 1);
                        } else if down_pressed && (ctrl_held || app.active_cursor_char >= cur_len) && idx + 1 < block_count {
                            action = BlockAction::FocusBlock(idx + 1);
                        }
                    }

                    if resp.secondary_clicked() {
                        app.context_menu_pos = resp.interact_pointer_pos();
                        app.context_menu_block = idx;
                    }
                } else {
                    // Aktif olmayan paragraf: tam çoklu-run zengin metin (`LayoutJob`) çizimi + canlı kırmızı dalgalı yazım denetimi!
                    let eff_ink = if let Some(sh) = p_clone.shading {
                        if is_light_c32(rgb_to_c32(sh)) {
                            Color32::from_rgb(24, 28, 34)
                        } else {
                            Color32::from_rgb(235, 239, 245)
                        }
                    } else {
                        paper_text
                    };
                    let block_search_ranges = if app.show_find_replace && !app.search_matches.is_empty() {
                        let plain_for_find = p_clone.plain_text();
                        collect_block_search_char_ranges(&plain_for_find, idx, &app.search_matches)
                    } else {
                        Vec::new()
                    };
                    let job = build_paragraph_layout_job(
                        &p_clone,
                        &mut app.font_mgr,
                        zoom,
                        eff_ink,
                        text_w,
                        show_marks,
                        p_clone.drop_cap,
                        &block_search_ranges,
                        pal.word_blue_bright,
                    );
                    let galley = ui.fonts(|f| f.layout_job(job));
                    let h = galley.size().y.max(18.0 * zoom);
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(text_w, h), Sense::click());
                    if resp.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::Text);
                    }
                    let draw_x = match p_clone.alignment {
                        Alignment::Center => (rect.center().x - galley.size().x * 0.5).max(rect.min.x),
                        Alignment::Right => (rect.max.x - galley.size().x).max(rect.min.x),
                        Alignment::Left | Alignment::Justify => rect.min.x,
                    };
                    let draw_pos = Pos2::new(draw_x.round(), rect.min.y.round());
                    if app.live_spellcheck {
                        let plain_for_spell = p_clone.plain_text();
                        let skipped_dc = if p_clone.drop_cap {
                            let ws = plain_for_spell
                                .chars()
                                .take_while(|c| c.is_whitespace())
                                .count();
                            let total = plain_for_spell.chars().count();
                            if ws < total { ws + 1 } else { ws }
                        } else {
                            0
                        };
                        paint_paragraph_spell_squiggles(
                            ui.painter(),
                            &galley,
                            draw_pos,
                            p_clone.id,
                            &plain_for_spell,
                            skipped_dc,
                            &app.spell_checker,
                            &mut app.spell_span_cache,
                        );
                    }
                    if let Some(((sb, _), (eb, _))) = app.normalized_multi_selection() {
                        if idx >= sb && idx <= eb {
                            let hl = Color32::from_rgba_unmultiplied(
                                pal.solid_accent_bg().r(),
                                pal.solid_accent_bg().g(),
                                pal.solid_accent_bg().b(),
                                if pal.dark { 72 } else { 52 },
                            );
                            let clip_r = rect.intersect(ui.clip_rect());
                            if clip_r.width() > 0.0 && clip_r.height() > 0.0 {
                                ui.painter().rect_filled(clip_r, CornerRadius::same(2), hl);
                            }
                        }
                    }
                    let ptr_pos = ctx.input(|i| i.pointer.interact_pos());
                    let ptr_pressed = ctx.input(|i| i.pointer.primary_pressed());
                    let ptr_down = ctx.input(|i| i.pointer.primary_down());
                    let ptr_released = ctx.input(|i| i.pointer.primary_released());
                    if ptr_pressed {
                        if let Some(pos) = ptr_pos {
                            if rect.contains(pos) {
                                app.mouse_multi_drag_anchor = Some((idx, 0));
                            }
                        }
                    } else if ptr_down {
                        if let (Some(anchor), Some(pos)) = (app.mouse_multi_drag_anchor, ptr_pos) {
                            if rect.contains(pos) && anchor.0 != idx {
                                let plen = p_clone.plain_text().chars().count();
                                let fc = if idx > anchor.0 { plen } else { 0 };
                                app.multi_para_selection = Some((anchor, (idx, fc)));
                            }
                        }
                    } else if ptr_released {
                        app.mouse_multi_drag_anchor = None;
                    }
                    ui.painter().galley(draw_pos, galley, paper_text);

                    if scroll_target == Some(idx) {
                        resp.scroll_to_me(Some(egui::Align::Center));
                    }
                    if resp.clicked() {
                        app.editing_header = false;
                        app.editing_footer = false;
                        if ctx.input(|i| i.modifiers.shift) && app.active_block != idx {
                            let anchor = app
                                .multi_para_selection
                                .map(|(a, _)| a)
                                .unwrap_or((app.active_block, app.active_cursor_char));
                            let plen = p_clone.plain_text().chars().count();
                            let fc = if idx > anchor.0 { plen } else { 0 };
                            app.multi_para_selection = Some((anchor, (idx, fc)));
                        } else {
                            app.clear_multi_selection();
                        }
                        if !app.doc.read_only {
                            if let Some(fp_style) = app.format_painter.take() {
                                app.snapshot_before_edit();
                                if let Some(p) = app.doc.blocks[idx].as_paragraph_mut() {
                                    p.apply_style_all(|st| *st = fp_style.clone());
                                }
                                app.status_message = "Biçim Boyacısı uygulandı.".to_string();
                            }
                        }
                        app.active_block = idx;
                        app.focus_block = Some(idx);
                    }
                    if resp.secondary_clicked() {
                        app.active_block = idx;
                        app.context_menu_pos = resp.interact_pointer_pos();
                        app.context_menu_block = idx;
                    }
                }
            });
        });

        if matches!(p_clone.style, ParagraphStyle::Quote | ParagraphStyle::IntenseQuote) {
            let r = row_resp.response.rect;
            ui.painter().line_segment(
                [Pos2::new(r.min.x + 3.0, r.min.y + 2.0), Pos2::new(r.min.x + 3.0, r.max.y - 2.0)],
                Stroke::new(3.0_f32, pal.word_blue),
            );
        }
        if p_clone.border_bottom {
            let r = row_resp.response.rect;
            ui.painter().line_segment(
                [Pos2::new(r.min.x, r.max.y + 1.0), Pos2::new(r.max.x, r.max.y + 1.0)],
                Stroke::new(1.2_f32, pal.word_blue_bright),
            );
        }
        let measured_h = (ui.cursor().min.y - block_y_start).max(16.0);
        app.block_height_cache
            .insert((block_cache_key, zoom_key), measured_h);

        // Sol Kenar Satır Numaraları (WordCraft Layout görünümü!)
        if app.doc.page_setup.show_line_numbers {
            let r = row_resp.response.rect;
            let num_x = r.min.x - 16.0 * zoom;
            ui.painter().text(
                Pos2::new(num_x, r.min.y + 8.5 * zoom),
                egui::Align2::RIGHT_CENTER,
                format!("{}", idx + 1),
                regular_font((9.0 * zoom).clamp(7.5, 13.0)),
                Color32::from_rgb(138, 148, 166),
            );
        }

        // Sayfa Sağ Kenar Boşluğunda Konuşma Balonu Yorumlar (scroll_vp kırpmalı, modallar üstüne taşmaz!)
        if !app.doc.comments.is_empty()
            && app.view_mode == ViewMode::PrintLayout
            && !app.any_blocking_modal_open()
        {
            let scroll_vp = ctx
                .data(|d| d.get_temp::<Rect>(egui::Id::new("anvilwrite_scroll_vp")))
                .unwrap_or_else(|| ctx.screen_rect());
            let r = row_resp.response.rect;
            let balloon_x = r.max.x + 36.0 * zoom;
            let balloon_w = 172.0_f32;
            if balloon_x + balloon_w + 8.0 < scroll_vp.max.x
                && !app.show_review_panel
                && r.intersects(scroll_vp)
            {
                let mut offset_y = 0.0_f32;
                let overlay = ctx
                    .layer_painter(egui::LayerId::new(
                        egui::Order::Middle,
                        egui::Id::new("anvilwrite_margin_comment_balloons"),
                    ))
                    .with_clip_rect(scroll_vp);
                for c in app
                    .doc
                    .comments
                    .iter()
                    .filter(|c| c.paragraph_id == p_clone.id && !c.resolved)
                    .take(3)
                {
                    let b_rect = Rect::from_min_size(
                        Pos2::new(balloon_x, r.min.y + offset_y),
                        Vec2::new(balloon_w, 46.0),
                    );
                    // Kesikli safir kılavuz çizgisi (paragraf sağ kenarından Bento yorum kartına)
                    let ly = (r.min.y + offset_y + 13.0).min(b_rect.center().y);
                    let mut dx = r.max.x + 2.0;
                    while dx < balloon_x - 2.0 {
                        overlay.line_segment(
                            [Pos2::new(dx, ly), Pos2::new((dx + 4.0).min(balloon_x - 2.0), ly)],
                            Stroke::new(1.0_f32, pal.accent_pill_border()),
                        );
                        dx += 7.0;
                    }
                    overlay.rect_filled(b_rect, CornerRadius::same(8), pal.ribbon_card_bg);
                    overlay.rect_stroke(
                        b_rect,
                        CornerRadius::same(8),
                        Stroke::new(1.0_f32, pal.ribbon_border),
                        egui::StrokeKind::Inside,
                    );
                    // Sol safir vurgu şeridi (3px)
                    let stripe = Rect::from_min_size(
                        Pos2::new(b_rect.min.x + 1.0, b_rect.min.y + 6.0),
                        Vec2::new(3.0, b_rect.height() - 12.0),
                    );
                    overlay.rect_filled(stripe, CornerRadius::same(2), pal.word_blue_bright);
                    let text_painter = overlay.with_clip_rect(
                        b_rect.shrink2(Vec2::new(6.0, 2.0)).intersect(scroll_vp),
                    );
                    let author_short: String = c.author.chars().take(22).collect();
                    text_painter.text(
                        Pos2::new(b_rect.min.x + 11.0, b_rect.min.y + 13.0),
                        egui::Align2::LEFT_CENTER,
                        author_short,
                        bold_font(10.0),
                        pal.word_blue_bright,
                    );
                    let snippet: String = if c.text.chars().count() > 26 {
                        format!("{}…", c.text.chars().take(25).collect::<String>())
                    } else {
                        c.text.clone()
                    };
                    text_painter.text(
                        Pos2::new(b_rect.min.x + 11.0, b_rect.min.y + 31.0),
                        egui::Align2::LEFT_CENTER,
                        snippet,
                        regular_font(10.0),
                        pal.text_primary,
                    );
                    offset_y += 52.0;
                }
            }
        }

        ui.add_space(space_after);
    }

    action
}

fn apply_block_action(app: &mut AnvilWriteApp, action: BlockAction) {
    // Döngü sonrası güvenli belge yapısal mutasyonları
    match action {
        BlockAction::None => {}
        BlockAction::SplitAt(idx, char_pos) => {
            let empty_list_item = app
                .doc
                .blocks
                .get(idx)
                .and_then(|b| b.as_paragraph())
                .map(|p| p.list_kind != ListKind::None && p.is_empty())
                .unwrap_or(false);
            if empty_list_item {
                if let Some(p) = app.doc.blocks[idx].as_paragraph_mut() {
                    p.list_kind = ListKind::None;
                }
                app.focus_block = Some(idx);
            } else {
                let next = app.doc.split_paragraph_at(idx, char_pos);
                app.active_block = next;
                app.active_cursor_char = 0;
                app.active_selection = None;
                app.focus_block = Some(next);
            }
            app.stats_dirty = true;
        }
        BlockAction::ReplaceWithHr(idx) => {
            app.snapshot_before_edit();
            if idx < app.doc.blocks.len() {
                app.doc.blocks[idx] = Block::HorizontalRule;
                let next = app.doc.insert_paragraph_after(idx, false);
                app.active_block = next;
                app.focus_block = Some(next);
                app.status_message = "Yatay çizgi otomatik eklendi (---).".to_string();
            }
        }
        BlockAction::InsertParagraphAfter(idx) => {
            app.snapshot_before_edit();
            // Boş liste maddesinde Enter -> listeyi sonlandır
            let empty_list_item = app
                .doc
                .blocks
                .get(idx)
                .and_then(|b| b.as_paragraph())
                .map(|p| p.list_kind != ListKind::None && p.is_empty())
                .unwrap_or(false);
            if empty_list_item {
                if let Some(p) = app.doc.blocks[idx].as_paragraph_mut() {
                    p.list_kind = ListKind::None;
                }
                app.focus_block = Some(idx);
            } else {
                let next = app.doc.insert_paragraph_after(idx, true);
                app.active_block = next;
                app.active_cursor_char = 0;
                app.active_selection = None;
                app.focus_block = Some(next);
            }
            app.stats_dirty = true;
        }
        BlockAction::MergeWithPrev(idx) => {
            if idx > 0
                && idx < app.doc.blocks.len()
                && matches!(app.doc.blocks[idx], Block::Paragraph(_))
                && matches!(app.doc.blocks[idx - 1], Block::Paragraph(_))
            {
                let prev_char_len = app.doc.blocks[idx - 1]
                    .as_paragraph()
                    .map(|p| p.plain_text().chars().count())
                    .unwrap_or(0);
                app.snapshot_before_edit();
                if let Some(prev) = app.doc.merge_paragraph_with_previous(idx) {
                    app.active_block = prev;
                    app.active_cursor_char = prev_char_len;
                    app.active_selection = None;
                    app.focus_block = Some(prev);
                }
            }
        }
        BlockAction::MergeWithNext(idx) => {
            if idx + 1 < app.doc.blocks.len()
                && matches!(app.doc.blocks[idx], Block::Paragraph(_))
                && matches!(app.doc.blocks[idx + 1], Block::Paragraph(_))
            {
                let cur_len = app.doc.blocks[idx]
                    .as_paragraph()
                    .map(|p| p.plain_text().chars().count())
                    .unwrap_or(0);
                app.snapshot_before_edit();
                if let Some(kept) = app.doc.merge_paragraph_with_previous(idx + 1) {
                    app.active_block = kept;
                    app.active_cursor_char = cur_len;
                    app.active_selection = None;
                    app.focus_block = Some(kept);
                }
            }
        }
        BlockAction::RemoveBlock(idx) => {
            app.snapshot_before_edit();
            let next = app.doc.remove_block(idx);
            app.active_block = next;
            app.active_selection = None;
            app.active_cursor_char = 0;
            app.focus_block = Some(next);
            app.prune_unused_image_textures();
        }
        BlockAction::MoveBlockUp(idx) => {
            if idx > 0 && idx < app.doc.blocks.len() {
                app.snapshot_before_edit();
                app.doc.blocks.swap(idx, idx - 1);
                app.active_block = idx - 1;
            }
        }
        BlockAction::MoveBlockDown(idx) => {
            if idx + 1 < app.doc.blocks.len() {
                app.snapshot_before_edit();
                app.doc.blocks.swap(idx, idx + 1);
                app.active_block = idx + 1;
            }
        }
        BlockAction::IndentDelta(idx, delta) => {
            app.snapshot_before_edit();
            if let Some(p) = app.doc.blocks.get_mut(idx).and_then(|b| b.as_paragraph_mut()) {
                p.indent_left_pt = (p.indent_left_pt + delta).clamp(0.0, 180.0);
                if p.list_kind != ListKind::None {
                    if delta > 0.0 {
                        p.list_level = (p.list_level + 1).min(4);
                    } else {
                        p.list_level = p.list_level.saturating_sub(1);
                    }
                }
            }
        }
        BlockAction::FocusBlock(idx) => {
            app.active_block = idx;
            app.focus_block = Some(idx);
        }
        BlockAction::ConvertTableToText(idx) => {
            app.active_block = idx;
            app.convert_active_table_to_text("\t");
        }
        BlockAction::RefreshLinkedTable(idx) => {
            let _ = app.refresh_linked_table(idx);
        }
    }
}

/// Beyaz A4 kağıdı üzerinde Koyu Tema aktifken bile %100 yüksek kontrastlı blok içi araç çubuğu çerçevesi.
fn draw_inline_block_toolbar(
    ui: &mut Ui,
    pal: &WordPalette,
    add_contents: impl FnOnce(&mut Ui),
) {
    egui::Frame::new()
        .fill(pal.ribbon_card_bg)
        .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.visuals_mut().override_text_color = Some(pal.text_primary);
            ui.visuals_mut().selection.bg_fill = pal.word_blue;
            ui.visuals_mut().selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
                add_contents(ui);
            });
        });
}

/// Etkileşimli belge içi Tablo düzenleyici (`w:tbl`).
fn draw_table_block(
    app: &mut AnvilWriteApp,
    ui: &mut Ui,
    pal: &WordPalette,
    idx: usize,
    content_w: f32,
    paper_text: Color32,
    is_active: bool,
) -> Option<BlockAction> {
    let mut act = None;
    let Some(mut tbl) = app.doc.blocks[idx].as_table().cloned() else {
        return None;
    };
    let mut dirty = false;
    let mut skip_undo_snapshot = false;

    ui.add_space(6.0);
    // AnvilGrid Canlı Bağlı Tablo Şeridi (`Veriyi Yenile`)
    if let Some(ref lsrc) = tbl.linked_grid_source {
        ui.scope(|ui| {
            ui.visuals_mut().override_text_color = Some(pal.text_primary);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "AnvilGrid Bağlı Tablo — {}!{}",
                        lsrc.sheet_name, lsrc.range_a1
                    ))
                    .font(bold_font(9.8))
                    .color(pal.word_blue_bright),
                );
                if !app.doc.read_only {
                    let rbtn = ui
                        .small_button(
                            egui::RichText::new("Veriyi Yenile").color(pal.text_primary),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(
                            "AnvilGrid kaynağından hücre verilerini canlı olarak yeniden yükle",
                        );
                    if rbtn.clicked() {
                        act = Some(BlockAction::RefreshLinkedTable(idx));
                    }
                }
            });
        });
        ui.add_space(2.0);
    }
    // Akademik Tablo Başlığı (`Tablo 1: ...` — APA 7 / YÖK kuralına göre tablonun üstünde yer alır)
    if is_active || !tbl.caption.trim().is_empty() {
        let cap_resp = ui.add(
            egui::TextEdit::singleline(&mut tbl.caption)
                .id(egui::Id::new(("anvilwrite_tbl_cap", tbl.id)))
                .frame(false)
                .interactive(!app.doc.read_only)
                .desired_width(content_w)
                .font(bold_font(10.2 * app.zoom))
                .text_color(paper_text)
                .hint_text("Tablo başlığı (Ör: Tablo 1: Performans Karşılaştırması)..."),
        );
        if cap_resp.gained_focus() || cap_resp.clicked() {
            app.active_block = idx;
            app.editing_header = false;
            app.editing_footer = false;
        }
        if cap_resp.changed() {
            dirty = true;
        }
        ui.add_space(3.0);
    }
    if is_active && !app.doc.read_only {
        let raw_rc = app
            .active_table_cell
            .and_then(|(b, r, c)| {
                if b == idx {
                    Some((
                        r.min(tbl.rows.len().saturating_sub(1)),
                        c.min(tbl.col_count().saturating_sub(1)),
                    ))
                } else {
                    None
                }
            })
            .unwrap_or((tbl.rows.len().saturating_sub(1), tbl.col_count().saturating_sub(1)));
        let cur_rc = tbl.resolve_visible_cell(raw_rc.0, raw_rc.1);
        draw_inline_block_toolbar(ui, pal, |ui| {
            ui.label(egui::RichText::new("Tablo:").font(bold_font(10.5)).color(pal.word_blue_bright));
            if ui.small_button("+ Satır").clicked() {
                tbl.add_row();
                dirty = true;
            }
            if ui.small_button("- Satır").clicked() {
                tbl.remove_row_at(cur_rc.0);
                let (nr, nc) = tbl.resolve_visible_cell(cur_rc.0, cur_rc.1);
                app.active_table_cell = Some((idx, nr, nc));
                dirty = true;
            }
            if ui.small_button("+ Sütun").clicked() {
                tbl.add_col();
                dirty = true;
            }
            if ui.small_button("- Sütun").clicked() {
                tbl.remove_col_at(cur_rc.1);
                let (nr, nc) = tbl.resolve_visible_cell(cur_rc.0, cur_rc.1);
                app.active_table_cell = Some((idx, nr, nc));
                dirty = true;
            }
            egui::ComboBox::from_id_salt(("anvilwrite_tbl_preset", tbl.id))
                .width(105.0)
                .selected_text("Tablo Stili")
                .show_ui(ui, |ui| {
                    for &pr in TableStylePreset::ALL {
                        if ui.selectable_label(false, pr.label_tr()).clicked() {
                            tbl.apply_preset(pr);
                            dirty = true;
                        }
                    }
                });
            if ui.small_button("A→Z").on_hover_text("Aktif sütuna göre A→Z sırala (sayısal / Türkçe)").clicked() {
                tbl.sort_by_column(cur_rc.1, true);
                dirty = true;
            }
            if ui.small_button("Z→A").on_hover_text("Aktif sütuna göre Z→A sırala (sayısal / Türkçe)").clicked() {
                tbl.sort_by_column(cur_rc.1, false);
                dirty = true;
            }
            if ui.small_button("Metne Çevir").on_hover_text("Tabloyu sekmeyle ayrılmış metin paragraflarına çevir").clicked() {
                act = Some(BlockAction::ConvertTableToText(idx));
            }
            if ui.small_button("Σ TOPLA").on_hover_text("Aktif hücreye =TOPLA(YUKARI) hesapla").clicked() {
                if let Some(res) = tbl.evaluate_formula(cur_rc.0, cur_rc.1, "=TOPLA(YUKARI)") {
                    if let Some(cell) = tbl.rows.get_mut(cur_rc.0).and_then(|rw| rw.get_mut(cur_rc.1)) {
                        cell.text = res;
                        cell.bold = true;
                        dirty = true;
                    }
                }
            }
            if ui.small_button("x̄ ORT").on_hover_text("Aktif hücreye =ORTALAMA(YUKARI) hesapla").clicked() {
                if let Some(res) = tbl.evaluate_formula(cur_rc.0, cur_rc.1, "=ORTALAMA(YUKARI)") {
                    if let Some(cell) = tbl.rows.get_mut(cur_rc.0).and_then(|rw| rw.get_mut(cur_rc.1)) {
                        cell.text = res;
                        dirty = true;
                    }
                }
            }
            if ui.small_button("Birleştir →").on_hover_text("Aktif hücreyi sağdaki hücreyle birleştir (w:gridSpan)").clicked() {
                if tbl.merge_right(cur_rc.0, cur_rc.1) {
                    dirty = true;
                }
            }
            if ui.small_button("Birleştir ↓").on_hover_text("Aktif hücreyi alttaki hücreyle birleştir (w:vMerge)").clicked() {
                if tbl.merge_down(cur_rc.0, cur_rc.1) {
                    dirty = true;
                }
            }
            if ui.small_button("Hücreyi Böl").on_hover_text("Birleştirilmiş hücreyi tekrar ayır").clicked() {
                if tbl.split_cell(cur_rc.0, cur_rc.1) {
                    dirty = true;
                }
            }
            if ui.small_button(if tbl.header_row { "Başlık Tekrarı: Açık" } else { "Başlık Tekrarı: Kapalı" })
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text("Sayfa sonuna taşan tablolarda 1. başlık satırını otomatik tekrarla (w:tblHeader)")
                .clicked()
            {
                tbl.header_row = !tbl.header_row;
                dirty = true;
            }
            if !tbl.col_widths_pct.is_empty()
                && ui.small_button("Eşit Sütunlar")
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Tüm sütun genişliklerini eşit dağıt")
                    .clicked()
            {
                tbl.col_widths_pct.clear();
                dirty = true;
            }
            if ui.small_button(if tbl.show_borders { "Kenarlık: Açık" } else { "Kenarlık: Gizli" }).clicked() {
                tbl.show_borders = !tbl.show_borders;
                dirty = true;
            }
            if ui.small_button("Sil").clicked() {
                act = Some(BlockAction::RemoveBlock(idx));
            }
        });
        ui.add_space(4.0);
    }

    let cols = tbl.col_count().max(1);
    let col_weights = tbl.normalized_col_widths();
    let pad_per_col = if cols > 10 { 4.0 } else { 14.0 };
    let cell_margin_x: i8 = if cols > 10 { 2 } else { 6 };
    let total_inner_w = (content_w - (cols as f32) * pad_per_col).max(cols as f32 * 14.0);
    let min_col_px = (total_inner_w / cols as f32).min(40.0).max(14.0);
    let col_widths_px: Vec<f32> = col_weights
        .iter()
        .map(|w| (w * total_inner_w).max(min_col_px))
        .collect();
    let span_cell_w = |start_c: usize, span: usize| -> f32 {
        let sum_inner: f32 = (start_c..(start_c + span).min(col_widths_px.len()))
            .map(|ci| col_widths_px[ci])
            .sum();
        sum_inner + (span.saturating_sub(1) as f32) * (cell_margin_x as f32 * 2.0)
    };
    let border_col = if tbl.show_borders {
        Color32::from_rgb(188, 196, 208)
    } else {
        Color32::from_rgba_unmultiplied(180, 188, 200, 70)
    };

    let tbl_frame_resp = egui::Frame::new()
        .stroke(Stroke::new(
            if is_active { 1.4_f32 } else { 1.0_f32 },
            if is_active { pal.word_blue_bright } else { border_col },
        ))
        .corner_radius(CornerRadius::same(3))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let repeat_every = 14usize;
            for r in 0..tbl.rows.len() {
                // Uzun tablolarda `w:tblHeader` etkinse her sayfa dilimi başında tekrarlanan başlık satırı önizlemesi göster!
                if r > 0 && r % repeat_every == 0 && tbl.header_row && !tbl.rows.is_empty() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        for (hc, hcell) in tbl.rows[0].iter().enumerate() {
                            if hcell.merged_hidden {
                                continue;
                            }
                            let h_w = span_cell_w(hc, hcell.col_span.max(1));
                            let fill = hcell
                                .shading
                                .map(rgb_to_c32)
                                .unwrap_or(Color32::from_rgb(235, 241, 250));
                            egui::Frame::new()
                                .fill(fill)
                                .stroke(Stroke::new(0.6_f32, pal.word_blue_bright))
                                .inner_margin(egui::Margin::symmetric(6, 3))
                                .show(ui, |ui| {
                                    ui.set_width(h_w);
                                    ui.label(
                                        egui::RichText::new(if hcell.text.trim().is_empty() {
                                            " "
                                        } else {
                                            hcell.text.as_str()
                                        })
                                        .font(bold_font(10.0 * app.zoom))
                                        .color(Color32::from_rgb(30, 58, 138)),
                                    );
                                });
                        }
                    });
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    for c in 0..tbl.rows[r].len() {
                        if tbl.rows[r][c].merged_hidden {
                            // Aynı satırdaki yatay birleştirme (`col_span > 1`) yüzünden gizliyse atla;
                            // üst satırdaki dikey birleştirme (`row_span > 1`) yüzünden gizliyse sütun kaymasını önlemek için eşleşen boşluk ayır!
                            let hidden_by_same_row = (0..c).any(|pc| {
                                let prev = &tbl.rows[r][pc];
                                !prev.merged_hidden && pc + prev.col_span.max(1) > c
                            });
                            if hidden_by_same_row {
                                continue;
                            }
                            let owner_fill = (0..r)
                                .rev()
                                .find_map(|pr| {
                                    tbl.rows[pr].iter().enumerate().find_map(|(pc, oc)| {
                                        if !oc.merged_hidden
                                            && pr + oc.row_span.max(1) > r
                                            && pc <= c
                                            && pc + oc.col_span.max(1) > c
                                        {
                                            Some(oc.shading)
                                        } else {
                                            None
                                        }
                                    })
                                })
                                .flatten()
                                .map(rgb_to_c32)
                                .unwrap_or(Color32::TRANSPARENT);
                            let cw = col_widths_px.get(c).copied().unwrap_or(60.0);
                            let (sp_rect, _) = ui.allocate_exact_size(
                                Vec2::new(cw + 12.0, 22.0),
                                Sense::hover(),
                            );
                            if owner_fill != Color32::TRANSPARENT {
                                ui.painter().rect_filled(sp_rect, CornerRadius::ZERO, owner_fill);
                            }
                            if tbl.show_borders {
                                ui.painter().line_segment(
                                    [sp_rect.left_top(), sp_rect.left_bottom()],
                                    Stroke::new(0.6_f32, border_col),
                                );
                                ui.painter().line_segment(
                                    [sp_rect.right_top(), sp_rect.right_bottom()],
                                    Stroke::new(0.6_f32, border_col),
                                );
                            }
                            continue;
                        }
                        let cell = &mut tbl.rows[r][c];
                        let span_c = cell.col_span.max(1);
                        let eff_w = span_cell_w(c, span_c);
                        let fill = cell
                            .shading
                            .map(rgb_to_c32)
                            .unwrap_or(Color32::TRANSPARENT);
                        let cell_ink = if let Some(sh) = cell.shading {
                            if is_light_c32(rgb_to_c32(sh)) {
                                Color32::from_rgb(24, 28, 34)
                            } else {
                                Color32::from_rgb(235, 239, 245)
                            }
                        } else {
                            paper_text
                        };
                        egui::Frame::new()
                            .fill(fill)
                            .stroke(Stroke::new(0.6_f32, border_col))
                            .inner_margin(egui::Margin::symmetric(cell_margin_x, 4))
                            .show(ui, |ui| {
                                ui.set_width(eff_w);
                                let font = if cell.bold || (r == 0 && tbl.header_row) {
                                    bold_font(11.0 * app.zoom)
                                } else {
                                    regular_font(11.0 * app.zoom)
                                };
                                let resp = ui.add(
                                    egui::TextEdit::multiline(&mut cell.text)
                                        .id(egui::Id::new(("anvilwrite_tbl", app.doc_session_id, tbl.id, r, c)))
                                        .frame(false)
                                        .interactive(!app.doc.read_only)
                                        .desired_width((eff_w - 6.0).max(12.0))
                                        .desired_rows(cell.row_span.max(1))
                                        .font(font)
                                        .text_color(cell_ink),
                                );
                                if resp.gained_focus() || resp.clicked() {
                                    app.active_block = idx;
                                    app.active_table_cell = Some((idx, r, c));
                                    app.editing_header = false;
                                    app.editing_footer = false;
                                }
                                if resp.secondary_clicked() {
                                    app.active_block = idx;
                                    app.active_table_cell = Some((idx, r, c));
                                    app.context_menu_block = idx;
                                    app.context_menu_pos = resp.interact_pointer_pos();
                                }
                                if resp.changed() {
                                    dirty = true;
                                }
                            });
                    }
                });
            }
        });
    // Canlı Tablo Sütun Genişliği Sürükleme Tutamaçları (her sütun sınırı fareyle boyutlandırılabilir;
    // Undo anlık görüntüsü yalnızca sürükleme başlangıcında 1 kez alınır!)
    if !app.doc.read_only && cols >= 2 {
        let tbl_rect = tbl_frame_resp.response.rect;
        let total_w = tbl_rect.width().max(80.0);
        let mut acc_x = tbl_rect.min.x;
        let clip_painter = ui.painter().with_clip_rect(tbl_rect.intersect(ui.clip_rect()));
        let col_chrome = cell_margin_x as f32 * 2.0;
        for c in 0..(cols - 1) {
            acc_x += col_widths_px[c] + col_chrome;
            let handle_rect = Rect::from_min_max(
                Pos2::new(acc_x - 3.5, tbl_rect.min.y),
                Pos2::new(acc_x + 3.5, tbl_rect.max.y),
            );
            let h_resp = ui.interact(
                handle_rect,
                egui::Id::new(("anvilwrite_tbl_col_drag", tbl.id, c)),
                Sense::drag(),
            );
            if h_resp.hovered() || h_resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                clip_painter.line_segment(
                    [Pos2::new(acc_x, tbl_rect.min.y), Pos2::new(acc_x, tbl_rect.max.y)],
                    Stroke::new(2.0_f32, pal.word_blue_bright),
                );
            }
            if h_resp.drag_started() {
                app.snapshot_before_edit();
            }
            if h_resp.dragged() {
                let dx = h_resp.drag_delta().x;
                if dx.abs() > 0.25 && tbl.adjust_col_divider(c, dx / total_w) {
                    dirty = true;
                    skip_undo_snapshot = true;
                }
            }
        }
    }
    ui.add_space(8.0);

    if dirty && !app.doc.read_only {
        if !skip_undo_snapshot {
            app.snapshot_before_edit();
        }
        app.doc.blocks[idx] = Block::Table(tbl);
    }
    act
}

fn image_tex_key(im: &anvilwrite_core::ImageBlock) -> (u64, bool, bool, u16) {
    (im.id, im.flip_horizontal, im.flip_vertical, im.rotation_deg % 360)
}

/// Gömülü görsel (`w:drawing`) tembel GPU dokusunu ayna/döndürme dönüşümleriyle birlikte önbellekler.
pub(crate) fn ensure_image_texture(app: &mut AnvilWriteApp, ctx: &egui::Context, im: &anvilwrite_core::ImageBlock) {
    let key = image_tex_key(im);
    if !app.image_textures.contains_key(&key) {
        // Aynı görselin eski döndürme/ayna VRAM dokularını temizle (VRAM sızıntısı sıfır!)
        app.image_textures.retain(|k, _| k.0 != im.id);
        if let Ok(mut decoded) = image::load_from_memory(&im.bytes) {
            if im.flip_horizontal {
                decoded = decoded.fliph();
            }
            if im.flip_vertical {
                decoded = decoded.flipv();
            }
            decoded = match im.rotation_deg % 360 {
                90 => decoded.rotate90(),
                180 => decoded.rotate180(),
                270 => decoded.rotate270(),
                _ => decoded,
            };
            // GPU doku üst sınırını güvenli tut (<= 2048px); belge içindeki ham `im.bytes` kayıpsız kalır.
            const MAX_GPU_TEX_SIDE: u32 = 2048;
            if decoded.width() > MAX_GPU_TEX_SIDE || decoded.height() > MAX_GPU_TEX_SIDE {
                decoded = decoded.resize(
                    MAX_GPU_TEX_SIDE,
                    MAX_GPU_TEX_SIDE,
                    image::imageops::FilterType::Triangle,
                );
            }
            let rgba = decoded.to_rgba8();
            let (w, h) = rgba.dimensions();
            let color_img =
                egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
            let tex = ctx.load_texture(
                format!("anvilwrite_img_{}_{}_{}_{}", key.0, key.1, key.2, key.3),
                color_img,
                egui::TextureOptions::LINEAR,
            );
            app.image_textures.insert(key, tex);
        }
    }
}

/// MS Word Resim Stilleri efektlerini (gölge, Polaroid/kart matı, çerçeve, saydamlık) canlı olarak çizer.
fn paint_image_with_effects(
    painter: &egui::Painter,
    img_rect: Rect,
    tex_id: Option<egui::TextureId>,
    im: &anvilwrite_core::ImageBlock,
    zoom: f32,
    pal: &WordPalette,
) {
    let cr = (im.corner_radius_pt * zoom).clamp(0.0, 36.0).round() as u8;
    let is_shadow_card = im.border_style == ImageBorderStyle::ShadowCard;
    let is_polaroid = im.border_style == ImageBorderStyle::Polaroid;
    let has_shadow = im.drop_shadow || is_shadow_card || is_polaroid;

    let outer_rect = if is_polaroid {
        let p = (6.0 * zoom).max(4.0);
        let b = (22.0 * zoom).max(14.0);
        Rect::from_min_max(
            Pos2::new(img_rect.min.x - p, img_rect.min.y - p),
            Pos2::new(img_rect.max.x + p, img_rect.max.y + b),
        )
    } else if is_shadow_card {
        img_rect.expand((5.0 * zoom).max(3.0))
    } else {
        img_rect
    };

    if has_shadow {
        let off = Vec2::new((4.0 * zoom).max(2.5), (5.0 * zoom).max(3.0));
        painter.rect_filled(
            outer_rect.translate(off).expand(1.5),
            CornerRadius::same(cr.saturating_add(2)),
            Color32::from_black_alpha(38),
        );
        painter.rect_filled(
            outer_rect.translate(off * 0.55),
            CornerRadius::same(cr.saturating_add(1)),
            Color32::from_black_alpha(46),
        );
    }

    if is_shadow_card || is_polaroid {
        painter.rect_filled(outer_rect, CornerRadius::same(cr.max(3)), Color32::WHITE);
    }

    let alpha = (im.opacity.clamp(0.15, 1.0) * 255.0).round() as u8;
    let tint = Color32::from_white_alpha(alpha);
    if let Some(tid) = tex_id {
        painter.image(
            tid,
            img_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            tint,
        );
    } else {
        painter.rect_filled(img_rect, CornerRadius::same(4), Color32::from_rgb(235, 240, 248));
        painter.rect_stroke(
            img_rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, pal.ribbon_border),
            egui::StrokeKind::Inside,
        );
    }

    let stroke_pt = im.border_style.stroke_pt();
    if stroke_pt > 0.05 {
        let stroke_col = if is_shadow_card || is_polaroid {
            Color32::from_rgb(210, 216, 224)
        } else {
            rgb_to_c32(im.border_color)
        };
        painter.rect_stroke(
            outer_rect,
            CornerRadius::same(cr),
            Stroke::new((stroke_pt * zoom).max(1.0), stroke_col),
            egui::StrokeKind::Inside,
        );
    }
}

/// MS Word 365 tarzı 8 tutamaçlı (4 köşe + 4 kenar) etkileşimli görsel boyutlandırma sistemi.
/// `(changed, drag_started)` döndürür.
#[allow(clippy::too_many_arguments)]
fn interact_image_8_handles(
    ui: &mut Ui,
    ctx: &egui::Context,
    pal: &WordPalette,
    img_rect: Rect,
    im: &mut anvilwrite_core::ImageBlock,
    px_per_pt: f32,
    max_w_pt: f32,
    allow_pos_shift: bool,
) -> (bool, bool) {
    #[derive(Clone, Copy)]
    enum Handle {
        Nw,
        N,
        Ne,
        E,
        Se,
        S,
        Sw,
        W,
    }
    let handles: [(Handle, Pos2, egui::CursorIcon); 8] = [
        (Handle::Nw, img_rect.left_top(), egui::CursorIcon::ResizeNwSe),
        (Handle::N, Pos2::new(img_rect.center().x, img_rect.min.y), egui::CursorIcon::ResizeVertical),
        (Handle::Ne, img_rect.right_top(), egui::CursorIcon::ResizeNeSw),
        (Handle::E, Pos2::new(img_rect.max.x, img_rect.center().y), egui::CursorIcon::ResizeHorizontal),
        (Handle::Se, img_rect.right_bottom(), egui::CursorIcon::ResizeNwSe),
        (Handle::S, Pos2::new(img_rect.center().x, img_rect.max.y), egui::CursorIcon::ResizeVertical),
        (Handle::Sw, img_rect.left_bottom(), egui::CursorIcon::ResizeNeSw),
        (Handle::W, Pos2::new(img_rect.min.x, img_rect.center().y), egui::CursorIcon::ResizeHorizontal),
    ];

    let painter = ui.painter();
    painter.rect_stroke(
        img_rect,
        CornerRadius::ZERO,
        Stroke::new(1.6_f32, pal.word_blue_bright),
        egui::StrokeKind::Outside,
    );

    let mut changed = false;
    let mut drag_started = false;
    let mut resizing_now = false;
    let shift_toggle = ctx.input(|i| i.modifiers.shift);
    let keep_aspect = im.lock_aspect ^ shift_toggle;
    let aspect = (im.width_pt / im.height_pt.max(1.0)).clamp(0.1, 10.0);

    for (hi, (h, pos, cursor)) in handles.into_iter().enumerate() {
        let hit_r = Rect::from_center_size(pos, Vec2::splat(13.0));
        let vis_r = Rect::from_center_size(pos, Vec2::splat(8.0));
        let h_resp = ui.interact(
            hit_r,
            egui::Id::new(("anvilwrite_img_handle", im.id, hi)),
            Sense::drag(),
        );
        if h_resp.hovered() || h_resp.dragged() {
            ctx.set_cursor_icon(cursor);
        }
        painter.rect_filled(
            vis_r,
            CornerRadius::same(2),
            if h_resp.hovered() || h_resp.dragged() {
                pal.word_blue_bright
            } else {
                Color32::WHITE
            },
        );
        painter.rect_stroke(
            vis_r,
            CornerRadius::same(2),
            Stroke::new(1.4_f32, pal.word_blue_bright),
            egui::StrokeKind::Inside,
        );

        if h_resp.drag_started() {
            drag_started = true;
        }
        if h_resp.dragged() {
            resizing_now = true;
            let d = h_resp.drag_delta() / px_per_pt.max(0.25);
            if d.x.abs() > 0.01 || d.y.abs() > 0.01 {
                let old_w = im.width_pt;
                let old_h = im.height_pt;
                match h {
                    Handle::E => {
                        im.width_pt = (im.width_pt + d.x).clamp(36.0, max_w_pt);
                    }
                    Handle::W => {
                        let nw = (im.width_pt - d.x).clamp(36.0, max_w_pt);
                        if allow_pos_shift {
                            im.pos_x_pt = (im.pos_x_pt + (old_w - nw)).max(0.0);
                        }
                        im.width_pt = nw;
                    }
                    Handle::S => {
                        im.height_pt = (im.height_pt + d.y).clamp(24.0, 720.0);
                    }
                    Handle::N => {
                        let nh = (im.height_pt - d.y).clamp(24.0, 720.0);
                        if allow_pos_shift {
                            im.pos_y_pt = (im.pos_y_pt + (old_h - nh)).max(0.0);
                        }
                        im.height_pt = nh;
                    }
                    Handle::Se => {
                        let nw = (im.width_pt + d.x).clamp(36.0, max_w_pt);
                        let nh = if keep_aspect {
                            (nw / aspect).clamp(24.0, 720.0)
                        } else {
                            (im.height_pt + d.y).clamp(24.0, 720.0)
                        };
                        im.width_pt = nw;
                        im.height_pt = nh;
                    }
                    Handle::Sw => {
                        let nw = (im.width_pt - d.x).clamp(36.0, max_w_pt);
                        let nh = if keep_aspect {
                            (nw / aspect).clamp(24.0, 720.0)
                        } else {
                            (im.height_pt + d.y).clamp(24.0, 720.0)
                        };
                        if allow_pos_shift {
                            im.pos_x_pt = (im.pos_x_pt + (old_w - nw)).max(0.0);
                        }
                        im.width_pt = nw;
                        im.height_pt = nh;
                    }
                    Handle::Ne => {
                        let nw = (im.width_pt + d.x).clamp(36.0, max_w_pt);
                        let nh = if keep_aspect {
                            (nw / aspect).clamp(24.0, 720.0)
                        } else {
                            (im.height_pt - d.y).clamp(24.0, 720.0)
                        };
                        if allow_pos_shift {
                            im.pos_y_pt = (im.pos_y_pt + (old_h - nh)).max(0.0);
                        }
                        im.width_pt = nw;
                        im.height_pt = nh;
                    }
                    Handle::Nw => {
                        let nw = (im.width_pt - d.x).clamp(36.0, max_w_pt);
                        let nh = if keep_aspect {
                            (nw / aspect).clamp(24.0, 720.0)
                        } else {
                            (im.height_pt - d.y).clamp(24.0, 720.0)
                        };
                        if allow_pos_shift {
                            im.pos_x_pt = (im.pos_x_pt + (old_w - nw)).max(0.0);
                            im.pos_y_pt = (im.pos_y_pt + (old_h - nh)).max(0.0);
                        }
                        im.width_pt = nw;
                        im.height_pt = nh;
                    }
                }
                changed = true;
            }
        }
    }

    if resizing_now {
        let badge_txt = format!("{:.0} × {:.0} pt", im.width_pt, im.height_pt);
        let bg_r = Rect::from_center_size(
            Pos2::new(img_rect.center().x, img_rect.max.y + 15.0),
            Vec2::new(92.0, 18.0),
        );
        painter.rect_filled(bg_r, CornerRadius::same(4), Color32::from_rgba_unmultiplied(15, 23, 42, 225));
        painter.text(
            bg_r.center(),
            egui::Align2::CENTER_CENTER,
            badge_txt,
            bold_font(10.0),
            Color32::WHITE,
        );
    }

    (changed, drag_started)
}

/// Satır içi gömülü görsel (`w:drawing` inline) — 8 tutamaçlı serbest boyutlandırma + sürükleyerek serbest moda geçiş!
#[allow(clippy::too_many_arguments)]
fn draw_image_block(
    app: &mut AnvilWriteApp,
    ui: &mut Ui,
    ctx: &egui::Context,
    pal: &WordPalette,
    idx: usize,
    content_w: f32,
    paper_text: Color32,
    is_active: bool,
    page_origin_est: Pos2,
) -> Option<BlockAction> {
    let mut act = None;
    let Some(mut im) = app.doc.blocks[idx].as_image().cloned() else {
        return None;
    };
    let mut dirty = false;
    let mut need_snapshot = false;

    ensure_image_texture(app, ctx, &im);

    let px_per_pt = PX_PER_PT * app.zoom;
    let max_w_pt = (content_w / px_per_pt).clamp(120.0, 540.0);

    ui.add_space(6.0);
    if is_active && !app.doc.read_only {
        draw_inline_block_toolbar(ui, pal, |ui| {
            ui.label(
                egui::RichText::new("Görsel:")
                    .font(bold_font(10.5))
                    .color(pal.word_blue_bright),
            );
            if ui
                .small_button("Serbest Taşı (Metnin Önünde)")
                .on_hover_text("Görseli A4 sayfasının herhangi bir yerine fareyle serbestçe taşıyın")
                .clicked()
            {
                im.position_mode = ImagePositionMode::FreeFloating;
                im.pos_x_pt = 90.0;
                im.pos_y_pt = 130.0;
                dirty = true;
                need_snapshot = true;
            }
            if ui.checkbox(&mut im.lock_aspect, "Oran").changed() {
                dirty = true;
                need_snapshot = true;
            }
            ui.label(egui::RichText::new("G:").font(regular_font(10.0)).color(pal.text_primary));
            let old_w = im.width_pt;
            if ui
                .add(
                    egui::DragValue::new(&mut im.width_pt)
                        .range(36.0..=max_w_pt)
                        .speed(2.0)
                        .fixed_decimals(0)
                        .suffix("pt"),
                )
                .changed()
            {
                if im.lock_aspect && old_w > 1.0 {
                    im.height_pt = (im.height_pt * (im.width_pt / old_w)).clamp(24.0, 680.0);
                }
                dirty = true;
                need_snapshot = true;
            }
            ui.label(egui::RichText::new("Y:").font(regular_font(10.0)).color(pal.text_primary));
            let old_h = im.height_pt;
            if ui
                .add(
                    egui::DragValue::new(&mut im.height_pt)
                        .range(24.0..=680.0)
                        .speed(2.0)
                        .fixed_decimals(0)
                        .suffix("pt"),
                )
                .changed()
            {
                if im.lock_aspect && old_h > 1.0 {
                    im.width_pt = (im.width_pt * (im.height_pt / old_h)).clamp(36.0, max_w_pt);
                }
                dirty = true;
                need_snapshot = true;
            }
            for (lbl, al) in [
                ("Sol", Alignment::Left),
                ("Orta", Alignment::Center),
                ("Sağ", Alignment::Right),
            ] {
                let sel = im.alignment == al;
                let txt = egui::RichText::new(lbl).color(if sel {
                    Color32::WHITE
                } else {
                    pal.text_primary
                });
                if ui.selectable_label(sel, txt).clicked() {
                    im.alignment = al;
                    dirty = true;
                    need_snapshot = true;
                }
            }
            let fmt_btn = dropdown_chip_btn(
                ui,
                pal,
                "Biçim (Sağ Tık)",
                "Çerçeve, ayna, döndürme ve gölge menüsünü aç",
            );
            if fmt_btn.clicked() {
                if app.context_menu_pos.is_some() && app.context_menu_block == idx {
                    app.context_menu_pos = None;
                } else {
                    app.context_menu_block = idx;
                    app.context_menu_pos = Some(fmt_btn.rect.left_bottom() + Vec2::new(0.0, 4.0));
                    app.context_menu_just_opened = true;
                }
            }
            if idx > 0 && ui.small_button("↑").on_hover_text("Bloğu yukarı taşı").clicked() {
                act = Some(BlockAction::MoveBlockUp(idx));
            }
            if idx + 1 < app.doc.blocks.len()
                && ui.small_button("↓").on_hover_text("Bloğu aşağı taşı").clicked()
            {
                act = Some(BlockAction::MoveBlockDown(idx));
            }
            if ui.small_button("Sil").clicked() {
                act = Some(BlockAction::RemoveBlock(idx));
            }
        });
        ui.add_space(4.0);
    }

    let raw_w = (im.width_pt * px_per_pt).max(24.0);
    let raw_h = (im.height_pt * px_per_pt).max(24.0);
    let clamp_scale = if raw_w > content_w {
        content_w / raw_w
    } else {
        1.0
    };
    let draw_w = (raw_w * clamp_scale).max(24.0);
    let draw_h = (raw_h * clamp_scale).max(24.0);
    let pad_left = match im.alignment {
        Alignment::Left | Alignment::Justify => 0.0,
        Alignment::Center => ((content_w - draw_w) * 0.5).max(0.0),
        Alignment::Right => (content_w - draw_w).max(0.0),
    };

    ui.horizontal(|ui| {
        if pad_left > 0.5 {
            ui.add_space(pad_left);
        }
        let (img_rect, resp) =
            ui.allocate_exact_size(Vec2::new(draw_w, draw_h), Sense::click_and_drag());
        let tex_id = app.image_textures.get(&image_tex_key(&im)).map(|t| t.id());
        paint_image_with_effects(ui.painter(), img_rect, tex_id, &im, app.zoom, pal);
        if resp.hovered() && !resp.dragged() {
            ctx.set_cursor_icon(egui::CursorIcon::Grab);
        }
        if resp.clicked() || resp.drag_started() {
            app.active_block = idx;
            app.editing_header = false;
            app.editing_footer = false;
            if let Some(fid) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(fid));
            }
        }
        if resp.secondary_clicked() {
            app.active_block = idx;
            app.editing_header = false;
            app.editing_footer = false;
            app.context_menu_block = idx;
            app.context_menu_pos = resp.interact_pointer_pos();
        }
        // Del / Backspace tuşu ile seçili görseli anında sil (metin kutusu odaklı değilken!)
        if is_active
            && !app.doc.read_only
            && !ctx.wants_keyboard_input()
            && ctx.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace))
        {
            act = Some(BlockAction::RemoveBlock(idx));
        }
        // Görselin ortasından tutup sürükleyince anında "Serbest Taşı (Metnin Önünde)" moduna geç!
        if resp.dragged() && !app.doc.read_only {
            let d = resp.drag_delta();
            if d.length() > 1.5 {
                let rel = (resp.rect.min - page_origin_est) / px_per_pt.max(0.25);
                im.position_mode = anvilwrite_core::ImagePositionMode::FreeFloating;
                im.pos_x_pt = (rel.x + d.x / px_per_pt.max(0.25)).clamp(8.0, 520.0);
                im.pos_y_pt = (rel.y + d.y / px_per_pt.max(0.25)).clamp(12.0, 720.0);
                dirty = true;
                need_snapshot = true;
                app.status_message =
                    "Görsel serbest taşıma moduna alındı — sayfada istediğiniz yere sürükleyin."
                        .to_string();
            }
        }
        if is_active && !app.doc.read_only {
            let (h_changed, h_started) = interact_image_8_handles(
                ui,
                ctx,
                pal,
                resp.rect,
                &mut im,
                px_per_pt,
                max_w_pt,
                false,
            );
            if h_started {
                need_snapshot = true;
            }
            if h_changed {
                dirty = true;
            }
        }
    });

    if is_active || !im.caption.trim().is_empty() {
        ui.vertical_centered(|ui| {
            let resp = ui.add(
                egui::TextEdit::singleline(&mut im.caption)
                    .id(egui::Id::new(("anvilwrite_img_cap", im.id)))
                    .frame(false)
                    .interactive(!app.doc.read_only)
                    .desired_width(draw_w.max(180.0))
                    .horizontal_align(egui::Align::Center)
                    .font(regular_font(10.0 * app.zoom))
                    .text_color(paper_text)
                    .hint_text("Görsel altyazısı (isteğe bağlı)..."),
            );
            if resp.changed() {
                dirty = true;
                need_snapshot = true;
            }
        });
    }
    ui.add_space(8.0);

    if !app.doc.read_only {
        if need_snapshot {
            app.snapshot_before_edit();
        }
        if dirty {
            app.doc.blocks[idx] = Block::Image(im);
            app.is_dirty = true;
            app.stats_dirty = true;
        }
    }
    act
}

/// A4 sayfası üzerinde serbest konumlandırılmış (Metnin Önünde) görselleri çizer:
/// fareyle serbest X/Y taşıma, 8 köşe/kenar boyutlandırma tutamacı ve yüzen araç çubuğu!
#[allow(clippy::too_many_arguments)]
fn draw_floating_images_on_page(
    app: &mut AnvilWriteApp,
    ui: &mut Ui,
    ctx: &egui::Context,
    pal: &WordPalette,
    page_rect: Rect,
    _paper_text: Color32,
    block_indices: &[usize],
    deferred_action: &mut BlockAction,
) {
    let px_per_pt = PX_PER_PT * app.zoom;
    let page_w_pt = (page_rect.width() / px_per_pt).max(160.0);
    let page_h_pt = (page_rect.height() / px_per_pt).max(200.0);

    for &idx in block_indices {
        let Some(mut im) = app.doc.blocks.get(idx).and_then(|b| b.as_image()).cloned() else {
            continue;
        };
        if im.position_mode != anvilwrite_core::ImagePositionMode::FreeFloating {
            continue;
        }
        ensure_image_texture(app, ctx, &im);

        let is_active = app.active_block == idx && !app.editing_header && !app.editing_footer;
        let mut dirty = false;
        let mut need_snapshot = false;

        let draw_w = (im.width_pt * px_per_pt).clamp(24.0, page_rect.width() - 8.0);
        let draw_h = (im.height_pt * px_per_pt).clamp(20.0, page_rect.height() - 8.0);
        let x = (page_rect.min.x + im.pos_x_pt * px_per_pt)
            .clamp(page_rect.min.x + 2.0, (page_rect.max.x - draw_w - 2.0).max(page_rect.min.x + 2.0));
        let y = (page_rect.min.y + im.pos_y_pt * px_per_pt)
            .clamp(page_rect.min.y + 2.0, (page_rect.max.y - draw_h - 2.0).max(page_rect.min.y + 2.0));
        let img_rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(draw_w, draw_h));

        // 1. Görseli çerçeve / gölge / Polaroid / saydamlık efektleriyle çiz
        let tex_id = app.image_textures.get(&image_tex_key(&im)).map(|t| t.id());
        paint_image_with_effects(ui.painter(), img_rect, tex_id, &im, app.zoom, pal);

        // 2. Gövdeden tutarak serbest X/Y taşıma + sağ tıkla MS Word Resim Biçimlendirme Menüsü!
        let body_resp = ui.interact(
            img_rect,
            egui::Id::new(("anvilwrite_float_img_body", im.id)),
            Sense::click_and_drag(),
        );
        if body_resp.dragged() {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if body_resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::Grab);
        }
        if body_resp.clicked() || body_resp.drag_started() {
            app.active_block = idx;
            app.editing_header = false;
            app.editing_footer = false;
            if let Some(fid) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(fid));
            }
        }
        if body_resp.secondary_clicked() {
            app.active_block = idx;
            app.editing_header = false;
            app.editing_footer = false;
            app.context_menu_block = idx;
            app.context_menu_pos = body_resp.interact_pointer_pos();
        }
        // Del / Backspace tuşu ile seçili serbest görseli anında sil!
        if is_active
            && !app.doc.read_only
            && !ctx.wants_keyboard_input()
            && ctx.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace))
        {
            *deferred_action = BlockAction::RemoveBlock(idx);
        }
        if body_resp.drag_started() && !app.doc.read_only {
            need_snapshot = true;
        }
        if body_resp.dragged() && !app.doc.read_only {
            let d = body_resp.drag_delta() / px_per_pt.max(0.25);
            if d.x.abs() > 0.01 || d.y.abs() > 0.01 {
                im.pos_x_pt = (im.pos_x_pt + d.x).clamp(0.0, (page_w_pt - im.width_pt).max(0.0));
                im.pos_y_pt = (im.pos_y_pt + d.y).clamp(0.0, (page_h_pt - im.height_pt).max(0.0));
                dirty = true;
            }
            // Canlı konum etiketi
            let coord_r = Rect::from_center_size(
                Pos2::new(img_rect.center().x, img_rect.min.y - 12.0),
                Vec2::new(112.0, 18.0),
            );
            ui.painter().rect_filled(
                coord_r,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(15, 23, 42, 225),
            );
            ui.painter().text(
                coord_r.center(),
                egui::Align2::CENTER_CENTER,
                format!("X:{:.0} Y:{:.0} pt", im.pos_x_pt, im.pos_y_pt),
                bold_font(9.8),
                Color32::WHITE,
            );
        }

        // 3. Aktifse 8 boyutlandırma tutamacı + yüzen araç çubuğu (Salt Okunur modda gizlenir, viewport'a kısıtlanır)!
        let scroll_vp = ctx
            .data(|d| d.get_temp::<Rect>(egui::Id::new("anvilwrite_scroll_vp")))
            .unwrap_or_else(|| ctx.screen_rect());
        if is_active && !app.doc.read_only && img_rect.intersects(scroll_vp) {
            let (h_changed, h_started) = interact_image_8_handles(
                ui,
                ctx,
                pal,
                img_rect,
                &mut im,
                px_per_pt,
                page_w_pt - 8.0,
                true,
            );
            if h_started {
                need_snapshot = true;
            }
            if h_changed {
                dirty = true;
            }

            let tb_y = if img_rect.min.y > scroll_vp.min.y + 42.0 {
                img_rect.min.y - 36.0
            } else {
                (img_rect.max.y + 10.0).min(scroll_vp.max.y - 38.0)
            };
            let tb_pos = Pos2::new(img_rect.min.x.max(scroll_vp.min.x + 6.0), tb_y);
            egui::Area::new(egui::Id::new(("anvilwrite_float_img_tb", im.id)))
                .order(egui::Order::Middle)
                .fixed_pos(tb_pos)
                .constrain_to(scroll_vp.shrink(4.0))
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(pal.ribbon_card_bg)
                        .stroke(Stroke::new(1.0_f32, pal.word_blue_bright))
                        .corner_radius(CornerRadius::same(6))
                        .shadow(egui::Shadow {
                            offset: [0, 3],
                            blur: 10,
                            spread: 0,
                            color: Color32::from_black_alpha(65),
                        })
                        .inner_margin(egui::Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            ui.visuals_mut().override_text_color = Some(pal.text_primary);
                            ui.visuals_mut().selection.bg_fill = pal.word_blue;
                            ui.visuals_mut().selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                if ui
                                    .small_button("Satır İçine Al")
                                    .on_hover_text("Görseli tekrar normal metin akışına döndür")
                                    .clicked()
                                {
                                    im.position_mode = ImagePositionMode::Inline;
                                    dirty = true;
                                    need_snapshot = true;
                                }
                                if ui.checkbox(&mut im.lock_aspect, "Oran").changed() {
                                    dirty = true;
                                    need_snapshot = true;
                                }
                                let old_w = im.width_pt;
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut im.width_pt)
                                            .range(36.0..=(page_w_pt - 8.0))
                                            .speed(2.0)
                                            .fixed_decimals(0)
                                            .prefix("G:")
                                            .suffix("pt"),
                                    )
                                    .changed()
                                {
                                    if im.lock_aspect && old_w > 1.0 {
                                        im.height_pt =
                                            (im.height_pt * (im.width_pt / old_w)).clamp(24.0, 720.0);
                                    }
                                    dirty = true;
                                    need_snapshot = true;
                                }
                                let old_h = im.height_pt;
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut im.height_pt)
                                            .range(24.0..=720.0)
                                            .speed(2.0)
                                            .fixed_decimals(0)
                                            .prefix("Y:")
                                            .suffix("pt"),
                                    )
                                    .changed()
                                {
                                    if im.lock_aspect && old_h > 1.0 {
                                        im.width_pt = (im.width_pt * (im.height_pt / old_h))
                                            .clamp(36.0, page_w_pt - 8.0);
                                    }
                                    dirty = true;
                                    need_snapshot = true;
                                }
                                let fmt_btn = dropdown_chip_btn(
                                    ui,
                                    pal,
                                    "Biçim",
                                    "Çerçeve, ayna, döndürme ve gölge menüsünü aç",
                                );
                                if fmt_btn.clicked() {
                                    if app.context_menu_pos.is_some() && app.context_menu_block == idx {
                                        app.context_menu_pos = None;
                                    } else {
                                        app.context_menu_block = idx;
                                        app.context_menu_pos =
                                            Some(fmt_btn.rect.left_bottom() + Vec2::new(0.0, 4.0));
                                        app.context_menu_just_opened = true;
                                    }
                                }
                                if ui.small_button("Sil").clicked() {
                                    *deferred_action = BlockAction::RemoveBlock(idx);
                                }
                            });
                        });
                });
        }

        if !app.doc.read_only {
            if need_snapshot {
                app.snapshot_before_edit();
            }
            if dirty {
                app.doc.blocks[idx] = Block::Image(im);
                app.is_dirty = true;
                app.stats_dirty = true;
            }
        }
    }
}

/// Metin Kutusu / Bilgi Kutusu (Callout / Text Box) etkileşimli düzenleyici.
fn draw_callout_block(
    app: &mut AnvilWriteApp,
    ui: &mut Ui,
    pal: &WordPalette,
    idx: usize,
    content_w: f32,
    _paper_text: Color32,
    is_active: bool,
) -> Option<BlockAction> {
    let mut act = None;
    let Some(mut cb) = app.doc.blocks[idx].as_callout().cloned() else {
        return None;
    };
    let mut dirty = false;

    ui.add_space(6.0);
    if is_active && !app.doc.read_only {
        draw_inline_block_toolbar(ui, pal, |ui| {
            ui.label(
                egui::RichText::new("Metin Kutusu:")
                    .font(bold_font(10.5))
                    .color(pal.word_blue_bright),
            );
            for &k in CalloutKind::ALL {
                let sel = cb.kind == k;
                let txt = egui::RichText::new(k.label_tr()).color(if sel {
                    Color32::WHITE
                } else {
                    pal.text_primary
                });
                if ui.selectable_label(sel, txt).clicked() {
                    cb.kind = k;
                    dirty = true;
                }
            }
            if ui.small_button("Sil").clicked() {
                act = Some(BlockAction::RemoveBlock(idx));
            }
        });
        ui.add_space(4.0);
    }

    let acc = rgb_to_c32(cb.kind.accent_color());
    let bg = rgb_to_c32(cb.kind.bg_color());
    let frame_resp = egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(
            if is_active { 1.6_f32 } else { 1.0_f32 },
            acc,
        ))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin {
            left: 14,
            right: 10,
            top: 8,
            bottom: 8,
        })
        .show(ui, |ui| {
            ui.set_width((content_w - 26.0).max(160.0));
            let t_resp = ui.add(
                egui::TextEdit::singleline(&mut cb.title)
                    .id(egui::Id::new(("anvilwrite_cb_title", cb.id)))
                    .frame(false)
                    .interactive(!app.doc.read_only)
                    .desired_width((content_w - 30.0).max(150.0))
                    .font(bold_font(11.5 * app.zoom))
                    .text_color(acc)
                    .hint_text(cb.kind.label_tr()),
            );
            let b_resp = ui.add(
                egui::TextEdit::multiline(&mut cb.body)
                    .id(egui::Id::new(("anvilwrite_cb_body", cb.id)))
                    .frame(false)
                    .interactive(!app.doc.read_only)
                    .desired_width((content_w - 30.0).max(150.0))
                    .desired_rows(2)
                    .font(regular_font(11.0 * app.zoom))
                    .text_color(Color32::from_rgb(24, 28, 36))
                    .hint_text("Bilgi / metin kutusu içeriğini yazın..."),
            );
            if t_resp.gained_focus() || t_resp.clicked() || b_resp.gained_focus() || b_resp.clicked() {
                app.active_block = idx;
                app.editing_header = false;
                app.editing_footer = false;
            }
            if t_resp.changed() || b_resp.changed() {
                dirty = true;
            }
        });

    let r = frame_resp.response.rect;
    ui.painter().rect_filled(
        Rect::from_min_max(r.min, Pos2::new(r.min.x + 4.5, r.max.y)),
        CornerRadius { nw: 6, sw: 6, ne: 0, se: 0 },
        acc,
    );
    ui.add_space(6.0);

    if dirty && !app.doc.read_only {
        app.snapshot_before_edit();
        app.doc.blocks[idx] = Block::Callout(cb);
    }
    act
}

/// Vektörel Şekil ve Diyagram bloğu (`Block::Shape` — A4 tuval üzerinde etkileşimli vektör çizim + düzenleme araç çubuğu).
fn draw_shape_block(
    app: &mut AnvilWriteApp,
    ui: &mut Ui,
    ctx: &egui::Context,
    pal: &WordPalette,
    idx: usize,
    content_w: f32,
    is_active: bool,
) -> Option<BlockAction> {
    let mut act = None;
    let Some(mut sh) = app.doc.blocks[idx].as_shape().cloned() else {
        return None;
    };
    let mut dirty = false;

    ui.add_space(6.0);
    if is_active && !app.doc.read_only {
        draw_inline_block_toolbar(ui, pal, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("Şekil:")
                            .font(bold_font(10.2))
                            .color(pal.word_blue_bright),
                    );
                    for &k in ShapeKind::ALL {
                        let sel = sh.kind == k;
                        let r = ui.selectable_label(
                            sel,
                            egui::RichText::new(k.label_tr())
                                .font(if sel { bold_font(10.0) } else { regular_font(10.0) })
                                .color(if sel { Color32::WHITE } else { pal.text_primary }),
                        );
                        if r.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if r.clicked() {
                            sh.kind = k;
                            let (_, def_h) = k.default_dimensions_pt();
                            sh.height_pt = def_h;
                            dirty = true;
                        }
                    }
                    ui.separator();
                    for &col in &[
                        ColorRgb::WORD_BLUE,
                        ColorRgb::new(16, 124, 65),
                        ColorRgb::new(180, 83, 9),
                        ColorRgb::new(67, 56, 202),
                        ColorRgb::new(15, 118, 110),
                        ColorRgb::new(185, 28, 28),
                    ] {
                        let sel = sh.accent == col;
                        let (sr, sresp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                        if sresp.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        ui.painter().rect_filled(sr, CornerRadius::same(3), rgb_to_c32(col));
                        if sel {
                            ui.painter().rect_stroke(
                                sr,
                                CornerRadius::same(3),
                                Stroke::new(1.8_f32, pal.text_primary),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if sresp.clicked() {
                            sh.accent = col;
                            dirty = true;
                        }
                    }
                    let del_r = ui.small_button("Sil");
                    if del_r.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if del_r.clicked() {
                        act = Some(BlockAction::RemoveBlock(idx));
                    }
                });

                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("Başlık:").font(regular_font(10.0)).color(pal.text_muted));
                    let r_t = ui.add(
                        egui::TextEdit::singleline(&mut sh.title)
                            .id(egui::Id::new(("anvilwrite_shape_title", sh.id)))
                            .desired_width(150.0)
                            .font(regular_font(10.5)),
                    );
                    let sub_lbl = if sh.kind == ShapeKind::ProcessSteps3 {
                        "Adımlar (|):"
                    } else {
                        "Alt Metin:"
                    };
                    ui.label(egui::RichText::new(sub_lbl).font(regular_font(10.0)).color(pal.text_muted));
                    let r_s = ui.add(
                        egui::TextEdit::singleline(&mut sh.subtitle)
                            .id(egui::Id::new(("anvilwrite_shape_sub", sh.id)))
                            .desired_width(210.0)
                            .font(regular_font(10.5)),
                    );
                    if r_t.changed() || r_s.changed() {
                        dirty = true;
                    }
                });
            });
        });
        ui.add_space(4.0);
    }

    let min_w = content_w.min(180.0);
    let box_w = (sh.width_pt * PX_PER_PT * app.zoom).clamp(min_w, content_w);
    let box_h = (sh.height_pt * PX_PER_PT * app.zoom).clamp(64.0, 260.0);
    let (outer_rect, resp) = ui.allocate_exact_size(Vec2::new(content_w, box_h), Sense::click());
    let shape_rect = Rect::from_center_size(outer_rect.center(), Vec2::new(box_w, box_h));

    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        app.active_block = idx;
        app.editing_header = false;
        app.editing_footer = false;
        app.context_menu_pos = None;
    }
    if resp.secondary_clicked() {
        app.active_block = idx;
        app.context_menu_pos = resp.interact_pointer_pos();
        app.context_menu_block = idx;
    }
    if is_active
        && !app.doc.read_only
        && !ctx.wants_keyboard_input()
        && ctx.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace))
    {
        act = Some(BlockAction::RemoveBlock(idx));
    }

    let acc = rgb_to_c32(sh.accent);
    let tint = Color32::from_rgb(
        (232u16 + (sh.accent.r as u16 * 23 / 255)).min(255) as u8,
        (232u16 + (sh.accent.g as u16 * 23 / 255)).min(255) as u8,
        (232u16 + (sh.accent.b as u16 * 23 / 255)).min(255) as u8,
    );
    let dark_ink = Color32::from_rgb(30, 41, 59);
    let stroke_w = if is_active { 2.0_f32 } else { 1.4_f32 };
    let painter = ui.painter();
    let title_str = if sh.title.trim().is_empty() {
        sh.kind.label_tr()
    } else {
        sh.title.trim()
    };
    let sub_str = sh.subtitle.trim();

    match sh.kind {
        ShapeKind::ProcessBox => {
            painter.rect_filled(shape_rect, CornerRadius::same(8), tint);
            painter.rect_stroke(
                shape_rect,
                CornerRadius::same(8),
                Stroke::new(stroke_w, acc),
                egui::StrokeKind::Inside,
            );
            painter.rect_filled(
                Rect::from_min_max(
                    shape_rect.min,
                    Pos2::new(shape_rect.min.x + 6.0, shape_rect.max.y),
                ),
                CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 },
                acc,
            );
            painter.text(
                Pos2::new(shape_rect.center().x + 3.0, shape_rect.min.y + box_h * 0.36),
                egui::Align2::CENTER_CENTER,
                title_str,
                bold_font((12.5 * app.zoom).clamp(10.0, 22.0)),
                acc,
            );
            if !sub_str.is_empty() {
                painter.text(
                    Pos2::new(shape_rect.center().x + 3.0, shape_rect.min.y + box_h * 0.68),
                    egui::Align2::CENTER_CENTER,
                    sub_str,
                    regular_font((10.5 * app.zoom).clamp(8.5, 18.0)),
                    dark_ink,
                );
            }
        }
        ShapeKind::DecisionDiamond => {
            let c = shape_rect.center();
            let rx = shape_rect.width() * 0.48;
            let ry = shape_rect.height() * 0.48;
            let pts = vec![
                Pos2::new(c.x, c.y - ry),
                Pos2::new(c.x + rx, c.y),
                Pos2::new(c.x, c.y + ry),
                Pos2::new(c.x - rx, c.y),
            ];
            painter.add(egui::Shape::convex_polygon(
                pts,
                tint,
                Stroke::new(stroke_w, acc),
            ));
            let shape_text_p =
                painter.with_clip_rect(shape_rect.shrink(6.0).intersect(painter.clip_rect()));
            shape_text_p.text(
                Pos2::new(c.x, c.y - 8.0 * app.zoom),
                egui::Align2::CENTER_CENTER,
                title_str,
                bold_font((11.8 * app.zoom).clamp(9.5, 20.0)),
                acc,
            );
            if !sub_str.is_empty() {
                shape_text_p.text(
                    Pos2::new(c.x, c.y + 11.0 * app.zoom),
                    egui::Align2::CENTER_CENTER,
                    sub_str,
                    regular_font((9.5 * app.zoom).clamp(8.0, 16.0)),
                    dark_ink,
                );
            }
        }
        ShapeKind::FlowArrow => {
            let max_head = (shape_rect.width() * 0.45).min(60.0).max(8.0);
            let min_head = max_head.min(28.0);
            let head_w = (shape_rect.width() * 0.16).clamp(min_head, max_head);
            let sx = shape_rect.min.x;
            let ex = shape_rect.max.x;
            let shaft_x = ex - head_w;
            let iy = shape_rect.height() * 0.16;
            // Shaft + arrowhead çizimi (iki konveks parça ile pürüzsüz dolgu!)
            let shaft_rect = Rect::from_min_max(
                Pos2::new(sx, shape_rect.min.y + iy),
                Pos2::new(shaft_x + 1.0, shape_rect.max.y - iy),
            );
            painter.rect_filled(shaft_rect, CornerRadius { nw: 6, sw: 6, ne: 0, se: 0 }, tint);
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(shaft_x, shape_rect.min.y),
                    Pos2::new(ex, shape_rect.center().y),
                    Pos2::new(shaft_x, shape_rect.max.y),
                ],
                tint,
                Stroke::NONE,
            ));
            painter.add(egui::Shape::closed_line(
                vec![
                    Pos2::new(sx, shape_rect.min.y + iy),
                    Pos2::new(shaft_x, shape_rect.min.y + iy),
                    Pos2::new(shaft_x, shape_rect.min.y),
                    Pos2::new(ex, shape_rect.center().y),
                    Pos2::new(shaft_x, shape_rect.max.y),
                    Pos2::new(shaft_x, shape_rect.max.y - iy),
                    Pos2::new(sx, shape_rect.max.y - iy),
                ],
                Stroke::new(stroke_w, acc),
            ));
            let arrow_text_p =
                painter.with_clip_rect(shape_rect.shrink(6.0).intersect(painter.clip_rect()));
            arrow_text_p.text(
                Pos2::new(sx + 16.0, shape_rect.center().y - 9.0 * app.zoom),
                egui::Align2::LEFT_CENTER,
                title_str,
                bold_font((12.0 * app.zoom).clamp(9.5, 20.0)),
                acc,
            );
            if !sub_str.is_empty() {
                arrow_text_p.text(
                    Pos2::new(sx + 16.0, shape_rect.center().y + 9.0 * app.zoom),
                    egui::Align2::LEFT_CENTER,
                    sub_str,
                    regular_font((10.0 * app.zoom).clamp(8.5, 17.0)),
                    dark_ink,
                );
            }
        }
        ShapeKind::InfoBanner => {
            painter.rect_filled(shape_rect, CornerRadius::same(8), tint);
            let badge_w = 34.0 * app.zoom;
            let badge_rect = Rect::from_min_max(
                shape_rect.min,
                Pos2::new(shape_rect.min.x + badge_w, shape_rect.max.y),
            );
            painter.rect_filled(badge_rect, CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 }, acc);
            painter.rect_stroke(
                shape_rect,
                CornerRadius::same(8),
                Stroke::new(stroke_w, acc),
                egui::StrokeKind::Inside,
            );
            painter.text(
                badge_rect.center(),
                egui::Align2::CENTER_CENTER,
                "i",
                bold_font((15.0 * app.zoom).clamp(11.0, 24.0)),
                Color32::WHITE,
            );
            painter.text(
                Pos2::new(badge_rect.max.x + 12.0, shape_rect.min.y + box_h * 0.35),
                egui::Align2::LEFT_CENTER,
                title_str,
                bold_font((12.0 * app.zoom).clamp(9.5, 20.0)),
                acc,
            );
            if !sub_str.is_empty() {
                painter.text(
                    Pos2::new(badge_rect.max.x + 12.0, shape_rect.min.y + box_h * 0.68),
                    egui::Align2::LEFT_CENTER,
                    sub_str,
                    regular_font((10.2 * app.zoom).clamp(8.5, 17.0)),
                    dark_ink,
                );
            }
        }
        ShapeKind::ProcessSteps3 => {
            let steps = sh.process_steps();
            let header_h = 20.0 * app.zoom;
            painter.text(
                Pos2::new(shape_rect.center().x, shape_rect.min.y + header_h * 0.5),
                egui::Align2::CENTER_CENTER,
                title_str,
                bold_font((11.5 * app.zoom).clamp(9.5, 19.0)),
                acc,
            );
            let gap = 22.0 * app.zoom;
            let card_w = ((shape_rect.width() - gap * 2.0) / 3.0).max(52.0);
            let card_top = shape_rect.min.y + header_h + 4.0;
            let card_h = (shape_rect.max.y - card_top).max(36.0);
            for (si, step_txt) in steps.iter().enumerate() {
                let cx = shape_rect.min.x + si as f32 * (card_w + gap);
                let cr = Rect::from_min_size(Pos2::new(cx, card_top), Vec2::new(card_w, card_h));
                painter.rect_filled(cr, CornerRadius::same(6), tint);
                painter.rect_filled(
                    Rect::from_min_size(cr.min, Vec2::new(card_w, 5.0)),
                    CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 },
                    acc,
                );
                painter.rect_stroke(
                    cr,
                    CornerRadius::same(6),
                    Stroke::new(stroke_w * 0.85, acc),
                    egui::StrokeKind::Inside,
                );
                painter.with_clip_rect(cr.shrink(4.0).intersect(painter.clip_rect())).text(
                    Pos2::new(cr.center().x, cr.center().y + 2.0),
                    egui::Align2::CENTER_CENTER,
                    step_txt,
                    bold_font((10.2 * app.zoom).clamp(8.5, 16.0)),
                    dark_ink,
                );
                if si < 2 {
                    let ax0 = cr.max.x + 3.0;
                    let ax1 = cr.max.x + gap - 3.0;
                    let ay = cr.center().y;
                    painter.line_segment([Pos2::new(ax0, ay), Pos2::new(ax1 - 5.0, ay)], Stroke::new(1.8_f32, acc));
                    painter.add(egui::Shape::convex_polygon(
                        vec![
                            Pos2::new(ax1, ay),
                            Pos2::new(ax1 - 6.0, ay - 4.5),
                            Pos2::new(ax1 - 6.0, ay + 4.5),
                        ],
                        acc,
                        Stroke::NONE,
                    ));
                }
            }
        }
    }

    if is_active {
        painter.rect_stroke(
            shape_rect.expand(3.0),
            CornerRadius::same(8),
            Stroke::new(1.2_f32, pal.word_blue_bright),
            egui::StrokeKind::Outside,
        );
    }

    ui.add_space(6.0);
    if dirty && !app.doc.read_only {
        app.snapshot_before_edit();
        app.doc.blocks[idx] = Block::Shape(sh);
    }
    act
}

/// Etkileşimli Vektör Grafik (Bar / Yatay Çubuk / Çizgi / Pasta) bloğu + canlı veri tablosu.
fn draw_chart_block(
    app: &mut AnvilWriteApp,
    ui: &mut Ui,
    pal: &WordPalette,
    idx: usize,
    content_w: f32,
    _paper_text: Color32,
    is_active: bool,
) -> Option<BlockAction> {
    let mut act = None;
    let Some(mut ch) = app.doc.blocks[idx].as_chart().cloned() else {
        return None;
    };
    let mut dirty = false;

    ui.add_space(6.0);
    if is_active && !app.doc.read_only {
        draw_inline_block_toolbar(ui, pal, |ui| {
            ui.label(
                egui::RichText::new("Grafik:")
                    .font(bold_font(10.5))
                    .color(pal.word_blue_bright),
            );
            for &k in anvilwrite_core::ChartKind::ALL {
                let sel = ch.kind == k;
                let txt = egui::RichText::new(k.label_tr()).color(if sel {
                    Color32::WHITE
                } else {
                    pal.text_primary
                });
                if ui.selectable_label(sel, txt).clicked() {
                    ch.kind = k;
                    dirty = true;
                }
            }
            if ui.small_button("+ Veri Ekle").clicked() {
                let n = ch.values.len() + 1;
                ch.categories.push(format!("Seri {}", n));
                ch.values.push(50.0);
                dirty = true;
            }
            if ui.small_button("Sil").clicked() {
                act = Some(BlockAction::RemoveBlock(idx));
            }
        });
        ui.add_space(4.0);
    }

    let palette: [Color32; 6] = [
        Color32::from_rgb(37, 99, 235),
        Color32::from_rgb(14, 165, 233),
        Color32::from_rgb(16, 185, 129),
        Color32::from_rgb(245, 158, 11),
        Color32::from_rgb(139, 92, 246),
        Color32::from_rgb(236, 72, 153),
    ];

    let card_w = content_w.max(220.0);
    // Açık renkli grafik kartında koyu sayfa modunda bile koyu okunabilir mürekkep kullan!
    let paper_text = Color32::from_rgb(24, 28, 36);
    let frame_resp = egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(248, 250, 252, 240))
        .stroke(Stroke::new(
            if is_active { 1.6_f32 } else { 1.0_f32 },
            if is_active {
                pal.word_blue_bright
            } else {
                Color32::from_rgb(210, 218, 228)
            },
        ))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width((card_w - 22.0).max(200.0));
            let title_resp = ui.add(
                egui::TextEdit::singleline(&mut ch.title)
                    .id(egui::Id::new(("anvilwrite_chart_title", ch.id)))
                    .frame(false)
                    .interactive(!app.doc.read_only)
                    .desired_width((card_w - 28.0).max(180.0))
                    .horizontal_align(egui::Align::Center)
                    .font(bold_font(12.0 * app.zoom))
                    .text_color(paper_text)
                    .hint_text("Grafik başlığı..."),
            );
            if title_resp.clicked() || title_resp.gained_focus() {
                app.active_block = idx;
            }
            if title_resp.changed() {
                dirty = true;
            }

            let plot_h = (170.0 * app.zoom).clamp(130.0, 240.0);
            let (rect, resp) = ui.allocate_exact_size(
                Vec2::new((card_w - 28.0).max(180.0), plot_h),
                Sense::click(),
            );
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                app.active_block = idx;
                app.editing_header = false;
                app.editing_footer = false;
            }
            let p = ui.painter();
            let safe_val = |v: f64| if v.is_finite() { v } else { 0.0 };
            let max_v = ch
                .values
                .iter()
                .map(|&v| safe_val(v).abs())
                .fold(0.0_f64, f64::max)
                .max(1e-9) as f32;
            let n = ch.values.len().max(1);

            match ch.kind {
                anvilwrite_core::ChartKind::Bar => {
                    let base_y = rect.max.y - 24.0;
                    let top_y = rect.min.y + 16.0;
                    let usable_h = (base_y - top_y).max(40.0);
                    p.line_segment(
                        [Pos2::new(rect.min.x + 12.0, base_y), Pos2::new(rect.max.x - 12.0, base_y)],
                        Stroke::new(1.0_f32, Color32::from_rgb(148, 163, 184)),
                    );
                    let slot = (rect.width() - 32.0).max(40.0) / n as f32;
                    let bw = (slot * 0.56).clamp(16.0, 56.0);
                    for (i, (lbl, &raw_val)) in ch.categories.iter().zip(ch.values.iter()).enumerate() {
                        let val = safe_val(raw_val);
                        let bh = ((val.max(0.0) as f32 / max_v) * usable_h).max(3.0);
                        let x0 = rect.min.x + 16.0 + i as f32 * slot + (slot - bw) * 0.5;
                        let r = Rect::from_min_max(
                            Pos2::new(x0, base_y - bh),
                            Pos2::new(x0 + bw, base_y),
                        );
                        p.rect_filled(r, CornerRadius::same(3), palette[i % palette.len()]);
                        p.text(
                            Pos2::new(r.center().x, r.min.y - 8.0),
                            egui::Align2::CENTER_CENTER,
                            format!("{:.0}", val),
                            regular_font(9.5),
                            paper_text,
                        );
                        p.text(
                            Pos2::new(r.center().x, base_y + 11.0),
                            egui::Align2::CENTER_CENTER,
                            lbl,
                            regular_font(9.5),
                            Color32::from_rgb(71, 85, 105),
                        );
                    }
                }
                anvilwrite_core::ChartKind::HorizontalBar => {
                    let row_h = ((rect.height() - 12.0) / n as f32).clamp(18.0, 34.0);
                    let bar_start = rect.min.x + 86.0;
                    let max_bw = (rect.max.x - bar_start - 42.0).max(40.0);
                    for (i, (lbl, &raw_val)) in ch.categories.iter().zip(ch.values.iter()).enumerate() {
                        let val = safe_val(raw_val);
                        let y0 = rect.min.y + 6.0 + i as f32 * row_h;
                        let bw = ((val.max(0.0) as f32 / max_v) * max_bw).max(4.0);
                        let bh = (row_h * 0.62).max(10.0);
                        p.text(
                            Pos2::new(bar_start - 6.0, y0 + bh * 0.5),
                            egui::Align2::RIGHT_CENTER,
                            lbl,
                            regular_font(9.5),
                            Color32::from_rgb(71, 85, 105),
                        );
                        let r = Rect::from_min_size(Pos2::new(bar_start, y0), Vec2::new(bw, bh));
                        p.rect_filled(r, CornerRadius::same(3), palette[i % palette.len()]);
                        p.text(
                            Pos2::new(r.max.x + 6.0, r.center().y),
                            egui::Align2::LEFT_CENTER,
                            format!("{:.0}", val),
                            regular_font(9.5),
                            paper_text,
                        );
                    }
                }
                anvilwrite_core::ChartKind::Line => {
                    let base_y = rect.max.y - 24.0;
                    let top_y = rect.min.y + 18.0;
                    let usable_h = (base_y - top_y).max(40.0);
                    p.line_segment(
                        [Pos2::new(rect.min.x + 12.0, base_y), Pos2::new(rect.max.x - 12.0, base_y)],
                        Stroke::new(1.0_f32, Color32::from_rgb(148, 163, 184)),
                    );
                    let step = if n > 1 {
                        (rect.width() - 56.0).max(20.0) / (n - 1) as f32
                    } else {
                        0.0
                    };
                    let pts: Vec<Pos2> = ch
                        .values
                        .iter()
                        .enumerate()
                        .map(|(i, &raw_val)| {
                            let val = safe_val(raw_val);
                            let x = rect.min.x + 28.0 + i as f32 * step;
                            let y = base_y - (val.max(0.0) as f32 / max_v) * usable_h;
                            Pos2::new(x, y)
                        })
                        .collect();
                    for win in pts.windows(2) {
                        p.line_segment([win[0], win[1]], Stroke::new(2.2_f32, palette[0]));
                    }
                    for (i, (pt, (lbl, &raw_val))) in pts
                        .iter()
                        .zip(ch.categories.iter().zip(ch.values.iter()))
                        .enumerate()
                    {
                        let val = safe_val(raw_val);
                        p.circle_filled(*pt, 4.2, palette[i % palette.len()]);
                        p.text(
                            Pos2::new(pt.x, pt.y - 10.0),
                            egui::Align2::CENTER_CENTER,
                            format!("{:.0}", val),
                            regular_font(9.2),
                            paper_text,
                        );
                        p.text(
                            Pos2::new(pt.x, base_y + 11.0),
                            egui::Align2::CENTER_CENTER,
                            lbl,
                            regular_font(9.2),
                            Color32::from_rgb(71, 85, 105),
                        );
                    }
                }
                anvilwrite_core::ChartKind::Pie => {
                    let total: f64 = ch
                        .values
                        .iter()
                        .map(|&v| safe_val(v).max(0.0))
                        .sum::<f64>()
                        .max(1e-9);
                    let center = Pos2::new(rect.min.x + rect.width() * 0.32, rect.center().y);
                    let radius = (rect.height() * 0.40).min(rect.width() * 0.22).max(28.0);
                    let mut start_ang = -std::f32::consts::FRAC_PI_2;
                    for (i, (lbl, &raw_val)) in ch.categories.iter().zip(ch.values.iter()).enumerate() {
                        let val = safe_val(raw_val);
                        let frac = (val.max(0.0) / total).clamp(0.0, 1.0) as f32;
                        let sweep = frac * std::f32::consts::TAU;
                        if frac >= 0.9999 {
                            p.circle_filled(center, radius, palette[i % palette.len()]);
                        } else if sweep > 1e-4 {
                            // >180° pasta dilimleri konkav olduğundan `convex_polygon` bozulur;
                            // her dilimi daima konveks olan bağımsız üçgen dilimlerle çiz!
                            let segs = ((sweep / 0.14).ceil() as usize).max(3);
                            let slice_col = palette[i % palette.len()];
                            let mut arc_pts = Vec::with_capacity(segs + 1);
                            for s in 0..=segs {
                                let a = start_ang + sweep * (s as f32 / segs as f32);
                                arc_pts.push(Pos2::new(
                                    center.x + radius * a.cos(),
                                    center.y + radius * a.sin(),
                                ));
                            }
                            for win in arc_pts.windows(2) {
                                p.add(egui::Shape::convex_polygon(
                                    vec![center, win[0], win[1]],
                                    slice_col,
                                    Stroke::NONE,
                                ));
                            }
                            let sep = Stroke::new(0.8_f32, Color32::WHITE);
                            if let (Some(&first_pt), Some(&last_pt)) =
                                (arc_pts.first(), arc_pts.last())
                            {
                                p.line_segment([center, first_pt], sep);
                                p.line_segment([center, last_pt], sep);
                            }
                        }
                        let lx = rect.min.x + rect.width() * 0.58;
                        let ly = rect.min.y + 18.0 + i as f32 * 20.0;
                        p.rect_filled(
                            Rect::from_min_size(Pos2::new(lx, ly), Vec2::splat(11.0)),
                            CornerRadius::same(2),
                            palette[i % palette.len()],
                        );
                        p.text(
                            Pos2::new(lx + 16.0, ly + 5.5),
                            egui::Align2::LEFT_CENTER,
                            format!("{} ({:.0}%)", lbl, frac * 100.0),
                            regular_font(9.8),
                            paper_text,
                        );
                        start_ang += sweep;
                    }
                }
            }

            if is_active && !app.doc.read_only {
                ui.add_space(4.0);
                ui.separator();
                let mut remove_idx: Option<usize> = None;
                let pair_len = ch.categories.len().min(ch.values.len());
                ui.scope(|ui| {
                    ui.visuals_mut().override_text_color = Some(pal.text_primary);
                    for di in 0..pair_len {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("#{}", di + 1))
                                    .font(regular_font(10.0))
                                    .color(paper_text),
                            );
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut ch.categories[di])
                                        .desired_width(130.0)
                                        .text_color(pal.text_primary),
                                )
                                .changed()
                            {
                                dirty = true;
                            }
                            if ui
                                .add(
                                    egui::DragValue::new(&mut ch.values[di])
                                        .speed(1.0)
                                        .range(0.0..=1_000_000.0),
                                )
                                .changed()
                            {
                                dirty = true;
                            }
                            if pair_len > 2 && ui.small_button("×").clicked() {
                                remove_idx = Some(di);
                            }
                        });
                    }
                });
                if let Some(ri) = remove_idx {
                    ch.categories.remove(ri);
                    ch.values.remove(ri);
                    dirty = true;
                }
            }

            if is_active || !ch.caption.trim().is_empty() {
                let cap_resp = ui.add(
                    egui::TextEdit::singleline(&mut ch.caption)
                        .id(egui::Id::new(("anvilwrite_chart_cap", ch.id)))
                        .frame(false)
                        .interactive(!app.doc.read_only)
                        .desired_width((card_w - 28.0).max(180.0))
                        .horizontal_align(egui::Align::Center)
                        .font(regular_font(9.8 * app.zoom))
                        .text_color(Color32::from_rgb(100, 116, 139))
                        .hint_text("Grafik altyazısı (Ör: Şekil 1: Çeyreklik Satışlar)..."),
                );
                if cap_resp.changed() {
                    dirty = true;
                }
            }
        });
    let _ = frame_resp;
    ui.add_space(6.0);

    if dirty && !app.doc.read_only {
        app.snapshot_before_edit();
        app.doc.blocks[idx] = Block::Chart(ch);
    }
    act
}

/// Akademik Denklem Düzenleyici (`Block::Equation` — LaTeX -> Canlı Unicode + OOXML Office Math).
fn draw_equation_block(
    app: &mut AnvilWriteApp,
    ui: &mut Ui,
    pal: &WordPalette,
    idx: usize,
    content_w: f32,
    _paper_text: Color32,
    is_active: bool,
) -> Option<BlockAction> {
    let mut act = None;
    let Some(mut eq) = app.doc.blocks[idx].as_equation().cloned() else {
        return None;
    };
    let eq_num = app.doc.equation_number(idx);
    let mut dirty = false;

    ui.add_space(6.0);
    if is_active && !app.doc.read_only {
        draw_inline_block_toolbar(ui, pal, |ui| {
            ui.label(
                egui::RichText::new("Denklem (LaTeX):")
                    .font(bold_font(10.5))
                    .color(pal.word_blue_bright),
            );
            for (lbl, tok) in [
                ("a/b", "\\frac{a}{b}"),
                ("√x", "\\sqrt{x}"),
                ("∑", "\\sum_{i=1}^{n}"),
                ("∫", "\\int_{a}^{b}"),
                ("±", "\\pm "),
                ("α", "\\alpha"),
                ("π", "\\pi"),
                ("x²", "^2"),
                ("xᵢ", "_i"),
            ] {
                if ui.small_button(lbl).clicked() {
                    eq.latex.push_str(tok);
                    dirty = true;
                }
            }
            if ui.checkbox(&mut eq.display_centered, "No").changed() {
                dirty = true;
            }
            if ui.small_button("Sil").clicked() {
                act = Some(BlockAction::RemoveBlock(idx));
            }
        });
        ui.add_space(4.0);
    }

    let box_resp = egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(244, 247, 252, 235))
        .stroke(Stroke::new(
            if is_active { 1.6_f32 } else { 1.0_f32 },
            if is_active {
                pal.word_blue_bright
            } else {
                Color32::from_rgb(212, 220, 232)
            },
        ))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width((content_w - 30.0).max(180.0));
            ui.horizontal(|ui| {
                let pretty = eq.pretty_unicode();
                let (math_r, math_resp) = ui.allocate_exact_size(
                    Vec2::new((content_w - 86.0).max(140.0), 26.0 * app.zoom),
                    Sense::click(),
                );
                if math_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter()
                    .with_clip_rect(math_r.intersect(ui.clip_rect()))
                    .text(
                        math_r.center(),
                        egui::Align2::CENTER_CENTER,
                        pretty,
                        bold_font((14.5 * app.zoom).clamp(12.0, 26.0)),
                        Color32::from_rgb(24, 28, 36),
                    );
                if math_resp.clicked() {
                    app.active_block = idx;
                    app.editing_header = false;
                    app.editing_footer = false;
                }
                if eq.display_centered {
                    ui.label(
                        egui::RichText::new(format!("({})", eq_num))
                            .font(regular_font(11.0 * app.zoom))
                            .color(Color32::from_rgb(100, 116, 139)),
                    );
                }
            });
            if is_active && !app.doc.read_only {
                ui.add_space(6.0);
                ui.scope(|ui| {
                    ui.visuals_mut().override_text_color = Some(pal.text_primary);
                    let te = ui.add(
                        egui::TextEdit::singleline(&mut eq.latex)
                            .id(egui::Id::new(("anvilwrite_eq_latex", eq.id)))
                            .desired_width((content_w - 36.0).max(160.0))
                            .text_color(pal.text_primary)
                            .hint_text("LaTeX yazın: ör. x = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}"),
                    );
                    if te.changed() {
                        dirty = true;
                    }
                });
            }
        });
    let _ = box_resp;
    ui.add_space(6.0);

    if dirty && !app.doc.read_only {
        app.snapshot_before_edit();
        app.doc.blocks[idx] = Block::Equation(eq);
    }
    act
}

/// Parlaklık eşiği (> 140 => açık arka plan / koyu mürekkep gerekir).
#[inline]
fn is_light_c32(c: Color32) -> bool {
    (0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32) > 140.0
}

/// `doc.find_all` tarafından üretilen eşleşmelerden yalnızca bu bloğa ait karakter aralıklarını çıkarır.
/// Böylece sarı vurgular, `1 / N` sayacı, `Büyük/küçük harf` ve `Tam sözcük` ayarlarıyla %100 senkron kalır!
fn collect_block_search_char_ranges(
    plain_text: &str,
    block_idx: usize,
    matches: &[anvilwrite_core::SearchMatch],
) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    for m in matches {
        if m.block_index != block_idx {
            continue;
        }
        if m.byte_start >= m.byte_end
            || m.byte_end > plain_text.len()
            || !plain_text.is_char_boundary(m.byte_start)
            || !plain_text.is_char_boundary(m.byte_end)
        {
            continue;
        }
        let cs = plain_text[..m.byte_start].chars().count();
        let ce = cs + plain_text[m.byte_start..m.byte_end].chars().count();
        ranges.push((cs, ce));
    }
    ranges
}

/// Hatalı sözcüğün altına keskin kırmızı dalgalı çizgi (red squiggly underline) çizer.
fn paint_wavy_underline(painter: &egui::Painter, x0: f32, x1: f32, y: f32, color: Color32) {
    if x1 <= x0 + 2.0 {
        return;
    }
    let half_period = 3.0_f32;
    let amp = 1.45_f32;
    let mut pts: Vec<Pos2> = Vec::with_capacity(((x1 - x0) / half_period) as usize + 3);
    let mut x = x0;
    let mut up = false;
    while x < x1 {
        let py = if up { y - amp } else { y + amp * 0.55 };
        pts.push(Pos2::new(x, py));
        x += half_period;
        up = !up;
    }
    let end_py = if up { y - amp } else { y + amp * 0.55 };
    pts.push(Pos2::new(x1, end_py));
    if pts.len() >= 2 {
        painter.add(egui::Shape::line(pts, Stroke::new(1.15_f32, color)));
    }
}

/// Paragraftaki tüm yazım hatalarını Galley karakter metriklerinden kırmızı dalgalı alt çizgiyle boyar.
/// Öneri (`suggest()`) hesaplamadan yalnızca önbellekli span taraması yapar (60 FPS garantisi).
#[allow(clippy::too_many_arguments)]
fn paint_paragraph_spell_squiggles(
    painter: &egui::Painter,
    galley: &egui::Galley,
    galley_pos: Pos2,
    para_id: u64,
    plain_text: &str,
    char_offset_skipped: usize,
    sc: &anvilwrite_core::SpellChecker,
    spell_span_cache: &mut std::collections::HashMap<(u64, u64), Vec<(usize, usize)>>,
) {
    if plain_text.is_empty() {
        return;
    }
    let text_hash = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        plain_text.hash(&mut h);
        h.finish()
    };
    let cache_key = (para_id, text_hash);
    if !spell_span_cache.contains_key(&cache_key) {
        if spell_span_cache.len() > 4096 {
            spell_span_cache.clear();
        }
        let spans: Vec<(usize, usize)> = sc
            .check_text_spans(plain_text)
            .into_iter()
            .map(|(_, cs, ce)| (cs, ce))
            .collect();
        spell_span_cache.insert(cache_key, spans);
    }
    let Some(issues) = spell_span_cache.get(&cache_key) else {
        return;
    };
    if issues.is_empty() {
        return;
    }
    let squiggle_col = Color32::from_rgb(220, 38, 38);
    for &(raw_cs, raw_ce) in issues {
        if raw_cs >= raw_ce || raw_ce <= char_offset_skipped {
            continue;
        }
        let cs = raw_cs.saturating_sub(char_offset_skipped);
        let ce = raw_ce.saturating_sub(char_offset_skipped);
        if cs >= ce {
            continue;
        }
        let r0 = galley.pos_from_ccursor(egui::text::CCursor::new(cs));
        let r1 = galley.pos_from_ccursor(egui::text::CCursor::new(ce));
        if (r0.min.y - r1.min.y).abs() < 4.0 && r1.min.x > r0.min.x + 1.0 {
            paint_wavy_underline(
                painter,
                galley_pos.x + r0.min.x,
                galley_pos.x + r1.min.x,
                galley_pos.y + r0.max.y - 1.0,
                squiggle_col,
            );
        } else {
            // Satır sonundan alt satıra taşan uzun sözcükler için parça parça çiz
            let mut seg_start_r = r0;
            let mut prev_r = r0;
            for ci in (cs + 1)..=ce {
                let cr = galley.pos_from_ccursor(egui::text::CCursor::new(ci));
                if (cr.min.y - seg_start_r.min.y).abs() >= 4.0 {
                    paint_wavy_underline(
                        painter,
                        galley_pos.x + seg_start_r.min.x,
                        galley_pos.x + prev_r.max.x.max(prev_r.min.x + 4.0),
                        galley_pos.y + seg_start_r.max.y - 1.0,
                        squiggle_col,
                    );
                    seg_start_r = cr;
                }
                prev_r = cr;
            }
            if prev_r.min.x > seg_start_r.min.x + 1.0 {
                paint_wavy_underline(
                    painter,
                    galley_pos.x + seg_start_r.min.x,
                    galley_pos.x + prev_r.min.x,
                    galley_pos.y + seg_start_r.max.y - 1.0,
                    squiggle_col,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_paragraph_layout_job(
    p: &anvilwrite_core::Paragraph,
    font_mgr: &mut crate::fonts::SystemFontManager,
    zoom: f32,
    default_text_col: Color32,
    wrap_width: f32,
    show_marks: bool,
    omit_drop_cap_first: bool,
    search_ranges: &[(usize, usize)],
    mark_color: Color32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let on_dark_surface = is_light_c32(default_text_col);
    let first_line_px = if omit_drop_cap_first {
        0.0
    } else {
        (p.first_line_indent_pt * PX_PER_PT * zoom).max(0.0)
    };
    let mut applied_first_indent = false;

    // Drop Cap aktifken (salt görüntüleme düzeninde) baş harfi gövde metninden atla (`[İ] stanbul`!)
    let mut drop_cap_skipped = !omit_drop_cap_first;

    let mut global_char_offset = 0usize;
    for run in &p.runs {
        if run.text.is_empty() {
            continue;
        }
        let mut run_chars: Vec<char> = run.text.chars().collect();
        let orig_run_len = run_chars.len();
        let mut skipped_prefix_chars = 0usize;
        if !drop_cap_skipped {
            let mut skip_n = 0usize;
            while skip_n < run_chars.len() && run_chars[skip_n].is_whitespace() {
                skip_n += 1;
            }
            if skip_n < run_chars.len() {
                skip_n += 1;
                drop_cap_skipped = true;
            }
            skipped_prefix_chars = skip_n;
            if skip_n >= run_chars.len() {
                global_char_offset += orig_run_len;
                continue;
            }
            run_chars = run_chars[skip_n..].to_vec();
        }
        let eff_run_text: String = if skipped_prefix_chars > 0 {
            run_chars.iter().collect()
        } else {
            run.text.clone()
        };
        let eff_global_start = global_char_offset + skipped_prefix_chars;
        let run_end = global_char_offset + orig_run_len;
        let st = &run.style;
        let scale = if st.superscript || st.subscript {
            0.75
        } else {
            1.0
        };
        let font_px = (st.font_size * PX_PER_PT * zoom * scale).clamp(8.0, 96.0);
        let line_h = Some((font_px * p.line_spacing.clamp(1.0, 3.0) * 1.18).max(font_px + 2.0));
        let valign = if st.superscript {
            egui::Align::TOP
        } else if st.subscript {
            egui::Align::BOTTOM
        } else {
            egui::Align::Center
        };
        let font_id = font_mgr.resolve_font(&st.font_family, st.bold, st.italic, font_px);
        let base_bg = st
            .highlight
            .map(rgb_to_c32)
            .unwrap_or(Color32::TRANSPARENT);
        let base_color = if st.hyperlink.is_some() {
            if on_dark_surface {
                Color32::from_rgb(96, 165, 250)
            } else {
                Color32::from_rgb(5, 99, 193)
            }
        } else if let Some(explicit) = st.color.map(rgb_to_c32) {
            if on_dark_surface && base_bg == Color32::TRANSPARENT && !is_light_c32(explicit) {
                default_text_col
            } else {
                explicit
            }
        } else {
            default_text_col
        };

        let has_search_overlap = search_ranges
            .iter()
            .any(|&(ss, se)| ss < run_end && se > eff_global_start);

        if !has_search_overlap {
            let lead = if !applied_first_indent {
                applied_first_indent = true;
                first_line_px
            } else {
                0.0
            };
            let eff_color = if base_bg != Color32::TRANSPARENT && is_light_c32(base_bg) {
                Color32::from_rgb(24, 28, 34)
            } else {
                base_color
            };
            let fmt = TextFormat {
                font_id,
                color: eff_color,
                background: base_bg,
                italics: st.italic,
                line_height: line_h,
                valign,
                underline: if st.underline || st.hyperlink.is_some() {
                    Stroke::new(1.0_f32, eff_color)
                } else {
                    Stroke::NONE
                },
                strikethrough: if st.strikethrough {
                    Stroke::new(1.0_f32, eff_color)
                } else {
                    Stroke::NONE
                },
                ..Default::default()
            };
            job.append(&eff_run_text, lead, fmt);
        } else {
            // Tam arama eşleşmesi vurgusunu karakter dilimlerine ayır
            let mut local = 0usize;
            while local < run_chars.len() {
                let g = eff_global_start + local;
                let in_search = search_ranges.iter().any(|&(ss, se)| g >= ss && g < se);
                let mut next_l = local + 1;
                while next_l < run_chars.len() {
                    let gn = eff_global_start + next_l;
                    let n_search = search_ranges.iter().any(|&(ss, se)| gn >= ss && gn < se);
                    if n_search != in_search {
                        break;
                    }
                    next_l += 1;
                }
                let seg: String = run_chars[local..next_l].iter().collect();
                let seg_bg = if in_search {
                    Color32::from_rgb(255, 224, 102)
                } else {
                    base_bg
                };
                let eff_color = if seg_bg != Color32::TRANSPARENT && is_light_c32(seg_bg) {
                    Color32::from_rgb(24, 28, 34)
                } else {
                    base_color
                };
                let lead = if !applied_first_indent {
                    applied_first_indent = true;
                    first_line_px
                } else {
                    0.0
                };
                let fmt = TextFormat {
                    font_id: font_id.clone(),
                    color: eff_color,
                    background: seg_bg,
                    italics: st.italic,
                    line_height: line_h,
                    valign,
                    underline: if st.underline || st.hyperlink.is_some() {
                        Stroke::new(1.0_f32, eff_color)
                    } else {
                        Stroke::NONE
                    },
                    strikethrough: if st.strikethrough {
                        Stroke::new(1.0_f32, eff_color)
                    } else {
                        Stroke::NONE
                    },
                    ..Default::default()
                };
                job.append(&seg, lead, fmt);
                local = next_l;
            }
        }
        global_char_offset = run_end;
    }

    if job.text.is_empty() {
        job.append(
            " ",
            0.0,
            TextFormat::simple(regular_font(11.0 * PX_PER_PT * zoom), default_text_col),
        );
    }
    if show_marks {
        job.append(
            " ¶",
            0.0,
            TextFormat::simple(regular_font(11.0 * zoom), mark_color),
        );
    }
    job
}

/// Sıfır-Çakışmalı Sağ Tık Menüsü + Mini Biçimlendirme Araç Çubuğu:
/// AnvilGrid'den öğrenilen altın kural: HER İKİSİ TEK `egui::Area` içinde tek dikey yığın!
fn draw_context_menu_and_mini_toolbar(
    app: &mut AnvilWriteApp,
    ctx: &egui::Context,
    pal: &WordPalette,
) {
    let Some(anchor) = app.context_menu_pos else {
        app.telemetry.context_menu_rect = None;
        app.telemetry.mini_toolbar_rect = None;
        return;
    };

    if matches!(
        app.doc.blocks.get(app.context_menu_block),
        Some(Block::Image(_))
    ) {
        draw_image_context_menu(app, ctx, pal, anchor);
        return;
    }

    let screen = ctx.screen_rect();
    let cur_style = app.active_paragraph_style();
    let mut close_menu = false;
    let ctx_block = app.context_menu_block;
    let is_table_ctx = matches!(app.doc.blocks.get(ctx_block), Some(Block::Table(_)));

    // Sağ tıklanan paragrafta yazım hatası varsa en yakın hatalı sözcük + en iyi 4 öneriyi hesapla
    let spell_ctx: Option<(String, usize, usize, Vec<String>)> = if app.live_spellcheck {
        app.doc
            .blocks
            .get(ctx_block)
            .and_then(|b| b.as_paragraph())
            .and_then(|p| {
                let plain = p.plain_text();
                let issues = app.spell_checker.check_text(&plain);
                if issues.is_empty() {
                    return None;
                }
                let cursor_c = app.active_cursor_char;
                let best = issues
                    .into_iter()
                    .min_by_key(|(_, cs, ce, _)| {
                        if cursor_c >= *cs && cursor_c <= *ce {
                            0usize
                        } else if cursor_c < *cs {
                            *cs - cursor_c
                        } else {
                            cursor_c - *ce
                        }
                    })?;
                let sugs = app.spell_checker.suggest(&best.0, 4);
                Some((best.0, best.1, best.2, sugs))
            })
    } else {
        None
    };

    let area_resp = egui::Area::new(egui::Id::new("anvilwrite_context_stack"))
        .order(egui::Order::Foreground)
        .fixed_pos(anchor)
        .constrain_to(screen.shrink(6.0))
        .show(ctx, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;

                // 1. Üstte Mini Biçimlendirme Çubuğu (Salt Okunur modda gizli)
                if !app.doc.read_only {
                    let mini = egui::Frame::popup(ui.style())
                        .fill(pal.ribbon_card_bg)
                        .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(egui::Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                if mini_btn(ui, pal, "K", cur_style.bold).clicked() {
                                    let v = !cur_style.bold;
                                    app.mutate_active_paragraph_style(|st| st.bold = v);
                                }
                                if mini_btn(ui, pal, "İ", cur_style.italic).clicked() {
                                    let v = !cur_style.italic;
                                    app.mutate_active_paragraph_style(|st| st.italic = v);
                                }
                                if mini_btn(ui, pal, "A_", cur_style.underline).clicked() {
                                    let v = !cur_style.underline;
                                    app.mutate_active_paragraph_style(|st| st.underline = v);
                                }
                                if mini_btn(ui, pal, "B1", false).clicked() {
                                    app.apply_paragraph_named_style(ParagraphStyle::Heading1);
                                    close_menu = true;
                                }
                                if mini_btn(ui, pal, "•", false).clicked() {
                                    app.toggle_active_list(ListKind::Bullet);
                                    close_menu = true;
                                }
                                if mini_btn(ui, pal, "1.", false).clicked() {
                                    app.toggle_active_list(ListKind::Numbered);
                                    close_menu = true;
                                }
                            });
                        });
                    app.telemetry.mini_toolbar_rect = Some(mini.response.rect);
                } else {
                    app.telemetry.mini_toolbar_rect = None;
                }

                // 2. Altta Bağlam Menüsü (arada 6 px kesin boşluk, asla üst üste binmez!)
                let menu = egui::Frame::popup(ui.style())
                    .fill(pal.ribbon_card_bg)
                    .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_width(236.0);
                        egui::ScrollArea::vertical()
                            .max_height((screen.height() - 120.0).max(160.0))
                            .show(ui, |ui| {
                                if let Some((ref wrong_word, cs, ce, ref sugs)) = spell_ctx {
                                    ctx_section_title(
                                        ui,
                                        pal,
                                        &format!("Yazım Önerileri: \"{}\"", wrong_word),
                                    );
                                    if sugs.is_empty() {
                                        ui.label(
                                            egui::RichText::new("(Öneri bulunamadı)")
                                                .font(regular_font(11.0))
                                                .color(pal.text_muted),
                                        );
                                    } else if !app.doc.read_only {
                                        for sug in sugs {
                                            if ctx_spell_suggestion_row(ui, pal, sug).clicked() {
                                                app.replace_misspelled_word_in_block(
                                                    ctx_block, cs, ce, sug,
                                                );
                                                close_menu = true;
                                            }
                                        }
                                    }
                                    if ctx_menu_row(ui, pal, IconKind::NewDoc, "Sözlüğe Ekle", "").clicked() {
                                        app.spell_checker.add_user_word(wrong_word);
                                        app.spell_span_cache.clear();
                                        if !cfg!(test) {
                                            crate::settings::AppSettings::save_user_dictionary(
                                                &app.spell_checker.user_words(),
                                            );
                                        }
                                        app.status_message =
                                            format!("'{}' özel sözlüğe eklendi.", wrong_word);
                                        close_menu = true;
                                    }
                                    if ctx_menu_row(ui, pal, IconKind::ClearFormat, "Yoksay", "").clicked() {
                                        app.spell_checker.ignore_word(wrong_word);
                                        app.spell_span_cache.clear();
                                        app.status_message =
                                            format!("'{}' bu belgede yoksayıldı.", wrong_word);
                                        close_menu = true;
                                    }
                                    ui.separator();
                                }

                                if is_table_ctx && !app.doc.read_only {
                                    ctx_section_title(ui, pal, "Tablo İşlemleri");
                                    if ctx_menu_row(ui, pal, IconKind::Replace, "Sütunu Sırala A→Z", "").clicked() {
                                        app.active_block = ctx_block;
                                        app.sort_active_table_column(true);
                                        close_menu = true;
                                    }
                                    if ctx_menu_row(ui, pal, IconKind::Replace, "Sütunu Sırala Z→A", "").clicked() {
                                        app.active_block = ctx_block;
                                        app.sort_active_table_column(false);
                                        close_menu = true;
                                    }
                                    if ctx_menu_row(ui, pal, IconKind::Table, "Tabloyu Metne Çevir", "").clicked() {
                                        app.active_block = ctx_block;
                                        app.convert_active_table_to_text("\t");
                                        close_menu = true;
                                    }
                                    ui.separator();
                                }

                                if !app.doc.read_only
                                    && ctx_menu_row(ui, pal, IconKind::Cut, "Kes", "Ctrl+X").clicked()
                                {
                                    app.cut_active_paragraph();
                                    close_menu = true;
                                }
                                if ctx_menu_row(ui, pal, IconKind::Copy, "Kopyala", "Ctrl+C").clicked() {
                                    app.copy_active_paragraph();
                                    close_menu = true;
                                }
                                if !app.doc.read_only
                                    && ctx_menu_row(ui, pal, IconKind::Paste, "Yapıştır", "Ctrl+V").clicked()
                                {
                                    app.paste_from_clipboard();
                                    close_menu = true;
                                }
                                if !app.doc.read_only {
                                    ui.separator();
                                    if !is_table_ctx
                                        && ctx_menu_row(ui, pal, IconKind::Table, "Metni Tabloya Çevir", "").clicked()
                                    {
                                        app.active_block = ctx_block;
                                        app.convert_active_paragraph_to_table();
                                        close_menu = true;
                                    }
                                    if ctx_menu_row(ui, pal, IconKind::NewDoc, "Altına Yeni Paragraf Ekle", "Enter").clicked() {
                                        app.snapshot_before_edit();
                                        let n = app.doc.insert_paragraph_after(app.context_menu_block, false);
                                        app.active_block = n;
                                        app.focus_block = Some(n);
                                        close_menu = true;
                                    }
                                    if ctx_menu_row(ui, pal, IconKind::PageBreak, "Sayfa Sonu Ekle", "").clicked() {
                                        app.snapshot_before_edit();
                                        let n = app.doc.insert_page_break_after(app.context_menu_block);
                                        app.active_block = n;
                                        app.focus_block = Some(n);
                                        close_menu = true;
                                    }
                                    if ctx_menu_row(ui, pal, IconKind::Hyperlink, "Köprü Ekle...", "Ctrl+K").clicked() {
                                        app.show_hyperlink = true;
                                        close_menu = true;
                                    }
                                    ui.separator();
                                    if ctx_menu_row(ui, pal, IconKind::ClearFormat, "Biçimlendirmeyi Temizle", "").clicked() {
                                        if let Some(Block::Paragraph(_)) = app.doc.blocks.get(app.context_menu_block) {
                                            app.snapshot_before_edit();
                                            let df = app.doc.default_font.clone();
                                            let ds = app.doc.default_font_size;
                                            if let Some(p) = app.doc.blocks[app.context_menu_block].as_paragraph_mut() {
                                                p.clear_formatting(&df, ds);
                                            }
                                        }
                                        close_menu = true;
                                    }
                                } else {
                                    ui.separator();
                                }
                                if ctx_menu_row(ui, pal, IconKind::Search, "Bul ve Değiştir...", "Ctrl+H").clicked() {
                                    app.show_find_replace = true;
                                    app.refresh_search();
                                    close_menu = true;
                                }
                                if ctx_menu_row(ui, pal, IconKind::WordCount, "Sözcük Sayımı...", "").clicked() {
                                    app.show_word_count = true;
                                    close_menu = true;
                                }
                            });
                    });
                app.telemetry.context_menu_rect = Some(menu.response.rect);
            });
        });

    let just_opened = app.context_menu_just_opened;
    app.context_menu_just_opened = false;

    if close_menu
        || (!just_opened
            && ctx.input(|i| i.pointer.primary_clicked())
            && ctx
                .input(|i| i.pointer.interact_pos())
                .map(|p| !area_resp.response.rect.contains(p))
                .unwrap_or(true))
    {
        app.context_menu_pos = None;
    }
}

fn mini_btn(ui: &mut Ui, pal: &WordPalette, label: &str, active: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(26.0, 24.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), pal.accent_pill_fill());
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.0_f32, pal.accent_pill_border()),
            egui::StrokeKind::Inside,
        );
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), pal.btn_hover_bg);
    }
    let col = if active { pal.word_blue_bright } else { pal.text_primary };
    let g = ui
        .painter()
        .layout_no_wrap(label.to_string(), bold_font(11.5), col);
    ui.painter().galley(
        Pos2::new(
            (rect.center().x - g.size().x * 0.5).round(),
            (rect.center().y - g.size().y * 0.5).round(),
        ),
        g,
        col,
    );
    resp
}

fn ctx_spell_suggestion_row(ui: &mut Ui, pal: &WordPalette, suggestion: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 25.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), pal.btn_hover_bg);
    }
    paint_checkmark(
        ui.painter(),
        Pos2::new(rect.min.x + 12.0, rect.center().y),
        9.5,
        Color32::from_rgb(22, 163, 74),
    );
    let g = ui
        .painter()
        .layout_no_wrap(suggestion.to_string(), bold_font(12.0), pal.word_blue_bright);
    ui.painter().galley(
        Pos2::new(
            (rect.min.x + 26.0).round(),
            (rect.center().y - g.size().y * 0.5).round(),
        ),
        g,
        pal.word_blue_bright,
    );
    resp
}

fn ctx_menu_row(
    ui: &mut Ui,
    pal: &WordPalette,
    kind: IconKind,
    label: &str,
    shortcut: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), pal.btn_hover_bg);
    }
    let icon_r = Rect::from_center_size(Pos2::new(rect.min.x + 14.0, rect.center().y), Vec2::splat(14.0));
    paint_icon(ui.painter(), icon_r, kind, pal.icon_stroke, pal.word_blue_bright);
    let g = ui
        .painter()
        .layout_no_wrap(label.to_string(), regular_font(12.0), pal.text_primary);
    ui.painter().galley(
        Pos2::new(
            (rect.min.x + 28.0).round(),
            (rect.center().y - g.size().y * 0.5).round(),
        ),
        g,
        pal.text_primary,
    );
    if !shortcut.is_empty() {
        let sg = ui
            .painter()
            .layout_no_wrap(shortcut.to_string(), regular_font(10.5), pal.text_muted);
        ui.painter().galley(
            Pos2::new(
                (rect.max.x - sg.size().x - 8.0).round(),
                (rect.center().y - sg.size().y * 0.5).round(),
            ),
            sg,
            pal.text_muted,
        );
    }
    resp
}

/// MS Word 365 Resim Biçimlendirme Sağ Tık Menüsü (Çerçeve, Ayna, Döndür, Gölge, Köşe, Saydamlık, Konum).
fn draw_image_context_menu(
    app: &mut AnvilWriteApp,
    ctx: &egui::Context,
    pal: &WordPalette,
    anchor: Pos2,
) {
    if app.doc.read_only {
        app.context_menu_pos = None;
        return;
    }
    let idx = app.context_menu_block;
    let Some(mut im) = app.doc.blocks.get(idx).and_then(|b| b.as_image()).cloned() else {
        app.context_menu_pos = None;
        return;
    };

    let screen = ctx.screen_rect();
    let mut dirty = false;
    let mut close_menu = false;
    let mut duplicate_img = false;
    let mut delete_img = false;

    let area_resp = egui::Area::new(egui::Id::new("anvilwrite_context_stack"))
        .order(egui::Order::Foreground)
        .fixed_pos(anchor)
        .constrain_to(screen.shrink(6.0))
        .show(ctx, |ui| {
            ui.visuals_mut().selection.bg_fill = pal.word_blue;
            ui.visuals_mut().selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;

                // 1. Üstte Hızlı Resim Mini Araç Çubuğu
                let mini = egui::Frame::popup(ui.style())
                    .fill(pal.ribbon_card_bg)
                    .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if mini_vec_btn(ui, pal, im.flip_horizontal, "Yatay Çevir (Ayna)", |p, r, c, a| {
                                paint_flip_horizontal(p, r, c, a);
                            })
                            .clicked()
                            {
                                im.flip_horizontal = !im.flip_horizontal;
                                dirty = true;
                            }
                            if mini_vec_btn(ui, pal, im.flip_vertical, "Dikey Çevir (Ayna)", |p, r, c, a| {
                                paint_flip_vertical(p, r, c, a);
                            })
                            .clicked()
                            {
                                im.flip_vertical = !im.flip_vertical;
                                dirty = true;
                            }
                            if mini_vec_btn(ui, pal, false, "90° Sağa Döndür", |p, r, c, a| {
                                paint_rotate_90(p, r, true, c, a);
                            })
                            .clicked()
                            {
                                im.rotation_deg = (im.rotation_deg + 90) % 360;
                                std::mem::swap(&mut im.width_pt, &mut im.height_pt);
                                dirty = true;
                            }
                            if mini_vec_btn(ui, pal, false, "90° Sola Döndür", |p, r, c, a| {
                                paint_rotate_90(p, r, false, c, a);
                            })
                            .clicked()
                            {
                                im.rotation_deg = (im.rotation_deg + 270) % 360;
                                std::mem::swap(&mut im.width_pt, &mut im.height_pt);
                                dirty = true;
                            }
                            if mini_wide_btn(ui, pal, "Gölge", im.drop_shadow).clicked() {
                                im.drop_shadow = !im.drop_shadow;
                                dirty = true;
                            }
                            if mini_wide_btn(
                                ui,
                                pal,
                                "Serbest",
                                im.position_mode == ImagePositionMode::FreeFloating,
                            )
                            .clicked()
                            {
                                if im.position_mode == ImagePositionMode::FreeFloating {
                                    im.position_mode = ImagePositionMode::Inline;
                                } else {
                                    im.position_mode = ImagePositionMode::FreeFloating;
                                    if im.pos_x_pt < 4.0 && im.pos_y_pt < 4.0 {
                                        im.pos_x_pt = 90.0;
                                        im.pos_y_pt = 130.0;
                                    }
                                }
                                dirty = true;
                            }
                        });
                    });
                app.telemetry.mini_toolbar_rect = Some(mini.response.rect);

                // 2. Altta MS Word Resim Biçimlendirme Bağlam Menüsü (arada 6 px kesin boşluk!)
                let menu = egui::Frame::popup(ui.style())
                    .fill(pal.ribbon_card_bg)
                    .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(7))
                    .show(ui, |ui| {
                        ui.set_width(264.0);
                        egui::ScrollArea::vertical()
                            .max_height((screen.height() - 120.0).max(200.0))
                            .show(ui, |ui| {
                                ctx_section_title(ui, pal, "Konum ve Metin Kaydırma");
                                if ctx_check_row(
                                    ui,
                                    pal,
                                    "Satır İçi (Metinle Akış)",
                                    im.position_mode == ImagePositionMode::Inline,
                                )
                                .clicked()
                                {
                                    im.position_mode = ImagePositionMode::Inline;
                                    dirty = true;
                                    close_menu = true;
                                }
                                if ctx_check_row(
                                    ui,
                                    pal,
                                    "Serbest Taşı (Metnin Önünde)",
                                    im.position_mode == ImagePositionMode::FreeFloating,
                                )
                                .clicked()
                                {
                                    im.position_mode = ImagePositionMode::FreeFloating;
                                    if im.pos_x_pt < 4.0 && im.pos_y_pt < 4.0 {
                                        im.pos_x_pt = 90.0;
                                        im.pos_y_pt = 130.0;
                                    }
                                    dirty = true;
                                    close_menu = true;
                                }

                                ui.separator();
                                ctx_section_title(ui, pal, "Ayna ve Döndür (Yerleştir)");
                                if ctx_check_row(ui, pal, "Yatay Çevir (Ayna)", im.flip_horizontal)
                                    .clicked()
                                {
                                    im.flip_horizontal = !im.flip_horizontal;
                                    dirty = true;
                                }
                                if ctx_check_row(ui, pal, "Dikey Çevir (Ayna)", im.flip_vertical)
                                    .clicked()
                                {
                                    im.flip_vertical = !im.flip_vertical;
                                    dirty = true;
                                }
                                if ctx_check_row(
                                    ui,
                                    pal,
                                    &format!("90° Sağa Döndür (+90° | Mevcut: {}°)", im.rotation_deg),
                                    false,
                                )
                                .clicked()
                                {
                                    im.rotation_deg = (im.rotation_deg + 90) % 360;
                                    std::mem::swap(&mut im.width_pt, &mut im.height_pt);
                                    dirty = true;
                                }
                                if ctx_check_row(ui, pal, "90° Sola Döndür (-90°)", false).clicked() {
                                    im.rotation_deg = (im.rotation_deg + 270) % 360;
                                    std::mem::swap(&mut im.width_pt, &mut im.height_pt);
                                    dirty = true;
                                }

                                ui.separator();
                                ctx_section_title(ui, pal, "Resim Çerçevesi ve Stilleri");
                                for &st in ImageBorderStyle::ALL {
                                    if ctx_check_row(ui, pal, st.label_tr(), im.border_style == st)
                                        .clicked()
                                    {
                                        im.border_style = st;
                                        if matches!(
                                            st,
                                            ImageBorderStyle::ShadowCard | ImageBorderStyle::Polaroid
                                        ) {
                                            im.drop_shadow = true;
                                        }
                                        dirty = true;
                                    }
                                }
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("Çerçeve Rengi:")
                                            .font(regular_font(10.5))
                                            .color(pal.text_muted),
                                    );
                                    let swatches: [(&str, ColorRgb); 6] = [
                                        ("Koyu Gri", ColorRgb::new(51, 65, 85)),
                                        ("Siyah", ColorRgb::new(15, 23, 42)),
                                        ("Anvil Mavisi", ColorRgb::new(24, 90, 189)),
                                        ("Kırmızı", ColorRgb::new(220, 38, 38)),
                                        ("Yeşil", ColorRgb::new(22, 163, 74)),
                                        ("Altın", ColorRgb::new(217, 119, 6)),
                                    ];
                                    for (name, rgb) in swatches {
                                        let (r, resp) = ui.allocate_exact_size(
                                            Vec2::splat(17.0),
                                            Sense::click(),
                                        );
                                        if resp.hovered() {
                                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        let sel = im.border_color == rgb;
                                        ui.painter().rect_filled(
                                            r,
                                            CornerRadius::same(4),
                                            rgb_to_c32(rgb),
                                        );
                                        ui.painter().rect_stroke(
                                            r,
                                            CornerRadius::same(4),
                                            Stroke::new(
                                                if sel { 2.0_f32 } else { 1.0_f32 },
                                                if sel { pal.word_blue_bright } else { pal.ribbon_border },
                                            ),
                                            egui::StrokeKind::Outside,
                                        );
                                        if resp.on_hover_text(name).clicked() {
                                            im.border_color = rgb;
                                            if im.border_style == ImageBorderStyle::None {
                                                im.border_style = ImageBorderStyle::Medium;
                                            }
                                            dirty = true;
                                        }
                                    }
                                });

                                ui.separator();
                                ctx_section_title(ui, pal, "Resim Efektleri");
                                if ctx_check_row(ui, pal, "Gölge (Drop Shadow)", im.drop_shadow)
                                    .clicked()
                                {
                                    im.drop_shadow = !im.drop_shadow;
                                    dirty = true;
                                }
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("Köşe:")
                                            .font(regular_font(10.5))
                                            .color(pal.text_muted),
                                    );
                                    for (lbl, rad) in [
                                        ("Keskin", 0.0_f32),
                                        ("Yumuşak", 8.0_f32),
                                        ("Yuvarlak", 18.0_f32),
                                    ] {
                                        let sel = (im.corner_radius_pt - rad).abs() < 1.0;
                                        let txt = egui::RichText::new(lbl).color(if sel {
                                            Color32::WHITE
                                        } else {
                                            pal.text_primary
                                        });
                                        if ui.selectable_label(sel, txt).clicked() {
                                            im.corner_radius_pt = rad;
                                            dirty = true;
                                        }
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("Saydamlık:")
                                            .font(regular_font(10.5))
                                            .color(pal.text_muted),
                                    );
                                    for (lbl, op) in [
                                        ("%100", 1.0_f32),
                                        ("%80", 0.80_f32),
                                        ("%55", 0.55_f32),
                                    ] {
                                        let sel = (im.opacity - op).abs() < 0.05;
                                        let txt = egui::RichText::new(lbl).color(if sel {
                                            Color32::WHITE
                                        } else {
                                            pal.text_primary
                                        });
                                        if ui.selectable_label(sel, txt).clicked() {
                                            im.opacity = op;
                                            dirty = true;
                                        }
                                    }
                                });

                                ui.separator();
                                if ctx_menu_row(
                                    ui,
                                    pal,
                                    IconKind::Image,
                                    "Orijinal Orana Sıfırla",
                                    "",
                                )
                                .clicked()
                                {
                                    if let Ok(decoded) = image::load_from_memory(&im.bytes) {
                                        let (mut w, mut h) = (decoded.width() as f32, decoded.height() as f32);
                                        if im.rotation_deg % 180 == 90 {
                                            std::mem::swap(&mut w, &mut h);
                                        }
                                        let ratio = (h / w.max(1.0)).clamp(0.15, 5.0);
                                        im.height_pt = (im.width_pt * ratio).clamp(24.0, 680.0);
                                        dirty = true;
                                    }
                                    close_menu = true;
                                }
                                if ctx_menu_row(
                                    ui,
                                    pal,
                                    IconKind::ClearFormat,
                                    "Resim Biçimini Sıfırla",
                                    "",
                                )
                                .clicked()
                                {
                                    if im.rotation_deg % 180 == 90 {
                                        std::mem::swap(&mut im.width_pt, &mut im.height_pt);
                                    }
                                    im.border_style = ImageBorderStyle::None;
                                    im.border_color = ColorRgb::new(51, 65, 85);
                                    im.corner_radius_pt = 0.0;
                                    im.drop_shadow = false;
                                    im.flip_horizontal = false;
                                    im.flip_vertical = false;
                                    im.rotation_deg = 0;
                                    im.opacity = 1.0;
                                    dirty = true;
                                    close_menu = true;
                                }
                                if ctx_menu_row(ui, pal, IconKind::Copy, "Görseli Çoğalt", "")
                                    .clicked()
                                {
                                    duplicate_img = true;
                                    close_menu = true;
                                }
                                if ctx_menu_row(ui, pal, IconKind::Cut, "Görseli Sil", "Del")
                                    .clicked()
                                {
                                    delete_img = true;
                                    close_menu = true;
                                }
                            });
                    });
                app.telemetry.context_menu_rect = Some(menu.response.rect);
            });
        });

    if delete_img && !app.doc.read_only {
        app.snapshot_before_edit();
        let next = app.doc.remove_block(idx);
        app.active_block = next;
        app.prune_unused_image_textures();
        app.status_message = "Görsel silindi.".to_string();
    } else if duplicate_img && !app.doc.read_only {
        app.snapshot_before_edit();
        let mut cloned = im.clone();
        cloned.id = app.doc.alloc_id();
        if cloned.position_mode == ImagePositionMode::FreeFloating {
            cloned.pos_x_pt = (cloned.pos_x_pt + 22.0).min(460.0);
            cloned.pos_y_pt = (cloned.pos_y_pt + 22.0).min(680.0);
        }
        let ins_at = (idx + 1).min(app.doc.blocks.len());
        app.doc.blocks.insert(ins_at, Block::Image(cloned));
        app.active_block = ins_at;
        app.status_message = "Görsel çoğaltıldı.".to_string();
    } else if dirty && !app.doc.read_only {
        app.snapshot_before_edit();
        app.doc.blocks[idx] = Block::Image(im);
    }

    let just_opened = app.context_menu_just_opened;
    app.context_menu_just_opened = false;

    if close_menu
        || (!just_opened
            && ctx.input(|i| i.pointer.primary_clicked())
            && ctx
                .input(|i| i.pointer.interact_pos())
                .map(|p| !area_resp.response.rect.contains(p))
                .unwrap_or(true))
    {
        app.context_menu_pos = None;
    }
}

fn mini_wide_btn(ui: &mut Ui, pal: &WordPalette, label: &str, active: bool) -> egui::Response {
    let w = (label.chars().count() as f32 * 6.8 + 14.0).max(44.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), pal.word_blue);
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), pal.btn_hover_bg);
    }
    let col = if active { Color32::WHITE } else { pal.text_primary };
    let g = ui
        .painter()
        .layout_no_wrap(label.to_string(), bold_font(10.5), col);
    ui.painter().galley(
        Pos2::new(
            (rect.center().x - g.size().x * 0.5).round(),
            (rect.center().y - g.size().y * 0.5).round(),
        ),
        g,
        col,
    );
    resp
}

fn ctx_section_title(ui: &mut Ui, pal: &WordPalette, title: &str) {
    ui.add_space(2.0);
    ui.label(
        egui::RichText::new(title)
            .font(bold_font(10.0))
            .color(pal.word_blue_bright),
    );
}

fn ctx_check_row(ui: &mut Ui, pal: &WordPalette, label: &str, checked: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(5), pal.btn_hover_bg);
    }
    if checked {
        paint_checkmark(
            ui.painter(),
            Pos2::new(rect.min.x + 11.5, rect.center().y),
            10.5,
            pal.word_blue_bright,
        );
    }
    let g = ui
        .painter()
        .layout_no_wrap(label.to_string(), regular_font(11.6), pal.text_primary);
    ui.painter().galley(
        Pos2::new(
            (rect.min.x + 24.0).round(),
            (rect.center().y - g.size().y * 0.5).round(),
        ),
        g,
        pal.text_primary,
    );
    resp
}

/// İçindekiler (TOC) satır metninden ilgili belge başlığını numaralı/numarasız olarak kesin eşleştirir.
fn find_toc_target_heading(
    doc: &anvilwrite_core::Document,
    toc_title: &str,
) -> Option<anvilwrite_core::HeadingOutlineItem> {
    let strip_num = |s: &str| -> String {
        let t = s.trim();
        let after_num = t.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
        after_num.trim().to_lowercase().replace("i\u{307}", "i")
    };
    let needle_exact = toc_title.trim().to_lowercase().replace("i\u{307}", "i");
    let needle_stripped = strip_num(toc_title);
    let outline = doc.heading_outline();
    outline
        .iter()
        .find(|h| h.text.trim().to_lowercase().replace("i\u{307}", "i") == needle_exact)
        .or_else(|| {
            outline.iter().find(|h| {
                let hs = strip_num(&h.text);
                !needle_stripped.is_empty() && hs == needle_stripped
            })
        })
        .cloned()
}

/// UI/UX Pro Max standartlı piksel-net kapatma (`×`) vektör düğmesi.
fn icon_close_btn(ui: &mut Ui, pal: &WordPalette, tooltip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), pal.btn_hover_bg);
    }
    paint_close_x(ui.painter(), rect.center(), 4.2, pal.text_primary);
    resp.on_hover_text(tooltip)
}

/// Vektör aşağı ok (`chevron`) içeren yüksek kontrastlı açılır menü çipi.
fn dropdown_chip_btn(
    ui: &mut Ui,
    pal: &WordPalette,
    label: &str,
    tooltip: &str,
) -> egui::Response {
    let g = ui
        .painter()
        .layout_no_wrap(label.to_string(), regular_font(10.8), pal.text_primary);
    let w = (g.size().x + 24.0).max(56.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 21.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let bg = if resp.hovered() {
        pal.btn_hover_bg
    } else {
        pal.input_bg
    };
    ui.painter().rect_filled(rect, CornerRadius::same(4), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, pal.ribbon_border),
        egui::StrokeKind::Inside,
    );
    ui.painter().galley(
        Pos2::new(
            (rect.min.x + 7.0).round(),
            (rect.center().y - g.size().y * 0.5).round(),
        ),
        g,
        pal.text_primary,
    );
    paint_chevron_down(
        ui.painter(),
        Pos2::new(rect.max.x - 9.0, rect.center().y + 0.5),
        pal.text_primary,
    );
    resp.on_hover_text(tooltip)
}

/// Mini araç çubuğu için piksel-net vektör simge düğmesi.
fn mini_vec_btn(
    ui: &mut Ui,
    pal: &WordPalette,
    active: bool,
    tooltip: &str,
    draw_fn: impl FnOnce(&egui::Painter, Rect, Color32, Color32),
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(26.0, 24.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), pal.word_blue);
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), pal.btn_hover_bg);
    }
    let fg = if active { Color32::WHITE } else { pal.text_primary };
    let acc = if active {
        Color32::from_rgb(191, 219, 254)
    } else {
        pal.word_blue_bright
    };
    draw_fn(ui.painter(), rect.shrink(3.0), fg, acc);
    resp.on_hover_text(tooltip)
}
