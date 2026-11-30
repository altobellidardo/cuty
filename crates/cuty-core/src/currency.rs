use crate::{ItemAction, LauncherItem};

/// Buy ("compra") and sell ("venta") pair in ARS for one dollar tier.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RatePair {
    pub compra: f64,
    pub venta: f64,
}

/// Cached Argentina USD exchange rates (both compra and venta in ARS).
#[derive(Debug, Clone, PartialEq)]
pub struct DollarRates {
    pub blue: RatePair,
    pub oficial: RatePair,
    pub cripto: RatePair,
    pub updated_at_epoch: u64,
}

impl DollarRates {
    pub fn to_tsv(&self) -> String {
        format!(
            "updated_at\t{}\n\
             blue_compra\t{}\nblue_venta\t{}\n\
             oficial_compra\t{}\noficial_venta\t{}\n\
             cripto_compra\t{}\ncripto_venta\t{}\n",
            self.updated_at_epoch,
            self.blue.compra,
            self.blue.venta,
            self.oficial.compra,
            self.oficial.venta,
            self.cripto.compra,
            self.cripto.venta,
        )
    }

    pub fn from_tsv(content: &str) -> Option<Self> {
        let mut blue_c = None;
        let mut blue_v = None;
        let mut oficial_c = None;
        let mut oficial_v = None;
        let mut cripto_c = None;
        let mut cripto_v = None;
        let mut updated_at_epoch = 0u64;

        for line in content.lines() {
            let Some((k, v)) = line.split_once('\t') else {
                continue;
            };
            match k.trim() {
                "blue_compra" => blue_c = v.trim().parse::<f64>().ok(),
                "blue_venta" => blue_v = v.trim().parse::<f64>().ok(),
                "oficial_compra" => oficial_c = v.trim().parse::<f64>().ok(),
                "oficial_venta" => oficial_v = v.trim().parse::<f64>().ok(),
                "cripto_compra" => cripto_c = v.trim().parse::<f64>().ok(),
                "cripto_venta" => cripto_v = v.trim().parse::<f64>().ok(),
                "updated_at" => updated_at_epoch = v.trim().parse::<u64>().unwrap_or(0),
                _ => {}
            }
        }

        Some(Self {
            blue: RatePair {
                compra: blue_c?,
                venta: blue_v?,
            },
            oficial: RatePair {
                compra: oficial_c?,
                venta: oficial_v?,
            },
            cripto: RatePair {
                compra: cripto_c?,
                venta: cripto_v?,
            },
            updated_at_epoch,
        })
    }

