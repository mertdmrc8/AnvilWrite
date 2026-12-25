//! Saf Rust, harici bağımlılıksız doğrudan çok sayfalı PDF 1.4 (ISO-32000-1) dışa aktarıcı.
//!
//! - A4 / Letter / A5 / Legal ve Dikey/Yatay boyutlarını milimetrik doğrulukla üretir.
//! - Türkçe karakterler (`Ğ ğ Ş ş İ ı Ç ç Ö ö Ü ü`) için WinAnsiEncoding + PostScript AGL
//!   `Differences` tablosu kullanır.
//! - Sayfa rengi, sayfa kenarlığı, filigran, üst/alt bilgi, sayfa numarası, başlıklar, listeler,
//!   tablolar ve dipnotları eksiksiz çizer.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use anvilwrite_core::{
    Alignment, Block, ChartKind, Document, ListKind, PageBorderStyle, ShapeKind, TextStyle,
    PT_PER_MM,
};

use crate::{atomic_fs, pdf_ttf, IoError};

struct PdfImageXObj {
    name: String,
    width: u32,
    height: u32,
    rgb_bytes: Vec<u8>,
}

#[derive(Clone, Debug)]
struct PdfLinkAnnot {
    rect: [f32; 4],
    uri: String,
}

/// PDF çıktısı için orijinal sayfa numaraları & toplam sayfa üstverisi (filtreli aralık ve çoklu kopya için).
#[derive(Clone, Debug, Default)]
pub struct PdfPrintMeta {
    pub page_numbers: Vec<usize>,
    pub total_original_pages: usize,
    pub footnote_numbers: Vec<usize>,
    pub endnote_numbers: Vec<usize>,
}

/// Belgeyi doğrudan geçerli çok sayfalı `.pdf` dosyası olarak yazar.
pub fn write_pdf(doc: &Document, path: &Path) -> Result<(), IoError> {
    write_pdf_with_meta(doc, path, &PdfPrintMeta::default())
}

