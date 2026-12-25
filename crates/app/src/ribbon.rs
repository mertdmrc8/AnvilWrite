//! AnvilWrite — AnvilGrid (Fluent Design) ile birebir uyumlu üst bar,
//! yükseltilmiş 92px şerit (Ribbon) kartı, piksel-hizalı kompakt gruplar ve açılır seçiciler.

use anvilwrite_core::{
    Alignment, Block, CalloutKind, CaseTransform, ChartKind, CitationStyle, DocumentStyleSet,
    EQUATION_PRESETS, ListKind, Orientation, PageBorderStyle, PageMargins, PageSize,
    ParagraphStyle, ShapeKind, StyleDefinition,
};
use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Margin, Pos2, Rect, Response, Sense, Stroke, Ui,
    Vec2,
};

use crate::app::{ActivePopup, AnvilWriteApp, RibbonTab, ViewMode};
use crate::icons::{paint_chevron_down, paint_edit_pencil, paint_icon, IconKind};
use crate::theme::{
    bold_font, regular_font, rgb_to_c32, WordPalette, HIGHLIGHT_PALETTE, OFFICE_COLOR_PALETTE,
};
use crate::updater::CURRENT_VERSION;

const RIBBON_CARD_HEIGHT: f32 = 92.0;
const RIBBON_CONTENT_HEIGHT: f32 = 64.0;

pub fn draw_top_and_ribbon(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    let pal = app.palette();
    let light_top = app.settings.theme.has_light_title_bar();

    // 1. Birleşik Çerçevesiz Fluent Başlık, Hızlı Erişim, Sekme ve Pencere Kontrol Çubuğu (36px — AnvilGrid ile birebir!)
    egui::TopBottomPanel::top("anvilwrite_top_bar")
        .exact_height(36.0)
        .frame(
            Frame::new()
                .fill(pal.title_bg)
                .inner_margin(Margin {
                    left: 8,
                    right: 0,
                    top: 0,
                    bottom: 0,
                }),
        )
        .show(ctx, |ui| {
            let bar_rect = ui.max_rect();
            let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            ui.horizontal_centered(|ui| {
                let top_icon_col = if pal.dark || light_top {
                    pal.icon_stroke
                } else {
                    Color32::WHITE
                };
                let top_acc = if pal.dark || light_top {
                    pal.word_blue_bright
                } else {
                    Color32::from_rgb(198, 224, 255)
                };

                // Mini Geometric Fold Anvil uygulama simgesi
                let (badge_r, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                if let Some(ref tex) = app.app_icon_texture {
                    ui.painter().image(
                        tex.id(),
                        badge_r,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    let badge_bg = if pal.dark || light_top {
                        pal.word_blue
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 36)
                    };
                    ui.painter().rect_filled(badge_r, CornerRadius::same(5), badge_bg);
                    ui.painter().text(
                        badge_r.center(),
                        Align2::CENTER_CENTER,
                        "W",
                        bold_font(11.5),
                        Color32::WHITE,
                    );
                }
                ui.add_space(4.0);

                // Hızlı Erişim: Kaydet, Geri Al, Yinele
                if top_icon_btn(ui, IconKind::Save, top_icon_col, top_acc, "Kaydet (Ctrl+S)").clicked() {
                    app.save_current();
                }
                if top_icon_btn(
                    ui,
                    IconKind::Undo,
                    if app.history.can_undo() {
                        top_icon_col
                    } else {
                        top_icon_col.gamma_multiply(0.45)
                    },
                    top_acc,
                    "Geri Al (Ctrl+Z)",
                )
                .clicked()
                {
                    app.undo();
                }
                if top_icon_btn(
                    ui,
                    IconKind::Redo,
                    if app.history.can_redo() {
                        top_icon_col
                    } else {
                        top_icon_col.gamma_multiply(0.45)
                    },
                    top_acc,
                    "Yinele (Ctrl+Y)",
                )
                .clicked()
                {
                    app.redo();
                }

                ui.add_space(10.0);

                // 8 Şerit Sekmesi + Alt KeyTips klavye rozetleri
                let keytips = ["D", "G", "E", "T", "Z", "B", "O", "R"];
                for (idx, &tab) in RibbonTab::ALL.iter().enumerate() {
                    let selected = app.active_tab == tab;
                    let r = draw_tab_button(
                        ui,
                        &pal,
                        light_top,
                        tab == RibbonTab::File,
                        selected,
                        tab.label_tr(),
                    );
                    if app.keytips_active {
                        if let Some(&kt) = keytips.get(idx) {
                            paint_write_keytip_badge(ui.ctx(), r.rect.center_bottom(), kt, &pal);
                        }
                    }
                    if r.clicked() {
                        app.active_tab = tab;
                        app.active_popup = ActivePopup::None;
                        app.keytips_active = false;
                    }
                }

                let left_end_x = ui.cursor().min.x;
                let mut right_min_x = ui.max_rect().max.x;

                // Sağ taraf: Pencere kontrol düğmeleri en sağa yaslı; kalan öğeler sıfır-çakışma önceliğiyle!
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r_win_ctrls = draw_window_control_buttons(
                        ui,
                        ctx,
                        top_icon_col,
                        light_top,
                        is_maximized,
                    );
                    right_min_x = right_min_x.min(r_win_ctrls.min.x);

                    ui.add_space(4.0);
                    let (sep_r, _) = ui.allocate_exact_size(Vec2::new(1.0, 18.0), Sense::hover());
                    ui.painter().rect_filled(
                        sep_r,
                        0.0,
                        top_icon_col.gamma_multiply(0.22),
                    );
                    ui.add_space(4.0);
                    right_min_x = right_min_x.min(sep_r.min.x - 4.0);

                    let r_settings = top_icon_btn(
                        ui,
                        IconKind::Settings,
                        top_icon_col,
                        top_acc,
                        "Ayarlar / Seçenekler (Ctrl+,)",
                    );
                    right_min_x = right_min_x.min(r_settings.rect.min.x);
                    if r_settings.clicked() {
                        app.show_settings = !app.show_settings;
                    }

                    if right_min_x - left_end_x >= 36.0 {
                        let r_tellme = top_icon_btn(
                            ui,
                            IconKind::Search,
                            top_icon_col,
                            top_acc,
                            "Ne yapmak istiyorsunuz? — Akıllı Komut Paleti (Alt+Q)",
                        );
                        right_min_x = right_min_x.min(r_tellme.rect.min.x);
                        if r_tellme.clicked() {
                            app.show_tell_me_palette = !app.show_tell_me_palette;
                            app.tell_me_query.clear();
                            app.tell_me_selected = 0;
                        }
                    }

                    if right_min_x - left_end_x >= 36.0 {
                        let r_theme = top_icon_btn(
                            ui,
                            IconKind::Theme,
                            top_icon_col,
                            top_acc,
                            &format!("Tema Değiştir (Şu an: {})", app.settings.theme.label_tr()),
                        );
                        right_min_x = right_min_x.min(r_theme.rect.min.x);
                        if r_theme.clicked() {
                            app.settings.theme = app.settings.theme.next();
                            app.settings.save();
                        }
                    }

                    if right_min_x - left_end_x >= 36.0 {
                        let r_help = ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("?")
                                        .font(bold_font(12.0))
                                        .color(top_icon_col),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE)
                                .min_size(Vec2::splat(26.0)),
                            )
                            .on_hover_text("Klavye Kısayolları Rehberi (F1)");
                        right_min_x = right_min_x.min(r_help.rect.min.x);
                        if r_help.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if r_help.clicked() {
                            app.show_shortcuts_modal = !app.show_shortcuts_modal;
                        }
                    }

                    let rem_after_icons = (right_min_x - left_end_x - 10.0).max(0.0);
                    if let Some(ref rel) = app.update_release {
                        if rem_after_icons >= 82.0 {
                            ui.add_space(4.0);
                            let upd_lbl = if rem_after_icons >= 120.0 {
                                format!("v{} Güncelle!", rel.version)
                            } else {
                                "Güncelle!".to_string()
                            };
                            let btn = egui::Button::new(
                                egui::RichText::new(upd_lbl)
                                    .font(bold_font(11.0))
                                    .color(Color32::WHITE),
                            )
                            .fill(pal.solid_accent_bg())
                            .stroke(Stroke::new(
                                1.0_f32,
                                Color32::from_rgba_unmultiplied(255, 255, 255, 45),
                            ))
                            .corner_radius(CornerRadius::same(12));
                            let r = ui.add(btn);
                            right_min_x = right_min_x.min(r.rect.min.x);
                            if r.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if r.clicked() {
                                app.update_dialog_open = true;
                            }
                        }
                    } else if rem_after_icons >= 74.0 {
                        ui.add_space(4.0);
                        let lbl_col = if pal.dark || light_top {
                            pal.text_primary
                        } else {
                            Color32::WHITE
                        };
                        let bg_col = if pal.dark || light_top {
                            pal.input_bg
                        } else {
                            Color32::from_rgb(18, 70, 152)
                        };
                        let border_col = if pal.dark || light_top {
                            pal.ribbon_border
                        } else {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 42)
                        };
                        let upd_text = if app.update_checking {
                            "Denetleniyor..."
                        } else if rem_after_icons >= 164.0 {
                            "Güncellemeleri Denetle"
                        } else {
                            "Güncelle"
                        };
                        let btn = egui::Button::new(
                            egui::RichText::new(upd_text)
                                .font(regular_font(11.0))
                                .color(lbl_col),
                        )
                        .fill(bg_col)
                        .stroke(Stroke::new(1.0_f32, border_col))
                        .corner_radius(CornerRadius::same(12));
                        let r = ui.add(btn).on_hover_text(format!(
                            "Mevcut sürüm v{} — GitHub'dan yeni sürüm kontrol et",
                            CURRENT_VERSION
                        ));
                        right_min_x = right_min_x.min(r.rect.min.x);
                        if r.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if r.clicked() {
                            app.trigger_update_check(ctx, true);
                        }
                    }

                    // RAM kapsülü (Bento safir durum kapsülü)
                    let rem_for_ram = right_min_x - left_end_x - 10.0;
                    if rem_for_ram >= 104.0 {
                        ui.add_space(8.0);
                        let ram_pill_bg = if pal.dark || light_top {
                            pal.accent_pill_fill()
                        } else {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 28)
                        };
                        let ram_col = if pal.dark || light_top {
                            pal.word_blue_bright
                        } else {
                            Color32::from_rgb(222, 238, 255)
                        };
                        let ram_resp = Frame::new()
                            .fill(ram_pill_bg)
                            .stroke(Stroke::new(
                                1.0_f32,
                                if pal.dark || light_top {
                                    pal.accent_pill_border()
                                } else {
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 36)
                                },
                            ))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(8, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 0.0);
                                    let (dot_r, _) =
                                        ui.allocate_exact_size(Vec2::splat(6.0), Sense::hover());
                                    ui.painter().circle_filled(dot_r.center(), 3.0, ram_col);
                                    ui.label(
                                        egui::RichText::new(format!("RAM: {:.0} MB", app.ram_mb))
                                            .font(bold_font(11.0))
                                            .color(ram_col),
                                    );
                                });
                            });
                        right_min_x = right_min_x.min(ram_resp.response.rect.min.x);
                    }

                    // Belge adı + sürüm etiketi (sadece yeterli alan varsa kırpılarak çizilir)
                    let rem_for_title = right_min_x - left_end_x - 18.0;
                    if rem_for_title >= 90.0 {
                        ui.add_space(10.0);
                        let fname = app
                            .file_path
                            .as_ref()
                            .and_then(|p| p.file_name())
                            .and_then(|n| n.to_str())
                            .unwrap_or(&app.doc.title);
                        let dirty_mark = if app.has_unsaved_changes() { " *" } else { "" };
                        let title_col = if pal.dark || light_top {
                            pal.text_muted
                        } else {
                            Color32::from_rgb(232, 240, 252)
                        };
                        let full_title = if rem_for_title >= 205.0 {
                            format!("{}{}  |  AnvilWrite v{}", fname, dirty_mark, CURRENT_VERSION)
                        } else {
                            let max_c = ((rem_for_title / 7.5) as usize).clamp(8, 24);
                            format!("{}{}", truncate_label(fname, max_c), dirty_mark)
                        };
                        let tr = ui.add(
                            egui::Label::new(
                                egui::RichText::new(full_title)
                                    .font(regular_font(12.0))
                                    .color(title_col),
                            )
                            .truncate()
                            .sense(Sense::click_and_drag()),
                        );
                        if tr.drag_started_by(egui::PointerButton::Primary) {
                            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                        if tr.double_clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                        }
                        right_min_x = right_min_x.min(tr.rect.min.x);
                    }
                });

                // Sekmeler ile sağ araçlar arasındaki boş çubuk alanı: sürükle → pencere taşı, çift tık → ekranı kapla!
                let drag_top = if is_maximized { bar_rect.min.y } else { bar_rect.min.y + 4.0 };
                if right_min_x > left_end_x + 4.0 {
                    let drag_rect = Rect::from_min_max(
                        Pos2::new(left_end_x, drag_top),
                        Pos2::new(right_min_x, bar_rect.max.y),
                    );
                    let drag_resp = ui.interact(
                        drag_rect,
                        egui::Id::new("anvilwrite_titlebar_drag_area"),
                        Sense::click_and_drag(),
                    );
                    if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    if drag_resp.double_clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                    }
                }

                app.telemetry.top_bar_left_end_x = left_end_x;
                app.telemetry.top_bar_right_start_x = right_min_x;
            });
        });

    // 2. Yükseltilmiş Obsidian/Alabaster Bento Şerit (Ribbon) Kartı — 92px + 1px saç kılı kenarlık!
    app.telemetry.ribbon_group_rects.clear();
    egui::TopBottomPanel::top("anvilwrite_ribbon")
        .exact_height(RIBBON_CARD_HEIGHT + 8.0)
        .resizable(false)
        .frame(
            Frame::new()
                .fill(pal.ribbon_outer_bg)
                .inner_margin(Margin::symmetric(8, 4)),
        )
        .show(ctx, |ui| {
            Frame::new()
                .fill(pal.ribbon_card_bg)
                .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                .corner_radius(CornerRadius::same(9))
                .shadow(egui::Shadow {
                    offset: [0, 3],
                    blur: 12,
                    spread: 0,
                    color: Color32::from_black_alpha(if pal.dark { 70 } else { 14 }),
                })
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.set_max_height(RIBBON_CARD_HEIGHT - 8.0);
                    egui::ScrollArea::horizontal()
                        .id_salt(("anvilwrite_ribbon_scroll", app.active_tab))
                        .min_scrolled_height(0.0)
                        .max_height(RIBBON_CARD_HEIGHT - 8.0)
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                        )
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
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
    let mut rec = Vec::new();
    ribbon_group(ui, pal, "Belge", &mut rec, |ui| {
        if big_btn(ui, pal, IconKind::NewDoc, "Yeni", "Belge", false, "Yeni Belge Sekmesi (Ctrl+T)").clicked() {
            app.open_new_tab();
        }
        if big_btn(ui, pal, IconKind::Template, "Hazır", "Şablonlar", app.show_templates, "Hazır Türkçe Belge Şablonları").clicked() {
            app.show_templates = true;
        }
        if big_btn(ui, pal, IconKind::OpenFolder, "Dosya", "Aç", false, "Belge Aç (Ctrl+O)").clicked() {
            app.open_dialog();
        }
        if big_btn(ui, pal, IconKind::Save, "Kaydet", "", false, "Kaydet (Ctrl+S)").clicked() {
            app.save_current();
        }
        if big_btn(ui, pal, IconKind::SaveAs, "Farklı", "Kaydet", false, "Farklı Kaydet (Ctrl+Shift+S)").clicked() {
            app.save_as_dialog();
        }
    });
    ribbon_group(ui, pal, "Yazdır ve Şifrele", &mut rec, |ui| {
        if big_btn(
            ui,
            pal,
            IconKind::Print,
            "Yazdır",
            "(Ctrl+P)",
            app.show_print_modal,
            "Yazdırma önizlemesi, yazıcı seçimi ve doğrudan yazdırma (Ctrl+P)",
        )
        .clicked()
        {
            app.open_print_modal();
        }
        if big_btn(
            ui,
            pal,
            IconKind::SaveAs,
            "PDF Olarak",
            "Dışa Aktar",
            false,
            "Gömülü görseller, tablolar, grafikler ve Türkçe karakter desteğiyle doğrudan PDF (.pdf) belgesi oluştur",
        )
        .clicked()
        {
            app.export_pdf_dialog(false);
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
            if small_row_btn(
                ui,
                pal,
                IconKind::Save,
                "Şifreli (.awdoc)",
                app.show_password_save_modal,
                114.0,
                "AES-256-CTR + HMAC-SHA256 parola korumalı şifreli belge kaydet",
            )
            .clicked()
            {
                app.password_draft.clear();
                app.password_confirm.clear();
                app.password_error = None;
                app.show_password_save_modal = true;
            }
            if small_row_btn(
                ui,
                pal,
                IconKind::SaveAs,
                "HTML Dışa Aktar",
                false,
                114.0,
                "Tarayıcıda yazdırmaya hazır bağımsız HTML oluştur",
            )
            .clicked()
            {
                app.export_printable_html();
            }
            if small_row_btn(
                ui,
                pal,
                IconKind::Undo,
                "Sürüm Geçmişi",
                app.show_versions_modal,
                114.0,
                "Belge anlık görüntüleri, canlı fark karşılaştırma ve geri yükleme",
            )
            .clicked()
            {
                app.open_versions_modal();
            }
        });
    });
    ribbon_group(ui, pal, "Uygulama ve Koruma", &mut rec, |ui| {
        if big_btn(ui, pal, IconKind::WordCount, "Belge", "Bilgisi", app.show_doc_info_modal, "Başlık, yazar, konu, anahtar kelimeler ve Salt Okunur koruma").clicked() {
            app.show_doc_info_modal = true;
        }
        if big_btn(ui, pal, IconKind::Search, "Komut", "Paleti", app.show_tell_me_palette, "'Ne yapmak istiyorsunuz?' akıllı komut arama (Alt+Q)").clicked() {
            app.show_tell_me_palette = true;
            app.tell_me_query.clear();
        }
        if big_btn(ui, pal, IconKind::Settings, "Seçenekler", "Ayarlar", app.show_settings, "AnvilWrite Ayarları (Ctrl+,)").clicked() {
            app.show_settings = true;
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
            if small_row_btn(ui, pal, IconKind::Update, "Güncelleme Denetle", false, 128.0, "GitHub Releases üzerinde yeni sürüm ara").clicked() {
                app.trigger_update_check(ctx, true);
            }
            if small_row_btn(ui, pal, IconKind::Template, "Kısayollar (F1)", app.show_shortcuts_modal, 128.0, "Tam klavye kısayol rehberi (F1)").clicked() {
                app.show_shortcuts_modal = true;
            }
            if small_row_btn(ui, pal, IconKind::NewDoc, "Sorun Bildir", app.show_feedback_modal, 128.0, "Hata bildir, özellik öner veya geri bildirim gönder").clicked() {
                app.show_feedback_modal = true;
            }
        });
    });
    if !app.settings.recent_files.is_empty() {
        let recents: Vec<String> = app.settings.recent_files.iter().take(3).cloned().collect();
        ribbon_group(ui, pal, "Son Kullanılanlar", &mut rec, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
                for path_str in recents {
                    let name = std::path::Path::new(&path_str)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&path_str);
                    if small_row_btn(ui, pal, IconKind::OpenFolder, &truncate_label(name, 22), false, 0.0, &path_str).clicked() {
                        app.open_path(std::path::PathBuf::from(path_str));
                    }
                }
            });
        });
    }
    app.telemetry.ribbon_group_rects.extend(rec);
}

