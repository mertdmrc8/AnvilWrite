//! Postalar / Adres Mektup Birleştirme (Mail Merge) motoru.
//!
//! - RFC 4180 uyumlu CSV (virgül `,` veya noktalı virgül `;` ayırıcılı, çok satırlı tırnaklı alan
//!   ve kaçışlı `""` destekli) veri kaynağı okuyucu.
//! - Belgedeki `«AlanAdı»` veya `{{AlanAdı}}` yer tutucularını tek geçişli tarayıcıyla (zincirleme
//!   ikame olmadan) run stillerini bozmadan doldurur.
//! - Dipnotlar, sonnotlar, filigran ve üst/alt bilgiler dahil tüm kayıtları sayfa sonlarıyla tek
//!   belgede birleştirir.

use std::collections::HashMap;

use crate::document::{Block, Document};

/// Adres Mektup Birleştirme tablosu (sütun başlıkları + alıcı kayıtları).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MailMergeData {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl MailMergeData {
    /// Hazır örnek Türkçe alıcı listesi oluşturur.
    pub fn sample() -> Self {
        Self {
            headers: vec![
                "Ad".into(),
                "Soyad".into(),
                "Unvan".into(),
                "Kurum".into(),
                "Tarih".into(),
            ],
            rows: vec![
                vec![
                    "Ayşe".into(),
                    "Yılmaz".into(),
                    "Proje Yöneticisi".into(),
                    "Anvil Teknoloji A.Ş.".into(),
                    "23.12.2026".into(),
                ],
                vec![
                    "Mehmet".into(),
                    "Kaya".into(),
                    "Yazılım Mimarı".into(),
                    "Anadolu Bilişim Ltd.".into(),
                    "23.12.2026".into(),
                ],
                vec![
                    "Zeynep".into(),
                    "Demir".into(),
                    "Akademik Koordinatör".into(),
                    "İstanbul Teknik Enstitüsü".into(),
                    "23.12.2026".into(),
                ],
            ],
        }
    }

    /// RFC 4180 uyumlu CSV metnini (`,` veya `;` ayırıcılı, çok satırlı tırnaklı alanlar ve `""` destekli) ayrıştırır.
    pub fn parse_csv(csv_text: &str) -> Self {
        let cleaned = csv_text.trim_start_matches('\u{FEFF}');
        let delim = detect_csv_delimiter(cleaned);
        let records = parse_csv_records(cleaned, delim);
        let mut iter = records
            .into_iter()
            .filter(|rec| !rec.iter().all(|c| c.trim().is_empty()));
        let Some(headers) = iter.next() else {
            return Self::default();
        };
        let col_count = headers.len();
        let mut rows = Vec::new();
        for mut vals in iter {
            vals.resize(col_count, String::new());
            rows.push(vals);
        }
        Self { headers, rows }
    }

    pub fn is_empty(&self) -> bool {
        self.headers.is_empty() || self.rows.is_empty()
    }
}

/// İlk tırnak-dışı satırdaki `;` ve `,` sayısını karşılaştırarak ayırıcı karakteri belirler.
fn detect_csv_delimiter(input: &str) -> char {
    let mut in_quotes = false;
    let mut semis = 0usize;
    let mut commas = 0usize;
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                } else {
                    in_quotes = false;
                }
            }
        } else {
            match c {
                '"' => in_quotes = true,
                '\r' | '\n' => {
                    if semis > 0 || commas > 0 {
                        break;
                    }
                }
                ';' => semis += 1,
                ',' => commas += 1,
                _ => {}
            }
        }
    }
    if semis > commas {
        ';'
    } else {
        ','
    }
}

