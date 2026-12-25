//! Saf Rust Windows TrueType (.ttf) yazı tipi çözümleyici, alt-kümeleyici (subsetter),
//! FlateDecode sıkıştırıcı ve ISO 32000-1 `/ToUnicode` CMap üretici.
//!
//! PDF dışa aktarımda gerçek sistem TrueType fontlarını (Calibri, Times New Roman, Segoe UI,
//! Arial, Georgia, Cambria, Consolas vb.) yalnızca kullanılan WinAnsi + Türkçe glifleri
//! (`ĞğİıŞşÇçÖöÜü` + bileşik aksan parçaları) koruyarak gömer ve kesin `ttf-parser`
//! metriklerini (`/Widths [0..255]`, `Ascent`, `Descent`, `FontBBox`, `CapHeight`) üretir.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use flate2::write::ZlibEncoder;
use flate2::Compression;

/// PDF'e gömülmeye hazır alt-kümelenmiş tek bir TrueType font varyantı (Regular/Bold/Italic/BoldItalic).
pub struct EmbeddedTtfVariant {
    /// PDF `/BaseFont` adı (ör. `ANVLWR+Calibri`, `ANVLWR+Calibri-Bold`).
    pub base_font: String,
    /// FlateDecode ile sıkıştırılmış alt-kümelenmiş `.ttf` baytları (`/FontFile2`).
    pub compressed_ttf: Vec<u8>,
    /// Sıkıştırılmamış alt-kümelenmiş `.ttf` uzunluğu (`/Length1`).
    pub uncompressed_len: usize,
    /// 0..=255 bayt kodları için 1000-unit ölçekli glif genişlikleri (`/Widths`).
    pub widths_256: [u16; 256],
    /// Font tanımlayıcı metrikleri (1000-unit ölçeğinde).
    pub ascent: i32,
    pub descent: i32,
    pub cap_height: i32,
    pub bbox: [i32; 4],
    pub italic_angle: i32,
    pub flags: u32,
    pub stem_v: i32,
}

/// 4 varyantlı (Regular `/F1`, Bold `/F2`, Italic `/F3`, BoldItalic `/F4`) gömülü TrueType font ailesi.
pub struct EmbeddedTtfFamily {
    pub regular: EmbeddedTtfVariant,
    pub bold: EmbeddedTtfVariant,
    pub italic: EmbeddedTtfVariant,
    pub bold_italic: EmbeddedTtfVariant,
    pub to_unicode_cmap: String,
}

impl EmbeddedTtfFamily {
    /// Belirli bir varyant (`0=F1, 1=F2, 2=F3, 3=F4`) için metnin kesin genişliğini (pt) ölçer.
    pub fn measure_text_pt(&self, variant_idx: usize, encoded_bytes: &[u8], font_size: f32) -> f32 {
        let v = match variant_idx {
            1 => &self.bold,
            2 => &self.italic,
            3 => &self.bold_italic,
            _ => &self.regular,
        };
        let total_units: u32 = encoded_bytes
            .iter()
            .map(|&b| v.widths_256[b as usize] as u32)
            .sum();
        (total_units as f32 / 1000.0) * font_size
    }
}

/// WinAnsi + Türkçe özel `Differences` (Obj 3) kodlamasında bayt -> Unicode karakter eşlemesi.
pub fn winansi_turkish_byte_to_char(byte: u8) -> Option<char> {
    match byte {
        0x20..=0x7E => Some(byte as char),
        0x80 => Some('€'),
        129 => Some('Ğ'),
        0x82 => Some('‚'),
        0x83 => Some('ƒ'),
        0x84 => Some('„'),
        0x85 => Some('…'),
        0x86 => Some('†'),
        0x87 => Some('‡'),
        0x88 => Some('ˆ'),
        0x89 => Some('‰'),
        0x8A => Some('Š'),
        0x8B => Some('‹'),
        0x8C => Some('Œ'),
        141 => Some('ğ'),
        0x8E => Some('Ž'),
        143 => Some('Ş'),
        144 => Some('ş'),
        0x91 => Some('‘'),
        0x92 => Some('’'),
        0x93 => Some('“'),
        0x94 => Some('”'),
        0x95 => Some('•'),
        0x96 => Some('–'),
        0x97 => Some('—'),
        0x98 => Some('˜'),
        0x99 => Some('™'),
        0x9A => Some('š'),
        0x9B => Some('›'),
        0x9C => Some('œ'),
        157 => Some('İ'),
        0x9E => Some('ž'),
        0x9F => Some('Ÿ'),
        173 => Some('ı'),
        0xA0..=0xFF => char::from_u32(byte as u32),
        _ => None,
    }
}

