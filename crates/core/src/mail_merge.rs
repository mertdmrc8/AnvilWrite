//! MS Word "Postalar / Adres Mektup Birleştirme" (Mail Merge) motoru.
//!
//! - CSV (virgül `,` veya Türkçe Excel noktalı virgül `;` ayırıcılı) veri kaynağı okuyucu.
//! - Belgedeki `«AlanAdı»` veya `{{AlanAdı}}` yer tutucularını her kayıt için run stillerini
//!   bozmadan doldurur.
//! - Tek kayıt önizlemesi veya tüm kayıtları sayfa sonlarıyla tek belgede birleştirme desteği.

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

    /// CSV metnini (`,` veya Türkçe Excel `;` ayırıcılı, tırnaklı alan destekli) ayrıştırır.
    pub fn parse_csv(csv_text: &str) -> Self {
        let cleaned = csv_text
            .trim_start_matches('\u{FEFF}')
            .replace("\r\n", "\n");
        let mut lines = cleaned.lines().filter(|l| !l.trim().is_empty());
        let Some(header_line) = lines.next() else {
            return Self::default();
        };
        let delim = if header_line.matches(';').count() > header_line.matches(',').count() {
            ';'
        } else {
            ','
        };
        let headers = parse_csv_line(header_line, delim);
        let col_count = headers.len();
        let mut rows = Vec::new();
        for line in lines {
            let mut vals = parse_csv_line(line, delim);
            vals.resize(col_count, String::new());
            rows.push(vals);
        }
        Self { headers, rows }
    }

    pub fn is_empty(&self) -> bool {
        self.headers.is_empty() || self.rows.is_empty()
    }
}

fn parse_csv_line(line: &str, delim: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_quotes {
            if c == '"' {
                if i + 1 < chars.len() && chars[i + 1] == '"' {
                    cur.push('"');
                    i += 2;
                    continue;
                }
                in_quotes = false;
            } else {
                cur.push(c);
            }
        } else if c == '"' {
            in_quotes = true;
        } else if c == delim {
            out.push(std::mem::take(&mut cur).trim().to_string());
        } else {
            cur.push(c);
        }
        i += 1;
    }
    out.push(cur.trim().to_string());
    out
}

fn replace_fields_in_str(s: &str, headers: &[String], row: &[String]) -> String {
    let mut out = s.to_string();
    for (idx, h) in headers.iter().enumerate() {
        let val = row.get(idx).map(String::as_str).unwrap_or("");
        let g1 = format!("«{}»", h);
        let g2 = format!("{{{{{}}}}}", h);
        if out.contains(&g1) {
            out = out.replace(&g1, val);
        }
        if out.contains(&g2) {
            out = out.replace(&g2, val);
        }
    }
    out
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

    for block in &mut out.blocks {
        match block {
            Block::Paragraph(p) => {
                for run in &mut p.runs {
                    run.text = replace_fields_in_str(&run.text, &data.headers, row);
                }
                // Yer tutucu (`«Ad»` / `{{Ad}}`) birden fazla run'a bölünmüşse birleştirilmiş metin üzerinde değiştir!
                let combined = p.plain_text();
                if combined.contains('«') || combined.contains("{{") {
                    let replaced = replace_fields_in_str(&combined, &data.headers, row);
                    if replaced != combined {
                        p.sync_plain_text_smart(replaced);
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
    out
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
        for mut b in one.blocks {
            // Benzersiz blok kimlikleri ata
            match &mut b {
                Block::Paragraph(p) => p.id = combined.alloc_id(),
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
    }
    combined
}
