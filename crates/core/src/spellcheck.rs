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
    ("psikolog", "psikolog"),
    ("şefkat", "şefkat"),
    ("şevkat", "şefkat"),
    ("tespit", "tespit"),
    ("tesbit", "tespit"),
    ("taahüt", "taahhüt"),
    ("mahçup", "mahcup"),
    ("mevzuat", "mevzuat"),
    ("mevzuaat", "mevzuat"),
    ("kordinatör", "koordinatör"),
    ("matamatik", "matematik"),
    ("istatislik", "istatistik"),
    ("algortima", "algoritma"),
    ("degerlendirme", "değerlendirme"),
    ("yönetmelik", "yönetmelik"),
    ("yonetmelik", "yönetmelik"),
    ("sözlesme", "sözleşme"),
    ("sozlesme", "sözleşme"),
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
];