/// Belge yazı tipi ailesi adına göre Windows `C:\Windows\Fonts` altından 4 varyantlı alt-kümelenmiş TTF yükler
/// ve süreç içi önbellekte saklar (ardışık PDF dışa aktarımlarında sıfır disk/CPU yükü!).
pub fn load_embedded_ttf_family(family_name: &str) -> Option<Arc<EmbeddedTtfFamily>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<Arc<EmbeddedTtfFamily>>>>> =
        OnceLock::new();
    let key = family_name.trim().to_ascii_lowercase();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(hit) = guard.get(&key) {
            return hit.clone();
        }
    }
    let loaded = load_embedded_ttf_family_uncached(family_name).map(Arc::new);
    if let Ok(mut guard) = cache.lock() {
        if guard.len() < 32 {
            guard.insert(key, loaded.clone());
        }
    }
    loaded
}

fn load_embedded_ttf_family_uncached(family_name: &str) -> Option<EmbeddedTtfFamily> {
    let fonts_dir = resolve_windows_fonts_dir()?;
    let candidates = family_font_candidates(family_name);

    for (pdf_name, reg_f, bold_f, ital_f, bi_f) in candidates {
        let reg_path = fonts_dir.join(reg_f);
        if !reg_path.is_file() {
            continue;
        }
        let Ok(reg_bytes) = std::fs::read(&reg_path) else {
            continue;
        };
        let Some(regular) = build_subset_variant(&reg_bytes, &format!("ANVLWR+{}", pdf_name), false, false) else {
            continue;
        };
        let bold = std::fs::read(fonts_dir.join(bold_f))
            .ok()
            .and_then(|b| build_subset_variant(&b, &format!("ANVLWB+{}-Bold", pdf_name), true, false))
            .or_else(|| build_subset_variant(&reg_bytes, &format!("ANVLWB+{}-Bold", pdf_name), true, false))?;
        let italic = std::fs::read(fonts_dir.join(ital_f))
            .ok()
            .and_then(|b| build_subset_variant(&b, &format!("ANVLWI+{}-Italic", pdf_name), false, true))
            .or_else(|| build_subset_variant(&reg_bytes, &format!("ANVLWI+{}-Italic", pdf_name), false, true))?;
        let bold_italic = std::fs::read(fonts_dir.join(bi_f))
            .ok()
            .and_then(|b| build_subset_variant(&b, &format!("ANVLWZ+{}-BoldItalic", pdf_name), true, true))
            .or_else(|| build_subset_variant(&reg_bytes, &format!("ANVLWZ+{}-BoldItalic", pdf_name), true, true))?;

        return Some(EmbeddedTtfFamily {
            regular,
            bold,
            italic,
            bold_italic,
            to_unicode_cmap: build_to_unicode_cmap(),
        });
    }
    None
}

fn resolve_windows_fonts_dir() -> Option<PathBuf> {
    if let Ok(windir) = std::env::var("WINDIR") {
        let p = Path::new(&windir).join("Fonts");
        if p.is_dir() {
            return Some(p);
        }
    }
    let fallback = PathBuf::from(r"C:\Windows\Fonts");
    if fallback.is_dir() {
        Some(fallback)
    } else {
        None
    }
}