/// Filtrelenmiş sayfa aralığı ve çoklu kopya üstverisiyle doğrudan çok sayfalı `.pdf` yazar.
pub fn write_pdf_with_meta(doc: &Document, path: &Path, meta: &PdfPrintMeta) -> Result<(), IoError> {
    let (w_mm, h_mm) = doc.page_setup.dimensions_mm();
    let page_w = w_mm * PT_PER_MM;
    let page_h = h_mm * PT_PER_MM;
    let m = doc.page_setup.margins;
    let ml = m.left_mm * PT_PER_MM;
    let mr = m.right_mm * PT_PER_MM;
    let mt = m.top_mm * PT_PER_MM;
    let mb = m.bottom_mm * PT_PER_MM;
    let full_content_w = (page_w - ml - mr).max(120.0);
    let num_cols = doc.page_setup.columns.clamp(1, 3) as usize;
    let col_gap_pt = doc.page_setup.column_gap_mm.clamp(2.0, 30.0) * PT_PER_MM;
    let eff_gap = col_gap_pt.min((full_content_w / num_cols as f32) * 0.25);
    let content_w = if num_cols > 1 {
        ((full_content_w - eff_gap * (num_cols - 1) as f32) / num_cols as f32).max(40.0)
    } else {
        full_content_w
    };

    // Windows sistem TrueType yazı tipi ailesini alt-kümeleyerek yükle (yoksa Type1 Helvetica yedeği kullanılır)
    let ttf_family = pdf_ttf::load_embedded_ttf_family(&doc.default_font);
    let measure_seg_w = |text: &str, st: &TextStyle, eff_sz: f32| -> f32 {
        if let Some(ref fam) = ttf_family {
            let v_idx = match (st.bold, st.italic) {
                (true, true) => 3,
                (true, false) => 1,
                (false, true) => 2,
                (false, false) => 0,
            };
            let raw_b = encode_pdf_tr_raw_bytes(text);
            fam.measure_text_pt(v_idx, &raw_b, eff_sz)
        } else {
            (text.chars().count() as f32) * eff_sz * 0.48
        }
    };

    let mut pages: Vec<String> = Vec::new();
    let mut pages_links: Vec<Vec<PdfLinkAnnot>> = Vec::new();
    let mut cur_page_links: Vec<PdfLinkAnnot> = Vec::new();
    let mut cur_page_footnotes: Vec<(usize, String)> = Vec::new();
    let mut placed_footnotes: Vec<bool> = vec![false; doc.footnotes.len()];
    let mut pdf_images: Vec<PdfImageXObj> = Vec::new();
    let mut cur_stream = String::with_capacity(8192);
    let mut y = page_h - mt;
    let mut min_y_on_page = page_h - mt;
    let mut cur_col: usize = 0;

    let fn_max_chars = (full_content_w / 4.4).floor().max(24.0) as usize;
    let count_fn_lines = |fns: &[(usize, String)]| -> usize {
        let mut lines = 0usize;
        for (num, txt) in fns {
            if *num == 0 {
                lines += 1;
            } else {
                let full_line = format!("[{}] {}", num, txt);
                lines += wrap_text_words(&full_line, fn_max_chars).len().max(1);
            }
        }
        lines
    };
    let calc_page_fn_reserve_with = |cur: &[(usize, String)], pending: &[(usize, String)]| -> f32 {
        let lines = count_fn_lines(cur) + count_fn_lines(pending);
        if lines == 0 {
            return 0.0;
        }
        (16.0 + lines as f32 * 11.5).min((page_h - mt - mb) * 0.38)
    };
    let calc_page_fn_reserve = |fns: &[(usize, String)]| -> f32 {
        calc_page_fn_reserve_with(fns, &[])
    };
    let flush_page_footnotes = |stream: &mut String, fns: &mut Vec<(usize, String)>| {
        if fns.is_empty() {
            return;
        }
        let mut wrapped_lines: Vec<String> = Vec::new();
        for (num, txt) in fns.drain(..) {
            if num == 0 {
                wrapped_lines.push(txt);
            } else {
                let full_line = format!("[{}] {}", num, txt);
                for wln in wrap_text_words(&full_line, fn_max_chars) {
                    wrapped_lines.push(wln);
                }
            }
        }
        let line_h = 11.5_f32;
        let max_lines = (((page_h - mt - mb) * 0.38) / line_h).floor().max(1.0) as usize;
        let drawn_lines = wrapped_lines.len().min(max_lines);
        let top_y = mb + drawn_lines as f32 * line_h + 6.0;
        stream.push_str(&format!(
            "q 0.6 w 0.72 0.75 0.78 RG {:.2} {:.2} m {:.2} {:.2} l S Q\n",
            ml,
            top_y,
            ml + full_content_w * 0.4,
            top_y
        ));
        let mut fy = top_y - 10.5;
        for wln in wrapped_lines.iter().take(drawn_lines) {
            let enc = encode_pdf_tr_bytes(wln);
            stream.push_str(&format!(
                "q 0.38 0.38 0.38 rg BT /F1 8.5 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                ml, fy, enc
            ));
            fy -= line_h;
        }
        // Taşan dipnot satırlarını kesmek yerine sonraki sayfanın alt dipnot alanına aktar
        if wrapped_lines.len() > drawn_lines {
            for rem in wrapped_lines.into_iter().skip(drawn_lines) {
                fns.push((0, rem));
            }
        }
    };

    let start_page = |stream: &mut String, doc: &Document, page_index: usize| {
        stream.clear();
        let orig_page_num = meta
            .page_numbers
            .get(page_index)
            .copied()
            .unwrap_or(page_index + 1);
        let is_first_page = orig_page_num == 1;
        // 1. Özel sayfa arka plan rengi
        let bg_rgb = doc
            .page_setup
            .page_color
            .map(|c| (c.r as f32 / 255.0, c.g as f32 / 255.0, c.b as f32 / 255.0))
            .unwrap_or((1.0, 1.0, 1.0));
        if let Some(bg) = doc.page_setup.page_color {
            stream.push_str(&format!(
                "q {:.3} {:.3} {:.3} rg 0 0 {:.2} {:.2} re f Q\n",
                bg.r as f32 / 255.0,
                bg.g as f32 / 255.0,
                bg.b as f32 / 255.0,
                page_w,
                page_h
            ));
        }
        // 2. Sayfa kenarlığı
        if doc.page_setup.page_border != PageBorderStyle::None {
            let bc = doc.page_setup.page_border_color;
            let lw = match doc.page_setup.page_border {
                PageBorderStyle::Thin => 0.9,
                PageBorderStyle::Double => 1.2,
                PageBorderStyle::Accent => 2.5,
                PageBorderStyle::None => 0.0,
            };
            let pad = 22.0;
            stream.push_str(&format!(
                "q {:.2} w {:.3} {:.3} {:.3} RG {:.2} {:.2} {:.2} {:.2} re S Q\n",
                lw,
                bc.r as f32 / 255.0,
                bc.g as f32 / 255.0,
                bc.b as f32 / 255.0,
                pad,
                pad,
                page_w - pad * 2.0,
                page_h - pad * 2.0
            ));
            if doc.page_setup.page_border == PageBorderStyle::Double {
                let p2 = pad + 4.0;
                stream.push_str(&format!(
                    "q 0.8 w {:.3} {:.3} {:.3} RG {:.2} {:.2} {:.2} {:.2} re S Q\n",
                    bc.r as f32 / 255.0,
                    bc.g as f32 / 255.0,
                    bc.b as f32 / 255.0,
                    p2,
                    p2,
                    page_w - p2 * 2.0,
                    page_h - p2 * 2.0
                ));
            }
        }
        // 3. Filigran (Watermark — gerçek renk, opaklık ve diyagonal/yatay açı desteği!)
        if let Some(wm) = &doc.page_setup.watermark {
            let enc = encode_pdf_tr_bytes(&wm.text);
            let op = wm.opacity.clamp(0.06, 0.55);
            let wr = bg_rgb.0 * (1.0 - op) + (wm.color.r as f32 / 255.0) * op;
            let wg = bg_rgb.1 * (1.0 - op) + (wm.color.g as f32 / 255.0) * op;
            let wb = bg_rgb.2 * (1.0 - op) + (wm.color.b as f32 / 255.0) * op;
            let approx_w = (wm.text.chars().count() as f32) * 26.0;
            if wm.diagonal {
                let cx = (page_w * 0.5 - approx_w * 0.38).max(40.0);
                let cy = page_h * 0.40;
                stream.push_str(&format!(
                    "q {:.3} {:.3} {:.3} rg BT /F2 50 Tf 0.82 0.57 -0.57 0.82 {:.2} {:.2} Tm ({}) Tj ET Q\n",
                    wr, wg, wb, cx, cy, enc
                ));
            } else {
                let cx = ((page_w - approx_w) * 0.5).max(36.0);
                let cy = page_h * 0.48;
                stream.push_str(&format!(
                    "q {:.3} {:.3} {:.3} rg BT /F2 50 Tf 1 0 0 1 {:.2} {:.2} Tm ({}) Tj ET Q\n",
                    wr, wg, wb, cx, cy, enc
                ));
            }
        }
        // 4. Üstbilgi sayfa sayısı kesinleştikten sonra (dinamik {{SAYFA}} / {{TOPLAM_SAYFA}} için) son döngüde çizilir.
        let _ = is_first_page;
        // 5. Çok sütunlu düzende ince dikey sütun ayırıcı çizgileri
        if num_cols > 1 {
            for c_div in 1..num_cols {
                let div_x = ml + c_div as f32 * content_w + (c_div as f32 - 0.5) * eff_gap;
                stream.push_str(&format!(
                    "q 0.5 w 0.84 0.87 0.91 RG {:.2} {:.2} m {:.2} {:.2} l S Q\n",
                    div_x,
                    mb,
                    div_x,
                    page_h - mt
                ));
            }
        }
    };

    start_page(&mut cur_stream, doc, 0);

    let finish_and_new_page = |pages: &mut Vec<String>,
                               pages_links: &mut Vec<Vec<PdfLinkAnnot>>,
                               cur_links: &mut Vec<PdfLinkAnnot>,
                               cur_fns: &mut Vec<(usize, String)>,
                               stream: &mut String,
                               y: &mut f32,
                               cur_col: &mut usize,
                               min_y: &mut f32| {
        flush_page_footnotes(stream, cur_fns);
        pages.push(std::mem::take(stream));
        pages_links.push(std::mem::take(cur_links));
        let next_idx = pages.len();
        start_page(stream, doc, next_idx);
        *y = page_h - mt;
        *min_y = page_h - mt;
        *cur_col = 0;
    };

    let advance_column_or_page = |pages: &mut Vec<String>,
                                  pages_links: &mut Vec<Vec<PdfLinkAnnot>>,
                                  cur_links: &mut Vec<PdfLinkAnnot>,
                                  cur_fns: &mut Vec<(usize, String)>,
                                  stream: &mut String,
                                  y: &mut f32,
                                  cur_col: &mut usize,
                                  min_y: &mut f32| {
        *min_y = (*min_y).min(*y);
        if num_cols > 1 && *cur_col + 1 < num_cols {
            *cur_col += 1;
            *y = page_h - mt;
        } else {
            finish_and_new_page(pages, pages_links, cur_links, cur_fns, stream, y, cur_col, min_y);
        }
    };

    for (b_idx, block) in doc.blocks.iter().enumerate() {
        let col_left = ml + cur_col as f32 * (content_w + eff_gap);
        let col_right = col_left + content_w;
        let eff_mb = mb + calc_page_fn_reserve(&cur_page_footnotes);
        match block {
            Block::PageBreak => {
                finish_and_new_page(&mut pages, &mut pages_links, &mut cur_page_links, &mut cur_page_footnotes, &mut cur_stream, &mut y, &mut cur_col, &mut min_y_on_page);
            }
            Block::HorizontalRule => {
                if y - 16.0 < eff_mb {
                    advance_column_or_page(&mut pages, &mut pages_links, &mut cur_page_links, &mut cur_page_footnotes, &mut cur_stream, &mut y, &mut cur_col, &mut min_y_on_page);
                }
                let col_left = ml + cur_col as f32 * (content_w + eff_gap);
                let col_right = col_left + content_w;
                y -= 8.0;
                cur_stream.push_str(&format!(
                    "q 0.8 w 0.72 0.75 0.78 RG {:.2} {:.2} m {:.2} {:.2} l S Q\n",
                    col_left,
                    y,
                    col_right,
                    y
                ));
                y -= 10.0;
            }
            Block::Paragraph(p) => {
                if p.page_break_before && (y < page_h - mt - 10.0 || cur_col > 0) {
                    finish_and_new_page(&mut pages, &mut pages_links, &mut cur_page_links, &mut cur_page_footnotes, &mut cur_stream, &mut y, &mut cur_col, &mut min_y_on_page);
                } else if num_cols > 1 && p.column_break_before && y < page_h - mt - 10.0 {
                    advance_column_or_page(&mut pages, &mut pages_links, &mut cur_page_links, &mut cur_page_footnotes, &mut cur_stream, &mut y, &mut cur_col, &mut min_y_on_page);
                }
                let st = p.primary_style();
                let font_sz = st.font_size.clamp(7.0, 48.0);
                let font_tag = match (st.bold, st.italic) {
                    (true, true) => "/F4",
                    (true, false) => "/F2",
                    (false, true) => "/F3",
                    (false, false) => "/F1",
                };
                let line_h = font_sz * p.line_spacing.clamp(1.0, 2.8);
                let (r, g, b) = st
                    .color
                    .map(|c| (c.r as f32 / 255.0, c.g as f32 / 255.0, c.b as f32 / 255.0))
                    .unwrap_or((0.1, 0.12, 0.15));

                let prefix = match p.list_kind {
                    ListKind::Bullet => "• ",
                    ListKind::Numbered => "",
                    ListKind::None => "",
                };
                let num_prefix = if p.list_kind == ListKind::Numbered {
                    format!("{}. ", doc.numbered_list_index(b_idx))
                } else {
                    prefix.to_string()
                };
                let indent = p.indent_left_pt
                    + if p.list_kind != ListKind::None {
                        16.0 * (p.list_level as f32 + 1.0)
                    } else {
                        0.0
                    };
                let heading_prefix = doc.heading_number_prefix(b_idx);
                if doc.is_toc_entry_at(b_idx) {
                    if let Some((toc_title, toc_page)) = p.parse_toc_entry() {
                        y -= p.space_before_pt;
                        if y - line_h < eff_mb {
                            advance_column_or_page(&mut pages, &mut pages_links, &mut cur_page_links, &mut cur_page_footnotes, &mut cur_stream, &mut y, &mut cur_col, &mut min_y_on_page);
                        }
                        let col_left = ml + cur_col as f32 * (content_w + eff_gap);
                        let col_right = col_left + content_w;
                        y -= line_h;
                        let left_x = col_left + indent;
                        let page_w_est = (toc_page.chars().count() as f32) * font_sz * 0.56;
                        let right_x = (col_right - page_w_est).max(left_x + 40.0);
                        let title_w_est = (toc_title.chars().count() as f32) * font_sz * 0.48;
                        let dots_start = left_x + title_w_est + 6.0;
                        cur_stream.push_str(&format!(
                            "q {:.3} {:.3} {:.3} rg BT {} {:.1} Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                            r, g, b, font_tag, font_sz, left_x, y, encode_pdf_tr_bytes(&toc_title)
                        ));
                        if right_x - dots_start > 10.0 {
                            let dot_n = (((right_x - 6.0 - dots_start) / (font_sz * 0.46)).floor() as usize).clamp(2, 90);
                            let dots = ". ".repeat(dot_n / 2 + 1);
                            cur_stream.push_str(&format!(
                                "q 0.52 0.56 0.62 rg BT /F1 {:.1} Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                                (font_sz * 0.88).max(8.0),
                                dots_start,
                                y,
                                encode_pdf_tr_bytes(&dots)
                            ));
                        }
                        cur_stream.push_str(&format!(
                            "q {:.3} {:.3} {:.3} rg BT {} {:.1} Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                            r, g, b, font_tag, font_sz, right_x, y, encode_pdf_tr_bytes(&toc_page)
                        ));
                        y -= p.space_after_pt;
                        continue;
                    }
                }
                let plain = p.plain_text();
                let need_heading_prefix = !heading_prefix.is_empty()
                    && !plain.trim_start().starts_with(heading_prefix.trim());
                let leading_prefix = format!(
                    "{}{}",
                    num_prefix,
                    if need_heading_prefix {
                        heading_prefix.as_str()
                    } else {
                        ""
                    }
                );

                // Paragraf içi çoklu-run stil akışı (kalın, italik, renk, vurgu, üst/alt simge ve tıklanabilir köprüler!)
                let mut styled_runs: Vec<(String, TextStyle)> = Vec::new();
                if !leading_prefix.is_empty() {
                    styled_runs.push((leading_prefix, st.clone()));
                }
                for run in &p.runs {
                    if !run.text.is_empty() {
                        styled_runs.push((run.text.clone(), run.style.clone()));
                    }
                }
                if styled_runs.is_empty() {
                    styled_runs.push((String::new(), st.clone()));
                }

                // Drop Cap (Baş Harf Büyütme) PDF desteği: Türkçe 'i' -> 'İ', yinelenen harf yok!
                let mut drop_cap_glyph: Option<String> = None;
                if p.drop_cap && p.list_kind == ListKind::None && heading_prefix.is_empty() {
                    for (txt, _) in &mut styled_runs {
                        let trimmed_start = txt.trim_start();
                        if let Some(first_ch) = trimmed_start.chars().next() {
                            drop_cap_glyph = Some(anvilwrite_core::transform_text_tr(
                                &first_ch.to_string(),
                                anvilwrite_core::CaseTransform::Uppercase,
                            ));
                            *txt = trimmed_start[first_ch.len_utf8()..].to_string();
                            break;
                        }
                    }
                }
                let dc_pad = if drop_cap_glyph.is_some() {
                    (font_sz * 1.9).clamp(18.0, 44.0)
                } else {
                    0.0
                };
                let max_line_w = (content_w - indent - dc_pad).max(60.0);
                let wrapped_lines = wrap_styled_runs(&styled_runs, max_line_w, &measure_seg_w);

                // Bu paragrafa ait henüz yerleştirilmemiş dipnotları satır yerleşiminden ÖNCE hesapla
                // ki dipnot alt bölgesi gövde metninin/önceki sütunun üzerine binmesin!
                let para_fn_preview: Vec<(usize, String)> = doc
                    .footnotes
                    .iter()
                    .enumerate()
                    .filter(|(fi, f)| f.paragraph_id == p.id && !placed_footnotes[*fi])
                    .map(|(fi, f)| {
                        let fn_num = meta.footnote_numbers.get(fi).copied().unwrap_or(fi + 1);
                        (fn_num, f.text.clone())
                    })
                    .collect();
                if !para_fn_preview.is_empty() && num_cols > 1 && cur_col > 0 {
                    let preview_eff_mb =
                        mb + calc_page_fn_reserve_with(&cur_page_footnotes, &para_fn_preview);
                    if min_y_on_page < preview_eff_mb {
                        finish_and_new_page(&mut pages, &mut pages_links, &mut cur_page_links, &mut cur_page_footnotes, &mut cur_stream, &mut y, &mut cur_col, &mut min_y_on_page);
                    }
                }

                y -= p.space_before_pt;
                let mut drop_cap_floor: Option<(usize, usize, f32)> = None;
                if let Some(ref dc_ch) = drop_cap_glyph {
                    let dc_sz = (font_sz * 2.25).clamp(18.0, 52.0);
                    let cur_eff_mb =
                        mb + calc_page_fn_reserve_with(&cur_page_footnotes, &para_fn_preview);
                    if y - dc_sz < cur_eff_mb {
                        advance_column_or_page(&mut pages, &mut pages_links, &mut cur_page_links, &mut cur_page_footnotes, &mut cur_stream, &mut y, &mut cur_col, &mut min_y_on_page);
                    }
                    let col_left = ml + cur_col as f32 * (content_w + eff_gap);
                    let dc_x = col_left + indent;
                    let dc_y = y - dc_sz * 0.84;
                    drop_cap_floor = Some((pages.len(), cur_col, y - dc_sz - 2.0));
                    cur_stream.push_str(&format!(
                        "q 0.094 0.353 0.741 rg BT /F2 {:.1} Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                        dc_sz,
                        dc_x,
                        dc_y,
                        encode_pdf_tr_bytes(dc_ch)
                    ));
                }
                for (li, line_segs) in wrapped_lines.iter().enumerate() {
                    let cur_eff_mb =
                        mb + calc_page_fn_reserve_with(&cur_page_footnotes, &para_fn_preview);
                    if y - line_h < cur_eff_mb {
                        advance_column_or_page(&mut pages, &mut pages_links, &mut cur_page_links, &mut cur_page_footnotes, &mut cur_stream, &mut y, &mut cur_col, &mut min_y_on_page);
                    }
                    let col_left = ml + cur_col as f32 * (content_w + eff_gap);
                    let col_right = col_left + content_w;
                    let line_top = y;
                    y -= line_h;
                    let dc_line_shift = if drop_cap_glyph.is_some() && li < 2 {
                        dc_pad
                    } else {
                        0.0
                    };
                    let fl_ind = if li == 0 && drop_cap_glyph.is_none() {
                        p.first_line_indent_pt
                    } else {
                        0.0
                    };
                    let mut seg_metrics: Vec<(&str, &TextStyle, f32, f32)> = Vec::with_capacity(line_segs.len());
                    let mut total_line_w = 0.0_f32;
                    for (seg_txt, seg_st) in line_segs {
                        let base_sz = seg_st.font_size.clamp(7.0, 48.0);
                        let eff_sz = if seg_st.superscript || seg_st.subscript {
                            (base_sz * 0.68).max(6.0)
                        } else {
                            base_sz
                        };
                        let sw = measure_seg_w(seg_txt, seg_st, eff_sz);
                        total_line_w += sw;
                        seg_metrics.push((seg_txt.as_str(), seg_st, eff_sz, sw));
                    }
                    let start_x = match p.alignment {
                        Alignment::Center => col_left + ((content_w - total_line_w) * 0.5).max(0.0),
                        Alignment::Right => (col_right - total_line_w).max(col_left),
                        Alignment::Left | Alignment::Justify => col_left + indent + dc_line_shift + fl_ind,
                    };
                    if let Some(shd) = p.shading {
                        cur_stream.push_str(&format!(
                            "q {:.3} {:.3} {:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                            shd.r as f32 / 255.0,
                            shd.g as f32 / 255.0,
                            shd.b as f32 / 255.0,
                            col_left + indent,
                            y - 2.0,
                            (content_w - indent).max(40.0),
                            line_top - y + 2.0
                        ));
                    }
                    let mut cx = start_x;
                    for (seg_txt, seg_st, eff_sz, sw) in seg_metrics {
                        if seg_txt.is_empty() {
                            continue;
                        }
                        let seg_font = match (seg_st.bold, seg_st.italic) {
                            (true, true) => "/F4",
                            (true, false) => "/F2",
                            (false, true) => "/F3",
                            (false, false) => "/F1",
                        };
                        let (sr, sg, sb) = if let Some(c) = seg_st.color {
                            (c.r as f32 / 255.0, c.g as f32 / 255.0, c.b as f32 / 255.0)
                        } else if seg_st.hyperlink.is_some() {
                            (0.094, 0.353, 0.741)
                        } else {
                            (r, g, b)
                        };
                        let y_off = if seg_st.superscript {
                            eff_sz * 0.44
                        } else if seg_st.subscript {
                            -eff_sz * 0.24
                        } else {
                            0.0
                        };
                        if let Some(hl) = seg_st.highlight {
                            cur_stream.push_str(&format!(
                                "q {:.3} {:.3} {:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                                hl.r as f32 / 255.0,
                                hl.g as f32 / 255.0,
                                hl.b as f32 / 255.0,
                                cx,
                                y - 1.5,
                                sw.min((col_right - cx).max(0.0)),
                                eff_sz * 1.08
                            ));
                        }
                        let enc = encode_pdf_tr_bytes(seg_txt);
                        cur_stream.push_str(&format!(
                            "q {:.3} {:.3} {:.3} rg BT {} {:.1} Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                            sr, sg, sb, seg_font, eff_sz, cx, y + y_off, enc
                        ));
                        let end_x = (cx + sw).min(col_right);
                        if seg_st.underline || seg_st.hyperlink.is_some() {
                            cur_stream.push_str(&format!(
                                "q 0.6 w {:.3} {:.3} {:.3} RG {:.2} {:.2} m {:.2} {:.2} l S Q\n",
                                sr, sg, sb, cx, y + y_off - 1.5, end_x, y + y_off - 1.5
                            ));
                        }
                        if seg_st.strikethrough {
                            cur_stream.push_str(&format!(
                                "q 0.6 w {:.3} {:.3} {:.3} RG {:.2} {:.2} m {:.2} {:.2} l S Q\n",
                                sr, sg, sb, cx, y + y_off + eff_sz * 0.32, end_x, y + y_off + eff_sz * 0.32
                            ));
                        }
                        if let Some(ref uri) = seg_st.hyperlink {
                            let u_trim = uri.trim();
                            let u_low = u_trim.to_ascii_lowercase();
                            if (u_low.starts_with("http://")
                                || u_low.starts_with("https://")
                                || u_low.starts_with("mailto:"))
                                && end_x > cx + 1.0
                            {
                                cur_page_links.push(PdfLinkAnnot {
                                    rect: [cx, y - 2.0, end_x, y + eff_sz + 2.0],
                                    uri: u_trim.to_string(),
                                });
                            }
                        }
                        cx += sw;
                    }
                }
                // Bu paragrafa bağlı dipnotları doğrudan bu sayfanın alt dipnot sepetine ekle!
                for (fi, f) in doc.footnotes.iter().enumerate() {
                    if f.paragraph_id == p.id && !placed_footnotes[fi] {
                        placed_footnotes[fi] = true;
                        let fn_num = meta.footnote_numbers.get(fi).copied().unwrap_or(fi + 1);
                        cur_page_footnotes.push((fn_num, f.text.clone()));
                    }
                }
                if let Some((dc_pg, dc_col, dc_bottom)) = drop_cap_floor {
                    if pages.len() == dc_pg && cur_col == dc_col {
                        y = y.min(dc_bottom);
                    }
                }
                y -= p.space_after_pt;
            }
            Block::Table(tbl) => {
                let col_weights = tbl.normalized_col_widths();
                let col_widths_pt: Vec<f32> = col_weights.iter().map(|w| w * content_w).collect();
                let mut col_x_offs: Vec<f32> = Vec::with_capacity(col_widths_pt.len());
                let mut acc_x = 0.0_f32;
                for &cw in &col_widths_pt {
                    col_x_offs.push(acc_x);
                    acc_x += cw;
                }
                let span_width_pt = |c_idx: usize, span: usize| -> f32 {
                    (c_idx..(c_idx + span).min(col_widths_pt.len()))
                        .map(|i| col_widths_pt[i])
                        .sum::<f32>()
                        .max(12.0)
                };
                let row_h = 22.0;
                y -= 6.0;
                if !tbl.caption.trim().is_empty() {
                    if y - 16.0 < eff_mb {
                        advance_column_or_page(&mut pages, &mut pages_links, &mut cur_page_links, &mut cur_page_footnotes, &mut cur_stream, &mut y, &mut cur_col, &mut min_y_on_page);
                    }
                    let col_left = ml + cur_col as f32 * (content_w + eff_gap);
                    y -= 12.0;
                    let enc = encode_pdf_tr_bytes(tbl.caption.trim());
                    cur_stream.push_str(&format!(
                        "q 0.22 0.28 0.36 rg BT /F3 9.5 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                        col_left, y, enc
                    ));
                    y -= 6.0;
                }
                let total_rows = tbl.rows.len();
                let draw_single_row = |stream: &mut String,
                                       row: &[anvilwrite_core::TableCell],
                                       is_hdr: bool,
                                       col_left: f32,
                                       y_top: f32,
                                       max_rows_here: usize,
                                       rem_total_rows: usize| {
                    for (c_idx, cell) in row.iter().enumerate() {
                        if cell.merged_hidden {
                            continue;
                        }
                        let span_cols = cell.col_span.max(1);
                        let span_rows = if is_hdr {
                            1
                        } else {
                            cell.row_span.max(1).min(rem_total_rows).min(max_rows_here)
                        };
                        let cell_w = span_width_pt(c_idx, span_cols);
                        let cell_h = row_h * span_rows as f32;
                        let cell_bottom = y_top - cell_h;
                        let x0 = col_left + col_x_offs.get(c_idx).copied().unwrap_or(0.0);
                        if let Some(shd) = cell.shading {
                            stream.push_str(&format!(
                                "q {:.3} {:.3} {:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                                shd.r as f32 / 255.0,
                                shd.g as f32 / 255.0,
                                shd.b as f32 / 255.0,
                                x0,
                                cell_bottom,
                                cell_w,
                                cell_h
                            ));
                        }
                        if tbl.show_borders {
                            stream.push_str(&format!(
                                "q 0.5 w 0.72 0.75 0.80 RG {:.2} {:.2} {:.2} {:.2} re S Q\n",
                                x0, cell_bottom, cell_w, cell_h
                            ));
                        }
                        let f_tag = if cell.bold || is_hdr { "/F2" } else { "/F1" };
                        let max_c = ((cell_w - 6.0) / 5.2).max(1.0) as usize;
                        let cell_txt: String = cell.text.replace('\n', " ").chars().take(max_c).collect();
                        let approx_tw = (cell_txt.chars().count() as f32) * 4.8;
                        let tx = match cell.alignment {
                            Alignment::Center => x0 + ((cell_w - approx_tw) * 0.5).max(3.0),
                            Alignment::Right => (x0 + cell_w - approx_tw - 4.0).max(x0 + 3.0),
                            Alignment::Left | Alignment::Justify => x0 + 4.0,
                        };
                        let enc = encode_pdf_tr_bytes(&cell_txt);
                        stream.push_str(&format!(
                            "q 0.1 0.12 0.15 rg BT {} 9.5 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                            f_tag,
                            tx,
                            cell_bottom + (cell_h - 9.5) * 0.5 + 1.5,
                            enc
                        ));
                    }
                };
                for (r_idx, row) in tbl.rows.iter().enumerate() {
                    let mut started_new_slice = false;
                    let cur_eff_mb = mb + calc_page_fn_reserve(&cur_page_footnotes);
                    if y - row_h < cur_eff_mb {
                        advance_column_or_page(&mut pages, &mut pages_links, &mut cur_page_links, &mut cur_page_footnotes, &mut cur_stream, &mut y, &mut cur_col, &mut min_y_on_page);
                        started_new_slice = true;
                    }
                    let col_left = ml + cur_col as f32 * (content_w + eff_gap);
                    // Bölünen sayfada `w:tblHeader` (header_row) etkinse ve en az başlık + 1 veri satırı sığıyorsa tekrarla!
                    let post_break_mb = mb + calc_page_fn_reserve(&cur_page_footnotes);
                    if started_new_slice
                        && r_idx > 0
                        && tbl.header_row
                        && !tbl.rows.is_empty()
                        && (y - post_break_mb) >= row_h * 2.0
                    {
                        draw_single_row(&mut cur_stream, &tbl.rows[0], true, col_left, y, 1, 1);
                        y -= row_h;
                    }
                    let row_bottom = y - row_h;
                    let rows_fit_here = ((y - post_break_mb) / row_h).floor().max(1.0) as usize;
                    // Sayfa/sütun bölünmesinde önceki satırdan devam eden dikey birleştirilmiş hücrelerin
                    // kenarlık ve arka plan dolgusunu yeni sayfada da kesintisiz çiz!
                    if started_new_slice && r_idx > 0 {
                        for sr in 0..r_idx {
                            for (sc, owner) in tbl.rows[sr].iter().enumerate() {
                                if owner.merged_hidden {
                                    continue;
                                }
                                let rs = owner.row_span.max(1);
                                if rs > 1 && sr + rs > r_idx {
                                    let rem_rows = (sr + rs - r_idx)
                                        .min(total_rows - r_idx)
                                        .min(rows_fit_here);
                                    let cell_w = span_width_pt(sc, owner.col_span.max(1));
                                    let cell_h = row_h * rem_rows as f32;
                                    let cell_bottom = y - cell_h;
                                    let x0 = col_left + col_x_offs.get(sc).copied().unwrap_or(0.0);
                                    if let Some(shd) = owner.shading {
                                        cur_stream.push_str(&format!(
                                            "q {:.3} {:.3} {:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                                            shd.r as f32 / 255.0,
                                            shd.g as f32 / 255.0,
                                            shd.b as f32 / 255.0,
                                            x0,
                                            cell_bottom,
                                            cell_w,
                                            cell_h
                                        ));
                                    }
                                    if tbl.show_borders {
                                        cur_stream.push_str(&format!(
                                            "q 0.5 w 0.72 0.75 0.80 RG {:.2} {:.2} {:.2} {:.2} re S Q\n",
                                            x0, cell_bottom, cell_w, cell_h
                                        ));
                                    }
                                }
                            }
                        }
                    }
                    draw_single_row(
                        &mut cur_stream,
                        row,
                        r_idx == 0 && tbl.header_row,
                        col_left,
                        y,
                        rows_fit_here,
                        total_rows - r_idx,
                    );
                    y = row_bottom;
                }
                y -= 10.0;
            }
            Block::Image(im) => {
                // Gerçek ISO-32000-1 PDF Image XObject (`/Subtype /Image /ColorSpace /DeviceRGB`)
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
                    let rgb = decoded.to_rgb8();
                    let (px_w, px_h) = rgb.dimensions();
                    let im_name = format!("Im{}", pdf_images.len() + 1);
                    pdf_images.push(PdfImageXObj {
                        name: im_name.clone(),
                        width: px_w,
                        height: px_h,
                        rgb_bytes: rgb.into_raw(),
                    });
                    let draw_decor = |stream: &mut String, x: f32, y_bot: f32, w: f32, h: f32| {
                        if im.drop_shadow
                            || matches!(
                                im.border_style,
                                anvilwrite_core::ImageBorderStyle::ShadowCard
                                    | anvilwrite_core::ImageBorderStyle::Polaroid
                            )
                        {
                            stream.push_str(&format!(
                                "q 0.84 0.86 0.90 rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                                x + 3.0,
                                y_bot - 3.0,
                                w,
                                h
                            ));
                        }
                    };
                    let draw_border = |stream: &mut String, x: f32, y_bot: f32, w: f32, h: f32| {
                        let sw = im.border_style.stroke_pt();
                        if sw > 0.1 {
                            let c = im.border_color;
                            stream.push_str(&format!(
                                "q {:.2} w {:.3} {:.3} {:.3} RG {:.2} {:.2} {:.2} {:.2} re S Q\n",
                                sw,
                                c.r as f32 / 255.0,
                                c.g as f32 / 255.0,
                                c.b as f32 / 255.0,
                                x,
                                y_bot,
                                w,
                                h
                            ));
                        }
                    };
                    let (base_w, base_h) = (im.width_pt.max(24.0), im.height_pt.max(24.0));
                    if im.position_mode == anvilwrite_core::ImagePositionMode::FreeFloating {
                        let max_fw = (page_w - 24.0).max(40.0);
                        let max_fh = (page_h - 24.0).max(40.0);
                        let fk = (max_fw / base_w).min(max_fh / base_h).min(1.0);
                        let draw_w = (base_w * fk).max(24.0);
                        let draw_h = (base_h * fk).max(24.0);
                        let x = im.pos_x_pt.clamp(0.0, (page_w - draw_w).max(0.0));
                        let img_bottom = (page_h - im.pos_y_pt - draw_h).clamp(16.0, (page_h - draw_h).max(16.0));
                        draw_decor(&mut cur_stream, x, img_bottom, draw_w, draw_h);
                        cur_stream.push_str(&format!(
                            "q {:.2} 0 0 {:.2} {:.2} {:.2} cm /{} Do Q\n",
                            draw_w, draw_h, x, img_bottom, im_name
                        ));
                        draw_border(&mut cur_stream, x, img_bottom, draw_w, draw_h);
                        if !im.caption.trim().is_empty() {
                            let enc = encode_pdf_tr_bytes(im.caption.trim());
                            let approx_w = (im.caption.trim().chars().count() as f32) * 4.2;
                            let cx = (x + (draw_w - approx_w) * 0.5).clamp(ml, (page_w - mr - approx_w).max(ml));
                            cur_stream.push_str(&format!(
                                "q 0.35 0.40 0.48 rg BT /F3 8.5 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                                cx,
                                (img_bottom - 11.0).max(10.0),
                                enc
                            ));
                        }
                    } else {
                        // En-boy oranını %100 koruyarak hem genişliğe hem yüksekliğe sığdır!
                        let max_w = content_w;
                        let max_h = (page_h - mt - mb - 44.0).max(60.0);
                        let k = (max_w / base_w).min(max_h / base_h).min(1.0);
                        let draw_w = (base_w * k).max(24.0);
                        let draw_h = (base_h * k).max(24.0);
                        let cap_h = if im.caption.trim().is_empty() { 0.0 } else { 16.0 };
                        if y - (draw_h + cap_h + 10.0) < eff_mb {
                            advance_column_or_page(&mut pages, &mut pages_links, &mut cur_page_links, &mut cur_page_footnotes, &mut cur_stream, &mut y, &mut cur_col, &mut min_y_on_page);
                        }
                        let col_left = ml + cur_col as f32 * (content_w + eff_gap);
                        let col_right = col_left + content_w;
                        let img_bottom = y - draw_h - 4.0;
                        let x = match im.alignment {
                            Alignment::Center => col_left + ((content_w - draw_w) * 0.5).max(0.0),
                            Alignment::Right => (col_right - draw_w).max(col_left),
                            Alignment::Left | Alignment::Justify => col_left,
                        };
                        draw_decor(&mut cur_stream, x, img_bottom, draw_w, draw_h);
                        cur_stream.push_str(&format!(
                            "q {:.2} 0 0 {:.2} {:.2} {:.2} cm /{} Do Q\n",
                            draw_w, draw_h, x, img_bottom, im_name
                        ));
                        draw_border(&mut cur_stream, x, img_bottom, draw_w, draw_h);
                        y = img_bottom - 4.0;
                        if !im.caption.trim().is_empty() {
                            y -= 11.0;
                            let enc = encode_pdf_tr_bytes(im.caption.trim());
                            let approx_w = (im.caption.trim().chars().count() as f32) * 4.5;
                            let cx = col_left + ((content_w - approx_w) * 0.5).max(0.0);
                            cur_stream.push_str(&format!(
                                "q 0.35 0.40 0.48 rg BT /F3 9 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                                cx, y, enc
                            ));
                        }
                        y -= 8.0;
                    }
                } else {
                    let h = 24.0;
                    if y - h < eff_mb {
                        advance_column_or_page(&mut pages, &mut pages_links, &mut cur_page_links, &mut cur_page_footnotes, &mut cur_stream, &mut y, &mut cur_col, &mut min_y_on_page);
                    }
                    let col_left = ml + cur_col as f32 * (content_w + eff_gap);
                    y -= h;
                    let label = format!("[Görsel: {}]", im.filename);
                    let enc = encode_pdf_tr_bytes(&label);
                    cur_stream.push_str(&format!(
                        "q 0.35 0.42 0.52 rg BT /F3 10 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                        col_left, y, enc
                    ));
                    y -= 8.0;
                }
            }
            Block::Chart(ch) => {
                let card_h = 166.0;
                let cap_h = if ch.caption.trim().is_empty() { 0.0 } else { 14.0 };
                if y - (card_h + cap_h + 10.0) < eff_mb {
                    advance_column_or_page(&mut pages, &mut pages_links, &mut cur_page_links, &mut cur_page_footnotes, &mut cur_stream, &mut y, &mut cur_col, &mut min_y_on_page);
                }
                let col_left = ml + cur_col as f32 * (content_w + eff_gap);
                let bottom_y = y - card_h;
                // Kart çerçevesi
                cur_stream.push_str(&format!(
                    "q 0.99 0.99 1.00 rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                    col_left, bottom_y, content_w, card_h
                ));
                cur_stream.push_str(&format!(
                    "q 0.7 w 0.80 0.84 0.89 RG {:.2} {:.2} {:.2} {:.2} re S Q\n",
                    col_left, bottom_y, content_w, card_h
                ));
                // Başlık
                let t_enc = encode_pdf_tr_bytes(&ch.title);
                cur_stream.push_str(&format!(
                    "q 0.12 0.16 0.23 rg BT /F2 10.5 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                    col_left + 12.0,
                    y - 16.0,
                    t_enc
                ));
                let palette: [(f32, f32, f32); 6] = [
                    (0.145, 0.388, 0.922),
                    (0.055, 0.647, 0.914),
                    (0.063, 0.725, 0.506),
                    (0.961, 0.620, 0.043),
                    (0.545, 0.361, 0.965),
                    (0.925, 0.282, 0.600),
                ];
                let safe_val = |v: f64| if v.is_finite() { v } else { 0.0 };
                let max_v = ch
                    .values
                    .iter()
                    .map(|&v| safe_val(v).abs())
                    .fold(0.0_f64, f64::max)
                    .max(1e-9) as f32;
                let n = ch.values.len().max(1);
                let plot_w = (content_w - 28.0).max(20.0);
                let plot_x = col_left + ((content_w - plot_w) * 0.5).max(4.0);
                let plot_base_y = bottom_y + 24.0;
                let plot_h = 104.0;
                match ch.kind {
                    ChartKind::Pie => {
                        // Gerçek dairesel pasta dilimleri + sağda renkli açıklama listesi
                        let sum_v: f64 = ch
                            .values
                            .iter()
                            .map(|&v| safe_val(v).max(0.0))
                            .sum::<f64>()
                            .max(1e-9);
                        let rad = (content_w * 0.16).clamp(16.0, 50.0).min(content_w * 0.25);
                        let cx = col_left + (content_w * 0.24).clamp(rad + 6.0, 92.0_f32.max(rad + 6.0));
                        let cy = bottom_y + 72.0;
                        let mut ang = std::f32::consts::FRAC_PI_2;
                        for (i, (lbl, &raw_val)) in ch.categories.iter().zip(ch.values.iter()).enumerate() {
                            let val = safe_val(raw_val);
                            let frac = (val.max(0.0) / sum_v).clamp(0.0, 1.0) as f32;
                            let sweep = frac * std::f32::consts::TAU;
                            let (cr, cg, cb) = palette[i % palette.len()];
                            if sweep > 0.01 {
                                let steps = ((sweep / 0.14).ceil() as usize).clamp(4, 48);
                                cur_stream.push_str(&format!(
                                    "q {:.3} {:.3} {:.3} rg {:.2} {:.2} m ",
                                    cr, cg, cb, cx, cy
                                ));
                                for s in 0..=steps {
                                    let a = ang - sweep * (s as f32 / steps as f32);
                                    cur_stream.push_str(&format!(
                                        "{:.2} {:.2} l ",
                                        cx + rad * a.cos(),
                                        cy + rad * a.sin()
                                    ));
                                }
                                cur_stream.push_str("h f Q\n");
                            }
                            ang -= sweep;
                            if i < 7 {
                                let ly = y - 36.0 - i as f32 * 16.0;
                                let lx = cx + rad + 18.0;
                                cur_stream.push_str(&format!(
                                    "q {:.3} {:.3} {:.3} rg {:.2} {:.2} 8 8 re f Q\n",
                                    cr, cg, cb, lx, ly
                                ));
                                let short_lbl: String = lbl.chars().take(16).collect();
                                let leg = format!("{} ({:.0}%)", short_lbl, frac * 100.0);
                                cur_stream.push_str(&format!(
                                    "q 0.20 0.24 0.32 rg BT /F1 8.2 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                                    lx + 12.0,
                                    ly + 1.0,
                                    encode_pdf_tr_bytes(&leg)
                                ));
                            }
                        }
                    }
                    ChartKind::Bar => {
                        // Eksen çizgisi
                        cur_stream.push_str(&format!(
                            "q 0.6 w 0.60 0.66 0.74 RG {:.2} {:.2} m {:.2} {:.2} l S Q\n",
                            plot_x,
                            plot_base_y,
                            plot_x + plot_w,
                            plot_base_y
                        ));
                        let slot = plot_w / n as f32;
                        let bw = (slot * 0.58).min(48.0);
                        for (i, (lbl, &raw_val)) in ch.categories.iter().zip(ch.values.iter()).enumerate() {
                            let val = safe_val(raw_val);
                            let bh = ((val.max(0.0) as f32 / max_v) * plot_h).max(2.0);
                            let bx = plot_x + i as f32 * slot + (slot - bw) * 0.5;
                            let (cr, cg, cb) = palette[i % palette.len()];
                            cur_stream.push_str(&format!(
                                "q {:.3} {:.3} {:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                                cr, cg, cb, bx, plot_base_y, bw, bh
                            ));
                            let short_lbl: String = lbl.chars().take(10).collect();
                            cur_stream.push_str(&format!(
                                "q 0.25 0.30 0.38 rg BT /F1 7.8 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                                bx,
                                bottom_y + 10.0,
                                encode_pdf_tr_bytes(&short_lbl)
                            ));
                            cur_stream.push_str(&format!(
                                "q 0.20 0.24 0.32 rg BT /F1 7.5 Tf {:.2} {:.2} Td ({:.0}) Tj ET Q\n",
                                bx + 2.0,
                                plot_base_y + bh + 3.0,
                                val
                            ));
                        }
                    }
                    ChartKind::HorizontalBar => {
                        let row_h = (118.0 / n as f32).min(24.0);
                        let lbl_w = (content_w * 0.36).clamp(30.0, 66.0);
                        let bar_x = col_left + 10.0 + lbl_w;
                        let max_bar_w = (col_left + content_w - 10.0 - bar_x).max(14.0);
                        for (i, (lbl, &raw_val)) in ch.categories.iter().zip(ch.values.iter()).enumerate() {
                            let val = safe_val(raw_val);
                            let by = y - 34.0 - i as f32 * row_h - (row_h * 0.65);
                            let bw = ((val.max(0.0) as f32 / max_v) * max_bar_w).max(2.0);
                            let (cr, cg, cb) = palette[i % palette.len()];
                            let short_lbl: String = lbl.chars().take(11).collect();
                            cur_stream.push_str(&format!(
                                "q 0.25 0.30 0.38 rg BT /F1 8 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                                col_left + 10.0,
                                by + 3.0,
                                encode_pdf_tr_bytes(&short_lbl)
                            ));
                            cur_stream.push_str(&format!(
                                "q {:.3} {:.3} {:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                                cr,
                                cg,
                                cb,
                                bar_x,
                                by,
                                bw,
                                (row_h * 0.62).max(8.0)
                            ));
                        }
                    }
                    ChartKind::Line => {
                        cur_stream.push_str(&format!(
                            "q 0.6 w 0.60 0.66 0.74 RG {:.2} {:.2} m {:.2} {:.2} l S Q\n",
                            plot_x,
                            plot_base_y,
                            plot_x + plot_w,
                            plot_base_y
                        ));
                        let step = if n > 1 { plot_w / (n - 1) as f32 } else { 0.0 };
                        if n > 1 {
                            let mut first = true;
                            cur_stream.push_str("q 1.8 w 0.145 0.388 0.922 RG ");
                            for (i, &raw_val) in ch.values.iter().enumerate() {
                                let val = safe_val(raw_val);
                                let px = plot_x + i as f32 * step;
                                let py = plot_base_y + (val.max(0.0) as f32 / max_v) * plot_h;
                                if first {
                                    cur_stream.push_str(&format!("{:.2} {:.2} m ", px, py));
                                    first = false;
                                } else {
                                    cur_stream.push_str(&format!("{:.2} {:.2} l ", px, py));
                                }
                            }
                            cur_stream.push_str("S Q\n");
                        }
                        for (i, &raw_val) in ch.values.iter().enumerate() {
                            let val = safe_val(raw_val);
                            let px = if n > 1 {
                                plot_x + i as f32 * step
                            } else {
                                plot_x + plot_w * 0.5
                            };
                            let py = plot_base_y + (val.max(0.0) as f32 / max_v) * plot_h;
                            cur_stream.push_str(&format!(
                                "q 0.145 0.388 0.922 rg {:.2} {:.2} 5.0 5.0 re f Q\n",
                                px - 2.5,
                                py - 2.5
                            ));
                        }
                        for (i, lbl) in ch.categories.iter().enumerate() {
                            let px = if n > 1 {
                                plot_x + i as f32 * step
                            } else {
                                plot_x + plot_w * 0.5
                            };
                            let short_lbl: String = lbl.chars().take(8).collect();
                            cur_stream.push_str(&format!(
                                "q 0.25 0.30 0.38 rg BT /F1 7.8 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                                (px - 10.0).max(col_left + 4.0),
                                bottom_y + 10.0,
                                encode_pdf_tr_bytes(&short_lbl)
                            ));
                        }
                    }
                }
                y = bottom_y - 4.0;
                if !ch.caption.trim().is_empty() {
                    y -= 11.0;
                    cur_stream.push_str(&format!(
                        "q 0.35 0.40 0.48 rg BT /F3 8.8 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                        col_left + 8.0,
                        y,
                        encode_pdf_tr_bytes(ch.caption.trim())
                    ));
                }
                y -= 8.0;
            }
            Block::Equation(eq) => {
                let pretty = eq.pretty_unicode();
                let safe_math = pdf_math_ascii_fallback(&pretty);
                let num_reserve = if eq.display_centered { 34.0 } else { 14.0 };
                let usable_w = (content_w - num_reserve - 12.0).max(40.0);
                let max_eq_chars = (usable_w / 5.8).floor().max(8.0) as usize;
                let eq_lines = wrap_text_words(&safe_math, max_eq_chars);
                let line_step = 14.5_f32;
                let box_h = (eq_lines.len().max(1) as f32 * line_step + 15.0).max(30.0);
                if y - box_h < eff_mb {
                    advance_column_or_page(&mut pages, &mut pages_links, &mut cur_page_links, &mut cur_page_footnotes, &mut cur_stream, &mut y, &mut cur_col, &mut min_y_on_page);
                }
                let col_left = ml + cur_col as f32 * (content_w + eff_gap);
                let col_right = col_left + content_w;
                let bottom_y = y - box_h;
                cur_stream.push_str(&format!(
                    "q 0.96 0.97 0.99 rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                    col_left, bottom_y, content_w, box_h
                ));
                cur_stream.push_str(&format!(
                    "q 0.6 w 0.84 0.88 0.93 RG {:.2} {:.2} {:.2} {:.2} re S Q\n",
                    col_left, bottom_y, content_w, box_h
                ));
                let mut ey = y - 18.0;
                for ln in &eq_lines {
                    let approx_w = (ln.chars().count() as f32) * 5.6;
                    let cx = col_left + 8.0 + ((usable_w - approx_w) * 0.5).max(0.0);
                    cur_stream.push_str(&format!(
                        "q 0.10 0.14 0.22 rg BT /F3 11.2 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                        cx,
                        ey,
                        encode_pdf_tr_bytes(ln)
                    ));
                    ey -= line_step;
                }
                if eq.display_centered {
                    let num_s = format!("({})", doc.equation_number(b_idx));
                    cur_stream.push_str(&format!(
                        "q 0.40 0.45 0.52 rg BT /F1 9.5 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                        (col_right - 28.0).max(col_left + 8.0),
                        bottom_y + box_h * 0.5 - 3.5,
                        encode_pdf_tr_bytes(&num_s)
                    ));
                }
                y = bottom_y - 8.0;
            }
            Block::Callout(cb) => {
                let body_lines = wrap_text_words(&cb.body, ((content_w - 24.0) / 5.2).max(12.0) as usize);
                let bg = cb.kind.bg_color();
                let acc = cb.kind.accent_color();
                let title_str = if cb.title.trim().is_empty() {
                    cb.kind.label_tr()
                } else {
                    cb.title.trim()
                };
                let line_step = 13.5_f32;
                let mut line_pos = 0usize;
                let mut first_chunk = true;
                loop {
                    let cur_eff_mb = mb + calc_page_fn_reserve(&cur_page_footnotes);
                    let header_h = if first_chunk { 24.0_f32 } else { 8.0_f32 };
                    let pad_bottom = 10.0_f32;
                    let remaining = body_lines.len().saturating_sub(line_pos);
                    let min_needed = header_h + if remaining > 0 { line_step } else { 0.0 } + pad_bottom;
                    if y - min_needed < cur_eff_mb && y < page_h - mt - 1.0 {
                        advance_column_or_page(&mut pages, &mut pages_links, &mut cur_page_links, &mut cur_page_footnotes, &mut cur_stream, &mut y, &mut cur_col, &mut min_y_on_page);
                    }
                    let cur_eff_mb = mb + calc_page_fn_reserve(&cur_page_footnotes);
                    let avail_h = (y - cur_eff_mb - header_h - pad_bottom).max(line_step);
                    let max_lines_here = (avail_h / line_step).floor().max(1.0) as usize;
                    let take_n = remaining.min(max_lines_here);
                    let chunk_h = header_h + take_n as f32 * line_step + pad_bottom;
                    let col_left = ml + cur_col as f32 * (content_w + eff_gap);
                    let bottom_y = y - chunk_h;
                    cur_stream.push_str(&format!(
                        "q {:.3} {:.3} {:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                        bg.r as f32 / 255.0, bg.g as f32 / 255.0, bg.b as f32 / 255.0,
                        col_left, bottom_y, content_w, chunk_h
                    ));
                    cur_stream.push_str(&format!(
                        "q {:.3} {:.3} {:.3} rg {:.2} {:.2} 3.5 {:.2} re f Q\n",
                        acc.r as f32 / 255.0, acc.g as f32 / 255.0, acc.b as f32 / 255.0,
                        col_left, bottom_y, chunk_h
                    ));
                    let mut ty = if first_chunk {
                        cur_stream.push_str(&format!(
                            "q {:.3} {:.3} {:.3} rg BT /F2 10.5 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                            acc.r as f32 / 255.0, acc.g as f32 / 255.0, acc.b as f32 / 255.0,
                            col_left + 10.0, y - 15.0, encode_pdf_tr_bytes(title_str)
                        ));
                        y - 30.0
                    } else {
                        y - 16.0
                    };
                    for ln in &body_lines[line_pos..line_pos + take_n] {
                        cur_stream.push_str(&format!(
                            "q 0.12 0.14 0.18 rg BT /F1 9.8 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                            col_left + 10.0, ty, encode_pdf_tr_bytes(ln)
                        ));
                        ty -= line_step;
                    }
                    line_pos += take_n;
                    first_chunk = false;
                    y = bottom_y;
                    if line_pos >= body_lines.len() {
                        y -= 8.0;
                        break;
                    }
                    advance_column_or_page(&mut pages, &mut pages_links, &mut cur_page_links, &mut cur_page_footnotes, &mut cur_stream, &mut y, &mut cur_col, &mut min_y_on_page);
                }
            }
            Block::Shape(sh) => {
                let box_h = sh.height_pt.clamp(56.0, 220.0);
                let min_w = content_w.min(160.0);
                let box_w = sh.width_pt.clamp(min_w, content_w);
                if y - box_h < eff_mb {
                    advance_column_or_page(&mut pages, &mut pages_links, &mut cur_page_links, &mut cur_page_footnotes, &mut cur_stream, &mut y, &mut cur_col, &mut min_y_on_page);
                }
                let col_left = ml + cur_col as f32 * (content_w + eff_gap);
                let sx = col_left + (content_w - box_w) * 0.5;
                let bottom_y = y - box_h;
                let ar = sh.accent.r as f32 / 255.0;
                let ag = sh.accent.g as f32 / 255.0;
                let ab = sh.accent.b as f32 / 255.0;
                let tr = 0.88 + ar * 0.12;
                let tg = 0.88 + ag * 0.12;
                let tb = 0.88 + ab * 0.12;
                let title_txt = if sh.title.trim().is_empty() {
                    sh.kind.label_tr()
                } else {
                    sh.title.trim()
                };
                let sub_txt = sh.subtitle.trim();

                match sh.kind {
                    ShapeKind::ProcessBox => {
                        cur_stream.push_str(&format!(
                            "q {:.3} {:.3} {:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                            tr, tg, tb, sx, bottom_y, box_w, box_h
                        ));
                        cur_stream.push_str(&format!(
                            "q 1.4 w {:.3} {:.3} {:.3} RG {:.2} {:.2} {:.2} {:.2} re S Q\n",
                            ar, ag, ab, sx, bottom_y, box_w, box_h
                        ));
                        cur_stream.push_str(&format!(
                            "q {:.3} {:.3} {:.3} rg {:.2} {:.2} 5.0 {:.2} re f Q\n",
                            ar, ag, ab, sx, bottom_y, box_h
                        ));
                        let title_w = (title_txt.chars().count() as f32) * 5.6;
                        let tx = (sx + (box_w - title_w) * 0.5).max(sx + 12.0);
                        cur_stream.push_str(&format!(
                            "q {:.3} {:.3} {:.3} rg BT /F2 11 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                            ar, ag, ab, tx, bottom_y + box_h * 0.56, encode_pdf_tr_bytes(title_txt)
                        ));
                        if !sub_txt.is_empty() {
                            let sub_w = (sub_txt.chars().count() as f32) * 4.5;
                            let stx = (sx + (box_w - sub_w) * 0.5).max(sx + 12.0);
                            cur_stream.push_str(&format!(
                                "q 0.25 0.30 0.38 rg BT /F1 9 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                                stx, bottom_y + box_h * 0.28, encode_pdf_tr_bytes(sub_txt)
                            ));
                        }
                    }
                    ShapeKind::DecisionDiamond => {
                        let cx = sx + box_w * 0.5;
                        let cy = bottom_y + box_h * 0.5;
                        let rx = (box_w * 0.46).clamp(16.0_f32.min(box_w * 0.48), box_w * 0.48);
                        let ry = (box_h * 0.46).max(24.0);
                        cur_stream.push_str(&format!(
                            "q {:.3} {:.3} {:.3} rg 1.4 w {:.3} {:.3} {:.3} RG {:.2} {:.2} m {:.2} {:.2} l {:.2} {:.2} l {:.2} {:.2} l h B Q\n",
                            tr, tg, tb, ar, ag, ab,
                            cx, cy + ry,
                            cx + rx, cy,
                            cx, cy - ry,
                            cx - rx, cy
                        ));
                        let title_w = (title_txt.chars().count() as f32) * 5.4;
                        cur_stream.push_str(&format!(
                            "q {:.3} {:.3} {:.3} rg BT /F2 10.5 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                            ar, ag, ab, (cx - title_w * 0.5).max(sx + 8.0), cy + 4.0, encode_pdf_tr_bytes(title_txt)
                        ));
                        if !sub_txt.is_empty() {
                            let short_sub: String = sub_txt.chars().take(38).collect();
                            let sub_w = (short_sub.chars().count() as f32) * 4.2;
                            cur_stream.push_str(&format!(
                                "q 0.25 0.30 0.38 rg BT /F1 8.5 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                                (cx - sub_w * 0.5).max(sx + 8.0), cy - 11.0, encode_pdf_tr_bytes(&short_sub)
                            ));
                        }
                    }
                    ShapeKind::FlowArrow => {
                        let max_head = (box_w * 0.42).min(56.0).max(12.0);
                        let min_head = max_head.min(28.0);
                        let head_w = (box_w * 0.18).clamp(min_head, max_head);
                        let shaft_end = sx + box_w - head_w;
                        let inset_y = box_h * 0.16;
                        cur_stream.push_str(&format!(
                            "q {:.3} {:.3} {:.3} rg 1.3 w {:.3} {:.3} {:.3} RG {:.2} {:.2} m {:.2} {:.2} l {:.2} {:.2} l {:.2} {:.2} l {:.2} {:.2} l {:.2} {:.2} l {:.2} {:.2} l h B Q\n",
                            tr, tg, tb, ar, ag, ab,
                            sx, bottom_y + inset_y,
                            shaft_end, bottom_y + inset_y,
                            shaft_end, bottom_y,
                            sx + box_w, bottom_y + box_h * 0.5,
                            shaft_end, bottom_y + box_h,
                            shaft_end, bottom_y + box_h - inset_y,
                            sx, bottom_y + box_h - inset_y
                        ));
                        cur_stream.push_str(&format!(
                            "q {:.3} {:.3} {:.3} rg BT /F2 10.5 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                            ar, ag, ab, sx + 14.0, bottom_y + box_h * 0.56, encode_pdf_tr_bytes(title_txt)
                        ));
                        if !sub_txt.is_empty() {
                            cur_stream.push_str(&format!(
                                "q 0.25 0.30 0.38 rg BT /F1 8.8 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                                sx + 14.0, bottom_y + box_h * 0.30, encode_pdf_tr_bytes(sub_txt)
                            ));
                        }
                    }
                    ShapeKind::InfoBanner => {
                        let badge_w = 22.0_f32;
                        cur_stream.push_str(&format!(
                            "q {:.3} {:.3} {:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                            tr, tg, tb, sx, bottom_y, box_w, box_h
                        ));
                        cur_stream.push_str(&format!(
                            "q {:.3} {:.3} {:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                            ar, ag, ab, sx, bottom_y, badge_w, box_h
                        ));
                        cur_stream.push_str(&format!(
                            "q 1.0 w {:.3} {:.3} {:.3} RG {:.2} {:.2} {:.2} {:.2} re S Q\n",
                            ar, ag, ab, sx, bottom_y, box_w, box_h
                        ));
                        cur_stream.push_str(&format!(
                            "q 1 1 1 rg BT /F2 12 Tf {:.2} {:.2} Td (i) Tj ET Q\n",
                            sx + 9.0, bottom_y + box_h * 0.44
                        ));
                        cur_stream.push_str(&format!(
                            "q {:.3} {:.3} {:.3} rg BT /F2 10.8 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                            ar, ag, ab, sx + badge_w + 12.0, bottom_y + box_h * 0.58, encode_pdf_tr_bytes(title_txt)
                        ));
                        if !sub_txt.is_empty() {
                            cur_stream.push_str(&format!(
                                "q 0.20 0.25 0.32 rg BT /F1 9.0 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                                sx + badge_w + 12.0, bottom_y + box_h * 0.28, encode_pdf_tr_bytes(sub_txt)
                            ));
                        }
                    }
                    ShapeKind::ProcessSteps3 => {
                        let steps = sh.process_steps();
                        let header_h = 18.0_f32;
                        cur_stream.push_str(&format!(
                            "q {:.3} {:.3} {:.3} rg BT /F2 10.5 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                            ar, ag, ab, sx, y - 12.0, encode_pdf_tr_bytes(title_txt)
                        ));
                        let step_gap = (box_w * 0.08).clamp(4.0, 18.0);
                        let card_w = ((box_w - 2.0 * step_gap) / 3.0).max(12.0);
                        let card_h = (box_h - header_h - 4.0).max(34.0);
                        let card_y = bottom_y;
                        for (si, st_lbl) in steps.iter().enumerate() {
                            let cx = sx + si as f32 * (card_w + step_gap);
                            cur_stream.push_str(&format!(
                                "q {:.3} {:.3} {:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                                tr, tg, tb, cx, card_y, card_w, card_h
                            ));
                            cur_stream.push_str(&format!(
                                "q 1.1 w {:.3} {:.3} {:.3} RG {:.2} {:.2} {:.2} {:.2} re S Q\n",
                                ar, ag, ab, cx, card_y, card_w, card_h
                            ));
                            cur_stream.push_str(&format!(
                                "q {:.3} {:.3} {:.3} rg {:.2} {:.2} {:.2} 4.0 re f Q\n",
                                ar, ag, ab, cx, card_y + card_h - 4.0, card_w
                            ));
                            let max_st_chars = ((card_w - 10.0) / 4.6).floor().max(3.0) as usize;
                            let short_st: String = st_lbl.chars().take(max_st_chars.min(20)).collect();
                            cur_stream.push_str(&format!(
                                "q 0.14 0.18 0.25 rg BT /F2 8.8 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                                cx + 4.0, card_y + card_h * 0.42, encode_pdf_tr_bytes(&short_st)
                            ));
                            if si < 2 && step_gap >= 6.0 {
                                let ax0 = cx + card_w + 1.5;
                                let ax1 = cx + card_w + step_gap - 1.5;
                                let ay = card_y + card_h * 0.5;
                                let head = (step_gap * 0.35).min(4.5);
                                cur_stream.push_str(&format!(
                                    "q 1.3 w {:.3} {:.3} {:.3} RG {:.2} {:.2} m {:.2} {:.2} l S Q\n",
                                    ar, ag, ab, ax0, ay, ax1, ay
                                ));
                                cur_stream.push_str(&format!(
                                    "q {:.3} {:.3} {:.3} rg {:.2} {:.2} m {:.2} {:.2} l {:.2} {:.2} l h f Q\n",
                                    ar, ag, ab, ax1, ay, ax1 - head, ay + head * 0.78, ax1 - head, ay - head * 0.78
                                ));
                            }
                        }
                    }
                }
                y = bottom_y - 10.0;
            }
        }
        min_y_on_page = min_y_on_page.min(y);
        let _ = (col_left, col_right);
    }

    // Henüz hiçbir sayfaya atanmamış (yetim) dipnotlar varsa son sayfanın alt dipnot sepetine ekle
    for (i, f) in doc.footnotes.iter().enumerate() {
        if !placed_footnotes[i] {
            let fn_num = meta.footnote_numbers.get(i).copied().unwrap_or(i + 1);
            cur_page_footnotes.push((fn_num, f.text.clone()));
        }
    }

    // Sonnotları (SONNOTLAR) belge sonuna Roma rakamlarıyla ekle
    if !doc.endnotes.is_empty() {
        y = y.min(min_y_on_page);
        let cur_eff_mb = mb + calc_page_fn_reserve(&cur_page_footnotes);
        if y - 44.0 < cur_eff_mb || (cur_col > 0 && min_y_on_page - 44.0 < cur_eff_mb) {
            finish_and_new_page(&mut pages, &mut pages_links, &mut cur_page_links, &mut cur_page_footnotes, &mut cur_stream, &mut y, &mut cur_col, &mut min_y_on_page);
        }
        y -= 14.0;
        cur_stream.push_str(&format!(
            "q 0.7 w 0.18 0.33 0.59 RG {:.2} {:.2} m {:.2} {:.2} l S Q\n",
            ml,
            y,
            ml + full_content_w,
            y
        ));
        y -= 15.0;
        cur_stream.push_str(&format!(
            "q 0.18 0.33 0.59 rg BT /F2 10.5 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
            ml,
            y,
            encode_pdf_tr_bytes("SONNOTLAR")
        ));
        y -= 14.0;
        let en_max_chars = (full_content_w / 4.4).floor().max(24.0) as usize;
        for (i, en) in doc.endnotes.iter().enumerate() {
            let en_num = meta.endnote_numbers.get(i).copied().unwrap_or(i + 1);
            let full_line = format!("[{}] {}", anvilwrite_core::format_roman_lower(en_num), en.text);
            for wln in wrap_text_words(&full_line, en_max_chars) {
                let eff = mb + calc_page_fn_reserve(&cur_page_footnotes);
                if y - 12.0 < eff {
                    finish_and_new_page(&mut pages, &mut pages_links, &mut cur_page_links, &mut cur_page_footnotes, &mut cur_stream, &mut y, &mut cur_col, &mut min_y_on_page);
                    y -= 12.0;
                }
                let enc = encode_pdf_tr_bytes(&wln);
                cur_stream.push_str(&format!(
                    "q 0.30 0.34 0.42 rg BT /F1 8.8 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                    ml, y, enc
                ));
                y -= 12.0;
            }
        }
    }

    flush_page_footnotes(&mut cur_stream, &mut cur_page_footnotes);
    pages.push(cur_stream);
    pages_links.push(cur_page_links);
    // Son sayfadan taşan dipnot satırları varsa devam sayfaları üret (hiçbir dipnot satırı silinmez!)
    let mut overflow_guard = 0usize;
    while !cur_page_footnotes.is_empty() && overflow_guard < 32 {
        overflow_guard += 1;
        let mut extra_stream = String::with_capacity(2048);
        let next_idx = pages.len();
        start_page(&mut extra_stream, doc, next_idx);
        flush_page_footnotes(&mut extra_stream, &mut cur_page_footnotes);
        pages.push(extra_stream);
        pages_links.push(Vec::new());
    }

    // Tüm sayfalara dinamik token çözümlü üstbilgi ve "Sayfa X / Y" altbilgisi ekle!
    let total_pages = pages.len();
    let total_display_pages = if meta.total_original_pages > 0 {
        meta.total_original_pages
    } else {
        total_pages
    };
    let file_name = path.file_name().and_then(|s| s.to_str());
    for (p_idx, stream) in pages.iter_mut().enumerate() {
        let orig_page_num = meta
            .page_numbers
            .get(p_idx)
            .copied()
            .unwrap_or(p_idx + 1);
        if orig_page_num == 1 && doc.page_setup.different_first_page {
            continue;
        }
        let raw_hdr = doc.page_setup.header_text.trim();
        if !raw_hdr.is_empty() {
            let resolved_hdr = doc.resolve_header_footer_tokens(
                raw_hdr,
                orig_page_num,
                total_display_pages,
                file_name,
            );
            let h_trim = resolved_hdr.trim();
            if !h_trim.is_empty() {
                let hdr = encode_pdf_tr_bytes(h_trim);
                let approx_w = (h_trim.chars().count() as f32) * 4.5;
                let hx = (page_w - mr - approx_w).max(ml);
                stream.push_str(&format!(
                    "q 0.48 0.48 0.48 rg BT /F1 9 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                    hx,
                    page_h - (mt * 0.55).max(18.0),
                    hdr
                ));
            }
        }
        let raw_ft = doc.page_setup.footer_text.trim();
        let resolved_ft = doc.resolve_header_footer_tokens(
            raw_ft,
            orig_page_num,
            total_display_pages,
            file_name,
        );
        let has_page_tok = Document::template_has_page_token(raw_ft);
        let footer = match (
            resolved_ft.trim().is_empty(),
            doc.page_setup.show_page_numbers && !has_page_tok,
        ) {
            (false, true) => format!(
                "{}  -  Sayfa {} / {}",
                resolved_ft.trim(),
                orig_page_num,
                total_display_pages
            ),
            (false, false) => resolved_ft.trim().to_string(),
            (true, true) => format!("Sayfa {} / {}", orig_page_num, total_display_pages),
            (true, false) => String::new(),
        };
        if !footer.is_empty() {
            let enc = encode_pdf_tr_bytes(&footer);
            let approx_w = (footer.chars().count() as f32) * 4.5;
            let fx = ((page_w - approx_w) * 0.5).max(ml);
            stream.push_str(&format!(
                "q 0.48 0.48 0.48 rg BT /F1 9 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                fx,
                (mb * 0.45).max(16.0),
                enc
            ));
        }
    }

    // PDF 1.4 nesne tablosu ve `xref` inşası (atomik geçici dosya -> sync_all -> MoveFileExW)
    // Obj 1: Catalog, Obj 2: Pages, Obj 3: Turkish Encoding, Obj 4/5/6/7: F1/F2/F3/F4 Fonts
    // Obj 8..(8+N): Gerçek gömülü Image XObject'leri
    // Obj (8+N)..: her sayfa için (Page obj, Content stream obj)
    atomic_fs::write_atomic_with(path, |file| {
        let mut w = BufWriter::with_capacity(128 * 1024, file);
        let mut offsets: Vec<u64> = vec![0]; // 0. serbest nesne
        let mut pos: u64 = 0;

        let write_raw =
            |w: &mut BufWriter<&mut File>, pos: &mut u64, data: &[u8]| -> Result<(), IoError> {
                w.write_all(data)?;
                *pos += data.len() as u64;
                Ok(())
            };

        write_raw(&mut w, &mut pos, b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n")?;

        // Nesne kimlik haritası (sıralı artan ID'ler -> kesin xref tablosu!):
        // 1: Catalog, 2: Pages, 3: Encoding, 4..7: Fonts (/F1../F4)
        // [TTF varsa] 8: ToUnicode, 9..16: 4x (FontDescriptor, FontFile2)
        let first_img_obj_id = if ttf_family.is_some() { 17usize } else { 8usize };
        let mut cursor_obj_id = first_img_obj_id + pdf_images.len();
        let mut page_layouts: Vec<(usize, usize, Vec<usize>)> = Vec::with_capacity(total_pages);
        for i in 0..total_pages {
            let page_id = cursor_obj_id;
            let content_id = cursor_obj_id + 1;
            cursor_obj_id += 2;
            let n_links = pages_links.get(i).map(|v| v.len()).unwrap_or(0);
            let mut annot_ids = Vec::with_capacity(n_links);
            for _ in 0..n_links {
                annot_ids.push(cursor_obj_id);
                cursor_obj_id += 1;
            }
            page_layouts.push((page_id, content_id, annot_ids));
        }

        let kids_str: String = page_layouts
            .iter()
            .map(|(pid, _, _)| format!("{} 0 R", pid))
            .collect::<Vec<_>>()
            .join(" ");

        let emit_obj = |w: &mut BufWriter<&mut File>,
                        id: usize,
                        body: &str,
                        offsets: &mut Vec<u64>,
                        pos: &mut u64|
         -> Result<(), IoError> {
            offsets.push(*pos);
            let head = format!("{} 0 obj\n{}\nendobj\n", id, body);
            write_raw(w, pos, head.as_bytes())
        };

        emit_obj(
            &mut w,
            1,
            "<< /Type /Catalog /Pages 2 0 R >>",
            &mut offsets,
            &mut pos,
        )?;
        emit_obj(
            &mut w,
            2,
            &format!(
                "<< /Type /Pages /Kids [{}] /Count {} >>",
                kids_str, total_pages
            ),
            &mut offsets,
            &mut pos,
        )?;
        // Türkçe özel harf eşlemesi (WinAnsi boş yuvaları kullanılır; 0x80 Euro korunur!):
        // 129=Ğ, 141=ğ, 143=Ş, 144=ş, 157=İ, 173=ı
        emit_obj(
            &mut w,
            3,
            "<< /Type /Encoding /BaseEncoding /WinAnsiEncoding /Differences [129 /Gbreve 141 /gbreve 143 /Scedilla /scedilla 157 /Idotaccent 173 /dotlessi] >>",
            &mut offsets,
            &mut pos,
        )?;

        if let Some(ref fam) = ttf_family {
            let variants = [&fam.regular, &fam.bold, &fam.italic, &fam.bold_italic];
            for (vi, var) in variants.iter().enumerate() {
                let font_id = 4 + vi;
                let fd_id = 9 + vi * 2;
                let widths_str: String = var
                    .widths_256
                    .iter()
                    .map(|w| w.to_string())
                    .collect::<Vec<_>>()
                    .join(" ");
                emit_obj(
                    &mut w,
                    font_id,
                    &format!(
                        "<< /Type /Font /Subtype /TrueType /BaseFont /{} /FirstChar 0 /LastChar 255 /Widths [{}] /FontDescriptor {} 0 R /Encoding 3 0 R /ToUnicode 8 0 R >>",
                        var.base_font, widths_str, fd_id
                    ),
                    &mut offsets,
                    &mut pos,
                )?;
            }
            // Obj 8: `/ToUnicode` CMap (Türkçe kopyala-yapıştır ve arama için)
            let cmap_body = format!(
                "<< /Length {} >>\nstream\n{}endstream",
                fam.to_unicode_cmap.len(),
                fam.to_unicode_cmap
            );
            emit_obj(&mut w, 8, &cmap_body, &mut offsets, &mut pos)?;

            // Obj 9..16: 4 varyant için FontDescriptor + FlateDecode alt-kümelenmiş FontFile2
            for (vi, var) in variants.iter().enumerate() {
                let fd_id = 9 + vi * 2;
                let ff_id = fd_id + 1;
                emit_obj(
                    &mut w,
                    fd_id,
                    &format!(
                        "<< /Type /FontDescriptor /FontName /{} /Flags {} /FontBBox [{} {} {} {}] /ItalicAngle {} /Ascent {} /Descent {} /CapHeight {} /StemV {} /FontFile2 {} 0 R >>",
                        var.base_font,
                        var.flags,
                        var.bbox[0],
                        var.bbox[1],
                        var.bbox[2],
                        var.bbox[3],
                        var.italic_angle,
                        var.ascent,
                        var.descent,
                        var.cap_height,
                        var.stem_v,
                        ff_id
                    ),
                    &mut offsets,
                    &mut pos,
                )?;
                offsets.push(pos);
                let ff_head = format!(
                    "{} 0 obj\n<< /Length {} /Length1 {} /Filter /FlateDecode >>\nstream\n",
                    ff_id,
                    var.compressed_ttf.len(),
                    var.uncompressed_len
                );
                write_raw(&mut w, &mut pos, ff_head.as_bytes())?;
                write_raw(&mut w, &mut pos, &var.compressed_ttf)?;
                write_raw(&mut w, &mut pos, b"\nendstream\nendobj\n")?;
            }
        } else {
            emit_obj(
                &mut w,
                4,
                "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding 3 0 R >>",
                &mut offsets,
                &mut pos,
            )?;
            emit_obj(
                &mut w,
                5,
                "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding 3 0 R >>",
                &mut offsets,
                &mut pos,
            )?;
            emit_obj(
                &mut w,
                6,
                "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Oblique /Encoding 3 0 R >>",
                &mut offsets,
                &mut pos,
            )?;
            emit_obj(
                &mut w,
                7,
                "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-BoldOblique /Encoding 3 0 R >>",
                &mut offsets,
                &mut pos,
            )?;
        }

        // Gömülü Image XObject akışları (ikili RGB8 bayt verisi)
        let mut xobj_entries = String::new();
        for (idx, img) in pdf_images.iter().enumerate() {
            let obj_id = first_img_obj_id + idx;
            offsets.push(pos);
            let header = format!(
                "{} 0 obj\n<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length {} >>\nstream\n",
                obj_id,
                img.width,
                img.height,
                img.rgb_bytes.len()
            );
            write_raw(&mut w, &mut pos, header.as_bytes())?;
            write_raw(&mut w, &mut pos, &img.rgb_bytes)?;
            write_raw(&mut w, &mut pos, b"\nendstream\nendobj\n")?;
            xobj_entries.push_str(&format!("/{} {} 0 R ", img.name, obj_id));
        }
        let xobj_dict = if xobj_entries.is_empty() {
            String::new()
        } else {
            format!(" /XObject << {}>>", xobj_entries)
        };

        for (i, stream) in pages.iter().enumerate() {
            let (page_id, content_id, ref annot_ids) = page_layouts[i];
            let annots_entry = if annot_ids.is_empty() {
                String::new()
            } else {
                let list: String = annot_ids
                    .iter()
                    .map(|aid| format!("{} 0 R", aid))
                    .collect::<Vec<_>>()
                    .join(" ");
                format!(" /Annots [{}]", list)
            };
            emit_obj(
                &mut w,
                page_id,
                &format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources << /Font << /F1 4 0 R /F2 5 0 R /F3 6 0 R /F4 7 0 R >>{} >> /Contents {} 0 R{} >>",
                    page_w, page_h, xobj_dict, content_id, annots_entry
                ),
                &mut offsets,
                &mut pos,
            )?;
            let stream_body = format!(
                "<< /Length {} >>\nstream\n{}endstream",
                stream.len(),
                stream
            );
            emit_obj(&mut w, content_id, &stream_body, &mut offsets, &mut pos)?;
            if let Some(links) = pages_links.get(i) {
                for (&aid, link) in annot_ids.iter().zip(links.iter()) {
                    let esc_uri = escape_pdf_uri(&link.uri);
                    emit_obj(
                        &mut w,
                        aid,
                        &format!(
                            "<< /Type /Annot /Subtype /Link /Rect [{:.2} {:.2} {:.2} {:.2}] /Border [0 0 0] /A << /Type /Action /S /URI /URI ({}) >> >>",
                            link.rect[0], link.rect[1], link.rect[2], link.rect[3], esc_uri
                        ),
                        &mut offsets,
                        &mut pos,
                    )?;
                }
            }
        }

        let xref_pos = pos;
        let total_objs = offsets.len();
        write_raw(
            &mut w,
            &mut pos,
            format!("xref\n0 {}\n0000000000 65535 f \n", total_objs).as_bytes(),
        )?;
        for off in offsets.iter().skip(1) {
            write_raw(
                &mut w,
                &mut pos,
                format!("{:010} 00000 n \n", off).as_bytes(),
            )?;
        }
        write_raw(
            &mut w,
            &mut pos,
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
                total_objs, xref_pos
            )
            .as_bytes(),
        )?;
        w.flush()?;
        Ok(())
    })
}

