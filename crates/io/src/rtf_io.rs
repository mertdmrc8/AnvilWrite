//! Saf Rust `.rtf` (Rich Text Format) okuyucu ve yazıcı (Türkçe Unicode ve UTF-16 vekil çift destekli).

use std::fs;
use std::path::Path;

use anvilwrite_core::{Alignment, Block, Document, ListKind, Paragraph, ParagraphStyle, TextRun, TextStyle};
use encoding_rs::WINDOWS_1254;

use crate::{atomic_fs, IoError};

/// Belgeyi tam uyumlu `.rtf` dosyasına yazar (`\uXXXX?` Türkçe Unicode destekli).
pub fn write_rtf(doc: &Document, path: &Path) -> Result<(), IoError> {
    let mut out = String::with_capacity(4096);
    out.push_str("{\\rtf1\\ansi\\ansicpg1254\\deff0\n");
    out.push_str(&format!(
        "{{\\fonttbl{{\\f0\\fnil\\fcharset162 {};}}}}\n",
        doc.default_font
    ));
    out.push_str("{\\colortbl;\\red0\\green0\\blue0;\\red24\\green90\\blue189;\\red89\\green89\\blue89;}\n");
    out.push_str("\\viewkind4\\uc1\n");

    for (b_idx, block) in doc.blocks.iter().enumerate() {
        match block {
            Block::PageBreak => out.push_str("\\page\n"),
            Block::HorizontalRule => out.push_str("\\pard\\brdrb\\brdrs\\brdrw10\\brsp20 \\par\n"),
            Block::Paragraph(p) => {
                out.push_str("\\pard");
                match p.alignment {
                    Alignment::Left => out.push_str("\\ql"),
                    Alignment::Center => out.push_str("\\qc"),
                    Alignment::Right => out.push_str("\\qr"),
                    Alignment::Justify => out.push_str("\\qj"),
                }
                if p.space_before_pt > 0.5 {
                    out.push_str(&format!("\\sb{}", (p.space_before_pt * 20.0).round() as u32));
                }
                if p.space_after_pt > 0.5 {
                    out.push_str(&format!("\\sa{}", (p.space_after_pt * 20.0).round() as u32));
                }
                if p.indent_left_pt > 0.5 {
                    out.push_str(&format!("\\li{}", (p.indent_left_pt * 20.0).round() as u32));
                }
                out.push(' ');

                match p.list_kind {
                    ListKind::Bullet => out.push_str("\\u8226? "),
                    ListKind::Numbered => out.push_str(&format!("{}. ", doc.numbered_list_index(b_idx))),
                    ListKind::None => {}
                }

                for run in &p.runs {
                    out.push('{');
                    let st = &run.style;
                    out.push_str(&format!("\\fs{}", (st.font_size * 2.0).round() as u32));
                    if st.bold {
                        out.push_str("\\b");
                    }
                    if st.italic {
                        out.push_str("\\i");
                    }
                    if st.underline {
                        out.push_str("\\ul");
                    }
                    if st.strikethrough {
                        out.push_str("\\strike");
                    }
                    out.push(' ');
                    push_rtf_escaped(&mut out, &run.text);
                    out.push('}');
                }
                out.push_str("\\par\n");
            }
            Block::Table(tbl) => {
                for row in &tbl.rows {
                    out.push_str("\\trowd\\trgaph108");
                    let cols = row.len().max(1);
                    let w = 9000 / cols;
                    for c_idx in 0..cols {
                        out.push_str(&format!("\\cellx{}", (c_idx + 1) * w));
                    }
                    out.push('\n');
                    for cell in row {
                        out.push_str("\\pard\\intbl ");
                        if cell.bold {
                            out.push_str("{\\b ");
                            push_rtf_escaped(&mut out, &cell.text);
                            out.push('}');
                        } else {
                            push_rtf_escaped(&mut out, &cell.text);
                        }
                        out.push_str("\\cell\n");
                    }
                    out.push_str("\\row\n");
                }
            }
            Block::Image(im) => {
                out.push_str("\\pard\\qc [G\\u246?rsel: ");
                push_rtf_escaped(&mut out, &im.filename);
                out.push_str("]\\par\n");
            }
            Block::Callout(cb) => {
                out.push_str("\\pard\\li360{\\b ");
                push_rtf_escaped(&mut out, if cb.title.trim().is_empty() { cb.kind.label_tr() } else { cb.title.trim() });
                out.push_str(": }");
                push_rtf_escaped(&mut out, &cb.body);
                out.push_str("\\par\n");
            }
            Block::Chart(ch) => {
                out.push_str("\\pard\\qc{\\b ");
                push_rtf_escaped(&mut out, &ch.title);
                out.push_str("}\\par\n");
                for (lbl, val) in ch.categories.iter().zip(ch.values.iter()) {
                    out.push_str("\\pard\\li360 ");
                    push_rtf_escaped(&mut out, &format!("{}: {:.1}", lbl, val));
                    out.push_str("\\par\n");
                }
            }
            Block::Equation(eq) => {
                out.push_str("\\pard\\qc{\\i ");
                push_rtf_escaped(&mut out, &eq.pretty_unicode());
                if eq.display_centered {
                    let num = doc.equation_number(b_idx);
                    out.push_str(&format!("   ({})", num));
                }
                out.push_str("}\\par\n");
            }
            Block::Shape(sh) => {
                out.push_str("\\pard\\qc{\\b [");
                push_rtf_escaped(&mut out, sh.kind.label_tr());
                out.push_str("] ");
                push_rtf_escaped(&mut out, &sh.title);
                out.push_str("}\\par\n");
                if !sh.subtitle.trim().is_empty() {
                    out.push_str("\\pard\\qc ");
                    push_rtf_escaped(&mut out, sh.subtitle.trim());
                    out.push_str("\\par\n");
                }
            }
        }
    }

    out.push('}');
    atomic_fs::write_atomic(path, out.as_bytes())?;
    Ok(())
}

