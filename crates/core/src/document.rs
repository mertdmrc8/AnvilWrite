//! AnvilWrite belge modeli: Run-bazlı paragraflar, bloklar, arama/değiştirme, istatistik ve Geri Al/Yinele.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

mod serde_arc_bytes {
    use std::sync::Arc;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(val: &Arc<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        val.as_ref().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Arc<Vec<u8>>, D::Error> {
        Vec::<u8>::deserialize(d).map(Arc::new)
    }
}

use crate::equation::EquationBlock;
use crate::page::PageSetup;
use crate::review::{
    Bookmark, ChangeKind, CitationSource, CitationStyle, DocumentComment, Footnote, TrackedChange,
};
use crate::style::{
    transform_text_tr, Alignment, CaseTransform, ColorRgb, ListKind, ParagraphStyle,
    StyleDefinition, TextStyle,
};

/// Tek bir stil grubuna sahip metin parçası (OOXML `w:r`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextRun {
    pub text: String,
    pub style: TextStyle,
}

impl TextRun {
    pub fn new(text: impl Into<String>, style: TextStyle) -> Self {
        Self {
            text: text.into(),
            style,
        }
    }

    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            style: TextStyle::default(),
        }
    }
}

/// Belge içindeki tek bir paragraf (OOXML `w:p`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Paragraph {
    pub id: u64,
    pub runs: Vec<TextRun>,
    pub style: ParagraphStyle,
    pub alignment: Alignment,
    pub list_kind: ListKind,
    pub list_level: u8,
    pub indent_left_pt: f32,
    pub first_line_indent_pt: f32,
    pub line_spacing: f32,
    pub space_before_pt: f32,
    pub space_after_pt: f32,
    pub shading: Option<ColorRgb>,
    pub border_bottom: bool,
    pub page_break_before: bool,
    #[serde(default)]
    pub column_break_before: bool,
    #[serde(default)]
    pub drop_cap: bool,
}

impl Paragraph {
    pub fn new(id: u64) -> Self {
        Self {
            id,
            runs: vec![TextRun::plain("")],
            style: ParagraphStyle::Normal,
            alignment: Alignment::Left,
            list_kind: ListKind::None,
            list_level: 0,
            indent_left_pt: 0.0,
            first_line_indent_pt: 0.0,
            line_spacing: 1.15,
            space_before_pt: 0.0,
            space_after_pt: 8.0,
            shading: None,
            border_bottom: false,
            page_break_before: false,
            column_break_before: false,
            drop_cap: false,
        }
    }

    pub fn with_text(id: u64, text: impl Into<String>, style: TextStyle) -> Self {
        let mut p = Self::new(id);
        p.runs = vec![TextRun::new(text, style)];
        p
    }

    /// Paragrafın düz metin birleşimini döndürür.
    pub fn plain_text(&self) -> String {
        let cap: usize = self.runs.iter().map(|r| r.text.len()).sum();
        let mut out = String::with_capacity(cap);
        for r in &self.runs {
            out.push_str(&r.text);
        }
        out
    }

    /// Paragraf metnini tek parça günceller; çoklu run varsa dokunulmayan run stillerini korur!
    pub fn set_plain_text_preserving_style(&mut self, new_text: String) {
        self.sync_plain_text_smart(new_text);
    }

    /// Çoklu run'lı paragrafta yazım yaparken yalnızca değişen aralıktaki run'ı günceller,
    /// diğer sözcüklerin kalın/italik/renk/vurgu stillerini 100% korur (gerçek MS Word davranışı!).
    pub fn sync_plain_text_smart(&mut self, new_text: String) {
        if self.runs.is_empty() {
            self.runs.push(TextRun::new(new_text, TextStyle::default()));
            return;
        }
        if self.runs.len() == 1 {
            self.runs[0].text = new_text;
            return;
        }
        let old_text = self.plain_text();
        if old_text == new_text {
            return;
        }
        let old_chars: Vec<char> = old_text.chars().collect();
        let new_chars: Vec<char> = new_text.chars().collect();
        let mut prefix = 0usize;
        while prefix < old_chars.len()
            && prefix < new_chars.len()
            && old_chars[prefix] == new_chars[prefix]
        {
            prefix += 1;
        }
        let mut suffix = 0usize;
        while suffix < (old_chars.len() - prefix)
            && suffix < (new_chars.len() - prefix)
            && old_chars[old_chars.len() - 1 - suffix] == new_chars[new_chars.len() - 1 - suffix]
        {
            suffix += 1;
        }
        let old_mid_end = old_chars.len() - suffix;
        let inserted: String = new_chars[prefix..new_chars.len() - suffix].iter().collect();

        // Değişen `[prefix, old_mid_end)` aralığını run'lara yansıt, dışındakilere dokunma!
        let mut rebuilt: Vec<TextRun> = Vec::with_capacity(self.runs.len() + 1);
        let mut cursor = 0usize;
        let mut inserted_done = false;
        let fallback_style = self.primary_style();

        for run in &self.runs {
            let rchars: Vec<char> = run.text.chars().collect();
            let rlen = rchars.len();
            let rend = cursor + rlen;

            if rend <= prefix {
                rebuilt.push(run.clone());
                if rend == prefix && !inserted_done && prefix == old_mid_end {
                    rebuilt.push(TextRun::new(inserted.clone(), run.style.clone()));
                    inserted_done = true;
                }
            } else if cursor >= old_mid_end {
                if !inserted_done {
                    rebuilt.push(TextRun::new(inserted.clone(), run.style.clone()));
                    inserted_done = true;
                }
                rebuilt.push(run.clone());
            } else {
                let keep_l = prefix.saturating_sub(cursor).min(rlen);
                let keep_r_start = old_mid_end.saturating_sub(cursor).min(rlen);
                if keep_l > 0 {
                    let s: String = rchars[..keep_l].iter().collect();
                    rebuilt.push(TextRun::new(s, run.style.clone()));
                }
                if !inserted_done {
                    if !inserted.is_empty() {
                        rebuilt.push(TextRun::new(inserted.clone(), run.style.clone()));
                    }
                    inserted_done = true;
                }
                if keep_r_start < rlen {
                    let s: String = rchars[keep_r_start..].iter().collect();
                    rebuilt.push(TextRun::new(s, run.style.clone()));
                }
            }
            cursor = rend;
        }
        if !inserted_done && !inserted.is_empty() {
            rebuilt.push(TextRun::new(inserted, fallback_style.clone()));
        }
        if rebuilt.is_empty() {
            rebuilt.push(TextRun::new("", fallback_style));
        }
        self.runs = rebuilt;
        self.merge_adjacent_runs();
    }

    /// İmlecin bulunduğu karakter konumundan (`char_idx`) paragrafı ikiye böler; her iki parçada da
    /// run stilleri korunur (MS Word Enter davranışı!).
    pub fn split_at_char(
        &mut self,
        char_idx: usize,
        new_id: u64,
        default_font: &str,
        default_size: f32,
    ) -> Paragraph {
        let mut left_runs: Vec<TextRun> = Vec::new();
        let mut right_runs: Vec<TextRun> = Vec::new();
        let mut cursor = 0usize;
        let base_st = self.primary_style();

        for run in &self.runs {
            let rchars: Vec<char> = run.text.chars().collect();
            let rlen = rchars.len();
            let rend = cursor + rlen;
            if rend <= char_idx {
                left_runs.push(run.clone());
            } else if cursor >= char_idx {
                right_runs.push(run.clone());
            } else {
                let split_at = char_idx - cursor;
                if split_at > 0 {
                    left_runs.push(TextRun::new(
                        rchars[..split_at].iter().collect::<String>(),
                        run.style.clone(),
                    ));
                }
                if split_at < rlen {
                    right_runs.push(TextRun::new(
                        rchars[split_at..].iter().collect::<String>(),
                        run.style.clone(),
                    ));
                }
            }
            cursor = rend;
        }

        let right_empty = right_runs.iter().all(|r| r.text.is_empty());
        if left_runs.is_empty() {
            left_runs.push(TextRun::new("", base_st.clone()));
        }
        self.runs = left_runs;
        self.merge_adjacent_runs();

        let mut next = Paragraph::new(new_id);
        next.alignment = self.alignment;
        next.list_kind = self.list_kind;
        next.list_level = self.list_level;
        next.indent_left_pt = self.indent_left_pt;
        next.line_spacing = self.line_spacing;
        next.space_after_pt = self.space_after_pt;

        if right_empty {
            // Başlık sonunda Enter -> MS Word gibi otomatik Normal paragrafa geç!
            let next_st = if self.style != ParagraphStyle::Normal {
                next.style = ParagraphStyle::Normal;
                TextStyle::with_defaults(default_font, default_size)
            } else {
                base_st
            };
            next.runs = vec![TextRun::new("", next_st)];
        } else {
            next.style = self.style;
            next.runs = right_runs;
            next.merge_adjacent_runs();
        }
        next
    }

    /// Paragraftaki baskın metin stilini döndürür.
    pub fn primary_style(&self) -> TextStyle {
        self.runs
            .first()
            .map(|r| r.style.clone())
            .unwrap_or_default()
    }

    /// Paragrafın tamamına karakter stili güncellemesi uygular.
    pub fn apply_style_all(&mut self, mut updater: impl FnMut(&mut TextStyle)) {
        if self.runs.is_empty() {
            let mut st = TextStyle::default();
            updater(&mut st);
            self.runs.push(TextRun::new("", st));
            return;
        }
        for run in &mut self.runs {
            updater(&mut run.style);
        }
        self.merge_adjacent_runs();
    }

    /// Karakter indeks aralığına (`[char_start, char_end)`) özel stil uygular (run bölme destekli!).
    pub fn apply_style_range(
        &mut self,
        char_start: usize,
        char_end: usize,
        mut updater: impl FnMut(&mut TextStyle),
    ) {
        if char_start >= char_end {
            self.apply_style_all(updater);
            return;
        }

        let mut new_runs: Vec<TextRun> = Vec::with_capacity(self.runs.len() + 2);
        let mut cursor = 0usize;
        for run in &self.runs {
            let run_chars: Vec<char> = run.text.chars().collect();
            let run_len = run_chars.len();
            let run_end = cursor + run_len;

            if run_end <= char_start || cursor >= char_end {
                new_runs.push(run.clone());
            } else {
                let lo = char_start.saturating_sub(cursor).min(run_len);
                let hi = char_end.saturating_sub(cursor).min(run_len);

                if lo > 0 {
                    let prefix: String = run_chars[..lo].iter().collect();
                    new_runs.push(TextRun::new(prefix, run.style.clone()));
                }
                if hi > lo {
                    let mid: String = run_chars[lo..hi].iter().collect();
                    let mut st = run.style.clone();
                    updater(&mut st);
                    new_runs.push(TextRun::new(mid, st));
                }
                if hi < run_len {
                    let suffix: String = run_chars[hi..].iter().collect();
                    new_runs.push(TextRun::new(suffix, run.style.clone()));
                }
            }
            cursor = run_end;
        }

        if new_runs.is_empty() {
            let mut st = TextStyle::default();
            updater(&mut st);
            new_runs.push(TextRun::new("", st));
        }
        self.runs = new_runs;
        self.merge_adjacent_runs();
    }

    /// Aynı stile sahip bitişik run'ları birleştirerek bellek ve XML boyutunu minimumda tutar.
    pub fn merge_adjacent_runs(&mut self) {
        if self.runs.len() <= 1 {
            return;
        }
        let fallback_style = self.runs.first().map(|r| r.style.clone()).unwrap_or_default();
        let mut merged: Vec<TextRun> = Vec::with_capacity(self.runs.len());
        for run in self.runs.drain(..) {
            if run.text.is_empty() {
                continue;
            }
            if let Some(last) = merged.last_mut() {
                if last.style == run.style {
                    last.text.push_str(&run.text);
                    continue;
                }
            }
            merged.push(run);
        }
        if merged.is_empty() {
            merged.push(TextRun::new("", fallback_style));
        }
        self.runs = merged;
    }

    /// Named paragraf stilini fabrika varsayılanlarıyla uygular (Başlık 1–6, Normal, Alıntı, Kod vb.).
    pub fn apply_paragraph_style(&mut self, style: ParagraphStyle, default_font: &str) {
        let def = StyleDefinition::default_for(style);
        self.apply_style_definition(style, &def, default_font);
    }

    /// Kullanıcı tarafından özelleştirilmiş `StyleDefinition` tanımını paragrafa uygular (MS Word Stili Değiştir).
    pub fn apply_style_definition(
        &mut self,
        style: ParagraphStyle,
        def: &StyleDefinition,
        default_font: &str,
    ) {
        self.style = style;
        self.alignment = def.alignment;
        self.line_spacing = def.line_spacing.clamp(0.8, 3.0);
        self.space_before_pt = def.space_before_pt.clamp(0.0, 144.0);
        self.space_after_pt = def.space_after_pt.clamp(0.0, 144.0);
        self.shading = def.shading;
        self.border_bottom = def.border_bottom;
        let font = if def.font_family.trim().is_empty() {
            default_font.to_string()
        } else {
            def.font_family.clone()
        };
        let sz = def.font_size.clamp(6.0, 96.0);
        let bold = def.bold;
        let italic = def.italic;
        let underline = def.underline;
        let color = def.color;
        self.apply_style_all(|st| {
            st.font_family = font.clone();
            st.font_size = sz;
            st.bold = bold;
            st.italic = italic;
            st.underline = underline;
            st.color = color;
        });
        if def.all_caps {
            self.transform_case(CaseTransform::Uppercase);
        }
    }

    /// Paragrafın tüm biçimlendirmesini temizleyip `Normal` stile döndürür.
    pub fn clear_formatting(&mut self, default_font: &str, default_size: f32) {
        self.style = ParagraphStyle::Normal;
        self.alignment = Alignment::Left;
        self.list_kind = ListKind::None;
        self.list_level = 0;
        self.indent_left_pt = 0.0;
        self.first_line_indent_pt = 0.0;
        self.line_spacing = 1.15;
        self.space_before_pt = 0.0;
        self.space_after_pt = 8.0;
        self.shading = None;
        self.border_bottom = false;
        self.apply_style_all(|st| st.clear_formatting(default_font, default_size));
    }

    /// Paragraftaki tüm run metinlerini Türkçe kurallarıyla büyük/küçük harfe dönüştürür.
    pub fn transform_case(&mut self, mode: CaseTransform) {
        if self.runs.len() == 1 {
            self.runs[0].text = transform_text_tr(&self.runs[0].text, mode);
            return;
        }
        // Çoklu run'larda cümle/kelime sınırlarının bozulmaması için bütün metni dönüştürüp run uzunluklarına göre böl;
        // genişleyen harflerde (`ß` -> `SS`) kalan karakterleri son run'a ekle (asla metin kırpma!).
        let full = self.plain_text();
        let transformed: Vec<char> = transform_text_tr(&full, mode).chars().collect();
        let mut idx = 0usize;
        let run_count = self.runs.len();
        for (ri, run) in self.runs.iter_mut().enumerate() {
            let n = run.text.chars().count();
            let end = if ri + 1 == run_count {
                transformed.len()
            } else {
                (idx + n).min(transformed.len())
            };
            run.text = transformed[idx..end].iter().collect();
            idx = end;
        }
    }

    pub fn word_count(&self) -> usize {
        self.plain_text().split_whitespace().count()
    }

    pub fn char_count(&self) -> usize {
        self.runs.iter().map(|r| r.text.chars().count()).sum()
    }

    pub fn char_count_no_spaces(&self) -> usize {
        self.runs
            .iter()
            .flat_map(|r| r.text.chars())
            .filter(|c| !c.is_whitespace())
            .count()
    }

    /// Paragraf bir İçindekiler (TOC) satırı ise `(başlık_metni, sayfa_no)` döndürür.
    /// Hem yeni temiz sekme biçimini (`1. Giriş\t5`) hem eski noktalı biçimi (`1. Giriş ··· Sayfa 5`) tanır.
    pub fn parse_toc_entry(&self) -> Option<(String, String)> {
        let plain = self.plain_text();
        let trimmed = plain.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some((left, right)) = trimmed.rsplit_once('\t') {
            let title = left.trim();
            let page = right.trim().trim_start_matches("Sayfa").trim();
            if !title.is_empty() && !page.is_empty() && page.chars().all(|c| c.is_ascii_digit()) {
                return Some((title.to_string(), page.to_string()));
            }
        }
        for sep in ["······", "......"] {
            if let Some((left, right)) = trimmed.split_once(sep) {
                let title = left.trim_end_matches(['·', '.', ' ']).trim();
                let page = right
                    .trim_start_matches(['·', '.', ' '])
                    .trim()
                    .trim_start_matches("Sayfa")
                    .trim();
                if !title.is_empty() && !page.is_empty() && page.chars().all(|c| c.is_ascii_digit()) {
                    return Some((title.to_string(), page.to_string()));
                }
            }
        }
        None
    }

    pub fn is_empty(&self) -> bool {
        self.runs.iter().all(|r| r.text.is_empty())
    }
}

fn default_span_one() -> usize {
    1
}

/// Belge içi tablo hücresi (`w:tc` — yatay `gridSpan` ve dikey `vMerge` birleştirme destekli).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TableCell {
    pub text: String,
    pub bold: bool,
    pub alignment: Alignment,
    pub shading: Option<ColorRgb>,
    #[serde(default = "default_span_one")]
    pub col_span: usize,
    #[serde(default = "default_span_one")]
    pub row_span: usize,
    #[serde(default)]
    pub merged_hidden: bool,
}

impl Default for TableCell {
    fn default() -> Self {
        Self {
            text: String::new(),
            bold: false,
            alignment: Alignment::Left,
            shading: None,
            col_span: 1,
            row_span: 1,
            merged_hidden: false,
        }
    }
}

/// AnvilGrid canlı tablo bağlantısı kaynak üstverisi.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedGridSource {
    pub source_path: String,
    pub sheet_name: String,
    pub range_a1: String,
}

/// Belge içi etkileşimli tablo bloğu (`w:tbl`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TableBlock {
    pub id: u64,
    pub rows: Vec<Vec<TableCell>>,
    pub header_row: bool,
    pub show_borders: bool,
    #[serde(default)]
    pub caption: String,
    #[serde(default)]
    pub linked_grid_source: Option<LinkedGridSource>,
    /// Sütun genişlik yüzdeleri (toplamı 1.0 olacak şekilde normalize edilir; boşsa eşit dağıtılır).
    #[serde(default)]
    pub col_widths_pct: Vec<f32>,
}

impl TableBlock {
    pub fn new(id: u64, row_count: usize, col_count: usize) -> Self {
        let r_n = row_count.clamp(1, 50);
        let c_n = col_count.clamp(1, 20);
        let mut rows = Vec::with_capacity(r_n);
        for r in 0..r_n {
            let mut row = Vec::with_capacity(c_n);
            for _ in 0..c_n {
                let mut cell = TableCell::default();
                if r == 0 {
                    cell.bold = true;
                    cell.shading = Some(ColorRgb::new(235, 241, 250));
                }
                row.push(cell);
            }
            rows.push(row);
        }
        Self {
            id,
            rows,
            header_row: true,
            show_borders: true,
            caption: String::new(),
            linked_grid_source: None,
            col_widths_pct: Vec::new(),
        }
    }

    pub fn col_count(&self) -> usize {
        self.rows.iter().map(|r| r.len()).max().unwrap_or(0)
    }

    /// Sütun sayısına tam uyan ve toplamı 1.0 olan normalize sütun genişliği ağırlıkları döndürür.
    pub fn normalized_col_widths(&self) -> Vec<f32> {
        let cols = self.col_count().max(1);
        if self.col_widths_pct.len() == cols
            && self
                .col_widths_pct
                .iter()
                .all(|w| w.is_finite() && *w > 0.01)
        {
            let sum: f32 = self.col_widths_pct.iter().sum();
            if sum > 0.01 && sum.is_finite() {
                return self.col_widths_pct.iter().map(|w| *w / sum).collect();
            }
        }
        vec![1.0 / cols as f32; cols]
    }

    /// `left_col` ve `left_col + 1` sütunları arasındaki ayırıcıyı `delta_pct` kadar kaydırır.
    pub fn adjust_col_divider(&mut self, left_col: usize, delta_pct: f32) -> bool {
        let cols = self.col_count();
        if cols < 2 || left_col + 1 >= cols || !delta_pct.is_finite() || delta_pct.abs() < 1e-5 {
            return false;
        }
        let mut w = self.normalized_col_widths();
        let min_w = (0.08_f32).min(0.6 / cols as f32).max(0.03);
        let pair_sum = w[left_col] + w[left_col + 1];
        let new_left = (w[left_col] + delta_pct).clamp(min_w, (pair_sum - min_w).max(min_w));
        let new_right = (pair_sum - new_left).max(min_w);
        if (new_left - w[left_col]).abs() < 1e-5 {
            return false;
        }
        w[left_col] = new_left;
        w[left_col + 1] = new_right;
        let total: f32 = w.iter().sum();
        if total > 0.0 {
            for x in &mut w {
                *x /= total;
            }
        }
        self.col_widths_pct = w;
        true
    }

    pub fn add_row(&mut self) {
        let cols = self.col_count().max(1);
        self.rows.push(vec![TableCell::default(); cols]);
    }

    /// Tablo birleştirme değişmezlerini onarır (satır/sütun silme sonrası sahipsiz gizli hücre bırakmaz
    /// ve düzensiz satır uzunluklarını en geniş sütun sayısına hizalar).
    pub fn sanitize_merges(&mut self) {
        let rc = self.rows.len();
        let cc = self.rows.iter().map(|r| r.len()).max().unwrap_or(0);
        if rc == 0 || cc == 0 {
            return;
        }
        for row in &mut self.rows {
            if row.len() < cc {
                row.resize(cc, TableCell::default());
            }
        }
        let mut covered = vec![vec![false; cc]; rc];
        for r in 0..rc {
            for c in 0..self.rows[r].len() {
                if c >= cc {
                    break;
                }
                if covered[r][c] {
                    self.rows[r][c].merged_hidden = true;
                    self.rows[r][c].col_span = 1;
                    self.rows[r][c].row_span = 1;
                    continue;
                }
                self.rows[r][c].merged_hidden = false;
                let max_rs = rc - r;
                let max_cs = self.rows[r].len() - c;
                let rs = self.rows[r][c].row_span.clamp(1, max_rs);
                let cs = self.rows[r][c].col_span.clamp(1, max_cs);
                self.rows[r][c].row_span = rs;
                self.rows[r][c].col_span = cs;
                for dr in 0..rs {
                    for dc in 0..cs {
                        if (dr != 0 || dc != 0) && r + dr < rc && c + dc < cc {
                            covered[r + dr][c + dc] = true;
                        }
                    }
                }
            }
        }
    }

    pub fn remove_last_row(&mut self) {
        if self.rows.len() > 1 {
            self.rows.pop();
            self.sanitize_merges();
        }
    }

    pub fn add_col(&mut self) {
        if self.col_count() >= 20 {
            return;
        }
        let had_custom = !self.col_widths_pct.is_empty();
        let prev_w = if had_custom {
            self.normalized_col_widths()
        } else {
            Vec::new()
        };
        for (r_idx, row) in self.rows.iter_mut().enumerate() {
            let mut cell = TableCell::default();
            if r_idx == 0 && self.header_row {
                cell.bold = true;
                cell.shading = Some(ColorRgb::new(235, 241, 250));
            }
            row.push(cell);
        }
        if had_custom {
            let new_cols = self.col_count().max(1);
            let share = 1.0 / new_cols as f32;
            let mut next: Vec<f32> = prev_w.into_iter().map(|x| x * (1.0 - share)).collect();
            next.push(share);
            self.col_widths_pct = next;
        }
    }

    pub fn remove_last_col(&mut self) {
        if self.col_count() > 1 {
            for row in &mut self.rows {
                row.pop();
            }
            if !self.col_widths_pct.is_empty() {
                self.col_widths_pct.pop();
                self.col_widths_pct = self.normalized_col_widths();
            }
            self.sanitize_merges();
        }
    }

    /// Belirli satırın üstüne veya altına yeni satır ekler.
    pub fn insert_row_at(&mut self, idx: usize) {
        let cols = self.col_count().max(1);
        let at = idx.min(self.rows.len());
        self.rows.insert(at, vec![TableCell::default(); cols]);
        self.sanitize_merges();
    }

