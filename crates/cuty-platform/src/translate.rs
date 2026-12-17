use cuty_core::percent_encode;
use cuty_core::translate::{
    TranslationResult, detect_es_en_pair, parse_google_translate_json,
};

/// Translates `text` between Spanish and English with automatic language detection
/// via `translate.googleapis.com` over native `winhttp.dll`.
pub fn translate_es_en(text: &str) -> Result<TranslationResult, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("Empty translation text".to_owned());
    }
    let (from_lang, to_lang) = detect_es_en_pair(trimmed);
    let encoded = percent_encode(trimmed);
    let path = format!("/translate_a/single?client=gtx&sl={from_lang}&tl={to_lang}&dt=t&q={encoded}");

    let json = crate::http::https_get_text("translate.googleapis.com", &path, 32 * 1024)?;
    let translated = parse_google_translate_json(&json)
        .ok_or_else(|| "Could not parse translation response".to_owned())?;

    Ok(TranslationResult {
        source: trimmed.to_owned(),
        translated,
        from_lang,
        to_lang,
    })
}