/// Tek bir Unicode matematik sembolünü okunaklı WinAnsi/ASCII karşılığına çevirir.
fn map_math_unicode_ascii(c: char) -> Option<&'static str> {
    Some(match c {
        '√' => "sqrt",
        '∑' => "SUM",
        '∫' => "INT",
        '∏' => "PROD",
        '∞' => "inf",
        'α' => "alpha",
        'β' => "beta",
        'γ' => "gamma",
        'Γ' => "Gamma",
        'δ' => "delta",
        'Δ' => "Delta",
        'ε' => "eps",
        'θ' => "theta",
        'Θ' => "Theta",
        'λ' => "lambda",
        'Λ' => "Lambda",
        'μ' => "mu",
        'π' => "pi",
        'Π' => "Pi",
        'ρ' => "rho",
        'σ' => "sigma",
        'Σ' => "Sigma",
        'τ' => "tau",
        'φ' => "phi",
        'Φ' => "Phi",
        'ψ' => "psi",
        'ω' => "omega",
        'Ω' => "Omega",
        '≤' => "<=",
        '≥' => ">=",
        '≠' => "!=",
        '≈' => "~=",
        '≡' => "===",
        '→' => "->",
        '←' => "<-",
        '↔' => "<->",
        '⇒' => "=>",
        '⇐' => "<=",
        '⇔' => "<=>",
        '∂' => "d",
        '∇' => "nabla",
        '∀' => "forall",
        '∃' => "exists",
        '∈' => " in ",
        '∉' => " notin ",
        '⊂' => " subset ",
        '∪' => " U ",
        '∩' => " cap ",
        '\u{0302}' => "^",
        '⁰' => "^0",
        '¹' => "^1",
        '²' => "^2",
        '³' => "^3",
        '⁴' => "^4",
        '⁵' => "^5",
        '⁶' => "^6",
        '⁷' => "^7",
        '⁸' => "^8",
        '⁹' => "^9",
        '⁺' => "^+",
        '⁻' => "^-",
        '⁼' => "^=",
        '⁽' => "^(",
        '⁾' => "^)",
        'ⁿ' => "^n",
        'ⁱ' => "^i",
        '₀' => "_0",
        '₁' => "_1",
        '₂' => "_2",
        '₃' => "_3",
        '₄' => "_4",
        '₅' => "_5",
        '₆' => "_6",
        '₇' => "_7",
        '₈' => "_8",
        '₉' => "_9",
        '₊' => "_+",
        '₋' => "_-",
        '₌' => "_=",
        '₍' => "_(",
        '₎' => "_)",
        'ₐ' => "_a",
        'ₑ' => "_e",
        'ₕ' => "_h",
        'ᵢ' => "_i",
        'ₖ' => "_k",
        'ₗ' => "_l",
        'ₘ' => "_m",
        'ₙ' => "_n",
        'ₒ' => "_o",
        'ₚ' => "_p",
        'ᵣ' => "_r",
        'ₛ' => "_s",
        'ₜ' => "_t",
        'ₓ' => "_x",
        '−' => "-",
        '·' | '×' => "*",
        '÷' => "/",
        '±' => "+/-",
        '∓' => "-/+",
        _ => return None,
    })
}

