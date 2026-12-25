//! Zengin pano (Windows `CF_HTML` / `HTML Format` ve `CF_RTF`) çözümleyici ve dışa aktarıcı.
//!
//! Tarayıcılardan, ofis uygulamalarından ve AnvilWrite içi çoklu paragraf seçimlerinden
//! kalın, italik, altı çizili, üstü çizili, başlık (`<h1>`–`<h6>`), liste (`<ul>`/`<ol>`),
//! üst/alt simge, metin rengi ve güvenli köprü (`<a href="...">`) biçimlerini koruyarak
//! `Vec<Paragraph>` üretir ve `CF_HTML` biçimine dışa aktarır.

use anvilwrite_core::{
    Alignment, Block, ColorRgb, ListKind, Paragraph, ParagraphStyle, TextRun, TextStyle,
};

/// Zengin pano DoS / derin iç içe HTML koruma sınırları.
const MAX_CLIPBOARD_HTML_BYTES: usize = 4 * 1024 * 1024;
const MAX_CLIPBOARD_RTF_BYTES: usize = 4 * 1024 * 1024;
const MAX_CLIPBOARD_PARAS: usize = 4096;
const MAX_STYLE_STACK_DEPTH: usize = 64;
const MAX_LIST_STACK_DEPTH: usize = 16;