fn draw_home_ribbon(app: &mut AnvilWriteApp, ui: &mut Ui, pal: &WordPalette) {
    let cur_style = app.active_paragraph_style();
    let cur_para_meta = app
        .doc
        .blocks
        .get(app.active_block)
        .and_then(|b| b.as_paragraph())
        .map(|p| (p.alignment, p.list_kind, p.style));

    let mut rec = Vec::new();
    // Pano grubu (AnvilGrid Pano grubuyla birebir 64px hiza + Yapıştırma Seçenekleri menüsü!)
    ribbon_group(ui, pal, "Pano", &mut rec, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            let paste_resp = big_btn(
                ui,
                pal,
                IconKind::Paste,
                "Yapıştır",
                "",
                false,
                "Panodan Yapıştır (Ctrl+V)",
            );
            if paste_resp.clicked() {
                app.paste_from_clipboard();
            }
            let opt_active = app.active_popup == ActivePopup::PasteOptions;
            let (opt_rect, opt_resp) = ui.allocate_exact_size(Vec2::new(14.0, 62.0), Sense::click());
            if opt_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if opt_active {
                paint_active_plate(ui.painter(), opt_rect, pal, 6);
            } else if opt_resp.hovered() {
                paint_hover_plate(ui.painter(), opt_rect, pal, 6);
            }
            paint_chevron_down(
                ui.painter(),
                opt_rect.center(),
                if opt_active { pal.word_blue_bright } else { pal.icon_stroke },
            );
            let opt_resp = opt_resp
                .on_hover_text("Yapıştırma Seçenekleri (Satırları paragraf yap / Satır sonlarını koru)");
            if opt_resp.clicked() || paste_resp.secondary_clicked() {
                toggle_popup(app, ActivePopup::PasteOptions, paste_resp.rect);
            }
        });
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
            if small_row_btn(ui, pal, IconKind::Cut, "Kes", false, 108.0, "Kes (Ctrl+X)").clicked() {
                app.cut_active_paragraph();
            }
            if small_row_btn(ui, pal, IconKind::Copy, "Kopyala", false, 108.0, "Kopyala (Ctrl+C)").clicked() {
                app.copy_active_paragraph();
            }
            let fp_active = app.format_painter.is_some();
            if small_row_btn(
                ui,
                pal,
                IconKind::FormatPainter,
                "Biçim Boyacısı",
                fp_active,
                108.0,
                "Seçili paragrafın biçimini başka paragrafa uygula",
            )
            .clicked()
            {
                if fp_active {
                    app.format_painter = None;
                } else {
                    app.format_painter = Some(cur_style.clone());
                    app.status_message = "Biçim Boyacısı etkin — hedef paragrafa tıklayın.".to_string();
                }
            }
        });
    });

    // Yazı Tipi grubu
    ribbon_group(ui, pal, "Yazı Tipi", &mut rec, |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(3.0, 6.0);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(3.0, 0.0);
                let font_resp = dropdown_chip(ui, pal, &cur_style.font_family, 126.0, "Yazı Tipi (177+ sistem fontu)");
                if font_resp.clicked() {
                    toggle_popup(app, ActivePopup::FontPicker, font_resp.rect);
                    app.font_search.clear();
                }
                if !app.ribbon_font_size_editing {
                    let synced = crate::app::format_font_size_compact(cur_style.font_size);
                    if app.ribbon_font_size_text != synced {
                        app.ribbon_font_size_text = synced;
                    }
                }
                let mut sz_commit = false;
                let mut sz_toggle_rect = Rect::NOTHING;
                let mut sz_toggle_clicked = false;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    let frame_resp = egui::Frame::new()
                        .fill(pal.input_bg)
                        .stroke(Stroke::new(
                            1.0_f32,
                            if app.ribbon_font_size_editing || app.active_popup == ActivePopup::FontSizePicker {
                                pal.word_blue_bright
                            } else {
                                pal.input_border
                            },
                        ))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(egui::Margin::symmetric(0, 0))
                        .show(ui, |ui| {
                            ui.set_height(24.0);
                            ui.horizontal_centered(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::ZERO;
                                let te_resp = ui.add_sized(
                                    Vec2::new(34.0, 22.0),
                                    egui::TextEdit::singleline(&mut app.ribbon_font_size_text)
                                        .id(egui::Id::new("anvilwrite_ribbon_font_size_edit"))
                                        .frame(false)
                                        .horizontal_align(egui::Align::Center)
                                        .font(regular_font(11.0))
                                        .text_color(pal.text_primary),
                                );
                                if te_resp.gained_focus() {
                                    app.ribbon_font_size_editing = true;
                                }
                                if te_resp.has_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                {
                                    sz_commit = true;
                                    app.ribbon_font_size_editing = false;
                                } else if te_resp.lost_focus() {
                                    if app.ribbon_font_size_editing {
                                        sz_commit = true;
                                    }
                                    app.ribbon_font_size_editing = false;
                                }
                                let (ar, aresp) =
                                    ui.allocate_exact_size(Vec2::new(16.0, 22.0), Sense::click());
                                if aresp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    ui.painter().rect_filled(ar, CornerRadius::same(3), pal.btn_hover_bg);
                                }
                                paint_chevron_down(ui.painter(), ar.center(), pal.text_muted);
                                if aresp.on_hover_text("Hazır yazı tipi boyutları (8–72)").clicked() {
                                    sz_toggle_clicked = true;
                                }
                            });
                        });
                    sz_toggle_rect = frame_resp.response.rect;
                });
                if sz_commit {
                    if app.apply_ribbon_font_size_input().is_none() {
                        app.ribbon_font_size_text =
                            crate::app::format_font_size_compact(cur_style.font_size);
                    }
                }
                if sz_toggle_clicked {
                    toggle_popup(app, ActivePopup::FontSizePicker, sz_toggle_rect);
                }
                if fmt_toggle_btn(ui, pal, "A↑", false, "Yazı Tipi Boyutunu Büyüt").clicked() {
                    let next = (cur_style.font_size + 1.0).min(144.0);
                    app.mutate_active_paragraph_style(|st| st.font_size = next);
                }
                if fmt_toggle_btn(ui, pal, "A↓", false, "Yazı Tipi Boyutunu Küçült").clicked() {
                    let next = (cur_style.font_size - 1.0).max(6.0);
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
                    toggle_popup(app, ActivePopup::CasePicker, case_resp.rect);
                }
                if mini_icon_btn(ui, pal, IconKind::ClearFormat, false, "Tüm Biçimlendirmeyi Temizle").clicked()
                    && app.guard_editable()
                {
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

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(3.0, 0.0);
                if fmt_toggle_btn(ui, pal, "K", cur_style.bold, "Kalın (Ctrl+B)").clicked() {
                    let v = !cur_style.bold;
                    app.mutate_active_paragraph_style(|st| st.bold = v);
                }
                let i_btn = fmt_toggle_btn(ui, pal, "T", cur_style.italic, "İtalik (Ctrl+I)");
                if i_btn.clicked() {
                    let v = !cur_style.italic;
                    app.mutate_active_paragraph_style(|st| st.italic = v);
                }
                let u_btn = fmt_toggle_btn(ui, pal, "A", cur_style.underline, "Altı Çizili (Ctrl+U)");
                let u_col = if cur_style.underline { pal.word_blue_bright } else { pal.text_primary };
                ui.painter().line_segment(
                    [
                        Pos2::new(u_btn.rect.center().x - 5.0, u_btn.rect.max.y - 4.0),
                        Pos2::new(u_btn.rect.center().x + 5.0, u_btn.rect.max.y - 4.0),
                    ],
                    Stroke::new(1.35_f32, u_col),
                );
                if u_btn.clicked() {
                    let v = !cur_style.underline;
                    app.mutate_active_paragraph_style(|st| st.underline = v);
                }
                let s_btn = fmt_toggle_btn(ui, pal, "ab", cur_style.strikethrough, "Üstü Çizili");
                let s_col = if cur_style.strikethrough { pal.word_blue_bright } else { pal.text_primary };
                ui.painter().line_segment(
                    [
                        Pos2::new(s_btn.rect.center().x - 6.5, s_btn.rect.center().y),
                        Pos2::new(s_btn.rect.center().x + 6.5, s_btn.rect.center().y),
                    ],
                    Stroke::new(1.35_f32, s_col),
                );
                if s_btn.clicked() {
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
                let hi_resp = color_swatch_btn(
                    ui,
                    pal,
                    "ab",
                    hi_col,
                    app.active_popup == ActivePopup::HighlightPicker,
                    "Metin Vurgu Rengi",
                );
                if hi_resp.clicked() {
                    toggle_popup(app, ActivePopup::HighlightPicker, hi_resp.rect);
                }
                let txt_col = cur_style
                    .color
                    .map(rgb_to_c32)
                    .unwrap_or(Color32::from_rgb(192, 0, 0));
                let tc_resp = color_swatch_btn(
                    ui,
                    pal,
                    "A",
                    txt_col,
                    app.active_popup == ActivePopup::TextColorPicker,
                    "Yazı Tipi Rengi",
                );
                if tc_resp.clicked() {
                    toggle_popup(app, ActivePopup::TextColorPicker, tc_resp.rect);
                }
            });
        });
    });

    // Paragraf grubu
    let (align, list_kind, cur_p_style) =
        cur_para_meta.unwrap_or((Alignment::Left, ListKind::None, ParagraphStyle::Normal));
    ribbon_group(ui, pal, "Paragraf", &mut rec, |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(3.0, 6.0);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(3.0, 0.0);
                if mini_icon_btn(ui, pal, IconKind::BulletList, list_kind == ListKind::Bullet, "Madde İşaretli Liste").clicked() {
                    app.toggle_active_list(ListKind::Bullet);
                }
                if mini_icon_btn(ui, pal, IconKind::NumberList, list_kind == ListKind::Numbered, "Numaralandırma").clicked() {
                    app.toggle_active_list(ListKind::Numbered);
                }
                if mini_icon_btn(ui, pal, IconKind::IndentDec, false, "Girintiyi Azalt").clicked()
                    && app.guard_editable()
                {
                    if let Some(Block::Paragraph(_)) = app.doc.blocks.get(app.active_block) {
                        app.snapshot_before_edit();
                        if let Some(p) = app.doc.blocks[app.active_block].as_paragraph_mut() {
                            p.indent_left_pt = (p.indent_left_pt - 18.0).max(0.0);
                            p.list_level = p.list_level.saturating_sub(1);
                        }
                    }
                }
                if mini_icon_btn(ui, pal, IconKind::IndentInc, false, "Girintiyi Artır").clicked()
                    && app.guard_editable()
                {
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
                if mini_icon_btn(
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
                if fmt_toggle_btn(ui, pal, "A↓", false, "Paragrafları A'dan Z'ye Sırala").clicked() {
                    app.sort_paragraphs(true);
                }
                if fmt_toggle_btn(ui, pal, "Z↓", false, "Paragrafları Z'den A'ya Sırala").clicked() {
                    app.sort_paragraphs(false);
                }
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(3.0, 0.0);
                if mini_icon_btn(ui, pal, IconKind::AlignLeft, align == Alignment::Left, "Sola Hizala (Ctrl+L)").clicked() {
                    app.set_active_alignment(Alignment::Left);
                }
                if mini_icon_btn(ui, pal, IconKind::AlignCenter, align == Alignment::Center, "Ortala (Ctrl+E)").clicked() {
                    app.set_active_alignment(Alignment::Center);
                }
                if mini_icon_btn(ui, pal, IconKind::AlignRight, align == Alignment::Right, "Sağa Hizala (Ctrl+R)").clicked() {
                    app.set_active_alignment(Alignment::Right);
                }
                if mini_icon_btn(ui, pal, IconKind::AlignJustify, align == Alignment::Justify, "İki Yana Yasla (Ctrl+J)").clicked() {
                    app.set_active_alignment(Alignment::Justify);
                }
                let ls_resp = mini_icon_btn(
                    ui,
                    pal,
                    IconKind::LineSpacing,
                    app.active_popup == ActivePopup::LineSpacingPicker,
                    "Satır ve Paragraf Aralığı",
                );
                if ls_resp.clicked() {
                    toggle_popup(app, ActivePopup::LineSpacingPicker, ls_resp.rect);
                }
                let active_shade = app
                    .doc
                    .blocks
                    .get(app.active_block)
                    .and_then(|b| b.as_paragraph())
                    .and_then(|p| p.shading)
                    .map(|c| Color32::from_rgb(c.r, c.g, c.b))
                    .unwrap_or(Color32::from_rgb(217, 232, 248));
                let sh_resp = color_swatch_btn(
                    ui,
                    pal,
                    "D",
                    active_shade,
                    app.active_popup == ActivePopup::ShadingPicker,
                    "Paragraf Gölgelendirme (Arka Plan Dolgusu)",
                );
                if sh_resp.clicked() {
                    toggle_popup(app, ActivePopup::ShadingPicker, sh_resp.rect);
                }
                let has_bdr = app
                    .doc
                    .blocks
                    .get(app.active_block)
                    .and_then(|b| b.as_paragraph())
                    .map(|p| p.border_bottom)
                    .unwrap_or(false);
                if mini_icon_btn(ui, pal, IconKind::HorizontalRule, has_bdr, "Paragraf Alt Kenarlığı").clicked()
                    && app.guard_editable()
                {
                    if let Some(Block::Paragraph(_)) = app.doc.blocks.get(app.active_block) {
                        app.snapshot_before_edit();
                        if let Some(p) = app.doc.blocks[app.active_block].as_paragraph_mut() {
                            p.border_bottom = !p.border_bottom;
                        }
                    }
                }
            });
        });
    });

    // Stiller grubu (Canlı AaBbCc Bento önizleme kartları + 16 Stilli Galeri + Sağ Tıkla Düzenle!)
    ribbon_group(ui, pal, "Stiller", &mut rec, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);
            let mut apply_style = None;
            let mut edit_style = None;
            for &ps in &[
                ParagraphStyle::Normal,
                ParagraphStyle::Heading1,
                ParagraphStyle::Heading2,
                ParagraphStyle::Heading3,
                ParagraphStyle::Title,
            ] {
                let def = app.doc.resolve_style_def(ps);
                let customized = app.doc.style_overrides.contains_key(&ps);
                let resp = style_preview_card(
                    ui,
                    pal,
                    ps,
                    &def,
                    cur_p_style == ps,
                    customized,
                    Vec2::new(72.0, 58.0),
                );
                if resp.clicked() {
                    apply_style = Some(ps);
                }
                if resp.secondary_clicked() {
                    edit_style = Some(ps);
                }
            }
            if let Some(ps) = apply_style {
                app.apply_paragraph_named_style(ps);
            }
            if let Some(ps) = edit_style {
                app.open_style_editor(ps);
            }

            // Sağ kenar: Tüm 16 Stil Galerisi (vektör aşağı ok) + Aktif Stili Değiştir (vektör kalem)
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(0.0, 4.0);
                let gal_resp = style_strip_icon_btn(
                    ui,
                    pal,
                    false,
                    app.active_popup == ActivePopup::StylesGalleryPicker,
                    "Tüm Stiller Galerisi (16 Stil, Başlık 1–6 canlı önizleme)",
                );
                if gal_resp.clicked() {
                    toggle_popup(app, ActivePopup::StylesGalleryPicker, gal_resp.rect);
                }
                if style_strip_icon_btn(
                    ui,
                    pal,
                    true,
                    app.show_style_editor,
                    "Seçili Stili Değiştir (yazı tipi, renk, boyut, aralık düzenle)",
                )
                .clicked()
                {
                    app.open_style_editor(cur_p_style);
                }
            });
        });
    });

    // Düzenleme grubu
    ribbon_group(ui, pal, "Düzenleme", &mut rec, |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
            if small_row_btn(ui, pal, IconKind::Search, "Bul", app.show_find_replace, 108.0, "Bul (Ctrl+F)").clicked() {
                app.show_find_replace = true;
                app.refresh_search();
            }
            if small_row_btn(ui, pal, IconKind::Replace, "Değiştir", false, 108.0, "Bul ve Değiştir (Ctrl+H)").clicked() {
                app.show_find_replace = true;
                app.refresh_search();
            }
            if small_row_btn(ui, pal, IconKind::Copy, "Tümünü Kopyala", false, 108.0, "Tüm belge içeriğini panoya kopyala").clicked() {
                app.copy_whole_document();
            }
        });
    });
    app.telemetry.ribbon_group_rects.extend(rec);
}

