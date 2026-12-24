//! Sayfa boyutu (A4, Letter, A5, Legal), yönlendirme, kenar boşlukları ve üst/alt bilgi ayarları.

use serde::{Deserialize, Serialize};

use crate::ColorRgb;

/// 1 mm = 2.83464567 pt (1 inç = 25.4 mm = 72 pt)
pub const PT_PER_MM: f32 = 72.0 / 25.4;
/// 1 pt = 20 twips (OOXML `w:pgSz` ve `w:pgMar` birimi)
pub const TWIPS_PER_PT: f32 = 20.0;
/// 1 pt ≈ 1.3333 CSS/ekran pikseli (96 DPI referansı)
pub const PX_PER_PT: f32 = 96.0 / 72.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PageSize {
    #[default]
    A4,
    Letter,
    A5,
    Legal,
}

impl PageSize {
    pub const ALL: &'static [PageSize] = &[
        PageSize::A4,
        PageSize::Letter,
        PageSize::A5,
        PageSize::Legal,
    ];

    pub fn label_tr(self) -> &'static str {
        match self {
            Self::A4 => "A4 (210 × 297 mm)",
            Self::Letter => "Mektup / Letter (216 × 279 mm)",
            Self::A5 => "A5 (148 × 210 mm)",
            Self::Legal => "Legal (216 × 356 mm)",
        }
    }

    /// Dikey konumda `(genişlik_mm, yükseklik_mm)` döndürür.
    pub fn portrait_mm(self) -> (f32, f32) {
        match self {
            Self::A4 => (210.0, 297.0),
            Self::Letter => (215.9, 279.4),
            Self::A5 => (148.0, 210.0),
            Self::Legal => (215.9, 355.6),
        }
    }

    /// OOXML twips boyutundan en yakın standart sayfa boyutunu belirler.
    pub fn from_twips(w_twips: u32, h_twips: u32) -> (Self, Orientation) {
        let orient = if w_twips > h_twips {
            Orientation::Landscape
        } else {
            Orientation::Portrait
        };
        let (pw, ph) = if w_twips > h_twips {
            (h_twips, w_twips)
        } else {
            (w_twips, h_twips)
        };
        let w_mm = pw as f32 / (TWIPS_PER_PT * PT_PER_MM);
        let h_mm = ph as f32 / (TWIPS_PER_PT * PT_PER_MM);
        let mut best = Self::A4;
        let mut best_err = f32::MAX;
        for &sz in Self::ALL {
            let (sw, sh) = sz.portrait_mm();
            let err = (sw - w_mm).abs() + (sh - h_mm).abs();
            if err < best_err {
                best_err = err;
                best = sz;
            }
        }
        (best, orient)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Orientation {
    #[default]
    Portrait,
    Landscape,
}

impl Orientation {
    pub fn label_tr(self) -> &'static str {
        match self {
            Self::Portrait => "Dikey",
            Self::Landscape => "Yatay",
        }
    }
}

/// Sayfa kenar boşlukları (milimetre cinsinden).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PageMargins {
    pub top_mm: f32,
    pub bottom_mm: f32,
    pub left_mm: f32,
    pub right_mm: f32,
}

impl Default for PageMargins {
    fn default() -> Self {
        Self::normal()
    }
}

impl PageMargins {
    /// MS Word standart "Normal" kenar boşlukları (25.4 mm / 1 inç).
    pub fn normal() -> Self {
        Self {
            top_mm: 25.4,
            bottom_mm: 25.4,
            left_mm: 25.4,
            right_mm: 25.4,
        }
    }

    /// MS Word "Dar" kenar boşlukları (12.7 mm / 0.5 inç).
    pub fn narrow() -> Self {
        Self {
            top_mm: 12.7,
            bottom_mm: 12.7,
            left_mm: 12.7,
            right_mm: 12.7,
        }
    }

    /// MS Word "Orta" kenar boşlukları (üst/alt 25.4 mm, sol/sağ 19.1 mm).
    pub fn moderate() -> Self {
        Self {
            top_mm: 25.4,
            bottom_mm: 25.4,
            left_mm: 19.1,
            right_mm: 19.1,
        }
    }

    /// MS Word "Geniş" kenar boşlukları (üst/alt 25.4 mm, sol/sağ 50.8 mm).
    pub fn wide() -> Self {
        Self {
            top_mm: 25.4,
            bottom_mm: 25.4,
            left_mm: 50.8,
            right_mm: 50.8,
        }
    }

