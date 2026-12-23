# AnvilWrite — Anvil Office Suite

Saf Rust (`eframe`/`egui`/`glow`) ile geliştirilmiş, **MS Word 365** uyumlu, WebView içermeyen, ultra düşük RAM tüketimli yerel kelime işlemci.

## Özellikler (`v1.5.0` — 16 Canlı Önizlemeli & Düzenlenebilir Başlık/Stil Sistemi + Akademik Makale Motoru)
- **MS Word 365 Stiller Galerisi (16 Stil, Başlık 1–6) & "Stili Değiştir..."**: `Giriş` ve `Başvurular` şeritlerinde canlı `AaBbCc` önizleme kartları (`Normal`, `Aralık Yok`, `Başlık 1–6`, `Konu Başlığı`, `Alt Başlık`, `Hafif/Yoğun Vurgu`, `Alıntı`, `Yoğun Alıntı`, `Resim Yazısı`, `Kod Bloğu`). Herhangi bir stil kartına **sağ tıklayarak** (veya `✎` düğmesiyle) yazı tipi, boyut, kalın/italik/altı çizili, TÜMÜ BÜYÜK HARF, renk, hizalama, satır/paragraf aralığı, alt kenarlık ve arka plan dolgusunu canlı önizlemeyle düzenleyip belgedeki tüm ilgili paragrafları ve `.docx` `styles.xml` dosyasını anında güncelleyin.
- **Doğrudan Tıklanabilir Üstbilgi / Altbilgi & Çok Sayfalı A4 Kağıt Yaprakları**: Tıpkı gerçek MS Word'de olduğu gibi A4 sayfanın üstüne veya altına tıklayarak doğrudan kağıt üzerinde Üstbilgi, Altbilgi, Sayfa Numarası ve "İlk Sayfa Farklı" ayarlarını düzenleyin; sayfa sonları ayrı A4 kağıt yaprakları olarak ayrılır.
- **Akademik Makale (APA 7 / YÖK & IEEE) Motoru**: Hazır **Akademik Makale (APA 7 / YÖK)** şablonu, otomatik çok seviyeli başlık numaralandırma (`1.`, `1.1.`, `1.1.1.`), gerçek sayfa numaralı iki geçişli **İçindekiler Tablosu (TOC)** + `Ctrl+Tık` başlığa atlama, **Akademik Kaynak & Alıntı Yöneticisi** (APA 7 `(Yazar, Yıl)` / IEEE `[1]` metin içi atıf + otomatik **KAYNAKÇA**), tablo başlığı (`Tablo 1: ...`) ve görsel altyazısı (`Şekil 1: ...`).
- **Tam `.docx` (OOXML) Okuma & Yazma (Gerçek MS Word 365 COM Doğrulamalı)**: Başlık 1–4, Konu Başlığı/Alt Başlık, Alıntı, Kod, run-bazlı kalın/italik/altı-üstü çizili/üst-alt simge/renk/vurgu/köprü, madde işaretli ve numaralı listeler, **etkileşimli tablolar (`w:tbl`)**, **gömülü PNG/JPG görseller (`word/media/*` + `w:drawing`)**, **belge içi yorumlar (`word/comments.xml`)**, üstbilgi/altbilgi + sayfa numarası + `w:titlePg`, sayfa rengi, sayfa kenarlığı ve çoklu sütun.
- **Doğrudan Native `.pdf` & `.rtf` + `.md` / `.txt` / `.html`**: Harici tarayıcı veya eklenti gerektirmeden Türkçe (`Ğ ğ Ş ş İ ı Ç ç Ö ö Ü ü`) destekli çok sayfalı PDF 1.4 üretimi ve RTF okuma/yazma.
- **AnvilGrid ile Birebir MS Word 365 Ribbon & Ayarlar**: 8 temiz ve tutarlı Ribbon sekmesi (`Dosya · Giriş · Ekle · Tasarım · Düzen · Başvurular · Gözden Geçir · Görünüm`), tek pencerede çoklu belge sekmesi (`Ctrl+T`/`Ctrl+W`), 6 hazır Türkçe belge şablonu, özel simgeler (`₺ € © ® ± →` vb.), santimetre cetveli, sayfa numaralı Gezinti Bölmesi.
- **Tasarım, Başvurular & Gözden Geçir**: Filigran (TASLAK/GİZLİ/ÖRNEK/özel), Sayfa Rengi, Sayfa Kenarlığı, 1–3 Sütun, Kapak Sayfası, Dipnotlar, Yer İşaretleri, Yorumlar Paneli, Değişiklikleri İzle (Kabul/Reddet), Belge Karşılaştırma (Diff), Türkçe uyumlu harf dönüştürücü (`Shift+F3`) ve Bul & Değiştir (`Ctrl+H`).
- **Üretkenlik & Anvil Suite Uyumu**: Odak Modu (`F11`), Bölünmüş Görünüm, Otomatik Kurtarma (Auto-Recover), 177+ sistem fontu tembel yükleme, `AnvilGrid` ile birebir 5 ortak tema (`Koyu`, `Koyu Gri`, `Klasik Word`, `Beyaz`, `Gece Mavisi`), kalıcı ayarlar (`%LOCALAPPDATA%\AnvilWrite\settings.json`).
- **Kurulum & Otomatik Güncelleme**: Inno Setup 6 Türkçe kurulum (`C:\Program Files\AnvilWrite`, Program Ekle/Kaldır, sağ tık menüsü) + API kota sınırı olmayan GitHub Releases otomatik güncelleyici.

## Derleme ve Test
```powershell
cargo test --workspace
cargo build --release
```