fn draw_insert_ribbon(app: &mut AnvilWriteApp, ui: &mut Ui, pal: &WordPalette) {
    let mut rec = Vec::new();
    ribbon_group(ui, pal, "Tablo ve Görsel", &mut rec, |ui| {
        let t_resp = big_btn(
            ui,
            pal,
            IconKind::Table,
            "Tablo",
            "Ekle",
            app.active_popup == ActivePopup::TablePicker,
            "Belgeye etkileşimli tablo ekle (.docx uyumlu)",
        );
        if t_resp.clicked() {
            toggle_popup(app, ActivePopup::TablePicker, t_resp.rect);
        }
        if big_btn(ui, pal, IconKind::Image, "Resim", "Ekle", false, "PNG/JPG görsel ekle (.docx uyumlu)").clicked() {
            app.insert_image_dialog();
        }
        let dc_on = app
            .doc
            .blocks
            .get(app.active_block)
            .and_then(|b| b.as_paragraph())
            .map(|p| p.drop_cap)
            .unwrap_or(false);
        if big_btn(
            ui,
            pal,
            IconKind::DropCap,
            "Baş Harf",
            "Büyüt",
            dc_on,
            "Paragrafın ilk harfini büyük editoryal baş harf (Drop Cap) yap",
        )
        .clicked()
            && app.guard_editable()
        {
            if let Some(Block::Paragraph(_)) = app.doc.blocks.get(app.active_block) {
                app.snapshot_before_edit();
                if let Some(p) = app.doc.blocks[app.active_block].as_paragraph_mut() {
                    p.drop_cap = !p.drop_cap;
                }
            }
        }
        let cb_resp = big_btn(
            ui,
            pal,
            IconKind::Margins,
            "Metin",
            "Kutusu",
            app.active_popup == ActivePopup::CalloutPicker,
            "Bilgi / İpucu / Uyarı / Özel Metin Kutusu ekle",
        );
        if cb_resp.clicked() {
            toggle_popup(app, ActivePopup::CalloutPicker, cb_resp.rect);
        }
        let ch_resp = big_btn(
            ui,
            pal,
            IconKind::Table,
            "Grafik",
            "Ekle",
            app.active_popup == ActivePopup::ChartPicker,
            "Etkileşimli Sütun / Yatay Çubuk / Çizgi / Pasta Grafik ekle (.docx + .pdf)",
        );
        if ch_resp.clicked() {
            toggle_popup(app, ActivePopup::ChartPicker, ch_resp.rect);
        }
        let eq_resp = big_btn(
            ui,
            pal,
            IconKind::Symbol,
            "Denklem",
            "(LaTeX)",
            app.active_popup == ActivePopup::EquationPicker,
            "Akademik Matematiksel Denklem Düzenleyici (LaTeX + OOXML Math)",
        );
        if eq_resp.clicked() {
            toggle_popup(app, ActivePopup::EquationPicker, eq_resp.rect);
        }
        let sh_resp = big_btn(
            ui,
            pal,
            IconKind::PageSize,
            "Şekiller",
            "Diyagram",
            app.active_popup == ActivePopup::ShapePicker,
            "Vektörel Süreç Kutusu, Karar Baklavası, Akış Oku, Bilgi Şeridi ve 3 Adımlı Süreç ekle",
        );
        if sh_resp.clicked() {
            toggle_popup(app, ActivePopup::ShapePicker, sh_resp.rect);
        }
    });
    ribbon_group(ui, pal, "Sayfalar", &mut rec, |ui| {
        if big_btn(ui, pal, IconKind::Template, "Kapak", "Sayfası", false, "Belge başına kapak sayfası ekle").clicked()
            && app.guard_editable()
        {
            app.snapshot_before_edit();
            let title = app.doc.title.clone();
            let author = app.settings.author_name.clone();
            app.doc
                .insert_cover_page(&title, "AnvilWrite Belgesi", &author);
            app.active_block = 0;
            app.scroll_to_block = Some(0);
            app.status_message = "Kapak sayfası belge başına eklendi.".to_string();
        }
        if big_btn(ui, pal, IconKind::PageBreak, "Sayfa", "Sonu", false, "Yeni sayfa sonu ekle").clicked()
            && app.guard_editable()
        {
            app.snapshot_before_edit();
            let next = app.doc.insert_page_break_after(app.active_block);
            app.active_block = next;
            app.focus_block = Some(next);
            app.status_message = "Sayfa sonu eklendi.".to_string();
        }
        if big_btn(ui, pal, IconKind::HorizontalRule, "Yatay", "Çizgi", false, "Yatay ayırıcı çizgi ekle").clicked()
            && app.guard_editable()
        {
            app.snapshot_before_edit();
            let next = app.doc.insert_horizontal_rule_after(app.active_block);
            app.active_block = next;
            app.focus_block = Some(next);
            app.status_message = "Yatay ayırıcı çizgi eklendi.".to_string();
        }
    });
    ribbon_group(ui, pal, "Üstbilgi ve Altbilgi", &mut rec, |ui| {
        if big_btn(
            ui,
            pal,
            IconKind::HeaderFooter,
            "Üstbilgi",
            "Düzenle",
            app.editing_header,
            "Sayfa üstbilgisini doğrudan kağıt üzerinde düzenle (veya kağıdın üstüne tıklayın)",
        )
        .clicked()
        {
            app.editing_header = !app.editing_header;
            app.editing_footer = false;
        }
        if big_btn(
            ui,
            pal,
            IconKind::HeaderFooter,
            "Altbilgi",
            "Düzenle",
            app.editing_footer,
            "Sayfa altbilgisini doğrudan kağıt üzerinde düzenle (veya kağıdın altına tıklayın)",
        )
        .clicked()
        {
            app.editing_footer = !app.editing_footer;
            app.editing_header = false;
        }
        if big_btn(
            ui,
            pal,
            IconKind::WordCount,
            "Sayfa",
            "Numarası",
            app.doc.page_setup.show_page_numbers,
            "Altbilgide sayfa numarasını aç/kapat",
        )
        .clicked()
            && app.guard_editable()
        {
            app.snapshot_before_edit();
            app.doc.page_setup.show_page_numbers = !app.doc.page_setup.show_page_numbers;
        }
    });
    ribbon_group(ui, pal, "Bağlantılar ve Yorumlar", &mut rec, |ui| {
        if big_btn(ui, pal, IconKind::Hyperlink, "Köprü", "(Ctrl+K)", app.show_hyperlink, "Tıklanabilir web bağlantısı ekle").clicked() {
            app.show_hyperlink = true;
        }
        if big_btn(ui, pal, IconKind::NewDoc, "Yorum", "Ekle", app.show_comment_modal, "Aktif paragrafa yorum ekle").clicked() {
            app.comment_draft.clear();
            app.show_comment_modal = true;
        }
        if big_btn(ui, pal, IconKind::Calendar, "Tarih ve", "Saat", false, "Güncel tarih ve saati ekle").clicked() {
            app.insert_current_date_time();
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
            let sn_resp = small_row_btn(
                ui,
                pal,
                IconKind::Template,
                "Hızlı Parçalar",
                app.active_popup == ActivePopup::SnippetsPicker,
                138.0,
                "Hazır metin parçacıkları (/imza, /adres, /gizli, /tarih)",
            );
            if sn_resp.clicked() {
                toggle_popup(app, ActivePopup::SnippetsPicker, sn_resp.rect);
            }
            if small_row_btn(
                ui,
                pal,
                IconKind::Table,
                "AnvilGrid Tablosu",
                false,
                138.0,
                "AnvilGrid köprüsünden canlı bağlı tablo ekle",
            )
            .clicked()
            {
                let _ = app.import_anvilgrid_bridge_table();
            }
            let s_resp = small_row_btn(
                ui,
                pal,
                IconKind::Symbol,
                "Özel Simge",
                app.active_popup == ActivePopup::SymbolPicker,
                138.0,
                "₺, €, ©, ®, ±, → vb. özel karakter ekle",
            );
            if s_resp.clicked() {
                toggle_popup(app, ActivePopup::SymbolPicker, s_resp.rect);
            }
        });
    });
    app.telemetry.ribbon_group_rects.extend(rec);
}

fn draw_design_ribbon(app: &mut AnvilWriteApp, ui: &mut Ui, pal: &WordPalette) {
    let mut rec = Vec::new();
    ribbon_group(ui, pal, "Belge Biçimlendirme", &mut rec, |ui| {
        let th_resp = big_btn(
            ui,
            pal,
            IconKind::Theme,
            "Temalar",
            app.settings.theme.short_label_tr(),
            app.active_popup == ActivePopup::DocThemePicker,
            "Anvil Forge arayüz temasını seç (5 ortak tema)",
        );
        if th_resp.clicked() {
            toggle_popup(app, ActivePopup::DocThemePicker, th_resp.rect);
        }
        let fs_resp = big_btn(
            ui,
            pal,
            IconKind::NewDoc,
            "Yazı Tipi",
            "Seti",
            app.active_popup == ActivePopup::DocFontSetPicker,
            "Tüm belge için uyumlu yazı tipi setini tek tıkla uygula (Aptos / Calibri / Times / Georgia)",
        );
        if fs_resp.clicked() {
            toggle_popup(app, ActivePopup::DocFontSetPicker, fs_resp.rect);
        }
        let sp_resp = big_btn(
            ui,
            pal,
            IconKind::LineSpacing,
            "Paragraf",
            "Aralığı",
            app.active_popup == ActivePopup::DocSpacingPicker,
            "Tüm belgenin satır ve paragraf aralığını tek tıkla ayarla (Sıkı / Normal / Akademik 1.5 / APA 2.0)",
        );
        if sp_resp.clicked() {
            toggle_popup(app, ActivePopup::DocSpacingPicker, sp_resp.rect);
        }
    });
    ribbon_group(ui, pal, "Belge Stil Setleri", &mut rec, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);
            let mut picked_set = None;
            for &set in DocumentStyleSet::ALL {
                let active = app.active_style_set == Some(set);
                if style_set_preview_card(ui, pal, set, active).clicked() {
                    picked_set = Some(set);
                }
            }
            if let Some(set) = picked_set {
                app.apply_document_style_set(set);
            }
        });
    });
    ribbon_group(ui, pal, "Sayfa Arka Planı", &mut rec, |ui| {
        if big_btn(
            ui,
            pal,
            IconKind::HeaderFooter,
            "Filigran",
            "",
            app.doc.page_setup.watermark.is_some(),
            "TASLAK / GİZLİ / ÖRNEK veya özel filigran",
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
        let pc_resp = big_btn(
            ui,
            pal,
            IconKind::Theme,
            "Sayfa",
            "Rengi",
            app.doc.page_setup.page_color.is_some(),
            "Sayfa kağıt arka plan rengini seç",
        );
        if pc_resp.clicked() {
            toggle_popup(app, ActivePopup::PageColorPicker, pc_resp.rect);
        }
        let pb_resp = big_btn(
            ui,
            pal,
            IconKind::Margins,
            "Sayfa",
            "Kenarlığı",
            app.doc.page_setup.page_border != PageBorderStyle::None,
            "Sayfa çerçevesi stili ve rengi",
        );
        if pb_resp.clicked() {
            toggle_popup(app, ActivePopup::PageBorderPicker, pb_resp.rect);
        }
        if big_btn(ui, pal, IconKind::Template, "Kapak", "Sayfası", false, "Belge başına kapak sayfası ekle").clicked()
            && app.guard_editable()
        {
            app.snapshot_before_edit();
            let title = app.doc.title.clone();
            let author = app.settings.author_name.clone();
            app.doc
                .insert_cover_page(&title, "AnvilWrite Belgesi", &author);
            app.active_block = 0;
            app.scroll_to_block = Some(0);
            app.status_message = "Kapak sayfası belge başına eklendi.".to_string();
        }
    });
    app.telemetry.ribbon_group_rects.extend(rec);
}

fn draw_layout_ribbon(app: &mut AnvilWriteApp, ui: &mut Ui, pal: &WordPalette) {
    let mut rec = Vec::new();
    ribbon_group(ui, pal, "Sayfa Yapısı", &mut rec, |ui| {
        let m_lbl = format!("({})", app.doc.page_setup.margins.preset_label());
        let m_resp = big_btn(
            ui,
            pal,
            IconKind::Margins,
            "Kenarlar",
            &m_lbl,
            app.active_popup == ActivePopup::MarginsPicker,
            "Sayfa kenar boşlukları",
        );
        if m_resp.clicked() {
            toggle_popup(app, ActivePopup::MarginsPicker, m_resp.rect);
        }
        let o_lbl = format!("({})", app.doc.page_setup.orientation.label_tr());
        if big_btn(ui, pal, IconKind::Orientation, "Yön", &o_lbl, false, "Dikey / Yatay sayfa yönü").clicked()
            && app.guard_editable()
        {
            app.snapshot_before_edit();
            app.doc.page_setup.orientation = match app.doc.page_setup.orientation {
                Orientation::Portrait => Orientation::Landscape,
                Orientation::Landscape => Orientation::Portrait,
            };
        }
        if big_btn(
            ui,
            pal,
            IconKind::NumberList,
            "Satır",
            "Numaraları",
            app.doc.page_setup.show_line_numbers,
            "Sol sayfa kenarında satır / paragraf numaralarını göster",
        )
        .clicked()
            && app.guard_editable()
        {
            app.snapshot_before_edit();
            app.doc.page_setup.show_line_numbers = !app.doc.page_setup.show_line_numbers;
        }
        let s_lbl = format!("({:?})", app.doc.page_setup.size);
        let s_resp = big_btn(
            ui,
            pal,
            IconKind::PageSize,
            "Boyut",
            &s_lbl,
            app.active_popup == ActivePopup::PageSizePicker,
            "A4 / Letter / A5 / Legal sayfa boyutu",
        );
        if s_resp.clicked() {
            toggle_popup(app, ActivePopup::PageSizePicker, s_resp.rect);
        }
    });
    ribbon_group(ui, pal, "Sütunlar", &mut rec, |ui| {
        let cur_col_brk = app
            .doc
            .blocks
            .get(app.active_block)
            .and_then(|b| b.as_paragraph())
            .map(|p| p.column_break_before)
            .unwrap_or(false);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for (lbl, cols) in [("1", 1u8), ("2", 2u8), ("3", 3u8)] {
                    let active = app.doc.page_setup.columns == cols;
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(30.0, 20.0), Sense::click());
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if active {
                        paint_active_plate(ui.painter(), r, pal, 4);
                    } else if resp.hovered() {
                        paint_hover_plate(ui.painter(), r, pal, 4);
                    } else {
                        ui.painter().rect_filled(r, CornerRadius::same(4), pal.input_bg);
                        ui.painter().rect_stroke(
                            r,
                            CornerRadius::same(4),
                            Stroke::new(1.0_f32, pal.ribbon_border),
                            egui::StrokeKind::Inside,
                        );
                    }
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        lbl,
                        bold_font(11.0),
                        if active { pal.word_blue_bright } else { pal.text_primary },
                    );
                    if resp.on_hover_text(format!("{} Sütunlu Canlı Düzen", cols)).clicked()
                        && app.guard_editable()
                    {
                        app.snapshot_before_edit();
                        app.doc.page_setup.columns = cols;
                        app.status_message = format!("Sayfa düzeni {} sütun olarak ayarlandı.", cols);
                    }
                }
            });
            if small_row_btn(
                ui,
                pal,
                IconKind::PageBreak,
                "Sütun Sonu",
                cur_col_brk,
                96.0,
                "Aktif paragrafı sonraki sütunun başına taşı (column_break_before)",
            )
            .clicked()
            {
                app.toggle_active_column_break();
            }
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Aralık:").font(regular_font(10.0)).color(pal.text_muted));
                let mut gap = app.doc.page_setup.column_gap_mm;
                if ui
                    .add(
                        egui::DragValue::new(&mut gap)
                            .range(2.0..=30.0)
                            .speed(0.5)
                            .suffix(" mm"),
                    )
                    .changed()
                    && app.guard_editable()
                {
                    app.snapshot_before_edit();
                    app.doc.page_setup.column_gap_mm = gap.clamp(2.0, 30.0);
                }
            });
        });
    });
    ribbon_group(ui, pal, "Paragraf Girinti ve Aralığı", &mut rec, |ui| {
        if let Some(p) = app
            .doc
            .blocks
            .get(app.active_block)
            .and_then(|b| b.as_paragraph())
        {
            let mut indent_l = p.indent_left_pt;
            let mut first_l = p.first_line_indent_pt;
            let mut before = p.space_before_pt;
            let mut after = p.space_after_pt;
            let mut changed = false;
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Sol (pt):").font(regular_font(11.0)));
                    changed |= ui
                        .add(egui::DragValue::new(&mut indent_l).range(0.0..=180.0).speed(1.0))
                        .changed();
                    ui.label(egui::RichText::new("Önce (pt):").font(regular_font(11.0)));
                    changed |= ui
                        .add(egui::DragValue::new(&mut before).range(0.0..=72.0).speed(1.0))
                        .changed();
                });
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("İlk (pt):").font(regular_font(11.0)));
                    changed |= ui
                        .add(egui::DragValue::new(&mut first_l).range(0.0..=120.0).speed(1.0))
                        .changed();
                    ui.label(egui::RichText::new("Sonra (pt):").font(regular_font(11.0)));
                    changed |= ui
                        .add(egui::DragValue::new(&mut after).range(0.0..=72.0).speed(1.0))
                        .changed();
                });
            });
            if changed && app.guard_editable() {
                app.snapshot_before_edit();
                if let Some(pm) = app.doc.blocks[app.active_block].as_paragraph_mut() {
                    pm.indent_left_pt = indent_l;
                    pm.first_line_indent_pt = first_l;
                    pm.space_before_pt = before;
                    pm.space_after_pt = after;
                }
            }
        }
    });
    ribbon_group(ui, pal, "Tablo Araçları", &mut rec, |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
            if small_row_btn(
                ui,
                pal,
                IconKind::Table,
                "Metni Tabloya Çevir",
                false,
                148.0,
                "Aktif paragraf(lar)ı sekme, ';', ',' veya '|' ayırıcısına göre tabloya dönüştür",
            )
            .clicked()
            {
                app.convert_active_paragraph_to_table();
            }
            if small_row_btn(
                ui,
                pal,
                IconKind::ClearFormat,
                "Tabloyu Metne Çevir",
                false,
                148.0,
                "Seçili tabloyu sekmeyle ayrılmış temiz paragraflara dönüştür",
            )
            .clicked()
            {
                app.convert_active_table_to_text("\t");
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if small_row_btn(
                    ui,
                    pal,
                    IconKind::Replace,
                    "Sırala A→Z",
                    false,
                    72.0,
                    "Seçili tablo sütununu artan (sayısal / Türkçe A→Z) sırala",
                )
                .clicked()
                {
                    app.sort_active_table_column(true);
                }
                if small_row_btn(
                    ui,
                    pal,
                    IconKind::Replace,
                    "Sırala Z→A",
                    false,
                    72.0,
                    "Seçili tablo sütununu azalan (sayısal / Türkçe Z→A) sırala",
                )
                .clicked()
                {
                    app.sort_active_table_column(false);
                }
            });
        });
    });
    app.telemetry.ribbon_group_rects.extend(rec);
}

