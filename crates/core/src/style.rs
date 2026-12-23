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
        if !s.is_ascii() {
            return None;
        }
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

/// MS Word 365 yerleşik paragraf ve başlık stilleri (16 zengin stil, Başlık 1–6 dahil).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
pub enum ParagraphStyle {
    #[default]
    Normal,
    NoSpacing,
    Heading1,
    Heading2,
    Heading3,
    Heading4,
    Heading5,
    Heading6,
    Title,
    Subtitle,
    SubtleEmphasis,
    IntenseEmphasis,
    Quote,
    IntenseQuote,
    Caption,
    Code,
}

/// MS Word "Stili Değiştir" penceresiyle kullanıcı tarafından düzenlenebilir stil tanımı.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StyleDefinition {
    /// Boş dize (`""`) ise belgenin varsayılan yazı tipi kullanılır.
    pub font_family: String,
    pub font_size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub color: Option<ColorRgb>,
    pub alignment: Alignment,
    pub line_spacing: f32,
    pub space_before_pt: f32,
    pub space_after_pt: f32,
    pub shading: Option<ColorRgb>,
    pub border_bottom: bool,
    #[serde(default)]
    pub all_caps: bool,
}

impl StyleDefinition {
    /// Seçilen yerleşik stil için MS Word 365 fabrika varsayılan tanımını döndürür.
    pub fn default_for(ps: ParagraphStyle) -> Self {
        Self {
            font_family: if ps == ParagraphStyle::Code {
                "Consolas".to_string()
            } else {
                String::new()
            },
            font_size: ps.default_font_size(),
            bold: ps.default_bold(),
            italic: ps.default_italic(),
            underline: false,
            color: ps.default_color(),
            alignment: ps.default_alignment(),
            line_spacing: ps.default_line_spacing(),
            space_before_pt: ps.default_space_before_pt(),
            space_after_pt: ps.default_space_after_pt(),
            shading: ps.default_shading(),
            border_bottom: ps.default_border_bottom(),
            all_caps: false,
        }
    }
}