    /// Verilen `(r, c)` birleştirilmiş gizli (`merged_hidden`) bir hücre ise, onu kapsayan görünür
    /// ana (anchor) hücreye yönlendirir; bulunamazsa ilk görünür hücreyi döndürür.
    pub fn resolve_visible_cell(&self, r: usize, c: usize) -> (usize, usize) {
        if self.rows.is_empty() {
            return (0, 0);
        }
        let rr = r.min(self.rows.len() - 1);
        let max_c = self.rows[rr].len().saturating_sub(1);
        let cc = c.min(max_c);
        if !self.rows[rr][cc].merged_hidden {
            return (rr, cc);
        }
        for ar in 0..=rr {
            for ac in 0..=cc.min(self.rows[ar].len().saturating_sub(1)) {
                let cell = &self.rows[ar][ac];
                if !cell.merged_hidden {
                    let r_end = ar + cell.row_span.max(1);
                    let c_end = ac + cell.col_span.max(1);
                    if rr < r_end && cc < c_end {
                        return (ar, ac);
                    }
                }
            }
        }
        for (ar, row) in self.rows.iter().enumerate() {
            for (ac, cell) in row.iter().enumerate() {
                if !cell.merged_hidden {
                    return (ar, ac);
                }
            }
        }
        (0, 0)
    }

    /// Belirli satırı siler (en az 1 satır korunur; birleşik `row_span` aralıklarını bozmadan daraltır).
    pub fn remove_row_at(&mut self, idx: usize) {
        if self.rows.len() > 1 && idx < self.rows.len() {
            // Silinen satırı kapsayan üst birleşik hücrelerin `row_span` değerini 1 azalt
            for r in 0..idx {
                for cell in &mut self.rows[r] {
                    if !cell.merged_hidden && cell.row_span > 1 && r + cell.row_span > idx {
                        cell.row_span -= 1;
                    }
                }
            }
            // Silinen satırda başlayan dikey birleşik hücreleri bir alt satıra aktar
            if idx + 1 < self.rows.len() {
                let ncols = self.rows[idx].len().min(self.rows[idx + 1].len());
                for c in 0..ncols {
                    if !self.rows[idx][c].merged_hidden && self.rows[idx][c].row_span > 1 {
                        let moved = self.rows[idx][c].clone();
                        let dst = &mut self.rows[idx + 1][c];
                        dst.text = moved.text;
                        dst.bold = moved.bold;
                        dst.shading = moved.shading;
                        dst.col_span = moved.col_span;
                        dst.row_span = moved.row_span - 1;
                        dst.merged_hidden = false;
                    }
                }
            }
            self.rows.remove(idx);
            self.sanitize_merges();
        }
    }

    /// Belirli sütunu ekler.
    pub fn insert_col_at(&mut self, idx: usize) {
        if self.col_count() >= 20 {
            return;
        }
        for (r_idx, row) in self.rows.iter_mut().enumerate() {
            let at = idx.min(row.len());
            let mut cell = TableCell::default();
            if r_idx == 0 && self.header_row {
                cell.bold = true;
                cell.shading = Some(ColorRgb::new(235, 241, 250));
            }
            row.insert(at, cell);
        }
        self.sanitize_merges();
    }

    /// Belirli sütunu siler (en az 1 sütun korunur; yatay `col_span` aralıklarını komşu hücreyi yutmadan daraltır).
    pub fn remove_col_at(&mut self, idx: usize) {
        if self.col_count() > 1 {
            for row in &mut self.rows {
                if idx >= row.len() {
                    continue;
                }
                // Silinen sütunu kapsayan soldaki birleşik hücrenin `col_span` değerini 1 azalt
                for c in 0..idx {
                    if !row[c].merged_hidden && row[c].col_span > 1 && c + row[c].col_span > idx {
                        row[c].col_span -= 1;
                    }
                }
                // Silinen sütunda başlayan yatay birleşik hücreyi sağındaki hücreye aktar
                if !row[idx].merged_hidden && row[idx].col_span > 1 && idx + 1 < row.len() {
                    let moved = row[idx].clone();
                    let dst = &mut row[idx + 1];
                    dst.text = moved.text;
                    dst.bold = moved.bold;
                    dst.shading = moved.shading;
                    dst.col_span = moved.col_span - 1;
                    dst.row_span = moved.row_span;
                    dst.merged_hidden = false;
                }
                row.remove(idx);
            }
            if idx < self.col_widths_pct.len() {
                self.col_widths_pct.remove(idx);
                self.col_widths_pct = self.normalized_col_widths();
            }
            self.sanitize_merges();
        }
    }

    /// `(r, c)` hücresini sağındaki komşu hücreyle birleştirir (`w:gridSpan`).
    pub fn merge_right(&mut self, r: usize, c: usize) -> bool {
        if r >= self.rows.len() || c >= self.rows[r].len() || self.rows[r][c].merged_hidden {
            return false;
        }
        let span = self.rows[r][c].col_span.max(1);
        let rs = self.rows[r][c].row_span.max(1);
        let next_c = c + span;
        if next_c >= self.rows[r].len() || self.rows[r][next_c].merged_hidden {
            return false;
        }
        // Dikey yayılımı eşleşmeyen hücreleri birleştirmek sahipsiz gizli hücre yaratır; eşitliği doğrula!
        if self.rows[r][next_c].row_span.max(1) != rs {
            return false;
        }
        let next_span = self.rows[r][next_c].col_span.max(1);
        let next_txt = self.rows[r][next_c].text.trim().to_string();
        if !next_txt.is_empty() {
            if !self.rows[r][c].text.trim().is_empty() {
                self.rows[r][c].text.push(' ');
            }
            self.rows[r][c].text.push_str(&next_txt);
        }
        self.rows[r][c].col_span = span + next_span;
        for dr in 0..rs {
            if r + dr >= self.rows.len() {
                break;
            }
            for hidden_c in next_c..(next_c + next_span).min(self.rows[r + dr].len()) {
                self.rows[r + dr][hidden_c].text.clear();
                self.rows[r + dr][hidden_c].col_span = 1;
                self.rows[r + dr][hidden_c].row_span = 1;
                self.rows[r + dr][hidden_c].merged_hidden = true;
            }
        }
        true
    }

    /// `(r, c)` hücresini altındaki komşu hücreyle birleştirir (`w:vMerge`).
    pub fn merge_down(&mut self, r: usize, c: usize) -> bool {
        if r >= self.rows.len() || c >= self.rows[r].len() || self.rows[r][c].merged_hidden {
            return false;
        }
        let span = self.rows[r][c].row_span.max(1);
        let cs = self.rows[r][c].col_span.max(1);
        let next_r = r + span;
        if next_r >= self.rows.len()
            || c >= self.rows[next_r].len()
            || self.rows[next_r][c].merged_hidden
        {
            return false;
        }
        // Yatay yayılımı eşleşmiyorsa (ör. üstte col_span=2, altta 1) alt satırdaki tüm kaplanan sütunları gizle!
        if self.rows[next_r][c].col_span.max(1) != cs {
            return false;
        }
        let next_span = self.rows[next_r][c].row_span.max(1);
        let next_txt = self.rows[next_r][c].text.trim().to_string();
        if !next_txt.is_empty() {
            if !self.rows[r][c].text.trim().is_empty() {
                self.rows[r][c].text.push('\n');
            }
            self.rows[r][c].text.push_str(&next_txt);
        }
        self.rows[r][c].row_span = span + next_span;
        for hr in next_r..(next_r + next_span).min(self.rows.len()) {
            for hc in c..(c + cs).min(self.rows[hr].len()) {
                self.rows[hr][hc].text.clear();
                self.rows[hr][hc].row_span = 1;
                self.rows[hr][hc].col_span = 1;
                self.rows[hr][hc].merged_hidden = true;
            }
        }
        true
    }

    /// Birleştirilmiş `(r, c)` hücresini tekrar bağımsız hücrelere böler.
    pub fn split_cell(&mut self, r: usize, c: usize) -> bool {
        if r >= self.rows.len() || c >= self.rows[r].len() {
            return false;
        }
        let cs = self.rows[r][c].col_span.max(1);
        let rs = self.rows[r][c].row_span.max(1);
        if cs == 1 && rs == 1 {
            return false;
        }
        for rr in r..(r + rs).min(self.rows.len()) {
            for cc in c..(c + cs).min(self.rows[rr].len()) {
                self.rows[rr][cc].col_span = 1;
                self.rows[rr][cc].row_span = 1;
                self.rows[rr][cc].merged_hidden = false;
            }
        }
        true
    }

    /// MS Word Tablo Tasarımı hazır stil şablonunu uygular.
    pub fn apply_preset(&mut self, preset: TableStylePreset) {
        for (r_idx, row) in self.rows.iter_mut().enumerate() {
            for cell in row.iter_mut() {
                match preset {
                    TableStylePreset::PlainGrid => {
                        self.show_borders = true;
                        cell.bold = r_idx == 0 && self.header_row;
                        cell.shading = None;
                    }
                    TableStylePreset::ClassicBlue => {
                        self.show_borders = true;
                        cell.bold = r_idx == 0 && self.header_row;
                        cell.shading = if r_idx == 0 && self.header_row {
                            Some(ColorRgb::new(217, 232, 248))
                        } else if r_idx % 2 == 0 {
                            Some(ColorRgb::new(245, 248, 252))
                        } else {
                            None
                        };
                    }
                    TableStylePreset::CorporateNavy => {
                        self.show_borders = true;
                        cell.bold = r_idx == 0 && self.header_row;
                        cell.shading = if r_idx == 0 && self.header_row {
                            Some(ColorRgb::new(206, 222, 244))
                        } else {
                            None
                        };
                    }
                    TableStylePreset::AcademicApa7 => {
                        self.show_borders = false;
                        cell.bold = r_idx == 0 && self.header_row;
                        cell.shading = if r_idx == 0 && self.header_row {
                            Some(ColorRgb::new(244, 246, 249))
                        } else {
                            None
                        };
                    }
                    TableStylePreset::ZebraStriped => {
                        self.show_borders = true;
                        cell.bold = r_idx == 0 && self.header_row;
                        cell.shading = if r_idx == 0 && self.header_row {
                            Some(ColorRgb::new(226, 232, 240))
                        } else if r_idx % 2 == 1 {
                            Some(ColorRgb::new(248, 250, 252))
                        } else {
                            None
                        };
                    }
                }
            }
        }
    }

    /// Tabloyu belirli bir sütuna göre sıralar (sayısal veya Türkçe alfabe sırası; başlık satırı korunur!).
    pub fn sort_by_column(&mut self, col_idx: usize, ascending: bool) {
        self.sort_by_column_opts(col_idx, ascending, self.header_row);
    }

    /// Tabloyu belirli bir sütuna göre sıralar (`has_header` açıkça belirlenebilir).
    pub fn sort_by_column_opts(&mut self, col_idx: usize, ascending: bool, has_header: bool) {
        let start = if has_header && self.rows.len() > 1 {
            1
        } else {
            0
        };
        if self.rows.len() <= start + 1 || col_idx >= self.col_count() {
            return;
        }
        // Sıralama öncesi `start..` aralığıyla kesişen tüm dikey birleştirmeleri çöz
        // ki satır sırası değişince sahipsiz `merged_hidden` / bozuk `row_span` kalmasın.
        self.sanitize_merges();
        let rc = self.rows.len();
        for r in 0..rc {
            let cc = self.rows[r].len();
            for c in 0..cc {
                if self.rows[r][c].merged_hidden {
                    continue;
                }
                let rs = self.rows[r][c].row_span.max(1);
                if rs > 1 && r + rs > start {
                    let cs = self.rows[r][c].col_span.max(1);
                    let new_rs = if r < start { start - r } else { 1 };
                    self.rows[r][c].row_span = new_rs;
                    for rr in (r + new_rs)..(r + rs).min(rc) {
                        for cc_idx in c..(c + cs).min(self.rows[rr].len()) {
                            self.rows[rr][cc_idx].merged_hidden = false;
                            self.rows[rr][cc_idx].row_span = 1;
                            self.rows[rr][cc_idx].col_span = 1;
                        }
                    }
                }
            }
        }
        self.rows[start..].sort_by(|a, b| {
            let ta = a.get(col_idx).map(|c| c.text.trim()).unwrap_or("");
            let tb = b.get(col_idx).map(|c| c.text.trim()).unwrap_or("");
            let ord = match (parse_table_number(ta), parse_table_number(tb)) {
                (Some(na), Some(nb)) => na.partial_cmp(&nb).unwrap_or(std::cmp::Ordering::Equal),
                _ => turkish_sort_key(ta).cmp(&turkish_sort_key(tb)),
            };
            if ascending { ord } else { ord.reverse() }
        });
        self.sanitize_merges();
    }

    /// MS Word `Tablo → Düzen → Formül` motoru (`=SUM(ABOVE)`, `=TOPLA(YUKARI)`, `=AVERAGE(ABOVE)`,
    /// `=ORTALAMA(YUKARI)`, `=COUNT(ABOVE)`, `=SAY(YUKARI)`, `=MIN(ABOVE)`, `=MAX(ABOVE)`, `=SUM(LEFT)`).
    pub fn evaluate_formula(&self, row: usize, col: usize, formula: &str) -> Option<String> {
        let f = formula.trim().to_uppercase();
        let f = f.strip_prefix('=').unwrap_or(&f).trim();
        let (fn_name, arg) = f.split_once('(')?;
        let fn_name = fn_name.trim();
        let arg = arg.trim_end_matches(')').trim();

        let nums: Vec<f64> = match arg {
            "ABOVE" | "YUKARI" | "ÜST" => (0..row)
                .filter_map(|r| self.rows.get(r).and_then(|rw| rw.get(col)))
                .filter_map(|c| parse_table_number(&c.text))
                .collect(),
            "LEFT" | "SOL" => (0..col)
                .filter_map(|c| self.rows.get(row).and_then(|rw| rw.get(c)))
                .filter_map(|c| parse_table_number(&c.text))
                .collect(),
            _ => return None,
        };

        let val = match fn_name {
            "SUM" | "TOPLA" => nums.iter().sum::<f64>(),
            "AVERAGE" | "ORTALAMA" => {
                if nums.is_empty() {
                    0.0
                } else {
                    nums.iter().sum::<f64>() / nums.len() as f64
                }
            }
            "COUNT" | "SAY" => nums.len() as f64,
            "MIN" | "MİN" => nums.iter().copied().fold(f64::INFINITY, f64::min),
            "MAX" | "MAK" => nums.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            _ => return None,
        };
        if !val.is_finite() {
            return Some("0".to_string());
        }
        if (val - val.round()).abs() < 1e-6 {
            Some(format!("{}", val.round() as i64))
        } else {
            Some(format!("{:.2}", val))
        }
    }

    pub fn word_count(&self) -> usize {
        self.rows
            .iter()
            .flat_map(|r| r.iter())
            .map(|c| c.text.split_whitespace().count())
            .sum()
    }

    pub fn char_count(&self) -> usize {
        self.rows
            .iter()
            .flat_map(|r| r.iter())
            .map(|c| c.text.chars().count())
            .sum()
    }

    pub fn char_count_no_spaces(&self) -> usize {
        self.rows
            .iter()
            .flat_map(|r| r.iter())
            .flat_map(|c| c.text.chars())
            .filter(|ch| !ch.is_whitespace())
            .count()
    }
}

fn default_true() -> bool {
    true
}

fn default_opacity() -> f32 {
    1.0
}

fn default_img_border_color() -> ColorRgb {
    ColorRgb::new(51, 65, 85)
}

/// MS Word Resim Stilleri / Kenarlık Çerçeve türleri.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ImageBorderStyle {
    #[default]
    None,
    Thin,
    Medium,
    Thick,
    ShadowCard,
    Polaroid,
}

impl ImageBorderStyle {
    pub const ALL: &'static [ImageBorderStyle] = &[
        Self::None,
        Self::Thin,
        Self::Medium,
        Self::Thick,
        Self::ShadowCard,
        Self::Polaroid,
    ];

    pub fn label_tr(self) -> &'static str {
        match self {
            Self::None => "Çerçeve Yok",
            Self::Thin => "İnce Çerçeve (1 pt)",
            Self::Medium => "Orta Çerçeve (2.5 pt)",
            Self::Thick => "Kalın Çerçeve (4.5 pt)",
            Self::ShadowCard => "Gölgeli Beyaz Kart",
            Self::Polaroid => "Polaroid Çerçeve",
        }
    }

    pub fn stroke_pt(self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::Thin => 1.2,
            Self::Medium => 2.6,
            Self::Thick => 4.8,
            Self::ShadowCard => 1.2,
            Self::Polaroid => 1.0,
        }
    }
}

/// MS Word görsel konumlandırma ve metin kaydırma modu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ImagePositionMode {
    /// Metin satırı içinde akışta durur (hizalama + köşelerden serbest boyutlandırma).
    #[default]
    Inline,
    /// Metnin önünde serbest konum — A4 sayfasında istenilen X/Y koordinatına sürüklenebilir!
    FreeFloating,
}

impl ImagePositionMode {
    pub fn label_tr(self) -> &'static str {
        match self {
            Self::Inline => "Satır İçi",
            Self::FreeFloating => "Serbest (Metnin Önünde)",
        }
    }
}

/// Belge içi gömülü görsel bloğu (`word/media/*` + `w:drawing` inline veya anchor + MS Word biçimlendirme).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImageBlock {
    pub id: u64,
    pub filename: String,
    pub mime: String,
    #[serde(with = "serde_arc_bytes")]
    pub bytes: Arc<Vec<u8>>,
    pub width_pt: f32,
    pub height_pt: f32,
    pub alignment: Alignment,
    pub caption: String,
    #[serde(default)]
    pub position_mode: ImagePositionMode,
    #[serde(default)]
    pub pos_x_pt: f32,
    #[serde(default)]
    pub pos_y_pt: f32,
    #[serde(default = "default_true")]
    pub lock_aspect: bool,
    #[serde(default)]
    pub border_style: ImageBorderStyle,
    #[serde(default = "default_img_border_color")]
    pub border_color: ColorRgb,
    #[serde(default)]
    pub corner_radius_pt: f32,
    #[serde(default)]
    pub drop_shadow: bool,
    #[serde(default)]
    pub flip_horizontal: bool,
    #[serde(default)]
    pub flip_vertical: bool,
    #[serde(default)]
    pub rotation_deg: u16,
    #[serde(default = "default_opacity")]
    pub opacity: f32,
}

impl ImageBlock {
    pub fn extension(&self) -> &'static str {
        if self.mime.contains("jpeg") || self.mime.contains("jpg") {
            "jpg"
        } else {
            "png"
        }
    }
}

/// MS Word hazır Tablo Tasarımı şablonları.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableStylePreset {
    PlainGrid,
    ClassicBlue,
    CorporateNavy,
    AcademicApa7,
    ZebraStriped,
}

impl TableStylePreset {
    pub const ALL: &'static [TableStylePreset] = &[
        Self::PlainGrid,
        Self::ClassicBlue,
        Self::CorporateNavy,
        Self::AcademicApa7,
        Self::ZebraStriped,
    ];

    pub fn label_tr(self) -> &'static str {
        match self {
            Self::PlainGrid => "Düz Kılavuz",
            Self::ClassicBlue => "Klasik Mavi",
            Self::CorporateNavy => "Kurumsal Lacivert",
            Self::AcademicApa7 => "Akademik (APA 7)",
            Self::ZebraStriped => "Zebra Satırlı",
        }
    }
}

/// MS Word Metin Kutusu / Bilgi Kutusu (Callout / Text Box) türü.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CalloutKind {
    #[default]
    Note,
    Tip,
    Warning,
    Important,
    TextBox,
}

impl CalloutKind {
    pub const ALL: &'static [CalloutKind] = &[
        Self::Note,
        Self::Tip,
        Self::Warning,
        Self::Important,
        Self::TextBox,
    ];

    pub fn label_tr(self) -> &'static str {
        match self {
            Self::Note => "Bilgi Notu",
            Self::Tip => "İpucu Kutusu",
            Self::Warning => "Uyarı Kutusu",
            Self::Important => "Önemli Vurgu",
            Self::TextBox => "Özel Metin Kutusu",
        }
    }

    pub fn accent_color(self) -> ColorRgb {
        match self {
            Self::Note => ColorRgb::WORD_BLUE,
            Self::Tip => ColorRgb::new(16, 124, 65),
            Self::Warning => ColorRgb::new(180, 83, 9),
            Self::Important => ColorRgb::new(107, 33, 168),
            Self::TextBox => ColorRgb::new(71, 85, 105),
        }
    }

    pub fn bg_color(self) -> ColorRgb {
        match self {
            Self::Note => ColorRgb::new(236, 243, 252),
            Self::Tip => ColorRgb::new(236, 250, 242),
            Self::Warning => ColorRgb::new(254, 246, 232),
            Self::Important => ColorRgb::new(245, 238, 254),
            Self::TextBox => ColorRgb::new(248, 250, 252),
        }
    }
}

/// MS Word tarzı kenarlıklı ve dolgulu Metin Kutusu / Bilgi Kutusu bloğu.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CalloutBlock {
    pub id: u64,
    pub kind: CalloutKind,
    pub title: String,
    pub body: String,
    pub alignment: Alignment,
}

impl CalloutBlock {
    pub fn word_count(&self) -> usize {
        self.title.split_whitespace().count() + self.body.split_whitespace().count()
    }
}

fn parse_table_number(s: &str) -> Option<f64> {
    let raw: String = s.trim().replace(['₺', '€', '$', '%', ' ', '\u{00A0}'], "");
    if raw.is_empty() {
        return None;
    }
    let normalized = match (raw.rfind(','), raw.rfind('.')) {
        (Some(ci), Some(di)) => {
            if ci > di {
                // Türkçe biçim: "1.250,50" -> "1250.50"
                raw.replace('.', "").replace(',', ".")
            } else {
                // İngilizce biçim: "1,250.50" -> "1250.50"
                raw.replace(',', "")
            }
        }
        (Some(_), None) => {
            // Tek virgül: "12,50" -> "12.50"; birden çok virgül ("1,000,000") -> binlik ayırıcı
            if raw.matches(',').count() == 1 {
                raw.replace(',', ".")
            } else {
                raw.replace(',', "")
            }
        }
        (None, Some(_)) => {
            if raw.matches('.').count() > 1 {
                raw.replace('.', "")
            } else {
                raw
            }
        }
        (None, None) => raw,
    };
    normalized.parse::<f64>().ok()
}

/// Belge içi grafik türü (`Ekle → Grafik`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ChartKind {
    #[default]
    Bar,
    HorizontalBar,
    Line,
    Pie,
}

impl ChartKind {
    pub const ALL: &'static [ChartKind] = &[Self::Bar, Self::HorizontalBar, Self::Line, Self::Pie];

    pub fn label_tr(self) -> &'static str {
        match self {
            Self::Bar => "Dikey Sütun",
            Self::HorizontalBar => "Yatay Çubuk",
            Self::Line => "Çizgi Grafik",
            Self::Pie => "Pasta Grafik",
        }
    }
}

/// Belge içi etkileşimli grafik bloğu (DOCX'e yüksek DPI PNG, PDF'e vektör, HTML'e SVG olarak işlenir).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChartBlock {
    pub id: u64,
    pub kind: ChartKind,
    pub title: String,
    pub categories: Vec<String>,
    pub values: Vec<f64>,
    pub caption: String,
}

impl ChartBlock {
    pub fn sample(id: u64, kind: ChartKind) -> Self {
        Self {
            id,
            kind,
            title: "Çeyreklik Performans Özeti".to_string(),
            categories: vec!["Q1".into(), "Q2".into(), "Q3".into(), "Q4".into()],
            values: vec![42.0, 68.0, 54.0, 91.0],
            caption: "Şekil 1: Çeyreklik Performans Karşılaştırması".to_string(),
        }
    }
}

/// Belge içi vektörel şekil ve diyagram türü (`Ekle → Şekiller`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ShapeKind {
    #[default]
    ProcessBox,
    DecisionDiamond,
    FlowArrow,
    InfoBanner,
    ProcessSteps3,
}

