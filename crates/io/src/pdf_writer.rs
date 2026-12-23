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
    Alignment, Block, Document, ListKind, PageBorderStyle, PT_PER_MM,
};

use crate::IoError;

/// Belgeyi doğrudan geçerli çok sayfalı `.pdf` dosyası olarak yazar.
pub fn write_pdf(doc: &Document, path: &Path) -> Result<(), IoError> {
    let (w_mm, h_mm) = doc.page_setup.dimensions_mm();
    let page_w = w_mm * PT_PER_MM;
    let page_h = h_mm * PT_PER_MM;
    let m = doc.page_setup.margins;
    let ml = m.left_mm * PT_PER_MM;
    let mr = m.right_mm * PT_PER_MM;
    let mt = m.top_mm * PT_PER_MM;
    let mb = m.bottom_mm * PT_PER_MM;
    let content_w = (page_w - ml - mr).max(120.0);

    let mut pages: Vec<String> = Vec::new();
    let mut cur_stream = String::with_capacity(8192);
    let mut y = page_h - mt;

    let start_page = |stream: &mut String, doc: &Document, is_first_page: bool| {
        stream.clear();
        // 1. Özel sayfa arka plan rengi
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
        // 3. Filigran (Watermark — açık gri diyagonal metin)
        if let Some(wm) = &doc.page_setup.watermark {
            let enc = encode_pdf_tr_bytes(&wm.text);
            let cx = page_w * 0.24;
            let cy = page_h * 0.42;
            stream.push_str(&format!(
                "q 0.86 0.88 0.91 rg BT /F2 52 Tf 0.82 0.57 -0.57 0.82 {:.2} {:.2} Tm ({}) Tj ET Q\n",
                cx, cy, enc
            ));
        }
        // 4. Üstbilgi (İlk Sayfa Farklı aktifken kapak sayfasında gizle)
        if !(is_first_page && doc.page_setup.different_first_page)
            && !doc.page_setup.header_text.trim().is_empty()
        {
            let hdr = encode_pdf_tr_bytes(doc.page_setup.header_text.trim());
            stream.push_str(&format!(
                "q 0.48 0.48 0.48 rg BT /F1 9 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                ml,
                page_h - (mt * 0.55).max(18.0),
                hdr
            ));
        }
    };

    start_page(&mut cur_stream, doc, true);

    let finish_and_new_page = |pages: &mut Vec<String>, stream: &mut String, y: &mut f32| {
        pages.push(std::mem::take(stream));
        start_page(stream, doc, false);
        *y = page_h - mt;
    };

    for (b_idx, block) in doc.blocks.iter().enumerate() {
        match block {
            Block::PageBreak => {
                finish_and_new_page(&mut pages, &mut cur_stream, &mut y);
            }
            Block::HorizontalRule => {
                if y - 16.0 < mb {
                    finish_and_new_page(&mut pages, &mut cur_stream, &mut y);
                }
                y -= 8.0;
                cur_stream.push_str(&format!(
                    "q 0.8 w 0.72 0.75 0.78 RG {:.2} {:.2} m {:.2} {:.2} l S Q\n",
                    ml,
                    y,
                    page_w - mr,
                    y
                ));
                y -= 10.0;
            }
            Block::Paragraph(p) => {
                if p.page_break_before && y < page_h - mt - 10.0 {
                    finish_and_new_page(&mut pages, &mut cur_stream, &mut y);
                }
                let st = p.primary_style();
                let font_sz = st.font_size.clamp(7.0, 48.0);
                let font_tag = match (st.bold, st.italic) {
                    (true, _) => "/F2",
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
                let plain = p.plain_text();
                let body_text = if !heading_prefix.is_empty()
                    && !plain.trim_start().starts_with(heading_prefix.trim())
                {
                    format!("{}{}", heading_prefix, plain)
                } else {
                    plain
                };
                let full_text = format!("{}{}", num_prefix, body_text);
                let max_chars =
                    (((content_w - indent).max(60.0)) / (font_sz * 0.50)).floor().max(10.0) as usize;
                let wrapped = wrap_text_words(&full_text, max_chars);

                y -= p.space_before_pt;
                for line in wrapped {
                    if y - line_h < mb {
                        finish_and_new_page(&mut pages, &mut cur_stream, &mut y);
                    }
                    y -= line_h;
                    let approx_w = (line.chars().count() as f32) * font_sz * 0.48;
                    let x = match p.alignment {
                        Alignment::Center => ml + ((content_w - approx_w) * 0.5).max(0.0),
                        Alignment::Right => (page_w - mr - approx_w).max(ml),
                        Alignment::Left | Alignment::Justify => ml + indent,
                    };
                    let enc = encode_pdf_tr_bytes(&line);
                    cur_stream.push_str(&format!(
                        "q {:.3} {:.3} {:.3} rg BT {} {:.1} Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                        r, g, b, font_tag, font_sz, x, y, enc
                    ));
                }
                y -= p.space_after_pt;
            }
            Block::Table(tbl) => {
                let cols = tbl.col_count().max(1);
                let col_w = content_w / cols as f32;
                let row_h = 22.0;
                y -= 6.0;
                if !tbl.caption.trim().is_empty() {
                    if y - 16.0 < mb {
                        finish_and_new_page(&mut pages, &mut cur_stream, &mut y);
                    }
                    y -= 12.0;
                    let enc = encode_pdf_tr_bytes(tbl.caption.trim());
                    cur_stream.push_str(&format!(
                        "q 0.22 0.28 0.36 rg BT /F3 9.5 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                        ml, y, enc
                    ));
                    y -= 6.0;
                }
                for (r_idx, row) in tbl.rows.iter().enumerate() {
                    if y - row_h < mb {
                        finish_and_new_page(&mut pages, &mut cur_stream, &mut y);
                    }
                    let row_bottom = y - row_h;
                    for (c_idx, cell) in row.iter().enumerate() {
                        let x0 = ml + c_idx as f32 * col_w;
                        if let Some(shd) = cell.shading {
                            cur_stream.push_str(&format!(
                                "q {:.3} {:.3} {:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                                shd.r as f32 / 255.0,
                                shd.g as f32 / 255.0,
                                shd.b as f32 / 255.0,
                                x0,
                                row_bottom,
                                col_w,
                                row_h
                            ));
                        }
                        if tbl.show_borders {
                            cur_stream.push_str(&format!(
                                "q 0.5 w 0.72 0.75 0.80 RG {:.2} {:.2} {:.2} {:.2} re S Q\n",
                                x0, row_bottom, col_w, row_h
                            ));
                        }
                        let f_tag = if cell.bold || (r_idx == 0 && tbl.header_row) {
                            "/F2"
                        } else {
                            "/F1"
                        };
                        let max_c = ((col_w - 8.0) / 5.2).max(4.0) as usize;
                        let cell_txt: String = cell.text.replace('\n', " ").chars().take(max_c).collect();
                        let enc = encode_pdf_tr_bytes(&cell_txt);
                        cur_stream.push_str(&format!(
                            "q 0.1 0.12 0.15 rg BT {} 9.5 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                            f_tag,
                            x0 + 4.0,
                            row_bottom + 7.0,
                            enc
                        ));
                    }
                    y = row_bottom;
                }
                y -= 10.0;
            }
            Block::Image(im) => {
                let h = 24.0;
                if y - h < mb {
                    finish_and_new_page(&mut pages, &mut cur_stream, &mut y);
                }
                y -= h;
                let label = if im.caption.trim().is_empty() {
                    format!("[Gömülü Görsel: {}]", im.filename)
                } else {
                    format!("[Görsel: {} — {}]", im.filename, im.caption.trim())
                };
                let enc = encode_pdf_tr_bytes(&label);
                cur_stream.push_str(&format!(
                    "q 0.35 0.42 0.52 rg BT /F3 10 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                    ml, y, enc
                ));
                y -= 8.0;
            }
            Block::Callout(cb) => {
                let body_lines = wrap_text_words(&cb.body, ((content_w - 24.0) / 5.2).max(12.0) as usize);
                let box_h = 24.0 + body_lines.len() as f32 * 13.5 + 10.0;
                if y - box_h < mb {
                    finish_and_new_page(&mut pages, &mut cur_stream, &mut y);
                }
                let bg = cb.kind.bg_color();
                let acc = cb.kind.accent_color();
                let bottom_y = y - box_h;
                cur_stream.push_str(&format!(
                    "q {:.3} {:.3} {:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                    bg.r as f32 / 255.0, bg.g as f32 / 255.0, bg.b as f32 / 255.0,
                    ml, bottom_y, content_w, box_h
                ));
                cur_stream.push_str(&format!(
                    "q {:.3} {:.3} {:.3} rg {:.2} {:.2} 3.5 {:.2} re f Q\n",
                    acc.r as f32 / 255.0, acc.g as f32 / 255.0, acc.b as f32 / 255.0,
                    ml, bottom_y, box_h
                ));
                let title_str = if cb.title.trim().is_empty() { cb.kind.label_tr() } else { cb.title.trim() };
                cur_stream.push_str(&format!(
                    "q {:.3} {:.3} {:.3} rg BT /F2 10.5 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                    acc.r as f32 / 255.0, acc.g as f32 / 255.0, acc.b as f32 / 255.0,
                    ml + 10.0, y - 15.0, encode_pdf_tr_bytes(title_str)
                ));
                let mut ty = y - 30.0;
                for ln in body_lines {
                    cur_stream.push_str(&format!(
                        "q 0.12 0.14 0.18 rg BT /F1 9.8 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                        ml + 10.0, ty, encode_pdf_tr_bytes(&ln)
                    ));
                    ty -= 13.5;
                }
                y = bottom_y - 8.0;
            }
        }
    }

    // Son sayfaya dipnotları ekle
    if !doc.footnotes.is_empty() {
        if y - (doc.footnotes.len() as f32 * 14.0 + 18.0) < mb {
            finish_and_new_page(&mut pages, &mut cur_stream, &mut y);
        }
        y -= 10.0;
        cur_stream.push_str(&format!(
            "q 0.6 w 0.72 0.75 0.78 RG {:.2} {:.2} m {:.2} {:.2} l S Q\n",
            ml,
            y,
            ml + content_w * 0.4,
            y
        ));
        y -= 12.0;
        for (i, f) in doc.footnotes.iter().enumerate() {
            let line = format!("[{}] {}", i + 1, f.text);
            let enc = encode_pdf_tr_bytes(&line);
            cur_stream.push_str(&format!(
                "q 0.38 0.38 0.38 rg BT /F1 8.5 Tf {:.2} {:.2} Td ({}) Tj ET Q\n",
                ml, y, enc
            ));
            y -= 12.0;
        }
    }

    pages.push(cur_stream);

    // Tüm sayfalara gerçek "Sayfa X / Y" altbilgisi ekle (İlk Sayfa Farklı ise 1. sayfada gizle)
    let total_pages = pages.len();
    for (p_idx, stream) in pages.iter_mut().enumerate() {
        if p_idx == 0 && doc.page_setup.different_first_page {
            continue;
        }
        let footer = match (
            doc.page_setup.footer_text.trim().is_empty(),
            doc.page_setup.show_page_numbers,
        ) {
            (false, true) => format!(
                "{}  -  Sayfa {} / {}",
                doc.page_setup.footer_text.trim(),
                p_idx + 1,
                total_pages
            ),
            (false, false) => doc.page_setup.footer_text.trim().to_string(),
            (true, true) => format!("Sayfa {} / {}", p_idx + 1, total_pages),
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

    // PDF 1.4 nesne tablosu ve `xref` inşası
    // Obj 1: Catalog, Obj 2: Pages, Obj 3: Turkish Encoding, Obj 4/5/6: F1/F2/F3 Fonts
    // Obj 7..: her sayfa için (Page obj, Content stream obj)
    let file = File::create(path)?;
    let mut w = BufWriter::with_capacity(128 * 1024, file);
    let mut offsets: Vec<u64> = vec![0]; // 0. serbest nesne
    let mut pos: u64 = 0;

    let write_raw = |w: &mut BufWriter<File>, pos: &mut u64, data: &[u8]| -> Result<(), IoError> {
        w.write_all(data)?;
        *pos += data.len() as u64;
        Ok(())
    };

    write_raw(&mut w, &mut pos, b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n")?;

    let mut page_obj_ids = Vec::with_capacity(total_pages);
    for i in 0..total_pages {
        page_obj_ids.push(7 + i * 2);
    }

    let kids_str: String = page_obj_ids
        .iter()
        .map(|id| format!("{} 0 R", id))
        .collect::<Vec<_>>()
        .join(" ");

    let mut emit_obj =
        |id: usize, body: &str, offsets: &mut Vec<u64>, pos: &mut u64| -> Result<(), IoError> {
            offsets.push(*pos);
            let head = format!("{} 0 obj\n{}\nendobj\n", id, body);
            write_raw(&mut w, pos, head.as_bytes())
        };

    emit_obj(1, "<< /Type /Catalog /Pages 2 0 R >>", &mut offsets, &mut pos)?;
    emit_obj(
        2,
        &format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids_str, total_pages
        ),
        &mut offsets,
        &mut pos,
    )?;
    // Türkçe özel harf eşlemesi: 128..133 -> Ğ ğ Ş ş İ ı
    emit_obj(
        3,
        "<< /Type /Encoding /BaseEncoding /WinAnsiEncoding /Differences [128 /Gbreve /gbreve /Scedilla /scedilla /Idotaccent /dotlessi] >>",
        &mut offsets,
        &mut pos,
    )?;
    emit_obj(
        4,
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding 3 0 R >>",
        &mut offsets,
        &mut pos,
    )?;
    emit_obj(
        5,
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding 3 0 R >>",
        &mut offsets,
        &mut pos,
    )?;
    emit_obj(
        6,
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Oblique /Encoding 3 0 R >>",
        &mut offsets,
        &mut pos,
    )?;

    for (i, stream) in pages.iter().enumerate() {
        let page_id = 7 + i * 2;
        let content_id = page_id + 1;
        emit_obj(
            page_id,
            &format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources << /Font << /F1 4 0 R /F2 5 0 R /F3 6 0 R >> >> /Contents {} 0 R >>",
                page_w, page_h, content_id
            ),
            &mut offsets,
            &mut pos,
        )?;
        let stream_body = format!(
            "<< /Length {} >>\nstream\n{}endstream",
            stream.len(),
            stream
        );
        emit_obj(content_id, &stream_body, &mut offsets, &mut pos)?;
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
}

/// Türkçe UTF-8 metni özel WinAnsi + AGL Differences kodlamasına ve PDF kaçış dizilerine çevirir.
fn encode_pdf_tr_bytes(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for c in s.chars() {
        let byte = match c {
            'Ğ' => Some(128u8),
            'ğ' => Some(129u8),
            'Ş' => Some(130u8),
            'ş' => Some(131u8),
            'İ' => Some(132u8),
            'ı' => Some(133u8),
            'Ç' => Some(0xC7),
            'ç' => Some(0xE7),
            'Ö' => Some(0xD6),
            'ö' => Some(0xF6),
            'Ü' => Some(0xDC),
            'ü' => Some(0xFC),
            '•' => Some(0x95),
            '—' => Some(0x97),
            '–' => Some(0x96),
            '€' => Some(0x80),
            '₺' => {
                out.push_str("TL");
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
            ch if (ch as u32) >= 160 && (ch as u32) <= 255 => Some(ch as u8),
            _ => Some(b' '),
        };
        if let Some(b) = byte {
            out.push_str(&format!("\\{:03o}", b));
        }
    }
    out
}

fn wrap_text_words(text: &str, max_chars: usize) -> Vec<String> {
    if text.is_empty() {
        return vec![String::new()];
    }
    let mut lines = Vec::new();
    for raw_line in text.split('\n') {
        let mut cur = String::new();
        for word in raw_line.split_whitespace() {
            let w_len = word.chars().count();
            if !cur.is_empty() && cur.chars().count() + 1 + w_len > max_chars {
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
