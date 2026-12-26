//! Models answer maths in LaTeX, which a text label can't draw. This turns
//! the everyday parts of it into readable Unicode: \frac{a}{b} becomes a/b,
//! x^2 becomes x², \leq becomes ≤.

const SYMBOLS: &[(&str, &str)] = &[
    ("times", "×"), ("cdot", "·"), ("div", "÷"), ("pm", "±"), ("mp", "∓"), ("ast", "∗"), ("star", "⋆"), ("circ", "∘"),
    ("leq", "≤"), ("le", "≤"), ("geq", "≥"), ("ge", "≥"), ("neq", "≠"), ("ne", "≠"), ("approx", "≈"), ("equiv", "≡"),
    ("sim", "∼"), ("propto", "∝"), ("ll", "≪"), ("gg", "≫"), ("infty", "∞"), ("partial", "∂"), ("nabla", "∇"),
    ("sum", "∑"), ("prod", "∏"), ("int", "∫"), ("oint", "∮"), ("to", "→"), ("rightarrow", "→"), ("leftarrow", "←"),
    ("Rightarrow", "⇒"), ("implies", "⇒"), ("Leftarrow", "⇐"), ("Leftrightarrow", "⇔"), ("iff", "⇔"), ("leftrightarrow", "↔"),
    ("mapsto", "↦"), ("in", "∈"), ("notin", "∉"), ("subset", "⊂"), ("subseteq", "⊆"), ("supset", "⊃"), ("cup", "∪"),
    ("cap", "∩"), ("emptyset", "∅"), ("varnothing", "∅"), ("forall", "∀"), ("exists", "∃"), ("neg", "¬"), ("land", "∧"),
    ("lor", "∨"), ("wedge", "∧"), ("vee", "∨"), ("oplus", "⊕"), ("otimes", "⊗"), ("perp", "⊥"), ("parallel", "∥"),
    ("angle", "∠"), ("degree", "°"), ("ldots", "…"), ("cdots", "⋯"), ("dots", "…"), ("vdots", "⋮"), ("prime", "′"),
    ("hbar", "ℏ"), ("ell", "ℓ"), ("Re", "ℜ"), ("Im", "ℑ"), ("aleph", "ℵ"), ("langle", "⟨"), ("rangle", "⟩"),
    ("lfloor", "⌊"), ("rfloor", "⌋"), ("lceil", "⌈"), ("rceil", "⌉"), ("mid", "|"), ("vert", "|"), ("Vert", "‖"),
    ("therefore", "∴"), ("because", "∵"), ("checkmark", "✓"),
    ("alpha", "α"), ("beta", "β"), ("gamma", "γ"), ("delta", "δ"), ("epsilon", "ε"), ("varepsilon", "ε"), ("zeta", "ζ"),
    ("eta", "η"), ("theta", "θ"), ("vartheta", "ϑ"), ("iota", "ι"), ("kappa", "κ"), ("lambda", "λ"), ("mu", "μ"), ("nu", "ν"),
    ("xi", "ξ"), ("pi", "π"), ("rho", "ρ"), ("sigma", "σ"), ("tau", "τ"), ("upsilon", "υ"), ("phi", "φ"), ("varphi", "φ"),
    ("chi", "χ"), ("psi", "ψ"), ("omega", "ω"), ("Gamma", "Γ"), ("Delta", "Δ"), ("Theta", "Θ"), ("Lambda", "Λ"), ("Xi", "Ξ"),
    ("Pi", "Π"), ("Sigma", "Σ"), ("Upsilon", "Υ"), ("Phi", "Φ"), ("Psi", "Ψ"), ("Omega", "Ω"),
    ("quad", "  "), ("qquad", "    "), ("left", ""), ("right", ""), ("big", ""), ("Big", ""), ("bigg", ""), ("Bigg", ""),
    ("displaystyle", ""), ("textstyle", ""), ("limits", ""), ("nolimits", ""), ("hline", ""),
];

const SUPER: (&str, &str) = ("0123456789+-=()abcdefghijklmnoprstuvwxyz", "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ᵃᵇᶜᵈᵉᶠᵍʰⁱʲᵏˡᵐⁿᵒᵖʳˢᵗᵘᵛʷˣʸᶻ");
const SUB: (&str, &str) = ("0123456789+-=()aehijklmnoprstuvx", "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ₐₑₕᵢⱼₖₗₘₙₒₚᵣₛₜᵤᵥₓ");

fn shifted(text: &str, table: (&str, &str)) -> Option<String> {
    text.chars().map(|ch| table.0.chars().position(|x| x == ch).and_then(|i| table.1.chars().nth(i))).collect()
}

struct Tex {
    s: Vec<char>,
    i: usize,
}

impl Tex {
    /// The next `{group}`, command or character, converted.
    fn arg(&mut self) -> String {
        while self.s.get(self.i) == Some(&' ') {
            self.i += 1;
        }
        match self.s.get(self.i) {
            Some('{') => {
                self.i += 1;
                self.until('}')
            }
            Some('\\') => self.command(),
            Some(&ch) => {
                self.i += 1;
                ch.to_string()
            }
            None => String::new(),
        }
    }