impl ShapeKind {
    pub const ALL: &'static [ShapeKind] = &[
        Self::ProcessBox,
        Self::DecisionDiamond,
        Self::FlowArrow,
        Self::InfoBanner,
        Self::ProcessSteps3,
    ];

    pub fn label_tr(self) -> &'static str {
        match self {
            Self::ProcessBox => "Süreç Kutusu",
            Self::DecisionDiamond => "Karar Baklavası",
            Self::FlowArrow => "Akış Oku",
            Self::InfoBanner => "Bilgi Şeridi",
            Self::ProcessSteps3 => "3 Adımlı Süreç",
        }
    }

    pub fn default_accent(self) -> ColorRgb {
        match self {
            Self::ProcessBox => ColorRgb::WORD_BLUE,
            Self::DecisionDiamond => ColorRgb::new(180, 83, 9),
            Self::FlowArrow => ColorRgb::new(15, 118, 110),
            Self::InfoBanner => ColorRgb::new(67, 56, 202),
            Self::ProcessSteps3 => ColorRgb::new(16, 124, 65),
        }
    }

    pub fn default_dimensions_pt(self) -> (f32, f32) {
        match self {
            Self::ProcessBox => (360.0, 84.0),
            Self::DecisionDiamond => (340.0, 116.0),
            Self::FlowArrow => (380.0, 84.0),
            Self::InfoBanner => (420.0, 74.0),
            Self::ProcessSteps3 => (430.0, 96.0),
        }
    }

    pub fn default_title_subtitle(self) -> (&'static str, &'static str) {
        match self {
            Self::ProcessBox => ("Süreç Adımı", "Girdi doğrulama ve işleme aşaması"),
            Self::DecisionDiamond => ("Onay Kontrolü?", "Evet: Devam et | Hayır: Revize et"),
            Self::FlowArrow => ("Sonraki Aşama", "Veri akışı bir sonraki birime aktarılır"),
            Self::InfoBanner => ("Önemli Özet", "Temel bulgular ve karar notları burada vurgulanır"),
            Self::ProcessSteps3 => ("İş Akışı", "1. Planlama | 2. Uygulama | 3. Değerlendirme"),
        }
    }
}

/// Belge içi vektörel şekil ve diyagram bloğu (`Ekle → Şekiller`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShapeBlock {
    pub id: u64,
    pub kind: ShapeKind,
    pub title: String,
    pub subtitle: String,
    pub accent: ColorRgb,
    pub width_pt: f32,
    pub height_pt: f32,
}

impl ShapeBlock {
    pub fn sample(id: u64, kind: ShapeKind) -> Self {
        let (title, subtitle) = kind.default_title_subtitle();
        let (width_pt, height_pt) = kind.default_dimensions_pt();
        Self {
            id,
            kind,
            title: title.to_string(),
            subtitle: subtitle.to_string(),
            accent: kind.default_accent(),
            width_pt,
            height_pt,
        }
    }

    /// 3 Adımlı Süreç için alt metni `|` veya `->` ayırıcıyla 3 adım etiketine böler.
    pub fn process_steps(&self) -> [String; 3] {
        let raw_parts: Vec<String> = if self.subtitle.contains('|') {
            self.subtitle.split('|').map(|s| s.trim().to_string()).collect()
        } else if self.subtitle.contains("->") {
            self.subtitle.split("->").map(|s| s.trim().to_string()).collect()
        } else if self.subtitle.contains('→') {
            self.subtitle.split('→').map(|s| s.trim().to_string()).collect()
        } else {
            self.subtitle.split(',').map(|s| s.trim().to_string()).collect()
        };
        let p0 = raw_parts
            .first()
            .filter(|s| !s.is_empty())
            .cloned()
            .unwrap_or_else(|| "1. Aşama".to_string());
        let p1 = raw_parts
            .get(1)
            .filter(|s| !s.is_empty())
            .cloned()
            .unwrap_or_else(|| "2. Aşama".to_string());
        let p2 = raw_parts
            .get(2)
            .filter(|s| !s.is_empty())
            .cloned()
            .unwrap_or_else(|| "3. Aşama".to_string());
        [p0, p1, p2]
    }

    pub fn word_count(&self) -> usize {
        self.title.split_whitespace().count() + self.subtitle.split_whitespace().count()
    }
}

/// Akıllı Belge & Tipografi Temizleyici denetim raporu.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TypographyAuditReport {
    pub multiple_spaces: usize,
    pub trailing_whitespace: usize,
    pub straight_quotes: usize,
    pub dashes_and_ellipsis: usize,
    pub consecutive_empty_paragraphs: usize,
}

impl TypographyAuditReport {
    pub fn total_issues(&self) -> usize {
        self.multiple_spaces
            + self.trailing_whitespace
            + self.straight_quotes
            + self.dashes_and_ellipsis
            + self.consecutive_empty_paragraphs
    }
}

/// Akıllı Belge & Tipografi Temizleyici seçim seçenekleri.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypographyCleanOptions {
    pub fix_multiple_spaces: bool,
    pub fix_trailing_whitespace: bool,
    pub fix_straight_quotes: bool,
    pub fix_dashes_and_ellipsis: bool,
    pub fix_consecutive_empty_paragraphs: bool,
}

impl Default for TypographyCleanOptions {
    fn default() -> Self {
        Self {
            fix_multiple_spaces: true,
            fix_trailing_whitespace: true,
            fix_straight_quotes: true,
            fix_dashes_and_ellipsis: true,
            fix_consecutive_empty_paragraphs: true,
        }
    }
}

/// Belge gövdesindeki üst düzey blok öğeleri.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Block {
    Paragraph(Paragraph),
    PageBreak,
    HorizontalRule,
    Table(TableBlock),
    Image(ImageBlock),
    Callout(CalloutBlock),
    Chart(ChartBlock),
    Equation(EquationBlock),
    Shape(ShapeBlock),
}

impl Block {
    pub fn as_paragraph(&self) -> Option<&Paragraph> {
        match self {
            Block::Paragraph(p) => Some(p),
            _ => None,
        }
    }

    pub fn as_paragraph_mut(&mut self) -> Option<&mut Paragraph> {
        match self {
            Block::Paragraph(p) => Some(p),
            _ => None,
        }
    }

    pub fn as_table(&self) -> Option<&TableBlock> {
        match self {
            Block::Table(t) => Some(t),
            _ => None,
        }
    }

    pub fn as_table_mut(&mut self) -> Option<&mut TableBlock> {
        match self {
            Block::Table(t) => Some(t),
            _ => None,
        }
    }

    pub fn as_image(&self) -> Option<&ImageBlock> {
        match self {
            Block::Image(im) => Some(im),
            _ => None,
        }
    }

    pub fn as_image_mut(&mut self) -> Option<&mut ImageBlock> {
        match self {
            Block::Image(im) => Some(im),
            _ => None,
        }
    }

    pub fn as_callout(&self) -> Option<&CalloutBlock> {
        match self {
            Block::Callout(c) => Some(c),
            _ => None,
        }
    }

    pub fn as_callout_mut(&mut self) -> Option<&mut CalloutBlock> {
        match self {
            Block::Callout(c) => Some(c),
            _ => None,
        }
    }

    pub fn as_chart(&self) -> Option<&ChartBlock> {
        match self {
            Block::Chart(ch) => Some(ch),
            _ => None,
        }
    }

    pub fn as_chart_mut(&mut self) -> Option<&mut ChartBlock> {
        match self {
            Block::Chart(ch) => Some(ch),
            _ => None,
        }
    }

    pub fn as_equation(&self) -> Option<&EquationBlock> {
        match self {
            Block::Equation(eq) => Some(eq),
            _ => None,
        }
    }

    pub fn as_equation_mut(&mut self) -> Option<&mut EquationBlock> {
        match self {
            Block::Equation(eq) => Some(eq),
            _ => None,
        }
    }

    pub fn as_shape(&self) -> Option<&ShapeBlock> {
        match self {
            Block::Shape(sh) => Some(sh),
            _ => None,
        }
    }

    pub fn as_shape_mut(&mut self) -> Option<&mut ShapeBlock> {
        match self {
            Block::Shape(sh) => Some(sh),
            _ => None,
        }
    }

    /// Bloğun benzersiz kimliğini (varsa) döndürür.
    pub fn block_id(&self) -> Option<u64> {
        match self {
            Block::Paragraph(p) => Some(p.id),
            Block::Table(t) => Some(t.id),
            Block::Image(im) => Some(im.id),
            Block::Callout(cb) => Some(cb.id),
            Block::Chart(ch) => Some(ch.id),
            Block::Equation(eq) => Some(eq.id),
            Block::Shape(sh) => Some(sh.id),
            Block::PageBreak | Block::HorizontalRule => None,
        }
    }
}

/// Akıllı çapraz başvuru hedef türü.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CrossRefKind {
    Heading,
    Figure,
    Table,
}

impl CrossRefKind {
    pub fn label_tr(self) -> &'static str {
        match self {
            Self::Heading => "Başlık",
            Self::Figure => "Şekil",
            Self::Table => "Tablo",
        }
    }
}

/// Belge içi canlı numaralandırmalı akıllı çapraz başvuru kaydı.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossRef {
    pub id: u64,
    pub target_block_id: u64,
    pub kind: CrossRefKind,
    pub display_text: String,
}

/// Ateşman (1997) Türkçe okunabilirlik ve detaylı belge istatistik raporu.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReadabilityReport {
    pub words: usize,
    pub sentences: usize,
    pub paragraphs: usize,
    pub syllables: usize,
    pub avg_words_per_sentence: f32,
    pub avg_words_per_paragraph: f32,
    pub avg_syllables_per_word: f32,
    pub atesman_score: f32,
    pub level_label_tr: String,
    pub reading_time_secs: usize,
    pub speaking_time_secs: usize,
    pub top_words: Vec<(String, usize)>,
}

/// Gezinti bölmesi (Navigation Pane) ve İçindekiler için başlık özeti.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeadingOutlineItem {
    pub block_index: usize,
    pub paragraph_id: u64,
    pub level: u8,
    pub text: String,
    pub page_number: usize,
}

/// Canlı belge istatistikleri (Durum çubuğu + Sözcük Sayımı penceresi).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DocumentStats {
    pub blocks: usize,
    pub paragraphs: usize,
    pub non_empty_paragraphs: usize,
    pub words: usize,
    pub chars_with_spaces: usize,
    pub chars_no_spaces: usize,
    pub estimated_pages: usize,
    pub reading_time_secs: usize,
}

/// Arama eşleşmesi konumu (blok indeksi + UTF-8 bayt aralığı).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchMatch {
    pub block_index: usize,
    pub byte_start: usize,
    pub byte_end: usize,
}

#[derive(Clone, Debug, Default)]
pub struct FindReplaceOptions {
    pub match_case: bool,
    pub whole_word: bool,
}

/// AnvilWrite tam belge yapısı.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub title: String,
    pub author: String,
    pub default_font: String,
    pub default_font_size: f32,
    pub page_setup: PageSetup,
    pub blocks: Vec<Block>,
    #[serde(default)]
    pub comments: Vec<DocumentComment>,
    #[serde(default)]
    pub footnotes: Vec<Footnote>,
    #[serde(default)]
    pub endnotes: Vec<Footnote>,
    #[serde(default)]
    pub bookmarks: Vec<Bookmark>,
    #[serde(default)]
    pub track_changes_enabled: bool,
    #[serde(default)]
    pub tracked_changes: Vec<TrackedChange>,
    #[serde(default)]
    pub auto_number_headings: bool,
    #[serde(default)]
    pub citation_style: CitationStyle,
    #[serde(default)]
    pub sources: Vec<CitationSource>,
    /// Belgeye özel düzenlenmiş stil tanımları (MS Word "Stili Değiştir" — `styles.xml` ile uyumlu).
    #[serde(default)]
    pub style_overrides: BTreeMap<ParagraphStyle, StyleDefinition>,
    /// Belge meta verisi: Konu ve Anahtar Kelimeler (`docProps/core.xml`).
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub keywords: String,
    /// Salt Okunur / Belgeyi Koru kipi (MS Word Belgeyi Koru).
    #[serde(default)]
    pub read_only: bool,
    /// Akıllı çapraz başvuru kayıtları (canlı numara güncellemesi destekli).
    #[serde(default)]
    pub cross_refs: Vec<CrossRef>,
    next_id: u64,
}

impl Default for Document {
    fn default() -> Self {
        Self::new_blank("Belge1", "Calibri", 11.0)
    }
}

impl Document {
    /// Boş, temiz bir belge oluşturur (tek boş paragraf).
    pub fn new_blank(
        title: impl Into<String>,
        default_font: impl Into<String>,
        default_font_size: f32,
    ) -> Self {
        let font = default_font.into();
        let sz = default_font_size.clamp(8.0, 72.0);
        let first = Paragraph::with_text(1, "", TextStyle::with_defaults(font.clone(), sz));
        Self {
            title: title.into(),
            author: String::new(),
            default_font: font,
            default_font_size: sz,
            page_setup: PageSetup::default(),
            blocks: vec![Block::Paragraph(first)],
            comments: Vec::new(),
            footnotes: Vec::new(),
            endnotes: Vec::new(),
            bookmarks: Vec::new(),
            track_changes_enabled: false,
            tracked_changes: Vec::new(),
            auto_number_headings: false,
            citation_style: CitationStyle::Apa7,
            sources: Vec::new(),
            style_overrides: BTreeMap::new(),
            subject: String::new(),
            keywords: String::new(),
            read_only: false,
            cross_refs: Vec::new(),
            next_id: 2,
        }
    }

    /// Belge için geçerli stil tanımını döndürür (özelleştirilmişse onu, değilse MS Word varsayılanını).
    pub fn resolve_style_def(&self, style: ParagraphStyle) -> StyleDefinition {
        self.style_overrides
            .get(&style)
            .cloned()
            .unwrap_or_else(|| StyleDefinition::default_for(style))
    }

    /// Belirli bir bloktaki paragrafa belgenin güncel (özelleştirilebilir) stil tanımını uygular.
    pub fn apply_named_style_to_block(&mut self, block_idx: usize, style: ParagraphStyle) {
        let def = self.resolve_style_def(style);
        let df = self.default_font.clone();
        if let Some(p) = self.blocks.get_mut(block_idx).and_then(|b| b.as_paragraph_mut()) {
            p.apply_style_definition(style, &def, &df);
        }
    }

    /// Bir stili MS Word "Stili Değiştir" mantığıyla günceller; istenirse belgedeki tüm ilgili paragrafları anında yeniler!
    pub fn update_style_definition(
        &mut self,
        style: ParagraphStyle,
        def: StyleDefinition,
        update_existing_paragraphs: bool,
    ) -> usize {
        self.style_overrides.insert(style, def.clone());
        if !update_existing_paragraphs {
            return 0;
        }
        let df = self.default_font.clone();
        let mut updated = 0usize;
        for b in &mut self.blocks {
            if let Block::Paragraph(p) = b {
                if p.style == style {
                    p.apply_style_definition(style, &def, &df);
                    updated += 1;
                }
            }
        }
        updated
    }