fn family_font_candidates(
    family_name: &str,
) -> Vec<(&'static str, &'static str, &'static str, &'static str, &'static str)> {
    let low = family_name.trim().to_ascii_lowercase();
    let mut list = Vec::with_capacity(6);
    if low.contains("times") {
        list.push(("TimesNewRoman", "times.ttf", "timesbd.ttf", "timesi.ttf", "timesbi.ttf"));
    } else if low.contains("georgia") {
        list.push(("Georgia", "georgia.ttf", "georgiab.ttf", "georgiai.ttf", "georgiaz.ttf"));
    } else if low.contains("segoe") {
        list.push(("SegoeUI", "segoeui.ttf", "segoeuib.ttf", "segoeuii.ttf", "segoeuiz.ttf"));
    } else if low.contains("arial") || low.contains("helvetica") {
        list.push(("Arial", "arial.ttf", "arialbd.ttf", "ariali.ttf", "arialbi.ttf"));
    } else if low.contains("consolas") || low.contains("courier") {
        list.push(("Consolas", "consola.ttf", "consolab.ttf", "consolai.ttf", "consolaz.ttf"));
    } else if low.contains("verdana") {
        list.push(("Verdana", "verdana.ttf", "verdanab.ttf", "verdanai.ttf", "verdanaz.ttf"));
    } else if low.contains("tahoma") {
        list.push(("Tahoma", "tahoma.ttf", "tahomabd.ttf", "tahoma.ttf", "tahomabd.ttf"));
    } else {
        list.push(("Calibri", "calibri.ttf", "calibrib.ttf", "calibrii.ttf", "calibriz.ttf"));
    }
    // Evrensel Windows TrueType yedekleri (yüklü olmayan fontlar için)
    list.push(("Calibri", "calibri.ttf", "calibrib.ttf", "calibrii.ttf", "calibriz.ttf"));
    list.push(("Arial", "arial.ttf", "arialbd.ttf", "ariali.ttf", "arialbi.ttf"));
    list.push(("SegoeUI", "segoeui.ttf", "segoeuib.ttf", "segoeuii.ttf", "segoeuiz.ttf"));
    list.push(("TimesNewRoman", "times.ttf", "timesbd.ttf", "timesi.ttf", "timesbi.ttf"));
    list
}

fn build_to_unicode_cmap() -> String {
    let mut entries: Vec<(u8, u16)> = Vec::with_capacity(224);
    for b in 0x20u8..=0xFFu8 {
        if let Some(ch) = winansi_turkish_byte_to_char(b) {
            let cp = ch as u32;
            if cp <= 0xFFFF {
                entries.push((b, cp as u16));
            }
        }
    }
    let mut s = String::with_capacity(4096);
    s.push_str("/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n");
    s.push_str("/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n");
    s.push_str("/CMapName /AnvilWrite-Turkish-UCS def\n/CMapType 2 def\n");
    s.push_str("1 begincodespacerange\n<00> <FF>\nendcodespacerange\n");
    for chunk in entries.chunks(100) {
        s.push_str(&format!("{} beginbfchar\n", chunk.len()));
        for &(b, u) in chunk {
            s.push_str(&format!("<{:02X}> <{:04X}>\n", b, u));
        }
        s.push_str("endbfchar\n");
    }
    s.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    s
}

