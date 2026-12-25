//! Akademik Matematik Denklem Motoru (LaTeX → Unicode Matematik Tipografisi & OOXML OMML `m:oMath`).

use serde::{Deserialize, Serialize};

/// Belge içi akademik denklem bloğu (OOXML `m:oMathPara` uyumlu).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquationBlock {
    pub id: u64,
    pub latex: String,
    pub label: String,
    pub display_centered: bool,
}

impl EquationBlock {
    pub fn pretty_unicode(&self) -> String {
        format_latex_to_unicode(&self.latex)
    }
}

/// Hazır akademik denklem şablonları (MS Word Ekle → Denklem galerisi).
pub const EQUATION_PRESETS: &[(&str, &str)] = &[
    ("Kuadratik Formül", r"x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}"),
    ("Standart Sapma", r"\sigma = \sqrt{\frac{1}{N} \sum_{i=1}^{N} (x_i - \mu)^2}"),
    ("Euler Özdeşliği", r"e^{i\pi} + 1 = 0"),
    ("Belirli İntegral", r"\int_{a}^{b} f(x)\,dx = F(b) - F(a)"),
    ("Bayes Teoremi", r"P(A|B) = \frac{P(B|A) \cdot P(A)}{P(B)}"),
    ("Pisagor Teoremi", r"a^2 + b^2 = c^2"),
    ("Fourier Dönüşümü", r"\hat{f}(\omega) = \int_{-\infty}^{\infty} f(t) e^{-i\omega t} dt"),
    ("Newton Evrensel Çekim", r"F = G \frac{m_1 m_2}{r^2}"),
];

/// Yaygın LaTeX matematik komutlarını okunaklı Unicode matematik gösterimine çevirir.
pub fn format_latex_to_unicode(latex: &str) -> String {
    let mut s = latex.trim().to_string();

    // `\frac{A}{B}` -> `(A) / (B)` (iç içe destekli, 4 geçişe kadar)
    for _ in 0..4 {
        let Some(pos) = s.find(r"\frac{") else {
            break;
        };
        let rest = &s[pos + 6..];
        let Some((num, after_num)) = take_braced(rest) else {
            break;
        };
        if !after_num.starts_with('{') {
            break;
        }
        let Some((den, tail)) = take_braced(&after_num[1..]) else {
            break;
        };
        let replacement = format!("({}) / ({})", num, den);
        s = format!("{}{}{}", &s[..pos], replacement, tail);
    }

    // `\sqrt{X}` -> `√(X)`
    for _ in 0..4 {
        let Some(pos) = s.find(r"\sqrt{") else {
            break;
        };
        let rest = &s[pos + 6..];
        let Some((inner, tail)) = take_braced(rest) else {
            break;
        };
        s = format!("{}√({}){}", &s[..pos], inner, tail);
    }

    // `\hat{x}` -> `x̂`
    for _ in 0..4 {
        let Some(pos) = s.find(r"\hat{") else {
            break;
        };
        let rest = &s[pos + 5..];
        let Some((inner, tail)) = take_braced(rest) else {
            break;
        };
        s = format!("{}{}\u{0302}{}", &s[..pos], inner, tail);
    }

    const SYMBOLS: &[(&str, &str)] = &[
        (r"\Rightarrow", "⇒"),
        (r"\Leftarrow", "⇐"),
        (r"\Leftrightarrow", "⇔"),
        (r"\rightarrow", "→"),
        (r"\leftarrow", "←"),
        (r"\leftrightarrow", "↔"),
        (r"\approx", "≈"),
        (r"\equiv", "≡"),
        (r"\neq", "≠"),
        (r"\leq", "≤"),
        (r"\geq", "≥"),
        (r"\le", "≤"),
        (r"\ge", "≥"),
        (r"\pm", "±"),
        (r"\mp", "∓"),
        (r"\times", "×"),
        (r"\div", "÷"),
        (r"\cdots", "⋯"),
        (r"\ldots", "…"),
        (r"\cdot", "·"),
        (r"\infty", "∞"),
        (r"\partial", "∂"),
        (r"\nabla", "∇"),
        (r"\sum", "∑"),
        (r"\prod", "∏"),
        (r"\int", "∫"),
        (r"\forall", "∀"),
        (r"\exists", "∃"),
        (r"\in", "∈"),
        (r"\notin", "∉"),
        (r"\subset", "⊂"),
        (r"\cup", "∪"),
        (r"\cap", "∩"),
        (r"\alpha", "α"),
        (r"\beta", "β"),
        (r"\gamma", "γ"),
        (r"\Gamma", "Γ"),
        (r"\delta", "δ"),
        (r"\Delta", "Δ"),
        (r"\epsilon", "ε"),
        (r"\theta", "θ"),
        (r"\Theta", "Θ"),
        (r"\lambda", "λ"),
        (r"\Lambda", "Λ"),
        (r"\mu", "μ"),
        (r"\pi", "π"),
        (r"\Pi", "Π"),
        (r"\rho", "ρ"),
        (r"\sigma", "σ"),
        (r"\Sigma", "Σ"),
        (r"\tau", "τ"),
        (r"\phi", "φ"),
        (r"\Phi", "Φ"),
        (r"\psi", "ψ"),
        (r"\omega", "ω"),
        (r"\Omega", "Ω"),
        (r"\,", " "),
        (r"\;", " "),
        (r"\quad", "  "),
    ];
    for &(from, to) in SYMBOLS {
        if s.contains(from) {
            s = replace_latex_command(&s, from, to);
        }
    }

    // Üst ve alt simgeler (`^{...}`, `^2`, `_{...}`, `_i`)
    s = replace_scripts(&s);
    s
}