    /// Özelleştirilmiş stili MS Word fabrika varsayılanına sıfırlar.
    pub fn reset_style_definition(
        &mut self,
        style: ParagraphStyle,
        update_existing_paragraphs: bool,
    ) -> usize {
        self.style_overrides.remove(&style);
        if !update_existing_paragraphs {
            return 0;
        }
        let def = StyleDefinition::default_for(style);
        let df = self.default_font.clone();
        let mut updated = 0usize;
        for b in &mut self.blocks {
            if let Block::Paragraph(p) = b {
                if p.style == style {
                    p.apply_style_definition(style, &def, &df);
                    updated += 1;
                }
            }
        }
        updated
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    /// `next_id` sayacını verilen `id` değerinin üzerine O(1) sürede yükseltir (`u64::MAX` taşmasına karşı güvenli).
    pub fn bump_next_id_past(&mut self, id: u64) {
        const MAX_SAFE_ID: u64 = u64::MAX - 1024;
        let target = id.min(MAX_SAFE_ID).saturating_add(1);
        if self.next_id < target {
            self.next_id = target;
        }
    }

    /// Belgede en az bir paragraf bulunmasını garanti eder.
    pub fn ensure_non_empty(&mut self) {
        if self.blocks.is_empty() {
            let id = self.alloc_id();
            let style = TextStyle::with_defaults(self.default_font.clone(), self.default_font_size);
            self.blocks
                .push(Block::Paragraph(Paragraph::with_text(id, "", style)));
        }
    }

    /// Belge sonuna stilize paragraf ekler ve yeni blok indeksini döndürür.
    pub fn push_paragraph(&mut self, text: impl Into<String>, p_style: ParagraphStyle) -> usize {
        let id = self.alloc_id();
        let mut p = Paragraph::with_text(
            id,
            text,
            TextStyle::with_defaults(self.default_font.clone(), self.default_font_size),
        );
        if p_style != ParagraphStyle::Normal || self.style_overrides.contains_key(&p_style) {
            let def = self.resolve_style_def(p_style);
            p.apply_style_definition(p_style, &def, &self.default_font);
        }
        self.blocks.push(Block::Paragraph(p));
        self.blocks.len() - 1
    }

    /// Belirli bir blok indeksinden hemen sonra yeni paragraf ekler; liste türünü miras alabilir.
    pub fn insert_paragraph_after(&mut self, after_idx: usize, inherit_list: bool) -> usize {
        let id = self.alloc_id();
        let (list_kind, list_level, alignment, base_style) = self
            .blocks
            .get(after_idx)
            .and_then(|b| b.as_paragraph())
            .map(|p| {
                let lk = if inherit_list {
                    p.list_kind
                } else {
                    ListKind::None
                };
                let st = if p.style == ParagraphStyle::Normal {
                    p.primary_style()
                } else {
                    TextStyle::with_defaults(self.default_font.clone(), self.default_font_size)
                };
                (lk, p.list_level, p.alignment, st)
            })
            .unwrap_or_else(|| {
                (
                    ListKind::None,
                    0,
                    Alignment::Left,
                    TextStyle::with_defaults(self.default_font.clone(), self.default_font_size),
                )
            });

        let mut p = Paragraph::with_text(id, "", base_style);
        p.list_kind = list_kind;
        p.list_level = list_level;
        p.alignment = alignment;

        let insert_at = (after_idx + 1).min(self.blocks.len());
        self.blocks.insert(insert_at, Block::Paragraph(p));
        self.shift_indices_on_insert(insert_at, 1);
        insert_at
    }

    /// Blok ekleme/silme işlemlerinde yer işareti (`bookmarks`) ve izlenen değişiklik (`tracked_changes`)
    /// blok indekslerinin kaymasını önler.
    fn shift_indices_on_insert(&mut self, insert_at: usize, count: usize) {
        if count == 0 {
            return;
        }
        for b in &mut self.bookmarks {
            if b.block_index >= insert_at {
                b.block_index += count;
            }
        }
        for tc in &mut self.tracked_changes {
            if tc.block_index >= insert_at {
                tc.block_index += count;
            }
        }
    }

    fn remap_indices_on_splice(&mut self, start: usize, removed_len: usize, inserted_len: usize) {
        let end = start + removed_len;
        let delta = inserted_len as isize - removed_len as isize;
        self.bookmarks.retain(|b| b.block_index < start || b.block_index >= end);
        for b in &mut self.bookmarks {
            if b.block_index >= end {
                b.block_index = (b.block_index as isize + delta).max(0) as usize;
            }
        }
        self.tracked_changes.retain(|tc| tc.block_index < start || tc.block_index >= end);
        for tc in &mut self.tracked_changes {
            if tc.block_index >= end {
                tc.block_index = (tc.block_index as isize + delta).max(0) as usize;
            }
        }
    }

    /// Bir paragraf silinirken veya temizlenirken ona ait dipnot/sonnotları kaldırır ve
    /// kalan tüm paragraflardaki metin içi üst simge `[N]` / `[i]` işaretlerini sırasına göre yeniden numaralar.
    pub fn remove_notes_for_paragraph(&mut self, pid: u64) {
        let old_fn_idx: HashMap<u64, usize> = self
            .footnotes
            .iter()
            .enumerate()
            .map(|(i, f)| (f.id, i + 1))
            .collect();
        let old_en_idx: HashMap<u64, usize> = self
            .endnotes
            .iter()
            .enumerate()
            .map(|(i, e)| (e.id, i + 1))
            .collect();

        let fn_before = self.footnotes.len();
        let en_before = self.endnotes.len();
        self.footnotes.retain(|f| f.paragraph_id != pid);
        self.endnotes.retain(|e| e.paragraph_id != pid);

        if self.footnotes.len() != fn_before {
            let fn_remaps: Vec<(u64, usize, usize)> = self
                .footnotes
                .iter()
                .enumerate()
                .filter_map(|(i, f)| {
                    let old_n = *old_fn_idx.get(&f.id)?;
                    let new_n = i + 1;
                    (old_n != new_n).then_some((f.paragraph_id, old_n, new_n))
                })
                .collect();
            for (owner_pid, old_n, new_n) in fn_remaps {
                let old_m = format!("[{}]", old_n);
                let new_m = format!("[{}]", new_n);
                Self::rewrite_inline_note_marker(&mut self.blocks, owner_pid, &old_m, &new_m);
            }
        }
        if self.endnotes.len() != en_before {
            let en_remaps: Vec<(u64, usize, usize)> = self
                .endnotes
                .iter()
                .enumerate()
                .filter_map(|(i, e)| {
                    let old_n = *old_en_idx.get(&e.id)?;
                    let new_n = i + 1;
                    (old_n != new_n).then_some((e.paragraph_id, old_n, new_n))
                })
                .collect();
            for (owner_pid, old_n, new_n) in en_remaps {
                let old_m = format!("[{}]", format_roman_lower(old_n));
                let new_m = format!("[{}]", format_roman_lower(new_n));
                Self::rewrite_inline_note_marker(&mut self.blocks, owner_pid, &old_m, &new_m);
            }
        }
    }

    fn rewrite_inline_note_marker(
        blocks: &mut [Block],
        owner_pid: u64,
        old_marker: &str,
        new_marker: &str,
    ) {
        let Some(p) = blocks
            .iter_mut()
            .find_map(|b| b.as_paragraph_mut().filter(|p| p.id == owner_pid))
        else {
            return;
        };
        // Önce tam üst simge run eşleşmesi ara
        for run in &mut p.runs {
            if run.style.superscript && run.text == old_marker {
                run.text = new_marker.to_string();
                return;
            }
        }
        // Yoksa herhangi bir run içinde ilk geçtiği yeri değiştir
        for run in &mut p.runs {
            if let Some(pos) = run.text.find(old_marker) {
                run.text.replace_range(pos..pos + old_marker.len(), new_marker);
                return;
            }
        }
    }

    /// `idx` konumundaki bloğu güvenle siler; belge asla boş kalmaz.
    pub fn remove_block(&mut self, idx: usize) -> usize {
        if self.blocks.len() <= 1 {
            if let Some(p) = self.blocks.get_mut(0).and_then(|b| b.as_paragraph_mut()) {
                let pid = p.id;
                p.set_plain_text_preserving_style(String::new());
                self.remove_notes_for_paragraph(pid);
                self.comments.retain(|c| c.paragraph_id != pid);
                self.cross_refs.retain(|cr| cr.target_block_id != pid);
            }
            return 0;
        }
        if idx < self.blocks.len() {
            let removed = self.blocks.remove(idx);
            let removed_block_id = match &removed {
                Block::Paragraph(p) => Some(p.id),
                Block::Table(t) => Some(t.id),
                Block::Image(im) => Some(im.id),
                Block::Callout(cb) => Some(cb.id),
                Block::Chart(ch) => Some(ch.id),
                Block::Equation(eq) => Some(eq.id),
                Block::Shape(sh) => Some(sh.id),
                Block::PageBreak | Block::HorizontalRule => None,
            };
            let removed_pid = removed.as_paragraph().map(|p| p.id);
            if let Some(pid) = removed_pid {
                self.remove_notes_for_paragraph(pid);
                self.comments.retain(|c| c.paragraph_id != pid);
            }
            if let Some(bid) = removed_block_id {
                self.cross_refs.retain(|cr| cr.target_block_id != bid);
            }
            self.bookmarks.retain(|b| b.block_index != idx);
            for b in &mut self.bookmarks {
                if b.block_index > idx {
                    b.block_index -= 1;
                }
            }
            self.tracked_changes.retain(|tc| {
                tc.block_index != idx
                    && removed_pid.map(|pid| tc.paragraph_id != pid).unwrap_or(true)
            });
            for tc in &mut self.tracked_changes {
                if tc.block_index > idx {
                    tc.block_index -= 1;
                }
            }
        }
        self.ensure_non_empty();
        idx.saturating_sub(1).min(self.blocks.len() - 1)
    }

    /// İki ardışık paragrafı birleştirir (`Backspace` paragraf başındayken).
    pub fn merge_paragraph_with_previous(&mut self, idx: usize) -> Option<usize> {
        if idx == 0 || idx >= self.blocks.len() {
            return None;
        }
        if !matches!(self.blocks[idx], Block::Paragraph(_))
            || !matches!(self.blocks[idx - 1], Block::Paragraph(_))
        {
            return None;
        }
        let removed = match self.blocks.remove(idx) {
            Block::Paragraph(p) => p,
            _ => unreachable!(),
        };
        let removed_id = removed.id;
        let mut prev_id_opt = None;
        if let Some(prev) = self.blocks[idx - 1].as_paragraph_mut() {
            prev_id_opt = Some(prev.id);
            for run in removed.runs {
                if !run.text.is_empty() {
                    prev.runs.push(run);
                }
            }
            prev.merge_adjacent_runs();
        }
        // Birleştirilen paragraftaki dipnot, sonnot ve yorumları sahipsiz bırakma — önceki paragrafa taşı!
        if let Some(prev_id) = prev_id_opt {
            for f in &mut self.footnotes {
                if f.paragraph_id == removed_id {
                    f.paragraph_id = prev_id;
                }
            }
            for e in &mut self.endnotes {
                if e.paragraph_id == removed_id {
                    e.paragraph_id = prev_id;
                }
            }
            for c in &mut self.comments {
                if c.paragraph_id == removed_id {
                    c.paragraph_id = prev_id;
                }
            }
            for tc in &mut self.tracked_changes {
                if tc.paragraph_id == removed_id {
                    tc.paragraph_id = prev_id;
                    tc.block_index = idx - 1;
                } else if tc.block_index == idx {
                    tc.block_index = idx - 1;
                } else if tc.block_index > idx {
                    tc.block_index -= 1;
                }
            }
        }
        for b in &mut self.bookmarks {
            if b.block_index == idx {
                b.block_index = idx - 1;
            } else if b.block_index > idx {
                b.block_index -= 1;
            }
        }
        Some(idx - 1)
    }

    /// Belirli indeksin sonrasına sayfa sonu ekler.
    pub fn insert_page_break_after(&mut self, after_idx: usize) -> usize {
        let insert_at = (after_idx + 1).min(self.blocks.len());
        self.blocks.insert(insert_at, Block::PageBreak);
        self.shift_indices_on_insert(insert_at, 1);
        let p_idx = self.insert_paragraph_after(insert_at, false);
        p_idx
    }

    /// Belirli indeksin sonrasına yatay çizgi ekler.
    pub fn insert_horizontal_rule_after(&mut self, after_idx: usize) -> usize {
        let insert_at = (after_idx + 1).min(self.blocks.len());
        self.blocks.insert(insert_at, Block::HorizontalRule);
        self.shift_indices_on_insert(insert_at, 1);
        self.insert_paragraph_after(insert_at, false)
    }

    /// Belirli indeksin sonrasına yeni etkileşimli tablo ekler ve tablo indeksini döndürür.
    pub fn insert_table_after(&mut self, after_idx: usize, rows: usize, cols: usize) -> usize {
        let id = self.alloc_id();
        let insert_at = (after_idx + 1).min(self.blocks.len());
        self.blocks
            .insert(insert_at, Block::Table(TableBlock::new(id, rows, cols)));
        self.shift_indices_on_insert(insert_at, 1);
        // Tablodan sonra yazmaya devam edilebilmesi için takip eden paragraf garantile
        if insert_at + 1 == self.blocks.len() {
            self.insert_paragraph_after(insert_at, false);
        }
        insert_at
    }

    /// Aktif paragrafı karakter imleç konumundan (`char_idx`) ikiye böler (MS Word Enter akıcılığı).
    pub fn split_paragraph_at(&mut self, block_idx: usize, char_idx: usize) -> usize {
        if block_idx >= self.blocks.len() {
            return self.insert_paragraph_after(block_idx, false);
        }
        let new_id = self.alloc_id();
        let df = self.default_font.clone();
        let ds = self.default_font_size;
        let Some(next_p) = self.blocks[block_idx]
            .as_paragraph_mut()
            .map(|p| p.split_at_char(char_idx, new_id, &df, ds))
        else {
            return self.insert_paragraph_after(block_idx, false);
        };
        let insert_at = block_idx + 1;
        self.blocks.insert(insert_at, Block::Paragraph(next_p));
        self.shift_indices_on_insert(insert_at, 1);
        insert_at
    }

    /// Belirli indeksin sonrasına MS Word Metin Kutusu / Bilgi Kutusu (Callout) ekler.
    pub fn insert_callout_after(
        &mut self,
        after_idx: usize,
        kind: CalloutKind,
        title: impl Into<String>,
        body: impl Into<String>,
    ) -> usize {
        let id = self.alloc_id();
        let insert_at = (after_idx + 1).min(self.blocks.len());
        self.blocks.insert(
            insert_at,
            Block::Callout(CalloutBlock {
                id,
                kind,
                title: title.into(),
                body: body.into(),
                alignment: Alignment::Left,
            }),
        );
        self.shift_indices_on_insert(insert_at, 1);
        if insert_at + 1 == self.blocks.len() {
            self.insert_paragraph_after(insert_at, false);
        }
        insert_at
    }

    /// Belirli indeksin sonrasına etkileşimli Grafik bloğu ekler (`Ekle → Grafik`).
    pub fn insert_chart_after(&mut self, after_idx: usize, kind: ChartKind) -> usize {
        let id = self.alloc_id();
        let insert_at = (after_idx + 1).min(self.blocks.len());
        self.blocks.insert(insert_at, Block::Chart(ChartBlock::sample(id, kind)));
        self.shift_indices_on_insert(insert_at, 1);
        if insert_at + 1 == self.blocks.len() {
            self.insert_paragraph_after(insert_at, false);
        }
        insert_at
    }

    /// Belirli indeksin sonrasına vektörel Şekil / Diyagram bloğu ekler (`Ekle → Şekiller`).
    pub fn insert_shape_after(&mut self, after_idx: usize, kind: ShapeKind) -> usize {
        let id = self.alloc_id();
        let insert_at = (after_idx + 1).min(self.blocks.len());
        self.blocks
            .insert(insert_at, Block::Shape(ShapeBlock::sample(id, kind)));
        self.shift_indices_on_insert(insert_at, 1);
        if insert_at + 1 == self.blocks.len() {
            self.insert_paragraph_after(insert_at, false);
        }
        insert_at
    }

    /// Belirli indeksin sonrasına akademik Matematik Denklemi ekler (`Ekle → Denklem`).
    pub fn insert_equation_after(
        &mut self,
        after_idx: usize,
        latex: impl Into<String>,
        label: impl Into<String>,
    ) -> usize {
        let id = self.alloc_id();
        let insert_at = (after_idx + 1).min(self.blocks.len());
        self.blocks.insert(
            insert_at,
            Block::Equation(EquationBlock {
                id,
                latex: latex.into(),
                label: label.into(),
                display_centered: true,
            }),
        );
        self.shift_indices_on_insert(insert_at, 1);
        if insert_at + 1 == self.blocks.len() {
            self.insert_paragraph_after(insert_at, false);
        }
        insert_at
    }

    /// Belgedeki `block_idx` denkleminin 1-tabanlı otomatik sıra numarasını (`(1)`, `(2)`) döndürür.
    pub fn equation_number(&self, block_idx: usize) -> usize {
        let mut n = 0usize;
        for (i, b) in self.blocks.iter().enumerate() {
            if matches!(b, Block::Equation(_)) {
                n += 1;
                if i == block_idx {
                    return n;
                }
            }
        }
        n.max(1)
    }

    /// Belgedeki tüm başlıklı tablolardan gerçek sayfa numaralı **TABLOLAR LİSTESİ** üretir.
    pub fn insert_or_update_list_of_tables(&mut self) -> usize {
        self.remove_generated_list_section("TABLOLAR LİSTESİ");
        let (page_map, _) = self.compute_block_page_map();
        let mut entries: Vec<(String, usize)> = Vec::new();
        for (idx, b) in self.blocks.iter().enumerate() {
            if let Block::Table(t) = b {
                let lbl = if t.caption.trim().is_empty() {
                    format!("Tablo {} ({}×{})", entries.len() + 1, t.rows.len(), t.col_count())
                } else {
                    t.caption.trim().to_string()
                };
                entries.push((lbl, page_map.get(idx).copied().unwrap_or(1)));
            }
        }
        self.insert_generated_list_section("TABLOLAR LİSTESİ", &entries)
    }

    /// Belgedeki tüm görsellerden gerçek sayfa numaralı **ŞEKİLLER LİSTESİ** üretir.
    pub fn insert_or_update_list_of_figures(&mut self) -> usize {
        self.remove_generated_list_section("ŞEKİLLER LİSTESİ");
        let (page_map, _) = self.compute_block_page_map();
        let mut entries: Vec<(String, usize)> = Vec::new();
        for (idx, b) in self.blocks.iter().enumerate() {
            match b {
                Block::Image(im) => {
                    let lbl = if im.caption.trim().is_empty() {
                        format!("Şekil {}: {}", entries.len() + 1, im.filename)
                    } else {
                        im.caption.trim().to_string()
                    };
                    entries.push((lbl, page_map.get(idx).copied().unwrap_or(1)));
                }
                Block::Chart(ch) => {
                    let lbl = if ch.caption.trim().is_empty() {
                        format!("Şekil {}: {}", entries.len() + 1, ch.title)
                    } else {
                        ch.caption.trim().to_string()
                    };
                    entries.push((lbl, page_map.get(idx).copied().unwrap_or(1)));
                }
                _ => {}
            }
        }
        self.insert_generated_list_section("ŞEKİLLER LİSTESİ", &entries)
    }

    /// Belgedeki tüm `Image`, `Chart`, `Table` blokları ile `Şekil ` / `Tablo ` / `Figure ` / `Table `
    /// altyazı paragraflarından tıklanabilir **ŞEKİLLER VE TABLOLAR DİZİNİ** oluşturur.
    pub fn generate_table_of_figures(&mut self, insert_at: usize) -> usize {
        // Varsa eski "ŞEKİLLER VE TABLOLAR DİZİNİ" bölümünü kaldır
        let mut adjusted_pos = insert_at;
        if let Some(start) = self.blocks.iter().position(|b| {
            b.as_paragraph()
                .map(|p| normalize_tr_heading(&p.plain_text()) == "şekiller ve tablolar dizini")
                .unwrap_or(false)
        }) {
            let mut end = start + 1;
            while end < self.blocks.len() {
                if let Some(p) = self.blocks[end].as_paragraph() {
                    if p.parse_toc_entry().is_some()
                        || p.shading == Some(ColorRgb::new(244, 247, 252))
                        || p.plain_text()
                            .trim()
                            .starts_with("(Belgede henüz şekil, grafik veya tablo")
                    {
                        end += 1;
                        continue;
                    }
                }
                break;
            }
            let removed = end - start;
            self.blocks.drain(start..end);
            self.remap_indices_on_splice(start, removed, 0);
            if adjusted_pos > start {
                adjusted_pos = adjusted_pos.saturating_sub(removed).max(start);
            }
        }

        let pos = adjusted_pos.min(self.blocks.len());
        let initial_entries = self.collect_figures_and_tables_entries();
        let placeholder_count = initial_entries.len().max(1) + 1;

        for i in 0..placeholder_count {
            let id = self.alloc_id();
            let mut p = Paragraph::with_text(
                id,
                if i == 0 {
                    "ŞEKİLLER VE TABLOLAR DİZİNİ"
                } else {
                    ""
                },
                TextStyle::with_defaults(self.default_font.clone(), 10.5),
            );
            if i == 0 {
                p.apply_paragraph_style(ParagraphStyle::Heading2, &self.default_font);
                p.border_bottom = true;
                p.space_after_pt = 8.0;
            } else {
                p.space_before_pt = 1.5;
                p.space_after_pt = 2.0;
                p.line_spacing = 1.25;
            }
            self.blocks.insert(pos + i, Block::Paragraph(p));
        }
        self.shift_indices_on_insert(pos, placeholder_count);

        let final_entries = self.collect_figures_and_tables_entries();
        if final_entries.is_empty() {
            if let Some(p) = self.blocks.get_mut(pos + 1).and_then(|b| b.as_paragraph_mut()) {
                p.set_plain_text_preserving_style(
                    "(Belgede henüz şekil, grafik veya tablo bulunmuyor.)".to_string(),
                );
            }
            return 0;
        }

        for (i, (label, _block_idx, page_num)) in final_entries.iter().enumerate() {
            if let Some(p) = self
                .blocks
                .get_mut(pos + 1 + i)
                .and_then(|b| b.as_paragraph_mut())
            {
                p.set_plain_text_preserving_style(format!("{}\t{}", label, page_num));
                p.apply_style_all(|st| {
                    st.font_size = 10.5;
                });
            }
        }
        final_entries.len()
    }

    /// Belgedeki şekil, grafik, tablo ve altyazı paragraflarını `(etiket, block_index, sayfa_no)` olarak toplar.
    pub fn collect_figures_and_tables_entries(&self) -> Vec<(String, usize, usize)> {
        let (page_map, _) = self.compute_block_page_map();
        let mut entries: Vec<(String, usize, usize)> = Vec::new();
        let mut fig_num = 0usize;
        let mut tbl_num = 0usize;

        for (idx, b) in self.blocks.iter().enumerate() {
            let pg = page_map.get(idx).copied().unwrap_or(1);
            match b {
                Block::Image(im) => {
                    fig_num += 1;
                    let lbl = if im.caption.trim().is_empty() {
                        format!("Şekil {}: {}", fig_num, im.filename)
                    } else {
                        im.caption.trim().to_string()
                    };
                    entries.push((lbl, idx, pg));
                }
                Block::Chart(ch) => {
                    fig_num += 1;
                    let lbl = if ch.caption.trim().is_empty() {
                        format!("Şekil {}: {}", fig_num, ch.title)
                    } else {
                        ch.caption.trim().to_string()
                    };
                    entries.push((lbl, idx, pg));
                }
                Block::Table(t) => {
                    tbl_num += 1;
                    let lbl = if t.caption.trim().is_empty() {
                        format!("Tablo {} ({}×{})", tbl_num, t.rows.len(), t.col_count())
                    } else {
                        t.caption.trim().to_string()
                    };
                    entries.push((lbl, idx, pg));
                }
                Block::Paragraph(p) => {
                    if p.parse_toc_entry().is_some() {
                        continue;
                    }
                    let txt = p.plain_text();
                    let trimmed = txt.trim();
                    if is_caption_paragraph_text(trimmed) {
                        entries.push((trimmed.to_string(), idx, pg));
                    }
                }
                _ => {}
            }
        }
        entries
    }

    /// Tıklanan `ŞEKİLLER VE TABLOLAR DİZİNİ` satırına karşılık gelen hedef `(block_index, page_number)` konumunu bulur.
    pub fn find_figure_or_table_target(&self, entry_title: &str) -> Option<(usize, usize)> {
        let needle = normalize_tr_heading(entry_title);
        if needle.is_empty() {
            return None;
        }
        let entries = self.collect_figures_and_tables_entries();
        entries
            .iter()
            .find(|(lbl, _, _)| normalize_tr_heading(lbl) == needle)
            .or_else(|| {
                entries
                    .iter()
                    .find(|(lbl, _, _)| normalize_tr_heading(lbl).contains(&needle))
            })
            .map(|&(_, b_idx, pg)| (b_idx, pg))
    }

    /// Tasarım sekmesindeki 4 canlı Belge Stil Setinden birini tüm belgeye tek tıkla uygular.
    pub fn apply_style_set(&mut self, set: DocumentStyleSet) -> usize {
        let h_font = set.heading_font().to_string();
        let b_font = set.body_font().to_string();
        let b_size = set.body_size();
        let accent = set.accent_color();
        let ls = set.line_spacing();
        let after = set.space_after_pt();
        let h1_border = set == DocumentStyleSet::MinimalistTechnical;

        self.default_font = b_font.clone();
        self.default_font_size = b_size;

        let mut defs: Vec<(ParagraphStyle, StyleDefinition)> = Vec::new();
        let mut normal_def = StyleDefinition::default_for(ParagraphStyle::Normal);
        normal_def.font_family = b_font.clone();
        normal_def.font_size = b_size;
        normal_def.line_spacing = ls;
        normal_def.space_after_pt = after;
        defs.push((ParagraphStyle::Normal, normal_def));

        let mut title_def = StyleDefinition::default_for(ParagraphStyle::Title);
        title_def.font_family = h_font.clone();
        title_def.font_size = match set {
            DocumentStyleSet::AcademicClassic => 22.0,
            DocumentStyleSet::ModernCorporate => 26.0,
            DocumentStyleSet::MinimalistTechnical => 24.0,
            DocumentStyleSet::MagazineEditorial => 28.0,
        };
        title_def.color = Some(accent);
        title_def.bold = true;
        title_def.space_after_pt = 6.0;
        defs.push((ParagraphStyle::Title, title_def));

        let mut sub_def = StyleDefinition::default_for(ParagraphStyle::Subtitle);
        sub_def.font_family = h_font.clone();
        sub_def.font_size = (b_size + 3.0).min(16.0);
        sub_def.italic = true;
        sub_def.color = Some(ColorRgb::MUTED_GRAY);
        defs.push((ParagraphStyle::Subtitle, sub_def));

        let h_sizes: [(ParagraphStyle, f32, f32); 6] = match set {
            DocumentStyleSet::AcademicClassic => [
                (ParagraphStyle::Heading1, 16.0, 14.0),
                (ParagraphStyle::Heading2, 14.0, 10.0),
                (ParagraphStyle::Heading3, 12.5, 8.0),
                (ParagraphStyle::Heading4, 12.0, 6.0),
                (ParagraphStyle::Heading5, 11.5, 4.0),
                (ParagraphStyle::Heading6, 11.0, 4.0),
            ],
            DocumentStyleSet::ModernCorporate => [
                (ParagraphStyle::Heading1, 18.0, 14.0),
                (ParagraphStyle::Heading2, 15.0, 10.0),
                (ParagraphStyle::Heading3, 13.0, 8.0),
                (ParagraphStyle::Heading4, 11.5, 6.0),
                (ParagraphStyle::Heading5, 11.0, 4.0),
                (ParagraphStyle::Heading6, 10.5, 4.0),
            ],
            DocumentStyleSet::MinimalistTechnical => [
                (ParagraphStyle::Heading1, 17.0, 12.0),
                (ParagraphStyle::Heading2, 14.0, 10.0),
                (ParagraphStyle::Heading3, 12.0, 7.0),
                (ParagraphStyle::Heading4, 11.0, 5.0),
                (ParagraphStyle::Heading5, 10.5, 4.0),
                (ParagraphStyle::Heading6, 10.0, 4.0),
            ],
            DocumentStyleSet::MagazineEditorial => [
                (ParagraphStyle::Heading1, 20.0, 16.0),
                (ParagraphStyle::Heading2, 15.5, 12.0),
                (ParagraphStyle::Heading3, 13.0, 8.0),
                (ParagraphStyle::Heading4, 12.0, 6.0),
                (ParagraphStyle::Heading5, 11.5, 4.0),
                (ParagraphStyle::Heading6, 11.0, 4.0),
            ],
        };
        for (hs, sz, before) in h_sizes {
            let mut hd = StyleDefinition::default_for(hs);
            hd.font_family = h_font.clone();
            hd.font_size = sz;
            hd.bold = true;
            hd.color = Some(accent);
            hd.line_spacing = (ls * 0.92).max(1.08);
            hd.space_before_pt = before;
            hd.space_after_pt = 4.0;
            hd.border_bottom = h1_border && hs == ParagraphStyle::Heading1;
            defs.push((hs, hd));
        }

        let mut quote_def = StyleDefinition::default_for(ParagraphStyle::Quote);
        quote_def.font_family = b_font.clone();
        quote_def.font_size = b_size;
        quote_def.italic = true;
        quote_def.line_spacing = ls;
        defs.push((ParagraphStyle::Quote, quote_def));

        let mut cap_def = StyleDefinition::default_for(ParagraphStyle::Caption);
        cap_def.font_family = b_font.clone();
        cap_def.font_size = (b_size - 1.5).max(9.0);
        cap_def.color = Some(accent);
        defs.push((ParagraphStyle::Caption, cap_def));

        for (ps, def) in &defs {
            self.style_overrides.insert(*ps, def.clone());
        }

        let mut updated = 0usize;
        for b in &mut self.blocks {
            if let Block::Paragraph(p) = b {
                if p.style == ParagraphStyle::Code {
                    continue;
                }
                let def = self
                    .style_overrides
                    .get(&p.style)
                    .cloned()
                    .unwrap_or_else(|| StyleDefinition::default_for(p.style));
                let align_keep = p.alignment;
                p.apply_style_definition(p.style, &def, &b_font);
                p.alignment = align_keep;
                updated += 1;
            }
        }
        updated
    }

    /// Paragrafı (veya ardışık ayırıcılı paragraf grubunu) otomatik ayırıcı algılamayla (`\t`, `;`, `|`, `,`) tabloya dönüştürür.
    pub fn convert_paragraph_to_table(&mut self, block_idx: usize, delimiter: Option<char>) -> bool {
        let Some(first_text) = self
            .blocks
            .get(block_idx)
            .and_then(|b| b.as_paragraph())
            .map(|p| p.plain_text())
        else {
            return false;
        };
        if first_text.trim().is_empty() {
            return false;
        }

        let norm_first = first_text.replace("\r\n", "\n");
        let (raw_lines, range_end): (Vec<String>, usize) = if norm_first.contains('\n') {
            let lines: Vec<String> = norm_first
                .split('\n')
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect();
            (lines, block_idx + 1)
        } else {
            let det = delimiter.or_else(|| detect_delimiter_for_lines(&[norm_first.as_str()]));
            let Some(d) = det else {
                return false;
            };
            let mut lines = vec![norm_first.trim().to_string()];
            let mut end = block_idx + 1;
            while end < self.blocks.len() {
                if let Some(p) = self.blocks[end].as_paragraph() {
                    let t = p.plain_text();
                    let tr = t.trim();
                    if !tr.is_empty() && !tr.contains('\n') && split_delimited_row(tr, d).len() >= 2 {
                        lines.push(tr.to_string());
                        end += 1;
                        continue;
                    }
                }
                break;
            }
            (lines, end)
        };

        if raw_lines.is_empty() {
            return false;
        }
        let line_refs: Vec<&str> = raw_lines.iter().map(String::as_str).collect();
        let Some(delim) = delimiter.or_else(|| detect_delimiter_for_lines(&line_refs)) else {
            return false;
        };

        let mut parsed_rows: Vec<Vec<String>> = Vec::with_capacity(raw_lines.len());
        let mut max_cols = 0usize;
        for line in &raw_lines {
            let cells = split_delimited_row(line, delim);
            max_cols = max_cols.max(cells.len());
            parsed_rows.push(cells);
        }
        if max_cols < 2 {
            return false;
        }
        let col_count = max_cols.clamp(2, 20);
        let row_count = parsed_rows.len().clamp(1, 200);
        let tbl_id = self.alloc_id();
        let mut rows: Vec<Vec<TableCell>> = Vec::with_capacity(row_count);
        for (r_idx, raw_row) in parsed_rows.into_iter().take(row_count).enumerate() {
            let mut row = Vec::with_capacity(col_count);
            for c_idx in 0..col_count {
                let mut cell = TableCell::default();
                cell.text = raw_row.get(c_idx).cloned().unwrap_or_default();
                if r_idx == 0 {
                    cell.bold = true;
                    cell.shading = Some(ColorRgb::new(235, 241, 250));
                }
                row.push(cell);
            }
            rows.push(row);
        }

        let tbl = TableBlock {
            id: tbl_id,
            rows,
            header_row: true,
            show_borders: true,
            caption: String::new(),
            linked_grid_source: None,
            col_widths_pct: Vec::new(),
        };
        let removed_len = range_end.saturating_sub(block_idx);
        self.blocks.splice(block_idx..range_end, std::iter::once(Block::Table(tbl)));
        self.remap_indices_on_splice(block_idx, removed_len, 1);
        true
    }

    /// Tablo bloğunu belirtilen ayırıcıyla (`\t`, `"; "` vb.) temiz paragraflara dönüştürür.
    pub fn convert_table_to_text(&mut self, block_idx: usize, delimiter: &str) -> bool {
        let Some(tbl) = self.blocks.get(block_idx).and_then(|b| b.as_table()).cloned() else {
            return false;
        };
        if tbl.rows.is_empty() {
            return false;
        }
        let sep = if delimiter.is_empty() { "\t" } else { delimiter };
        let mut new_blocks: Vec<Block> = Vec::with_capacity(tbl.rows.len());
        for (r_idx, row) in tbl.rows.iter().enumerate() {
            let line = row
                .iter()
                .filter(|c| !c.merged_hidden)
                .map(|c| c.text.trim())
                .collect::<Vec<_>>()
                .join(sep);
            let pid = self.alloc_id();
            let mut st = TextStyle::with_defaults(self.default_font.clone(), self.default_font_size);
            if r_idx == 0 && tbl.header_row {
                st.bold = true;
            }
            new_blocks.push(Block::Paragraph(Paragraph::with_text(pid, line, st)));
        }
        let inserted_len = new_blocks.len();
        self.blocks.splice(block_idx..=block_idx, new_blocks);
        self.remap_indices_on_splice(block_idx, 1, inserted_len);
        true
    }

    /// Belirtilen tablo bloğunu seçilen sütuna göre sıralar (sayısal veya Türkçe alfabe; başlık satırı korunabilir).
    pub fn sort_table_by_column(
        &mut self,
        block_idx: usize,
        col: usize,
        ascending: bool,
        has_header: bool,
    ) -> bool {
        let Some(tbl) = self.blocks.get_mut(block_idx).and_then(|b| b.as_table_mut()) else {
            return false;
        };
        if col >= tbl.col_count() || tbl.rows.is_empty() {
            return false;
        }
        tbl.sort_by_column_opts(col, ascending, has_header);
        true
    }

    /// Çapraz başvuru (Cross-Reference) eklenebilecek tüm başlık, tablo ve şekilleri sayfa numaralarıyla döndürür.
    pub fn cross_reference_targets(&self) -> Vec<(String, usize)> {
        let (page_map, _) = self.compute_block_page_map();
        let mut out = Vec::new();
        for h in self.heading_outline() {
            out.push((format!("Bölüm: {}", h.text), h.page_number));
        }
        let mut t_num = 0usize;
        let mut f_num = 0usize;
        for (idx, b) in self.blocks.iter().enumerate() {
            let pg = page_map.get(idx).copied().unwrap_or(1);
            match b {
                Block::Table(t) => {
                    t_num += 1;
                    let name = if t.caption.trim().is_empty() {
                        format!("Tablo {}", t_num)
                    } else {
                        t.caption.trim().to_string()
                    };
                    out.push((name, pg));
                }
                Block::Image(im) => {
                    f_num += 1;
                    let name = if im.caption.trim().is_empty() {
                        format!("Şekil {}", f_num)
                    } else {
                        im.caption.trim().to_string()
                    };
                    out.push((name, pg));
                }
                Block::Chart(ch) => {
                    f_num += 1;
                    let name = if ch.caption.trim().is_empty() {
                        format!("Şekil {}: {}", f_num, ch.title)
                    } else {
                        ch.caption.trim().to_string()
                    };
                    out.push((name, pg));
                }
                Block::Equation(eq) => {
                    let num = self.equation_number(idx);
                    let name = if eq.label.trim().is_empty() {
                        format!("Denklem ({})", num)
                    } else {
                        format!("Denklem ({}): {}", num, eq.label.trim())
                    };
                    out.push((name, pg));
                }
                _ => {}
            }
        }
        out
    }

    /// Akıllı çapraz başvuru seçicisi için tüm Başlık, Şekil ve Tablo hedeflerini döndürür:
    /// `(target_block_id, kind, preview_display, title_summary, page_number)`.
    pub fn smart_cross_ref_candidates(&self) -> Vec<(u64, CrossRefKind, String, String, usize)> {
        let (page_map, _) = self.compute_block_page_map();
        let mut out = Vec::new();
        let mut h_num = 0usize;
        let mut f_num = 0usize;
        let mut t_num = 0usize;
        for (idx, b) in self.blocks.iter().enumerate() {
            let pg = page_map.get(idx).copied().unwrap_or(1);
            match b {
                Block::Paragraph(p) if p.style.heading_level().is_some() => {
                    let raw = p.plain_text();
                    let trimmed = raw.trim();
                    if trimmed.is_empty() || is_unnumbered_academic_heading(trimmed) {
                        continue;
                    }
                    h_num += 1;
                    let disp = format!("Bkz. Bölüm {}", h_num);
                    out.push((p.id, CrossRefKind::Heading, disp, trimmed.to_string(), pg));
                }
                Block::Image(im) => {
                    f_num += 1;
                    let disp = format!("Bkz. Şekil {}", f_num);
                    let summary = if im.caption.trim().is_empty() {
                        im.filename.clone()
                    } else {
                        im.caption.trim().to_string()
                    };
                    out.push((im.id, CrossRefKind::Figure, disp, summary, pg));
                }
                Block::Chart(ch) => {
                    f_num += 1;
                    let disp = format!("Bkz. Şekil {}", f_num);
                    let summary = if ch.caption.trim().is_empty() {
                        ch.title.clone()
                    } else {
                        ch.caption.trim().to_string()
                    };
                    out.push((ch.id, CrossRefKind::Figure, disp, summary, pg));
                }
                Block::Table(t) => {
                    t_num += 1;
                    let disp = format!("Bkz. Tablo {}", t_num);
                    let summary = if t.caption.trim().is_empty() {
                        format!("Tablo {} ({}×{})", t_num, t.rows.len(), t.col_count())
                    } else {
                        t.caption.trim().to_string()
                    };
                    out.push((t.id, CrossRefKind::Table, disp, summary, pg));
                }
                _ => {}
            }
        }
        out
    }

    /// Belirtilen hedef blok ve tür için canlı çapraz başvuru metnini (`Bkz. Bölüm N` / `Bkz. Şekil N` / `Bkz. Tablo N`) hesaplar.
    pub fn compute_cross_ref_display(&self, target_block_id: u64, kind: CrossRefKind) -> Option<String> {
        let mut h_num = 0usize;
        let mut f_num = 0usize;
        let mut t_num = 0usize;
        for b in &self.blocks {
            match b {
                Block::Paragraph(p) if p.style.heading_level().is_some() => {
                    let raw = p.plain_text();
                    let trimmed = raw.trim();
                    if !trimmed.is_empty() && !is_unnumbered_academic_heading(trimmed) {
                        h_num += 1;
                        if kind == CrossRefKind::Heading && p.id == target_block_id {
                            return Some(format!("Bkz. Bölüm {}", h_num));
                        }
                    } else if kind == CrossRefKind::Heading && p.id == target_block_id {
                        h_num += 1;
                        return Some(format!("Bkz. Bölüm {}", h_num));
                    }
                }
                Block::Image(im) => {
                    f_num += 1;
                    if kind == CrossRefKind::Figure && im.id == target_block_id {
                        return Some(format!("Bkz. Şekil {}", f_num));
                    }
                }
                Block::Chart(ch) => {
                    f_num += 1;
                    if kind == CrossRefKind::Figure && ch.id == target_block_id {
                        return Some(format!("Bkz. Şekil {}", f_num));
                    }
                }
                Block::Table(t) => {
                    t_num += 1;
                    if kind == CrossRefKind::Table && t.id == target_block_id {
                        return Some(format!("Bkz. Tablo {}", t_num));
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// `at_block` paragrafına akıllı çapraz başvuru ekler ve kaydeder (`Bkz. Şekil 2` / `Bkz. Tablo 1` / `Bkz. Bölüm 3`).
    pub fn insert_cross_reference(
        &mut self,
        at_block: usize,
        target_block_id: u64,
        kind: CrossRefKind,
    ) -> Option<String> {
        let display_text = self.compute_cross_ref_display(target_block_id, kind)?;
        let p = self.blocks.get_mut(at_block).and_then(|b| b.as_paragraph_mut())?;
        let mut cur = p.plain_text();
        if !cur.is_empty() && !cur.ends_with(' ') && !cur.ends_with('(') {
            cur.push(' ');
        }
        cur.push_str(&display_text);
        p.set_plain_text_preserving_style(cur);
        let id = self.alloc_id();
        self.cross_refs.push(CrossRef {
            id,
            target_block_id,
            kind,
            display_text: display_text.clone(),
        });
        Some(display_text)
    }

    /// Belgedeki tüm kayıtlı çapraz başvuruların numaralarını canlı olarak yeniden hesaplar
    /// ve numarası kayan başvuruların paragraf metinlerini otomatik günceller.
    pub fn refresh_cross_references(&mut self) -> usize {
        if self.cross_refs.is_empty() {
            return 0;
        }
        let updates: Vec<(usize, String, String)> = self
            .cross_refs
            .iter()
            .enumerate()
            .filter_map(|(i, cr)| {
                let next = self.compute_cross_ref_display(cr.target_block_id, cr.kind)?;
                if next != cr.display_text {
                    Some((i, cr.display_text.clone(), next))
                } else {
                    None
                }
            })
            .collect();

        if updates.is_empty() {
            return 0;
        }
        // Uzun metinleri önce değiştir ("Bkz. Şekil 10" önce, "Bkz. Şekil 1" sonra) + rakam sınırı denetle!
        let mut updates = updates;
        updates.sort_by(|a, b| b.1.len().cmp(&a.1.len()));

        let replace_boundary = |haystack: &str, needle: &str, replacement: &str| -> (String, bool) {
            if needle.is_empty() || !haystack.contains(needle) {
                return (haystack.to_string(), false);
            }
            let ends_digit = needle
                .chars()
                .next_back()
                .map(|c| c.is_ascii_digit())
                .unwrap_or(false);
            let mut out = String::with_capacity(haystack.len());
            let mut cursor = 0usize;
            let mut changed = false;
            while let Some(rel) = haystack[cursor..].find(needle) {
                let abs = cursor + rel;
                let after_idx = abs + needle.len();
                let next_is_digit = ends_digit
                    && haystack[after_idx..]
                        .chars()
                        .next()
                        .map(|c| c.is_ascii_digit())
                        .unwrap_or(false);
                if next_is_digit {
                    out.push_str(&haystack[cursor..after_idx]);
                } else {
                    out.push_str(&haystack[cursor..abs]);
                    out.push_str(replacement);
                    changed = true;
                }
                cursor = after_idx;
            }
            out.push_str(&haystack[cursor..]);
            (out, changed)
        };

        // Çakışmaları önlemek için iki aşamalı yer tutucu değişimi (ör. Şekil 1 -> Şekil 2, Şekil 2 -> Şekil 3)
        let mut updated_refs = 0usize;
        for (i, _, next) in &updates {
            if let Some(cr) = self.cross_refs.get_mut(*i) {
                cr.display_text = next.clone();
                updated_refs += 1;
            }
        }
        for block in &mut self.blocks {
            if let Some(p) = block.as_paragraph_mut() {
                let orig = p.plain_text();
                let mut text = orig.clone();
                let mut touched = false;
                for (u_idx, (_, old_txt, _)) in updates.iter().enumerate() {
                    if !old_txt.is_empty() && text.contains(old_txt.as_str()) {
                        let token = format!("\u{E000}XREF_{}\u{E001}", u_idx);
                        let (next_t, ch) = replace_boundary(&text, old_txt.as_str(), &token);
                        text = next_t;
                        touched |= ch;
                    }
                }
                if touched {
                    for (u_idx, (_, _, new_txt)) in updates.iter().enumerate() {
                        let token = format!("\u{E000}XREF_{}\u{E001}", u_idx);
                        text = text.replace(&token, new_txt.as_str());
                    }
                    if text != orig {
                        p.sync_plain_text_smart(text);
                    }
                }
            }
        }
        updated_refs
    }

    /// Belgedeki İçindekiler, Şekiller/Tablolar Dizinleri, Kaynakça ve Çapraz Başvuruların
    /// güncel belgeden sapıp sapmadığını denetler (Akıllı F9 Alan Güncelleme Şeridi için).
    pub fn detect_stale_fields(&self) -> StaleFieldsReport {
        let mut rep = StaleFieldsReport::default();

        // 1. İçindekiler Tablosu (TOC) mevcutsa başlıklarla ve sayfa numaralarıyla karşılaştır
        if let Some(toc_start) = self.blocks.iter().position(|b| {
            b.as_paragraph()
                .map(|p| {
                    let norm = p.plain_text().trim().to_lowercase().replace("i\u{307}", "i");
                    norm == "içindekiler" || norm == "table of contents"
                })
                .unwrap_or(false)
        }) {
            let mut existing: Vec<(String, String)> = Vec::new();
            let mut i = toc_start + 1;
            while i < self.blocks.len() {
                if let Some(p) = self.blocks[i].as_paragraph() {
                    if let Some((t, pg)) = p.parse_toc_entry() {
                        existing.push((t, pg));
                        i += 1;
                        continue;
                    } else if p.shading == Some(ColorRgb::new(244, 247, 252))
                        || p.plain_text().trim().starts_with("(Belgede henüz Başlık")
                    {
                        i += 1;
                        continue;
                    }
                }
                break;
            }
            let expected: Vec<(String, String)> = self
                .heading_outline()
                .into_iter()
                .map(|h| (h.text, h.page_number.to_string()))
                .collect();
            if existing != expected {
                rep.stale_toc = true;
            }
        }

        // 2. Şekiller ve Tablolar Dizini mevcutsa beklenen öğelerle karşılaştır
        if let Some(tof_start) = self.blocks.iter().position(|b| {
            b.as_paragraph()
                .map(|p| normalize_tr_heading(&p.plain_text()) == "şekiller ve tablolar dizini")
                .unwrap_or(false)
        }) {
            let mut existing: Vec<(String, String)> = Vec::new();
            let mut i = tof_start + 1;
            while i < self.blocks.len() {
                if let Some(p) = self.blocks[i].as_paragraph() {
                    if let Some((t, pg)) = p.parse_toc_entry() {
                        existing.push((t, pg));
                        i += 1;
                        continue;
                    } else if p.shading == Some(ColorRgb::new(244, 247, 252))
                        || p.plain_text()
                            .trim()
                            .starts_with("(Belgede henüz şekil, grafik veya tablo")
                    {
                        i += 1;
                        continue;
                    }
                }
                break;
            }
            let expected: Vec<(String, String)> = self
                .collect_figures_and_tables_entries()
                .into_iter()
                .map(|(lbl, _, pg)| (lbl, pg.to_string()))
                .collect();
            if existing != expected {
                rep.stale_tof = true;
            }
        }

        // 3. Tablolar Listesi mevcutsa karşılaştır
        if let Some(lot_start) = self.blocks.iter().position(|b| {
            b.as_paragraph()
                .map(|p| p.plain_text().trim().eq_ignore_ascii_case("TABLOLAR LİSTESİ"))
                .unwrap_or(false)
        }) {
            let mut existing = Vec::new();
            let mut i = lot_start + 1;
            while i < self.blocks.len() {
                if let Some(p) = self.blocks[i].as_paragraph() {
                    if p.shading == Some(ColorRgb::new(244, 247, 252)) {
                        let txt = p.plain_text();
                        if !txt.trim().starts_with("(Belgede henüz") {
                            existing.push(txt);
                        }
                        i += 1;
                        continue;
                    }
                }
                break;
            }
            let (page_map, _) = self.compute_block_page_map();
            let mut expected = Vec::new();
            for (idx, b) in self.blocks.iter().enumerate() {
                if let Block::Table(t) = b {
                    let lbl = if t.caption.trim().is_empty() {
                        format!("Tablo {} ({}×{})", expected.len() + 1, t.rows.len(), t.col_count())
                    } else {
                        t.caption.trim().to_string()
                    };
                    expected.push(format!(
                        "{}  ············  Sayfa {}",
                        lbl,
                        page_map.get(idx).copied().unwrap_or(1)
                    ));
                }
            }
            if existing != expected {
                rep.stale_lot = true;
            }
        }

        // 3b. Şekiller Listesi (`ŞEKİLLER LİSTESİ`) mevcutsa karşılaştır
        if let Some(lof_start) = self.blocks.iter().position(|b| {
            b.as_paragraph()
                .map(|p| p.plain_text().trim().eq_ignore_ascii_case("ŞEKİLLER LİSTESİ"))
                .unwrap_or(false)
        }) {
            let mut existing = Vec::new();
            let mut i = lof_start + 1;
            while i < self.blocks.len() {
                if let Some(p) = self.blocks[i].as_paragraph() {
                    if p.shading == Some(ColorRgb::new(244, 247, 252)) {
                        let txt = p.plain_text();
                        if !txt.trim().starts_with("(Belgede henüz") {
                            existing.push(txt);
                        }
                        i += 1;
                        continue;
                    }
                }
                break;
            }
            let (page_map, _) = self.compute_block_page_map();
            let mut expected = Vec::new();
            for (idx, b) in self.blocks.iter().enumerate() {
                match b {
                    Block::Image(im) => {
                        let lbl = if im.caption.trim().is_empty() {
                            format!("Şekil {}: {}", expected.len() + 1, im.filename)
                        } else {
                            im.caption.trim().to_string()
                        };
                        expected.push(format!(
                            "{}  ············  Sayfa {}",
                            lbl,
                            page_map.get(idx).copied().unwrap_or(1)
                        ));
                    }
                    Block::Chart(ch) => {
                        let lbl = if ch.caption.trim().is_empty() {
                            format!("Grafik {}: {}", expected.len() + 1, ch.title)
                        } else {
                            ch.caption.trim().to_string()
                        };
                        expected.push(format!(
                            "{}  ············  Sayfa {}",
                            lbl,
                            page_map.get(idx).copied().unwrap_or(1)
                        ));
                    }
                    _ => {}
                }
            }
            if existing != expected {
                rep.stale_tof = true;
            }
        }

        // 4. Çapraz başvurular: herhangi bir kayıtlı başvurunun hedef numarası kaydıysa
        for cr in &self.cross_refs {
            if let Some(next) = self.compute_cross_ref_display(cr.target_block_id, cr.kind) {
                if next != cr.display_text {
                    rep.stale_cross_refs += 1;
                }
            }
        }

        rep
    }

    /// Belgede mevcut olan tüm dinamik alanları (Şekiller/Tablolar Dizini, Tablolar Listesi,
    /// Çapraz Başvurular, Kaynakça ve İçindekiler) tek komutta (F9) günceller.
    pub fn update_all_fields(&mut self) -> usize {
        let mut updated = 0usize;
        updated += self.refresh_cross_references();
        if let Some(tof_pos) = self.blocks.iter().position(|b| {
            b.as_paragraph()
                .map(|p| normalize_tr_heading(&p.plain_text()) == "şekiller ve tablolar dizini")
                .unwrap_or(false)
        }) {
            updated += self.generate_table_of_figures(tof_pos).max(1);
        }
        if self.blocks.iter().any(|b| {
            b.as_paragraph()
                .map(|p| p.plain_text().trim().eq_ignore_ascii_case("TABLOLAR LİSTESİ"))
                .unwrap_or(false)
        }) {
            updated += self.insert_or_update_list_of_tables().max(1);
        }
        if self.blocks.iter().any(|b| {
            b.as_paragraph()
                .map(|p| p.plain_text().trim().eq_ignore_ascii_case("ŞEKİLLER LİSTESİ"))
                .unwrap_or(false)
        }) {
            updated += self.insert_or_update_list_of_figures().max(1);
        }
        if !self.sources.is_empty()
            && self.blocks.iter().any(|b| {
                b.as_paragraph()
                    .map(|p| {
                        let low = p
                            .plain_text()
                            .trim()
                            .replace('İ', "i")
                            .replace('I', "ı")
                            .to_lowercase();
                        low == "kaynakça" || low == "references"
                    })
                    .unwrap_or(false)
            })
        {
            updated += self.insert_or_update_bibliography().max(1);
        }
        // İçindekiler en son güncellenir ki tüm alt dizinlerin güncel başlık ve sayfa numaralarını yansıtsın!
        if self.blocks.iter().any(|b| {
            b.as_paragraph()
                .map(|p| {
                    let norm = p.plain_text().trim().to_lowercase().replace("i\u{307}", "i");
                    norm == "içindekiler" || norm == "table of contents"
                })
                .unwrap_or(false)
        }) {
            updated += self.insert_or_update_toc().max(1);
        }
        updated
    }

    fn remove_generated_list_section(&mut self, header_title: &str) {
        if let Some(start) = self.blocks.iter().position(|b| {
            b.as_paragraph()
                .map(|p| p.plain_text().trim().eq_ignore_ascii_case(header_title))
                .unwrap_or(false)
        }) {
            let mut end = start + 1;
            while end < self.blocks.len() {
                if let Some(p) = self.blocks[end].as_paragraph() {
                    if p.shading == Some(ColorRgb::new(244, 247, 252)) {
                        end += 1;
                        continue;
                    }
                }
                break;
            }
            self.blocks.drain(start..end);
            self.remap_indices_on_splice(start, end - start, 0);
        }
    }

    fn insert_generated_list_section(&mut self, header_title: &str, entries: &[(String, usize)]) -> usize {
        let idx = self.push_paragraph(header_title, ParagraphStyle::Heading2);
        if let Some(p) = self.blocks[idx].as_paragraph_mut() {
            p.shading = Some(ColorRgb::new(244, 247, 252));
        }
        if entries.is_empty() {
            let e = self.push_paragraph("(Belgede henüz ilgili öğe bulunmuyor.)", ParagraphStyle::Normal);
            if let Some(p) = self.blocks[e].as_paragraph_mut() {
                p.shading = Some(ColorRgb::new(244, 247, 252));
            }
            return 0;
        }
        for (lbl, pg) in entries {
            let e = self.push_paragraph(format!("{}  ············  Sayfa {}", lbl, pg), ParagraphStyle::Normal);
            if let Some(p) = self.blocks[e].as_paragraph_mut() {
                p.shading = Some(ColorRgb::new(244, 247, 252));
                p.space_before_pt = 1.5;
                p.space_after_pt = 2.5;
            }
        }
        entries.len()
    }

    /// Belirli indeksin sonrasına gömülü görsel ekler ve görsel indeksini döndürür.
    pub fn insert_image_after(
        &mut self,
        after_idx: usize,
        filename: String,
        mime: String,
        bytes: Vec<u8>,
        width_pt: f32,
        height_pt: f32,
    ) -> usize {
        let id = self.alloc_id();
        let insert_at = (after_idx + 1).min(self.blocks.len());
        let img = ImageBlock {
            id,
            filename,
            mime,
            bytes: Arc::new(bytes),
            width_pt: width_pt.clamp(48.0, 520.0),
            height_pt: height_pt.clamp(32.0, 680.0),
            alignment: Alignment::Center,
            caption: String::new(),
            position_mode: ImagePositionMode::Inline,
            pos_x_pt: 72.0,
            pos_y_pt: 120.0,
            lock_aspect: true,
            border_style: ImageBorderStyle::None,
            border_color: ColorRgb::new(51, 65, 85),
            corner_radius_pt: 0.0,
            drop_shadow: false,
            flip_horizontal: false,
            flip_vertical: false,
            rotation_deg: 0,
            opacity: 1.0,
        };
        self.blocks.insert(insert_at, Block::Image(img));
        self.shift_indices_on_insert(insert_at, 1);
        if insert_at + 1 == self.blocks.len() {
            self.insert_paragraph_after(insert_at, false);
        }
        insert_at
    }

    /// Numaralı listede `block_idx` paragrafının sıra numarasını hesaplar (1'den başlar).
    pub fn numbered_list_index(&self, block_idx: usize) -> usize {
        let Some(cur) = self.blocks.get(block_idx).and_then(|b| b.as_paragraph()) else {
            return 1;
        };
        if cur.list_kind != ListKind::Numbered {
            return 1;
        }
        let level = cur.list_level;
        let mut count = 1usize;
        let mut i = block_idx;
        while i > 0 {
            i -= 1;
            match self.blocks.get(i) {
                Some(Block::Paragraph(p)) if p.list_kind == ListKind::Numbered => {
                    if p.list_level == level {
                        count += 1;
                    } else if p.list_level < level {
                        break;
                    }
                }
                _ => break,
            }
        }
        count
    }

    /// Her bloğun gerçek 1-tabanlı sayfa numarasını ve toplam sayfa sayısını kesin hesaplar.
    pub fn compute_block_page_map(&self) -> (Vec<usize>, usize) {
        let (page_w_px, page_h_px) = self.page_setup.dimensions_px();
        let (ml, mr, mt, mb) = self.page_setup.margins_px();
        let num_cols = self.page_setup.columns.clamp(1, 3) as usize;
        let col_gap_px = self.page_setup.column_gap_mm.clamp(2.0, 30.0)
            * crate::page::PT_PER_MM
            * crate::page::PX_PER_PT;
        let full_usable_w = (page_w_px - ml - mr).max(160.0);
        let usable_w = if num_cols > 1 {
            ((full_usable_w - col_gap_px * (num_cols - 1) as f32) / num_cols as f32).max(100.0)
        } else {
            full_usable_w
        };
        let usable_h = (page_h_px - mt - mb - 44.0).max(200.0);

        let mut page_map = Vec::with_capacity(self.blocks.len());
        let mut page = 1usize;
        let mut cur_col = 0usize;
        let mut y_acc = 0.0f32;

        let advance_col_or_page = |page: &mut usize, cur_col: &mut usize, y_acc: &mut f32| {
            if num_cols > 1 && *cur_col + 1 < num_cols {
                *cur_col += 1;
                *y_acc = 0.0;
            } else {
                *page += 1;
                *cur_col = 0;
                *y_acc = 0.0;
            }
        };

        for block in &self.blocks {
            match block {
                Block::PageBreak => {
                    page_map.push(page);
                    page += 1;
                    cur_col = 0;
                    y_acc = 0.0;
                }
                Block::HorizontalRule => {
                    if y_acc > 1.0 && y_acc + 18.0 > usable_h {
                        advance_col_or_page(&mut page, &mut cur_col, &mut y_acc);
                    }
                    page_map.push(page);
                    y_acc += 18.0;
                }
                Block::Table(t) => {
                    let cap_h = if t.caption.is_empty() { 16.0 } else { 36.0 };
                    let row_h = 29.5_f32;
                    let block_h = (t.rows.len().max(1) as f32) * row_h + cap_h;
                    if y_acc > 1.0 && y_acc + row_h + cap_h > usable_h {
                        advance_col_or_page(&mut page, &mut cur_col, &mut y_acc);
                    }
                    page_map.push(page);
                    y_acc += cap_h;
                    for _ in 0..t.rows.len().max(1) {
                        if y_acc + row_h > usable_h {
                            advance_col_or_page(&mut page, &mut cur_col, &mut y_acc);
                        }
                        y_acc += row_h;
                    }
                    let _ = block_h;
                }
                Block::Image(im) => {
                    if im.position_mode == ImagePositionMode::FreeFloating {
                        page_map.push(page);
                        continue;
                    }
                    let block_h = im.height_pt * 1.33 + 28.0;
                    if y_acc > 1.0 && y_acc + block_h > usable_h {
                        advance_col_or_page(&mut page, &mut cur_col, &mut y_acc);
                    }
                    page_map.push(page);
                    y_acc += block_h;
                }
                Block::Callout(cb) => {
                    let lines = (cb.body.chars().count().max(1) as f32 / 72.0).ceil().max(1.0);
                    let block_h = 44.0 + lines * 18.0;
                    if y_acc > 1.0 && y_acc + block_h > usable_h {
                        advance_col_or_page(&mut page, &mut cur_col, &mut y_acc);
                    }
                    page_map.push(page);
                    y_acc += block_h;
                }
                Block::Chart(_) => {
                    let block_h = 220.0;
                    if y_acc > 1.0 && y_acc + block_h > usable_h {
                        advance_col_or_page(&mut page, &mut cur_col, &mut y_acc);
                    }
                    page_map.push(page);
                    y_acc += block_h;
                }
                Block::Equation(_) => {
                    let block_h = 46.0;
                    if y_acc > 1.0 && y_acc + block_h > usable_h {
                        advance_col_or_page(&mut page, &mut cur_col, &mut y_acc);
                    }
                    page_map.push(page);
                    y_acc += block_h;
                }
                Block::Shape(sh) => {
                    let block_h = sh.height_pt.clamp(48.0, 260.0) * 1.33 + 22.0;
                    if y_acc > 1.0 && y_acc + block_h > usable_h {
                        advance_col_or_page(&mut page, &mut cur_col, &mut y_acc);
                    }
                    page_map.push(page);
                    y_acc += block_h;
                }
                Block::Paragraph(p) => {
                    if p.page_break_before && (y_acc > 1.0 || cur_col > 0) {
                        page += 1;
                        cur_col = 0;
                        y_acc = 0.0;
                    } else if num_cols > 1 && p.column_break_before && y_acc > 1.0 {
                        advance_col_or_page(&mut page, &mut cur_col, &mut y_acc);
                    }
                    let font_pt = p
                        .runs
                        .iter()
                        .map(|r| r.style.font_size)
                        .fold(self.default_font_size, f32::max)
                        .clamp(7.0, 48.0);
                    let font_px = font_pt * crate::page::PX_PER_PT;
                    let line_h = font_px * p.line_spacing.clamp(1.0, 2.8);
                    let list_indent_pt = if p.list_kind != ListKind::None {
                        16.0 * (p.list_level as f32 + 1.0)
                    } else {
                        0.0
                    };
                    let total_indent_px = (p.indent_left_pt + list_indent_pt) * crate::page::PX_PER_PT;
                    let chars_per_line =
                        ((usable_w - total_indent_px).max(80.0) / (font_px * 0.50)).max(10.0);
                    let plain = p.plain_text();
                    let line_count: usize = if plain.is_empty() {
                        1
                    } else {
                        plain
                            .split('\n')
                            .map(|seg| {
                                let seg_chars = seg.chars().count();
                                ((seg_chars.max(1) as f32) / chars_per_line).ceil().max(1.0) as usize
                            })
                            .sum::<usize>()
                            .max(1)
                    };

                    y_acc += p.space_before_pt * crate::page::PX_PER_PT;
                    if y_acc > 1.0 && y_acc + line_h > usable_h {
                        advance_col_or_page(&mut page, &mut cur_col, &mut y_acc);
                    }
                    page_map.push(page);
                    for _ in 0..line_count {
                        if y_acc + line_h > usable_h && y_acc > 1.0 {
                            advance_col_or_page(&mut page, &mut cur_col, &mut y_acc);
                        }
                        y_acc += line_h;
                    }
                    y_acc += p.space_after_pt * crate::page::PX_PER_PT;
                }
            }
        }
        // Dipnot ve sonnotların da A4/PDF ile uyumlu sayfa yüksekliği hesabı
        if !self.footnotes.is_empty() {
            let fn_h = 28.0 + (self.footnotes.len() as f32) * 16.0;
            if y_acc > 1.0 && y_acc + fn_h > usable_h {
                page += 1;
                y_acc = fn_h;
            } else {
                y_acc += fn_h;
            }
        }
        if !self.endnotes.is_empty() {
            let en_h = 40.0 + (self.endnotes.len() as f32) * 16.0;
            if y_acc > 1.0 && y_acc + en_h > usable_h {
                page += 1;
            }
        }
        (page_map, page.max(1))
    }

    /// Otomatik Bölüm Numaralandırma (`1.`, `1.1.`, `1.1.1.`) ön ekini hesaplar.
    pub fn heading_number_prefix(&self, target_idx: usize) -> String {
        if !self.auto_number_headings {
            return String::new();
        }
        let mut c = [0usize; 6];
        for (idx, block) in self.blocks.iter().enumerate() {
            if let Block::Paragraph(p) = block {
                if let Some(lvl) = p.style.heading_level() {
                    let plain = p.plain_text();
                    let t = plain.trim();
                    // İçindekiler, Öz/Özet, Abstract ve Kaynakça başlıkları APA 7 / YÖK / TR Dizin gereği numaralanmaz
                    if is_unnumbered_academic_heading(t) {
                        if idx == target_idx {
                            return String::new();
                        }
                        continue;
                    }
                    let l = (lvl as usize).saturating_sub(1).min(5);
                    c[l] += 1;
                    for sub in c.iter_mut().skip(l + 1) {
                        *sub = 0;
                    }
                    if idx == target_idx {
                        let mut out = String::new();
                        for &num in &c[..=l] {
                            out.push_str(&format!("{}.", num));
                        }
                        out.push(' ');
                        return out;
                    }
                }
            }
        }
        String::new()
    }

    /// Tüm belgedeki başlık ön eklerini (`1.1. `) ve numaralı liste sıra numaralarını tek O(n) geçişte hesaplar.
    pub fn precompute_block_numbering(&self) -> (Vec<String>, Vec<usize>) {
        let n = self.blocks.len();
        let mut heading_prefixes = vec![String::new(); n];
        let mut list_indices = vec![1usize; n];
        let mut hc = [0usize; 6];
        let mut lc = [0usize; 8];
        let mut in_numbered = false;

        for (idx, block) in self.blocks.iter().enumerate() {
            match block {
                Block::Paragraph(p) => {
                    if self.auto_number_headings {
                        if let Some(lvl) = p.style.heading_level() {
                            let plain = p.plain_text();
                            let t = plain.trim();
                            if !is_unnumbered_academic_heading(t) {
                                let l = (lvl as usize).saturating_sub(1).min(5);
                                hc[l] += 1;
                                for sub in hc.iter_mut().skip(l + 1) {
                                    *sub = 0;
                                }
                                let mut out = String::new();
                                for &num in &hc[..=l] {
                                    out.push_str(&format!("{}.", num));
                                }
                                out.push(' ');
                                heading_prefixes[idx] = out;
                            }
                        }
                    }
                    if p.list_kind == ListKind::Numbered {
                        let lvl = (p.list_level as usize).min(lc.len() - 1);
                        if !in_numbered {
                            lc.fill(0);
                            in_numbered = true;
                        }
                        lc[lvl] += 1;
                        for sub in lc.iter_mut().skip(lvl + 1) {
                            *sub = 0;
                        }
                        list_indices[idx] = lc[lvl];
                    } else {
                        in_numbered = false;
                        lc.fill(0);
                    }
                }
                _ => {
                    in_numbered = false;
                    lc.fill(0);
                }
            }
        }
        (heading_prefixes, list_indices)
    }

    /// Gezinti bölmesi ve İçindekiler için tüm başlıkları (Heading 1–4) gerçek sayfa numaralarıyla toplar (O(n)).
    pub fn heading_outline(&self) -> Vec<HeadingOutlineItem> {
        let (page_map, _) = self.compute_block_page_map();
        let (heading_prefixes, _) = self.precompute_block_numbering();
        let mut items = Vec::new();
        for (idx, block) in self.blocks.iter().enumerate() {
            if let Block::Paragraph(p) = block {
                if let Some(level) = p.style.heading_level() {
                    let txt = p.plain_text();
                    let trimmed = txt.trim();
                    let low_tr: String = trimmed
                        .chars()
                        .map(|c| match c {
                            'İ' => 'i',
                            'I' => 'ı',
                            'Ç' => 'ç',
                            'Ğ' => 'ğ',
                            'Ö' => 'ö',
                            'Ş' => 'ş',
                            'Ü' => 'ü',
                            o => o.to_lowercase().next().unwrap_or(o),
                        })
                        .collect();
                    if low_tr == "içindekiler" || low_tr == "table of contents" {
                        continue;
                    }
                    let prefix = heading_prefixes.get(idx).map(String::as_str).unwrap_or("");
                    let label = if trimmed.is_empty() {
                        format!("{}({})", prefix, p.style.label_tr())
                    } else if !prefix.is_empty() && !trimmed.starts_with(prefix) {
                        format!("{}{}", prefix, trimmed)
                    } else {
                        trimmed.to_string()
                    };
                    items.push(HeadingOutlineItem {
                        block_index: idx,
                        paragraph_id: p.id,
                        level,
                        text: label,
                        page_number: page_map.get(idx).copied().unwrap_or(1),
                    });
                }
            }
        }
        items
    }

    /// Belge başına şık bir Kapak Sayfası + Sayfa Sonu ekler.
    pub fn insert_cover_page(&mut self, title: &str, subtitle: &str, author: &str) {
        let mut cover_blocks = Vec::new();
        let id1 = self.alloc_id();
        let mut t = Paragraph::with_text(
            id1,
            title,
            TextStyle::with_defaults(self.default_font.clone(), 28.0),
        );
        t.apply_paragraph_style(ParagraphStyle::Title, &self.default_font);
        t.alignment = Alignment::Center;
        t.space_before_pt = 90.0;
        t.space_after_pt = 12.0;
        cover_blocks.push(Block::Paragraph(t));

        let id2 = self.alloc_id();
        let mut sub = Paragraph::with_text(
            id2,
            subtitle,
            TextStyle::with_defaults(self.default_font.clone(), 14.0),
        );
        sub.apply_paragraph_style(ParagraphStyle::Subtitle, &self.default_font);
        sub.alignment = Alignment::Center;
        sub.space_after_pt = 28.0;
        cover_blocks.push(Block::Paragraph(sub));

        cover_blocks.push(Block::HorizontalRule);

        let id3 = self.alloc_id();
        let mut au = Paragraph::with_text(
            id3,
            format!("Hazırlayan: {}", author),
            TextStyle::with_defaults(self.default_font.clone(), 12.0),
        );
        au.alignment = Alignment::Center;
        au.space_before_pt = 24.0;
        cover_blocks.push(Block::Paragraph(au));
        cover_blocks.push(Block::PageBreak);

        let cover_len = cover_blocks.len();
        for (i, b) in cover_blocks.into_iter().enumerate() {
            self.blocks.insert(i, b);
        }
        self.shift_indices_on_insert(0, cover_len);
    }

    /// Başlık 1–4 yapısından GERÇEK iki-geçişli sayfa numaralı Otomatik İçindekiler Tablosu (TOC) üretir / günceller.
    /// Kapak sayfası varsa İçindekiler'i otomatik olarak kapak sayfasının hemen sonrasına yerleştirir!
    pub fn insert_or_update_toc(&mut self) -> usize {
        // 1. Varsa eski TOC bloğunu kaldır ("İÇİNDEKİLER" işaretli) ve eski konumunu hatırla
        let mut insert_pos: Option<usize> = None;
        if let Some(toc_start) = self.blocks.iter().position(|b| {
            b.as_paragraph()
                .map(|p| {
                    let norm = p.plain_text().trim().to_lowercase().replace("i\u{307}", "i");
                    norm == "içindekiler" || norm == "table of contents"
                })
                .unwrap_or(false)
        }) {
            insert_pos = Some(toc_start);
            let mut end = toc_start + 1;
            while end < self.blocks.len() {
                if let Some(p) = self.blocks[end].as_paragraph() {
                    if p.parse_toc_entry().is_some()
                        || p.shading == Some(ColorRgb::new(244, 247, 252))
                        || p.plain_text().trim().starts_with("(Belgede henüz Başlık")
                    {
                        end += 1;
                        continue;
                    }
                }
                break;
            }
            self.blocks.drain(toc_start..end);
            self.remap_indices_on_splice(toc_start, end - toc_start, 0);
        }

        // Kapak Sayfası (ilk PageBreak öncesinde Title varsa) İçindekiler'i Kapak sonrasına yerleştir
        let pos = insert_pos.unwrap_or_else(|| {
            if let Some(pb) = self
                .blocks
                .iter()
                .take(10)
                .position(|b| matches!(b, Block::PageBreak))
            {
                let has_cover_title = self.blocks[..pb].iter().any(|b| {
                    b.as_paragraph()
                        .map(|p| p.style == ParagraphStyle::Title)
                        .unwrap_or(false)
                });
                if has_cover_title {
                    return (pb + 1).min(self.blocks.len());
                }
            }
            0
        });

        // 2. İki geçişli yerleştirme: önce iskeleti ekle, sonra gerçek sayfa numaralarını hesaplayıp güncelle
        let heading_count = self.heading_outline().len();
        let placeholder_count = heading_count.max(1) + 1;
        for i in 0..placeholder_count {
            let id = self.alloc_id();
            let mut p = Paragraph::with_text(
                id,
                if i == 0 { "İÇİNDEKİLER" } else { "" },
                TextStyle::with_defaults(self.default_font.clone(), 10.5),
            );
            if i == 0 {
                p.apply_paragraph_style(ParagraphStyle::Heading2, &self.default_font);
                p.border_bottom = true;
                p.space_after_pt = 8.0;
            } else {
                p.space_before_pt = 1.5;
                p.space_after_pt = 2.0;
                p.line_spacing = 1.25;
            }
            self.blocks.insert(pos + i, Block::Paragraph(p));
        }
        self.shift_indices_on_insert(pos, placeholder_count);

        // 3. Artık TOC yerini aldığına göre TÜM başlıkların gerçek sayfa numaralarını hesapla!
        let outline = self.heading_outline();
        if outline.is_empty() {
            if let Some(p) = self.blocks.get_mut(pos + 1).and_then(|b| b.as_paragraph_mut()) {
                p.set_plain_text_preserving_style(
                    "(Belgede henüz Başlık 1–4 stili uygulanmış satır bulunmuyor.)".to_string(),
                );
            }
            return 0;
        }

        for (i, item) in outline.iter().enumerate() {
            if let Some(p) = self
                .blocks
                .get_mut(pos + 1 + i)
                .and_then(|b| b.as_paragraph_mut())
            {
                let indent_pt = (item.level.saturating_sub(1) as f32) * 18.0;
                p.indent_left_pt = indent_pt;
                let line = format!("{}\t{}", item.text, item.page_number);
                p.set_plain_text_preserving_style(line);
                if item.level == 1 {
                    p.space_before_pt = 4.5;
                    p.space_after_pt = 2.0;
                    p.apply_style_all(|st| {
                        st.bold = true;
                        st.font_size = 11.0;
                    });
                } else if item.level == 2 {
                    p.space_before_pt = 1.5;
                    p.space_after_pt = 1.5;
                    p.apply_style_all(|st| {
                        st.bold = false;
                        st.font_size = 10.5;
                    });
                } else {
                    p.space_before_pt = 1.0;
                    p.space_after_pt = 1.5;
                    p.apply_style_all(|st| {
                        st.bold = false;
                        st.font_size = 10.0;
                    });
                }
            }
        }
        outline.len()
    }

    /// Yeni akademik kaynak ekler (APA 7 / IEEE kaynakça veritabanı).
    pub fn add_source(
        &mut self,
        author: impl Into<String>,
        year: impl Into<String>,
        title: impl Into<String>,
        publisher: impl Into<String>,
        url: impl Into<String>,
    ) -> u64 {
        let id = self.alloc_id();
        self.sources.push(CitationSource {
            id,
            author: author.into(),
            year: year.into(),
            title: title.into(),
            publisher: publisher.into(),
            url: url.into(),
        });
        id
    }

    /// Aktif paragraf sonuna seçilen akademik kaynağa metin içi atıf ekler (`(Demirci, 2026)` veya `[1]`).
    pub fn insert_citation(&mut self, block_idx: usize, source_id: u64) -> Option<String> {
        let pos_idx = self.sources.iter().position(|s| s.id == source_id)?;
        let cite_txt = self.sources[pos_idx].format_in_text(self.citation_style, pos_idx + 1);
        if let Some(p) = self
            .blocks
            .get_mut(block_idx)
            .and_then(|b| b.as_paragraph_mut())
        {
            let mut st = p.primary_style();
            st.color = Some(ColorRgb::WORD_BLUE);
            let lead = if p.is_empty() || p.plain_text().ends_with(' ') {
                String::new()
            } else {
                " ".to_string()
            };
            p.runs.push(TextRun::new(format!("{}{}", lead, cite_txt), st));
            return Some(cite_txt);
        }
        None
    }

    /// Belgenin atıf stilini (APA 7 ↔ IEEE) değiştirir ve tüm metin içi atıflar ile mevcut
    /// KAYNAKÇA bölümünü otomatik olarak günceller. `(güncellenen_metin_ici_atif, güncellenen_kaynakca)` döndürür.
    pub fn set_citation_style_and_update(&mut self, new_style: CitationStyle) -> (usize, usize) {
        let old_style = self.citation_style;
        let mut inline_updated = 0usize;

        if old_style != new_style && !self.sources.is_empty() {
            // Kaynakça başlığının indeksini bul (kaynakça satırlarının kendisini yanlışlıkla değiştirme)
            let bib_start = self.blocks.iter().position(|b| {
                b.as_paragraph()
                    .map(|p| {
                        let low = p
                            .plain_text()
                            .trim()
                            .replace('İ', "i")
                            .replace('I', "ı")
                            .to_lowercase();
                        low == "kaynakça" || low == "references"
                    })
                    .unwrap_or(false)
            });

            // Her kaynak için eski -> yeni metin içi atıf eşlemesi
            let mut replacements: Vec<(Vec<String>, String)> = Vec::with_capacity(self.sources.len());
            for (idx, src) in self.sources.iter().enumerate() {
                let mut olds = vec![src.format_in_text(old_style, idx + 1)];
                if old_style == CitationStyle::Apa7 {
                    let legacy = src.legacy_single_author_apa7();
                    if !olds.contains(&legacy) {
                        olds.push(legacy);
                    }
                }
                let target = src.format_in_text(new_style, idx + 1);
                replacements.push((olds, target));
            }

            let limit = bib_start.unwrap_or(self.blocks.len());
            for block in self.blocks.iter_mut().take(limit) {
                if let Block::Paragraph(p) = block {
                    for run in &mut p.runs {
                        // IEEE -> APA dönüşümünde üst simge dipnot işaretlerine (`[1]`) dokunma!
                        if old_style == CitationStyle::Ieee && run.style.superscript {
                            continue;
                        }
                        for (olds, target) in &replacements {
                            for old_pat in olds {
                                if !old_pat.is_empty() && run.text.contains(old_pat.as_str()) {
                                    let count = run.text.matches(old_pat.as_str()).count();
                                    run.text = run.text.replace(old_pat.as_str(), target);
                                    inline_updated += count;
                                }
                            }
                        }
                    }
                }
            }
        }

        self.citation_style = new_style;

        let has_bib = self.blocks.iter().any(|b| {
            b.as_paragraph()
                .map(|p| {
                    let low = p
                        .plain_text()
                        .trim()
                        .replace('İ', "i")
                        .replace('I', "ı")
                        .to_lowercase();
                    low == "kaynakça" || low == "references"
                })
                .unwrap_or(false)
        });
        let bib_updated = if has_bib {
            self.insert_or_update_bibliography()
        } else {
            0
        };

        (inline_updated, bib_updated)
    }

    /// `block_idx` konumundaki paragrafın gerçekten İçindekiler (TOC) tablosuna ait
    /// tıklanabilir bir satır olup olmadığını belirler. Normal `<metin>\t<sayı>` satırlarını
    /// (ör. `"Toplam\t1500"`) yanlışlıkla düzenlenemez TOC bağlantısına çevirmez!
    pub fn is_toc_entry_at(&self, block_idx: usize) -> bool {
        let Some(p) = self.blocks.get(block_idx).and_then(|b| b.as_paragraph()) else {
            return false;
        };
        if p.parse_toc_entry().is_none() {
            return false;
        }
        let txt = p.plain_text();
        if txt.contains("····") || txt.contains("......") {
            return true;
        }
        // Yukarı doğru yürüyerek bir TOC başlığı ("İÇİNDEKİLER" / "CONTENTS") altında olup olmadığını kontrol et
        let mut i = block_idx;
        while i > 0 {
            i -= 1;
            match &self.blocks[i] {
                Block::PageBreak => return false,
                Block::Paragraph(prev) => {
                    let low = normalize_tr_heading(&prev.plain_text());
                    if low == "içindekiler"
                        || low == "table of contents"
                        || low == "contents"
                        || low == "şekiller ve tablolar dizini"
                    {
                        return true;
                    }
                    if prev.style.heading_level().is_some() {
                        return false;
                    }
                    if prev.parse_toc_entry().is_some() || prev.plain_text().trim().is_empty() {
                        continue;
                    }
                    return false;
                }
                _ => return false,
            }
        }
        false
    }

    /// Belge sonuna seçilen akademik kurala (APA 7 alfabetik / IEEE numaralı) göre **KAYNAKÇA** oluşturur/günceller.
    pub fn insert_or_update_bibliography(&mut self) -> usize {
        if let Some(bib_start) = self.blocks.iter().position(|b| {
            b.as_paragraph()
                .map(|p| {
                    let low = p
                        .plain_text()
                        .trim()
                        .replace('İ', "i")
                        .replace('I', "ı")
                        .to_lowercase();
                    low == "kaynakça" || low == "references"
                })
                .unwrap_or(false)
        }) {
            let mut end = bib_start + 1;
            while end < self.blocks.len() {
                if let Some(p) = self.blocks[end].as_paragraph() {
                    if p.style.heading_level().is_some() {
                        break;
                    }
                    let trimmed = p.plain_text();
                    let trimmed = trimmed.trim_start();
                    if p.indent_left_pt >= 17.5
                        || trimmed.starts_with('[')
                        || trimmed.starts_with("(Henüz kaynak eklenmedi")
                    {
                        end += 1;
                        continue;
                    }
                }
                break;
            }
            self.blocks.drain(bib_start..end);
            self.remap_indices_on_splice(bib_start, end - bib_start, 0);
        }

        self.push_paragraph("KAYNAKÇA", ParagraphStyle::Heading1);
        if self.sources.is_empty() {
            self.push_paragraph(
                "(Henüz kaynak eklenmedi. Başvurular → Alıntı Ekle üzerinden kaynak ekleyin.)",
                ParagraphStyle::Normal,
            );
            return 0;
        }

        let mut ordered = self.sources.clone();
        if self.citation_style == CitationStyle::Apa7 {
            ordered.sort_by(|a, b| turkish_sort_key(&a.author).cmp(&turkish_sort_key(&b.author)));
        }
        let count = ordered.len();
        for (i, src) in ordered.iter().enumerate() {
            let entry = src.format_bibliography_entry(self.citation_style, i + 1);
            let idx = self.push_paragraph(entry, ParagraphStyle::Normal);
            if let Some(p) = self.blocks[idx].as_paragraph_mut() {
                p.indent_left_pt = 18.0;
                p.alignment = Alignment::Justify;
                p.line_spacing = 1.5;
            }
        }
        count
    }

    pub fn add_comment(&mut self, paragraph_id: u64, author: String, date: String, text: String) -> u64 {
        let id = self.alloc_id();
        self.comments.push(DocumentComment {
            id,
            paragraph_id,
            author,
            date,
            text,
            resolved: false,
        });
        id
    }

    pub fn add_footnote(&mut self, paragraph_id: u64, text: String) -> usize {
        let id = self.alloc_id();
        self.footnotes.push(Footnote {
            id,
            paragraph_id,
            text,
        });
        let num = self.footnotes.len();
        // Paragraf sonuna üst simge dipnot işareti ekle
        if let Some(p) = self
            .blocks
            .iter_mut()
            .find_map(|b| b.as_paragraph_mut().filter(|p| p.id == paragraph_id))
        {
            let mut st = p.primary_style();
            st.superscript = true;
            st.color = Some(ColorRgb::WORD_BLUE);
            p.runs.push(TextRun::new(format!("[{}]", num), st));
        }
        num
    }

    /// Belge sonuna Roma rakamlı (`[i]`, `[ii]`, `[iii]`...) sonnot (Endnote) ekler.
    pub fn add_endnote(&mut self, block_idx: usize, text: String) -> usize {
        let paragraph_id = self
            .blocks
            .get(block_idx)
            .and_then(|b| b.as_paragraph())
            .map(|p| p.id)
            .unwrap_or(0);
        let id = self.alloc_id();
        self.endnotes.push(Footnote {
            id,
            paragraph_id,
            text,
        });
        let num = self.endnotes.len();
        let roman = format_roman_lower(num);
        if let Some(p) = self
            .blocks
            .get_mut(block_idx)
            .and_then(|b| b.as_paragraph_mut())
        {
            let mut st = p.primary_style();
            st.superscript = true;
            st.color = Some(ColorRgb::WORD_BLUE);
            p.runs.push(TextRun::new(format!("[{}]", roman), st));
        }
        num
    }

    pub fn add_bookmark(&mut self, name: String, block_index: usize) -> u64 {
        let id = self.alloc_id();
        self.bookmarks.push(Bookmark {
            id,
            name,
            block_index,
        });
        id
    }

    pub fn record_tracked_change(
        &mut self,
        block_index: usize,
        author: String,
        kind: ChangeKind,
        before_text: String,
        after_text: String,
    ) {
        if !self.track_changes_enabled || before_text == after_text {
            return;
        }
        let paragraph_id = self
            .blocks
            .get(block_index)
            .and_then(|b| b.as_paragraph())
            .map(|p| p.id)
            .unwrap_or(0);
        // Aynı paragrafta art arda yazım değişikliklerini tek izlenen değişiklikte topla
        if let Some(last) = self.tracked_changes.last_mut() {
            let same_target = if paragraph_id != 0 && last.paragraph_id != 0 {
                last.paragraph_id == paragraph_id
            } else {
                last.block_index == block_index
            };
            if same_target && last.kind == kind {
                last.block_index = block_index;
                last.after_text = after_text;
                return;
            }
        }
        let id = self.alloc_id();
        self.tracked_changes.push(TrackedChange {
            id,
            block_index,
            paragraph_id,
            author,
            kind,
            before_text,
            after_text,
        });
    }

    pub fn accept_tracked_change(&mut self, id: u64) {
        self.tracked_changes.retain(|c| c.id != id);
    }

    fn apply_tracked_rejection(&mut self, ch: TrackedChange) {
        if ch.paragraph_id != 0 {
            if let Some(p) = self
                .blocks
                .iter_mut()
                .find_map(|b| b.as_paragraph_mut().filter(|p| p.id == ch.paragraph_id))
            {
                p.set_plain_text_preserving_style(ch.before_text);
                return;
            }
        }
        if ch.paragraph_id == 0 {
            if let Some(p) = self
                .blocks
                .get_mut(ch.block_index)
                .and_then(|b| b.as_paragraph_mut())
            {
                p.set_plain_text_preserving_style(ch.before_text);
            }
        }
    }

    pub fn reject_tracked_change(&mut self, id: u64) {
        if let Some(pos) = self.tracked_changes.iter().position(|c| c.id == id) {
            let ch = self.tracked_changes.remove(pos);
            self.apply_tracked_rejection(ch);
        }
    }

    pub fn accept_all_tracked_changes(&mut self) {
        self.tracked_changes.clear();
    }

    pub fn reject_all_tracked_changes(&mut self) {
        let list: Vec<TrackedChange> = self.tracked_changes.drain(..).collect();
        for ch in list.into_iter().rev() {
            self.apply_tracked_rejection(ch);
        }
    }

    /// Tüm belge istatistiklerini ve tahmini sayfa / okuma süresini hesaplar.
    pub fn compute_stats(&self) -> DocumentStats {
        let mut stats = DocumentStats {
            blocks: self.blocks.len(),
            ..DocumentStats::default()
        };

        for block in &self.blocks {
            match block {
                Block::PageBreak | Block::HorizontalRule => {}
                Block::Table(t) => {
                    stats.words += t.word_count();
                    stats.chars_with_spaces += t.char_count();
                    stats.chars_no_spaces += t.char_count_no_spaces();
                }
                Block::Image(im) => {
                    stats.words += im.caption.split_whitespace().count();
                }
                Block::Callout(cb) => {
                    stats.words += cb.word_count();
                    let chars = cb.title.chars().count() + cb.body.chars().count();
                    stats.chars_with_spaces += chars;
                    stats.chars_no_spaces += cb
                        .title
                        .chars()
                        .chain(cb.body.chars())
                        .filter(|c| !c.is_whitespace())
                        .count();
                }
                Block::Chart(ch) => {
                    stats.words += ch.title.split_whitespace().count()
                        + ch.caption.split_whitespace().count();
                }
                Block::Equation(eq) => {
                    stats.words += eq.latex.split_whitespace().count().max(1);
                }
                Block::Shape(sh) => {
                    stats.words += sh.word_count();
                    let chars = sh.title.chars().count() + sh.subtitle.chars().count();
                    stats.chars_with_spaces += chars;
                    stats.chars_no_spaces += sh
                        .title
                        .chars()
                        .chain(sh.subtitle.chars())
                        .filter(|c| !c.is_whitespace())
                        .count();
                }
                Block::Paragraph(p) => {
                    stats.paragraphs += 1;
                    let chars = p.char_count();
                    if chars > 0 {
                        stats.non_empty_paragraphs += 1;
                    }
                    stats.words += p.word_count();
                    stats.chars_with_spaces += chars;
                    stats.chars_no_spaces += p.char_count_no_spaces();
                }
            }
        }

        let (_, total_pages) = self.compute_block_page_map();
        stats.estimated_pages = total_pages.max(1);
        // Ortalama okuma hızı: 200 kelime/dakika
        stats.reading_time_secs = if stats.words == 0 {
            0
        } else {
            ((stats.words as f64 / 200.0) * 60.0).ceil() as usize
        };
        stats
    }

    /// Ateşman (1997) Türkçe okunabilirlik skoru, konuşma/okuma süreleri ve en sık 10 sözcük analizi.
    pub fn analyze_readability(&self) -> ReadabilityReport {
        const STOPWORDS: &[&str] = &[
            "bir", "ve", "bu", "için", "ile", "daha", "çok", "gibi", "olarak", "olan", "ama",
            "fakat", "ancak", "veya", "hem", "her", "tüm", "kadar", "sonra", "önce", "değil",
            "ise", "olan", "göre", "olan", "the", "and", "for", "with", "that", "this", "from",
            "are", "was", "were", "have", "has",
        ];

        let mut text_segments: Vec<String> = Vec::new();
        let mut non_empty_paragraphs = 0usize;

        for block in &self.blocks {
            match block {
                Block::Paragraph(p) => {
                    let t = p.plain_text();
                    if !t.trim().is_empty() {
                        non_empty_paragraphs += 1;
                        text_segments.push(t);
                    }
                }
                Block::Callout(cb) => {
                    let combined = format!("{}. {}", cb.title.trim(), cb.body.trim());
                    if !combined.trim().is_empty() {
                        non_empty_paragraphs += 1;
                        text_segments.push(combined);
                    }
                }
                Block::Table(t) => {
                    for row in &t.rows {
                        for cell in row {
                            if !cell.merged_hidden && !cell.text.trim().is_empty() {
                                text_segments.push(cell.text.clone());
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        let mut words = 0usize;
        let mut syllables = 0usize;
        let mut sentences = 0usize;
        let mut freq: BTreeMap<String, usize> = BTreeMap::new();

        for seg in &text_segments {
            for sent in seg.split(['.', '!', '?', '…', '\n']) {
                if sent.chars().any(|c| c.is_alphanumeric()) {
                    sentences += 1;
                }
            }
            for raw_tok in seg.split_whitespace() {
                let cleaned: String = raw_tok
                    .trim_matches(|c: char| !c.is_alphanumeric())
                    .to_string();
                if cleaned.is_empty() {
                    continue;
                }
                words += 1;
                let mut v_cnt = 0usize;
                let mut has_alpha = false;
                for ch in cleaned.chars() {
                    if ch.is_alphabetic() {
                        has_alpha = true;
                    }
                    if matches!(
                        ch,
                        'a' | 'e'
                            | 'ı'
                            | 'i'
                            | 'o'
                            | 'ö'
                            | 'u'
                            | 'ü'
                            | 'A'
                            | 'E'
                            | 'I'
                            | 'İ'
                            | 'O'
                            | 'Ö'
                            | 'U'
                            | 'Ü'
                            | 'â'
                            | 'î'
                            | 'û'
                            | 'Â'
                            | 'Î'
                            | 'Û'
                    ) {
                        v_cnt += 1;
                    }
                }
                if v_cnt > 0 {
                    syllables += v_cnt;
                } else if has_alpha {
                    syllables += 1;
                }

                let low = transform_text_tr(&cleaned, CaseTransform::Lowercase);
                if low.chars().count() >= 3
                    && low.chars().any(|c| c.is_alphabetic())
                    && !STOPWORDS.contains(&low.as_str())
                {
                    *freq.entry(low).or_insert(0) += 1;
                }
            }
        }

        if words > 0 && sentences == 0 {
            sentences = 1;
        }
        let paragraphs = non_empty_paragraphs.max(usize::from(words > 0));

        let (avg_syllables_per_word, avg_words_per_sentence, avg_words_per_paragraph, atesman_score, level_label_tr) =
            if words == 0 {
                (0.0, 0.0, 0.0, 0.0, "Veri Yok".to_string())
            } else {
                let avg_syll = syllables as f32 / words as f32;
                let avg_sent = words as f32 / sentences.max(1) as f32;
                let avg_para = words as f32 / paragraphs.max(1) as f32;
                let score = (198.825 - 40.175 * avg_syll - 2.610 * avg_sent).clamp(0.0, 100.0);
                let label = if score >= 90.0 {
                    "Çok Kolay"
                } else if score >= 70.0 {
                    "Kolay"
                } else if score >= 50.0 {
                    "Orta"
                } else if score >= 30.0 {
                    "Zor"
                } else {
                    "Çok Zor"
                };
                (avg_syll, avg_sent, avg_para, score, label.to_string())
            };

        let reading_time_secs = if words == 0 {
            0
        } else {
            ((words as f64 / 200.0) * 60.0).ceil() as usize
        };
        let speaking_time_secs = if words == 0 {
            0
        } else {
            ((words as f64 / 130.0) * 60.0).ceil() as usize
        };

        let mut top_words: Vec<(String, usize)> = freq.into_iter().collect();
        top_words.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        top_words.truncate(10);

        ReadabilityReport {
            words,
            sentences,
            paragraphs,
            syllables,
            avg_words_per_sentence,
            avg_words_per_paragraph,
            avg_syllables_per_word,
            atesman_score,
            level_label_tr,
            reading_time_secs,
            speaking_time_secs,
            top_words,
        }
    }

    /// Belgede eşleşen tüm konumları arar (büyük/küçük harf ve tam sözcük duyarlılığı destekli).
    pub fn find_all(&self, query: &str, opts: &FindReplaceOptions) -> Vec<SearchMatch> {
        if query.is_empty() {
            return Vec::new();
        }
        let mut results = Vec::new();
        let lower_tr = |c: char| -> char {
            if c == 'İ' {
                'i'
            } else if c == 'I' {
                'ı'
            } else {
                c.to_lowercase().next().unwrap_or(c)
            }
        };
        let q_chars: Vec<char> = if opts.match_case {
            Vec::new()
        } else {
            query.chars().map(lower_tr).collect()
        };

        for (b_idx, block) in self.blocks.iter().enumerate() {
            let Some(p) = block.as_paragraph() else {
                continue;
            };
            let text = p.plain_text();
            if text.is_empty() {
                continue;
            }
            if opts.match_case {
                let mut offset = 0usize;
                while let Some(pos) = text[offset..].find(query) {
                    let start = offset + pos;
                    let end = start + query.len();
                    if !opts.whole_word || is_whole_word(&text, start, end) {
                        results.push(SearchMatch {
                            block_index: b_idx,
                            byte_start: start,
                            byte_end: end,
                        });
                    }
                    offset = end.max(start + 1);
                }
            } else {
                // Karakter tabanlı güvenli Türkçe case-insensitive arama (`İ`->`i`, `I`->`ı`, sıfır panik!)
                let chars: Vec<(usize, char)> = text.char_indices().collect();
                if q_chars.is_empty() || chars.len() < q_chars.len() {
                    continue;
                }
                let lower_chars: Vec<char> = chars.iter().map(|(_, c)| lower_tr(*c)).collect();

                let mut ci = 0usize;
                while ci + q_chars.len() <= lower_chars.len() {
                    if lower_chars[ci..ci + q_chars.len()] == q_chars[..] {
                        let start = chars[ci].0;
                        let end = if ci + q_chars.len() < chars.len() {
                            chars[ci + q_chars.len()].0
                        } else {
                            text.len()
                        };
                        if !opts.whole_word || is_whole_word(&text, start, end) {
                            results.push(SearchMatch {
                                block_index: b_idx,
                                byte_start: start,
                                byte_end: end,
                            });
                        }
                        ci += q_chars.len();
                    } else {
                        ci += 1;
                    }
                }
            }
        }
        results
    }

    /// Tek bir eşleşmeyi yeni metinle değiştirir (paragraf içi kalın/italik/renk/köprü stillerini korur!).
    pub fn replace_match(&mut self, m: SearchMatch, replacement: &str) -> bool {
        let Some(p) = self.blocks.get_mut(m.block_index).and_then(|b| b.as_paragraph_mut()) else {
            return false;
        };
        let text = p.plain_text();
        if m.byte_end > text.len()
            || !text.is_char_boundary(m.byte_start)
            || !text.is_char_boundary(m.byte_end)
        {
            return false;
        }
        let mut updated = String::with_capacity(text.len() + replacement.len());
        updated.push_str(&text[..m.byte_start]);
        updated.push_str(replacement);
        updated.push_str(&text[m.byte_end..]);
        p.sync_plain_text_smart(updated);
        true
    }

    /// Paragraf, tablo hücresi, dipnot, sonnot ve üst/altbilgi dahil tüm belgedeki toplam eşleşme sayısını döndürür.
    pub fn count_all_matches(&self, query: &str, opts: &FindReplaceOptions) -> usize {
        if query.is_empty() {
            return 0;
        }
        let mut count = self.find_all(query, opts).len();
        for b in &self.blocks {
            if let Block::Table(t) = b {
                for row in &t.rows {
                    for cell in row {
                        if !cell.merged_hidden && !cell.text.is_empty() {
                            count += count_matches_in_str_tr(&cell.text, query, opts);
                        }
                    }
                }
            }
        }
        for f in &self.footnotes {
            count += count_matches_in_str_tr(&f.text, query, opts);
        }
        for e in &self.endnotes {
            count += count_matches_in_str_tr(&e.text, query, opts);
        }
        if !self.page_setup.header_text.is_empty() {
            count += count_matches_in_str_tr(&self.page_setup.header_text, query, opts);
        }
        if !self.page_setup.footer_text.is_empty() {
            count += count_matches_in_str_tr(&self.page_setup.footer_text, query, opts);
        }
        count
    }

    /// Belgedeki tüm eşleşmeleri (paragraflar, tablolar, dipnotlar, sonnotlar, üst/altbilgi)
    /// Türkçe `İ/i` ve `I/ı` duyarlılığıyla ve run biçimlerini koruyarak değiştirir.
    pub fn replace_all(
        &mut self,
        query: &str,
        replacement: &str,
        opts: &FindReplaceOptions,
    ) -> usize {
        if query.is_empty() {
            return 0;
        }
        let matches = self.find_all(query, opts);
        // 1. Paragraflarda sondan başa değiştir ki bayt indeksleri kaymasın ve run stilleri korunsun
        let mut count = 0usize;
        for m in matches.into_iter().rev() {
            if self.replace_match(m, replacement) {
                count += 1;
            }
        }
        // 2. Tablo hücreleri
        for b in &mut self.blocks {
            if let Block::Table(t) = b {
                for row in &mut t.rows {
                    for cell in row {
                        if !cell.merged_hidden && !cell.text.is_empty() {
                            let (next, n) = replace_in_str_tr(&cell.text, query, replacement, opts);
                            if n > 0 {
                                cell.text = next;
                                count += n;
                            }
                        }
                    }
                }
            }
        }
        // 3. Dipnotlar ve Sonnotlar
        for f in &mut self.footnotes {
            let (next, n) = replace_in_str_tr(&f.text, query, replacement, opts);
            if n > 0 {
                f.text = next;
                count += n;
            }
        }
        for e in &mut self.endnotes {
            let (next, n) = replace_in_str_tr(&e.text, query, replacement, opts);
            if n > 0 {
                e.text = next;
                count += n;
            }
        }
        // 4. Üstbilgi ve Altbilgi
        if !self.page_setup.header_text.is_empty() {
            let (next, n) =
                replace_in_str_tr(&self.page_setup.header_text, query, replacement, opts);
            if n > 0 {
                self.page_setup.header_text = next;
                count += n;
            }
        }
        if !self.page_setup.footer_text.is_empty() {
            let (next, n) =
                replace_in_str_tr(&self.page_setup.footer_text, query, replacement, opts);
            if n > 0 {
                self.page_setup.footer_text = next;
                count += n;
            }
        }
        count
    }

    /// Tüm belgeyi düz metin olarak dışa aktarır (pano ve `.txt` için).
    pub fn to_plain_text(&self) -> String {
        let mut out = String::new();
        for (i, block) in self.blocks.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            match block {
                Block::Paragraph(p) => out.push_str(&p.plain_text()),
                Block::PageBreak => out.push_str("\n--- Sayfa Sonu ---\n"),
                Block::HorizontalRule => out.push_str("----------------------------------------"),
                Block::Table(t) => {
                    for row in &t.rows {
                        let cells: Vec<&str> = row.iter().map(|c| c.text.as_str()).collect();
                        out.push_str(&cells.join("\t"));
                        out.push('\n');
                    }
                }
                Block::Image(im) => {
                    out.push_str(&format!("[Görsel: {}]", im.filename));
                    if !im.caption.is_empty() {
                        out.push_str(&format!(" — {}", im.caption));
                    }
                }
                Block::Callout(cb) => {
                    out.push_str(&format!("[{}] {}: {}", cb.kind.label_tr(), cb.title, cb.body));
                }
                Block::Chart(ch) => {
                    out.push_str(&format!("[Grafik: {} ({})]", ch.title, ch.kind.label_tr()));
                }
                Block::Equation(eq) => {
                    out.push_str(&format!("{} ({})", eq.pretty_unicode(), self.equation_number(i)));
                }
                Block::Shape(sh) => {
                    if sh.subtitle.trim().is_empty() {
                        out.push_str(&format!("[Şekil: {}] {}", sh.kind.label_tr(), sh.title));
                    } else {
                        out.push_str(&format!(
                            "[Şekil: {}] {} — {}",
                            sh.kind.label_tr(),
                            sh.title,
                            sh.subtitle
                        ));
                    }
                }
            }
        }
        if !self.endnotes.is_empty() {
            out.push_str("\n\nSONNOTLAR");
            for (ei, en) in self.endnotes.iter().enumerate() {
                out.push_str(&format!("\n[{}] {}", format_roman_lower(ei + 1), en.text));
            }
        }
        out
    }

    /// Dinamik üstbilgi / altbilgi alan tokenlarını çözümler:
    /// `{{SAYFA}}`, `{{TOPLAM_SAYFA}}`, `{{TARIH}}`, `{{BASLIK}}`, `{{YAZAR}}`, `{{DOSYA}}`
    /// (ve İngilizce takma adlar: `{{PAGE}}`, `{{TOTAL_PAGES}}`, `{{DATE}}`, `{{TITLE}}`, `{{AUTHOR}}`, `{{FILE}}`).
    pub fn resolve_header_footer_tokens(
        &self,
        template: &str,
        page_num: usize,
        total_pages: usize,
        file_name: Option<&str>,
    ) -> String {
        if !template.contains("{{") {
            return template.to_string();
        }
        let page_str = page_num.max(1).to_string();
        let total_str = total_pages.max(1).to_string();
        let date_str = current_date_dd_mm_yyyy_tr();
        let title_str = self.title.trim();
        let author_str = self.author.trim();
        let file_str = file_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(title_str);

        template
            .replace("{{SAYFA}}", &page_str)
            .replace("{{PAGE}}", &page_str)
            .replace("{{TOPLAM_SAYFA}}", &total_str)
            .replace("{{TOTAL_PAGES}}", &total_str)
            .replace("{{TARIH}}", &date_str)
            .replace("{{DATE}}", &date_str)
            .replace("{{BASLIK}}", title_str)
            .replace("{{TITLE}}", title_str)
            .replace("{{YAZAR}}", author_str)
            .replace("{{AUTHOR}}", author_str)
            .replace("{{DOSYA}}", file_str)
            .replace("{{FILE}}", file_str)
    }

    /// Şablonda zaten dinamik sayfa numarası tokenı (`{{SAYFA}}` / `{{PAGE}}`) geçip geçmediğini kontrol eder.
    pub fn template_has_page_token(template: &str) -> bool {
        template.contains("{{SAYFA}}") || template.contains("{{PAGE}}")
    }

    /// Belgedeki tipografi ve biçim kirliliğini denetler (Kod paragraflarına dokunmaz).
    pub fn audit_typography(&self) -> TypographyAuditReport {
        let mut rep = TypographyAuditReport::default();
        let mut empty_run = 0usize;

        for block in &self.blocks {
            match block {
                Block::Paragraph(p) => {
                    let has_attached_note = self.comments.iter().any(|c| c.paragraph_id == p.id)
                        || self.footnotes.iter().any(|f| f.paragraph_id == p.id)
                        || self.endnotes.iter().any(|e| e.paragraph_id == p.id);
                    let is_collapsible_empty = !has_attached_note
                        && p.plain_text().trim().is_empty()
                        && !p.page_break_before
                        && !p.column_break_before
                        && p.list_kind == ListKind::None
                        && p.style != ParagraphStyle::Code;
                    if is_collapsible_empty {
                        empty_run += 1;
                        if empty_run > 1 {
                            rep.consecutive_empty_paragraphs += 1;
                        }
                    } else {
                        empty_run = 0;
                    }

                    if p.style == ParagraphStyle::Code {
                        continue;
                    }
                    let text = p.plain_text();
                    if text.is_empty() {
                        continue;
                    }
                    // 1. Çoklu ardışık boşluk grupları
                    let mut in_spaces = 0usize;
                    for ch in text.chars() {
                        if ch == ' ' {
                            in_spaces += 1;
                            if in_spaces == 2 {
                                rep.multiple_spaces += 1;
                            }
                        } else {
                            in_spaces = 0;
                        }
                    }
                    // 2. Paragraf sonundaki gereksiz boşluk / sekme
                    if text.ends_with(' ') || text.ends_with('\t') {
                        rep.trailing_whitespace += 1;
                    }
                    // 3. Düz çift tırnaklar
                    rep.straight_quotes += text.chars().filter(|&c| c == '"').count();
                    // 4. Çift tire (--) ve üç nokta (...)
                    rep.dashes_and_ellipsis += count_dashes_and_ellipsis(&text);
                }
                _ => {
                    empty_run = 0;
                }
            }
        }
        rep
    }

    /// Seçilen tipografi temizleme kurallarını uygular (run stillerini korur) ve toplam düzeltme sayısını döndürür.
    pub fn clean_typography(&mut self, opts: &TypographyCleanOptions) -> usize {
        let mut total_fixes = 0usize;

        for block in &mut self.blocks {
            let Some(p) = block.as_paragraph_mut() else {
                continue;
            };
            if p.style == ParagraphStyle::Code {
                continue;
            }
            if p.runs.is_empty() {
                continue;
            }

            // Metin dönüşümlerini run sınırlarını ve zengin stilleri koruyarak uygula
            let mut prev_non_quote_char: Option<char> = None;
            let mut prev_was_space = false;
            let mut quote_open = false;

            for run in &mut p.runs {
                if run.text.is_empty() {
                    continue;
                }
                let chars: Vec<char> = run.text.chars().collect();
                let mut out = String::with_capacity(run.text.len());
                let mut i = 0usize;
                while i < chars.len() {
                    let ch = chars[i];

                    // Üç nokta (...) -> …
                    if opts.fix_dashes_and_ellipsis
                        && ch == '.'
                        && i + 2 < chars.len()
                        && chars[i + 1] == '.'
                        && chars[i + 2] == '.'
                    {
                        out.push('…');
                        total_fixes += 1;
                        prev_was_space = false;
                        prev_non_quote_char = Some('…');
                        i += 3;
                        continue;
                    }

                    // Çift tire (--) -> — (em-dash)
                    if opts.fix_dashes_and_ellipsis
                        && ch == '-'
                        && i + 1 < chars.len()
                        && chars[i + 1] == '-'
                    {
                        out.push('—');
                        total_fixes += 1;
                        prev_was_space = false;
                        prev_non_quote_char = Some('—');
                        i += 2;
                        continue;
                    }

                    // Düz çift tırnak (") -> Türkçe tipografik (“ / ”)
                    if opts.fix_straight_quotes && ch == '"' {
                        let open_by_context = match prev_non_quote_char {
                            None => true,
                            Some(pc) if pc.is_whitespace() || matches!(pc, '(' | '[' | '{' | '—' | '-' | '/') => true,
                            _ => false,
                        };
                        let use_open = if quote_open {
                            false
                        } else if open_by_context {
                            true
                        } else {
                            false
                        };
                        if use_open {
                            out.push('“');
                            quote_open = true;
                        } else {
                            out.push('”');
                            quote_open = false;
                        }
                        total_fixes += 1;
                        prev_was_space = false;
                        prev_non_quote_char = Some(if use_open { '“' } else { '”' });
                        i += 1;
                        continue;
                    }

                    // Çoklu ardışık boşluk ("  " -> " ")
                    if opts.fix_multiple_spaces && ch == ' ' {
                        if prev_was_space {
                            // Ek boşluğu atla; her ardışık blokta 1 kez say
                            while i + 1 < chars.len() && chars[i + 1] == ' ' {
                                i += 1;
                            }
                            total_fixes += 1;
                            i += 1;
                            continue;
                        } else {
                            out.push(' ');
                            prev_was_space = true;
                            prev_non_quote_char = Some(' ');
                            i += 1;
                            continue;
                        }
                    }

                    out.push(ch);
                    prev_was_space = ch == ' ';
                    prev_non_quote_char = Some(ch);
                    i += 1;
                }
                run.text = out;
            }

            // Paragraf sonundaki gereksiz boşluk / sekme
            if opts.fix_trailing_whitespace {
                let mut trimmed_any = false;
                for run in p.runs.iter_mut().rev() {
                    if run.text.is_empty() {
                        continue;
                    }
                    let new_len = run.text.trim_end_matches([' ', '\t']).len();
                    if new_len < run.text.len() {
                        run.text.truncate(new_len);
                        trimmed_any = true;
                    }
                    if !run.text.is_empty() {
                        break;
                    }
                }
                if trimmed_any {
                    total_fixes += 1;
                }
            }
            p.merge_adjacent_runs();
        }

        // Ardışık gereksiz boş paragrafları en fazla 1'e indirge (yorum/dipnot/sonnot taşıyanları koru,
        // yer işareti ve izlenen değişiklik indekslerini kaymasız eşle!).
        if opts.fix_consecutive_empty_paragraphs && self.blocks.len() > 1 {
            let mut kept: Vec<Block> = Vec::with_capacity(self.blocks.len());
            let mut old_to_new: Vec<Option<usize>> = Vec::with_capacity(self.blocks.len());
            let mut empty_run = 0usize;
            for block in self.blocks.drain(..) {
                let is_collapsible_empty = block
                    .as_paragraph()
                    .map(|p| {
                        let has_attached_note = self.comments.iter().any(|c| c.paragraph_id == p.id)
                            || self.footnotes.iter().any(|f| f.paragraph_id == p.id)
                            || self.endnotes.iter().any(|e| e.paragraph_id == p.id);
                        !has_attached_note
                            && p.plain_text().trim().is_empty()
                            && !p.page_break_before
                            && !p.column_break_before
                            && p.list_kind == ListKind::None
                            && p.style != ParagraphStyle::Code
                    })
                    .unwrap_or(false);
                if is_collapsible_empty {
                    empty_run += 1;
                    if empty_run > 1 {
                        total_fixes += 1;
                        old_to_new.push(None);
                        continue;
                    }
                } else {
                    empty_run = 0;
                }
                let new_idx = kept.len();
                old_to_new.push(Some(new_idx));
                kept.push(block);
            }
            self.blocks = kept;
            self.ensure_non_empty();
            let last_valid = self.blocks.len().saturating_sub(1);
            self.bookmarks.retain_mut(|bm| {
                if let Some(&Some(ni)) = old_to_new.get(bm.block_index) {
                    bm.block_index = ni;
                    true
                } else {
                    false
                }
            });
            for tc in &mut self.tracked_changes {
                if let Some(&Some(ni)) = old_to_new.get(tc.block_index) {
                    tc.block_index = ni;
                } else {
                    tc.block_index = tc.block_index.min(last_valid);
                }
            }
        }

        total_fixes
    }
}

fn count_dashes_and_ellipsis(text: &str) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let mut count = 0usize;
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '.' && i + 2 < chars.len() && chars[i + 1] == '.' && chars[i + 2] == '.' {
            count += 1;
            i += 3;
        } else if chars[i] == '-' && i + 1 < chars.len() && chars[i + 1] == '-' {
            count += 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    count
}

/// Dış bağımlılıksız güncel Türkiye (UTC+3) tarihi (`GG.AA.YYYY`).
pub fn current_date_dd_mm_yyyy_tr() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() + 3 * 3600)
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{:02}.{:02}.{:04}", d, m, year)
}

fn is_whole_word(text: &str, byte_start: usize, byte_end: usize) -> bool {
    let before_ok = if byte_start == 0 {
        true
    } else {
        text[..byte_start]
            .chars()
            .next_back()
            .map(|c| !c.is_alphanumeric() && c != '_')
            .unwrap_or(true)
    };
    let after_ok = if byte_end >= text.len() {
        true
    } else {
        text[byte_end..]
            .chars()
            .next()
            .map(|c| !c.is_alphanumeric() && c != '_')
            .unwrap_or(true)
    };
    before_ok && after_ok
}

fn find_ranges_in_str_tr(
    text: &str,
    query: &str,
    opts: &FindReplaceOptions,
) -> Vec<(usize, usize)> {
    if text.is_empty() || query.is_empty() {
        return Vec::new();
    }
    let mut ranges = Vec::new();
    if opts.match_case {
        let mut offset = 0usize;
        while let Some(pos) = text[offset..].find(query) {
            let start = offset + pos;
            let end = start + query.len();
            if !opts.whole_word || is_whole_word(text, start, end) {
                ranges.push((start, end));
            }
            offset = end.max(start + 1);
        }
    } else {
        let lower_tr = |c: char| -> char {
            if c == 'İ' {
                'i'
            } else if c == 'I' {
                'ı'
            } else {
                c.to_lowercase().next().unwrap_or(c)
            }
        };
        let q_chars: Vec<char> = query.chars().map(lower_tr).collect();
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        if q_chars.is_empty() || chars.len() < q_chars.len() {
            return ranges;
        }
        let lower_chars: Vec<char> = chars.iter().map(|(_, c)| lower_tr(*c)).collect();
        let mut ci = 0usize;
        while ci + q_chars.len() <= lower_chars.len() {
            if lower_chars[ci..ci + q_chars.len()] == q_chars[..] {
                let start = chars[ci].0;
                let end = if ci + q_chars.len() < chars.len() {
                    chars[ci + q_chars.len()].0
                } else {
                    text.len()
                };
                if !opts.whole_word || is_whole_word(text, start, end) {
                    ranges.push((start, end));
                }
                ci += q_chars.len();
            } else {
                ci += 1;
            }
        }
    }
    ranges
}

fn count_matches_in_str_tr(text: &str, query: &str, opts: &FindReplaceOptions) -> usize {
    find_ranges_in_str_tr(text, query, opts).len()
}

fn replace_in_str_tr(
    text: &str,
    query: &str,
    replacement: &str,
    opts: &FindReplaceOptions,
) -> (String, usize) {
    let ranges = find_ranges_in_str_tr(text, query, opts);
    if ranges.is_empty() {
        return (text.to_string(), 0);
    }
    let mut out = String::with_capacity(text.len() + ranges.len() * replacement.len());
    let mut last = 0usize;
    for &(s, e) in &ranges {
        out.push_str(&text[last..s]);
        out.push_str(replacement);
        last = e;
    }
    out.push_str(&text[last..]);
    (out, ranges.len())
}

/// Undo/Redo yığını için varsayılan toplam bellek bütçesi (128 MiB).
pub const MAX_UNDO_BYTES: usize = 128 * 1024 * 1024;

impl Document {
    /// Belgenin yaklaşık bellek ayak izini bayt cinsinden hesaplar; paylaşımlı `Arc<Vec<u8>>`
    /// görselleri verilen `seen_images` kümesiyle yalnızca 1 kez sayar.
    pub fn approx_memory_bytes(&self, seen_images: &mut HashSet<usize>) -> usize {
        let mut total = std::mem::size_of::<Document>()
            + self.title.len()
            + self.author.len()
            + self.subject.len()
            + self.keywords.len()
            + self.blocks.len() * std::mem::size_of::<Block>();
        for b in &self.blocks {
            match b {
                Block::Paragraph(p) => {
                    for r in &p.runs {
                        total += r.text.len() + r.style.font_family.len() + 64;
                    }
                }
                Block::Table(t) => {
                    total += t.caption.len() + 64;
                    for row in &t.rows {
                        for cell in row {
                            total += cell.text.len() + 48;
                        }
                    }
                }
                Block::Image(im) => {
                    total += im.filename.len() + im.caption.len() + 96;
                    let ptr = Arc::as_ptr(&im.bytes) as usize;
                    if seen_images.insert(ptr) {
                        total += im.bytes.len();
                    }
                }
                Block::Callout(cb) => total += cb.title.len() + cb.body.len() + 64,
                Block::Chart(ch) => {
                    total += ch.title.len()
                        + ch.caption.len()
                        + ch.categories.iter().map(|s| s.len() + 24).sum::<usize>()
                        + ch.values.len() * 8;
                }
                Block::Equation(eq) => total += eq.latex.len() + eq.label.len() + 48,
                Block::Shape(sh) => total += sh.title.len() + sh.subtitle.len() + 64,
                Block::PageBreak | Block::HorizontalRule => {}
            }
        }
        for f in &self.footnotes {
            total += f.text.len() + 32;
        }
        for e in &self.endnotes {
            total += e.text.len() + 32;
        }
        for c in &self.comments {
            total += c.author.len() + c.date.len() + c.text.len() + 48;
        }
        for tc in &self.tracked_changes {
            total += tc.author.len() + tc.before_text.len() + tc.after_text.len() + 64;
        }
        total
    }
}

/// Hafif, bellek bütçeli (`MAX_UNDO_BYTES`) belge Geri Al / Yinele (Undo / Redo) yığını.
#[derive(Clone, Debug)]
pub struct UndoHistory {
    undo_stack: Vec<Document>,
    redo_stack: Vec<Document>,
    undo_revs: Vec<u64>,
    redo_revs: Vec<u64>,
    cur_rev: u64,
    next_rev: u64,
    saved_rev: Option<u64>,
    max_depth: usize,
    max_bytes: usize,
}

impl Default for UndoHistory {
    fn default() -> Self {
        Self::new(80)
    }
}

impl UndoHistory {
    pub fn new(max_depth: usize) -> Self {
        Self::with_limits(max_depth, MAX_UNDO_BYTES)
    }

    pub fn with_limits(max_depth: usize, max_bytes: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            undo_revs: Vec::new(),
            redo_revs: Vec::new(),
            cur_rev: 0,
            next_rev: 1,
            saved_rev: Some(0),
            max_depth: max_depth.max(2),
            max_bytes: max_bytes.max(64 * 1024),
        }
    }

    /// Yığındaki tüm anlık görüntülerin toplam yaklaşık bellek boyutunu (paylaşımlı görseller tek sayılarak) döndürür.
    pub fn estimated_bytes(&self) -> usize {
        let mut seen = HashSet::new();
        let mut sum = 0usize;
        for d in self.undo_stack.iter().chain(self.redo_stack.iter()) {
            sum += d.approx_memory_bytes(&mut seen);
        }
        sum
    }

    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    fn enforce_budget(&mut self) {
        while self.undo_stack.len() > self.max_depth {
            self.undo_stack.remove(0);
            if !self.undo_revs.is_empty() {
                self.undo_revs.remove(0);
            }
        }
        while self.undo_stack.len() > 1 && self.estimated_bytes() > self.max_bytes {
            self.undo_stack.remove(0);
            if !self.undo_revs.is_empty() {
                self.undo_revs.remove(0);
            }
        }
    }

    /// Değişiklik öncesi belge anlık görüntüsünü kaydeder (görsel baytlarında derin `PartialEq` yapmaz!).
    pub fn push(&mut self, snapshot: Document) {
        self.undo_stack.push(snapshot);
        self.undo_revs.push(self.cur_rev);
        self.cur_rev = self.next_rev;
        self.next_rev = self.next_rev.wrapping_add(1).max(1);
        self.redo_stack.clear();
        self.redo_revs.clear();
        self.enforce_budget();
    }

    /// Mevcut düzenleme revizyonu kimliğini döndürür (önbellek geçersizleştirme için).
    pub fn current_rev(&self) -> u64 {
        self.cur_rev
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self, current: &Document) -> Option<Document> {
        let prev = self.undo_stack.pop()?;
        self.redo_stack.push(current.clone());
        self.redo_revs.push(self.cur_rev);
        self.cur_rev = self.undo_revs.pop().unwrap_or(0);
        Some(prev)
    }

    pub fn redo(&mut self, current: &Document) -> Option<Document> {
        let next = self.redo_stack.pop()?;
        self.undo_stack.push(current.clone());
        self.undo_revs.push(self.cur_rev);
        self.cur_rev = self.redo_revs.pop().unwrap_or(self.cur_rev);
        self.enforce_budget();
        Some(next)
    }

    pub fn mark_saved(&mut self) {
        self.saved_rev = Some(self.cur_rev);
    }

    pub fn invalidate_saved(&mut self) {
        self.saved_rev = None;
    }

    pub fn is_at_saved_state(&self) -> bool {
        self.saved_rev == Some(self.cur_rev)
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.undo_revs.clear();
        self.redo_revs.clear();
        self.cur_rev = 0;
        self.next_rev = 1;
        self.saved_rev = Some(0);
    }
}

/// Tasarım sekmesindeki 4 canlı Belge Stil Seti önayarı.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocumentStyleSet {
    AcademicClassic,
    ModernCorporate,
    MinimalistTechnical,
    MagazineEditorial,
}

impl DocumentStyleSet {
    pub const ALL: &'static [DocumentStyleSet] = &[
        Self::AcademicClassic,
        Self::ModernCorporate,
        Self::MinimalistTechnical,
        Self::MagazineEditorial,
    ];

    pub fn label_tr(self) -> &'static str {
        match self {
            Self::AcademicClassic => "Akademik Klasik",
            Self::ModernCorporate => "Modern Kurumsal",
            Self::MinimalistTechnical => "Minimalist Teknik",
            Self::MagazineEditorial => "Dergi Editoryal",
        }
    }

    pub fn heading_font(self) -> &'static str {
        match self {
            Self::AcademicClassic => "Times New Roman",
            Self::ModernCorporate => "Segoe UI",
            Self::MinimalistTechnical => "Aptos",
            Self::MagazineEditorial => "Georgia",
        }
    }

    pub fn body_font(self) -> &'static str {
        match self {
            Self::AcademicClassic => "Times New Roman",
            Self::ModernCorporate => "Calibri",
            Self::MinimalistTechnical => "Segoe UI",
            Self::MagazineEditorial => "Georgia",
        }
    }

    pub fn body_size(self) -> f32 {
        match self {
            Self::AcademicClassic => 12.0,
            Self::ModernCorporate => 11.0,
            Self::MinimalistTechnical => 10.5,
            Self::MagazineEditorial => 11.5,
        }
    }

    pub fn line_spacing(self) -> f32 {
        match self {
            Self::AcademicClassic => 1.5,
            Self::ModernCorporate => 1.15,
            Self::MinimalistTechnical => 1.1,
            Self::MagazineEditorial => 1.35,
        }
    }

    pub fn space_after_pt(self) -> f32 {
        match self {
            Self::AcademicClassic => 8.0,
            Self::ModernCorporate => 8.0,
            Self::MinimalistTechnical => 6.0,
            Self::MagazineEditorial => 10.0,
        }
    }

    pub fn accent_color(self) -> ColorRgb {
        match self {
            Self::AcademicClassic => ColorRgb::new(30, 58, 95),
            Self::ModernCorporate => ColorRgb::new(24, 90, 189),
            Self::MinimalistTechnical => ColorRgb::new(15, 118, 110),
            Self::MagazineEditorial => ColorRgb::new(146, 36, 62),
        }
    }
}

/// Pozitif tam sayıyı küçük harfli Roma rakamına çevirir (`1 -> "i"`, `4 -> "iv"`, `9 -> "ix"`).
pub fn format_roman_lower(mut n: usize) -> String {
    if n == 0 {
        return "i".to_string();
    }
    const MAP: &[(usize, &str)] = &[
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut out = String::new();
    for &(val, sym) in MAP {
        while n >= val {
            out.push_str(sym);
            n -= val;
        }
    }
    out
}

fn normalize_tr_heading(s: &str) -> String {
    s.trim()
        .replace('İ', "i")
        .replace('I', "ı")
        .to_lowercase()
        .replace("i\u{307}", "i")
}

fn is_caption_paragraph_text(trimmed: &str) -> bool {
    let low = normalize_tr_heading(trimmed);
    low.starts_with("şekil ")
        || low.starts_with("tablo ")
        || low.starts_with("figure ")
        || low.starts_with("table ")
}

fn detect_delimiter_for_lines(lines: &[&str]) -> Option<char> {
    const CANDIDATES: &[char] = &['\t', ';', '|', ','];
    let mut best: Option<(char, usize)> = None;
    for &ch in CANDIDATES {
        let mut total = 0usize;
        let mut all_have = true;
        for line in lines {
            let cnt = split_delimited_row(line, ch).len();
            if cnt < 2 {
                all_have = false;
                break;
            }
            total += cnt;
        }
        if all_have && total > 0 {
            if best.map(|(_, b)| total > b).unwrap_or(true) {
                best = Some((ch, total));
            }
        }
    }
    best.map(|(ch, _)| ch)
}

fn split_delimited_row(line: &str, delim: char) -> Vec<String> {
    let trimmed = if delim == '|' {
        line.trim().trim_start_matches('|').trim_end_matches('|')
    } else {
        line
    };
    trimmed
        .split(delim)
        .map(|cell| cell.trim().to_string())
        .collect()
}

/// Türkçe alfabe sırasına (`a b c ç d e f g ğ h ı i j k l m n o ö p r s ş t u ü v y z`) duyarlı sıralama anahtarı.
pub fn turkish_sort_key(s: &str) -> Vec<u32> {
    let mut key = Vec::with_capacity(s.len());
    for c in s.chars() {
        let lc = match c {
            'İ' => 'i',
            'I' => 'ı',
            'Ç' => 'ç',
            'Ğ' => 'ğ',
            'Ö' => 'ö',
            'Ş' => 'ş',
            'Ü' => 'ü',
            other => other.to_lowercase().next().unwrap_or(other),
        };
        let rank: u32 = match lc {
            'a' => 10,
            'b' => 11,
            'c' => 12,
            'ç' => 13,
            'd' => 14,
            'e' => 15,
            'f' => 16,
            'g' => 17,
            'ğ' => 18,
            'h' => 19,
            'ı' => 20,
            'i' => 21,
            'j' => 22,
            'k' => 23,
            'l' => 24,
            'm' => 25,
            'n' => 26,
            'o' => 27,
            'ö' => 28,
            'p' => 29,
            'q' => 30,
            'r' => 31,
            's' => 32,
            'ş' => 33,
            't' => 34,
            'u' => 35,
            'ü' => 36,
            'v' => 37,
            'w' => 38,
            'x' => 39,
            'y' => 40,
            'z' => 41,
            other => 100 + (other as u32),
        };
        key.push(rank);
    }
    key
}

/// Akıllı F9 Alan Güncelleme Şeridi için eskimiş dinamik alan raporu.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StaleFieldsReport {
    pub stale_toc: bool,
    pub stale_tof: bool,
    pub stale_lot: bool,
    pub stale_cross_refs: usize,
}

impl StaleFieldsReport {
    pub fn any(&self) -> bool {
        self.stale_toc || self.stale_tof || self.stale_lot || self.stale_cross_refs > 0
    }

    pub fn summary_tr(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.stale_toc {
            parts.push("İçindekiler".to_string());
        }
        if self.stale_tof {
            parts.push("Şekiller/Tablolar Dizini".to_string());
        }
        if self.stale_lot {
            parts.push("Tablolar Listesi".to_string());
        }
        if self.stale_cross_refs > 0 {
            parts.push(format!("{} Çapraz Başvuru", self.stale_cross_refs));
        }
        parts.join(", ")
    }
}

/// APA 7 / YÖK / TR Dizin kuralları gereği bölüm numarası almayan özel akademik başlıklar.
fn is_unnumbered_academic_heading(title: &str) -> bool {
    let norm = normalize_tr_heading(title);
    matches!(
        norm.as_str(),
        "öz"
            | "özet"
            | "abstract"
            | "içindekiler"
            | "tablolar listesi"
            | "şekiller listesi"
            | "şekiller ve tablolar dizini"
            | "kaynakça"
            | "references"
            | "ekler"
    )
}
