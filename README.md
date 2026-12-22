# AnvilWrite — Anvil Office Suite

Saf Rust (`eframe`/`egui`/`glow`) ile geliştirilmiş, **MS Word 365** uyumlu, WebView içermeyen, ultra düşük RAM tüketimli yerel kelime işlemci.

## Özellikler (v1.0.0 — Faz 1)
- **Tam `.docx` (OOXML) Okuma & Yazma**: Gerçek Microsoft Word ile çift yönlü doğrulamalı; başlıklar, zengin metin run'ları (kalın, italik, altı/üstü çizili, üst/alt simge, renk, vurgu, köprü), madde işaretli ve numaralı listeler, hizalama, satır/paragraf aralığı, sayfa boyutu/kenar boşlukları, üstbilgi/altbilgi ve sayfa numaraları.
- **Çoklu Format Desteği**: `.docx`, `.md` (Markdown), `.txt` (UTF-8 / Windows-1254 Türkçe) ve yazdırmaya/PDF kaydetmeye hazır `.html`.
- **MS Word 365 Arayüzü**: 8 sekmeli Ribbon (`Dosya · Giriş · Ekle · Tasarım · Düzen · Başvurular · Gözden Geçir · Görünüm`), gerçek sayfalanmış A4/Letter/A5 tuval, santimetre ölçekli üst cetvel, Gezinti Bölmesi, Bul & Değiştir (`Ctrl+H`), Türkçe tam uyumlu (`i ↔ İ`, `I ↔ ı`) harf dönüştürücü, sıfır-çakışmalı sağ tık menüsü + mini araç çubuğu.
- **5 Anvil Office Teması & Kalıcı Ayarlar (`Ctrl+,`)**: Koyu, Koyu Gri, Klasik Word Mavi, Beyaz ve Gece Mavisi; 177+ Windows/Office sistem fontu tembel (lazy-load) yükleme.
- **Otomatik Güncelleme & Kurulum**: GitHub Releases üzerinden API kota sınırı olmadan otomatik güncelleme ve Türkçe Windows kurulum paketi (`C:\Program Files\AnvilWrite`).

## Derleme ve Test
```powershell
cargo test --workspace
cargo build --release
```