fn draw_references_ribbon(app: &mut AnvilWriteApp, ui: &mut Ui, pal: &WordPalette) {
    let mut rec = Vec::new();
    ribbon_group(ui, pal, "İçindekiler", &mut rec, |ui| {
        if big_btn(
            ui,
            pal,
            IconKind::Template,
            "İçindekiler",
            "Güncelle",
            false,
            "Başlık 1–4'ten gerçek sayfa numaralı İçindekiler tablosu üret veya güncelle",
        )
        .clicked()
            && app.guard_editable()
        {
            app.snapshot_before_edit();
            let n = app.doc.insert_or_update_toc();
            app.status_message = format!(
                "İçindekiler tablosu güncellendi ({} başlık — gerçek sayfa numaralarıyla).",
                n
            );
        }
        if big_btn(
            ui,
            pal,
            IconKind::NumberList,
            "Başlık No",
            if app.doc.auto_number_headings { "1. / 1.1." } else { "Kapalı" },
            app.doc.auto_number_headings,
            "Akademik otomatik başlık numaralandırmayı (1., 1.1., 1.1.1.) aç/kapat",
        )
        .clicked()
            && app.guard_editable()
        {
            app.snapshot_before_edit();
            app.doc.auto_number_headings = !app.doc.auto_number_headings;
            app.status_message = if app.doc.auto_number_headings {
                "Otomatik akademik başlık numaralandırma (1. / 1.1.) açıldı.".to_string()
            } else {
                "Otomatik başlık numaralandırma kapatıldı.".to_string()
            };
        }
        if big_btn(
            ui,
            pal,
            IconKind::NavPane,
            "Gezinti",
            "Bölmesi",
            app.settings.show_navigation_pane,
            "Sol Gezinti Bölmesinde başlık haritası ve sayfa numaralarını aç/kapat",
        )
        .clicked()
        {
            app.settings.show_navigation_pane = !app.settings.show_navigation_pane;
            app.settings.save();
        }
    });
    ribbon_group(ui, pal, "Dipnot ve Dizinler", &mut rec, |ui| {
        if big_btn(
            ui,
            pal,
            IconKind::WordCount,
            "Dipnot",
            "Ekle",
            app.show_footnote_modal,
            "Sayfa altına numaralı akademik dipnot ekle",
        )
        .clicked()
        {
            app.footnote_draft.clear();
            app.show_footnote_modal = true;
        }
        if big_btn(
            ui,
            pal,
            IconKind::NewDoc,
            "Sonnot",
            "Ekle",
            app.show_endnote_modal,
            "Belge sonuna Roma rakamlı ([i], [ii]) sonnot ekle",
        )
        .clicked()
        {
            app.endnote_draft.clear();
            app.show_endnote_modal = true;
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
            if small_row_btn(ui, pal, IconKind::Table, "Tablolar Listesi", false, 114.0, "Gerçek sayfa numaralı TABLOLAR LİSTESİ üret").clicked()
                && app.guard_editable()
            {
                app.snapshot_before_edit();
                let n = app.doc.insert_or_update_list_of_tables();
                app.status_message = format!("Tablolar Listesi güncellendi ({} tablo).", n);
            }
            if small_row_btn(ui, pal, IconKind::Image, "Şekiller Dizini", false, 114.0, "Tıklanabilir ŞEKİLLER VE TABLOLAR DİZİNİ oluştur").clicked()
                && app.guard_editable()
            {
                app.snapshot_before_edit();
                let insert_pos = app.active_block.min(app.doc.blocks.len());
                let n = app.doc.generate_table_of_figures(insert_pos);
                app.status_message = format!("Şekiller ve Tablolar Dizini oluşturuldu ({} öğe).", n);
            }
            if small_row_btn(ui, pal, IconKind::Hyperlink, "Çapraz Başvuru", app.show_cross_ref_modal, 114.0, "Başlık, Tablo veya Şekle sayfa numaralı çapraz başvuru ekle").clicked() {
                app.show_cross_ref_modal = true;
            }
        });
    });
    ribbon_group(ui, pal, "Alıntılar ve Kaynakça", &mut rec, |ui| {
        if big_btn(
            ui,
            pal,
            IconKind::NewDoc,
            "Alıntı &",
            "Kaynaklar",
            app.show_citation_modal,
            "Akademik kaynak ekle ve metin içi atıf ((Yazar, Yıl) / [1]) yerleştir",
        )
        .clicked()
        {
            app.show_citation_modal = true;
        }
        if big_btn(
            ui,
            pal,
            IconKind::Template,
            "Kaynakça",
            "Oluştur",
            false,
            "Eklenen kaynaklardan APA 7 / IEEE uyumlu otomatik KAYNAKÇA oluştur veya güncelle",
        )
        .clicked()
            && app.guard_editable()
        {
            app.snapshot_before_edit();
            let n = app.doc.insert_or_update_bibliography();
            app.status_message = if n == 0 {
                "Kaynakça için önce 'Alıntı & Kaynaklar'dan kaynak ekleyin.".to_string()
            } else {
                format!(
                    "Kaynakça ({}) güncellendi ({} kaynak).",
                    app.doc.citation_style.label_tr(),
                    n
                )
            };
        }
        let style_lbl = match app.doc.citation_style {
            CitationStyle::Apa7 => "APA 7",
            CitationStyle::Ieee => "IEEE",
        };
        if big_btn(
            ui,
            pal,
            IconKind::Settings,
            "Atıf Stili:",
            style_lbl,
            true,
            "APA 7 (Yazar, Yıl) ve IEEE [1] akademik atıf stilleri arasında geçiş yap",
        )
        .clicked()
            && app.guard_editable()
        {
            app.snapshot_before_edit();
            let next_style = match app.doc.citation_style {
                CitationStyle::Apa7 => CitationStyle::Ieee,
                CitationStyle::Ieee => CitationStyle::Apa7,
            };
            let (in_n, bib_n) = app.doc.set_citation_style_and_update(next_style);
            app.status_message = format!(
                "Atıf stili {} — {} metin içi atıf ve {} kaynakça güncellendi.",
                next_style.label_tr(),
                in_n,
                bib_n
            );
        }
    });
    ribbon_group(ui, pal, "Başlık Stilleri (Önizlemeli) ve Yer İşareti", &mut rec, |ui| {
        let cur_p_style = app
            .doc
            .blocks
            .get(app.active_block)
            .and_then(|b| b.as_paragraph())
            .map(|p| p.style)
            .unwrap_or(ParagraphStyle::Normal);
        if big_btn(
            ui,
            pal,
            IconKind::Hyperlink,
            "Yer",
            "İşareti",
            app.show_bookmark_modal,
            "Belge içi yer işareti (Bookmark) ekle",
        )
        .clicked()
        {
            app.bookmark_draft.clear();
            app.show_bookmark_modal = true;
        }
        let mut apply_h = None;
        let mut edit_h = None;
        for &ps in &[
            ParagraphStyle::Heading1,
            ParagraphStyle::Heading2,
            ParagraphStyle::Heading3,
        ] {
            let def = app.doc.resolve_style_def(ps);
            let customized = app.doc.style_overrides.contains_key(&ps);
            let resp = style_preview_card(
                ui,
                pal,
                ps,
                &def,
                cur_p_style == ps,
                customized,
                Vec2::new(72.0, 58.0),
            );
            if resp.clicked() {
                apply_h = Some(ps);
            }
            if resp.secondary_clicked() {
                edit_h = Some(ps);
            }
        }
        if let Some(ps) = apply_h {
            app.apply_paragraph_named_style(ps);
        }
        if let Some(ps) = edit_h {
            app.open_style_editor(ps);
        }
        let all_h_resp = big_btn(
            ui,
            pal,
            IconKind::Template,
            "Başlıklar",
            "1–6 & Düzenle",
            app.active_popup == ActivePopup::StylesGalleryPicker,
            "Başlık 1–6 ve tüm 16 stilin canlı önizleme galerisini aç veya stilleri düzenle",
        );
        if all_h_resp.clicked() {
            toggle_popup(app, ActivePopup::StylesGalleryPicker, all_h_resp.rect);
        }
    });
    app.telemetry.ribbon_group_rects.extend(rec);
}

fn draw_review_ribbon(app: &mut AnvilWriteApp, ui: &mut Ui, pal: &WordPalette) {
    let mut rec = Vec::new();
    ribbon_group(ui, pal, "Yorumlar", &mut rec, |ui| {
        if big_btn(ui, pal, IconKind::NewDoc, "Yeni", "Yorum", app.show_comment_modal, "Aktif paragrafa yorum ekle (.docx comments.xml)").clicked() {
            app.comment_draft.clear();
            app.show_comment_modal = true;
        }
        let cnt_lbl = format!("({})", app.doc.comments.len() + app.doc.tracked_changes.len());
        if big_btn(ui, pal, IconKind::NavPane, "Panel", &cnt_lbl, app.show_review_panel, "Gözden Geçir yan panelini aç/kapat").clicked() {
            app.show_review_panel = !app.show_review_panel;
        }
    });
    ribbon_group(ui, pal, "Değişiklikleri İzle", &mut rec, |ui| {
        if big_btn(
            ui,
            pal,
            IconKind::Replace,
            "İzleme:",
            if app.doc.track_changes_enabled { "AÇIK" } else { "Kapalı" },
            app.doc.track_changes_enabled,
            "Metin değişikliklerini izlemeyi aç/kapat (Ctrl+Shift+E)",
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
            ui.spacing_mut().item_spacing = Vec2::new(2.0, 4.0);
            ui.add_space(6.0);
            if small_row_btn(ui, pal, IconKind::Save, "Tümünü Kabul Et", false, 128.0, "İzlenen tüm değişiklikleri onayla").clicked()
                && app.guard_editable()
            {
                app.snapshot_before_edit();
                app.doc.accept_all_tracked_changes();
                app.status_message = "Tüm izlenen değişiklikler kabul edildi.".to_string();
            }
            if small_row_btn(ui, pal, IconKind::Undo, "Tümünü Reddet", false, 128.0, "İzlenen tüm değişiklikleri geri al").clicked()
                && app.guard_editable()
            {
                app.snapshot_before_edit();
                app.doc.reject_all_tracked_changes();
                app.status_message = "Tüm izlenen değişiklikler geri alındı.".to_string();
            }
        });
    });
    ribbon_group(ui, pal, "Yazım ve Mektup Birleştirme", &mut rec, |ui| {
        if big_btn(
            ui,
            pal,
            IconKind::Search,
            "Yazım",
            "Denetimi",
            app.show_spellcheck_modal,
            "Türkçe & İngilizce Yazım Denetimi ve Düzeltme Önerileri (F7)",
        )
        .clicked()
        {
            app.run_spellcheck_and_open();
        }
        if big_btn(
            ui,
            pal,
            IconKind::Replace,
            "Canlı",
            "Yazım",
            app.live_spellcheck,
            "Canlı Yazım Denetimi — Hatalı sözcüklerin altında kırmızı dalgalı çizgi göster",
        )
        .clicked()
        {
            app.live_spellcheck = !app.live_spellcheck;
            app.settings.live_spellcheck = app.live_spellcheck;
            app.settings.save();
            app.status_message = if app.live_spellcheck {
                "Canlı Yazım Denetimi açıldı.".to_string()
            } else {
                "Canlı Yazım Denetimi kapatıldı.".to_string()
            };
        }
        if big_btn(
            ui,
            pal,
            IconKind::Template,
            "Mektup",
            "Birleştir",
            app.show_mail_merge_modal,
            "Postalar / Adres Mektup Birleştirme (CSV veri kaynağı ile toplu belge üret)",
        )
        .clicked()
        {
            app.show_mail_merge_modal = true;
        }
        if big_btn(
            ui,
            pal,
            IconKind::Settings,
            "Belgeyi",
            if app.doc.read_only { "Kilidi Aç" } else { "Koru" },
            app.doc.read_only,
            "Salt Okunur belge korumasını aç/kapat",
        )
        .clicked()
        {
            app.doc.read_only = !app.doc.read_only;
            app.status_message = if app.doc.read_only {
                "Belge Salt Okunur olarak koruma altına alındı.".to_string()
            } else {
                "Salt Okunur koruma kaldırıldı.".to_string()
            };
        }
    });
    ribbon_group(ui, pal, "Karşılaştır ve Temizlik", &mut rec, |ui| {
        if big_btn(ui, pal, IconKind::OpenFolder, "Belge", "Karşılaştır", app.show_diff_modal, "İki belge arasındaki farkları göster (Diff)").clicked() {
            app.compare_with_file_dialog();
        }
        if big_btn(
            ui,
            pal,
            IconKind::Undo,
            "Sürüm",
            "Geçmişi",
            app.show_versions_modal,
            "Belge anlık görüntülerini yönet, canlı farkları incele ve tek tıkla geri dön",
        )
        .clicked()
        {
            app.open_versions_modal();
        }
        if big_btn(
            ui,
            pal,
            IconKind::ClearFormat,
            "Belgeyi",
            "Temizle",
            app.show_typography_cleaner_modal,
            "Akıllı Belge & Tipografi Temizleyici (çoklu boşluk, tırnak, uzun çizgi, boş paragraf)",
        )
        .clicked()
        {
            app.show_typography_cleaner_modal = true;
        }
        if big_btn(ui, pal, IconKind::WordCount, "Belge", "İstatistikleri", app.show_word_count, "Sözcük sayımı, Ateşman okunabilirlik skoru ve en sık sözcükler").clicked() {
            app.show_word_count = true;
        }
        let case_resp = big_btn(
            ui,
            pal,
            IconKind::Replace,
            "Harf",
            "Dönüştür",
            app.active_popup == ActivePopup::CasePicker,
            "Türkçe Büyük/Küçük Harf ve Başlık Düzeni (Shift+F3)",
        );
        if case_resp.clicked() {
            toggle_popup(app, ActivePopup::CasePicker, case_resp.rect);
        }
    });
    app.telemetry.ribbon_group_rects.extend(rec);
}

