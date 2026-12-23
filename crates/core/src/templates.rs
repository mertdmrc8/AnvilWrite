//! Hazır Türkçe belge şablonları (Boş Belge, Resmi Dilekçe, Özgeçmiş/CV, Toplantı Tutanağı, Kurumsal Rapor).

use crate::{Alignment, Block, ColorRgb, Document, ListKind, ParagraphStyle, TableBlock, TextStyle};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocumentTemplate {
    Blank,
    AcademicArticle,
    Petition,
    Resume,
    MeetingMinutes,
    CorporateReport,
}

impl DocumentTemplate {
    pub const ALL: &'static [DocumentTemplate] = &[
        DocumentTemplate::Blank,
        DocumentTemplate::AcademicArticle,
        DocumentTemplate::Petition,
        DocumentTemplate::Resume,
        DocumentTemplate::MeetingMinutes,
        DocumentTemplate::CorporateReport,
    ];

    pub fn label_tr(self) -> &'static str {
        match self {
            Self::Blank => "Boş Belge",
            Self::AcademicArticle => "Akademik Makale (APA 7 / YÖK)",
            Self::Petition => "Resmi Dilekçe",
            Self::Resume => "Özgeçmiş (CV)",
            Self::MeetingMinutes => "Toplantı Tutanağı",
            Self::CorporateReport => "Kurumsal Rapor",
        }
    }

    pub fn desc_tr(self) -> &'static str {
        match self {
            Self::Blank => "Temiz A4 sayfası ile sıfırdan başlayın",
            Self::AcademicArticle => "Kapak, Özet, otomatik İçindekiler, numaralı başlıklar, dipnot, atıf ve APA 7 Kaynakça",
            Self::Petition => "Resmi kurum başvuruları için standart dilekçe düzeni",
            Self::Resume => "Modern, düzenli ve kolay okunur özgeçmiş şablonu",
            Self::MeetingMinutes => "Gündem, katılımcılar ve karar tablosu hazır tutanak",
            Self::CorporateReport => "Yönetici özeti, alt başlıklar ve özet tablo içeren rapor",
        }
    }

    /// Seçilen şablondan tam yapılandırılmış bir `Document` üretir.
    pub fn build(self, default_font: &str, author: &str) -> Document {
        let mut doc = Document::new_blank(self.label_tr(), default_font, 11.0);
        doc.author = author.to_string();
        if self == Self::Blank {
            doc.title = "Belge1".to_string();
            return doc;
        }
        doc.blocks.clear();

        match self {
            Self::Blank => unreachable!(),
            Self::AcademicArticle => {
                doc.default_font = "Times New Roman".to_string();
                doc.default_font_size = 12.0;
                doc.auto_number_headings = true;
                doc.citation_style = crate::CitationStyle::Apa7;
                doc.page_setup.header_text = "AKADEMİK ARAŞTIRMA MAKALESİ".to_string();
                doc.page_setup.footer_text = format!("{} — 2026", author);
                doc.page_setup.show_page_numbers = true;
                doc.page_setup.different_first_page = true;

                // Sayfa 1: Kapak Sayfası
                doc.insert_cover_page(
                    "YÜKSEK PERFORMANSLI YEREL OFİS YAZILIMLARINDA BELLEK MİMARİSİ",
                    "Bilgisayar Mühendisliği Araştırma Makalesi",
                    author,
                );

                // Sayfa 2: Özet + Anahtar Kelimeler (İçindekiler hemen ardından üretilir)
                doc.push_paragraph("ÖZET", ParagraphStyle::Heading1);
                let ozet = doc.push_paragraph(
                    "Bu çalışma, büyük ölçekli ofis belgelerinin işlenmesinde saf Rust tabanlı bellek düzeninin bellek ayak izi ve işlem gecikmesi üzerindeki etkilerini deneysel olarak incelemektedir. Elde edilen bulgular, geleneksel WebView ve yönetimli bellek ortamlarına kıyasla %85'in üzerinde RAM tasarrufu sağlandığını göstermektedir.",
                    ParagraphStyle::Normal,
                );
                if let Some(p) = doc.blocks[ozet].as_paragraph_mut() {
                    p.alignment = Alignment::Justify;
                    p.line_spacing = 1.5;
                }
                doc.push_paragraph(
                    "Anahtar Kelimeler: Yerel ofis yazılımları, Rust, OOXML, bellek optimizasyonu, akademik dizgi.",
                    ParagraphStyle::Quote,
                );
                doc.blocks.push(Block::PageBreak);

                // Sayfa 3: Numaralı Akademik Bölümler
                let s1 = doc.add_source(
                    "Demirci, M.",
                    "2026",
                    "Modern Masaüstü Uygulamalarında Sıfır Kopyalı Belge Motorları",
                    "Anvil Teknik Yayınları",
                    "https://github.com/mertdmrc8/AnvilWrite",
                );
                let s2 = doc.add_source(
                    "Kaya, A. & Yılmaz, E.",
                    "2025",
                    "OOXML Dosya Biçimlerinde Yüksek Hızlı Ayrıştırma Yöntemleri",
                    "Türkiye Bilgisayar Mühendisliği Dergisi, 14(2), 45-62",
                    "",
                );

                doc.push_paragraph("Giriş", ParagraphStyle::Heading1);
                let p_giris = doc.push_paragraph(
                    "Günümüzde kurumsal ve akademik yazım süreçlerinde belge boyutlarının büyümesiyle birlikte kelime işlemcilerin bellek ve işlemci tüketimi kritik bir mühendislik problemine dönüşmüştür.",
                    ParagraphStyle::Normal,
                );
                if let Some(p) = doc.blocks[p_giris].as_paragraph_mut() {
                    p.alignment = Alignment::Justify;
                    p.line_spacing = 1.5;
                    p.first_line_indent_pt = 28.0;
                }
                doc.insert_citation(p_giris, s2);
                let giris_pid = doc.blocks[p_giris].as_paragraph().unwrap().id;
                doc.add_footnote(
                    giris_pid,
                    "Bu makale AnvilWrite v1.4 akademik yazım kuralları şablonu kullanılarak hazırlanmıştır.".into(),
                );

                doc.push_paragraph("Yöntem", ParagraphStyle::Heading1);
                doc.push_paragraph("Veri Seti ve Ölçüm Düzeneği", ParagraphStyle::Heading2);
                let p_yontem = doc.push_paragraph(
                    "Deneylerde 150.000 sözcüklü (yaklaşık 379 sayfalık) standart Türkçe OOXML belgeleri üzerinde okuma, yazma, arama ve fiziksel bellek (RSS) ölçümleri tekrarlı olarak gerçekleştirilmiştir.",
                    ParagraphStyle::Normal,
                );
                if let Some(p) = doc.blocks[p_yontem].as_paragraph_mut() {
                    p.alignment = Alignment::Justify;
                    p.line_spacing = 1.5;
                    p.first_line_indent_pt = 28.0;
                }
                doc.insert_citation(p_yontem, s1);

                doc.blocks.push(Block::PageBreak);

                // Sayfa 4: Bulgular ve Numaralı Tablo
                doc.push_paragraph("Bulgular", ParagraphStyle::Heading1);
                let tid = doc.alloc_id();
                let mut tbl = TableBlock::new(tid, 4, 3);
                tbl.caption = "Tablo 1: 379 Sayfalık Belgede Performans ve Bellek Ölçümleri".to_string();
                tbl.rows[0][0].text = "Ölçüm Kalemi".into();
                tbl.rows[0][1].text = "AnvilWrite (Rust)".into();
                tbl.rows[0][2].text = "Referans Hedef".into();
                tbl.rows[1][0].text = "DOCX Yazma Süresi".into();
                tbl.rows[1][1].text = "31 – 55 ms".into();
                tbl.rows[1][2].text = "< 500 ms".into();
                tbl.rows[2][0].text = "DOCX Okuma Süresi".into();
                tbl.rows[2][1].text = "69 – 144 ms".into();
                tbl.rows[2][2].text = "< 500 ms".into();
                tbl.rows[3][0].text = "Fiziksel RAM (RSS)".into();
                tbl.rows[3][1].text = "13.6 MB".into();
                tbl.rows[3][2].text = "< 150 MB".into();
                doc.blocks.push(Block::Table(tbl));

                doc.push_paragraph("Tartışma ve Sonuç", ParagraphStyle::Heading1);
                let p_sonuc = doc.push_paragraph(
                    "Sonuç olarak saf Rust ve yerel GPU tuval mimarisi, standart DOCX (OOXML) uyumluluğundan ödün vermeden akademik makale ve tez yazımında yüksek kararlılık ve düşük kaynak kullanımı sunmaktadır.",
                    ParagraphStyle::Normal,
                );
                if let Some(p) = doc.blocks[p_sonuc].as_paragraph_mut() {
                    p.alignment = Alignment::Justify;
                    p.line_spacing = 1.5;
                    p.first_line_indent_pt = 28.0;
                }

                // Sayfa 5: Otomatik APA 7 Kaynakça + Otomatik Gerçek Sayfa Numaralı İçindekiler
                doc.blocks.push(Block::PageBreak);
                doc.insert_or_update_bibliography();
                doc.insert_or_update_toc();
            }
            Self::Petition => {
                let d_idx = doc.push_paragraph("22.12.2026", ParagraphStyle::Normal);
                doc.blocks[d_idx].as_paragraph_mut().unwrap().alignment = Alignment::Right;

                let h_idx = doc.push_paragraph(
                    "İLGİLİ KURUM MÜDÜRLÜĞÜNE\nİSTANBUL",
                    ParagraphStyle::Heading2,
                );
                doc.blocks[h_idx].as_paragraph_mut().unwrap().alignment = Alignment::Center;

                doc.push_paragraph(
                    "Konu: Talep / Başvuru Hakkında",
                    ParagraphStyle::Normal,
                );
                let body = doc.push_paragraph(
                    "Kurumunuz nezdinde yürütülen işlemler kapsamında aşağıda belirtilen hususta gereğinin yapılmasını arz ederim. Ek belgeler dilekçem ekinde sunulmuştur.",
                    ParagraphStyle::Normal,
                );
                if let Some(p) = doc.blocks[body].as_paragraph_mut() {
                    p.alignment = Alignment::Justify;
                    p.first_line_indent_pt = 28.0;
                }
                doc.push_paragraph("Bilgilerinize ve gereğini arz ederim.", ParagraphStyle::Normal);

                let sig = doc.push_paragraph(
                    format!("Ad Soyad: {}\nİmza: ........................", author),
                    ParagraphStyle::Normal,
                );
                doc.blocks[sig].as_paragraph_mut().unwrap().alignment = Alignment::Right;

                doc.blocks.push(Block::HorizontalRule);
                doc.push_paragraph(
                    "Adres: Örnek Mah. Anvil Sok. No:1, İstanbul\nTelefon: 0 (5XX) XXX XX XX\nE-posta: ornek@alanadi.com",
                    ParagraphStyle::Normal,
                );
            }
            Self::Resume => {
                doc.page_setup.header_text = format!("{} — Özgeçmiş", author);
                let name = doc.push_paragraph(author.to_uppercase(), ParagraphStyle::Title);
                doc.blocks[name].as_paragraph_mut().unwrap().alignment = Alignment::Center;
                let sub = doc.push_paragraph(
                    "Yazılım Mühendisi  |  İstanbul, Türkiye  |  ornek@eposta.com",
                    ParagraphStyle::Subtitle,
                );
                doc.blocks[sub].as_paragraph_mut().unwrap().alignment = Alignment::Center;
                doc.blocks.push(Block::HorizontalRule);

                doc.push_paragraph("Özet", ParagraphStyle::Heading1);
                doc.push_paragraph(
                    "Yüksek performanslı masaüstü ve sistem yazılımları geliştirme konusunda deneyimli, temiz mimari ve test odaklı geliştirme kültürüne sahip mühendis.",
                    ParagraphStyle::Normal,
                );

                doc.push_paragraph("İş Deneyimi", ParagraphStyle::Heading1);
                doc.push_paragraph("Kıdemli Yazılım Geliştirici — Anvil Teknoloji (2023 – Günümüz)", ParagraphStyle::Heading3);
                for item in [
                    "Yerel Rust tabanlı ultra hafif ofis yazılımları (AnvilGrid & AnvilWrite) tasarımı",
                    "OOXML dosya motorlarında 15x performans optimizasyonu ve düşük bellek mimarisi",
                ] {
                    let i = doc.push_paragraph(item, ParagraphStyle::Normal);
                    doc.blocks[i].as_paragraph_mut().unwrap().list_kind = ListKind::Bullet;
                }

                doc.push_paragraph("Eğitim & Yetkinlikler", ParagraphStyle::Heading1);
                let tid = doc.alloc_id();
                let mut tbl = TableBlock::new(tid, 3, 2);
                tbl.rows[0][0].text = "Alan".to_string();
                tbl.rows[0][1].text = "Detaylar".to_string();
                tbl.rows[1][0].text = "Programlama".to_string();
                tbl.rows[1][1].text = "Rust, TypeScript, C#, SQL, Python".to_string();
                tbl.rows[2][0].text = "Yabancı Dil".to_string();
                tbl.rows[2][1].text = "Türkçe (Ana Dil), İngilizce (İleri)".to_string();
                doc.blocks.push(Block::Table(tbl));
            }
            Self::MeetingMinutes => {
                doc.page_setup.header_text = "Toplantı Tutanağı".to_string();
                doc.push_paragraph("HAFTALIK PROJE TOPLANTI TUTANAĞI", ParagraphStyle::Heading1);
                doc.push_paragraph(
                    format!("Tarih: 22.12.2026  |  Düzenleyen: {}  |  Konum: Toplantı Odası A", author),
                    ParagraphStyle::Subtitle,
                );
                doc.push_paragraph("1. Gündem Maddeleri", ParagraphStyle::Heading2);
                for g in [
                    "Anvil Office Suite yol haritasının gözden geçirilmesi",
                    "Performans ve RAM kıyaslama sonuçlarının değerlendirilmesi",
                    "Sonraki sürüm önceliklerinin belirlenmesi",
                ] {
                    let i = doc.push_paragraph(g, ParagraphStyle::Normal);
                    doc.blocks[i].as_paragraph_mut().unwrap().list_kind = ListKind::Numbered;
                }
                doc.push_paragraph("2. Alınan Kararlar ve Aksiyon Planı", ParagraphStyle::Heading2);
                let tid = doc.alloc_id();
                let mut tbl = TableBlock::new(tid, 3, 3);
                tbl.rows[0][0].text = "Görev".to_string();
                tbl.rows[0][1].text = "Sorumlu".to_string();
                tbl.rows[0][2].text = "Hedef Tarih".to_string();
                tbl.rows[1][0].text = "AnvilWrite Tablo & Görsel Motoru".to_string();
                tbl.rows[1][1].text = author.to_string();
                tbl.rows[1][2].text = "25.12.2026".to_string();
                tbl.rows[2][0].text = "Ortak Launcher (Anvil Forge) Tasarımı".to_string();
                tbl.rows[2][1].text = "Ekip".to_string();
                tbl.rows[2][2].text = "30.12.2026".to_string();
                doc.blocks.push(Block::Table(tbl));
            }
            Self::CorporateReport => {
                doc.page_setup.header_text = "Anvil Office Suite — Kurumsal Rapor".to_string();
                doc.page_setup.footer_text = "Gizli / Kurum İçi Kullanım".to_string();
                doc.page_setup.show_page_numbers = true;

                doc.push_paragraph("YILLIK PERFORMANS VE VERİMLİLİK RAPORU", ParagraphStyle::Title);
                doc.push_paragraph(
                    format!("Hazırlayan: {}  •  2026", author),
                    ParagraphStyle::Subtitle,
                );
                doc.blocks.push(Block::HorizontalRule);

                doc.push_paragraph("1. Yönetici Özeti", ParagraphStyle::Heading1);
                let p1 = doc.push_paragraph(
                    "Bu rapor, kurum içi ofis yazılımlarında yerel Rust mimarisine geçişin bellek tüketimi, açılış hızı ve belge uyumluluğu üzerindeki ölçülebilir kazanımlarını özetlemektedir.",
                    ParagraphStyle::Normal,
                );
                doc.blocks[p1].as_paragraph_mut().unwrap().alignment = Alignment::Justify;

                let q = doc.push_paragraph(
                    "Önemli Bulgu: 150.000 kelimelik büyük belgelerde dahi toplam RAM kullanımı 15 MB altında kalmakta ve dosya kayıt süresi 100 ms'nin altına inmektedir.",
                    ParagraphStyle::Quote,
                );
                let _ = q;

                doc.push_paragraph("2. Temel Metrikler", ParagraphStyle::Heading1);
                let tid = doc.alloc_id();
                let mut tbl = TableBlock::new(tid, 4, 3);
                tbl.rows[0][0].text = "Metrik".to_string();
                tbl.rows[0][1].text = "Hedef".to_string();
                tbl.rows[0][2].text = "Gerçekleşen".to_string();
                tbl.rows[1][0].text = "Boş Belge RAM".to_string();
                tbl.rows[1][1].text = "< 120 MB".to_string();
                tbl.rows[1][2].text = "~65 MB".to_string();
                tbl.rows[2][0].text = "379 Sayfa .docx Kayıt".to_string();
                tbl.rows[2][1].text = "< 500 ms".to_string();
                tbl.rows[2][2].text = "~55 ms".to_string();
                tbl.rows[3][0].text = "DOCX / OOXML Uyumluluğu".to_string();
                tbl.rows[3][1].text = "%100 OOXML".to_string();
                tbl.rows[3][2].text = "COM Doğrulamalı".to_string();
                for cell in &mut tbl.rows[0] {
                    cell.shading = Some(ColorRgb::new(217, 225, 242));
                    cell.bold = true;
                }
                doc.blocks.push(Block::Table(tbl));

                doc.push_paragraph("3. Sonuç ve Öneriler", ParagraphStyle::Heading1);
                let mut end_st = TextStyle::with_defaults(default_font, 11.0);
                end_st.italic = false;
                doc.push_paragraph(
                    "Tüm departmanlarda AnvilGrid ve AnvilWrite kurulumlarının yaygınlaştırılması önerilmektedir.",
                    ParagraphStyle::Normal,
                );
            }
        }

        doc.ensure_non_empty();
        doc
    }
}
