use crate::{ItemAction, LauncherItem};

pub struct SymbolEntry {
    pub glyph: &'static str,
    pub name: &'static str,
    pub keywords: &'static str,
    pub is_emoji: bool,
}

const SYMBOLS: &[SymbolEntry] = &[
    // Math & technical symbols
    SymbolEntry { glyph: "@", name: "At sign (Arroba)", keywords: "at arroba email mail", is_emoji: false },
    SymbolEntry { glyph: "Ω", name: "Ohm / Omega", keywords: "ohm omega resistance resistencia", is_emoji: false },
    SymbolEntry { glyph: "π", name: "Pi", keywords: "pi math circle circulo", is_emoji: false },
    SymbolEntry { glyph: "τ", name: "Tau (Tao)", keywords: "tau tao math 2pi", is_emoji: false },
    SymbolEntry { glyph: "λ", name: "Lambda", keywords: "lambda function funcion", is_emoji: false },
    SymbolEntry { glyph: "μ", name: "Micro / Mu", keywords: "micro mu", is_emoji: false },
    SymbolEntry { glyph: "Σ", name: "Sigma (Sum)", keywords: "sigma sum suma sumatoria", is_emoji: false },
    SymbolEntry { glyph: "Δ", name: "Delta", keywords: "delta diff cambio", is_emoji: false },
    SymbolEntry { glyph: "∞", name: "Infinity", keywords: "infinity infinito inf", is_emoji: false },
    SymbolEntry { glyph: "±", name: "Plus-Minus", keywords: "plus minus mas menos", is_emoji: false },
    SymbolEntry { glyph: "≈", name: "Approximately", keywords: "approx aproximadamente casi", is_emoji: false },
    SymbolEntry { glyph: "≠", name: "Not Equal", keywords: "not equal distinto diferente", is_emoji: false },
    SymbolEntry { glyph: "≤", name: "Less or Equal", keywords: "less equal menor igual", is_emoji: false },
    SymbolEntry { glyph: "≥", name: "Greater or Equal", keywords: "greater equal mayor igual", is_emoji: false },
    SymbolEntry { glyph: "√", name: "Square Root", keywords: "sqrt root raiz cuadrada", is_emoji: false },
    SymbolEntry { glyph: "°", name: "Degree", keywords: "degree grado celsius", is_emoji: false },
    SymbolEntry { glyph: "×", name: "Multiply", keywords: "multiply multiplicar por", is_emoji: false },
    SymbolEntry { glyph: "÷", name: "Divide", keywords: "divide dividir", is_emoji: false },
    SymbolEntry { glyph: "→", name: "Right Arrow", keywords: "right arrow flecha derecha", is_emoji: false },
    SymbolEntry { glyph: "←", name: "Left Arrow", keywords: "left arrow flecha izquierda", is_emoji: false },
    SymbolEntry { glyph: "↑", name: "Up Arrow", keywords: "up arrow flecha arriba", is_emoji: false },
    SymbolEntry { glyph: "↓", name: "Down Arrow", keywords: "down arrow flecha abajo", is_emoji: false },
    SymbolEntry { glyph: "↔", name: "Left-Right Arrow", keywords: "both arrow flecha doble", is_emoji: false },
    SymbolEntry { glyph: "✓", name: "Checkmark", keywords: "check ok tick tilde", is_emoji: false },
    SymbolEntry { glyph: "✗", name: "Cross Mark", keywords: "cross x no", is_emoji: false },
    SymbolEntry { glyph: "⌘", name: "Command", keywords: "command cmd mac", is_emoji: false },
    SymbolEntry { glyph: "©", name: "Copyright", keywords: "copyright copy", is_emoji: false },
    SymbolEntry { glyph: "™", name: "Trademark", keywords: "trademark tm marca", is_emoji: false },
    SymbolEntry { glyph: "€", name: "Euro", keywords: "euro eur moneda", is_emoji: false },
    SymbolEntry { glyph: "£", name: "Pound", keywords: "pound libra gbp", is_emoji: false },
    SymbolEntry { glyph: "₿", name: "Bitcoin", keywords: "bitcoin btc crypto cripto", is_emoji: false },
    // Emojis
    SymbolEntry { glyph: "🔥", name: "Fire", keywords: "fire fuego hot lit", is_emoji: true },
    SymbolEntry { glyph: "🚀", name: "Rocket", keywords: "rocket cohete launch deploy", is_emoji: true },
    SymbolEntry { glyph: "✅", name: "Check Mark", keywords: "check done listo ok", is_emoji: true },
    SymbolEntry { glyph: "❌", name: "Cross Mark", keywords: "cross error fail mal", is_emoji: true },
    SymbolEntry { glyph: "⚡", name: "Lightning", keywords: "zap rayo fast rapido", is_emoji: true },
    SymbolEntry { glyph: "💡", name: "Light Bulb", keywords: "idea bulb foco", is_emoji: true },
    SymbolEntry { glyph: "🎉", name: "Party Popper", keywords: "party fiesta tada celebracion", is_emoji: true },
    SymbolEntry { glyph: "👀", name: "Eyes", keywords: "eyes ojos mirar look", is_emoji: true },
    SymbolEntry { glyph: "❤️", name: "Red Heart", keywords: "heart corazon love amor", is_emoji: true },
    SymbolEntry { glyph: "👍", name: "Thumbs Up", keywords: "thumbs up ok like bien", is_emoji: true },
    SymbolEntry { glyph: "😂", name: "Face with Tears of Joy", keywords: "joy laugh risa jaja", is_emoji: true },
    SymbolEntry { glyph: "🤔", name: "Thinking Face", keywords: "thinking pensando hmm", is_emoji: true },
    SymbolEntry { glyph: "🦀", name: "Crab (Rust)", keywords: "crab rust ferris cangrejo", is_emoji: true },
    SymbolEntry { glyph: "💻", name: "Laptop", keywords: "laptop code dev pc", is_emoji: true },
    SymbolEntry { glyph: "🐛", name: "Bug", keywords: "bug bicho error", is_emoji: true },
    SymbolEntry { glyph: "✨", name: "Sparkles", keywords: "sparkles brillo magia stars", is_emoji: true },
    SymbolEntry { glyph: "📌", name: "Pushpin", keywords: "pin fijar", is_emoji: true },
    SymbolEntry { glyph: "🔒", name: "Locked", keywords: "lock candado security seguridad", is_emoji: true },
];