fn draw_view_ribbon(app: &mut AnvilWriteApp, ui: &mut Ui, pal: &WordPalette) {
    let mut rec = Vec::new();
    ribbon_group(ui, pal, "Belge Görünümleri", &mut rec, |ui| {
        if big_btn(ui, pal, IconKind::NewDoc, "Yazdırma", "Düzeni", app.view_mode == ViewMode::PrintLayout, "Standart çok sayfalı A4 yazdırma düzeni").clicked() {
            app.view_mode = ViewMode::PrintLayout;
        }
        if big_btn(ui, pal, IconKind::Template, "Okuma", "Modu", app.view_mode == ViewMode::ReadMode, "Rahat okuma düzeni").clicked() {
            app.view_mode = ViewMode::ReadMode;
        }
        if big_btn(ui, pal, IconKind::PageSize, "Web", "Düzeni", app.view_mode == ViewMode::WebLayout, "Tam genişlikli akışkan web düzeni").clicked() {
            app.view_mode = ViewMode::WebLayout;
        }
        if big_btn(ui, pal, IconKind::Table, "Yan Yana", "2 Sayfa", app.view_mode == ViewMode::SideBySide, "Geniş ekranda iki sayfayı yan yana görüntüle").clicked() {
            app.view_mode = ViewMode::SideBySide;
        }
        if big_btn(ui, pal, IconKind::PageSize, "Odak Modu", "(F11)", app.focus_mode, "Dikkat dağıtmayan tam sayfa yazım modu (F11)").clicked() {
            app.focus_mode = !app.focus_mode;
        }
        if big_btn(ui, pal, IconKind::Table, "Bölünmüş", "Görünüm", app.split_view, "Aynı belgenin üst ve altını eşzamanlı görüntüle").clicked() {
            app.split_view = !app.split_view;
        }
        if big_btn(ui, pal, IconKind::Theme, "Koyu", "Sayfa", app.settings.dark_page_in_dark_mode, "Koyu temada sayfa kağıdını koyu/beyaz değiştir").clicked() {
            app.settings.dark_page_in_dark_mode = !app.settings.dark_page_in_dark_mode;
            app.settings.save();
        }
    });
    ribbon_group(ui, pal, "Göster", &mut rec, |ui| {
        if big_btn(ui, pal, IconKind::Ruler, "Cetvel", "", app.settings.show_ruler, "Üst santimetre cetvelini göster/gizle").clicked() {
            app.settings.show_ruler = !app.settings.show_ruler;
            app.settings.save();
        }
        if big_btn(ui, pal, IconKind::NavPane, "Gezinti", "Bölmesi", app.settings.show_navigation_pane, "Başlıklar ve Yer İşaretleri bölmesi").clicked() {
            app.settings.show_navigation_pane = !app.settings.show_navigation_pane;
            app.settings.save();
        }
        if big_btn(ui, pal, IconKind::Pilcrow, "Biçim", "İşaretleri", app.settings.show_formatting_marks, "Paragraf sonu işaretlerini (¶) göster/gizle (Ctrl+Shift+8)").clicked() {
            app.settings.show_formatting_marks = !app.settings.show_formatting_marks;
            app.settings.save();
        }
    });
    ribbon_group(ui, pal, "Yakınlaştır", &mut rec, |ui| {
        let cur_pct = format!("{}%", (app.zoom * 100.0).round() as i32);
        let z_resp = big_btn(
            ui,
            pal,
            IconKind::Search,
            "Yakınlaştır",
            &cur_pct,
            app.active_popup == ActivePopup::ZoomPicker,
            "Sayfa yakınlaştırma oranını seç (Ctrl++ / Ctrl+- / Ctrl+0)",
        );
        if z_resp.clicked() {
            toggle_popup(app, ActivePopup::ZoomPicker, z_resp.rect);
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
            for &(lbl, z) in &[("%100 (Normal)", 1.0_f32), ("%125 Rahat", 1.25_f32), ("%150 Büyük", 1.5_f32)] {
                if small_row_btn(
                    ui,
                    pal,
                    IconKind::PageSize,
                    lbl,
                    (app.zoom - z).abs() < 0.03,
                    104.0,
                    "Yakınlaştırma oranını ayarla",
                )
                .clicked()
                {
                    app.zoom = z;
                }
            }
        });
    });
    app.telemetry.ribbon_group_rects.extend(rec);
}

