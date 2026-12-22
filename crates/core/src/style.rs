//! Zengin metin, paragraf stili, hizalama, liste ve Türkçe uyumlu harf dönüşümü tanımları.

use serde::{Deserialize, Serialize};

/// 24-bit RGB renk temsili (OOXML `RRGGBB` ve egui `Color32` arasında ortak köprü).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct ColorRgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl ColorRgb {
    pub const BLACK: Self = Self { r: 0, g: 0, b: 0 };
    pub const WHITE: Self = Self {
        r: 255,
        g: 255,
        b: 255,
    };
    pub const WORD_BLUE: Self = Self {
        r: 24,
        g: 90,
        b: 189,
    };
    pub const HEADING_BLUE: Self = Self {
        r: 47,
        g: 84,
        b: 150,
    };
    pub const MUTED_GRAY: Self = Self {
        r: 89,
        g: 89,
        b: 89,
    };

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// 6 karakterli HEX renk dizesinden (`#185ABD` veya `185ABD`) renk ayrıştırır.
    pub fn from_hex(hex: &str) -> Option<Self> {
        let s = hex.trim().trim_start_matches('#');
        if s.len() == 6 {
            let r = u8::from_str_radix(&s[0..2], 16).ok()?;
            let g = u8::from_str_radix(&s[2..4], 16).ok()?;
            let b = u8::from_str_radix(&s[4..6], 16).ok()?;
            Some(Self { r, g, b })
        } else if s.len() == 8 {
            // ARGB (OOXML bazen AARRGGBB kullanır)
            let r = u8::from_str_radix(&s[2..4], 16).ok()?;
            let g = u8::from_str_radix(&s[4..6], 16).ok()?;
            let b = u8::from_str_radix(&s[6..8], 16).ok()?;
            Some(Self { r, g, b })
        } else {
            None
        }
    }

    /// OOXML uyumlu büyük harfli 6 haneli HEX dizesi (`RRGGBB`) döndürür.
    pub fn to_hex(self) -> String {
        format!("{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

/// Karakter düzeyinde (run) metin biçimlendirmesi.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextStyle {
    pub font_family: String,
    pub font_size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub superscript: bool,
    pub subscript: bool,
    pub color: Option<ColorRgb>,
    pub highlight: Option<ColorRgb>,
    pub hyperlink: Option<String>,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            font_family: "Calibri".to_string(),
            font_size: 11.0,
            bold: false,
            italic: false,
            underline: false,
            strikethrough: false,
            superscript: false,
            subscript: false,
            color: None,
            highlight: None,
            hyperlink: None,
        }
    }
}

impl TextStyle {
    /// Varsayılan belge font ve boyutuyla yeni stil oluşturur.
    pub fn with_defaults(font_family: impl Into<String>, font_size: f32) -> Self {
        Self {
            font_family: font_family.into(),
            font_size: font_size.clamp(6.0, 144.0),
            ..Self::default()
        }
    }

    /// Karakter biçimlendirmesini sıfırlar (varsayılan font ve boyut korunur).
    pub fn clear_formatting(&mut self, default_font: &str, default_size: f32) {
        self.font_family = default_font.to_string();
        self.font_size = default_size;
        self.bold = false;
        self.italic = false;
        self.underline = false;
        self.strikethrough = false;
        self.superscript = false;
        self.subscript = false;
        self.color = None;
        self.highlight = None;
    }
}

/// MS Word yerleşik paragraf stilleri.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ParagraphStyle {
    #[default]
    Normal,
    Title,
    Subtitle,
    Heading1,
    Heading2,
    Heading3,
    Heading4,
    Quote,
    Code,
}