/// `.rtf` dosyası için maksimum okuma boyutu (32 MiB — OOM koruması).
const MAX_RTF_BYTES: u64 = 32 * 1024 * 1024;
/// RTF `{ ... }` grup yığını derinlik üst sınırı (OOM / yığın taşması koruması).
const MAX_RTF_STACK_DEPTH: usize = 256;

fn rtf_encoding_for_codepage(cpg: i32) -> &'static encoding_rs::Encoding {
    match cpg {
        1250 => encoding_rs::WINDOWS_1250,
        1251 => encoding_rs::WINDOWS_1251,
        1252 => encoding_rs::WINDOWS_1252,
        1253 => encoding_rs::WINDOWS_1253,
        1254 => encoding_rs::WINDOWS_1254,
        1255 => encoding_rs::WINDOWS_1255,
        1256 => encoding_rs::WINDOWS_1256,
        1257 => encoding_rs::WINDOWS_1257,
        1258 => encoding_rs::WINDOWS_1258,
        65001 => encoding_rs::UTF_8,
        _ => WINDOWS_1254,
    }
}

/// `.rtf` dosyasını okuyarak biçimlendirilmiş `Document` yapısına dönüştürür.
pub fn read_rtf(path: &Path) -> Result<Document, IoError> {
    let meta = fs::metadata(path)?;
    if meta.len() > MAX_RTF_BYTES {
        return Err(IoError::InvalidFormat(format!(
            "RTF dosyası 32 MiB güvenlik sınırını aşıyor ({} bayt).",
            meta.len()
        )));
    }
    let raw = fs::read(path)?;
    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Belge");
    Ok(parse_rtf_bytes(&raw, title))
}