/// LaTeX komut sınırını denetleyerek değiştirir: ör. `\le` asla `\left(` içindeki öneki,
/// `\in` asla `\inf` içindeki öneki, `\cdot` asla `\cdots` içindeki öneki bozmaz!
fn replace_latex_command(input: &str, cmd: &str, to: &str) -> String {
    let ends_alpha = cmd
        .bytes()
        .last()
        .map(|b| b.is_ascii_alphabetic())
        .unwrap_or(false);
    if !ends_alpha {
        return input.replace(cmd, to);
    }
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;
    while let Some(rel) = input[cursor..].find(cmd) {
        let abs = cursor + rel;
        let after = abs + cmd.len();
        let next_is_alpha = input
            .as_bytes()
            .get(after)
            .map(|b| b.is_ascii_alphabetic())
            .unwrap_or(false);
        if next_is_alpha {
            out.push_str(&input[cursor..after]);
        } else {
            out.push_str(&input[cursor..abs]);
            out.push_str(to);
        }
        cursor = after;
    }
    out.push_str(&input[cursor..]);
    out
}

fn take_braced(s: &str) -> Option<(String, &str)> {
    let mut depth = 1usize;
    for (idx, c) in s.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((s[..idx].to_string(), &s[idx + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

fn replace_scripts(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if (c == '^' || c == '_') && i + 1 < chars.len() {
            let is_sup = c == '^';
            if chars[i + 1] == '{' {
                let mut j = i + 2;
                let mut depth = 1usize;
                while j < chars.len() && depth > 0 {
                    if chars[j] == '{' {
                        depth += 1;
                    } else if chars[j] == '}' {
                        depth -= 1;
                    }
                    j += 1;
                }
                let end = if depth == 0 {
                    j.saturating_sub(1)
                } else {
                    j
                };
                let inner: String = if i + 2 <= end {
                    chars[i + 2..end].iter().collect()
                } else {
                    String::new()
                };
                for ch in inner.chars() {
                    out.push(map_script_char(ch, is_sup));
                }
                i = j;
                continue;
            } else {
                out.push(map_script_char(chars[i + 1], is_sup));
                i += 2;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

fn map_script_char(c: char, sup: bool) -> char {
    if sup {
        match c {
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            '9' => '⁹',
            '+' => '⁺',
            '-' => '⁻',
            '=' => '⁼',
            '(' => '⁽',
            ')' => '⁾',
            'n' => 'ⁿ',
            'i' => 'ⁱ',
            _ => c,
        }
    } else {
        match c {
            '0' => '₀',
            '1' => '₁',
            '2' => '₂',
            '3' => '₃',
            '4' => '₄',
            '5' => '₅',
            '6' => '₆',
            '7' => '₇',
            '8' => '₈',
            '9' => '₉',
            '+' => '₊',
            '-' => '₋',
            '=' => '₌',
            '(' => '₍',
            ')' => '₎',
            'a' => 'ₐ',
            'e' => 'ₑ',
            'i' => 'ᵢ',
            'n' => 'ₙ',
            'o' => 'ₒ',
            'r' => 'ᵣ',
            't' => 'ₜ',
            'x' => 'ₓ',
            _ => c,
        }
    }
}