/// TrueType fontu `ttf-parser` ile okuyup yalnızca WinAnsi+Türkçe gliflerini (ve bileşik bileşenlerini)
/// koruyan alt-kümelenmiş `.ttf` baytları + FlateDecode akışı + kesin `/Widths` üretir.
fn build_subset_variant(
    raw_ttf: &[u8],
    base_font: &str,
    is_bold: bool,
    is_italic: bool,
) -> Option<EmbeddedTtfVariant> {
    let face = ttf_parser::Face::parse(raw_ttf, 0).ok()?;
    let upem = face.units_per_em().max(1) as f32;
    let scale = |v: i32| -> i32 { ((v as f32 * 1000.0) / upem).round() as i32 };

    let mut widths_256 = [500u16; 256];
    let mut used_gids: BTreeSet<u16> = BTreeSet::new();
    used_gids.insert(0); // `.notdef` her zaman zorunludur

    let space_w = face
        .glyph_index(' ')
        .and_then(|g| face.glyph_hor_advance(g))
        .map(|a| scale(a as i32).clamp(150, 1500) as u16)
        .unwrap_or(278);
    widths_256.fill(space_w);

    for b in 0x20u8..=0xFFu8 {
        if let Some(ch) = winansi_turkish_byte_to_char(b) {
            if let Some(gid) = face.glyph_index(ch) {
                used_gids.insert(gid.0);
                if let Some(adv) = face.glyph_hor_advance(gid) {
                    widths_256[b as usize] = scale(adv as i32).clamp(0, 2500) as u16;
                }
            }
        }
    }

    let subset_bytes = subset_truetype_glyf(raw_ttf, &used_gids)?;
    let uncompressed_len = subset_bytes.len();
    let mut enc = ZlibEncoder::new(Vec::with_capacity(uncompressed_len / 2), Compression::fast());
    enc.write_all(&subset_bytes).ok()?;
    let compressed_ttf = enc.finish().ok()?;

    let gb = face.global_bounding_box();
    let ascent = scale(face.ascender() as i32);
    let descent = scale(face.descender() as i32);
    let cap_height = face
        .capital_height()
        .map(|h| scale(h as i32))
        .unwrap_or((ascent as f32 * 0.72).round() as i32);
    let bbox = [
        scale(gb.x_min as i32),
        scale(gb.y_min as i32),
        scale(gb.x_max as i32),
        scale(gb.y_max as i32),
    ];
    let italic_angle = if is_italic { -12 } else { 0 };
    // PDF FontDescriptor Flags: Nonsymbolic (32) + Italic (64)
    let flags = 32u32 | if is_italic { 64 } else { 0 };
    let stem_v = if is_bold { 140 } else { 80 };

    Some(EmbeddedTtfVariant {
        base_font: base_font.to_string(),
        compressed_ttf,
        uncompressed_len,
        widths_256,
        ascent,
        descent,
        cap_height,
        bbox,
        italic_angle,
        flags,
        stem_v,
    })
}