/// Tek geçişli RFC 4180 CSV kayıt ayrıştırıcısı (çok satırlı tırnaklı alanları ve `""` kaçışlarını korur).
fn parse_csv_records(input: &str, delim: char) -> Vec<Vec<String>> {
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut was_quoted = false;
    let mut saw_any_char_in_row = false;

    let chars: Vec<char> = input.chars().collect();
    let mut i = 0usize;

    let finish_field = |row: &mut Vec<String>, field: &mut String, was_quoted: &mut bool| {
        let taken = std::mem::take(field);
        if *was_quoted {
            row.push(taken);
        } else {
            row.push(taken.trim().to_string());
        }
        *was_quoted = false;
    };

    while i < chars.len() {
        let c = chars[i];
        if in_quotes {
            if c == '"' {
                if i + 1 < chars.len() && chars[i + 1] == '"' {
                    field.push('"');
                    i += 2;
                    continue;
                }
                in_quotes = false;
            } else if c == '\r' {
                if i + 1 < chars.len() && chars[i + 1] == '\n' {
                    i += 1;
                }
                field.push('\n');
            } else {
                field.push(c);
            }
        } else if c == '"' && field.trim().is_empty() && !was_quoted {
            field.clear();
            in_quotes = true;
            was_quoted = true;
            saw_any_char_in_row = true;
        } else if c == delim {
            finish_field(&mut row, &mut field, &mut was_quoted);
            saw_any_char_in_row = true;
        } else if c == '\r' || c == '\n' {
            if c == '\r' && i + 1 < chars.len() && chars[i + 1] == '\n' {
                i += 1;
            }
            if saw_any_char_in_row || !field.is_empty() || !row.is_empty() {
                finish_field(&mut row, &mut field, &mut was_quoted);
                records.push(std::mem::take(&mut row));
                saw_any_char_in_row = false;
            }
        } else {
            field.push(c);
            saw_any_char_in_row = true;
        }
        i += 1;
    }

    if saw_any_char_in_row || !field.is_empty() || !row.is_empty() {
        finish_field(&mut row, &mut field, &mut was_quoted);
        records.push(row);
    }

    records
}