/// Returns scored `(score, LauncherItem)` matches for direct symbol/emoji search.
/// Requires at least 2 characters (or exact glyph match) so 1-letter app searches stay clean.
pub fn search_symbols_scored(query: &str) -> Vec<(i32, LauncherItem)> {
    let trimmed = query.trim().to_lowercase();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let char_count = trimmed.chars().count();
    let mut matches = Vec::new();

    for entry in SYMBOLS {
        let score = if entry.glyph == trimmed {
            120
        } else if char_count < 2 {
            continue;
        } else if entry
            .keywords
            .split_whitespace()
            .any(|kw| kw == trimmed)
        {
            95
        } else if entry
            .keywords
            .split_whitespace()
            .any(|kw| kw.starts_with(&trimmed))
            || entry.name.to_lowercase().starts_with(&trimmed)
        {
            60
        } else {
            continue;
        };

        let subtitle = if entry.is_emoji {
            "Emoji · Copy"
        } else {
            "Symbol · Copy"
        };

        matches.push((
            score,
            LauncherItem {
                id: format!("sym:{}", entry.glyph),
                title: format!("{}   {}", entry.glyph, entry.name),
                subtitle: subtitle.to_owned(),
                action: ItemAction::CopyToClipboard(entry.glyph.to_owned()),
            },
        ));
    }

    matches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_requested_symbols_directly_by_spanish_and_english_aliases() {
        assert_eq!(search_symbols_scored("arroba")[0].1.action, ItemAction::CopyToClipboard("@".into()));
        assert_eq!(search_symbols_scored("ohm")[0].1.action, ItemAction::CopyToClipboard("Ω".into()));
        assert_eq!(search_symbols_scored("pi")[0].1.action, ItemAction::CopyToClipboard("π".into()));
        assert_eq!(search_symbols_scored("tao")[0].1.action, ItemAction::CopyToClipboard("τ".into()));
        assert_eq!(search_symbols_scored("rust")[0].1.action, ItemAction::CopyToClipboard("🦀".into()));
    }

    #[test]
    fn ignores_single_letter_queries_to_keep_app_search_clean() {
        assert!(search_symbols_scored("b").is_empty());
        assert_eq!(search_symbols_scored("@").len(), 1);
    }
}
