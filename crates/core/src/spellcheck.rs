//! Harici bağımlılıksız, yüksek hızlı Türkçe + İngilizce Yazım Denetimi (Spell Checker — F7).
//!
//! - Yerleşik Türkçe ofis/akademik sözlüğü + ek soyucu (stemmer) + sık yapılan yazım hataları haritası.
//! - Levenshtein uzaklığı ile akıllı düzeltme önerileri üretir.
//! - Kullanıcı özel sözlüğü (`%LOCALAPPDATA%\AnvilWrite\user_dict.txt`) ve belge içi "Yoksay" desteği.

use std::collections::{HashMap, HashSet};

use crate::document::{Block, Document};
use crate::style::to_lower_tr;

/// Tek bir yazım hatası kaydı.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpellIssue {
    pub block_index: usize,
    pub word: String,
    pub char_start: usize,
    pub char_end: usize,
    pub suggestions: Vec<String>,
    /// Hatalı sözcüğü içeren tam cümle bağlamı (yanlış öneri seçimini önler).
    pub sentence_context: String,
    /// Paragraf içindeki 1-tabanlı satır numarası (`\n` ayracıyla).
    pub line_in_para: usize,
    /// `sentence_context` içinde hatalı sözcüğün karakter başlangıç indeksi.
    pub word_start_in_sentence: usize,
    /// `sentence_context` içinde hatalı sözcüğün karakter bitiş indeksi.
    pub word_end_in_sentence: usize,
}

/// Türkçe & İngilizce hızlı yazım denetleyici.
#[derive(Clone, Debug)]
pub struct SpellChecker {
    known_roots: HashSet<String>,
    common_typos: HashMap<String, String>,
    pub custom_words: HashSet<String>,
    ignored_words: HashSet<String>,
}

impl Default for SpellChecker {
    fn default() -> Self {
        Self::new()
    }
}

impl SpellChecker {
    pub fn new() -> Self {
        let mut known_roots: HashSet<String> = HashSet::with_capacity(1200);
        for w in BASE_WORDS_TR_EN {
            known_roots.insert(lower_tr_word(w));
        }

        let mut common_typos = HashMap::new();
        for &(wrong, right) in COMMON_TYPOS_TR_EN {
            common_typos.insert(lower_tr_word(wrong), right.to_string());
            known_roots.insert(lower_tr_word(right));
        }

        Self {
            known_roots,
            common_typos,
            custom_words: HashSet::new(),
            ignored_words: HashSet::new(),
        }
    }

    pub fn add_user_word(&mut self, word: &str) {
        let low = lower_tr_word(word.trim());
        if !low.is_empty() {
            self.custom_words.insert(low);
        }
    }

    pub fn ignore_word(&mut self, word: &str) {
        let low = lower_tr_word(word.trim());
        if !low.is_empty() {
            self.ignored_words.insert(low);
        }
    }

    pub fn load_user_words(&mut self, words: impl IntoIterator<Item = String>) {
        for w in words {
            self.add_user_word(&w);
        }
    }

    pub fn user_words(&self) -> Vec<String> {
        let mut v: Vec<String> = self.custom_words.iter().cloned().collect();
        v.sort();
        v
    }

    /// Tek bir sözcüğün doğru yazılıp yazılmadığını kontrol eder.
    pub fn is_word_valid(&self, word: &str) -> bool {
        let trimmed = word.trim();
        if trimmed.contains('\'') || trimmed.contains('’') {
            let base = trimmed.split(['\'', '’']).next().unwrap_or(trimmed);
            let is_proper = base.chars().next().map(|c| c.is_uppercase()).unwrap_or(false);
            return self.is_word_valid_impl(base, is_proper);
        }
        self.is_word_valid_impl(trimmed, false)
    }

    fn is_word_valid_impl(&self, word: &str, skip_fuzzy: bool) -> bool {
        let trimmed = word.trim();
        if trimmed.chars().count() < 2 {
            return true;
        }
        // Sayı, kısaltma (TÜBİTAK, APA, PDF, ISO-32000), URL veya özel isimleri (içinde sayı/nokta) atla
        if trimmed.chars().any(|c| c.is_ascii_digit())
            || trimmed.chars().all(|c| !c.is_lowercase())
            || trimmed.contains('@')
            || trimmed.contains('/')
        {
            return true;
        }

        let low = lower_tr_word(trimmed);
        if self.ignored_words.contains(&low) || self.custom_words.contains(&low) {
            return true;
        }
        // Bilinen yaygın yazım yanlışıysa kesinlikle hatalı işaretle!
        if self.common_typos.contains_key(&low) {
            return false;
        }
        if self.known_roots.contains(&low) {
            return true;
        }

        // Türkçe ek soyma (basit ama etkili kök doğrulama)
        if self.matches_turkish_stem(&low) {
            return true;
        }

        // Bilinmeyen ama belirgin yazım hatası (3+ aynı harf tekrarı: "merhabaaa", "çookk" vb.)
        if has_triple_repeat(&low) {
            return false;
        }

        if skip_fuzzy {
            return true;
        }

        // Sözlük dışı kelimelerde Damerau-Levenshtein (harf yer değiştirme dahil!) mesafe == 1 kontrolü:
        // - 5+ harfli kelimelerde yakın bilinen köke mesafe == 1 ise (ör. "kruuş" -> "kuruş") hatalı işaretle!
        // - 4 harfli kelimelerde Türkçe hece/ünsüz kümesi ihlali (ör. "sıfr" -> "sıfır") + yakın kök varsa hatalı işaretle!
        let char_len = low.chars().count();
        if char_len >= 5 && self.find_close_match(&low, 1).is_some() {
            return false;
        }
        if char_len == 4
            && has_suspicious_turkish_cluster(&low)
            && self.find_close_match(&low, 1).is_some()
        {
            return false;
        }

        true
    }