impl ParagraphStyle {
    pub const ALL: &'static [ParagraphStyle] = &[
        ParagraphStyle::Normal,
        ParagraphStyle::Title,
        ParagraphStyle::Subtitle,
        ParagraphStyle::Heading1,
        ParagraphStyle::Heading2,
        ParagraphStyle::Heading3,
        ParagraphStyle::Heading4,
        ParagraphStyle::Quote,
        ParagraphStyle::Code,
    ];

    pub fn label_tr(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Title => "Konu Başlığı",
            Self::Subtitle => "Alt Başlık",
            Self::Heading1 => "Başlık 1",
            Self::Heading2 => "Başlık 2",
            Self::Heading3 => "Başlık 3",
            Self::Heading4 => "Başlık 4",
            Self::Quote => "Alıntı",
            Self::Code => "Kod Bloğu",
        }
    }

    /// OOXML `w:pStyle/@w:val` kimliği.
    pub fn ooxml_style_id(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Title => "Title",
            Self::Subtitle => "Subtitle",
            Self::Heading1 => "Heading1",
            Self::Heading2 => "Heading2",
            Self::Heading3 => "Heading3",
            Self::Heading4 => "Heading4",
            Self::Quote => "Quote",
            Self::Code => "Code",
        }
    }

    /// OOXML stil kimliğinden (İngilizce/Türkçe/sayısal varyantlar dahil) eşleme yapar.
    pub fn from_ooxml_style_id(id: &str) -> Self {
        let low = id.trim().to_ascii_lowercase();
        match low.as_str() {
            "title" | "konubasligi" => Self::Title,
            "subtitle" | "altbaslik" => Self::Subtitle,
            "heading1" | "heading 1" | "1" | "baslik1" | "başlık 1" => Self::Heading1,
            "heading2" | "heading 2" | "2" | "baslik2" | "başlık 2" => Self::Heading2,
            "heading3" | "heading 3" | "3" | "baslik3" | "başlık 3" => Self::Heading3,
            "heading4" | "heading 4" | "4" | "baslik4" | "başlık 4" => Self::Heading4,
            "quote" | "intensequote" | "alinti" => Self::Quote,
            "code" | "codeblock" | "htmlpre" => Self::Code,
            _ => Self::Normal,
        }
    }

    /// Gezinti bölmesi ve İçindekiler (TOC) için başlık seviyesi (`1..=4`).
    pub fn heading_level(self) -> Option<u8> {
        match self {
            Self::Heading1 => Some(1),
            Self::Heading2 => Some(2),
            Self::Heading3 => Some(3),
            Self::Heading4 => Some(4),
            _ => None,
        }
    }

    pub fn default_font_size(self) -> f32 {
        match self {
            Self::Normal => 11.0,
            Self::Title => 26.0,
            Self::Subtitle => 15.0,
            Self::Heading1 => 18.0,
            Self::Heading2 => 15.0,
            Self::Heading3 => 13.0,
            Self::Heading4 => 11.5,
            Self::Quote => 11.0,
            Self::Code => 10.0,
        }
    }

    pub fn default_bold(self) -> bool {
        matches!(
            self,
            Self::Title | Self::Heading1 | Self::Heading2 | Self::Heading3 | Self::Heading4
        )
    }

    pub fn default_italic(self) -> bool {
        matches!(self, Self::Subtitle | Self::Quote | Self::Heading4)
    }

    pub fn default_color(self) -> Option<ColorRgb> {
        match self {
            Self::Heading1 | Self::Heading2 | Self::Heading3 | Self::Heading4 => {
                Some(ColorRgb::HEADING_BLUE)
            }
            Self::Subtitle | Self::Quote => Some(ColorRgb::MUTED_GRAY),
            _ => None,
        }
    }

    pub fn default_space_before_pt(self) -> f32 {
        match self {
            Self::Normal => 0.0,
            Self::Title => 0.0,
            Self::Subtitle => 2.0,
            Self::Heading1 => 14.0,
            Self::Heading2 => 10.0,
            Self::Heading3 => 8.0,
            Self::Heading4 => 6.0,
            Self::Quote => 6.0,
            Self::Code => 6.0,
        }
    }

    pub fn default_space_after_pt(self) -> f32 {
        match self {
            Self::Normal => 8.0,
            Self::Title => 4.0,
            Self::Subtitle => 10.0,
            Self::Heading1 => 4.0,
            Self::Heading2 => 3.0,
            Self::Heading3 => 2.0,
            Self::Heading4 => 2.0,
            Self::Quote => 8.0,
            Self::Code => 8.0,
        }
    }
}