    fn until(&mut self, end: char) -> String {
        let mut out = String::new();
        while let Some(&ch) = self.s.get(self.i) {
            if ch == end {
                self.i += 1;
                break;
            }
            match ch {
                '\\' => out += &self.command(),
                '{' => {
                    self.i += 1;
                    out += &self.until('}');
                }
                '^' | '_' => {
                    self.i += 1;
                    let a = self.arg();
                    let up = ch == '^';
                    if up && a == "∘" {
                        out.push('°');
                    } else if up && a == "′" {
                        out.push('′');
                    } else if let Some(s) = shifted(&a, if up { SUPER } else { SUB }) {
                        out += &s;
                    } else if a.chars().count() == 1 {
                        out.push(ch);
                        out += &a;
                    } else {
                        out += &format!("{ch}({a})");
                    }
                }
                '&' | '$' => self.i += 1,
                '~' => {
                    self.i += 1;
                    out.push(' ');
                }
                _ => {
                    self.i += 1;
                    out.push(ch);
                }
            }
        }
        out
    }

    fn command(&mut self) -> String {
        self.i += 1; // the backslash
        let start = self.i;
        while self.s.get(self.i).is_some_and(|ch| ch.is_ascii_alphabetic()) {
            self.i += 1;
        }
        if start == self.i {
            // \, \; \\ \{ and friends
            let ch = self.s.get(self.i).copied().unwrap_or(' ');
            self.i += 1;
            return match ch {
                '\\' => "\n".into(),
                ',' | ';' | ':' | ' ' => " ".into(),
                '!' => String::new(),
                other => other.to_string(),
            };
        }
        let name: String = self.s[start..self.i].iter().collect();
        match name.as_str() {
            "frac" | "dfrac" | "tfrac" | "cfrac" => {
                let (a, b) = (self.arg(), self.arg());
                let wrap = |t: String| if t.chars().all(|ch| ch.is_alphanumeric() || "².³°".contains(ch)) { t } else { format!("({t})") };
                format!("{}/{}", wrap(a), wrap(b))
            }
            "sqrt" => {
                let mut root = "√".to_string();
                if self.s.get(self.i) == Some(&'[') {
                    self.i += 1;
                    let n = self.until(']');
                    root = format!("{}√", shifted(&n, SUPER).unwrap_or(n));
                }
                let a = self.arg();
                if a.chars().count() == 1 { format!("{root}{a}") } else { format!("{root}({a})") }
            }
            "binom" => {
                let (a, b) = (self.arg(), self.arg());
                format!("C({a}, {b})")
            }
            "text" | "textbf" | "textit" | "mathrm" | "mathbf" | "mathit" | "mathsf" | "mathtt" | "mathcal" | "mathbb" | "operatorname" | "boxed" | "boldsymbol" | "underline" | "mbox" => {
                let a = self.arg();
                match (name.as_str(), a.as_str()) {
                    ("mathbb", "R") => "ℝ".into(),
                    ("mathbb", "N") => "ℕ".into(),
                    ("mathbb", "Z") => "ℤ".into(),
                    ("mathbb", "Q") => "ℚ".into(),
                    ("mathbb", "C") => "ℂ".into(),
                    _ => a,
                }
            }
            "overline" | "bar" => self.arg() + "\u{305}",
            "hat" => self.arg() + "\u{302}",
            "vec" => self.arg() + "\u{20D7}",
            "dot" => self.arg() + "\u{307}",
            "begin" | "end" => {
                self.arg();
                String::new()
            }
            _ => match SYMBOLS.iter().find(|(k, _)| *k == name) {
                Some((_, v)) => v.to_string(),
                None => name, // \sin, \log, \lim and anything new
            },
        }
    }
}

pub fn to_text(tex: &str) -> String {
    let mut t = Tex { s: tex.trim().chars().collect(), i: 0 };
    let mut out = String::new();
    while t.i < t.s.len() {
        // a stray closing brace ends `until` early: carry on after it
        out += &t.until('}');
    }
    out.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::to_text;

    #[test]
    fn everyday_maths() {
        assert_eq!(to_text(r"x^2 + y^{10} \leq z_1"), "x² + y¹⁰ ≤ z₁");
        assert_eq!(to_text(r"\frac{a}{b} = \frac{x+1}{2}"), "a/b = (x+1)/2");
        assert_eq!(to_text(r"x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}"), "x = (-b ± √(b² - 4ac))/2a");
        assert_eq!(to_text(r"E = mc^2 \text{ joules}"), "E = mc²  joules");
        assert_eq!(to_text(r"\sin(\theta) \to 90^\circ"), "sin(θ) → 90°");
    }

    #[test]
    fn many_lines_and_broken_input() {
        assert_eq!(to_text(r"\begin{aligned} a &= 1 \\ b &= 2 \end{aligned}"), "a = 1\nb = 2");
        assert_eq!(to_text(r"\frac{a"), "a/");
        assert_eq!(to_text("a } b"), "a  b");
        assert_eq!(to_text("\\"), "");
    }
}