    pub fn preset_label(&self) -> &'static str {
        let eq = |a: f32, b: f32| (a - b).abs() < 0.6;
        if eq(self.top_mm, 25.4) && eq(self.left_mm, 25.4) && eq(self.right_mm, 25.4) {
            "Normal"
        } else if eq(self.top_mm, 12.7) && eq(self.left_mm, 12.7) {
            "Dar"
        } else if eq(self.top_mm, 25.4) && eq(self.left_mm, 19.1) {
            "Orta"
        } else if eq(self.top_mm, 25.4) && eq(self.left_mm, 50.8) {
            "Geniş"
        } else {
            "Özel"
        }
    }
}

/// Sayfa kenarlığı stili.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PageBorderStyle {
    #[default]
    None,
    Thin,
    Double,
    Accent,
}

impl PageBorderStyle {
    pub fn label_tr(self) -> &'static str {
        match self {
            Self::None => "Yok",
            Self::Thin => "İnce Çizgi",
            Self::Double => "Çift Çizgi",
            Self::Accent => "Vurgulu Çerçeve",
        }
    }
}

/// Sayfa arkası filigranı (Watermark).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Watermark {
    pub text: String,
    pub color: ColorRgb,
    pub opacity: f32,
    pub diagonal: bool,
}

impl Watermark {
    pub fn preset(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            color: ColorRgb::new(150, 160, 175),
            opacity: 0.22,
            diagonal: true,
        }
    }
}

fn default_page_columns() -> u8 {
    1
}

fn default_column_gap_mm() -> f32 {
    8.0
}

/// Belgenin sayfa yapısı, üstbilgi/altbilgi, filigran, sayfa rengi, kenarlığı ve sütun ayarları.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PageSetup {
    pub size: PageSize,
    pub orientation: Orientation,
    pub margins: PageMargins,
    pub header_text: String,
    pub footer_text: String,
    pub show_page_numbers: bool,
    pub different_first_page: bool,
    pub watermark: Option<Watermark>,
    pub page_color: Option<ColorRgb>,
    pub page_border: PageBorderStyle,
    pub page_border_color: ColorRgb,
    #[serde(default = "default_page_columns", alias = "column_count")]
    pub columns: u8,
    #[serde(default = "default_column_gap_mm")]
    pub column_gap_mm: f32,
    #[serde(default)]
    pub show_line_numbers: bool,
}

impl Default for PageSetup {
    fn default() -> Self {
        Self {
            size: PageSize::A4,
            orientation: Orientation::Portrait,
            margins: PageMargins::normal(),
            header_text: String::new(),
            footer_text: String::new(),
            show_page_numbers: true,
            different_first_page: false,
            watermark: None,
            page_color: None,
            page_border: PageBorderStyle::None,
            page_border_color: ColorRgb::WORD_BLUE,
            columns: 1,
            column_gap_mm: 8.0,
            show_line_numbers: false,
        }
    }
}

impl PageSetup {
    /// Etkin `(genişlik_mm, yükseklik_mm)` boyutunu yönlendirmeye göre döndürür.
    pub fn dimensions_mm(&self) -> (f32, f32) {
        let (w, h) = self.size.portrait_mm();
        match self.orientation {
            Orientation::Portrait => (w, h),
            Orientation::Landscape => (h, w),
        }
    }

    /// Etkin sayfa boyutunu ekran pikseli (`96 DPI`, `%100` yakınlaştırma) cinsinden döndürür.
    pub fn dimensions_px(&self) -> (f32, f32) {
        let (w_mm, h_mm) = self.dimensions_mm();
        (w_mm * PT_PER_MM * PX_PER_PT, h_mm * PT_PER_MM * PX_PER_PT)
    }

    /// Kenar boşluklarını ekran pikseli (`96 DPI`, `%100` yakınlaştırma) cinsinden döndürür: `(sol, sağ, üst, alt)`.
    pub fn margins_px(&self) -> (f32, f32, f32, f32) {
        let k = PT_PER_MM * PX_PER_PT;
        (
            self.margins.left_mm * k,
            self.margins.right_mm * k,
            self.margins.top_mm * k,
            self.margins.bottom_mm * k,
        )
    }

    /// OOXML twips boyutları: `(w_twips, h_twips)`.
    pub fn dimensions_twips(&self) -> (u32, u32) {
        let (w_mm, h_mm) = self.dimensions_mm();
        let k = PT_PER_MM * TWIPS_PER_PT;
        ((w_mm * k).round() as u32, (h_mm * k).round() as u32)
    }

    /// OOXML twips kenar boşlukları: `(top, right, bottom, left)`.
    pub fn margins_twips(&self) -> (u32, u32, u32, u32) {
        let k = PT_PER_MM * TWIPS_PER_PT;
        (
            (self.margins.top_mm * k).round() as u32,
            (self.margins.right_mm * k).round() as u32,
            (self.margins.bottom_mm * k).round() as u32,
            (self.margins.left_mm * k).round() as u32,
        )
    }
}