/// WinAnsi Type1 Helvetica fontunun doğrudan desteklemediği Unicode matematik sembollerini okunaklı karşılıklarına çevirir.
pub fn pdf_math_ascii_fallback(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for c in s.chars() {
        if let Some(rep) = map_math_unicode_ascii(c) {
            out.push_str(rep);
        } else {
            out.push(c);
        }
    }
    out
}

/// Türkçe UTF-8 metni özel WinAnsi + AGL Differences kodlamasına ve PDF kaçış dizilerine çevirir.
/// Hiçbir matematik/işaret karakterini (özellikle `U+2212` `−` eksi işareti!) asla sessizce düşürmez.
fn encode_pdf_tr_bytes(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for c in s.chars() {
        let byte = match c {
            // Türkçe özel harfler (Obj 3 /Differences tablosu + WinAnsi)
            'Ğ' => Some(129u8),
            'ğ' => Some(141u8),
            'Ş' => Some(143u8),
            'ş' => Some(144u8),
            'İ' => Some(157u8),
            'ı' => Some(173u8),
            'Ç' => Some(0xC7),
            'ç' => Some(0xE7),
            'Ö' => Some(0xD6),
            'ö' => Some(0xF6),
            'Ü' => Some(0xDC),
            'ü' => Some(0xFC),
            // Unicode eksi işareti (U+2212) ve tire türevleri -> kesin ASCII '-' (0x2D)!
            '\u{2212}' | '\u{2010}' | '\u{2011}' | '\u{2012}' => {
                out.push('-');
                continue;
            }
            // WinAnsi tipografik tire, noktalama, para ve matematik sembolleri
            '\u{2013}' => Some(0x96), // – EN DASH
            '\u{2014}' => Some(0x97), // — EM DASH
            '\u{2018}' => Some(0x91), // ‘ LEFT SINGLE QUOTATION MARK
            '\u{2019}' => Some(0x92), // ’ RIGHT SINGLE QUOTATION MARK
            '\u{201C}' => Some(0x93), // “ LEFT DOUBLE QUOTATION MARK
            '\u{201D}' => Some(0x94), // ” RIGHT DOUBLE QUOTATION MARK
            '\u{2022}' => Some(0x95), // • BULLET
            '\u{2026}' => Some(0x85), // … HORIZONTAL ELLIPSIS
            '\u{2030}' => Some(0x89), // ‰ PER MILLE SIGN
            '\u{2122}' => Some(0x99), // ™ TRADE MARK SIGN
            '€' => Some(0x80),
            '\u{00D7}' => Some(0xD7), // × MULTIPLICATION SIGN
            '\u{00F7}' => Some(0xF7), // ÷ DIVISION SIGN
            '\u{00B1}' => Some(0xB1), // ± PLUS-MINUS SIGN
            '\u{00B7}' => Some(0xB7), // · MIDDLE DOT
            '\u{00A0}' => {
                // NBSP -> temiz ASCII boşluk
                out.push(' ');
                continue;
            }
            '\u{00AD}' => {
                // Soft hyphen: 173 yuvası /dotlessi (ı) için ayrıldığından çakışmayı önle!
                continue;
            }
            '₺' => {
                out.push_str("TL");
                continue;
            }
            // Yaygın matematik/karşılaştırma/ok sembolleri -> güvenli ASCII karşılık (asla boşlukla yutma!)
            '≤' => {
                out.push_str("<=");
                continue;
            }
            '≥' => {
                out.push_str(">=");
                continue;
            }
            '≠' => {
                out.push_str("!=");
                continue;
            }
            '≈' => {
                out.push_str("~=");
                continue;
            }
            '→' => {
                out.push_str("->");
                continue;
            }
            '←' => {
                out.push_str("<-");
                continue;
            }
            '⇒' => {
                out.push_str("=>");
                continue;
            }
            '∞' => {
                out.push_str("inf");
                continue;
            }
            '√' => {
                out.push_str("sqrt");
                continue;
            }
            '∑' => {
                out.push_str("SUM");
                continue;
            }
            '∏' => {
                out.push_str("PROD");
                continue;
            }
            '∫' => {
                out.push_str("INT");
                continue;
            }
            'π' => {
                out.push_str("pi");
                continue;
            }
            'α' => {
                out.push_str("alpha");
                continue;
            }
            'β' => {
                out.push_str("beta");
                continue;
            }
            'γ' => {
                out.push_str("gamma");
                continue;
            }
            'δ' => {
                out.push_str("delta");
                continue;
            }
            'Δ' => {
                out.push_str("Delta");
                continue;
            }
            'ε' => {
                out.push_str("eps");
                continue;
            }
            'θ' => {
                out.push_str("theta");
                continue;
            }
            'λ' => {
                out.push_str("lambda");
                continue;
            }
            'μ' => {
                out.push_str("mu");
                continue;
            }
            'σ' => {
                out.push_str("sigma");
                continue;
            }
            'Σ' => {
                out.push_str("Sigma");
                continue;
            }
            'Ω' => {
                out.push_str("Omega");
                continue;
            }
            '(' => {
                out.push_str("\\(");
                continue;
            }
            ')' => {
                out.push_str("\\)");
                continue;
            }
            '\\' => {
                out.push_str("\\\\");
                continue;
            }
            ch if (ch as u32) >= 32 && (ch as u32) <= 126 => {
                out.push(ch);
                continue;
            }
            ch if (ch as u32) >= 161 && (ch as u32) <= 255 => Some(ch as u8),
            other => {
                if let Some(rep) = map_math_unicode_ascii(other) {
                    for rc in rep.chars() {
                        match rc {
                            '(' => out.push_str("\\("),
                            ')' => out.push_str("\\)"),
                            '\\' => out.push_str("\\\\"),
                            _ => out.push(rc),
                        }
                    }
                    continue;
                }
                Some(b' ')
            }
        };
        if let Some(b) = byte {
            out.push_str(&format!("\\{:03o}", b));
        }
    }
    out
}