/// Tek geçişli yer tutucu tarayıcısı (`«Alan»` ve `{{Alan}}`):
/// Bir alanın değeri başka bir `{{DiğerAlan}}` yer tutucusu içerse bile zincirleme ikame YAPMAZ!
fn replace_fields_in_str(s: &str, headers: &[String], row: &[String]) -> String {
    if headers.is_empty() || (!s.contains('«') && !s.contains("{{")) {
        return s.to_string();
    }
    let mut map: HashMap<&str, &str> = HashMap::with_capacity(headers.len());
    for (idx, h) in headers.iter().enumerate() {
        let val = row.get(idx).map(String::as_str).unwrap_or("");
        map.entry(h.as_str()).or_insert(val);
    }

    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    let bytes = s.as_bytes();
    while i < bytes.len() {
        let rest = &s[i..];
        if rest.starts_with("{{") {
            let after_open = &rest[2..];
            if let Some(close_rel) = after_open.find("}}") {
                let candidate = &after_open[..close_rel];
                if !candidate.contains("{{") {
                    if let Some(&val) = map.get(candidate) {
                        out.push_str(val);
                        i += 2 + close_rel + 2;
                        continue;
                    }
                }
            }
            out.push_str("{{");
            i += 2;
        } else if rest.starts_with('«') {
            let open_len = '«'.len_utf8();
            let after_open = &rest[open_len..];
            if let Some(close_rel) = after_open.find('»') {
                let candidate = &after_open[..close_rel];
                if !candidate.contains('«') {
                    if let Some(&val) = map.get(candidate) {
                        out.push_str(val);
                        i += open_len + close_rel + '»'.len_utf8();
                        continue;
                    }
                }
            }
            out.push('«');
            i += open_len;
        } else if let Some(ch) = rest.chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

/// Bir yer tutucunun (`{{...}}` veya `«...»`) birden fazla run sınırına bölünüp bölünmediğini kontrol eder.
fn has_placeholder_split_across_runs(runs: &[crate::TextRun]) -> bool {
    if runs.len() <= 1 {
        return false;
    }
    let mut in_curly = false;
    let mut in_guillemet = false;
    let mut prev_ended_with_brace = false;
    let mut prev_ended_with_close_brace = false;
    for run in runs {
        let t = run.text.as_str();
        if prev_ended_with_brace && t.starts_with('{') {
            return true;
        }
        if prev_ended_with_close_brace && t.starts_with('}') && in_curly {
            return true;
        }
        let bytes = t.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let rest = &t[i..];
            if rest.starts_with("{{") {
                in_curly = true;
                i += 2;
            } else if rest.starts_with("}}") {
                in_curly = false;
                i += 2;
            } else if rest.starts_with('«') {
                in_guillemet = true;
                i += '«'.len_utf8();
            } else if rest.starts_with('»') {
                in_guillemet = false;
                i += '»'.len_utf8();
            } else if let Some(ch) = rest.chars().next() {
                i += ch.len_utf8();
            } else {
                break;
            }
        }
        if in_curly || in_guillemet {
            return true;
        }
        prev_ended_with_brace = t.ends_with('{');
        prev_ended_with_close_brace = t.ends_with('}');
    }
    false
}

/// Şablon belgeyi tek bir alıcı satırıyla birleştirip yeni belge döndürür (run stilleri korunur!).
pub fn merge_document_for_row(
    template: &Document,
    data: &MailMergeData,
    row_idx: usize,
) -> Document {
    let mut out = template.clone();
    let Some(row) = data.rows.get(row_idx) else {
        return out;
    };
    out.title = replace_fields_in_str(&out.title, &data.headers, row);
    out.page_setup.header_text =
        replace_fields_in_str(&out.page_setup.header_text, &data.headers, row);
    out.page_setup.footer_text =
        replace_fields_in_str(&out.page_setup.footer_text, &data.headers, row);
    if let Some(wm) = out.page_setup.watermark.as_mut() {
        wm.text = replace_fields_in_str(&wm.text, &data.headers, row);
    }

    for block in &mut out.blocks {
        match block {
            Block::Paragraph(p) => {
                // Tek geçişli ikame: yer tutucu run sınırına bölünmüşse tek seferde birleşik metin
                // üzerinde, bölünmemişse her run üzerinde tek kez değiştir (asla ikinci kez tarama!).
                if has_placeholder_split_across_runs(&p.runs) {
                    let combined = p.plain_text();
                    let replaced = replace_fields_in_str(&combined, &data.headers, row);
                    if replaced != combined {
                        p.sync_plain_text_smart(replaced);
                    }
                } else {
                    for run in &mut p.runs {
                        run.text = replace_fields_in_str(&run.text, &data.headers, row);
                    }
                }
            }
            Block::Table(t) => {
                t.caption = replace_fields_in_str(&t.caption, &data.headers, row);
                for r in &mut t.rows {
                    for c in r {
                        c.text = replace_fields_in_str(&c.text, &data.headers, row);
                    }
                }
            }
            Block::Callout(cb) => {
                cb.title = replace_fields_in_str(&cb.title, &data.headers, row);
                cb.body = replace_fields_in_str(&cb.body, &data.headers, row);
            }
            Block::Image(im) => {
                im.caption = replace_fields_in_str(&im.caption, &data.headers, row);
            }
            Block::Chart(ch) => {
                ch.title = replace_fields_in_str(&ch.title, &data.headers, row);
                ch.caption = replace_fields_in_str(&ch.caption, &data.headers, row);
            }
            Block::Equation(eq) => {
                eq.label = replace_fields_in_str(&eq.label, &data.headers, row);
            }
            Block::Shape(sh) => {
                sh.title = replace_fields_in_str(&sh.title, &data.headers, row);
                sh.subtitle = replace_fields_in_str(&sh.subtitle, &data.headers, row);
            }
            Block::PageBreak | Block::HorizontalRule => {}
        }
    }

    for f in &mut out.footnotes {
        f.text = replace_fields_in_str(&f.text, &data.headers, row);
    }
    for e in &mut out.endnotes {
        e.text = replace_fields_in_str(&e.text, &data.headers, row);
    }
    for c in &mut out.comments {
        c.text = replace_fields_in_str(&c.text, &data.headers, row);
    }
    out
}

fn rewrite_note_markers_in_para(
    p: &mut crate::Paragraph,
    renames: &[(String, String)],
) {
    if renames.is_empty() {
        return;
    }
    // İki aşamalı yer tutucu değişimi (ör. [1]->[2], [2]->[3] çakışmasın!)
    for run in &mut p.runs {
        if !run.style.superscript {
            continue;
        }
        for (i, (old_m, _)) in renames.iter().enumerate() {
            if run.text.contains(old_m.as_str()) {
                let tok = format!("\u{E000}MMNOTE_{}\u{E001}", i);
                run.text = run.text.replace(old_m.as_str(), &tok);
            }
        }
        for (i, (_, new_m)) in renames.iter().enumerate() {
            let tok = format!("\u{E000}MMNOTE_{}\u{E001}", i);
            if run.text.contains(&tok) {
                run.text = run.text.replace(&tok, new_m.as_str());
            }
        }
    }
}

/// Tüm alıcı kayıtlarını sayfa sonlarıyla (`Block::PageBreak`) tek bir birleşik belgede toplar!
pub fn merge_all_rows_into_document(template: &Document, data: &MailMergeData) -> Document {
    if data.is_empty() {
        return template.clone();
    }
    let mut combined = merge_document_for_row(template, data, 0);
    combined.title = format!("{} (Birleştirilmiş — {} Kayıt)", template.title, data.rows.len());

    for r_idx in 1..data.rows.len() {
        let one = merge_document_for_row(template, data, r_idx);
        combined.blocks.push(Block::PageBreak);
        let start_block_idx = combined.blocks.len();
        let fn_base = combined.footnotes.len();
        let en_base = combined.endnotes.len();
        let mut para_id_map: HashMap<u64, u64> = HashMap::new();
        for mut b in one.blocks {
            // Benzersiz blok kimlikleri ata ve paragraf kimlik eşlemesini kaydet
            match &mut b {
                Block::Paragraph(p) => {
                    let old_id = p.id;
                    let new_id = combined.alloc_id();
                    p.id = new_id;
                    para_id_map.insert(old_id, new_id);
                }
                Block::Table(t) => t.id = combined.alloc_id(),
                Block::Image(im) => im.id = combined.alloc_id(),
                Block::Callout(cb) => cb.id = combined.alloc_id(),
                Block::Chart(ch) => ch.id = combined.alloc_id(),
                Block::Equation(eq) => eq.id = combined.alloc_id(),
                Block::Shape(sh) => sh.id = combined.alloc_id(),
                Block::PageBreak | Block::HorizontalRule => {}
            }
            combined.blocks.push(b);
        }
        let fallback_pid = para_id_map.values().next().copied().unwrap_or(1);

        let mut note_renames: Vec<(String, String)> = Vec::new();
        for (fi, mut f) in one.footnotes.into_iter().enumerate() {
            let old_num = fi + 1;
            let new_num = fn_base + old_num;
            if old_num != new_num {
                note_renames.push((format!("[{}]", old_num), format!("[{}]", new_num)));
            }
            f.id = combined.alloc_id();
            f.paragraph_id = para_id_map
                .get(&f.paragraph_id)
                .copied()
                .unwrap_or(fallback_pid);
            combined.footnotes.push(f);
        }
        for (ei, mut e) in one.endnotes.into_iter().enumerate() {
            let old_num = ei + 1;
            let new_num = en_base + old_num;
            if old_num != new_num {
                note_renames.push((
                    format!("[{}]", crate::format_roman_lower(old_num)),
                    format!("[{}]", crate::format_roman_lower(new_num)),
                ));
            }
            e.id = combined.alloc_id();
            e.paragraph_id = para_id_map
                .get(&e.paragraph_id)
                .copied()
                .unwrap_or(fallback_pid);
            combined.endnotes.push(e);
        }
        if !note_renames.is_empty() {
            note_renames.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
            for b in &mut combined.blocks[start_block_idx..] {
                if let Block::Paragraph(p) = b {
                    rewrite_note_markers_in_para(p, &note_renames);
                }
            }
        }
        for mut c in one.comments {
            c.id = combined.alloc_id();
            c.paragraph_id = para_id_map
                .get(&c.paragraph_id)
                .copied()
                .unwrap_or(fallback_pid);
            combined.comments.push(c);
        }
    }
    combined
}