fn truncate_utf8_safe(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// Pano veya tarayıcıdan gelen `CF_HTML` veya ham HTML parçasını biçimlendirilmiş paragraflara çevirir.
pub fn parse_rich_html_fragment(
    raw_html: &str,
    default_font: &str,
    default_size: f32,
) -> Vec<Paragraph> {
    let capped_raw = truncate_utf8_safe(raw_html, MAX_CLIPBOARD_HTML_BYTES);
    let fragment = extract_cf_html_fragment(capped_raw);
    let mut paras: Vec<Paragraph> = Vec::new();
    let mut next_id: u64 = 1;

    let mut cur_para = Paragraph::new(next_id);
    next_id += 1;
    cur_para.runs.clear();
    let mut cur_text = String::new();
    let mut has_content_in_para = false;

    let base_style = TextStyle::with_defaults(default_font, default_size);
    let mut style_stack: Vec<(String, TextStyle)> = Vec::new();
    let mut cur_style = base_style.clone();
    let mut list_stack: Vec<ListKind> = Vec::new();
    let mut skip_depth: usize = 0;

    let flush_run = |buf: &mut String, para: &mut Paragraph, st: &TextStyle, touched: &mut bool| {
        if !buf.is_empty() {
            para.runs.push(TextRun::new(std::mem::take(buf), st.clone()));
            *touched = true;
        }
    };

    let flush_para = |buf: &mut String,
                      para: &mut Paragraph,
                      st: &TextStyle,
                      touched: &mut bool,
                      paras: &mut Vec<Paragraph>,
                      next_id: &mut u64| {
        flush_run(buf, para, st, touched);
        if *touched || !para.runs.is_empty() {
            para.merge_adjacent_runs();
            // Boş baştaki/sondaki gereksiz tek boşluklu yapay paragrafları atla
            let plain = para.plain_text();
            if !plain.trim().is_empty() && paras.len() < MAX_CLIPBOARD_PARAS {
                let mut done = Paragraph::new(*next_id);
                *next_id += 1;
                done.runs.clear();
                std::mem::swap(para, &mut done);
                paras.push(done);
            } else {
                para.runs.clear();
            }
            *touched = false;
        }
    };

    let bytes = fragment.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len && paras.len() < MAX_CLIPBOARD_PARAS {
        if bytes[i] == b'<' {
            // HTML yorumu: `<!-- ... -->`
            if fragment[i..].starts_with("<!--") {
                if let Some(end_rel) = fragment[i + 4..].find("-->") {
                    i += 4 + end_rel + 3;
                    continue;
                } else {
                    break;
                }
            }
            // Etiket sonunu bul (tırnak içindeki `>` işaretini atlayarak)
            let mut j = i + 1;
            let mut quote: Option<u8> = None;
            while j < len {
                let b = bytes[j];
                if let Some(q) = quote {
                    if b == q {
                        quote = None;
                    }
                } else if b == b'"' || b == b'\'' {
                    quote = Some(b);
                } else if b == b'>' {
                    break;
                }
                j += 1;
            }
            if j >= len {
                break;
            }
            let raw_tag = fragment[i + 1..j].trim();
            i = j + 1;

            if raw_tag.is_empty() || raw_tag.starts_with('!') || raw_tag.starts_with('?') {
                continue;
            }

            let is_closing = raw_tag.starts_with('/');
            let is_self_closing = raw_tag.ends_with('/');
            let inner = raw_tag
                .trim_start_matches('/')
                .trim_end_matches('/')
                .trim();
            let (tag_name_raw, attrs_raw) = match inner.find(|c: char| c.is_ascii_whitespace()) {
                Some(sp) => (&inner[..sp], inner[sp..].trim()),
                None => (inner, ""),
            };
            let tag = tag_name_raw.to_ascii_lowercase();

            if matches!(tag.as_str(), "script" | "style" | "head" | "title" | "noscript" | "xml") {
                if is_closing {
                    skip_depth = skip_depth.saturating_sub(1);
                } else if !is_self_closing {
                    skip_depth += 1;
                }
                continue;
            }
            if skip_depth > 0 {
                continue;
            }

            if is_closing {
                match tag.as_str() {
                    "p" | "div" | "blockquote" | "li" | "tr" | "h1" | "h2" | "h3" | "h4"
                    | "h5" | "h6" | "pre" => {
                        flush_para(
                            &mut cur_text,
                            &mut cur_para,
                            &cur_style,
                            &mut has_content_in_para,
                            &mut paras,
                            &mut next_id,
                        );
                        cur_para.style = ParagraphStyle::Normal;
                        cur_para.alignment = Alignment::Left;
                        cur_para.list_kind = ListKind::None;
                        cur_para.list_level = 0;
                        // Başlık/özel blok stillerini yığından indir
                        if let Some(pos) = style_stack.iter().rposition(|(t, _)| t == &tag) {
                            cur_style = style_stack[pos].1.clone();
                            style_stack.truncate(pos);
                        }
                    }
                    "ul" | "ol" => {
                        list_stack.pop();
                    }
                    _ => {
                        flush_run(&mut cur_text, &mut cur_para, &cur_style, &mut has_content_in_para);
                        if let Some(pos) = style_stack.iter().rposition(|(t, _)| t == &tag) {
                            cur_style = style_stack[pos].1.clone();
                            style_stack.truncate(pos);
                        }
                    }
                }
                continue;
            }

            match tag.as_str() {
                "br" => {
                    flush_para(
                        &mut cur_text,
                        &mut cur_para,
                        &cur_style,
                        &mut has_content_in_para,
                        &mut paras,
                        &mut next_id,
                    );
                }
                "ul" => {
                    if list_stack.len() < MAX_LIST_STACK_DEPTH {
                        list_stack.push(ListKind::Bullet);
                    }
                }
                "ol" => {
                    if list_stack.len() < MAX_LIST_STACK_DEPTH {
                        list_stack.push(ListKind::Numbered);
                    }
                }
                "p" | "div" | "blockquote" | "li" | "tr" | "pre" | "h1" | "h2" | "h3" | "h4"
                | "h5" | "h6" => {
                    flush_para(
                        &mut cur_text,
                        &mut cur_para,
                        &cur_style,
                        &mut has_content_in_para,
                        &mut paras,
                        &mut next_id,
                    );
                    if !is_self_closing && style_stack.len() < MAX_STYLE_STACK_DEPTH {
                        style_stack.push((tag.clone(), cur_style.clone()));
                    }
                    cur_para.alignment = parse_html_align(attrs_raw);
                    if tag == "li" {
                        let lk = list_stack.last().copied().unwrap_or(ListKind::Bullet);
                        cur_para.list_kind = lk;
                        cur_para.list_level = list_stack.len().saturating_sub(1).min(4) as u8;
                    } else if tag == "blockquote" {
                        cur_para.apply_paragraph_style(ParagraphStyle::Quote, default_font);
                        cur_style.italic = true;
                    } else if tag == "pre" {
                        cur_para.apply_paragraph_style(ParagraphStyle::Code, default_font);
                        cur_style.font_family = "Consolas".to_string();
                        cur_style.font_size = 9.5;
                    } else if let Some(h_style) = match tag.as_str() {
                        "h1" => Some(ParagraphStyle::Heading1),
                        "h2" => Some(ParagraphStyle::Heading2),
                        "h3" => Some(ParagraphStyle::Heading3),
                        "h4" => Some(ParagraphStyle::Heading4),
                        "h5" => Some(ParagraphStyle::Heading5),
                        "h6" => Some(ParagraphStyle::Heading6),
                        _ => None,
                    } {
                        cur_para.apply_paragraph_style(h_style, default_font);
                        cur_style.bold = h_style.default_bold();
                        cur_style.italic = h_style.default_italic();
                        cur_style.font_size = h_style.default_font_size();
                        if let Some(c) = h_style.default_color() {
                            cur_style.color = Some(c);
                        }
                    }
                    apply_inline_css_style(attrs_raw, &mut cur_style);
                }
                "td" | "th" => {
                    if !cur_text.is_empty() || !cur_para.runs.is_empty() {
                        cur_text.push('\t');
                    }
                    if tag == "th" && !is_self_closing {
                        flush_run(&mut cur_text, &mut cur_para, &cur_style, &mut has_content_in_para);
                        if style_stack.len() < MAX_STYLE_STACK_DEPTH {
                            style_stack.push((tag.clone(), cur_style.clone()));
                        }
                        cur_style.bold = true;
                    }
                }
                "b" | "strong" => {
                    flush_run(&mut cur_text, &mut cur_para, &cur_style, &mut has_content_in_para);
                    if !is_self_closing && style_stack.len() < MAX_STYLE_STACK_DEPTH {
                        style_stack.push((tag, cur_style.clone()));
                        cur_style.bold = true;
                        apply_inline_css_style(attrs_raw, &mut cur_style);
                    }
                }
                "i" | "em" => {
                    flush_run(&mut cur_text, &mut cur_para, &cur_style, &mut has_content_in_para);
                    if !is_self_closing && style_stack.len() < MAX_STYLE_STACK_DEPTH {
                        style_stack.push((tag, cur_style.clone()));
                        cur_style.italic = true;
                        apply_inline_css_style(attrs_raw, &mut cur_style);
                    }
                }
                "u" | "ins" => {
                    flush_run(&mut cur_text, &mut cur_para, &cur_style, &mut has_content_in_para);
                    if !is_self_closing && style_stack.len() < MAX_STYLE_STACK_DEPTH {
                        style_stack.push((tag, cur_style.clone()));
                        cur_style.underline = true;
                        apply_inline_css_style(attrs_raw, &mut cur_style);
                    }
                }
                "s" | "del" | "strike" => {
                    flush_run(&mut cur_text, &mut cur_para, &cur_style, &mut has_content_in_para);
                    if !is_self_closing && style_stack.len() < MAX_STYLE_STACK_DEPTH {
                        style_stack.push((tag, cur_style.clone()));
                        cur_style.strikethrough = true;
                        apply_inline_css_style(attrs_raw, &mut cur_style);
                    }
                }
                "sup" => {
                    flush_run(&mut cur_text, &mut cur_para, &cur_style, &mut has_content_in_para);
                    if !is_self_closing && style_stack.len() < MAX_STYLE_STACK_DEPTH {
                        style_stack.push((tag, cur_style.clone()));
                        cur_style.superscript = true;
                        cur_style.subscript = false;
                    }
                }
                "sub" => {
                    flush_run(&mut cur_text, &mut cur_para, &cur_style, &mut has_content_in_para);
                    if !is_self_closing && style_stack.len() < MAX_STYLE_STACK_DEPTH {
                        style_stack.push((tag, cur_style.clone()));
                        cur_style.subscript = true;
                        cur_style.superscript = false;
                    }
                }
                "code" => {
                    flush_run(&mut cur_text, &mut cur_para, &cur_style, &mut has_content_in_para);
                    if !is_self_closing && style_stack.len() < MAX_STYLE_STACK_DEPTH {
                        style_stack.push((tag, cur_style.clone()));
                        cur_style.font_family = "Consolas".to_string();
                    }
                }
                "a" => {
                    flush_run(&mut cur_text, &mut cur_para, &cur_style, &mut has_content_in_para);
                    if !is_self_closing && style_stack.len() < MAX_STYLE_STACK_DEPTH {
                        style_stack.push((tag, cur_style.clone()));
                        if let Some(href) = get_html_attr(attrs_raw, "href") {
                            if let Some(safe) = sanitize_clipboard_url(&href) {
                                cur_style.hyperlink = Some(safe);
                                cur_style.underline = true;
                                cur_style.color = Some(ColorRgb::WORD_BLUE);
                            }
                        }
                        apply_inline_css_style(attrs_raw, &mut cur_style);
                    }
                }
                "span" | "font" | "mark" => {
                    flush_run(&mut cur_text, &mut cur_para, &cur_style, &mut has_content_in_para);
                    if !is_self_closing && style_stack.len() < MAX_STYLE_STACK_DEPTH {
                        style_stack.push((tag.clone(), cur_style.clone()));
                        if tag == "mark" {
                            cur_style.highlight = Some(ColorRgb::new(254, 240, 138));
                        }
                        if let Some(col_attr) = get_html_attr(attrs_raw, "color") {
                            if let Some(rgb) = parse_css_color(&col_attr) {
                                cur_style.color = Some(rgb);
                            }
                        }
                        apply_inline_css_style(attrs_raw, &mut cur_style);
                    }
                }
                _ => {}
            }
        } else {
            let next_lt = fragment[i..].find('<').map(|p| i + p).unwrap_or(len);
            if skip_depth == 0 {
                let raw_chunk = &fragment[i..next_lt];
                let decoded = decode_html_entities(raw_chunk);
                for ch in decoded.chars() {
                    if ch == '\r' || ch == '\n' {
                        if !cur_text.is_empty() && !cur_text.ends_with(' ') {
                            cur_text.push(' ');
                        }
                    } else if ch == '\t' {
                        cur_text.push(' ');
                    } else if ch == ' ' {
                        if !cur_text.ends_with(' ') && (!cur_text.is_empty() || !cur_para.runs.is_empty()) {
                            cur_text.push(' ');
                        }
                    } else {
                        cur_text.push(ch);
                    }
                }
            }
            i = next_lt;
        }
    }

    flush_para(
        &mut cur_text,
        &mut cur_para,
        &cur_style,
        &mut has_content_in_para,
        &mut paras,
        &mut next_id,
    );
    paras
}

/// Ham RTF pano içeriğini biçimlendirilmiş paragraf listesine dönüştürür.
pub fn parse_rich_rtf_fragment(raw_rtf: &[u8]) -> Vec<Paragraph> {
    let capped = if raw_rtf.len() > MAX_CLIPBOARD_RTF_BYTES {
        &raw_rtf[..MAX_CLIPBOARD_RTF_BYTES]
    } else {
        raw_rtf
    };
    let doc = crate::rtf_io::parse_rtf_bytes(capped, "Pano");
    doc.blocks
        .into_iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) if !p.plain_text().trim().is_empty() => Some(p),
            _ => None,
        })
        .take(MAX_CLIPBOARD_PARAS)
        .collect()
}