/// Açılır Ribbon seçici pencereleri (AnvilGrid tarzı `popup_just_opened` + dış tıklama korumalı).
pub fn draw_active_popup(app: &mut AnvilWriteApp, ctx: &egui::Context) {
    if app.active_popup == ActivePopup::None {
        return;
    }
    let pal = app.palette();
    let screen = ctx.screen_rect();
    let popup_id = egui::Id::new("anvilwrite_ribbon_popup");
    let mut close_now = false;

    let area_resp = egui::Area::new(popup_id)
        .order(egui::Order::Foreground)
        .fixed_pos(app.popup_anchor + Vec2::new(0.0, 4.0))
        .constrain_to(screen.shrink(8.0))
        .show(ctx, |ui| {
            Frame::new()
                .fill(pal.ribbon_card_bg)
                .stroke(Stroke::new(1.0_f32, pal.ribbon_border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(8))
                .shadow(egui::Shadow {
                    offset: [0, 4],
                    blur: 14,
                    spread: 0,
                    color: Color32::from_black_alpha(if pal.dark { 130 } else { 42 }),
                })
                .show(ui, |ui| match app.active_popup {
                    ActivePopup::FontPicker => {
                        ui.set_width(272.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut app.font_search)
                                .hint_text(format!(
                                    "Yazı tipi ara ({} kurulu)...",
                                    app.font_mgr.family_names.len()
                                ))
                                .desired_width(256.0),
                        );
                        ui.add_space(4.0);
                        let q = app.font_search.trim().to_lowercase();
                        let cur_font = app.active_paragraph_style().font_family;
                        let names: Vec<String> = app
                            .font_mgr
                            .family_names
                            .iter()
                            .filter(|n| q.is_empty() || n.to_lowercase().contains(&q))
                            .cloned()
                            .collect();
                        let mut picked = None;
                        let mut hovered_font: Option<String> = None;
                        let mut load_budget: usize = 4;
                        if names.is_empty() {
                            ui.label(
                                egui::RichText::new("Eşleşen yazı tipi bulunamadı.")
                                    .font(regular_font(11.5))
                                    .color(pal.text_muted),
                            );
                        } else {
                            egui::ScrollArea::vertical()
                                .id_salt("aw_font_picker_scroll")
                                .max_height(264.0)
                                .auto_shrink([false, false])
                                .show_rows(ui, 26.0, names.len(), |ui, range| {
                                    for idx in range {
                                        let name = &names[idx];
                                        let sel = name.eq_ignore_ascii_case(&cur_font);
                                        let (rect, resp) = ui.allocate_exact_size(
                                            Vec2::new(256.0, 25.0),
                                            Sense::click(),
                                        );
                                        if resp.hovered() {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                            hovered_font = Some(name.clone());
                                        }
                                        if sel {
                                            paint_active_plate(ui.painter(), rect, &pal, 4);
                                        } else if resp.hovered() {
                                            paint_hover_plate(ui.painter(), rect, &pal, 4);
                                        }
                                        let is_sym =
                                            crate::fonts::SystemFontManager::is_symbol_font(name);
                                        let preview_fid = app.font_mgr.resolve_preview_font(
                                            name,
                                            13.5,
                                            &mut load_budget,
                                        );
                                        let label_fid = if is_sym {
                                            regular_font(12.0)
                                        } else {
                                            preview_fid.clone()
                                        };
                                        let left_pad = if sel { 22.0 } else { 8.0 };
                                        if sel {
                                            crate::icons::paint_checkmark(
                                                ui.painter(),
                                                Pos2::new(rect.min.x + 11.0, rect.center().y),
                                                8.0,
                                                pal.word_blue_bright,
                                            );
                                        }
                                        let text_clip = Rect::from_min_max(
                                            Pos2::new(rect.min.x + left_pad, rect.min.y),
                                            Pos2::new(rect.max.x - 42.0, rect.max.y),
                                        );
                                        ui.painter().with_clip_rect(text_clip.intersect(ui.clip_rect())).text(
                                            Pos2::new(rect.min.x + left_pad, rect.center().y),
                                            Align2::LEFT_CENTER,
                                            name,
                                            label_fid,
                                            pal.text_primary,
                                        );
                                        ui.painter().text(
                                            Pos2::new(rect.max.x - 8.0, rect.center().y),
                                            Align2::RIGHT_CENTER,
                                            "Aa",
                                            preview_fid,
                                            pal.text_muted,
                                        );
                                        if resp.clicked() {
                                            picked = Some(name.clone());
                                        }
                                    }
                                });
                        }
                        // Alt canlı önizleme şeridi (üzerine gelinen veya seçili yazı tipi)
                        let preview_name = hovered_font.as_deref().unwrap_or(&cur_font);
                        ui.add_space(5.0);
                        let (pr, _) = ui.allocate_exact_size(Vec2::new(256.0, 46.0), Sense::hover());
                        ui.painter().rect_filled(pr, CornerRadius::same(5), pal.input_bg);
                        ui.painter().rect_stroke(
                            pr,
                            CornerRadius::same(5),
                            Stroke::new(1.0_f32, pal.ribbon_border),
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().text(
                            Pos2::new(pr.min.x + 8.0, pr.min.y + 11.0),
                            Align2::LEFT_CENTER,
                            format!("Önizleme: {}", preview_name),
                            regular_font(9.5),
                            pal.text_muted,
                        );
                        let sample_fid =
                            app.font_mgr.resolve_preview_font(preview_name, 15.0, &mut load_budget);
                        ui.painter().with_clip_rect(pr.shrink2(Vec2::new(6.0, 2.0)).intersect(ui.clip_rect())).text(
                            Pos2::new(pr.min.x + 8.0, pr.min.y + 30.0),
                            Align2::LEFT_CENTER,
                            "AaBbÇçĞğİıÖöŞşÜü 0123",
                            sample_fid,
                            pal.text_primary,
                        );
                        if let Some(f) = picked {
                            app.mutate_active_paragraph_style(|st| st.font_family = f.clone());
                            close_now = true;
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
                            app.ribbon_font_size_text = crate::app::format_font_size_compact(s);
                            close_now = true;
                        }
                    }
                    ActivePopup::TextColorPicker => {
                        ui.label(egui::RichText::new("Yazı Tipi Rengi").font(bold_font(11.5)));
                        ui.add_space(4.0);
                        if ui.button("Otomatik (Varsayılan)").clicked() {
                            app.mutate_active_paragraph_style(|st| st.color = None);
                            close_now = true;
                        }
                        ui.add_space(4.0);
                        if let Some(col) = draw_color_grid(ui) {
                            app.mutate_active_paragraph_style(|st| st.color = Some(col));
                            close_now = true;
                        }
                    }
                    ActivePopup::HighlightPicker => {
                        ui.label(egui::RichText::new("Metin Vurgu Rengi").font(bold_font(11.5)));
                        ui.add_space(4.0);
                        if ui.button("Vurgu Yok").clicked() {
                            app.mutate_active_paragraph_style(|st| st.highlight = None);
                            close_now = true;
                        }
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.set_max_width(180.0);
                            for &(name, col) in HIGHLIGHT_PALETTE {
                                let (r, resp) =
                                    ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                ui.painter().rect_filled(r, CornerRadius::same(4), rgb_to_c32(col));
                                ui.painter().rect_stroke(
                                    r,
                                    CornerRadius::same(4),
                                    Stroke::new(1.0_f32, pal.ribbon_border),
                                    egui::StrokeKind::Inside,
                                );
                                if resp.on_hover_text(name).clicked() {
                                    app.mutate_active_paragraph_style(|st| st.highlight = Some(col));
                                    close_now = true;
                                }
                            }
                        });
                    }
                    ActivePopup::ShadingPicker => {
                        ui.label(egui::RichText::new("Paragraf Gölgelendirme").font(bold_font(11.5)));
                        ui.add_space(4.0);
                        if ui.button("Dolgu Yok").clicked() {
                            if app.guard_editable() {
                                if let Some(Block::Paragraph(_)) = app.doc.blocks.get(app.active_block) {
                                    app.snapshot_before_edit();
                                    if let Some(p) = app.doc.blocks[app.active_block].as_paragraph_mut() {
                                        p.shading = None;
                                    }
                                }
                            }
                            close_now = true;
                        }
                        ui.add_space(4.0);
                        if let Some(col) = draw_color_grid(ui) {
                            if app.guard_editable() {
                                if let Some(Block::Paragraph(_)) = app.doc.blocks.get(app.active_block) {
                                    app.snapshot_before_edit();
                                    if let Some(p) = app.doc.blocks[app.active_block].as_paragraph_mut() {
                                        p.shading = Some(col);
                                    }
                                }
                            }
                            close_now = true;
                        }
                    }
                    ActivePopup::LineSpacingPicker => {
                        ui.label(egui::RichText::new("Satır Aralığı").font(bold_font(11.5)));
                        for &(label, val) in &[
                            ("1.0 (Tek)", 1.0),
                            ("1.15 (Varsayılan)", 1.15),
                            ("1.5", 1.5),
                            ("2.0 (Çift)", 2.0),
                            ("2.5", 2.5),
                        ] {
                            if ui.button(label).clicked() {
                                if app.guard_editable() {
                                    if let Some(Block::Paragraph(_)) = app.doc.blocks.get(app.active_block) {
                                        app.snapshot_before_edit();
                                        if let Some(p) = app.doc.blocks[app.active_block].as_paragraph_mut() {
                                            p.line_spacing = val;
                                        }
                                    }
                                }
                                close_now = true;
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
                                close_now = true;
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
                                if app.guard_editable() {
                                    app.snapshot_before_edit();
                                    app.doc.page_setup.margins = m;
                                }
                                close_now = true;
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
                                if app.guard_editable() {
                                    app.snapshot_before_edit();
                                    app.doc.page_setup.size = sz;
                                }
                                close_now = true;
                            }
                        }
                    }
                    ActivePopup::TablePicker => {
                        ui.label(egui::RichText::new("Tablo Boyutu Seçin").font(bold_font(11.5)));
                        ui.add_space(4.0);
                        let grid_origin = ui.cursor().min;
                        let cell_step = 23.0_f32; // 20px hücre + 3px boşluk
                        let mut hover_rc = (0usize, 0usize);
                        if let Some(pp) = ui.ctx().input(|i| i.pointer.hover_pos()) {
                            let dx = pp.x - grid_origin.x;
                            let dy = pp.y - grid_origin.y;
                            if dx >= 0.0 && dy >= 0.0 {
                                let hc = (dx / cell_step).floor() as usize + 1;
                                let hr = (dy / cell_step).floor() as usize + 1;
                                if hr >= 1 && hr <= 6 && hc >= 1 && hc <= 6 {
                                    hover_rc = (hr, hc);
                                }
                            }
                        }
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
                                    let lit = hover_rc.0 > 0 && r <= hover_rc.0 && c <= hover_rc.1;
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
                        let footer_lbl = if hover_rc.0 > 0 {
                            format!("{} satır × {} sütun", hover_rc.0, hover_rc.1)
                        } else {
                            "Boyut seçmek için üzerine gelin".to_string()
                        };
                        ui.label(
                            egui::RichText::new(footer_lbl)
                                .font(regular_font(10.8))
                                .color(if hover_rc.0 > 0 { pal.word_blue_bright } else { pal.text_muted }),
                        );
                        if let Some((r, c)) = clicked_rc {
                            if app.guard_editable() {
                                app.snapshot_before_edit();
                                let tidx = app.doc.insert_table_after(app.active_block, r, c);
                                app.active_block = tidx;
                                app.status_message = format!("{}×{} tablo eklendi.", r, c);
                            }
                            close_now = true;
                        }
                        ui.separator();
                        if small_row_btn(
                            ui,
                            &pal,
                            IconKind::Table,
                            "Metni Tabloya Çevir",
                            false,
                            138.0,
                            "Aktif paragraftaki ayırıcılı satırları tabloya dönüştür",
                        )
                        .clicked()
                        {
                            app.convert_active_paragraph_to_table();
                            close_now = true;
                        }
                    }
                    ActivePopup::SymbolPicker => {
                        ui.label(egui::RichText::new("Özel Simgeler ve Karakterler").font(bold_font(11.5)));
                        ui.add_space(4.0);
                        const SYMBOLS: &[&str] = &[
                            "₺", "€", "£", "$", "©", "®", "™", "§", "±", "×", "÷", "≤", "≥", "≠",
                            "≈", "∞", "°", "‰", "→", "←", "↑", "↓", "↔", "⇒", "•", "★", "✓", "✗",
                            "…", "—", "«", "»",
                        ];
                        let mut picked = None;
                        for row in SYMBOLS.chunks(8) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                for &sym in row {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(sym).font(bold_font(13.0)),
                                            )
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
                            close_now = true;
                        }
                    }
                    ActivePopup::PageColorPicker => {
                        ui.label(egui::RichText::new("Sayfa Arka Plan Rengi").font(bold_font(11.5)));
                        ui.add_space(4.0);
                        if ui.button("Varsayılan (Beyaz)").clicked() {
                            if app.guard_editable() {
                                app.snapshot_before_edit();
                                app.doc.page_setup.page_color = None;
                            }
                            close_now = true;
                        }
                        ui.add_space(4.0);
                        if let Some(col) = draw_color_grid(ui) {
                            if app.guard_editable() {
                                app.snapshot_before_edit();
                                app.doc.page_setup.page_color = Some(col);
                            }
                            close_now = true;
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
                                if app.guard_editable() {
                                    app.snapshot_before_edit();
                                    app.doc.page_setup.page_border = st;
                                }
                                close_now = true;
                            }
                        }
                        ui.separator();
                        ui.label(egui::RichText::new("Kenarlık Rengi").font(regular_font(10.5)));
                        if let Some(col) = draw_color_grid(ui) {
                            if app.guard_editable() {
                                app.snapshot_before_edit();
                                app.doc.page_setup.page_border_color = col;
                                if app.doc.page_setup.page_border == PageBorderStyle::None {
                                    app.doc.page_setup.page_border = PageBorderStyle::Thin;
                                }
                            }
                            close_now = true;
                        }
                    }
                    ActivePopup::DocThemePicker => {
                        ui.set_width(236.0);
                        ui.label(egui::RichText::new("Arayüz Teması (Anvil Forge)").font(bold_font(11.5)));
                        ui.add_space(4.0);
                        for &mode in crate::theme::ThemeMode::ALL {
                            let active = app.settings.theme == mode;
                            let prev = WordPalette::for_mode(mode);
                            let (r, resp) = ui.allocate_exact_size(Vec2::new(224.0, 30.0), Sense::click());
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if active {
                                paint_active_plate(ui.painter(), r, &pal, 5);
                            } else if resp.hovered() {
                                paint_hover_plate(ui.painter(), r, &pal, 5);
                            }
                            let dot = Rect::from_min_size(Pos2::new(r.min.x + 8.0, r.center().y - 7.0), Vec2::splat(14.0));
                            ui.painter().rect_filled(dot, CornerRadius::same(3), prev.title_bg);
                            ui.painter().rect_stroke(dot, CornerRadius::same(3), Stroke::new(1.0_f32, prev.ribbon_border), egui::StrokeKind::Inside);
                            ui.painter().text(
                                Pos2::new(dot.max.x + 10.0, r.center().y),
                                Align2::LEFT_CENTER,
                                mode.label_tr(),
                                if active { bold_font(11.5) } else { regular_font(11.5) },
                                pal.text_primary,
                            );
                            if resp.clicked() {
                                app.settings.theme = mode;
                                app.settings.save();
                                close_now = true;
                            }
                        }
                    }
                    ActivePopup::DocFontSetPicker => {
                        ui.set_width(268.0);
                        ui.label(egui::RichText::new("Belge Yazı Tipi Seti").font(bold_font(11.5)));
                        ui.add_space(4.0);
                        let mut budget = 6usize;
                        for (title, desc, font) in [
                            ("Modern (Aptos)", "Modern varsayılan gövde fontu", "Aptos"),
                            ("Klasik (Calibri)", "Kurumsal rapor standardı", "Calibri"),
                            ("Akademik (Times New Roman)", "YÖK / APA 7 tez ve makale standardı", "Times New Roman"),
                            ("Modern Ekran (Segoe UI)", "Temiz dijital doküman görünümü", "Segoe UI"),
                            ("Editoryal (Georgia)", "Yüksek okunurluklu serif yazı tipi", "Georgia"),
                        ] {
                            let active = app.doc.default_font.eq_ignore_ascii_case(font);
                            let (r, resp) = ui.allocate_exact_size(Vec2::new(256.0, 44.0), Sense::click());
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if active {
                                paint_active_plate(ui.painter(), r, &pal, 5);
                            } else if resp.hovered() {
                                paint_hover_plate(ui.painter(), r, &pal, 5);
                            }
                            let sample_fid = app.font_mgr.resolve_preview_font(font, 13.5, &mut budget);
                            ui.painter().text(
                                Pos2::new(r.min.x + 8.0, r.min.y + 13.0),
                                Align2::LEFT_CENTER,
                                title,
                                sample_fid.clone(),
                                pal.text_primary,
                            );
                            ui.painter().text(
                                Pos2::new(r.max.x - 8.0, r.min.y + 13.0),
                                Align2::RIGHT_CENTER,
                                "AaBb",
                                sample_fid,
                                pal.word_blue_bright,
                            );
                            ui.painter().text(
                                Pos2::new(r.min.x + 8.0, r.min.y + 31.0),
                                Align2::LEFT_CENTER,
                                desc,
                                regular_font(10.0),
                                pal.text_muted,
                            );
                            if resp.clicked() {
                                if app.guard_editable() {
                                    app.snapshot_before_edit();
                                    app.doc.default_font = font.to_string();
                                    for b in &mut app.doc.blocks {
                                        if let Block::Paragraph(p) = b {
                                            if p.style != ParagraphStyle::Code {
                                                p.apply_style_all(|st| st.font_family = font.to_string());
                                            }
                                        }
                                    }
                                    app.status_message = format!("Belge yazı tipi seti uygulandı: {}", font);
                                }
                                close_now = true;
                            }
                        }
                    }
                    ActivePopup::DocSpacingPicker => {
                        ui.set_width(248.0);
                        ui.label(egui::RichText::new("Belge Paragraf Aralığı").font(bold_font(11.5)));
                        ui.add_space(4.0);
                        for (title, desc, sp, after) in [
                            ("Sıkı (1.0 satır)", "Kompakt düzen — 2 pt paragraf boşluğu", 1.0_f32, 2.0_f32),
                            ("Normal — Standart (1.15 satır)", "Günlük belge varsayılanı — 8 pt boşluk", 1.15_f32, 8.0_f32),
                            ("Akademik / YÖK (1.5 satır)", "Tez ve bilimsel makale standardı — 10 pt", 1.5_f32, 10.0_f32),
                            ("Çift — APA 7 (2.0 satır)", "Uluslararası dergi gönderim formatı — 12 pt", 2.0_f32, 12.0_f32),
                        ] {
                            let (r, resp) = ui.allocate_exact_size(Vec2::new(236.0, 36.0), Sense::click());
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                paint_hover_plate(ui.painter(), r, &pal, 5);
                            }
                            ui.painter().text(
                                Pos2::new(r.min.x + 8.0, r.min.y + 11.0),
                                Align2::LEFT_CENTER,
                                title,
                                bold_font(11.2),
                                pal.text_primary,
                            );
                            ui.painter().text(
                                Pos2::new(r.min.x + 8.0, r.min.y + 26.0),
                                Align2::LEFT_CENTER,
                                desc,
                                regular_font(10.0),
                                pal.text_muted,
                            );
                            if resp.clicked() {
                                app.apply_document_line_spacing(sp, after);
                                close_now = true;
                            }
                        }
                    }
                    ActivePopup::ZoomPicker => {
                        ui.set_width(146.0);
                        ui.label(egui::RichText::new("Yakınlaştırma").font(bold_font(11.5)));
                        ui.add_space(4.0);
                        for &(lbl, z) in &[
                            ("%75 (Genel Bakış)", 0.75_f32),
                            ("%90", 0.9_f32),
                            ("%100 (Gerçek A4)", 1.0_f32),
                            ("%115", 1.15_f32),
                            ("%125 (Rahat)", 1.25_f32),
                            ("%150 (Büyük)", 1.5_f32),
                            ("%200", 2.0_f32),
                        ] {
                            if ui.selectable_label((app.zoom - z).abs() < 0.03, lbl).clicked() {
                                app.zoom = z;
                                close_now = true;
                            }
                        }
                    }
                    ActivePopup::StylesGalleryPicker => {
                        ui.set_width(476.0);
                        let cur_p_style = app
                            .doc
                            .blocks
                            .get(app.active_block)
                            .and_then(|b| b.as_paragraph())
                            .map(|p| p.style)
                            .unwrap_or(ParagraphStyle::Normal);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Stiller Galerisi (16 Stil — Başlık 1–6)")
                                    .font(bold_font(12.0))
                                    .color(pal.text_primary),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    egui::RichText::new("Sol tık: Uygula  •  Sağ tık: Düzenle")
                                        .font(regular_font(10.0))
                                        .color(pal.text_muted),
                                );
                            });
                        });
                        ui.add_space(6.0);

                        let mut apply_ps = None;
                        let mut edit_ps = None;
                        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                            for row in ParagraphStyle::ALL.chunks(4) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                    for &ps in row {
                                        let def = app.doc.resolve_style_def(ps);
                                        let customized = app.doc.style_overrides.contains_key(&ps);
                                        let resp = style_preview_card(
                                            ui,
                                            &pal,
                                            ps,
                                            &def,
                                            cur_p_style == ps,
                                            customized,
                                            Vec2::new(112.0, 62.0),
                                        );
                                        if resp.clicked() {
                                            apply_ps = Some(ps);
                                        }
                                        if resp.secondary_clicked() {
                                            edit_ps = Some(ps);
                                        }
                                    }
                                });
                                ui.add_space(5.0);
                            }
                        });
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if crate::theme::fluent_primary_btn(
                                ui,
                                &pal,
                                &format!("'{}' Stilini Değiştir...", cur_p_style.label_tr()),
                            )
                            .clicked()
                            {
                                edit_ps = Some(cur_p_style);
                            }
                            if crate::theme::fluent_secondary_btn(ui, &pal, "Biçimlendirmeyi Temizle")
                                .clicked()
                            {
                                if app.guard_editable() {
                                    if let Some(Block::Paragraph(_)) = app.doc.blocks.get(app.active_block) {
                                        app.snapshot_before_edit();
                                        let df = app.doc.default_font.clone();
                                        let ds = app.doc.default_font_size;
                                        if let Some(p) = app.doc.blocks[app.active_block].as_paragraph_mut() {
                                            p.clear_formatting(&df, ds);
                                        }
                                    }
                                }
                                close_now = true;
                            }
                        });
                        if let Some(ps) = apply_ps {
                            app.apply_paragraph_named_style(ps);
                            close_now = true;
                        }
                        if let Some(ps) = edit_ps {
                            app.open_style_editor(ps);
                            close_now = true;
                        }
                    }
                    ActivePopup::CalloutPicker => {
                        ui.set_width(228.0);
                        ui.label(egui::RichText::new("Metin / Bilgi Kutusu Ekle").font(bold_font(11.5)));
                        ui.add_space(4.0);
                        for &kind in CalloutKind::ALL {
                            let acc = rgb_to_c32(kind.accent_color());
                            let (r, resp) = ui.allocate_exact_size(Vec2::new(216.0, 28.0), Sense::click());
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                paint_hover_plate(ui.painter(), r, &pal, 4);
                            }
                            let bar = Rect::from_min_size(Pos2::new(r.min.x + 6.0, r.min.y + 5.0), Vec2::new(4.0, 18.0));
                            ui.painter().rect_filled(bar, CornerRadius::same(2), acc);
                            ui.painter().text(
                                Pos2::new(bar.max.x + 10.0, r.center().y),
                                Align2::LEFT_CENTER,
                                kind.label_tr(),
                                bold_font(11.2),
                                pal.text_primary,
                            );
                            if resp.clicked() {
                                if app.guard_editable() {
                                    app.snapshot_before_edit();
                                    let next = app.doc.insert_callout_after(
                                        app.active_block,
                                        kind,
                                        kind.label_tr(),
                                        "Buraya vurgulu bilgi veya açıklama metninizi yazabilirsiniz.",
                                    );
                                    app.active_block = next;
                                    app.status_message = format!("{} eklendi.", kind.label_tr());
                                }
                                close_now = true;
                            }
                        }
                    }
                    ActivePopup::ChartPicker => {
                        ui.set_width(236.0);
                        ui.label(egui::RichText::new("Etkileşimli Grafik Ekle").font(bold_font(11.5)));
                        ui.add_space(4.0);
                        for &kind in ChartKind::ALL {
                            if ui
                                .add_sized(
                                    Vec2::new(222.0, 26.0),
                                    egui::Button::new(format!("{} Ekle", kind.label_tr())),
                                )
                                .clicked()
                            {
                                if app.guard_editable() {
                                    app.snapshot_before_edit();
                                    let next = app.doc.insert_chart_after(app.active_block, kind);
                                    app.active_block = next;
                                    app.status_message = format!("{} eklendi.", kind.label_tr());
                                }
                                close_now = true;
                            }
                        }
                    }
                    ActivePopup::EquationPicker => {
                        ui.set_width(310.0);
                        ui.label(
                            egui::RichText::new("Akademik Denklem Ekle (OOXML Math)")
                                .font(bold_font(11.5)),
                        );
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical().max_height(250.0).show(ui, |ui| {
                            for (title, latex) in EQUATION_PRESETS {
                                let preview = anvilwrite_core::format_latex_to_unicode(latex);
                                let resp = ui.add_sized(
                                    Vec2::new(290.0, 34.0),
                                    egui::Button::new(
                                        egui::RichText::new(format!("{}  —  {}", title, preview))
                                            .font(regular_font(10.8)),
                                    ),
                                );
                                if resp.clicked() {
                                    if app.guard_editable() {
                                        app.snapshot_before_edit();
                                        let next = app.doc.insert_equation_after(
                                            app.active_block,
                                            *latex,
                                            *title,
                                        );
                                        app.active_block = next;
                                        app.status_message = format!("Denklem eklendi: {}", title);
                                    }
                                    close_now = true;
                                }
                            }
                        });
                    }
                    ActivePopup::ShapePicker => {
                        ui.set_width(256.0);
                        ui.label(
                            egui::RichText::new("Vektörel Şekil ve Diyagram Ekle")
                                .font(bold_font(11.5)),
                        );
                        ui.add_space(4.0);
                        for &kind in ShapeKind::ALL {
                            let acc = rgb_to_c32(kind.default_accent());
                            let (r, resp) =
                                ui.allocate_exact_size(Vec2::new(244.0, 34.0), Sense::click());
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                paint_hover_plate(ui.painter(), r, &pal, 5);
                            }
                            let icon_r = Rect::from_min_size(
                                Pos2::new(r.min.x + 8.0, r.center().y - 10.0),
                                Vec2::new(24.0, 20.0),
                            );
                            match kind {
                                ShapeKind::ProcessBox => {
                                    ui.painter().rect_stroke(
                                        icon_r,
                                        CornerRadius::same(3),
                                        Stroke::new(1.5_f32, acc),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                ShapeKind::DecisionDiamond => {
                                    let c = icon_r.center();
                                    ui.painter().add(egui::Shape::closed_line(
                                        vec![
                                            Pos2::new(c.x, icon_r.min.y),
                                            Pos2::new(icon_r.max.x, c.y),
                                            Pos2::new(c.x, icon_r.max.y),
                                            Pos2::new(icon_r.min.x, c.y),
                                        ],
                                        Stroke::new(1.5_f32, acc),
                                    ));
                                }
                                ShapeKind::FlowArrow => {
                                    let cy = icon_r.center().y;
                                    ui.painter().line_segment(
                                        [Pos2::new(icon_r.min.x + 1.0, cy), Pos2::new(icon_r.max.x - 5.0, cy)],
                                        Stroke::new(1.8_f32, acc),
                                    );
                                    ui.painter().add(egui::Shape::convex_polygon(
                                        vec![
                                            Pos2::new(icon_r.max.x, cy),
                                            Pos2::new(icon_r.max.x - 7.0, cy - 5.0),
                                            Pos2::new(icon_r.max.x - 7.0, cy + 5.0),
                                        ],
                                        acc,
                                        Stroke::NONE,
                                    ));
                                }
                                ShapeKind::InfoBanner => {
                                    ui.painter().rect_stroke(
                                        icon_r,
                                        CornerRadius::same(3),
                                        Stroke::new(1.3_f32, acc),
                                        egui::StrokeKind::Inside,
                                    );
                                    ui.painter().rect_filled(
                                        Rect::from_min_size(icon_r.min, Vec2::new(6.0, icon_r.height())),
                                        CornerRadius { nw: 3, sw: 3, ne: 0, se: 0 },
                                        acc,
                                    );
                                }
                                ShapeKind::ProcessSteps3 => {
                                    for i in 0..3 {
                                        let sr = Rect::from_min_size(
                                            Pos2::new(icon_r.min.x + i as f32 * 8.5, icon_r.min.y + 4.0),
                                            Vec2::new(6.5, 12.0),
                                        );
                                        ui.painter().rect_filled(sr, CornerRadius::same(2), acc);
                                    }
                                }
                            }
                            ui.painter().text(
                                Pos2::new(icon_r.max.x + 10.0, r.center().y),
                                Align2::LEFT_CENTER,
                                kind.label_tr(),
                                bold_font(11.2),
                                pal.text_primary,
                            );
                            if resp.clicked() {
                                if app.guard_editable() {
                                    app.snapshot_before_edit();
                                    let next = app.doc.insert_shape_after(app.active_block, kind);
                                    app.active_block = next;
                                    app.status_message = format!("{} eklendi.", kind.label_tr());
                                }
                                close_now = true;
                            }
                        }
                    }
                    ActivePopup::SnippetsPicker => {
                        ui.set_width(300.0);
                        ui.label(
                            egui::RichText::new("Hızlı Parçalar (Metin Parçacıkları)")
                                .font(bold_font(11.5)),
                        );
                        ui.label(
                            egui::RichText::new("Tetikleyiciyi yazıp Boşluk/Tab basarak da otomatik genişletebilirsiniz.")
                                .font(regular_font(9.8))
                                .color(pal.text_muted),
                        );
                        ui.add_space(4.0);
                        let snippets = app.settings.snippets.clone();
                        let mut insert_sn: Option<(String, String)> = None;
                        egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                            for sn in &snippets {
                                let preview = sn.content.replace('\n', " ");
                                let short_prev = truncate_label(&preview, 36);
                                let (r, resp) = ui.allocate_exact_size(
                                    Vec2::new(286.0, 38.0),
                                    Sense::click(),
                                );
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    paint_hover_plate(ui.painter(), r, &pal, 5);
                                }
                                ui.painter().text(
                                    Pos2::new(r.min.x + 8.0, r.min.y + 12.0),
                                    Align2::LEFT_CENTER,
                                    &sn.trigger,
                                    bold_font(11.0),
                                    pal.word_blue_bright,
                                );
                                ui.painter().text(
                                    Pos2::new(r.min.x + 74.0, r.min.y + 12.0),
                                    Align2::LEFT_CENTER,
                                    &sn.title,
                                    bold_font(11.0),
                                    pal.text_primary,
                                );
                                ui.painter().text(
                                    Pos2::new(r.min.x + 8.0, r.min.y + 27.0),
                                    Align2::LEFT_CENTER,
                                    short_prev,
                                    regular_font(9.8),
                                    pal.text_muted,
                                );
                                if resp.clicked() {
                                    insert_sn = Some((sn.content.clone(), sn.title.clone()));
                                }
                            }
                        });
                        if let Some((content, title)) = insert_sn {
                            app.insert_snippet_content(&content, &title);
                            if let Some(edit_id) = app.active_paragraph_edit_id() {
                                if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), edit_id) {
                                    let ccursor = egui::text::CCursor::new(app.active_cursor_char);
                                    state
                                        .cursor
                                        .set_char_range(Some(egui::text::CCursorRange::one(ccursor)));
                                    state.store(ui.ctx(), edit_id);
                                }
                            }
                            close_now = true;
                        }
                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(4.0);
                        if crate::theme::fluent_secondary_btn(ui, &pal, "Hızlı Parçaları Yönet...")
                            .clicked()
                        {
                            app.settings_cat = crate::app::SettingsCategory::Snippets;
                            app.show_settings = true;
                            close_now = true;
                        }
                    }
                    ActivePopup::PasteOptions => {
                        ui.set_min_width(220.0);
                        ui.label(
                            egui::RichText::new("Yapıştırma Seçenekleri")
                                .font(bold_font(11.5))
                                .color(pal.text_primary),
                        );
                        ui.add_space(4.0);
                        let p_btn = ui.add_sized(
                            Vec2::new(216.0, 26.0),
                            egui::Button::new(
                                egui::RichText::new("Panodan Yapıştır (Ctrl+V)")
                                    .font(bold_font(11.0)),
                            ),
                        );
                        if p_btn.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if p_btn.clicked() {
                            app.paste_from_clipboard();
                            close_now = true;
                        }
                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new("Çok satırlı yapıştırma davranışı:")
                                .font(regular_font(10.5))
                                .color(pal.text_muted),
                        );
                        ui.add_space(2.0);
                        let split_on = app.settings.paste_split_lines_as_paragraphs;
                        let r1 = ui.selectable_label(split_on, "Satırları paragraf yap (Önerilen)");
                        if r1.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if r1.clicked() {
                            app.settings.paste_split_lines_as_paragraphs = true;
                            app.settings.save();
                            app.status_message =
                                "Yapıştırma tercihi: Satırları paragraf yap.".to_string();
                            close_now = true;
                        }
                        let r2 = ui.selectable_label(!split_on, "Satır sonlarını koru (Tek paragraf)");
                        if r2.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if r2.clicked() {
                            app.settings.paste_split_lines_as_paragraphs = false;
                            app.settings.save();
                            app.status_message =
                                "Yapıştırma tercihi: Satır sonlarını koru.".to_string();
                            close_now = true;
                        }
                    }
                    ActivePopup::None => {}
                });
        });

    if app.popup_just_opened {
        app.popup_just_opened = false;
    } else if !close_now {
        let trig = app.popup_trigger_rect;
        let clicked_outside = ctx.input(|i| {
            if !i.pointer.any_pressed() {
                return false;
            }
            match i.pointer.interact_pos() {
                Some(pos) => {
                    let in_popup = area_resp.response.rect.contains(pos);
                    let in_trigger = trig.map(|r| r.contains(pos)).unwrap_or(false);
                    !in_popup && !in_trigger
                }
                None => false,
            }
        });
        if clicked_outside {
            close_now = true;
        }
    }

    if close_now {
        app.active_popup = ActivePopup::None;
        app.popup_trigger_rect = None;
    }
}