    /// Parses the JSON array returned by `https://dolarapi.com/v1/dolares` without external crates.
    pub fn parse_dolarapi_json(json: &str, now_epoch: u64) -> Option<Self> {
        let mut blue = None;
        let mut oficial = None;
        let mut cripto = None;

        for obj in json.split('{').skip(1) {
            let block = obj.split('}').next().unwrap_or(obj);
            let casa = extract_json_string(block, "casa")?;
            let compra = extract_json_number(block, "compra");
            let venta = extract_json_number(block, "venta");

            if let (Some(c), Some(v)) = (compra, venta)
                && c > 0.0
                && v > 0.0
            {
                let pair = RatePair {
                    compra: c,
                    venta: v,
                };
                match casa.as_str() {
                    "blue" => blue = Some(pair),
                    "oficial" => oficial = Some(pair),
                    "cripto" => cripto = Some(pair),
                    _ => {}
                }
            }
        }

        Some(Self {
            blue: blue?,
            oficial: oficial?,
            cripto: cripto?,
            updated_at_epoch: now_epoch,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CurrencyQuery {
    RatesOverview,
    UsdToArs(f64),
    ArsToUsd(f64),
}

/// Detects direct currency queries without requiring any `/` prefix:
/// - `dolar` / `usd` -> live overview of Blue, Oficial, Cripto
/// - `100 usd` / `usd 100` / `100 dolares` -> USD to ARS
/// - `50000 ars` / `50k ars` / `ars 50000` / `50000 pesos` -> ARS to USD
pub fn parse_currency_query(query: &str) -> Option<CurrencyQuery> {
    let trimmed = query.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return None;
    }

    if matches!(
        trimmed.as_str(),
        "dolar" | "dólar" | "dolares" | "usd" | "blue" | "cripto"
    ) {
        return Some(CurrencyQuery::RatesOverview);
    }

    let parts: Vec<&str> = trimmed.split_whitespace().collect();
    if parts.len() == 2 {
        if let Some(amount) = parse_amount(parts[0]) {
            if is_usd_unit(parts[1]) {
                return Some(CurrencyQuery::UsdToArs(amount));
            }
            if is_ars_unit(parts[1]) {
                return Some(CurrencyQuery::ArsToUsd(amount));
            }
        }
        if let Some(amount) = parse_amount(parts[1]) {
            if is_usd_unit(parts[0]) {
                return Some(CurrencyQuery::UsdToArs(amount));
            }
            if is_ars_unit(parts[0]) {
                return Some(CurrencyQuery::ArsToUsd(amount));
            }
        }
    }

    // Also handle compact forms like `100usd` or `50kars`.
    if parts.len() == 1 {
        for suffix in ["usd", "u$s", "dolares", "dolar"] {
            if let Some(num) = trimmed.strip_suffix(suffix)
                && let Some(amount) = parse_amount(num)
            {
                return Some(CurrencyQuery::UsdToArs(amount));
            }
        }
        for suffix in ["ars", "pesos"] {
            if let Some(num) = trimmed.strip_suffix(suffix)
                && let Some(amount) = parse_amount(num)
            {
                return Some(CurrencyQuery::ArsToUsd(amount));
            }
        }
    }

    None
}

pub fn resolve_currency(query: &str, rates: Option<&DollarRates>) -> Vec<LauncherItem> {
    let Some(parsed) = parse_currency_query(query) else {
        return Vec::new();
    };

    let Some(rates) = rates else {
        return vec![LauncherItem {
            id: "fx:loading".into(),
            title: "Fetching Argentina USD rates...".into(),
            subtitle: "dolarapi.com".into(),
            aliases: Vec::new(),
            action: ItemAction::ReloadApps,
        }];
    };

    let tiers = [
        ("Dólar Oficial", rates.oficial),
        ("Dólar Blue", rates.blue),
        ("Dólar Cripto", rates.cripto),
    ];

    tiers
        .into_iter()
        .map(|(label, pair)| match parsed {
            CurrencyQuery::RatesOverview => LauncherItem {
                id: format!("fx:{label}"),
                title: format!("{label}   $ {}", format_money(pair.venta)),
                subtitle: format!("Compra $ {} · Enter to copy", format_money(pair.compra)),
                aliases: Vec::new(),
                action: ItemAction::CopyToClipboard(format_plain(pair.venta)),
            },
            CurrencyQuery::UsdToArs(usd) => {
                let venta_ars = usd * pair.venta;
                let compra_ars = usd * pair.compra;
                LauncherItem {
                    id: format!("fx:{label}"),
                    title: format!("$ {}", format_money(venta_ars)),
                    subtitle: format!("Compra $ {} · Copy", format_money(compra_ars)),
                    aliases: Vec::new(),
                    action: ItemAction::CopyToClipboard(format_plain(venta_ars)),
                }
            }
            CurrencyQuery::ArsToUsd(ars) => {
                let venta_usd = ars / pair.venta;
                let compra_usd = ars / pair.compra;
                LauncherItem {
                    id: format!("fx:{label}"),
                    title: format!("US$ {}", format_money(venta_usd)),
                    subtitle: format!("Compra US$ {} · Copy", format_money(compra_usd)),
                    aliases: Vec::new(),
                    action: ItemAction::CopyToClipboard(format_plain(venta_usd)),
                }
            }
        })
        .collect()
}

fn is_usd_unit(token: &str) -> bool {
    matches!(
        token,
        "usd" | "u$s" | "us$" | "dolar" | "dolares" | "dollar" | "dollars"
    )
}

fn is_ars_unit(token: &str) -> bool {
    matches!(token, "ars" | "peso" | "pesos")
}

fn parse_amount(raw: &str) -> Option<f64> {
    let cleaned = raw.trim().trim_start_matches('$').replace(',', ".");
    let (num_str, mult) = if let Some(n) = cleaned.strip_suffix('k') {
        (n, 1_000.0)
    } else if let Some(n) = cleaned.strip_suffix('m') {
        (n, 1_000_000.0)
    } else {
        (cleaned.as_str(), 1.0)
    };
    let val = num_str.parse::<f64>().ok()?;
    if val.is_finite() && val > 0.0 {
        Some(val * mult)
    } else {
        None
    }
}

fn format_plain(value: f64) -> String {
    if (value - value.round()).abs() < 0.005 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.2}")
    }
}

fn format_money(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    let whole = rounded.trunc() as i64;
    let cents = ((rounded.fract().abs()) * 100.0).round() as u32;

    let digits = whole.abs().to_string();
    let mut with_sep = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            with_sep.push('.');
        }
        with_sep.push(ch);
    }
    let formatted_whole: String = with_sep.chars().rev().collect();

    if cents == 0 {
        formatted_whole
    } else {
        format!("{formatted_whole},{cents:02}")
    }
}