/// Saf Rust TrueType alt-kümeleyici (GID indekslerini koruyarak kullanılmayan `glyf` konturlarını
/// sıfırlar, bileşik glif bileşenlerini özyinelemeli ekler ve 32-bit `loca` + SFNT sağlama
/// toplamlarını ISO/IEC 14496-22 standardına tam uygun biçimde yeniden yazar).
pub fn subset_truetype_glyf(raw: &[u8], initial_gids: &BTreeSet<u16>) -> Option<Vec<u8>> {
    if raw.len() < 12 {
        return None;
    }
    let sfnt_ver = read_u32_be(raw, 0)?;
    // Yalnızca TrueType outline (`0x00010000` veya `true`) desteklenir; CFF/OTF (`OTTO`) atlanır
    if sfnt_ver != 0x0001_0000 && sfnt_ver != 0x7472_7565 {
        return None;
    }
    let num_tables = read_u16_be(raw, 4)? as usize;
    if num_tables == 0 || num_tables > 64 || raw.len() < 12 + num_tables * 16 {
        return None;
    }

    let mut tables: BTreeMap<[u8; 4], &[u8]> = BTreeMap::new();
    for t in 0..num_tables {
        let off = 12 + t * 16;
        let tag: [u8; 4] = raw[off..off + 4].try_into().ok()?;
        let t_off = read_u32_be(raw, off + 8)? as usize;
        let t_len = read_u32_be(raw, off + 12)? as usize;
        if t_off.checked_add(t_len)? > raw.len() {
            return None;
        }
        tables.insert(tag, &raw[t_off..t_off + t_len]);
    }

    let head = *tables.get(b"head")?;
    let maxp = *tables.get(b"maxp")?;
    let loca = *tables.get(b"loca")?;
    let glyf = *tables.get(b"glyf")?;
    if head.len() < 54
        || maxp.len() < 6
        || !tables.contains_key(b"cmap")
        || !tables.contains_key(b"hhea")
        || !tables.contains_key(b"hmtx")
    {
        return None;
    }
    let index_to_loc_fmt = read_i16_be(head, 50)?;
    let num_glyphs = read_u16_be(maxp, 4)? as usize;
    if num_glyphs == 0 {
        return None;
    }

    // Orijinal glif aralıklarını oku (`loca` kısa=16-bit/2 veya uzun=32-bit)
    let mut orig_offsets = Vec::with_capacity(num_glyphs + 1);
    match index_to_loc_fmt {
        0 => {
            if loca.len() < (num_glyphs + 1) * 2 {
                return None;
            }
            for i in 0..=num_glyphs {
                orig_offsets.push((read_u16_be(loca, i * 2)? as usize) * 2);
            }
        }
        1 => {
            if loca.len() < (num_glyphs + 1) * 4 {
                return None;
            }
            for i in 0..=num_glyphs {
                orig_offsets.push(read_u32_be(loca, i * 4)? as usize);
            }
        }
        _ => return None,
    }

    // Bileşik gliflerin (ör. Ğ = G + breve, Ş = S + cedilla, İ = I + dotaccent) alt bileşenlerini ekle!
    let mut keep_gids = initial_gids.clone();
    let mut queue: Vec<u16> = keep_gids.iter().copied().collect();
    while let Some(gid) = queue.pop() {
        let g = gid as usize;
        if g >= num_glyphs {
            continue;
        }
        let s = orig_offsets[g];
        let e = orig_offsets[g + 1];
        if e <= s || e > glyf.len() || e - s < 10 {
            continue;
        }
        let n_contours = read_i16_be(glyf, s)?;
        if n_contours < 0 {
            // Composite glyph: her bileşen bayrak (u16) + component_gid (u16) + argümanlar içerir
            let mut pos = s + 10;
            loop {
                if pos + 4 > e {
                    break;
                }
                let flags = read_u16_be(glyf, pos)?;
                let comp_gid = read_u16_be(glyf, pos + 2)?;
                pos += 4;
                if keep_gids.insert(comp_gid) {
                    queue.push(comp_gid);
                }
                // ARG_1_AND_2_ARE_WORDS (0x0001)
                pos += if (flags & 0x0001) != 0 { 4 } else { 2 };
                // WE_HAVE_A_SCALE (0x0008), WE_HAVE_AN_X_AND_Y_SCALE (0x0040), WE_HAVE_A_TWO_BY_TWO (0x0080)
                if (flags & 0x0008) != 0 {
                    pos += 2;
                } else if (flags & 0x0040) != 0 {
                    pos += 4;
                } else if (flags & 0x0080) != 0 {
                    pos += 8;
                }
                // MORE_COMPONENTS (0x0020)
                if (flags & 0x0020) == 0 {
                    break;
                }
            }
        }
    }

    // Yeni sıkı `glyf` ve 32-bit `loca` tablolarını inşa et
    let mut new_glyf: Vec<u8> = Vec::with_capacity(32 * 1024);
    let mut new_loca: Vec<u8> = Vec::with_capacity((num_glyphs + 1) * 4);
    for g in 0..num_glyphs {
        let cur_off = new_glyf.len() as u32;
        new_loca.extend_from_slice(&cur_off.to_be_bytes());
        if keep_gids.contains(&(g as u16)) {
            let s = orig_offsets[g];
            let e = orig_offsets[g + 1];
            if e > s && e <= glyf.len() {
                new_glyf.extend_from_slice(&glyf[s..e]);
                while new_glyf.len() % 4 != 0 {
                    new_glyf.push(0);
                }
            }
        }
    }
    let end_off = new_glyf.len() as u32;
    new_loca.extend_from_slice(&end_off.to_be_bytes());
    if new_glyf.is_empty() {
        new_glyf.extend_from_slice(&[0u8; 4]);
    }

    // `head` tablosunda `indexToLocFormat = 1` (32-bit loca) yap ve `checkSumAdjustment = 0` temizle
    let mut new_head = head.to_vec();
    new_head[8..12].copy_from_slice(&[0u8; 4]);
    new_head[50..52].copy_from_slice(&1i16.to_be_bytes());

    // PDF TrueType gömme için gerekli temel SFNT tablolarını (+ ipucu tabloları cvt/fpgm/prep/gasp) derle
    let mut out_tables: BTreeMap<[u8; 4], Vec<u8>> = BTreeMap::new();
    out_tables.insert(*b"head", new_head);
    out_tables.insert(*b"glyf", new_glyf);
    out_tables.insert(*b"loca", new_loca);
    for tag in [
        b"OS/2", b"cmap", b"cvt ", b"fpgm", b"gasp", b"hhea", b"hmtx", b"maxp", b"name", b"post",
        b"prep",
    ] {
        if let Some(data) = tables.get(tag) {
            out_tables.insert(*tag, data.to_vec());
        }
    }

    let n_out = out_tables.len() as u16;
    let mut entry_selector = 0u16;
    let mut search_range = 16u16;
    while (search_range << 1) <= n_out * 16 {
        search_range <<= 1;
        entry_selector += 1;
    }
    let range_shift = n_out * 16 - search_range;

    let dir_size = 12 + (n_out as usize) * 16;
    let mut out = Vec::with_capacity(dir_size + 64 * 1024);
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&n_out.to_be_bytes());
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&entry_selector.to_be_bytes());
    out.extend_from_slice(&range_shift.to_be_bytes());

    let mut cur_offset = dir_size as u32;
    let mut head_file_offset: Option<usize> = None;
    for (tag, data) in &out_tables {
        let csum = sfnt_checksum(data);
        let len = data.len() as u32;
        if tag == b"head" {
            head_file_offset = Some(cur_offset as usize);
        }
        out.extend_from_slice(tag);
        out.extend_from_slice(&csum.to_be_bytes());
        out.extend_from_slice(&cur_offset.to_be_bytes());
        out.extend_from_slice(&len.to_be_bytes());
        let padded = (len + 3) & !3;
        cur_offset = cur_offset.checked_add(padded)?;
    }

    for data in out_tables.values() {
        out.extend_from_slice(data);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }

    if let Some(h_off) = head_file_offset {
        if h_off + 12 <= out.len() {
            let total_csum = sfnt_checksum(&out);
            let adj = 0xB1B0_AFBAu32.wrapping_sub(total_csum);
            out[h_off + 8..h_off + 12].copy_from_slice(&adj.to_be_bytes());
        }
    }

    Some(out)
}

fn sfnt_checksum(data: &[u8]) -> u32 {
    let mut sum = 0u32;
    let mut i = 0usize;
    while i + 4 <= data.len() {
        let v = u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
        sum = sum.wrapping_add(v);
        i += 4;
    }
    if i < data.len() {
        let mut tail = [0u8; 4];
        for (k, &b) in data[i..].iter().enumerate() {
            tail[k] = b;
        }
        sum = sum.wrapping_add(u32::from_be_bytes(tail));
    }
    sum
}

fn read_u16_be(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(off)?, *b.get(off + 1)?]))
}

fn read_i16_be(b: &[u8], off: usize) -> Option<i16> {
    Some(i16::from_be_bytes([*b.get(off)?, *b.get(off + 1)?]))
}

fn read_u32_be(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *b.get(off)?,
        *b.get(off + 1)?,
        *b.get(off + 2)?,
        *b.get(off + 3)?,
    ]))
}