/// Paragraf yatay hizalama modu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Alignment {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

impl Alignment {
    pub fn ooxml_val(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
            Self::Justify => "both",
        }
    }

    pub fn from_ooxml_val(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "center" => Self::Center,
            "right" | "end" => Self::Right,
            "both" | "distribute" | "justify" => Self::Justify,
            _ => Self::Left,
        }
    }
}

/// Paragraf liste türü.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ListKind {
    #[default]
    None,
    Bullet,
    Numbered,
}

/// Türkçe (`i ↔ İ`, `I ↔ ı`) tam uyumlu büyük/küçük harf dönüştürme kipleri.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaseTransform {
    SentenceCase,
    Lowercase,
    Uppercase,
    TitleCase,
    ToggleCase,
}

/// Tek karakteri Türkçe kurallarıyla büyük harfe çevirir (`i → İ`, `ı → I`).
pub fn to_upper_tr(c: char) -> String {
    match c {
        'i' => "İ".to_string(),
        'ı' => "I".to_string(),
        _ => c.to_uppercase().collect(),
    }
}

/// Tek karakteri Türkçe kurallarıyla küçük harfe çevirir (`İ → i`, `I → ı`).
pub fn to_lower_tr(c: char) -> String {
    match c {
        'İ' => "i".to_string(),
        'I' => "ı".to_string(),
        _ => c.to_lowercase().collect(),
    }
}

/// Metni seçilen büyük/küçük harf düzenine Türkçe kurallarıyla dönüştürür.
pub fn transform_text_tr(input: &str, mode: CaseTransform) -> String {
    match mode {
        CaseTransform::Uppercase => {
            let mut out = String::with_capacity(input.len());
            for c in input.chars() {
                out.push_str(&to_upper_tr(c));
            }
            out
        }
        CaseTransform::Lowercase => {
            let mut out = String::with_capacity(input.len());
            for c in input.chars() {
                out.push_str(&to_lower_tr(c));
            }
            out
        }
        CaseTransform::TitleCase => {
            let mut out = String::with_capacity(input.len());
            let mut start_of_word = true;
            for c in input.chars() {
                if c.is_alphabetic() {
                    if start_of_word {
                        out.push_str(&to_upper_tr(c));
                        start_of_word = false;
                    } else {
                        out.push_str(&to_lower_tr(c));
                    }
                } else {
                    out.push(c);
                    start_of_word = !c.is_alphanumeric() && c != '\'' && c != '’';
                }
            }
            out
        }
        CaseTransform::SentenceCase => {
            let mut out = String::with_capacity(input.len());
            let mut start_of_sentence = true;
            for c in input.chars() {
                if c.is_alphabetic() {
                    if start_of_sentence {
                        out.push_str(&to_upper_tr(c));
                        start_of_sentence = false;
                    } else {
                        out.push_str(&to_lower_tr(c));
                    }
                } else {
                    out.push(c);
                    if matches!(c, '.' | '!' | '?' | '\n') {
                        start_of_sentence = true;
                    }
                }
            }
            out
        }
        CaseTransform::ToggleCase => {
            let mut out = String::with_capacity(input.len());
            for c in input.chars() {
                if c.is_uppercase() {
                    out.push_str(&to_lower_tr(c));
                } else if c.is_lowercase() {
                    out.push_str(&to_upper_tr(c));
                } else {
                    out.push(c);
                }
            }
            out
        }
    }
}
