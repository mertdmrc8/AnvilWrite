//! MS Word "Yazarken Otomatik Biçimlendir" (AutoFormat As You Type) motoru.
//!
//! - Satır başında `- ` veya `* ` yazıldığında madde işaretli listeye dönüştürür.
//! - Satır başında `1. ` yazıldığında numaralı listeye dönüştürür.
//! - `---` / `***` / `___` + Enter ile yatay çizgi ekler.
//! - Akıllı tipografi kısayolları (`-- ` → `— `, `...` → `…`, `(c)` → `©`, `(r)` → `®`, `(tm)` → `™`, `->` → `→`, `<-` → `←`, `=>` → `⇒`).

use crate::style::ListKind;

/// Yazım sırasında tetiklenen otomatik biçimlendirme eylemi.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutoFormatAction {
    None,
    /// Paragrafı madde işaretli veya numaralı listeye çevirir ve kalan metni verir.
    ConvertToList { kind: ListKind, remaining_text: String },
    /// Akıllı tipografi metin değişimi (ör. `(c)` → `©`).
    ReplaceText(String),
}

/// Paragraf içeriğini inceleyip MS Word tarzı yazarken otomatik biçimlendirme uygular.
pub fn evaluate_autoformat(text: &str, current_list: ListKind) -> AutoFormatAction {
    if current_list == ListKind::None {
        if let Some(rest) = text.strip_prefix("- ").or_else(|| text.strip_prefix("* ")) {
            return AutoFormatAction::ConvertToList {
                kind: ListKind::Bullet,
                remaining_text: rest.to_string(),
            };
        }
        if let Some(rest) = text.strip_prefix("1. ") {
            return AutoFormatAction::ConvertToList {
                kind: ListKind::Numbered,
                remaining_text: rest.to_string(),
            };
        }
    }

    let replaced = apply_smart_typography(text);
    if replaced != text {
        return AutoFormatAction::ReplaceText(replaced);
    }
    AutoFormatAction::None
}

/// Enter'a basıldığında paragrafın yatay çizgiye dönüşüp dönüşmeyeceğini belirler.
pub fn is_horizontal_rule_trigger(text: &str) -> bool {
    let t = text.trim();
    t == "---" || t == "***" || t == "___"
}

/// MS Word akıllı tipografi kısaltmalarını metin içinde dönüştürür.
pub fn apply_smart_typography(input: &str) -> String {
    let mut s = input.to_string();
    const RULES: &[(&str, &str)] = &[
        ("(c)", "©"),
        ("(C)", "©"),
        ("(r)", "®"),
        ("(R)", "®"),
        ("(tm)", "™"),
        ("(TM)", "™"),
        ("...", "…"),
        ("-->", "→"),
        ("<--", "←"),
        ("->", "→"),
        ("<-", "←"),
        ("=>", "⇒"),
        (" -- ", " — "),
    ];
    for &(from, to) in RULES {
        if s.contains(from) {
            s = s.replace(from, to);
        }
    }
    s
}