/// Paragraf listesini Windows `CF_HTML` (`HTML Format`, Version:0.9) biçimine dönüştürür.
pub fn export_paragraphs_to_cf_html(paras: &[Paragraph]) -> String {
    let mut frag = String::with_capacity(512);
    for p in paras {
        let tag = match p.style {
            ParagraphStyle::Title | ParagraphStyle::Heading1 => "h1",
            ParagraphStyle::Heading2 => "h2",
            ParagraphStyle::Heading3 => "h3",
            ParagraphStyle::Heading4 => "h4",
            ParagraphStyle::Heading5 => "h5",
            ParagraphStyle::Heading6 => "h6",
            ParagraphStyle::Quote => "blockquote",
            ParagraphStyle::Code => "pre",
            _ => {
                if p.list_kind != ListKind::None {
                    "li"
                } else {
                    "p"
                }
            }
        };
        let list_wrap = match p.list_kind {
            ListKind::Bullet => Some(("<ul>", "</ul>")),
            ListKind::Numbered => Some(("<ol>", "</ol>")),
            ListKind::None => None,
        };
        if let Some((open_l, _)) = list_wrap {
            frag.push_str(open_l);
        }
        let align_attr = match p.alignment {
            Alignment::Left => "",
            Alignment::Center => " style=\"text-align:center\"",
            Alignment::Right => " style=\"text-align:right\"",
            Alignment::Justify => " style=\"text-align:justify\"",
        };
        frag.push_str(&format!("<{}{}>", tag, align_attr));
        for run in &p.runs {
            if run.text.is_empty() {
                continue;
            }
            let st = &run.style;
            let mut styles: Vec<String> = Vec::new();
            if let Some(c) = st.color {
                styles.push(format!("color:#{}", c.to_hex()));
            }
            if let Some(hl) = st.highlight {
                styles.push(format!("background-color:#{}", hl.to_hex()));
            }
            if (st.font_size - 11.0).abs() > 0.4 {
                styles.push(format!("font-size:{:.1}pt", st.font_size));
            }
            let has_link = st
                .hyperlink
                .as_deref()
                .and_then(sanitize_clipboard_url);
            if let Some(ref url) = has_link {
                frag.push_str("<a href=\"");
                push_html_escaped(&mut frag, url);
                frag.push_str("\">");
            }
            if !styles.is_empty() {
                frag.push_str(&format!("<span style=\"{}\">", styles.join(";")));
            }
            if st.bold {
                frag.push_str("<strong>");
            }
            if st.italic {
                frag.push_str("<em>");
            }
            if st.underline {
                frag.push_str("<u>");
            }
            if st.strikethrough {
                frag.push_str("<s>");
            }
            if st.superscript {
                frag.push_str("<sup>");
            } else if st.subscript {
                frag.push_str("<sub>");
            }
            push_html_escaped(&mut frag, &run.text);
            if st.superscript {
                frag.push_str("</sup>");
            } else if st.subscript {
                frag.push_str("</sub>");
            }
            if st.strikethrough {
                frag.push_str("</s>");
            }
            if st.underline {
                frag.push_str("</u>");
            }
            if st.italic {
                frag.push_str("</em>");
            }
            if st.bold {
                frag.push_str("</strong>");
            }
            if !styles.is_empty() {
                frag.push_str("</span>");
            }
            if has_link.is_some() {
                frag.push_str("</a>");
            }
        }
        frag.push_str(&format!("</{}>", tag));
        if let Some((_, close_l)) = list_wrap {
            frag.push_str(close_l);
        }
    }

    let prefix = "<html><body><!--StartFragment-->";
    let suffix = "<!--EndFragment--></body></html>";
    let header_template = "Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n";
    let start_html = header_template.len();
    let start_fragment = start_html + prefix.len();
    let end_fragment = start_fragment + frag.len();
    let end_html = end_fragment + suffix.len();
    format!(
        "Version:0.9\r\nStartHTML:{:010}\r\nEndHTML:{:010}\r\nStartFragment:{:010}\r\nEndFragment:{:010}\r\n{}{}{}",
        start_html, end_html, start_fragment, end_fragment, prefix, frag, suffix
    )
}

