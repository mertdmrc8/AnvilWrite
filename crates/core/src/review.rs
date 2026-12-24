//! Gözden Geçir (Review) modülü: Yorumlar (Comments), Değişiklikleri İzle (Track Changes) ve Belge Karşılaştırma (Diff).

use serde::{Deserialize, Serialize};

use crate::Document;

/// Belge içi paragraf yorumu (OOXML `word/comments.xml` uyumlu).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentComment {
    pub id: u64,
    pub paragraph_id: u64,
    pub author: String,
    pub date: String,
    pub text: String,
    pub resolved: bool,
}

/// Dipnot kaydı (sayfa altında numaralı olarak gösterilir).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Footnote {
    pub id: u64,
    pub paragraph_id: u64,
    pub text: String,
}

/// Akademik atıf ve kaynakça biçimi (MS Word Başvurular → Stil).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CitationStyle {
    #[default]
    Apa7,
    Ieee,
}

impl CitationStyle {
    pub fn label_tr(self) -> &'static str {
        match self {
            Self::Apa7 => "APA 7 (Yazar, Yıl)",
            Self::Ieee => "IEEE ([1])",
        }
    }
}

/// Akademik kaynakça öğesi (Kitap, Makale, Web kaynağı).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CitationSource {
    pub id: u64,
    pub author: String,
    pub year: String,
    pub title: String,
    pub publisher: String,
    pub url: String,
}

impl CitationSource {
    /// Metin içi atıf biçimini döndürür:
    /// - APA 7: 1 yazar `(Demirci, 2026)`, 2 yazar `(Örnek & Çelik, 2026)`,
    ///   3+ yazar `(Örnek vd., 2026)` (Türkçe) veya `(Smith et al., 2026)` (İngilizce).
    /// - IEEE: `[1]`.
    pub fn format_in_text(&self, style: CitationStyle, index_1based: usize) -> String {
        match style {
            CitationStyle::Apa7 => {
                let surnames = parse_author_surnames(&self.author);
                let year = self.year.trim();
                match surnames.len() {
                    0 => format!("({}, {})", self.author.trim(), year),
                    1 => format!("({}, {})", surnames[0], year),
                    2 => format!("({} & {}, {})", surnames[0], surnames[1], year),
                    _ => {
                        let is_english_and = self.author.to_ascii_lowercase().contains(" and ")
                            && !self.author.contains(" ve ")
                            && !has_turkish_diacritics(&self.author)
                            && !has_turkish_diacritics(&self.title);
                        let et_al = if is_english_and { "et al." } else { "vd." };
                        format!("({} {}, {})", surnames[0], et_al, year)
                    }
                }
            }
            CitationStyle::Ieee => format!("[{}]", index_1based),
        }
    }

    /// Eski tek-yazarlı APA 7 biçimi (geriye dönük stil dönüşümü eşleştirmesi için).
    pub fn legacy_single_author_apa7(&self) -> String {
        let surname = self
            .author
            .split(',')
            .next()
            .unwrap_or(&self.author)
            .split_whitespace()
            .last()
            .unwrap_or(&self.author)
            .trim();
        format!("({}, {})", surname, self.year.trim())
    }

    /// Kaynakça satırını seçilen akademik kurala göre biçimlendirir.
    pub fn format_bibliography_entry(&self, style: CitationStyle, index_1based: usize) -> String {
        let url_part = if self.url.trim().is_empty() {
            String::new()
        } else {
            format!(" {}", self.url.trim())
        };
        match style {
            CitationStyle::Apa7 => format!(
                "{} ({}). {}. {}.{}",
                self.author.trim(),
                self.year.trim(),
                self.title.trim(),
                self.publisher.trim(),
                url_part
            ),
            CitationStyle::Ieee => format!(
                "[{}] {}, \"{},\" {}, {}.{}",
                index_1based,
                self.author.trim(),
                self.title.trim(),
                self.publisher.trim(),
                self.year.trim(),
                url_part
            ),
        }
    }
}

fn has_turkish_diacritics(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c,
            'ç' | 'Ç' | 'ğ' | 'Ğ' | 'ı' | 'İ' | 'ö' | 'Ö' | 'ş' | 'Ş' | 'ü' | 'Ü'
        )
    })
}