/// Ham RTF bayt dizisini (ör. Windows Pano `CF_RTF`) doğrudan biçimlendirilmiş `Document`'a dönüştürür.
pub fn parse_rtf_bytes(raw: &[u8], title: &str) -> Document {
    let raw_capped = if raw.len() as u64 > MAX_RTF_BYTES {
        &raw[..(MAX_RTF_BYTES as usize)]
    } else {
        raw
    };
    let mut active_enc: &'static encoding_rs::Encoding = WINDOWS_1254;
    // Başlıkta `\ansicpgN` varsa doğru kod sayfasını önceden belirle (ör. 1252, 1254, 1250)
    if let Some(pos) = raw_capped
        .windows(8)
        .take(512)
        .position(|w| w == b"\\ansicpg")
    {
        let mut p = pos + 8;
        let mut digits = String::new();
        while p < raw_capped.len() && raw_capped[p].is_ascii_digit() && digits.len() < 6 {
            digits.push(raw_capped[p] as char);
            p += 1;
        }
        if let Ok(cp) = digits.parse::<i32>() {
            active_enc = rtf_encoding_for_codepage(cp);
        }
    }
    let src = active_enc.decode(raw_capped).0.into_owned();
    let mut doc = Document::new_blank(title, "Calibri", 11.0);
    doc.blocks.clear();

    #[derive(Clone)]
    struct RtfState {
        style: TextStyle,
        align: Alignment,
        skip_group: bool,
        uc: usize,
    }

    let mut stack: Vec<RtfState> = Vec::new();
    let mut state = RtfState {
        style: TextStyle::with_defaults("Calibri", 11.0),
        align: Alignment::Left,
        skip_group: false,
        uc: 1,
    };
    let mut pending_high_surrogate: Option<u16> = None;
    let mut skipped_overflow_depth: usize = 0;

    let mut cur_para = Paragraph::new(doc.alloc_id());
    cur_para.runs.clear();
    let mut cur_buf = String::new();

    let flush_run = |buf: &mut String, para: &mut Paragraph, st: &TextStyle| {
        if !buf.is_empty() {
            para.runs.push(TextRun::new(std::mem::take(buf), st.clone()));
        }
    };

    let bytes = src.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let ch = bytes[i] as char;
        match ch {
            '{' => {
                pending_high_surrogate = None;
                flush_run(&mut cur_buf, &mut cur_para, &state.style);
                if stack.len() < MAX_RTF_STACK_DEPTH {
                    stack.push(state.clone());
                } else {
                    skipped_overflow_depth += 1;
                }
                i += 1;
            }
            '}' => {
                pending_high_surrogate = None;
                flush_run(&mut cur_buf, &mut cur_para, &state.style);
                if skipped_overflow_depth > 0 {
                    skipped_overflow_depth -= 1;
                } else if let Some(prev) = stack.pop() {
                    state = prev;
                }
                i += 1;
            }
            '\r' | '\n' => {
                i += 1;
            }
            '\\' => {
                i += 1;
                if i >= bytes.len() {
                    break;
                }
                let next = bytes[i] as char;
                if matches!(next, '\\' | '{' | '}') {
                    pending_high_surrogate = None;
                    if !state.skip_group {
                        cur_buf.push(next);
                    }
                    i += 1;
                } else if next == '\''
                    && i + 2 < bytes.len()
                    && bytes[i + 1].is_ascii_hexdigit()
                    && bytes[i + 2].is_ascii_hexdigit()
                {
                    pending_high_surrogate = None;
                    if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                        if let Ok(b) = u8::from_str_radix(hex, 16) {
                            if !state.skip_group {
                                let single = [b];
                                let (decoded, _, _) = active_enc.decode(&single);
                                cur_buf.push_str(&decoded);
                            }
                        }
                    }
                    i += 3;
                } else if next == '*' {
                    pending_high_surrogate = None;
                    state.skip_group = true;
                    i += 1;
                } else if next == '~' {
                    pending_high_surrogate = None;
                    if !state.skip_group {
                        cur_buf.push(' ');
                    }
                    i += 1;
                } else if next.is_ascii_alphabetic() {
                    let start = i;
                    while i < bytes.len() && (bytes[i] as char).is_ascii_alphabetic() {
                        i += 1;
                    }
                    let word = &src[start..i];
                    let param_start = i;
                    if i < bytes.len() && (bytes[i] == b'-' || bytes[i].is_ascii_digit()) {
                        i += 1;
                        while i < bytes.len() && bytes[i].is_ascii_digit() {
                            i += 1;
                        }
                    }
                    let param = if i > param_start {
                        src[param_start..i].parse::<i32>().ok()
                    } else {
                        None
                    };
                    if i < bytes.len() && bytes[i] == b' ' {
                        i += 1;
                    }

                    if matches!(
                        word,
                        "fonttbl"
                            | "colortbl"
                            | "stylesheet"
                            | "info"
                            | "pict"
                            | "header"
                            | "headerl"
                            | "headerr"
                            | "headerf"
                            | "footer"
                            | "footerl"
                            | "footerr"
                            | "footerf"
                            | "footnote"
                            | "annotation"
                    ) {
                        pending_high_surrogate = None;
                        state.skip_group = true;
                        continue;
                    }
                    if word == "ansicpg" {
                        if let Some(cp) = param {
                            active_enc = rtf_encoding_for_codepage(cp);
                        }
                        continue;
                    }
                    if state.skip_group {
                        continue;
                    }

                    if word != "u" {
                        pending_high_surrogate = None;
                    }

                    match word {
                        "uc" => {
                            state.uc = param.unwrap_or(1).max(0) as usize;
                        }
                        "plain" => {
                            flush_run(&mut cur_buf, &mut cur_para, &state.style);
                            state.style = TextStyle::with_defaults("Calibri", 11.0);
                        }
                        "u" => {
                            if let Some(code) = param {
                                let u_val = if code < 0 {
                                    (code + 65536) as u32
                                } else {
                                    code as u32
                                };
                                if (0xD800..=0xDBFF).contains(&u_val) {
                                    pending_high_surrogate = Some(u_val as u16);
                                } else if (0xDC00..=0xDFFF).contains(&u_val) {
                                    if let Some(hi) = pending_high_surrogate.take() {
                                        let lo = u_val as u16;
                                        let scalar = 0x10000
                                            + (((hi as u32 - 0xD800) << 10) | (lo as u32 - 0xDC00));
                                        if let Some(c) = char::from_u32(scalar) {
                                            cur_buf.push(c);
                                        }
                                    }
                                } else {
                                    pending_high_surrogate = None;
                                    if let Some(c) = char::from_u32(u_val) {
                                        cur_buf.push(c);
                                    }
                                }
                                // RTF `\ucN` durumuna göre tam `state.uc` adet ANSI yedek karakterini atla (`\uc0` => 0 atla!)
                                for _ in 0..state.uc {
                                    if i >= bytes.len() {
                                        break;
                                    }
                                    if i + 3 < bytes.len()
                                        && bytes[i] == b'\\'
                                        && bytes[i + 1] == b'\''
                                        && bytes[i + 2].is_ascii_hexdigit()
                                        && bytes[i + 3].is_ascii_hexdigit()
                                    {
                                        i += 4;
                                    } else if bytes[i] != b'\\'
                                        && bytes[i] != b'{'
                                        && bytes[i] != b'}'
                                    {
                                        let step = src[i..]
                                            .chars()
                                            .next()
                                            .map(|c| c.len_utf8())
                                            .unwrap_or(1);
                                        i += step;
                                    } else {
                                        break;
                                    }
                                }
                            }
                        }
                        "cell" => {
                            cur_buf.push('\t');
                        }
                        "par" | "line" | "row" => {
                            if word == "row" {
                                if cur_buf.ends_with('\t') {
                                    cur_buf.pop();
                                } else if cur_buf.is_empty() {
                                    if let Some(last) = cur_para.runs.last_mut() {
                                        if last.text.ends_with('\t') {
                                            last.text.pop();
                                        }
                                    }
                                }
                            }
                            flush_run(&mut cur_buf, &mut cur_para, &state.style);
                            cur_para.alignment = state.align;
                            if cur_para.runs.is_empty() {
                                cur_para.runs.push(TextRun::new("", state.style.clone()));
                            }
                            cur_para.merge_adjacent_runs();
                            let done = std::mem::replace(&mut cur_para, Paragraph::new(doc.alloc_id()));
                            cur_para.runs.clear();
                            doc.blocks.push(Block::Paragraph(done));
                        }
                        "page" => {
                            flush_run(&mut cur_buf, &mut cur_para, &state.style);
                            if !cur_para.runs.is_empty() {
                                let done = std::mem::replace(&mut cur_para, Paragraph::new(doc.alloc_id()));
                                cur_para.runs.clear();
                                doc.blocks.push(Block::Paragraph(done));
                            }
                            doc.blocks.push(Block::PageBreak);
                        }
                        "tab" => cur_buf.push('\t'),
                        "b" => {
                            flush_run(&mut cur_buf, &mut cur_para, &state.style);
                            state.style.bold = param != Some(0);
                        }
                        "i" => {
                            flush_run(&mut cur_buf, &mut cur_para, &state.style);
                            state.style.italic = param != Some(0);
                        }
                        "ul" => {
                            flush_run(&mut cur_buf, &mut cur_para, &state.style);
                            state.style.underline = param != Some(0);
                        }
                        "ulnone" => {
                            flush_run(&mut cur_buf, &mut cur_para, &state.style);
                            state.style.underline = false;
                        }
                        "strike" => {
                            flush_run(&mut cur_buf, &mut cur_para, &state.style);
                            state.style.strikethrough = param != Some(0);
                        }
                        "super" => {
                            flush_run(&mut cur_buf, &mut cur_para, &state.style);
                            state.style.superscript = true;
                            state.style.subscript = false;
                        }
                        "sub" => {
                            flush_run(&mut cur_buf, &mut cur_para, &state.style);
                            state.style.subscript = true;
                            state.style.superscript = false;
                        }
                        "nosupersub" => {
                            flush_run(&mut cur_buf, &mut cur_para, &state.style);
                            state.style.superscript = false;
                            state.style.subscript = false;
                        }
                        "fs" => {
                            if let Some(hp) = param {
                                flush_run(&mut cur_buf, &mut cur_para, &state.style);
                                state.style.font_size = (hp as f32 / 2.0).clamp(6.0, 144.0);
                            }
                        }
                        "pard" => state.align = Alignment::Left,
                        "ql" => state.align = Alignment::Left,
                        "qc" => state.align = Alignment::Center,
                        "qr" => state.align = Alignment::Right,
                        "qj" => state.align = Alignment::Justify,
                        _ => {}
                    }
                } else {
                    pending_high_surrogate = None;
                    i += src[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                }
            }
            _ => {
                pending_high_surrogate = None;
                if !state.skip_group {
                    // UTF-8 çok baytlı karakterleri tam oku
                    let rest = &src[i..];
                    if let Some(c) = rest.chars().next() {
                        cur_buf.push(c);
                        i += c.len_utf8();
                    } else {
                        i += 1;
                    }
                } else {
                    i += src[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                }
            }
        }
    }

    flush_run(&mut cur_buf, &mut cur_para, &state.style);
    if !cur_para.runs.is_empty() {
        cur_para.alignment = state.align;
        cur_para.merge_adjacent_runs();
        doc.blocks.push(Block::Paragraph(cur_para));
    }
    if doc.blocks.is_empty() {
        doc.push_paragraph("", ParagraphStyle::Normal);
    }
    doc
}

fn push_rtf_escaped(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\n' => out.push_str("\\line "),
            '\t' => out.push_str("\\tab "),
            ch if (ch as u32) < 128 => out.push(ch),
            ch => {
                let code = ch as u32;
                if code <= 32767 {
                    out.push_str(&format!("\\u{}?", code));
                } else if code <= 65535 {
                    out.push_str(&format!("\\u{}?", (code as i32) - 65536));
                } else {
                    let mut utf16 = [0u16; 2];
                    for unit in ch.encode_utf16(&mut utf16) {
                        let signed = *unit as i16 as i32;
                        out.push_str(&format!("\\u{}?", signed));
                    }
                }
            }
        }
    }
}