fn extract_cf_html_fragment(raw: &str) -> &str {
    if let Some(sf) = raw.find("<!--StartFragment-->") {
        let after = &raw[sf + "<!--StartFragment-->".len()..];
        if let Some(ef) = after.find("<!--EndFragment-->") {
            return &after[..ef];
        }
        return after;
    }
    if let Some(body_idx) = raw.to_ascii_lowercase().find("<body") {
        if let Some(gt) = raw[body_idx..].find('>') {
            let after = &raw[body_idx + gt + 1..];
            if let Some(end_b) = after.to_ascii_lowercase().find("</body>") {
                return &after[..end_b];
            }
            return after;
        }
    }
    if raw.starts_with("Version:") {
        if let Some(lt) = raw.find('<') {
            return &raw[lt..];
        }
    }
    raw
}

fn get_html_attr(attrs: &str, name: &str) -> Option<String> {
    let low = attrs.to_ascii_lowercase();
    let needle = format!("{}=", name.to_ascii_lowercase());
    let mut search_from = 0usize;
    while let Some(rel) = low[search_from..].find(&needle) {
        let pos = search_from + rel;
        let boundary_ok = pos == 0
            || attrs.as_bytes()[pos - 1].is_ascii_whitespace()
            || attrs.as_bytes()[pos - 1] == b';';
        if boundary_ok {
            let val_start = pos + needle.len();
            let rest = attrs[val_start..].trim_start();
            if let Some(stripped) = rest.strip_prefix('"') {
                let end = stripped.find('"').unwrap_or(stripped.len());
                return Some(decode_html_entities(&stripped[..end]));
            } else if let Some(stripped) = rest.strip_prefix('\'') {
                let end = stripped.find('\'').unwrap_or(stripped.len());
                return Some(decode_html_entities(&stripped[..end]));
            } else {
                let end = rest
                    .find(|c: char| c.is_ascii_whitespace())
                    .unwrap_or(rest.len());
                return Some(decode_html_entities(&rest[..end]));
            }
        }
        search_from = pos + needle.len();
    }
    None
}