fn extract_json_string(block: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let after_key = block.split_once(&needle)?.1;
    let after_colon = after_key.split_once(':')?.1.trim_start();
    let after_quote = after_colon.strip_prefix('"')?;
    let end = after_quote.find('"')?;
    Some(after_quote[..end].to_owned())
}

fn extract_json_number(block: &str, key: &str) -> Option<f64> {
    let needle = format!("\"{key}\"");
    let after_key = block.split_once(&needle)?.1;
    let after_colon = after_key.split_once(':')?.1.trim_start();
    let num_end = after_colon
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(after_colon.len());
    after_colon[..num_end].parse::<f64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dolarapi_json_payload_with_compra_and_venta() {
        let sample = r#"[
            {"moneda":"USD","casa":"oficial","nombre":"Oficial","compra":1100.5,"venta":1150.0},
            {"moneda":"USD","casa":"blue","nombre":"Blue","compra":1280,"venta":1300},
            {"moneda":"USD","casa":"cripto","nombre":"Cripto","compra":1290,"venta":1315.5}
        ]"#;

        let rates = DollarRates::parse_dolarapi_json(sample, 1700000000).expect("parse rates");
        assert_eq!(rates.oficial.compra, 1100.5);
        assert_eq!(rates.oficial.venta, 1150.0);
        assert_eq!(rates.blue.compra, 1280.0);
        assert_eq!(rates.blue.venta, 1300.0);
        assert_eq!(rates.cripto.compra, 1290.0);
        assert_eq!(rates.cripto.venta, 1315.5);

        let roundtrip = DollarRates::from_tsv(&rates.to_tsv()).expect("roundtrip");
        assert_eq!(roundtrip, rates);
    }

    #[test]
    fn parses_usd_ars_and_overview_queries() {
        assert_eq!(
            parse_currency_query("dolar"),
            Some(CurrencyQuery::RatesOverview)
        );
        assert_eq!(
            parse_currency_query("100 usd"),
            Some(CurrencyQuery::UsdToArs(100.0))
        );
        assert_eq!(
            parse_currency_query("usd 250"),
            Some(CurrencyQuery::UsdToArs(250.0))
        );
        assert_eq!(
            parse_currency_query("50k ars"),
            Some(CurrencyQuery::ArsToUsd(50_000.0))
        );
        assert_eq!(parse_currency_query("brave"), None);
    }

    #[test]
    fn converts_usd_to_ars_showing_compra_and_venta() {
        let rates = DollarRates {
            blue: RatePair {
                compra: 1280.0,
                venta: 1300.0,
            },
            oficial: RatePair {
                compra: 1100.0,
                venta: 1150.0,
            },
            cripto: RatePair {
                compra: 1290.0,
                venta: 1315.0,
            },
            updated_at_epoch: 1,
        };
        let items = resolve_currency("100 usd", Some(&rates));
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].id, "fx:Dólar Oficial");
        assert_eq!(items[0].title, "$ 115.000");
        assert!(items[0].subtitle.contains("Compra $ 110.000"));
        assert_eq!(items[1].id, "fx:Dólar Blue");
        assert_eq!(items[1].title, "$ 130.000");
        assert!(items[1].subtitle.contains("Compra $ 128.000"));
        assert_eq!(items[1].action, ItemAction::CopyToClipboard("130000".into()));
    }
}