/// Çoklu yazar dizelerini (`"Örnek, İ. ve Çelik, Ş."`, `"A, B. & C, D."`, `"A, B.; C, D.; E, F."`,
/// `"Örnek, İ., Çelik, Ş., & Kaya, M."`) bireysel soyad listesine ayrıştırır.
pub fn parse_author_surnames(author: &str) -> Vec<String> {
    let trimmed = author.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    // 1. Önce `;`, ` & `, ` ve `, ` and ` ayırıcılarıyla kabaca parçala
    let mut raw_parts: Vec<String> = Vec::new();
    for semi in trimmed.split(';') {
        // Büyük/küçük harf duyarsız " ve " ve " and " + " & " ayırıcıları
        let mut cur = String::new();
        let chars: Vec<char> = semi.chars().collect();
        let mut i = 0usize;
        while i < chars.len() {
            let rem: String = chars[i..].iter().collect();
            let rem_low = rem.to_lowercase();
            if rem_low.starts_with(" ve ") {
                raw_parts.push(std::mem::take(&mut cur));
                i += 4;
            } else if rem_low.starts_with(" and ") {
                raw_parts.push(std::mem::take(&mut cur));
                i += 5;
            } else if rem.starts_with(" & ") {
                raw_parts.push(std::mem::take(&mut cur));
                i += 3;
            } else if chars[i] == '&' {
                raw_parts.push(std::mem::take(&mut cur));
                i += 1;
            } else {
                cur.push(chars[i]);
                i += 1;
            }
        }
        if !cur.trim().is_empty() {
            raw_parts.push(cur);
        }
    }

    // 2. APA virgüllü çoklu yazarları (`"Örnek, İ., Çelik, Ş."`) `., ` sınırından böl
    let mut individual: Vec<String> = Vec::new();
    for part in raw_parts {
        let mut sub = part.as_str();
        while let Some(pos) = sub.find(".,") {
            let left = &sub[..pos + 1];
            if !left.trim().is_empty() {
                individual.push(left.trim().to_string());
            }
            sub = sub[pos + 2..].trim_start();
        }
        let tail = sub.trim().trim_matches(',').trim();
        if !tail.is_empty() {
            individual.push(tail.to_string());
        }
    }

    // 3. Her yazardan soyadını çıkar (`"Soyad, İ."` -> `"Soyad"`, `"Ad Soyad"` -> `"Soyad"`)
    let mut surnames = Vec::with_capacity(individual.len());
    for entry in individual {
        let cleaned = entry.trim().trim_matches(',').trim();
        if cleaned.is_empty() {
            continue;
        }
        let surname = if let Some((before_comma, _)) = cleaned.split_once(',') {
            before_comma.trim()
        } else {
            cleaned.split_whitespace().last().unwrap_or(cleaned).trim()
        };
        if !surname.is_empty() {
            surnames.push(surname.to_string());
        }
    }
    surnames
}

/// Belge içi yer işareti (Bookmark).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: u64,
    pub name: String,
    pub block_index: usize,
}

/// İzlenen değişiklik türü.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeKind {
    Insertion,
    Deletion,
    Edit,
}

/// Değişiklikleri İzle (Track Changes) kaydı.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackedChange {
    pub id: u64,
    pub block_index: usize,
    /// Hedef paragrafın kalıcı kimliği (yukarı yeni paragraf eklenince indeks kaymasını önler).
    #[serde(default)]
    pub paragraph_id: u64,
    pub author: String,
    pub kind: ChangeKind,
    pub before_text: String,
    pub after_text: String,
}

/// İki belge arasındaki paragraf karşılaştırma satırı.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiffLine {
    Unchanged(String),
    Added(String),
    Removed(String),
    Modified { left: String, right: String },
}

/// İki belgeyi paragraf bazında karşılaştırır (LCS + hizalı fark analizi).
pub fn diff_documents(left: &Document, right: &Document) -> Vec<DiffLine> {
    let a: Vec<String> = left
        .to_plain_text()
        .lines()
        .map(|s| s.to_string())
        .collect();
    let b: Vec<String> = right
        .to_plain_text()
        .lines()
        .map(|s| s.to_string())
        .collect();

    let n = a.len();
    let m = b.len();
    // Çok büyük belgelerde bellek patlamaması için pencere sınırı
    if n * m > 4_000_000 {
        let mut out = Vec::with_capacity(n.max(m));
        for i in 0..n.max(m) {
            match (a.get(i), b.get(i)) {
                (Some(l), Some(r)) if l == r => out.push(DiffLine::Unchanged(l.clone())),
                (Some(l), Some(r)) => out.push(DiffLine::Modified {
                    left: l.clone(),
                    right: r.clone(),
                }),
                (Some(l), None) => out.push(DiffLine::Removed(l.clone())),
                (None, Some(r)) => out.push(DiffLine::Added(r.clone())),
                (None, None) => {}
            }
        }
        return out;
    }

    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            if a[i] == b[j] {
                dp[i][j] = dp[i + 1][j + 1] + 1;
            } else {
                dp[i][j] = dp[i + 1][j].max(dp[i][j + 1]);
            }
        }
    }

    let mut raw = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if a[i] == b[j] {
            raw.push(DiffLine::Unchanged(a[i].clone()));
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            raw.push(DiffLine::Removed(a[i].clone()));
            i += 1;
        } else {
            raw.push(DiffLine::Added(b[j].clone()));
            j += 1;
        }
    }
    while i < n {
        raw.push(DiffLine::Removed(a[i].clone()));
        i += 1;
    }
    while j < m {
        raw.push(DiffLine::Added(b[j].clone()));
        j += 1;
    }

    // Ardışık Removed + Added çiftlerini okunaklı Modified satırında birleştir
    let mut out = Vec::with_capacity(raw.len());
    let mut k = 0;
    while k < raw.len() {
        if k + 1 < raw.len() {
            if let (DiffLine::Removed(l), DiffLine::Added(r)) = (&raw[k], &raw[k + 1]) {
                out.push(DiffLine::Modified {
                    left: l.clone(),
                    right: r.clone(),
                });
                k += 2;
                continue;
            }
        }
        out.push(raw[k].clone());
        k += 1;
    }
    out
}
