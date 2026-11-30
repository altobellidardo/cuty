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
    // Greek letters
    SymbolEntry { glyph: "α", name: "Alpha (Alfa)", keywords: "alpha alfa greek griega", is_emoji: false },
    SymbolEntry { glyph: "β", name: "Beta", keywords: "beta greek griega", is_emoji: false },
    SymbolEntry { glyph: "γ", name: "Gamma", keywords: "gamma gama greek griega", is_emoji: false },
    SymbolEntry { glyph: "δ", name: "Delta (lowercase)", keywords: "delta greek griega", is_emoji: false },
    SymbolEntry { glyph: "ε", name: "Epsilon", keywords: "epsilon greek griega", is_emoji: false },
    SymbolEntry { glyph: "θ", name: "Theta", keywords: "theta teta angle angulo greek griega", is_emoji: false },
    SymbolEntry { glyph: "φ", name: "Phi (Fi)", keywords: "phi fi golden greek griega", is_emoji: false },
    SymbolEntry { glyph: "ψ", name: "Psi", keywords: "psi greek griega", is_emoji: false },
    SymbolEntry { glyph: "ω", name: "Omega (lowercase)", keywords: "omega angular greek griega", is_emoji: false },
    SymbolEntry { glyph: "σ", name: "Sigma (lowercase)", keywords: "sigma std dev greek griega", is_emoji: false },
    SymbolEntry { glyph: "ρ", name: "Rho", keywords: "rho ro density densidad greek griega", is_emoji: false },
    SymbolEntry { glyph: "η", name: "Eta", keywords: "eta efficiency eficiencia greek griega", is_emoji: false },
    // Programming, logic & typography
    SymbolEntry { glyph: "⇒", name: "Implies (Fat Arrow)", keywords: "implies implica fat arrow flecha", is_emoji: false },
    SymbolEntry { glyph: "⇔", name: "If and Only If", keywords: "iff equiv si y solo si", is_emoji: false },
    SymbolEntry { glyph: "≡", name: "Identical / Congruent", keywords: "identical identico triple equal mod", is_emoji: false },
    SymbolEntry { glyph: "∈", name: "Element Of", keywords: "in element pertenece set conjunto", is_emoji: false },
    SymbolEntry { glyph: "∉", name: "Not Element Of", keywords: "notin no pertenece set", is_emoji: false },
    SymbolEntry { glyph: "∀", name: "For All", keywords: "forall para todo logic logica", is_emoji: false },
    SymbolEntry { glyph: "∃", name: "Exists", keywords: "exists existe logic logica", is_emoji: false },
    SymbolEntry { glyph: "¬", name: "Logical Not", keywords: "not negacion logic logica", is_emoji: false },
    SymbolEntry { glyph: "∧", name: "Logical And", keywords: "and conjuncion logic logica", is_emoji: false },
    SymbolEntry { glyph: "∨", name: "Logical Or", keywords: "or disyuncion logic logica", is_emoji: false },
    SymbolEntry { glyph: "∅", name: "Empty Set / Null", keywords: "empty vacio null nil set", is_emoji: false },
    SymbolEntry { glyph: "⊂", name: "Subset", keywords: "subset subconjunto set", is_emoji: false },
    SymbolEntry { glyph: "∪", name: "Union", keywords: "union set conjunto", is_emoji: false },
    SymbolEntry { glyph: "∩", name: "Intersection", keywords: "intersection interseccion set", is_emoji: false },
    SymbolEntry { glyph: "•", name: "Bullet", keywords: "bullet punto dot lista", is_emoji: false },
    SymbolEntry { glyph: "—", name: "Em Dash", keywords: "emdash dash guion largo raya", is_emoji: false },
    SymbolEntry { glyph: "…", name: "Ellipsis", keywords: "ellipsis puntos suspensivos", is_emoji: false },
    SymbolEntry { glyph: "§", name: "Section", keywords: "section seccion", is_emoji: false },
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
    SymbolEntry { glyph: "🎯", name: "Direct Hit", keywords: "target objetivo goal meta", is_emoji: true },
    SymbolEntry { glyph: "🧠", name: "Brain", keywords: "brain cerebro smart ia", is_emoji: true },
    SymbolEntry { glyph: "⚙️", name: "Gear", keywords: "gear config settings engranaje", is_emoji: true },
    SymbolEntry { glyph: "📦", name: "Package", keywords: "package paquete box build release", is_emoji: true },
    SymbolEntry { glyph: "🔧", name: "Wrench", keywords: "wrench fix herramienta tool", is_emoji: true },
    SymbolEntry { glyph: "📝", name: "Memo", keywords: "memo nota note docs escribir", is_emoji: true },
    SymbolEntry { glyph: "🔍", name: "Magnifying Glass", keywords: "search buscar lupa find", is_emoji: true },
    SymbolEntry { glyph: "⚠️", name: "Warning", keywords: "warning alerta cuidado warn", is_emoji: true },
    SymbolEntry { glyph: "🚧", name: "Construction", keywords: "wip obra construccion", is_emoji: true },
    SymbolEntry { glyph: "🧪", name: "Test Tube", keywords: "test prueba lab experimento", is_emoji: true },
    SymbolEntry { glyph: "📊", name: "Bar Chart", keywords: "chart grafico stats metricas", is_emoji: true },
    SymbolEntry { glyph: "⏱️", name: "Stopwatch", keywords: "timer reloj tiempo perf", is_emoji: true },
    SymbolEntry { glyph: "🌍", name: "Globe", keywords: "globe mundo web earth", is_emoji: true },
    SymbolEntry { glyph: "🔗", name: "Link", keywords: "link enlace url cadena", is_emoji: true },
    SymbolEntry { glyph: "📋", name: "Clipboard", keywords: "clipboard portapapeles copiar", is_emoji: true },
    SymbolEntry { glyph: "🎨", name: "Artist Palette", keywords: "palette color arte design", is_emoji: true },
    SymbolEntry { glyph: "🙏", name: "Folded Hands", keywords: "thanks gracias please porfavor", is_emoji: true },
    SymbolEntry { glyph: "👏", name: "Clapping Hands", keywords: "clap aplauso bravo", is_emoji: true },
    SymbolEntry { glyph: "😎", name: "Smiling Face with Sunglasses", keywords: "cool lentes facha", is_emoji: true },
    SymbolEntry { glyph: "🤯", name: "Exploding Head", keywords: "mindblown wow mente", is_emoji: true },
    SymbolEntry { glyph: "😅", name: "Grinning Face with Sweat", keywords: "sweat uy nervios", is_emoji: true },
    SymbolEntry { glyph: "☕", name: "Hot Beverage", keywords: "coffee cafe", is_emoji: true },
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
            || starts_with_ignore_case(entry.name, &trimmed)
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
                title: entry.name.to_owned(),
                subtitle: subtitle.to_owned(),
                aliases: Vec::new(),
                action: ItemAction::CopyToClipboard(entry.glyph.to_owned()),
            },
        ));
    }

    matches
}

/// Zero-allocation case-insensitive prefix check (assumes `prefix_lower` is already lowercase).
fn starts_with_ignore_case(haystack: &str, prefix_lower: &str) -> bool {
    let mut h_chars = haystack.chars().flat_map(char::to_lowercase);
    for p in prefix_lower.chars() {
        if h_chars.next() != Some(p) {
            return false;
        }
    }
    true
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
        assert_eq!(search_symbols_scored("alfa")[0].1.action, ItemAction::CopyToClipboard("α".into()));
        assert_eq!(search_symbols_scored("forall")[0].1.action, ItemAction::CopyToClipboard("∀".into()));
        assert_eq!(search_symbols_scored("cafe")[0].1.action, ItemAction::CopyToClipboard("☕".into()));
    }

    #[test]
    fn ignores_single_letter_queries_to_keep_app_search_clean() {
        assert!(search_symbols_scored("b").is_empty());
        assert_eq!(search_symbols_scored("@").len(), 1);
    }
}
