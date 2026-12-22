# AnvilWrite — Anvil Office Suite

Saf Rust (`eframe`/`egui`/`glow`) ile geliştirilmiş, **MS Word 365** uyumlu, WebView içermeyen, ultra düşük RAM tüketimli yerel kelime işlemci.

## Özellikler (`v1.3.0` — Tüm Fazlar Tamamlandı)
- **Tam `.docx` (OOXML) Okuma & Yazma (Gerçek MS Word COM Doğrulamalı)**: Başlık 1–4, Konu Başlığı/Alt Başlık, Alıntı, Kod, run-bazlı kalın/italik/altı-üstü çizili/üst-alt simge/renk/vurgu/köprü, madde işaretli ve numaralı listeler, **etkileşimli tablolar (`w:tbl`)**, **gömülü PNG/JPG görseller (`word/media/*` + `w:drawing`)**, **belge içi yorumlar (`word/comments.xml`)**, üstbilgi/altbilgi + sayfa numarası, sayfa rengi, sayfa kenarlığı ve çoklu sütun.
- **Doğrudan Native `.pdf` & `.rtf` + `.md` / `.txt` / `.html`**: Harici tarayıcı veya eklenti gerektirmeden Türkçe (`Ğ ğ Ş ş İ ı Ç ç Ö ö Ü ü`) destekli çok sayfalı PDF 1.4 üretimi ve RTF okuma/yazma.
- **MS Word 365 Arayüzü & Çoklu Sekme**: 8 sekmeli Ribbon (`Dosya · Giriş · Ekle · Tasarım · Düzen · Başvurular · Gözden Geçir · Görünüm`), tek pencerede çoklu belge sekmesi (`Ctrl+T`/`Ctrl+W`), 5 hazır Türkçe belge şablonu (Boş Belge, Resmi Dilekçe, Özgeçmiş CV, Toplantı Tutanağı, Kurumsal Rapor), özel simgeler (`₺ € © ® ± →` vb.), santimetre cetveli, Gezinti Bölmesi (Başlıklar + Yer İşaretleri).
- **Tasarım, Başvurular & Gözden Geçir**: Filigran (TASLAK/GİZLİ/ÖRNEK/özel), Sayfa Rengi, Sayfa Kenarlığı, 1–3 Sütun, Kapak Sayfası, Otomatik İçindekiler Tablosu (TOC), Dipnotlar, Yer İşaretleri, Yorumlar Paneli, Değişiklikleri İzle (Kabul/Reddet), Belge Karşılaştırma (Diff), Türkçe uyumlu harf dönüştürücü ve Bul & Değiştir (`Ctrl+H`).
- **Üretkenlik & Anvil Suite Uyumu**: Odak Modu (`F11`), Bölünmüş Görünüm, Otomatik Kurtarma (Auto-Recover), 177+ sistem fontu tembel yükleme, `AnvilGrid` ile birebir 5 ortak tema (`Koyu`, `Koyu Gri`, `Klasik Word`, `Beyaz`, `Gece Mavisi`), kalıcı ayarlar (`%LOCALAPPDATA%\AnvilWrite\settings.json`).
- **Kurulum & Otomatik Güncelleme**: Inno Setup 6 Türkçe kurulum (`C:\Program Files\AnvilWrite`, Program Ekle/Kaldır, sağ tık menüsü) + API kota sınırı olmayan GitHub Releases otomatik güncelleyici.

## Derleme ve Test
```powershell
cargo test --workspace
cargo build --release
```