// ======================= OBSIDIAN / ALABASTER BENTO RIBBON BİLEŞENLERİ =======================

fn hover_border_color(pal: &WordPalette) -> Color32 {
    if pal.dark {
        Color32::from_rgb(52, 65, 92)
    } else {
        Color32::from_rgb(196, 208, 226)
    }
}

fn paint_hover_plate(painter: &egui::Painter, rect: Rect, pal: &WordPalette, radius: u8) {
    painter.rect_filled(rect, CornerRadius::same(radius), pal.btn_hover_bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(1.0_f32, hover_border_color(pal)),
        egui::StrokeKind::Inside,
    );
}

fn paint_active_plate(painter: &egui::Painter, rect: Rect, pal: &WordPalette, radius: u8) {
    painter.rect_filled(rect, CornerRadius::same(radius), pal.accent_pill_fill());
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(1.0_f32, pal.accent_pill_border()),
        egui::StrokeKind::Inside,
    );
}

fn measure_text_width(ui: &Ui, text: &str, font: FontId) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    ui.painter()
        .layout_no_wrap(text.to_string(), font, Color32::WHITE)
        .size()
        .x
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max_chars.saturating_sub(1)).collect::<String>())
    }
}

fn draw_tab_button(
    ui: &mut Ui,
    pal: &WordPalette,
    light_top: bool,
    is_file: bool,
    selected: bool,
    label: &str,
) -> Response {
    let font = if selected || is_file {
        bold_font(12.0)
    } else {
        regular_font(12.0)
    };
    let text_w = measure_text_width(ui, label, font.clone()) + 20.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(text_w.max(48.0), 28.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let painter = ui.painter();

    if is_file {
        // "Dosya" sekmesi her zaman keskin safir kapsül ("sapphire pill")
        let pill_rect = rect.shrink2(Vec2::new(1.0, 2.0));
        let fill = if selected {
            pal.word_blue
        } else if resp.hovered() {
            if pal.dark {
                Color32::from_rgb(79, 146, 250)
            } else {
                Color32::from_rgb(29, 78, 216)
            }
        } else {
            pal.word_blue
        };
        painter.rect_filled(pill_rect, CornerRadius::same(6), fill);
        if selected {
            painter.rect_stroke(
                pill_rect,
                CornerRadius::same(6),
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 90)),
                egui::StrokeKind::Inside,
            );
        }
    } else if selected {
        // Aktif sekme: yükseltilmiş Bento sekme kartı + 2px safir alt gösterge çubuğu
        let tab_r = rect.shrink2(Vec2::new(0.0, 1.0));
        painter.rect_filled(tab_r, CornerRadius::same(7), pal.ribbon_card_bg);
        painter.rect_stroke(
            tab_r,
            CornerRadius::same(7),
            Stroke::new(1.0_f32, pal.ribbon_border),
            egui::StrokeKind::Inside,
        );
        let pill = Rect::from_min_max(
            Pos2::new(tab_r.min.x + 9.0, tab_r.max.y - 2.5),
            Pos2::new(tab_r.max.x - 9.0, tab_r.max.y - 0.5),
        );
        painter.rect_filled(pill, CornerRadius::same(1), pal.word_blue_bright);
    } else if resp.hovered() {
        let hover_bg = if pal.dark || light_top {
            pal.btn_hover_bg
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 34)
        };
        painter.rect_filled(rect.shrink2(Vec2::new(0.0, 2.0)), CornerRadius::same(6), hover_bg);
    }

    let text_col = if is_file {
        Color32::WHITE
    } else if selected {
        pal.text_primary
    } else if pal.dark || light_top {
        if resp.hovered() {
            pal.text_primary
        } else {
            pal.text_muted
        }
    } else {
        Color32::WHITE
    };

    painter.text(
        Pos2::new(rect.center().x.round(), rect.center().y.round()),
        Align2::CENTER_CENTER,
        label,
        font,
        text_col,
    );
    resp
}

fn top_icon_btn(
    ui: &mut Ui,
    kind: IconKind,
    color: Color32,
    accent: Color32,
    tooltip: &str,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(26.0, 24.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        let dark_icon = (color.r() as u16 + color.g() as u16 + color.b() as u16) < 384;
        let hover_fill = if dark_icon {
            Color32::from_rgba_unmultiplied(
                15,
                23,
                42,
                if resp.is_pointer_button_down_on() { 30 } else { 16 },
            )
        } else {
            Color32::from_rgba_unmultiplied(
                255,
                255,
                255,
                if resp.is_pointer_button_down_on() { 44 } else { 26 },
            )
        };
        ui.painter().rect_filled(rect, CornerRadius::same(5), hover_fill);
    }
    paint_icon(ui.painter(), rect.shrink(4.0), kind, color, accent);
    resp.on_hover_text(tooltip)
}

/// AnvilGrid ile birebir şerit grubu: ASLA pencere genişliğine yayılmaz, yalnızca içeriği kadar genişler,
/// grup başlığını alt ortaya piksel-net çizer ve sağa tam boy ince dikey ayırıcı koyar!
fn ribbon_group(
    ui: &mut Ui,
    pal: &WordPalette,
    title: &str,
    telemetry_out: &mut Vec<(String, Rect)>,
    add_contents: impl FnOnce(&mut Ui),
) {
    let min_title_w = (measure_text_width(ui, title, regular_font(10.5)) + 14.0).max(52.0);
    let inner = ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
        ui.set_min_width(min_title_w);
        ui.set_min_height(RIBBON_CONTENT_HEIGHT + 16.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(3.0, 2.0);
            ui.set_min_height(RIBBON_CONTENT_HEIGHT);
            add_contents(ui);
        });
        ui.allocate_exact_size(Vec2::new(min_title_w, 14.0), Sense::hover());
    });

    let grect = inner.response.rect;
    telemetry_out.push((title.to_string(), grect));
    ui.painter().text(
        Pos2::new(grect.center().x.round(), (grect.max.y - 6.0).round()),
        Align2::CENTER_CENTER,
        title,
        regular_font(10.5),
        pal.ribbon_group_label,
    );

    let (sep_rect, _) =
        ui.allocate_exact_size(Vec2::new(9.0, RIBBON_CONTENT_HEIGHT + 14.0), Sense::hover());
    let x = sep_rect.center().x.round();
    ui.painter().line_segment(
        [
            Pos2::new(x, sep_rect.min.y + 3.0),
            Pos2::new(x, sep_rect.max.y - 3.0),
        ],
        Stroke::new(1.0_f32, pal.ribbon_divider),
    );
}

/// 64px büyük dikey şerit düğmesi (Linear/SF 1.35–1.45px saç kılı simge + şeffaf boş durum + safir aktif kapsül).
fn big_btn(
    ui: &mut Ui,
    pal: &WordPalette,
    kind: IconKind,
    line1: &str,
    line2: &str,
    active: bool,
    tooltip: &str,
) -> Response {
    let f = regular_font(11.0);
    let w1 = measure_text_width(ui, line1, f.clone());
    let w2 = measure_text_width(ui, line2, f.clone());
    let width = (w1.max(w2) + 16.0).clamp(50.0, 108.0).round();

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, RIBBON_CONTENT_HEIGHT), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    if active {
        paint_active_plate(painter, rect, pal, 6);
    } else if resp.hovered() {
        paint_hover_plate(painter, rect, pal, 6);
    }

    let icon_col = if active {
        pal.word_blue_bright
    } else if resp.hovered() {
        pal.text_primary
    } else {
        pal.icon_stroke
    };
    let icon_acc = if active { pal.word_blue_bright } else { pal.word_blue_bright };
    let text_col = if active { pal.word_blue_bright } else { pal.text_primary };

    let icon_center_y = if line2.is_empty() {
        rect.min.y + 22.0
    } else {
        rect.min.y + 19.0
    };
    let icon_rect =
        Rect::from_center_size(Pos2::new(rect.center().x, icon_center_y), Vec2::splat(22.0));
    paint_icon(painter, icon_rect, kind, icon_col, icon_acc);

    let clip_p = painter.with_clip_rect(rect.shrink2(Vec2::new(3.0, 0.0)).intersect(painter.clip_rect()));
    if line2.is_empty() {
        clip_p.text(
            Pos2::new(rect.center().x.round(), (rect.max.y - 16.0).round()),
            Align2::CENTER_CENTER,
            line1,
            f,
            text_col,
        );
    } else {
        clip_p.text(
            Pos2::new(rect.center().x.round(), (rect.max.y - 21.0).round()),
            Align2::CENTER_CENTER,
            line1,
            f.clone(),
            text_col,
        );
        clip_p.text(
            Pos2::new(rect.center().x.round(), (rect.max.y - 8.0).round()),
            Align2::CENTER_CENTER,
            line2,
            f,
            text_col,
        );
    }
    resp.on_hover_text(tooltip)
}

/// 20px yatay kompakt simge+yazı satır düğmesi (3 × 20px + 4px = 64px).
fn small_row_btn(
    ui: &mut Ui,
    pal: &WordPalette,
    kind: IconKind,
    label: &str,
    active: bool,
    fixed_width: f32,
    tooltip: &str,
) -> Response {
    let w = if fixed_width > 0.0 {
        fixed_width
    } else {
        (measure_text_width(ui, label, regular_font(11.0)) + 28.0).clamp(68.0, 150.0)
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w.round(), 20.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    if active {
        paint_active_plate(painter, rect, pal, 5);
    } else if resp.hovered() {
        paint_hover_plate(painter, rect, pal, 5);
    }
    let icon_col = if active {
        pal.word_blue_bright
    } else if resp.hovered() {
        pal.text_primary
    } else {
        pal.icon_stroke
    };
    let text_col = if active { pal.word_blue_bright } else { pal.text_primary };
    let icon_rect = Rect::from_center_size(
        Pos2::new((rect.min.x + 11.0).round(), rect.center().y.round()),
        Vec2::splat(14.5),
    );
    paint_icon(painter, icon_rect, kind, icon_col, pal.word_blue_bright);
    painter.text(
        Pos2::new((rect.min.x + 22.0).round(), rect.center().y.round()),
        Align2::LEFT_CENTER,
        label,
        regular_font(11.0),
        text_col,
    );
    resp.on_hover_text(tooltip)
}

fn mini_icon_btn(
    ui: &mut Ui,
    pal: &WordPalette,
    kind: IconKind,
    active: bool,
    tooltip: &str,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    if active {
        paint_active_plate(painter, rect, pal, 6);
    } else if resp.hovered() {
        paint_hover_plate(painter, rect, pal, 6);
    }
    let icon_col = if active {
        pal.word_blue_bright
    } else if resp.hovered() {
        pal.text_primary
    } else {
        pal.icon_stroke
    };
    paint_icon(painter, rect.shrink(3.5), kind, icon_col, pal.word_blue_bright);
    resp.on_hover_text(tooltip)
}

fn fmt_toggle_btn(
    ui: &mut Ui,
    pal: &WordPalette,
    label: &str,
    active: bool,
    tooltip: &str,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    if active {
        paint_active_plate(painter, rect, pal, 6);
    } else if resp.hovered() {
        paint_hover_plate(painter, rect, pal, 6);
    }
    let font = if label == "K" {
        bold_font(12.0)
    } else {
        regular_font(11.5)
    };
    let txt_col = if active { pal.word_blue_bright } else { pal.text_primary };
    painter.text(
        Pos2::new(rect.center().x.round(), rect.center().y.round()),
        Align2::CENTER_CENTER,
        label,
        font,
        txt_col,
    );
    resp.on_hover_text(tooltip)
}

fn dropdown_chip(
    ui: &mut Ui,
    pal: &WordPalette,
    label: &str,
    width: f32,
    tooltip: &str,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::click());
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
    let clip = ui.painter().with_clip_rect(
        Rect::from_min_max(
            Pos2::new(rect.min.x + 5.0, rect.min.y),
            Pos2::new(rect.max.x - 16.0, rect.max.y),
        )
        .intersect(ui.clip_rect()),
    );
    let galley = clip.layout_no_wrap(label.to_string(), regular_font(11.0), pal.text_primary);
    clip.galley(
        Pos2::new(
            rect.min.x + 6.0,
            (rect.center().y - galley.size().y * 0.5).round(),
        ),
        galley,
        pal.text_primary,
    );
    paint_chevron_down(
        ui.painter(),
        Pos2::new(rect.max.x - 9.0, rect.center().y),
        pal.text_muted,
    );
    resp.on_hover_text(tooltip)
}