fn parse_html_align(attrs: &str) -> Alignment {
    if let Some(style) = get_html_attr(attrs, "style") {
        let low = style.to_ascii_lowercase();
        if low.contains("text-align:center") || low.contains("text-align: center") {
            return Alignment::Center;
        }
        if low.contains("text-align:right") || low.contains("text-align: right") {
            return Alignment::Right;
        }
        if low.contains("text-align:justify") || low.contains("text-align: justify") {
            return Alignment::Justify;
        }
    }
    if let Some(al) = get_html_attr(attrs, "align") {
        match al.trim().to_ascii_lowercase().as_str() {
            "center" => return Alignment::Center,
            "right" => return Alignment::Right,
            "justify" => return Alignment::Justify,
            _ => {}
        }
    }
    Alignment::Left
}

fn apply_inline_css_style(attrs: &str, st: &mut TextStyle) {
    let Some(css) = get_html_attr(attrs, "style") else {
        return;
    };
    for decl in css.split(';') {
        let Some((k, v)) = decl.split_once(':') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim().to_ascii_lowercase();
        match key.as_str() {
            "font-weight" => {
                if val.contains("normal")
                    || val.contains("lighter")
                    || val
                        .parse::<u32>()
                        .map(|n| n <= 400)
                        .unwrap_or(false)
                {
                    st.bold = false;
                } else if val.contains("bold")
                    || val
                        .parse::<u32>()
                        .map(|n| n >= 600)
                        .unwrap_or(false)
                {
                    st.bold = true;
                }
            }
            "font-style" => {
                if val.contains("normal") {
                    st.italic = false;
                } else if val.contains("italic") || val.contains("oblique") {
                    st.italic = true;
                }
            }
            "text-decoration" | "text-decoration-line" => {
                if val == "none" || val.split_whitespace().any(|tok| tok == "none") {
                    st.underline = false;
                    st.strikethrough = false;
                }
                if val.contains("underline") {
                    st.underline = true;
                }
                if val.contains("line-through") {
                    st.strikethrough = true;
                }
            }
            "color" => {
                if let Some(rgb) = parse_css_color(&val) {
                    st.color = Some(rgb);
                }
            }
            "background-color" | "background" => {
                if let Some(rgb) = parse_css_color(&val) {
                    // Beyaz veya şeffaf arkaplanları vurgu olarak işaretleme
                    if !(rgb.r > 245 && rgb.g > 245 && rgb.b > 245) {
                        st.highlight = Some(rgb);
                    }
                }
            }
            "font-size" => {
                if let Some(pt_str) = val.strip_suffix("pt") {
                    if let Ok(pt) = pt_str.trim().parse::<f32>() {
                        if pt.is_finite() {
                            st.font_size = pt.clamp(7.0, 48.0);
                        }
                    }
                } else if let Some(px_str) = val.strip_suffix("px") {
                    if let Ok(px) = px_str.trim().parse::<f32>() {
                        if px.is_finite() {
                            st.font_size = (px * 0.75).clamp(7.0, 48.0);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn parse_css_color(val: &str) -> Option<ColorRgb> {
    let t = val.trim().trim_end_matches("!important").trim();
    if let Some(hex) = t.strip_prefix('#') {
        if hex.len() == 6 {
            return ColorRgb::from_hex(hex);
        }
        if hex.len() == 3 && hex.is_ascii() {
            let b = hex.as_bytes();
            let full = format!(
                "{}{}{}{}{}{}",
                b[0] as char, b[0] as char, b[1] as char, b[1] as char, b[2] as char, b[2] as char
            );
            return ColorRgb::from_hex(&full);
        }
    }
    if let Some(inner) = t
        .strip_prefix("rgb(")
        .or_else(|| t.strip_prefix("rgba("))
        .and_then(|s| s.strip_suffix(')'))
    {
        let nums: Vec<u8> = inner
            .split(',')
            .take(3)
            .filter_map(|p| p.trim().parse::<u8>().ok())
            .collect();
        if nums.len() == 3 {
            return Some(ColorRgb::new(nums[0], nums[1], nums[2]));
        }
    }
    None
}

fn sanitize_clipboard_url(url: &str) -> Option<String> {
    let t = url.trim();
    if t.is_empty() || t.len() > 4096 || t.chars().any(|c| c.is_control()) {
        return None;
    }
    let low = t.to_ascii_lowercase();
    if low.starts_with("http://") || low.starts_with("https://") || low.starts_with("mailto:") {
        Some(t.to_string())
    } else {
        None
    }
}

fn decode_html_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp + 1..];
        if let Some(semi) = rest.find(';') {
            if semi <= 12 {
                let ent = &rest[..semi];
                let decoded: Option<char> = match ent {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "nbsp" => Some(' '),
                    "ndash" => Some('–'),
                    "mdash" => Some('—'),
                    "lsquo" => Some('‘'),
                    "rsquo" => Some('’'),
                    "ldquo" => Some('“'),
                    "rdquo" => Some('”'),
                    "hellip" => Some('…'),
                    "euro" => Some('€'),
                    "Ccedil" => Some('Ç'),
                    "ccedil" => Some('ç'),
                    "Ouml" => Some('Ö'),
                    "ouml" => Some('ö'),
                    "Uuml" => Some('Ü'),
                    "uuml" => Some('ü'),
                    _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                        u32::from_str_radix(&ent[2..], 16)
                            .ok()
                            .and_then(char::from_u32)
                    }
                    _ if ent.starts_with('#') => ent[1..]
                        .parse::<u32>()
                        .ok()
                        .and_then(char::from_u32),
                    _ => None,
                };
                if let Some(ch) = decoded {
                    out.push(ch);
                    rest = &rest[semi + 1..];
                    continue;
                }
            }
        }
        out.push('&');
    }
    out.push_str(rest);
    out
}

fn push_html_escaped(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
}