impl ParagraphStyle {
    pub const ALL: &'static [ParagraphStyle] = &[
        ParagraphStyle::Normal,
        ParagraphStyle::NoSpacing,
        ParagraphStyle::Heading1,
        ParagraphStyle::Heading2,
        ParagraphStyle::Heading3,
        ParagraphStyle::Heading4,
        ParagraphStyle::Heading5,
        ParagraphStyle::Heading6,
        ParagraphStyle::Title,
        ParagraphStyle::Subtitle,
        ParagraphStyle::SubtleEmphasis,
        ParagraphStyle::IntenseEmphasis,
        ParagraphStyle::Quote,
        ParagraphStyle::IntenseQuote,
        ParagraphStyle::Caption,
        ParagraphStyle::Code,
    ];

    /// Tüm 6 akademik/belge başlık seviyesi (`Başlık 1` – `Başlık 6`).
    pub const HEADINGS: &'static [ParagraphStyle] = &[
        ParagraphStyle::Heading1,
        ParagraphStyle::Heading2,
        ParagraphStyle::Heading3,
        ParagraphStyle::Heading4,
        ParagraphStyle::Heading5,
        ParagraphStyle::Heading6,
    ];

    /// Giriş → Stiller şeridinde canlı `AaBbCc` kartı olarak doğrudan görünen ana stiller.
    pub const RIBBON_PREVIEW: &'static [ParagraphStyle] = &[
        ParagraphStyle::Normal,
        ParagraphStyle::NoSpacing,
        ParagraphStyle::Heading1,
        ParagraphStyle::Heading2,
        ParagraphStyle::Heading3,
        ParagraphStyle::Title,
    ];

    pub fn label_tr(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::NoSpacing => "Aralık Yok",
            Self::Heading1 => "Başlık 1",
            Self::Heading2 => "Başlık 2",
            Self::Heading3 => "Başlık 3",
            Self::Heading4 => "Başlık 4",
            Self::Heading5 => "Başlık 5",
            Self::Heading6 => "Başlık 6",
            Self::Title => "Konu Başlığı",
            Self::Subtitle => "Alt Başlık",
            Self::SubtleEmphasis => "Hafif Vurgu",
            Self::IntenseEmphasis => "Yoğun Vurgu",
            Self::Quote => "Alıntı",
            Self::IntenseQuote => "Yoğun Alıntı",
            Self::Caption => "Resim Yazısı",
            Self::Code => "Kod Bloğu",
        }
    }

    /// OOXML `w:pStyle/@w:val` kimliği.
    pub fn ooxml_style_id(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::NoSpacing => "NoSpacing",
            Self::Heading1 => "Heading1",
            Self::Heading2 => "Heading2",
            Self::Heading3 => "Heading3",
            Self::Heading4 => "Heading4",
            Self::Heading5 => "Heading5",
            Self::Heading6 => "Heading6",
            Self::Title => "Title",
            Self::Subtitle => "Subtitle",
            Self::SubtleEmphasis => "SubtleEmphasis",
            Self::IntenseEmphasis => "IntenseEmphasis",
            Self::Quote => "Quote",
            Self::IntenseQuote => "IntenseQuote",
            Self::Caption => "Caption",
            Self::Code => "Code",
        }
    }

    /// OOXML stil kimliğinden (İngilizce/Türkçe MS Word varyantları dahil) eşleme yapar.
    pub fn from_ooxml_style_id(id: &str) -> Self {
        let low = id.trim().to_lowercase();
        match low.as_str() {
            "nospacing" | "aralikyok" | "aralık yok" | "aralkyok" => Self::NoSpacing,
            "title" | "konubasligi" | "konubal" | "konu başlığı" => Self::Title,
            "subtitle" | "altbaslik" | "altbalk" | "alt başlık" => Self::Subtitle,
            "heading1" | "heading 1" | "1" | "baslik1" | "başlık 1" | "balk1" => Self::Heading1,
            "heading2" | "heading 2" | "2" | "baslik2" | "başlık 2" | "balk2" | "tocheading" => Self::Heading2,
            "heading3" | "heading 3" | "3" | "baslik3" | "başlık 3" | "balk3" => Self::Heading3,
            "heading4" | "heading 4" | "4" | "baslik4" | "başlık 4" | "balk4" => Self::Heading4,
            "heading5" | "heading 5" | "5" | "baslik5" | "başlık 5" | "balk5" => Self::Heading5,
            "heading6" | "heading 6" | "6" | "baslik6" | "başlık 6" | "balk6" => Self::Heading6,
            "subtleemphasis" | "hafifvurgu" => Self::SubtleEmphasis,
            "intenseemphasis" | "yogunvurgu" | "younvurgu" => Self::IntenseEmphasis,
            "quote" | "alinti" | "alnt" => Self::Quote,
            "intensequote" | "yogunalinti" | "younalnt" => Self::IntenseQuote,
            "caption" | "resimyazisi" | "resimyazs" => Self::Caption,
            "code" | "codeblock" | "htmlpre" => Self::Code,
            _ => Self::Normal,
        }
    }

    /// Gezinti bölmesi ve İçindekiler (TOC) için başlık seviyesi (`1..=6`).
    pub fn heading_level(self) -> Option<u8> {
        match self {
            Self::Heading1 => Some(1),
            Self::Heading2 => Some(2),
            Self::Heading3 => Some(3),
            Self::Heading4 => Some(4),
            Self::Heading5 => Some(5),
            Self::Heading6 => Some(6),
            _ => None,
        }
    }

    pub fn default_font_size(self) -> f32 {
        match self {
            Self::Normal | Self::NoSpacing => 11.0,
            Self::Title => 26.0,
            Self::Subtitle => 14.5,
            Self::Heading1 => 18.0,
            Self::Heading2 => 15.0,
            Self::Heading3 => 13.0,
            Self::Heading4 => 11.5,
            Self::Heading5 => 11.0,
            Self::Heading6 => 10.5,
            Self::SubtleEmphasis | Self::IntenseEmphasis | Self::Quote => 11.0,
            Self::IntenseQuote => 11.5,
            Self::Caption => 9.5,
            Self::Code => 10.0,
        }
    }

    pub fn default_bold(self) -> bool {
        matches!(
            self,
            Self::Title
                | Self::Heading1
                | Self::Heading2
                | Self::Heading3
                | Self::Heading4
                | Self::Heading5
                | Self::Heading6
                | Self::IntenseEmphasis
                | Self::IntenseQuote
                | Self::Caption
        )
    }

    pub fn default_italic(self) -> bool {
        matches!(
            self,
            Self::Subtitle
                | Self::Heading4
                | Self::Heading6
                | Self::SubtleEmphasis
                | Self::IntenseEmphasis
                | Self::Quote
                | Self::IntenseQuote
                | Self::Caption
        )
    }

    pub fn default_color(self) -> Option<ColorRgb> {
        match self {
            Self::Heading1 | Self::Heading2 | Self::Heading4 | Self::Heading5 => {
                Some(ColorRgb::HEADING_BLUE)
            }
            Self::Heading3 => Some(ColorRgb::new(31, 55, 99)),
            Self::Heading6 | Self::Subtitle | Self::SubtleEmphasis | Self::Quote => {
                Some(ColorRgb::MUTED_GRAY)
            }
            Self::IntenseEmphasis | Self::IntenseQuote => Some(ColorRgb::WORD_BLUE),
            Self::Caption => Some(ColorRgb::new(68, 84, 106)),
            _ => None,
        }
    }

    pub fn default_alignment(self) -> Alignment {
        match self {
            Self::IntenseQuote => Alignment::Center,
            _ => Alignment::Left,
        }
    }

    pub fn default_line_spacing(self) -> f32 {
        match self {
            Self::NoSpacing | Self::Code => 1.0,
            _ => 1.15,
        }
    }

    pub fn default_shading(self) -> Option<ColorRgb> {
        match self {
            Self::Code => Some(ColorRgb::new(244, 246, 249)),
            Self::Quote => Some(ColorRgb::new(248, 250, 253)),
            Self::IntenseQuote => Some(ColorRgb::new(236, 243, 252)),
            _ => None,
        }
    }

    pub fn default_border_bottom(self) -> bool {
        matches!(self, Self::IntenseQuote)
    }

    pub fn default_space_before_pt(self) -> f32 {
        match self {
            Self::Normal | Self::NoSpacing | Self::Title => 0.0,
            Self::Subtitle | Self::SubtleEmphasis | Self::IntenseEmphasis => 2.0,
            Self::Heading1 => 14.0,
            Self::Heading2 => 10.0,
            Self::Heading3 => 8.0,
            Self::Heading4 => 6.0,
            Self::Heading5 | Self::Heading6 => 4.0,
            Self::Quote | Self::Code => 6.0,
            Self::IntenseQuote => 10.0,
            Self::Caption => 4.0,
        }
    }

    pub fn default_space_after_pt(self) -> f32 {
        match self {
            Self::NoSpacing => 0.0,
            Self::Normal | Self::SubtleEmphasis | Self::IntenseEmphasis => 8.0,
            Self::Title => 4.0,
            Self::Subtitle => 10.0,
            Self::Heading1 => 4.0,
            Self::Heading2 => 3.0,
            Self::Heading3 | Self::Heading4 | Self::Heading5 | Self::Heading6 => 2.0,
            Self::Quote | Self::Code => 8.0,
            Self::IntenseQuote => 10.0,
            Self::Caption => 6.0,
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