fn color_swatch_btn(
    ui: &mut Ui,
    pal: &WordPalette,
    label: &str,
    bar_color: Color32,
    active: bool,
    tooltip: &str,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(28.0, 24.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if active {
        paint_active_plate(ui.painter(), rect, pal, 6);
    } else if resp.hovered() {
        paint_hover_plate(ui.painter(), rect, pal, 6);
    }
    ui.painter().text(
        Pos2::new(rect.center().x.round(), (rect.min.y + 9.0).round()),
        Align2::CENTER_CENTER,
        label,
        bold_font(11.0),
        if active { pal.word_blue_bright } else { pal.text_primary },
    );
    let bar = Rect::from_min_max(
        Pos2::new(rect.min.x + 4.0, rect.max.y - 5.0),
        Pos2::new(rect.max.x - 4.0, rect.max.y - 2.0),
    );
    ui.painter().rect_filled(bar, CornerRadius::same(1), bar_color);
    resp.on_hover_text(tooltip)
}

/// Canlı `AaBbCc` Bento stil önizleme kartı (Sol tık: Uygula, Sağ tık: Stili Değiştir).
fn style_preview_card(
    ui: &mut Ui,
    pal: &WordPalette,
    ps: ParagraphStyle,
    def: &StyleDefinition,
    active: bool,
    customized: bool,
    size: Vec2,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let painter = ui.painter();

    // Bento mikro kart arka planı (koyu/açık tema uyumlu)
    let card_bg = if let Some(shd) = def.shading {
        if pal.dark {
            Color32::from_rgb(
                (shd.r as u16 / 6 + 20) as u8,
                (shd.g as u16 / 6 + 24) as u8,
                (shd.b as u16 / 6 + 34) as u8,
            )
        } else {
            rgb_to_c32(shd)
        }
    } else if active {
        pal.btn_active_bg
    } else if resp.hovered() {
        pal.btn_hover_bg
    } else {
        pal.input_bg
    };

    painter.rect_filled(rect, CornerRadius::same(7), card_bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(7),
        Stroke::new(
            if active { 1.4_f32 } else { 1.0_f32 },
            if active {
                pal.word_blue_bright
            } else if resp.hovered() {
                hover_border_color(pal)
            } else {
                pal.ribbon_border
            },
        ),
        egui::StrokeKind::Inside,
    );

    // Alıntı / Yoğun Alıntı için sol dikey vurgu çizgisi
    if matches!(ps, ParagraphStyle::Quote | ParagraphStyle::IntenseQuote) {
        let bar = Rect::from_min_max(
            Pos2::new(rect.min.x + 5.0, rect.min.y + 7.0),
            Pos2::new(rect.min.x + 7.5, rect.max.y - 22.0),
        );
        painter.rect_filled(bar, CornerRadius::same(1), pal.word_blue_bright);
    }

    // Canlı "AaBbCc" önizleme metni (gerçek renk, boyut ölçeği, kalın/italik/altı çizili/büyük harf!)
    let preview_str = if def.all_caps { "AABBCC" } else { "AaBbCc" };
    let preview_px = (def.font_size * 0.72 + 4.0).clamp(10.5, 16.5);
    let preview_font = if ps == ParagraphStyle::Code || def.font_family.eq_ignore_ascii_case("Consolas") {
        FontId::monospace(preview_px.min(13.0))
    } else if def.bold {
        bold_font(preview_px)
    } else {
        regular_font(preview_px)
    };
    let preview_col = if let Some(c) = def.color {
        let c32 = rgb_to_c32(c);
        // Koyu temada düşük algılanan parlaklıktaki (luminance < 135) renkleri >= 5.5:1 kontrast için açık buz-maviye karıştır
        let luma = 0.299 * c.r as f32 + 0.587 * c.g as f32 + 0.114 * c.b as f32;
        if pal.dark && luma < 135.0 {
            let t = 0.60_f32;
            let lift = |ch: u8, target: f32| -> u8 {
                (ch as f32 * (1.0 - t) + target * t).round().clamp(0.0, 255.0) as u8
            };
            Color32::from_rgb(lift(c.r, 230.0), lift(c.g, 240.0), lift(c.b, 255.0))
        } else {
            c32
        }
    } else {
        pal.text_primary
    };

    let sample_y = (rect.min.y + (size.y - 18.0) * 0.5).round();
    let sample_g = painter.layout_no_wrap(preview_str.to_string(), preview_font, preview_col);
    let sample_pos = Pos2::new(
        (rect.center().x - sample_g.size().x * 0.5).round(),
        (sample_y - sample_g.size().y * 0.5).round(),
    );
    let sample_w = sample_g.size().x;
    let sample_h = sample_g.size().y;
    let clip_painter = painter.with_clip_rect(
        rect.shrink2(Vec2::new(3.0, 2.0)).intersect(painter.clip_rect()),
    );
    clip_painter.galley(sample_pos, sample_g, preview_col);

    if def.underline {
        let uy = (sample_pos.y + sample_h - 1.0).round();
        clip_painter.line_segment(
            [Pos2::new(sample_pos.x, uy), Pos2::new(sample_pos.x + sample_w, uy)],
            Stroke::new(1.0_f32, preview_col),
        );
    }
    if def.border_bottom {
        let by = (rect.max.y - 20.0).round();
        painter.line_segment(
            [Pos2::new(rect.min.x + 8.0, by), Pos2::new(rect.max.x - 8.0, by)],
            Stroke::new(1.0_f32, pal.word_blue_bright),
        );
    }

    // Alt şerit: stil adı + özelleştirildi göstergesi
    let footer_sep_y = (rect.max.y - 17.0).round();
    painter.line_segment(
        [
            Pos2::new(rect.min.x + 4.0, footer_sep_y),
            Pos2::new(rect.max.x - 4.0, footer_sep_y),
        ],
        Stroke::new(0.6_f32, pal.ribbon_divider),
    );
    let max_lbl_chars = if size.x >= 100.0 { 16 } else { 11 };
    let lbl = truncate_label(ps.label_tr(), max_lbl_chars);
    painter.text(
        Pos2::new(rect.center().x.round(), (rect.max.y - 8.5).round()),
        Align2::CENTER_CENTER,
        lbl,
        if active { bold_font(9.5) } else { regular_font(9.5) },
        if active { pal.word_blue_bright } else { pal.text_muted },
    );

    if customized {
        painter.circle_filled(
            Pos2::new(rect.max.x - 6.0, rect.min.y + 6.0),
            2.5,
            pal.word_blue_bright,
        );
    }

    let custom_note = if customized { " (Özelleştirildi)" } else { "" };
    resp.on_hover_text(format!(
        "{}{} — {:.0} pt{}\nSol tık: Paragrafa uygula\nSağ tık: Stili Değiştir (canlı düzenle)",
        ps.label_tr(),
        custom_note,
        def.font_size,
        if def.italic { " • İtalik" } else { "" }
    ))
}

/// Tasarım sekmesi canlı Belge Stil Seti mini-önizleme kartı (üst vurgu şeridi + başlık/gövde örneği).
fn style_set_preview_card(
    ui: &mut Ui,
    pal: &WordPalette,
    set: DocumentStyleSet,
    active: bool,
) -> Response {
    let size = Vec2::new(102.0, 58.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    let accent = rgb_to_c32(set.accent_color());

    let card_bg = if active {
        pal.btn_active_bg
    } else if resp.hovered() {
        pal.btn_hover_bg
    } else {
        pal.input_bg
    };
    painter.rect_filled(rect, CornerRadius::same(7), card_bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(7),
        Stroke::new(
            if active { 1.4_f32 } else { 1.0_f32 },
            if active {
                pal.word_blue_bright
            } else if resp.hovered() {
                hover_border_color(pal)
            } else {
                pal.ribbon_border
            },
        ),
        egui::StrokeKind::Inside,
    );

    // Üst vurgu renk çubuğu (4px)
    let bar_r = Rect::from_min_max(
        Pos2::new(rect.min.x + 1.0, rect.min.y + 1.0),
        Pos2::new(rect.max.x - 1.0, rect.min.y + 5.0),
    );
    painter.rect_filled(
        bar_r,
        CornerRadius {
            nw: 6,
            ne: 6,
            sw: 0,
            se: 0,
        },
        accent,
    );

    // Miniature başlık ("Aa") ve temsili gövde metin çizgileri
    let sample_col = if pal.dark {
        Color32::from_rgb(
            accent.r().saturating_add(70),
            accent.g().saturating_add(85),
            accent.b().saturating_add(100),
        )
    } else {
        accent
    };
    painter.text(
        Pos2::new(rect.min.x + 8.0, rect.min.y + 15.0),
        Align2::LEFT_CENTER,
        "Aa",
        bold_font(12.5),
        sample_col,
    );
    let line_x0 = rect.min.x + 30.0;
    let line_x1 = rect.max.x - 8.0;
    painter.line_segment(
        [Pos2::new(line_x0, rect.min.y + 13.0), Pos2::new(line_x1, rect.min.y + 13.0)],
        Stroke::new(1.8_f32, sample_col),
    );
    painter.line_segment(
        [Pos2::new(line_x0, rect.min.y + 19.0), Pos2::new(line_x1 - 10.0, rect.min.y + 19.0)],
        Stroke::new(1.2_f32, pal.text_muted),
    );
    painter.line_segment(
        [Pos2::new(rect.min.x + 8.0, rect.min.y + 27.0), Pos2::new(line_x1, rect.min.y + 27.0)],
        Stroke::new(1.0_f32, pal.text_muted.gamma_multiply(0.75)),
    );
    painter.line_segment(
        [Pos2::new(rect.min.x + 8.0, rect.min.y + 33.0), Pos2::new(line_x1 - 16.0, rect.min.y + 33.0)],
        Stroke::new(1.0_f32, pal.text_muted.gamma_multiply(0.75)),
    );

    // Alt ayırıcı ve stil seti etiketi
    let sep_y = (rect.max.y - 17.0).round();
    painter.line_segment(
        [Pos2::new(rect.min.x + 4.0, sep_y), Pos2::new(rect.max.x - 4.0, sep_y)],
        Stroke::new(0.6_f32, pal.ribbon_divider),
    );
    painter.text(
        Pos2::new(rect.center().x.round(), (rect.max.y - 8.5).round()),
        Align2::CENTER_CENTER,
        set.label_tr(),
        if active { bold_font(9.2) } else { regular_font(9.2) },
        if active { pal.word_blue_bright } else { pal.text_primary },
    );

    resp.on_hover_text(format!(
        "{}\nBaşlık: {} · Gövde: {} ({:.1} pt)\nSatır aralığı: {:.2}x — Tek tıkla tüm belgeye uygula",
        set.label_tr(),
        set.heading_font(),
        set.body_font(),
        set.body_size(),
        set.line_spacing()
    ))
}

fn style_strip_icon_btn(
    ui: &mut Ui,
    pal: &WordPalette,
    is_edit_pencil: bool,
    active: bool,
    tooltip: &str,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(26.0, 27.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    if active {
        paint_active_plate(painter, rect, pal, 6);
    } else if resp.hovered() {
        paint_hover_plate(painter, rect, pal, 6);
    } else {
        painter.rect_filled(rect, CornerRadius::same(6), pal.input_bg);
        painter.rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.0_f32, pal.ribbon_border),
            egui::StrokeKind::Inside,
        );
    }
    let ic = if active { pal.word_blue_bright } else { pal.icon_stroke };
    if is_edit_pencil {
        paint_edit_pencil(painter, rect.center(), 11.5, ic, pal.word_blue_bright);
    } else {
        paint_chevron_down(painter, rect.center(), ic);
    }
    resp.on_hover_text(tooltip)
}

fn toggle_popup(app: &mut AnvilWriteApp, kind: ActivePopup, trigger_rect: Rect) {
    if app.active_popup == kind {
        app.active_popup = ActivePopup::None;
        app.popup_trigger_rect = None;
        app.popup_just_opened = false;
    } else {
        app.active_popup = kind;
        app.popup_anchor = trigger_rect.left_bottom();
        app.popup_trigger_rect = Some(trigger_rect);
        app.popup_just_opened = true;
    }
}

fn draw_color_grid(ui: &mut Ui) -> Option<anvilwrite_core::ColorRgb> {
    let mut picked = None;
    for row in OFFICE_COLOR_PALETTE {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for &col in *row {
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(19.0), Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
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

/// Sağ üst Fluent pencere kontrol düğmeleri (`−` Simge Durumu, `□`/`❐` Ekranı Kapla/Geri Yükle, `×` Kapat).
pub fn draw_window_control_buttons(
    ui: &mut Ui,
    ctx: &egui::Context,
    icon_col: Color32,
    light_top: bool,
    is_maximized: bool,
) -> Rect {
    let prev_spacing = ui.spacing().item_spacing.x;
    ui.spacing_mut().item_spacing.x = 0.0;
    let btn_sz = Vec2::new(40.0, 36.0);
    let hover_neutral = if light_top {
        Color32::from_rgba_unmultiplied(15, 23, 42, 18)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 26)
    };
    let close_red = Color32::from_rgb(196, 43, 28);

    // 1. Kapat (`×`) — en sağda
    let (r_close, resp_close) = ui.allocate_exact_size(btn_sz, Sense::click());
    if resp_close.hovered() {
        ui.painter().rect_filled(r_close, 0.0, close_red);
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let cc = r_close.center();
    let x_col = if resp_close.hovered() { Color32::WHITE } else { icon_col };
    let x_st = Stroke::new(1.3_f32, x_col);
    ui.painter().line_segment([Pos2::new(cc.x - 4.5, cc.y - 4.5), Pos2::new(cc.x + 4.5, cc.y + 4.5)], x_st);
    ui.painter().line_segment([Pos2::new(cc.x + 4.5, cc.y - 4.5), Pos2::new(cc.x - 4.5, cc.y + 4.5)], x_st);
    if resp_close.on_hover_text("Kapat (Alt+F4)").clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    // 2. Ekranı Kapla / Geri Yükle (`□` / `❐`)
    let (r_max, resp_max) = ui.allocate_exact_size(btn_sz, Sense::click());
    if resp_max.hovered() {
        ui.painter().rect_filled(r_max, 0.0, hover_neutral);
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let mc = r_max.center();
    let m_st = Stroke::new(1.2_f32, icon_col);
    if is_maximized {
        let front = Rect::from_center_size(Pos2::new(mc.x - 1.0, mc.y + 1.0), Vec2::splat(7.5));
        ui.painter().rect_stroke(front, 0.0, m_st, egui::StrokeKind::Inside);
        ui.painter().line_segment([Pos2::new(front.min.x + 2.0, front.min.y - 2.0), Pos2::new(front.max.x + 2.0, front.min.y - 2.0)], m_st);
        ui.painter().line_segment([Pos2::new(front.max.x + 2.0, front.min.y - 2.0), Pos2::new(front.max.x + 2.0, front.max.y - 2.0)], m_st);
    } else {
        let sq = Rect::from_center_size(mc, Vec2::splat(9.0));
        ui.painter().rect_stroke(sq, 0.0, m_st, egui::StrokeKind::Inside);
    }
    let max_tip = if is_maximized { "Önceki Boyut" } else { "Ekranı Kapla" };
    if resp_max.on_hover_text(max_tip).clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
    }

    // 3. Simge Durumuna Küçült (`−`)
    let (r_min, resp_min) = ui.allocate_exact_size(btn_sz, Sense::click());
    if resp_min.hovered() {
        ui.painter().rect_filled(r_min, 0.0, hover_neutral);
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let nc = r_min.center();
    ui.painter().line_segment(
        [Pos2::new(nc.x - 5.0, nc.y), Pos2::new(nc.x + 5.0, nc.y)],
        Stroke::new(1.25_f32, icon_col),
    );
    if resp_min.on_hover_text("Simge Durumuna Küçült").clicked() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
    }

    ui.spacing_mut().item_spacing.x = prev_spacing;
    r_min.union(r_close)
}

/// Çerçevesiz (`with_decorations(false)`) pencerede 8 yönlü kenar/köşe yeniden boyutlandırma.
pub fn handle_borderless_window_resize(ctx: &egui::Context) {
    let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if is_max || ctx.is_using_pointer() {
        return;
    }
    let (hover_pos, primary_pressed, any_down) = ctx.input(|i| {
        (
            i.pointer.hover_pos(),
            i.pointer.primary_pressed(),
            i.pointer.any_down(),
        )
    });
    let Some(pos) = hover_pos else {
        return;
    };
    let screen = ctx.screen_rect();
    let edge = 5.0_f32;
    let corner = 10.0_f32;
    let left = pos.x <= screen.min.x + edge;
    let right = pos.x >= screen.max.x - edge;
    let top = pos.y <= screen.min.y + 3.5;
    let bottom = pos.y >= screen.max.y - edge;
    let near_left = pos.x <= screen.min.x + corner;
    let near_right = pos.x >= screen.max.x - corner;
    let near_top = pos.y <= screen.min.y + 3.5;
    let near_bottom = pos.y >= screen.max.y - corner;

    // Sağ üstteki tüm pencere kontrol düğmelerini (−, □, × — 3 × 40px = 120px) kenar boyutlandırmadan koru!
    let in_window_controls = pos.x >= screen.max.x - 120.0 && pos.y <= screen.min.y + 36.0;
    let dir = if (left && near_top) || (top && near_left) {
        Some(egui::ResizeDirection::NorthWest)
    } else if !in_window_controls && ((right && near_top) || (top && near_right)) {
        Some(egui::ResizeDirection::NorthEast)
    } else if (left && near_bottom) || (bottom && near_left) {
        Some(egui::ResizeDirection::SouthWest)
    } else if (right && near_bottom) || (bottom && near_right) {
        Some(egui::ResizeDirection::SouthEast)
    } else if left {
        Some(egui::ResizeDirection::West)
    } else if right && !in_window_controls {
        Some(egui::ResizeDirection::East)
    } else if top && !in_window_controls {
        Some(egui::ResizeDirection::North)
    } else if bottom {
        Some(egui::ResizeDirection::South)
    } else {
        None
    };

    if let Some(d) = dir {
        let cursor = match d {
            egui::ResizeDirection::North | egui::ResizeDirection::South => egui::CursorIcon::ResizeVertical,
            egui::ResizeDirection::East | egui::ResizeDirection::West => egui::CursorIcon::ResizeHorizontal,
            egui::ResizeDirection::NorthWest | egui::ResizeDirection::SouthEast => egui::CursorIcon::ResizeNwSe,
            egui::ResizeDirection::NorthEast | egui::ResizeDirection::SouthWest => egui::CursorIcon::ResizeNeSw,
        };
        if !any_down || primary_pressed {
            ctx.set_cursor_icon(cursor);
        }
        if primary_pressed {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(d));
        }
    }
}

/// Alt tuşuyla açılan Şerit KeyTips klavye rozetlerini çizer (WordCraft / Ofis standardı).
fn paint_write_keytip_badge(ctx: &egui::Context, anchor: Pos2, letters: &str, pal: &WordPalette) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::new("anvilwrite_ribbon_keytips"),
    ));
    let galley = painter.layout_no_wrap(letters.to_string(), bold_font(10.0), Color32::WHITE);
    let sz = galley.size() + Vec2::new(8.0, 3.0);
    let rect = Rect::from_center_size(Pos2::new(anchor.x, anchor.y + 4.0), sz);
    painter.rect_filled(rect, CornerRadius::same(3), Color32::from_rgb(24, 28, 36));
    painter.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0_f32, pal.word_blue_bright),
        egui::StrokeKind::Inside,
    );
    painter.galley(rect.min + Vec2::new(4.0, 1.5), galley, Color32::WHITE);
}