    /// Hatalı sözcük için en iyi `max` düzeltme önerisini döndürür (Damerau-Levenshtein uzaklığı <= 2).
    pub fn suggest(&self, word: &str, max: usize) -> Vec<String> {
        if max == 0 {
            return Vec::new();
        }
        let low = lower_tr_word(word.trim());
        if low.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(max.min(8));
        if let Some(exact) = self.common_typos.get(&low) {
            out.push(match_case(word, exact));
            if out.len() >= max {
                return out;
            }
        }

        let mut scored: Vec<(usize, usize, &str)> = Vec::new();
        let w_len = low.chars().count();
        for cand in self.known_roots.iter().chain(self.custom_words.iter()) {
            let c_len = cand.chars().count();
            if w_len.abs_diff(c_len) > 2 {
                continue;
            }
            let d = damerau_levenshtein_bounded(&low, cand, 2);
            if d > 0 && d <= 2 {
                let first_diff = usize::from(low.chars().next() != cand.chars().next());
                scored.push((d, first_diff, cand.as_str()));
            }
        }
        scored.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.cmp(b.2))
        });
        for (_, _, cand) in scored {
            if out.len() >= max {
                break;
            }
            let cased = match_case(word, cand);
            if !out.contains(&cased) {
                out.push(cased);
            }
        }
        out
    }

    /// Metin içindeki hatalı sözcüklerin yalnızca `(sözcük, char_start, char_end)` aralıklarını döndürür
    /// (Damerau-Levenshtein `suggest()` çalıştırmaz — canlı kırmızı dalgalı alt çizgi çizimi için O(kelime) hızında!).
    pub fn check_text_spans(&self, text: &str) -> Vec<(String, usize, usize)> {
        let mut issues = Vec::new();
        let chars: Vec<char> = text.chars().collect();
        let mut i = 0usize;
        while i < chars.len() {
            if chars[i].is_alphabetic() {
                let start = i;
                while i < chars.len() && (chars[i].is_alphabetic() || chars[i] == '\'' || chars[i] == '’') {
                    i += 1;
                }
                let raw: String = chars[start..i].iter().collect();
                let word = raw.split(['\'', '’']).next().unwrap_or(&raw);
                let word_len = word.chars().count();
                let is_apostrophe_proper = (raw.contains('\'') || raw.contains('’'))
                    && word.chars().next().map(|c| c.is_uppercase()).unwrap_or(false);
                if word_len >= 2 && !self.is_word_valid_impl(word, is_apostrophe_proper) {
                    issues.push((word.to_string(), start, start + word_len));
                }
            } else {
                i += 1;
            }
        }
        issues
    }

    /// Metin içindeki hatalı sözcükleri karakter aralıkları ve düzeltme önerileriyle birlikte döndürür.
    pub fn check_text(&self, text: &str) -> Vec<(String, usize, usize, Vec<String>)> {
        self.check_text_spans(text)
            .into_iter()
            .map(|(word, start, end)| {
                let sugs = self.suggest(&word, 5);
                (word, start, end, sugs)
            })
            .collect()
    }

    /// Tüm belgeyi tarayıp yazım sorunlarının listesini döndürür (F7 Yazım Denetimi).
    pub fn check_document(&self, doc: &Document) -> Vec<SpellIssue> {
        let mut out = Vec::new();
        for (idx, block) in doc.blocks.iter().enumerate() {
            if let Block::Paragraph(p) = block {
                let plain = p.plain_text();
                let chars: Vec<char> = plain.chars().collect();
                for (word, cs, ce, suggestions) in self.check_text(&plain) {
                    let (sentence_context, line_in_para, ws, we) =
                        extract_sentence_context(&chars, cs, ce);
                    out.push(SpellIssue {
                        block_index: idx,
                        word,
                        char_start: cs,
                        char_end: ce,
                        suggestions,
                        sentence_context,
                        line_in_para,
                        word_start_in_sentence: ws,
                        word_end_in_sentence: we,
                    });
                }
            }
        }
        out
    }

    fn matches_turkish_stem(&self, low: &str) -> bool {
        // İki kademeli Türkçe sondan eklemeli gövde soyma (ör. "değerlendirmelerimizden" -> "değerlendirme" -> "değer")
        if self.strip_one_suffix_match(low) {
            return true;
        }
        const OUTER: &[&str] = &[
            "larımızdan", "lerimizden", "larımızda", "lerimizde", "larımızı", "lerimizi",
            "larımız", "lerimiz", "larınız", "leriniz", "larından", "lerinden", "larında",
            "lerinde", "larını", "lerini", "ların", "lerin", "lardan", "lerden", "larda",
            "lerde", "ları", "leri", "lar", "ler", "mızdan", "mizden", "muzdan", "müzden",
            "mızda", "mizde", "muzda", "müzde", "mız", "miz", "muz", "müz", "ndan", "nden",
            "nda", "nde", "nın", "nin", "nun", "nün", "dan", "den", "tan", "ten", "yla", "yle",
        ];
        for suf in OUTER {
            if let Some(mid) = low.strip_suffix(suf) {
                if mid.chars().count() >= 3 && (self.known_roots.contains(mid) || self.strip_one_suffix_match(mid)) {
                    return true;
                }
            }
        }
        false
    }

    fn strip_one_suffix_match(&self, low: &str) -> bool {
        const SUFFIXES: &[&str] = &[
            "lerinin", "larının", "lerden", "lardan", "lerde", "larda", "leri", "ları", "ler", "lar",
            "laması", "lemesi", "lamak", "lemek", "lama", "leme", "landı", "lendi", "lanan", "lenen",
            "ıldığı", "ildiği", "ulduğu", "üldüğü", "ıldı", "ildi", "uldu", "üldü", "ılan", "ilen",
            "inden", "ından", "undan", "ünden", "inde", "ında", "unde", "ünde", "inin", "ının",
            "unun", "ünün", "nden", "ndan", "daki", "deki", "taki", "teki", "ması", "mesi", "mak",
            "mek", "yor", "iyor", "ıyor", "uyor", "üyor", "dir", "dır", "dur", "dür", "tir", "tır",
            "tur", "tür", "lik", "lık", "luk", "lük", "siz", "sız", "suz", "süz", "sel", "sal",
            "den", "dan", "ten", "tan", "yle", "yla", "ile", "nin", "nın", "nun", "nün", "de", "da",
            "te", "ta", "in", "ın", "un", "ün", "li", "lı", "lu", "lü", "ci", "cı", "cu", "cü",
            "di", "dı", "du", "dü", "ti", "tı", "tu", "tü", "si", "sı", "su", "sü", "ni", "nı",
            "nu", "nü", "ma", "me", "ye", "ya", "i", "ı", "u", "ü", "e", "a", "n",
        ];
        for suf in SUFFIXES {
            if let Some(stem) = low.strip_suffix(suf) {
                if stem.chars().count() >= 3 && self.known_roots.contains(stem) {
                    return true;
                }
                if stem.chars().count() >= 3 {
                    if let Some(rest) = stem.strip_suffix('b') {
                        if self.known_roots.contains(&format!("{}p", rest)) {
                            return true;
                        }
                    } else if let Some(rest) = stem.strip_suffix('c') {
                        if self.known_roots.contains(&format!("{}ç", rest)) {
                            return true;
                        }
                    } else if let Some(rest) = stem.strip_suffix('d') {
                        if self.known_roots.contains(&format!("{}t", rest)) {
                            return true;
                        }
                    } else if let Some(rest) = stem.strip_suffix('ğ') {
                        if self.known_roots.contains(&format!("{}k", rest)) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    fn find_close_match(&self, low: &str, max_dist: usize) -> Option<&str> {
        let len = low.chars().count();
        for cand in &self.known_roots {
            if cand.chars().count().abs_diff(len) <= max_dist
                && damerau_levenshtein_bounded(low, cand, max_dist) <= max_dist
            {
                return Some(cand.as_str());
            }
        }
        None
    }
}

fn extract_sentence_context(
    chars: &[char],
    char_start: usize,
    char_end: usize,
) -> (String, usize, usize, usize) {
    let len = chars.len();
    let cs = char_start.min(len);
    let ce = char_end.min(len).max(cs);

    let line_in_para = 1 + chars[..cs].iter().filter(|&&c| c == '\n').count();

    let is_decimal_dot = |idx: usize| -> bool {
        chars.get(idx) == Some(&'.')
            && idx > 0
            && chars[idx - 1].is_ascii_digit()
            && idx + 1 < len
            && chars[idx + 1].is_ascii_digit()
    };

    // Cümle başlangıcını geriye doğru bul (`.`, `!`, `?`, `\n`, `\r` sınırları)
    let mut s_start = cs;
    while s_start > 0 {
        let prev_idx = s_start - 1;
        let ch = chars[prev_idx];
        if ch == '\n' || ch == '\r' || ch == '!' || ch == '?' {
            break;
        }
        if ch == '.' && !is_decimal_dot(prev_idx) {
            break;
        }
        s_start -= 1;
    }
    while s_start < cs && chars[s_start].is_whitespace() {
        s_start += 1;
    }

    // Cümle bitişini ileriye doğru bul
    let mut s_end = ce;
    while s_end < len {
        let ch = chars[s_end];
        if ch == '\n' || ch == '\r' {
            break;
        }
        if ch == '!' || ch == '?' {
            s_end += 1;
            break;
        }
        if ch == '.' && !is_decimal_dot(s_end) {
            s_end += 1;
            break;
        }
        s_end += 1;
    }
    while s_end > ce && chars[s_end - 1].is_whitespace() {
        s_end -= 1;
    }

    let sentence: String = chars[s_start..s_end].iter().collect();
    let word_start = cs.saturating_sub(s_start);
    let word_end = ce.saturating_sub(s_start);
    (sentence, line_in_para, word_start, word_end)
}

fn lower_tr_word(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        out.push_str(&to_lower_tr(c));
    }
    out
}

fn match_case(original: &str, replacement: &str) -> String {
    let first_upper = original
        .chars()
        .next()
        .map(|c| c.is_uppercase())
        .unwrap_or(false);
    if !first_upper {
        return replacement.to_string();
    }
    let mut chars = replacement.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = crate::style::to_upper_tr(first);
    out.push_str(chars.as_str());
    out
}

fn has_triple_repeat(s: &str) -> bool {
    let mut prev = '\0';
    let mut run = 0usize;
    for c in s.chars() {
        if c == prev {
            run += 1;
            if run >= 3 {
                return true;
            }
        } else {
            prev = c;
            run = 1;
        }
    }
    false
}

fn is_tr_vowel(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'ı' | 'i' | 'o' | 'ö' | 'u' | 'ü')
}

/// Türkçe ses bilgisi açısından olağandışı harf dizilimi (ör. ünlü düşmesiyle oluşan "sıfr",
/// "türk" dışı son ünsüz kümeleri veya çift aynı ünlü) olup olmadığını kontrol eder.
fn has_suspicious_turkish_cluster(low: &str) -> bool {
    let chars: Vec<char> = low.chars().collect();
    if chars.len() < 3 {
        return false;
    }
    // Hiç ünlü yoksa belirgin yazım hatası
    if !chars.iter().any(|&c| is_tr_vowel(c)) {
        return true;
    }
    // Aynı ünlünün yan yana tekrarı ("kruuş", "saat" hariç)
    for w in chars.windows(2) {
        if w[0] == w[1] && is_tr_vowel(w[0]) && low != "saat" && low != "maas" && low != "maaş" {
            return true;
        }
    }
    // Türkçe sözcük sonunda olağandışı ünsüz çifti (ör. "sıfr" -> 'f'+'r', "fakr" -> 'k'+'r')
    let n = chars.len();
    let (c1, c2) = (chars[n - 2], chars[n - 1]);
    if !is_tr_vowel(c1) && !is_tr_vowel(c2) {
        // Geçerli Türkçe son ünsüz kümeleri: r/l/n/s/ş/y/f + sert ünsüz veya -rk, -rt, -nt, -nk, -lt, -lk, -lp, -st, -şt, -ft, -şk, -çt, -rs, -ns, -nz
        let valid_tr_coda = matches!(
            (c1, c2),
            ('r', 'k' | 't' | 'p' | 'ç' | 's' | 'ş' | 'f' | 'h' | 'z' | 'm' | 'n' | 'd')
                | ('l', 'k' | 't' | 'p' | 'ç' | 'f' | 'm' | 'h' | 'z')
                | ('n', 'k' | 't' | 'ç' | 's' | 'ş' | 'z' | 'c' | 'd' | 'g')
                | ('s', 't' | 'k' | 'p')
                | ('ş', 't' | 'k')
                | ('f', 't')
                | ('y', 't' | 'k' | 'p' | 's' | 'ş' | 'n')
                | ('k', 't' | 's')
                | ('p', 't')
                | ('m', 'p')
        );
        if !valid_tr_coda {
            return true;
        }
    }
    false
}

/// Damerau-Levenshtein (Optimal String Alignment) uzaklığı — komşu harf yer değiştirmesini (ör. "kruuş" <-> "kuruş") 1 sayar!
fn damerau_levenshtein_bounded(a: &str, b: &str, max_dist: usize) -> usize {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let (n, m) = (ac.len(), bc.len());
    if n.abs_diff(m) > max_dist {
        return max_dist + 1;
    }
    let mut prev2 = vec![0usize; m + 1];
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut cur = vec![0usize; m + 1];
    for i in 1..=n {
        cur[0] = i;
        let mut row_min = cur[0];
        for j in 1..=m {
            let cost = usize::from(ac[i - 1] != bc[j - 1]);
            let mut v = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && ac[i - 1] == bc[j - 2] && ac[i - 2] == bc[j - 1] {
                v = v.min(prev2[j - 2] + 1);
            }
            cur[j] = v;
            if v < row_min {
                row_min = v;
            }
        }
        if row_min > max_dist {
            return max_dist + 1;
        }
        std::mem::swap(&mut prev2, &mut prev);
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[m]
}

/// Türkçe & İngilizce en sık yapılan yazım yanlışları → doğru biçimleri.
const COMMON_TYPOS_TR_EN: &[(&str, &str)] = &[
    ("yalnıs", "yanlış"),
    ("yanlıs", "yanlış"),
    ("yanlis", "yanlış"),
    ("yanlız", "yalnız"),
    ("yanliz", "yalnız"),
    ("herkez", "herkes"),
    ("herkeze", "herkese"),
    ("herşey", "her şey"),
    ("hiçbirşey", "hiçbir şey"),
    ("birşey", "bir şey"),
    ("bişey", "bir şey"),
    ("deyil", "değil"),
    ("degil", "değil"),
    ("şarz", "şarj"),
    ("orjinal", "orijinal"),
    ("döküman", "doküman"),
    ("dokuman", "doküman"),
    ("proğram", "program"),
    ("progarm", "program"),
    ("mudurluk", "müdürlük"),
    ("türkce", "türkçe"),
    ("turkce", "türkçe"),
    ("bilgisayr", "bilgisayar"),
    ("bilgisyar", "bilgisayar"),
    ("uygulma", "uygulama"),
    ("uygulmaa", "uygulama"),
    ("perfromans", "performans"),
    ("performasn", "performans"),
    ("rapro", "rapor"),
    ("mkaale", "makale"),
    ("makle", "makale"),
    ("içindekler", "içindekiler"),
    ("icindekiler", "içindekiler"),
    ("kaynakca", "kaynakça"),
    ("kaynkça", "kaynakça"),
    ("baslık", "başlık"),
    ("baslik", "başlık"),
    ("paragarf", "paragraf"),
    ("parargaf", "paragraf"),
    ("guncelleme", "güncelleme"),
    ("teh", "the"),
    ("recieve", "receive"),
    ("seperate", "separate"),
    ("occured", "occurred"),
    ("definately", "definitely"),
    ("docuemnt", "document"),
    ("documnet", "document"),
    ("performace", "performance"),
    ("mühendsilik", "mühendislik"),
    ("üni", "üniversite"),
    ("üniverste", "üniversite"),
    ("kütüpane", "kütüphane"),
    ("makina", "makine"),
    ("şöför", "şoför"),
    ("süpriz", "sürpriz"),
    ("kiprik", "kirpik"),
    ("kirbit", "kibrit"),
    ("eşortman", "eşofman"),
    ("traş", "tıraş"),
    ("klavuz", "kılavuz"),
    ("entellektüel", "entelektüel"),
    ("stajer", "stajyer"),
    ("insiyatif", "inisiyatif"),
    ("komidin", "komodin"),
    ("labaratuvar", "laboratuvar"),
    ("laboratuar", "laboratuvar"),
    ("mütahhit", "müteahhit"),
    ("piskoloji", "psikoloji"),
    ("şevkat", "şefkat"),
    ("tesbit", "tespit"),
    ("taahüt", "taahhüt"),
    ("mahçup", "mahcup"),
    ("mevzuaat", "mevzuat"),
    ("kordinatör", "koordinatör"),
    ("matamatik", "matematik"),
    ("istatislik", "istatistik"),
    ("algortima", "algoritma"),
    ("degerlendirme", "değerlendirme"),
    ("yonetmelik", "yönetmelik"),
    ("sözlesme", "sözleşme"),
    ("sozlesme", "sözleşme"),
];

/// Yerleşik temel Türkçe ofis, akademik ve günlük sözcük kökleri + temel İngilizce kökler.
const BASE_WORDS_TR_EN: &[&str] = &[
    "yalnızca", "şarj", "müdürlük", "ingilizce", "güncelleme", "psikolog", "şefkat", "tespit",
    "mevzuat", "yönetmelik",
    "ve", "veya", "ile", "için", "gibi", "daha", "çok", "az", "bir", "bu", "şu", "o", "her",
    "tüm", "bütün", "olan", "olarak", "ancak", "fakat", "ama", "çünkü", "eğer", "ise", "kadar",
    "sonra", "önce", "üzerinde", "altında", "içinde", "dışında", "arasında", "göre", "karşı",
    "belge", "dosya", "sayfa", "satır", "sütun", "tablo", "şekil", "grafik", "resim", "görsel",
    "başlık", "paragraf", "metin", "sözcük", "kelime", "karakter", "cümle", "bölüm", "madde",
    "liste", "numara", "içindekiler", "kaynakça", "kaynak", "alıntı", "atıf", "dipnot", "yorum",
    "üstbilgi", "altbilgi", "kapak", "özet", "giriş", "yöntem", "bulgular", "tartışma", "sonuç",
    "öneri", "amaç", "kapsam", "veri", "set", "analiz", "ölçüm", "test", "deney", "model",
    "sistem", "yazılım", "uygulama", "program", "bilgisayar", "işlemci", "bellek", "hız", "süre",
    "performans", "kalite", "güvenlik", "mimari", "tasarım", "düzen", "görünüm", "tema", "renk",
    "yazı", "tipi", "boyut", "stil", "kalın", "italik", "vurgu", "kenarlık", "gölge", "cetvel",
    "rapor", "makale", "tez", "dilekçe", "tutanak", "özgeçmiş", "toplantı", "kurum", "şirket",
    "müdürlük", "üniversite", "fakülte", "akademik", "bilimsel", "kurumsal", "resmi", "kişisel",
    "tarih", "saat", "yıl", "ay", "gün", "yazar", "kullanıcı", "ekip", "proje", "hedef", "plan",
    "sürüm", "güncelleme", "kurulum", "ayar", "seçenek", "kısayol", "menü", "pencere", "sekme",
    "ara", "bul", "değiştir", "kaydet", "aç", "kapat", "yazdır", "dışa", "aktar", "ekle", "sil",
    "kopyala", "yapıştır", "kes", "geri", "yinele", "sırala", "filtre", "karşılaştır", "izle",
    "kabul", "reddet", "onayla", "doğrula", "kontrol", "denetim", "yazım", "dilbilgisi", "türkçe",
    "ingilizce", "istanbul", "ankara", "izmir", "türkiye", "merhaba", "dünya", "örnek", "taslak",
    "gizli", "önemli", "dikkat", "uyarı", "bilgi", "not", "ipucu", "yardım", "hakkında", "hızlı",
    "yüksek", "düşük", "modern", "yerel", "doğrudan", "otomatik", "etkileşimli", "canlı", "gerçek",
    "uyumlu", "tam", "temiz", "boş", "yeni", "eski", "büyük", "küçük", "uzun", "kısa", "kolay",
    "basit", "gelişmiş", "profesyonel", "standart", "özel", "varsayılan", "aktif", "pasif",
    "yapmak", "etmek", "olmak", "yazmak", "okumak", "görmek", "çalışmak", "kullanmak", "sunmak",
    "sağlamak", "üretmek", "oluşturmak", "düzenlemek", "güncellemek", "göstermek", "gizlemek",
    "hesaplamak", "karşılaştırmak", "tamamlamak", "başlamak", "bitirmek", "geçmek", "almak",
    "vermek", "gelmek", "gitmek", "kalmak", "bulmak", "seçmek", "uygulamak", "eklemek", "silmek",
    "the", "and", "for", "with", "that", "this", "from", "document", "page", "table", "heading",
    "style", "font", "paragraph", "text", "word", "excel", "office", "rust", "performance",
    "memory", "system", "software", "design", "layout", "review", "references", "insert", "file",
    // Genişletilmiş TDK Türkçe Akademik, Hukuk, Ekonomi, Mühendislik, Tıp ve Günlük Kökler
    "adalet", "akademi", "akım", "akış", "aktarım", "alan", "algoritma", "alışveriş", "amaç", "anayasa",
    "anlam", "anlaşma", "araç", "araştırma", "arşiv", "aşama", "atama", "avantaj", "ayrıntı", "bağlam",
    "bağlantı", "bakanlık", "bakım", "banka", "barış", "basınç", "basit", "başarı", "başkan", "başvuru",
    "belirti", "benzer", "beyan", "biçim", "bildiri", "bildirim", "bilim", "bina", "birim", "birikim",
    "birleşim", "borç", "boşluk", "bölge", "bulgu", "bütçe", "büyüme", "cevap", "ceza", "cihaz",
    "çaba", "çağ", "çalışma", "çap", "çerçeve", "çeşit", "çevre", "çizelge", "çizgi", "çözüm",
    "dağılım", "daire", "dalga", "danışma", "dava", "davranış", "değer", "değerlendirme", "değişken", "değişim",
    "deklarasyon", "delil", "denge", "denklem", "depo", "derece", "dergi", "ders", "destek", "detay",
    "devlet", "devre", "dış", "diğer", "dikkat", "dil", "dinamik", "dizin", "doğa", "doğru",
    "doğrulama", "doktor", "doktora", "dolgu", "donanım", "dönem", "dönüşüm", "durum", "duyuru", "düzey",
    "ebat", "edebiyat", "eğilim", "eğitim", "ekonomi", "ekran", "eksik", "elektrik", "eleman", "emek",
    "emniyet", "enerji", "enflasyon", "engel", "enstitü", "entegrasyon", "envanter", "erişim", "eser", "esnek",
    "eşit", "etki", "etkinlik", "evrak", "evrensel", "eylem", "faaliyet", "faiz", "faktör", "fark",
    "fatura", "fayda", "felsefe", "fen", "firma", "fiyat", "fizik", "fonksiyon", "form", "format",
    "formül", "fırsat", "garanti", "gaye", "gazete", "geçerlilik", "gelir", "gelişim", "genel", "gerekçe",
    "gerçeklik", "gider", "girdi", "girişim", "görev", "gösterge", "gözlem", "grup", "güç", "gündem",
    "günlük", "güven", "haber", "hacim", "hak", "hakem", "hal", "halk", "hareket", "harf",
    "harita", "hasta", "hastane", "hata", "hava", "hayat", "hazırlık", "hekim", "hesap", "hizmet",
    "hukuk", "hücre", "hüküm", "ıslah", "ısı", "ışık", "içerik", "idare", "ihtiyaç", "ihtimal",
    "iklim", "ilaç", "ilan", "ileri", "iletişim", "ilgi", "ilke", "imza", "inceleme", "indeks",
    "inisiyatif", "insan", "inşaat", "internet", "ipucu", "irade", "isim", "istatistik", "istek", "iş",
    "işaret", "işlem", "işletme", "işveren", "itiraz", "izin", "izleme", "kablo", "kadro", "kağıt",
    "kalem", "kalıp", "kampanya", "kanal", "kanıt", "kanun", "kapasite", "kapsam", "karar", "karşılaştırma",
    "kart", "kasa", "kat", "kategori", "katkı", "katılım", "kavram", "kayıt", "kazanç", "kenar",
    "kesin", "kesir", "keşif", "kılavuz", "kısa", "kısım", "kıstas", "kıyı", "kimlik", "kimya",
    "kira", "kitap", "kitaplık", "klinik", "kod", "kolon", "komisyon", "komut", "konferans", "kongre",
    "konu", "konum", "koordinasyon", "koordinatör", "kopya", "koruma", "koşul", "kök", "köprü", "kredi",
    "kriter", "kronoloji", "kural", "kuram", "kurgu", "kurul", "kuruluş", "kurum", "kusur", "kutu",
    "kuvvet", "kültür", "küme", "küresel", "kütüphane", "laboratuvar", "levha", "lider", "lisans", "lojistik",
    "mağaza", "mahkeme", "makine", "maksimum", "maliyet", "malzeme", "mantık", "marka", "masa", "masraf",
    "matematik", "matris", "mavi", "medya", "mekan", "mekanik", "mektup", "memur", "menfaat", "merkez",
    "mesafe", "mesaj", "meslek", "metodoloji", "mevcut", "mevzuat", "meydan", "mezun", "miktar", "mimar",
    "minimum", "miras", "misafir", "misyon", "mod", "modül", "muhasebe", "muhatap", "mutabakat", "mücadele",
    "müdahale", "müdür", "mühendis", "mühendislik", "mülkiyet", "mümkün", "müracaat", "müşteri", "müteahhit", "nakit",
    "nakliye", "neden", "nesil", "nesne", "netice", "nitelik", "niyet", "nokta", "norm", "normal",
    "nöbet", "nüfus", "nüsha", "odak", "okul", "okuma", "olanak", "olasılık", "olay", "olgu",
    "olumlu", "olumsuz", "onay", "oran", "organizasyon", "orijinal", "ortak", "ortalama", "ortam", "otomatik",
    "oturum", "oy", "ödeme", "ödül", "öğe", "öğrenci", "öğretim", "öğretmen", "ölçek", "ölçüt",
    "ömür", "öncelik", "önerge", "öngörü", "önlem", "örgü", "örgüt", "örneklem", "öz", "özellik",
    "özgürlük", "özlük", "paket", "panel", "para", "parametre", "parça", "parola", "pay", "paydaş",
    "pazar", "pazarlama", "personel", "petrol", "piyasa", "plaka", "platform", "politika", "portal", "post",
    "potansiyel", "pratik", "prensip", "prim", "problem", "profesör", "profil", "protokol", "psikoloji", "puan",
    "rakam", "rakip", "randevu", "referans", "rehber", "reklam", "rekabet", "resim", "risk", "rol",
    "rota", "ruhsat", "rüya", "sabit", "saha", "sahip", "sağlık", "salgın", "sanat", "sanayi",
    "saniye", "sapma", "satın", "satış", "savunma", "sayı", "sayım", "sebep", "seçim", "sefer",
    "sektör", "sembol", "seminer", "sempozyum", "senaryo", "senet", "sermaye", "sertifika", "servis", "ses",
    "seviye", "seyahat", "sıcaklık", "sınav", "sınıf", "sınır", "sıra", "sıvı", "sicil", "sigorta",
    "silah", "simge", "simülasyon", "sinyal", "sipariş", "site", "siyaset", "skala", "sohbet", "sol",
    "somut", "son", "soru", "sorumluluk", "sorun", "sosyal", "soyut", "söz", "sözleşme", "sözlük",
    "spor", "staj", "stajyer", "statü", "strateji", "stok", "suç", "sunum", "sunucu", "süreç",
    "süreklilik", "sürpriz", "şablon", "şahıs", "şahit", "şans", "şarj", "şart", "şube", "şef",
    "şefkat", "şehir", "şema", "şifre", "şikayet", "şoför", "taahhüt", "tabaka", "taban", "tabii",
    "tahakkuk", "tahmin", "tahsilat", "tahlil", "takip", "takvim", "talep", "talimat", "tamir", "tanı",
    "tanım", "tanıtım", "taraf", "tarama", "tarım", "tarif", "tasarı", "tasarruf", "tasdik", "tasnif",
    "taşıma", "taşıt", "tatil", "tavan", "tavsiye", "tayin", "tazminat", "tebliğ", "tecrübe", "tedarik",
    "tedavi", "tedbir", "teftiş", "tehlike", "teklif", "teknik", "teknoloji", "tekrar", "telafi", "telefon",
    "telif", "temel", "teminat", "temizlik", "temsil", "temsilci", "tenkit", "teori", "teorem", "tepki",
    "tercih", "tercüme", "terim", "tesis", "teslim", "tespit", "teşebbüs", "teşhis", "teşkilat", "teşvik",
    "tetkik", "ticaret", "tip", "tıbbi", "tıp", "tıraş", "tohum", "toplam", "topluluk", "toplum",
    "toprak", "trafik", "transfer", "turizm", "tutar", "tutum", "tüketici", "tüketim", "tür", "tüzük",
    "uçak", "ufuk", "ulaşım", "ulus", "ulusal", "uluslararası", "umut", "unsur", "unvan", "usül",
    "uygarlık", "uygulama", "uyum", "uzay", "uzlaşma", "uzman", "uzunluk", "ücret", "ülke", "ümit",
    "ünite", "üniversite", "üretim", "ürün", "üst", "üye", "vade", "vaka", "vakıf", "vakit",
    "vali", "varlık", "varsayım", "vasıf", "vasıta", "vatan", "vatandaş", "vazife", "vekalet", "vekil",
    "vergi", "verim", "verimlilik", "versiyon", "vesika", "vicdan", "video", "virüs", "vizyon", "vücut",
    "yaklaşım", "yakıt", "yalnız", "yan", "yanıt", "yanlış", "yapı", "yapım", "yarar", "yardım",
    "yargı", "yarış", "yasa", "yaşam", "yatırım", "yayın", "yayınevi", "yazım", "yedek", "yeni",
    "yenilik", "yer", "yerleşim", "yetenek", "yeterlilik", "yetki", "yığın", "yıldız", "yıllık", "yoğun",
    "yoğunluk", "yoklama", "yol", "yönetici", "yönetim", "yönetmelik", "yörünge", "yük", "yükümlülük", "yükseklik",
    "yürürlük", "yüzde", "yüzey", "zaman", "zam", "zarar", "zarf", "zemin", "zengin", "zihin",
    "zincir", "zirve", "ziyaret", "zorluk", "zorunlu",
    // Temel sayılar, para birimleri, muhasebe/ofis/akademik çekimler ve sık kullanılan Türkçe sözcükler
    "sıfır", "iki", "üç", "dört", "beş", "altı", "yedi", "sekiz", "dokuz", "on", "yirmi",
    "otuz", "kırk", "elli", "altmış", "yetmiş", "seksen", "doksan", "yüz", "bin", "milyon",
    "milyar", "trilyon", "birinci", "ikinci", "üçüncü", "çeyrek", "yarım", "buçuk",
    "kuruş", "lira", "dolar", "avro", "euro", "sterlin", "tl", "usd", "eur", "gbp", "frank", "yen",
    "hesaplama", "hesaplandı", "hesaplanan", "üzerinden", "üzerine", "üzeri", "altından",
    "içinden", "dışından", "arasından", "yanında", "hakkında", "tarafından",
    "oldu", "olur", "olmuş", "olacak", "olduğu", "olması", "olmayan", "olmaz",
    "yapıldı", "yapılan", "yapılır", "yapılacak", "yapılmış", "yapılması", "yapıyor",
    "edildi", "edilen", "edilir", "edilecek", "edilmiş", "edilmesi", "ediyor",
    "alındı", "alınan", "verildi", "verilen", "bulundu", "bulunan", "görüldü", "görülen",
    "belirtildi", "açıklandı", "kaydedildi", "eklendi", "silindi", "değiştirildi", "güncellendi",
    "yazıldı", "yazılan", "yazılır", "yazılmış", "yazılacak", "okundu", "okunan", "açıldı", "kapatıldı",
    "fiş", "bakiye", "iskonto", "kdv", "ötv", "stopaj", "matrah", "meblağ", "kur", "döviz",
    "bilanço", "mizan", "yevmiye", "defter", "cari", "alacak", "çek", "havale", "eft",
    "makbuz", "irsaliye", "sevkiyat", "tedarikçi", "maaş", "bordro", "avans", "taksit",
    "net", "brüt", "kâr", "kar", "adet", "kilo", "gram", "metre", "litre",
    "sonnot", "altbaşlık", "hizalama", "girinti", "aralık", "mali", "kuru", "kara", "sarı",
    "yeşil", "kırmızı", "siyah", "beyaz", "gri", "turuncu", "mor",
    "ocak", "şubat", "mart", "nisan", "mayıs", "haziran", "temmuz", "ağustos", "eylül",
    "ekim", "kasım", "aralık", "pazartesi", "salı", "çarşamba", "perşembe", "cuma", "cumartesi",
    "ben", "sen", "biz", "siz", "onlar", "kendi", "kimi", "bazı", "hiç", "hiçbir", "aynı",
    "başka", "yalnız", "sadece", "ancak", "henüz", "artık", "şimdi", "burada", "orada",
    "nasıl", "neden", "niçin", "hangi", "kaç", "nerede", "ne", "kim", "var", "yok", "değil",
];