fn wrap_text_words(text: &str, max_chars: usize) -> Vec<String> {
    let limit = max_chars.max(8);
    if text.is_empty() {
        return vec![String::new()];
    }
    let mut lines = Vec::new();
    for raw_line in text.split('\n') {
        let mut cur = String::new();
        for word in raw_line.split_whitespace() {
            let w_chars: Vec<char> = word.chars().collect();
            if w_chars.len() > limit {
                // Uzun kesintisiz URL / sözcükleri sayfa taşması olmadan parçala!
                if !cur.is_empty() {
                    lines.push(std::mem::take(&mut cur));
                }
                for chunk in w_chars.chunks(limit) {
                    let s: String = chunk.iter().collect();
                    if chunk.len() == limit {
                        lines.push(s);
                    } else {
                        cur = s;
                    }
                }
                continue;
            }
            if !cur.is_empty() && cur.chars().count() + 1 + w_chars.len() > limit {
                lines.push(std::mem::take(&mut cur));
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(word);
        }
        lines.push(cur);
    }
    lines
}

/// PDF URI kaçış yardımcısı (tıklanabilir `/Subtype /Link` köprü ek açıklamaları için —
/// kontrol karakterlerini temizler, ASCII-dışı UTF-8 baytlarını yüzde-kodlar).
fn escape_pdf_uri(uri: &str) -> String {
    let mut out = String::with_capacity(uri.len() + 16);
    for c in uri.chars() {
        if c.is_control() {
            continue;
        }
        match c {
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\\' => out.push_str("\\\\"),
            ' ' => out.push_str("%20"),
            ch if (ch as u32) >= 33 && (ch as u32) <= 126 => out.push(ch),
            other => {
                let mut buf = [0u8; 4];
                for &b in other.encode_utf8(&mut buf).as_bytes() {
                    out.push_str(&format!("%{:02X}", b));
                }
            }
        }
    }
    out
}

/// `ttf-parser` genişlik ölçümü için WinAnsi+Türkçe ham bayt dizisi üretir (`encode_pdf_tr_bytes` ile birebir uyumlu).
fn encode_pdf_tr_raw_bytes(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for c in s.chars() {
        match c {
            'Ğ' => out.push(129),
            'ğ' => out.push(141),
            'Ş' => out.push(143),
            'ş' => out.push(144),
            'İ' => out.push(157),
            'ı' => out.push(173),
            'Ç' => out.push(0xC7),
            'ç' => out.push(0xE7),
            'Ö' => out.push(0xD6),
            'ö' => out.push(0xF6),
            'Ü' => out.push(0xDC),
            'ü' => out.push(0xFC),
            '\u{2212}' | '\u{2010}' | '\u{2011}' | '\u{2012}' => out.push(b'-'),
            '\u{2013}' => out.push(0x96),
            '\u{2014}' => out.push(0x97),
            '\u{2018}' => out.push(0x91),
            '\u{2019}' => out.push(0x92),
            '\u{201C}' => out.push(0x93),
            '\u{201D}' => out.push(0x94),
            '\u{2022}' => out.push(0x95),
            '\u{2026}' => out.push(0x85),
            '\u{2030}' => out.push(0x89),
            '\u{2122}' => out.push(0x99),
            '€' => out.push(0x80),
            '\u{00D7}' => out.push(0xD7),
            '\u{00F7}' => out.push(0xF7),
            '\u{00B1}' => out.push(0xB1),
            '\u{00B7}' => out.push(0xB7),
            '\u{00A0}' => out.push(b' '),
            '\u{00AD}' => {}
            '₺' => out.extend_from_slice(b"TL"),
            ch if (ch as u32) >= 32 && (ch as u32) <= 126 => out.push(ch as u8),
            ch if (ch as u32) >= 161 && (ch as u32) <= 255 => out.push(ch as u8),
            other => {
                if let Some(rep) = map_math_unicode_ascii(other) {
                    out.extend_from_slice(rep.as_bytes());
                } else {
                    out.push(b' ');
                }
            }
        }
    }
    out
}

/// Paragraf içi çoklu-run akışını gerçek glif/pt genişliğine göre satırlara kaydırır
/// (kalın/italik/renk/köprü/üst-alt simge stilleri satır geçişlerinde kaybolmaz!).
fn wrap_styled_runs<F>(
    runs: &[(String, TextStyle)],
    max_width_pt: f32,
    measure: &F,
) -> Vec<Vec<(String, TextStyle)>>
where
    F: Fn(&str, &TextStyle, f32) -> f32,
{
    let limit_w = max_width_pt.max(40.0);
    let mut lines: Vec<Vec<(String, TextStyle)>> = Vec::new();
    let mut cur_line: Vec<(String, TextStyle)> = Vec::new();
    let mut cur_w = 0.0_f32;

    let push_seg = |line: &mut Vec<(String, TextStyle)>, txt: &str, st: &TextStyle| {
        if txt.is_empty() {
            return;
        }
        if let Some((last_t, last_st)) = line.last_mut() {
            if last_st == st {
                last_t.push_str(txt);
                return;
            }
        }
        line.push((txt.to_string(), st.clone()));
    };

    for (run_txt, st) in runs {
        let base_sz = st.font_size.clamp(7.0, 48.0);
        let eff_sz = if st.superscript || st.subscript {
            (base_sz * 0.68).max(6.0)
        } else {
            base_sz
        };
        let mut sub_lines = run_txt.split('\n').peekable();
        while let Some(part) = sub_lines.next() {
            // Kelime ve boşluk parçalarını (aradaki boşlukları koruyarak) tara
            let mut idx = 0usize;
            let bytes = part.as_bytes();
            while idx < part.len() {
                let is_ws = bytes[idx].is_ascii_whitespace();
                let mut end = idx + part[idx..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                while end < part.len() && (bytes[end].is_ascii_whitespace() == is_ws) {
                    end += part[end..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                }
                let tok = &part[idx..end];
                idx = end;

                let tok_w = measure(tok, st, eff_sz);
                if is_ws {
                    if !cur_line.is_empty() && cur_w + tok_w <= limit_w {
                        push_seg(&mut cur_line, tok, st);
                        cur_w += tok_w;
                    }
                    continue;
                }
                if cur_w > 0.0 && cur_w + tok_w > limit_w {
                    lines.push(std::mem::take(&mut cur_line));
                    cur_w = 0.0;
                }
                if tok_w > limit_w {
                    // Tek bir çok uzun sözcük/URL'yi karakter bazında kır (sayfadan taşmasın!)
                    let mut chunk = String::new();
                    let mut chunk_w = 0.0_f32;
                    for ch in tok.chars() {
                        let mut cbuf = [0u8; 4];
                        let cs = ch.encode_utf8(&mut cbuf);
                        let cw = measure(cs, st, eff_sz);
                        if !chunk.is_empty() && chunk_w + cw > limit_w {
                            push_seg(&mut cur_line, &chunk, st);
                            lines.push(std::mem::take(&mut cur_line));
                            chunk.clear();
                            chunk_w = 0.0;
                            cur_w = 0.0;
                        }
                        chunk.push(ch);
                        chunk_w += cw;
                    }
                    if !chunk.is_empty() {
                        push_seg(&mut cur_line, &chunk, st);
                        cur_w += chunk_w;
                    }
                } else {
                    push_seg(&mut cur_line, tok, st);
                    cur_w += tok_w;
                }
            }
            if sub_lines.peek().is_some() {
                lines.push(std::mem::take(&mut cur_line));
                cur_w = 0.0;
            }
        }
    }
    if !cur_line.is_empty() || lines.is_empty() {
        lines.push(cur_line);
    }
    lines
}
