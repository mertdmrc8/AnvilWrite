//! AnvilWrite belge modeli: Run-bazlı paragraflar, bloklar, arama/değiştirme, istatistik ve Geri Al/Yinele.

use serde::{Deserialize, Serialize};

use crate::page::PageSetup;
use crate::style::{
    transform_text_tr, Alignment, CaseTransform, ColorRgb, ListKind, ParagraphStyle, TextStyle,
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

    /// Paragraf metnini tek parça günceller; mevcut baskın run stilini korur.
    pub fn set_plain_text_preserving_style(&mut self, new_text: String) {
        let base_style = self
            .runs
            .first()
            .map(|r| r.style.clone())
            .unwrap_or_default();
        if self.runs.len() == 1 {
            self.runs[0].text = new_text;
        } else {
            // Çoklu run varsa ve uzunluk değiştiyse ilk run stilini koruyarak birleştir
            let current = self.plain_text();
            if current == new_text {
                return;
            }
            self.runs.clear();
            self.runs.push(TextRun::new(new_text, base_style));
        }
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
        let mut merged: Vec<TextRun> = Vec::with_capacity(self.runs.len());
        for run in self.runs.drain(..) {
            if run.text.is_empty() && !merged.is_empty() {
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
            merged.push(TextRun::plain(""));
        }
        self.runs = merged;
    }

    /// Named paragraf stilini uygular (Başlık 1–4, Normal, Alıntı, Kod vb.).
    pub fn apply_paragraph_style(&mut self, style: ParagraphStyle, default_font: &str) {
        self.style = style;
        self.space_before_pt = style.default_space_before_pt();
        self.space_after_pt = style.default_space_after_pt();
        self.shading = match style {
            ParagraphStyle::Code => Some(ColorRgb::new(244, 246, 249)),
            ParagraphStyle::Quote => Some(ColorRgb::new(248, 250, 253)),
            _ => None,
        };
        let font = match style {
            ParagraphStyle::Code => "Consolas".to_string(),
            _ => default_font.to_string(),
        };
        let sz = style.default_font_size();
        let bold = style.default_bold();
        let italic = style.default_italic();
        let color = style.default_color();
        self.apply_style_all(|st| {
            st.font_family = font.clone();
            st.font_size = sz;
            st.bold = bold;
            st.italic = italic;
            st.color = color;
        });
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
        // Çoklu run'larda cümle/kelime sınırlarının bozulmaması için bütün metni dönüştürüp run uzunluklarına göre böl
        let full = self.plain_text();
        let transformed: Vec<char> = transform_text_tr(&full, mode).chars().collect();
        let mut idx = 0usize;
        for run in &mut self.runs {
            let n = run.text.chars().count();
            let end = (idx + n).min(transformed.len());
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

    pub fn is_empty(&self) -> bool {
        self.runs.iter().all(|r| r.text.is_empty())
    }
}

/// Belge gövdesindeki üst düzey blok öğeleri.
/// Faz 2'de `Table` ve `Image` varyantları doğrudan buraya eklenecektir.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Block {
    Paragraph(Paragraph),
    PageBreak,
    HorizontalRule,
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
}

/// Gezinti bölmesi (Navigation Pane) ve İçindekiler için başlık özeti.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeadingOutlineItem {
    pub block_index: usize,
    pub paragraph_id: u64,
    pub level: u8,
    pub text: String,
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
            next_id: 2,
        }
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        id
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
        if p_style != ParagraphStyle::Normal {
            p.apply_paragraph_style(p_style, &self.default_font);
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
        insert_at
    }

    /// `idx` konumundaki bloğu güvenle siler; belge asla boş kalmaz.
    pub fn remove_block(&mut self, idx: usize) -> usize {
        if self.blocks.len() <= 1 {
            if let Some(p) = self.blocks.get_mut(0).and_then(|b| b.as_paragraph_mut()) {
                p.set_plain_text_preserving_style(String::new());
            }
            return 0;
        }
        if idx < self.blocks.len() {
            self.blocks.remove(idx);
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
        if let Some(prev) = self.blocks[idx - 1].as_paragraph_mut() {
            for run in removed.runs {
                if !run.text.is_empty() {
                    prev.runs.push(run);
                }
            }
            prev.merge_adjacent_runs();
        }
        Some(idx - 1)
    }

    /// Belirli indeksin sonrasına sayfa sonu ekler.
    pub fn insert_page_break_after(&mut self, after_idx: usize) -> usize {
        let insert_at = (after_idx + 1).min(self.blocks.len());
        self.blocks.insert(insert_at, Block::PageBreak);
        let p_idx = self.insert_paragraph_after(insert_at, false);
        p_idx
    }

    /// Belirli indeksin sonrasına yatay çizgi ekler.
    pub fn insert_horizontal_rule_after(&mut self, after_idx: usize) -> usize {
        let insert_at = (after_idx + 1).min(self.blocks.len());
        self.blocks.insert(insert_at, Block::HorizontalRule);
        self.insert_paragraph_after(insert_at, false)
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

    /// Gezinti bölmesi ve İçindekiler için tüm başlıkları (Heading 1–4) toplar.
    pub fn heading_outline(&self) -> Vec<HeadingOutlineItem> {
        let mut items = Vec::new();
        for (idx, block) in self.blocks.iter().enumerate() {
            if let Block::Paragraph(p) = block {
                if let Some(level) = p.style.heading_level() {
                    let txt = p.plain_text();
                    let label = if txt.trim().is_empty() {
                        format!("({})", p.style.label_tr())
                    } else {
                        txt.trim().to_string()
                    };
                    items.push(HeadingOutlineItem {
                        block_index: idx,
                        paragraph_id: p.id,
                        level,
                        text: label,
                    });
                }
            }
        }
        items
    }

    /// Tüm belge istatistiklerini ve tahmini sayfa / okuma süresini hesaplar.
    pub fn compute_stats(&self) -> DocumentStats {
        let mut stats = DocumentStats {
            blocks: self.blocks.len(),
            ..DocumentStats::default()
        };

        let (_, page_h_px) = self.page_setup.dimensions_px();
        let (ml, mr, mt, mb) = self.page_setup.margins_px();
        let (page_w_px, _) = self.page_setup.dimensions_px();
        let usable_w = (page_w_px - ml - mr).max(160.0);
        let usable_h = (page_h_px - mt - mb).max(200.0);

        let mut pages = 1usize;
        let mut y_acc = 0.0f32;

        for block in &self.blocks {
            match block {
                Block::PageBreak => {
                    pages += 1;
                    y_acc = 0.0;
                }
                Block::HorizontalRule => {
                    y_acc += 18.0;
                }
                Block::Paragraph(p) => {
                    if p.page_break_before && y_acc > 1.0 {
                        pages += 1;
                        y_acc = 0.0;
                    }
                    stats.paragraphs += 1;
                    let chars = p.char_count();
                    if chars > 0 {
                        stats.non_empty_paragraphs += 1;
                    }
                    stats.words += p.word_count();
                    stats.chars_with_spaces += chars;
                    stats.chars_no_spaces += p.char_count_no_spaces();

                    let font_px = p
                        .runs
                        .iter()
                        .map(|r| r.style.font_size)
                        .fold(self.default_font_size, f32::max)
                        * (96.0 / 72.0);
                    let chars_per_line =
                        ((usable_w - p.indent_left_pt * 1.33).max(80.0) / (font_px * 0.52)).max(8.0);
                    let lines = ((chars.max(1) as f32) / chars_per_line).ceil().max(1.0);
                    let block_h = (p.space_before_pt + p.space_after_pt) * 1.33
                        + lines * font_px * p.line_spacing.max(1.0);

                    if y_acc > 1.0 && y_acc + block_h > usable_h {
                        pages += 1;
                        y_acc = block_h;
                    } else {
                        y_acc += block_h;
                    }
                }
            }
        }

        stats.estimated_pages = pages.max(1);
        // Ortalama okuma hızı: 200 kelime/dakika
        stats.reading_time_secs = if stats.words == 0 {
            0
        } else {
            ((stats.words as f64 / 200.0) * 60.0).ceil() as usize
        };
        stats
    }

    /// Belgede eşleşen tüm konumları arar (büyük/küçük harf ve tam sözcük duyarlılığı destekli).
    pub fn find_all(&self, query: &str, opts: &FindReplaceOptions) -> Vec<SearchMatch> {
        if query.is_empty() {
            return Vec::new();
        }
        let mut results = Vec::new();
        let needle_lower = if opts.match_case {
            String::new()
        } else {
            query.to_lowercase()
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
                    offset = start + query.chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                }
            } else {
                // Karakter tabanlı güvenli case-insensitive arama (Türkçe `İ`/`ı` bayt uzunluğu farklılıklarında panik yok!)
                let chars: Vec<(usize, char)> = text.char_indices().collect();
                let q_chars: Vec<char> = needle_lower.chars().collect();
                if q_chars.is_empty() || chars.len() < q_chars.len() {
                    continue;
                }
                let lower_chars: Vec<char> = chars
                    .iter()
                    .map(|(_, c)| {
                        if *c == 'İ' {
                            'i'
                        } else if *c == 'I' {
                            'ı'
                        } else {
                            c.to_lowercase().next().unwrap_or(*c)
                        }
                    })
                    .collect();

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

    /// Tek bir eşleşmeyi yeni metinle değiştirir.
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
        p.set_plain_text_preserving_style(updated);
        true
    }

    /// Belgedeki tüm eşleşmeleri değiştirir ve kaç değişiklik yapıldığını döndürür.
    pub fn replace_all(
        &mut self,
        query: &str,
        replacement: &str,
        opts: &FindReplaceOptions,
    ) -> usize {
        let matches = self.find_all(query, opts);
        if matches.is_empty() {
            return 0;
        }
        // Sondan başa değiştir ki bayt indeksleri kaymasın
        let mut count = 0usize;
        for m in matches.into_iter().rev() {
            if self.replace_match(m, replacement) {
                count += 1;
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
            }
        }
        out
    }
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

/// Hafif, yüksek kapasiteli belge Geri Al / Yinele (Undo / Redo) yığını.
#[derive(Clone, Debug)]
pub struct UndoHistory {
    undo_stack: Vec<Document>,
    redo_stack: Vec<Document>,
    max_depth: usize,
}

impl Default for UndoHistory {
    fn default() -> Self {
        Self::new(80)
    }
}

impl UndoHistory {
    pub fn new(max_depth: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_depth: max_depth.max(10),
        }
    }

    /// Değişiklik öncesi belge anlık görüntüsünü kaydeder.
    pub fn push(&mut self, snapshot: Document) {
        if self.undo_stack.last() == Some(&snapshot) {
            return;
        }
        if self.undo_stack.len() >= self.max_depth {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(snapshot);
        self.redo_stack.clear();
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
        Some(prev)
    }

    pub fn redo(&mut self, current: &Document) -> Option<Document> {
        let next = self.redo_stack.pop()?;
        self.undo_stack.push(current.clone());
        Some(next)
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}
