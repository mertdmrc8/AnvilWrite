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
}

/// Türkçe & İngilizce hızlı yazım denetleyici.
#[derive(Clone, Debug)]
pub struct SpellChecker {
    known_roots: HashSet<String>,
    common_typos: HashMap<String, String>,
    user_words: HashSet<String>,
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
            user_words: HashSet::new(),
            ignored_words: HashSet::new(),
        }
    }

    pub fn add_user_word(&mut self, word: &str) {
        let low = lower_tr_word(word.trim());
        if !low.is_empty() {
            self.user_words.insert(low);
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
        let mut v: Vec<String> = self.user_words.iter().cloned().collect();
        v.sort();
        v
    }

    /// Tek bir sözcüğün doğru yazılıp yazılmadığını kontrol eder.
    pub fn is_word_valid(&self, word: &str) -> bool {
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
        if self.ignored_words.contains(&low) || self.user_words.contains(&low) {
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

        // Sözlük dışı uzun kelimelerde yakın bir bilinen köke çok benziyorsa (mesafe == 1) şüpheli işaretle
        if low.chars().count() >= 5 && self.find_close_match(&low, 1).is_some() {
            return false;
        }

        true
    }

    /// Hatalı sözcük için en iyi düzeltme önerilerini döndürür.
    pub fn suggest(&self, word: &str) -> Vec<String> {
        let low = lower_tr_word(word.trim());
        let mut out = Vec::new();
        if let Some(exact) = self.common_typos.get(&low) {
            out.push(match_case(word, exact));
        }

        let mut scored: Vec<(usize, &str)> = Vec::new();
        let w_len = low.chars().count();
        for cand in &self.known_roots {
            let c_len = cand.chars().count();
            if w_len.abs_diff(c_len) > 2 {
                continue;
            }
            let d = levenshtein(&low, cand);
            if d > 0 && d <= 2 {
                scored.push((d, cand.as_str()));
            }
        }
        scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)));
        for (_, cand) in scored.into_iter().take(5) {
            let cased = match_case(word, cand);
            if !out.contains(&cased) {
                out.push(cased);
            }
        }
        out
    }

    /// Metin içindeki hatalı sözcükleri karakter aralıklarıyla birlikte döndürür.
    pub fn check_text(&self, text: &str) -> Vec<(String, usize, usize, Vec<String>)> {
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
                if word_len >= 2 && !self.is_word_valid(word) {
                    issues.push((
                        word.to_string(),
                        start,
                        start + word_len,
                        self.suggest(word),
                    ));
                }
            } else {
                i += 1;
            }
        }
        issues
    }

    /// Tüm belgeyi tarayıp yazım sorunlarının listesini döndürür (F7 Yazım Denetimi).
    pub fn check_document(&self, doc: &Document) -> Vec<SpellIssue> {
        let mut out = Vec::new();
        for (idx, block) in doc.blocks.iter().enumerate() {
            if let Block::Paragraph(p) = block {
                let plain = p.plain_text();
                for (word, cs, ce, suggestions) in self.check_text(&plain) {
                    out.push(SpellIssue {
                        block_index: idx,
                        word,
                        char_start: cs,
                        char_end: ce,
                        suggestions,
                    });
                }
            }
        }
        out
    }

    fn matches_turkish_stem(&self, low: &str) -> bool {
        const SUFFIXES: &[&str] = &[
            "lerinin", "larının", "lerden", "lardan", "lerde", "larda", "leri", "ları", "ler", "lar",
            "inden", "ından", "undan", "ünden", "inde", "ında", "unde", "ünde", "inin", "ının",
            "unun", "ünün", "daki", "deki", "taki", "teki", "ması", "mesi", "mak", "mek", "yor",
            "iyor", "ıyor", "uyor", "üyor", "dir", "dır", "dur", "dür", "tir", "tır", "tur", "tür",
            "lik", "lık", "luk", "lük", "siz", "sız", "suz", "süz", "sel", "sal", "den", "dan",
            "ten", "tan", "yle", "yla", "ile", "nin", "nın", "nun", "nün", "de", "da", "te", "ta",
            "in", "ın", "un", "ün", "li", "lı", "lu", "lü", "ci", "cı", "cu", "cü", "di", "dı",
            "du", "dü", "ti", "tı", "tu", "tü", "si", "sı", "su", "sü", "ni", "nı", "nu", "nü",
            "ye", "ya", "i", "ı", "u", "ü", "e", "a",
        ];
        for suf in SUFFIXES {
            if let Some(stem) = low.strip_suffix(suf) {
                if stem.chars().count() >= 3 && self.known_roots.contains(stem) {
                    return true;
                }
                // Ünsüz yumuşaması geri dönüşü (ör. "kitabı" -> "kitap", "sonucu" -> "sonuç")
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
            if cand.chars().count().abs_diff(len) <= max_dist && levenshtein(low, cand) <= max_dist {
                return Some(cand.as_str());
            }
        }
        None
    }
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

fn levenshtein(a: &str, b: &str) -> usize {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let (n, m) = (ac.len(), bc.len());
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut cur = vec![0usize; m + 1];
    for i in 1..=n {
        cur[0] = i;
        for j in 1..=m {
            let cost = usize::from(ac[i - 1] != bc[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[m]
}

/// Türkçe & İngilizce en sık yapılan yazım yanlışları → doğru biçimleri.
const COMMON_TYPOS_TR_EN: &[(&str, &str)] = &[
    ("yalnıs", "yanlış"),
    ("yanlıs", "yanlış"),
    ("yanlis", "yanlış"),
    ("yalnızca", "yalnızca"),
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
    ("şarj", "şarj"),
    ("orjinal", "orijinal"),
    ("döküman", "doküman"),
    ("dokuman", "doküman"),
    ("proğram", "program"),
    ("progarm", "program"),
    ("müdürlük", "müdürlük"),
    ("mudurluk", "müdürlük"),
    ("türkce", "türkçe"),
    ("turkce", "türkçe"),
    ("ingilizce", "ingilizce"),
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
    ("güncelleme", "güncelleme"),
    ("guncelleme", "güncelleme"),
    ("teh", "the"),
    ("recieve", "receive"),
    ("seperate", "separate"),
    ("occured", "occurred"),
    ("definately", "definitely"),
    ("docuemnt", "document"),
    ("documnet", "document"),
    ("performace", "performance"),
];

/// Yerleşik temel Türkçe ofis, akademik ve günlük sözcük kökleri + temel İngilizce kökler.
const BASE_WORDS_TR_EN: &[&str] = &[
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
];
