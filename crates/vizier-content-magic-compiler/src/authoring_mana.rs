//! Fast authoring-field checks share the source, typed-cost and rendering owners.
use crate::{ManaColor, ManaCostExpr, ManaSymbol};
use serde::Serialize;

pub const MAX_AUTHORING_COST_BYTES: usize = 2048;
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AuthoringManaCost {
    /// None is no printed cost; Some("{0}") is a printed zero cost.
    pub text: Option<String>,
    pub symbols: Vec<String>,
    pub colors: Vec<&'static str>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AuthoringManaError {
    pub source_start: usize,
    pub source_end: usize,
    pub reason: &'static str,
}

/// Parses braced source notation and renders the same typed symbols canonically.
/// Empty text is absence, never an implicit printed zero cost. Color identity
/// and color indicators are separate from these ordinary cost-derived colors.
///
/// # Errors
/// Returns a UTF-8 byte range for invalid syntax, unsupported symbols or limits.
pub fn parse_authoring_mana_cost(
    value: Option<&str>,
) -> Result<AuthoringManaCost, AuthoringManaError> {
    let value = value.unwrap_or("");
    if value.len() > MAX_AUTHORING_COST_BYTES {
        return Err(error(0, value.len(), "cost_limit"));
    }
    let mut typed = Vec::<ManaSymbol>::new();
    let mut start = 0;
    while start < value.len() {
        let rest = &value[start..];
        let Some(end) = rest.find('}').map(|end| start + end + 1) else {
            return Err(error(start, value.len(), "invalid_mana_cost"));
        };
        let token = &value[start..end];
        let symbols = crate::source::parse_mana_cost(token)
            .map_err(|_| error(start, end, "invalid_mana_cost"))?;
        let [symbol] = symbols.as_slice() else {
            return Err(error(start, end, "invalid_mana_cost"));
        };
        typed.push(
            crate::catalog_builder::parse_mana_symbol(symbol)
                .map_err(|_| error(start, end, "unsupported_mana_symbol"))?,
        );
        start = end;
    }
    let text = typed
        .iter()
        .map(crate::mana_symbol_text)
        .collect::<String>();
    let symbols = typed
        .iter()
        .map(|symbol| {
            let text = crate::mana_symbol_text(symbol);
            text[1..text.len() - 1].to_owned()
        })
        .collect();
    let colors = crate::catalog_builder::colors_from_cost(&ManaCostExpr { symbols: typed });
    let colors = [
        (ManaColor::White, "W"),
        (ManaColor::Blue, "U"),
        (ManaColor::Black, "B"),
        (ManaColor::Red, "R"),
        (ManaColor::Green, "G"),
    ]
    .into_iter()
    .filter_map(|(color, name)| colors.contains(color).then_some(name))
    .collect();
    Ok(AuthoringManaCost {
        text: (!text.is_empty()).then_some(text),
        symbols,
        colors,
    })
}
fn error(source_start: usize, source_end: usize, reason: &'static str) -> AuthoringManaError {
    AuthoringManaError {
        source_start,
        source_end,
        reason,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn absence_zero_and_colorless_remain_distinct() {
        assert_eq!(parse_authoring_mana_cost(None).unwrap().text, None);
        assert_eq!(parse_authoring_mana_cost(Some("")).unwrap().text, None);
        let zero = parse_authoring_mana_cost(Some("{0}")).unwrap();
        assert_eq!(zero.text.as_deref(), Some("{0}"));
        assert_eq!(zero.symbols, ["0"]);
        for text in ["{0}", "{1}", "{C}", "{S}", "{X}"] {
            assert!(
                parse_authoring_mana_cost(Some(text))
                    .unwrap()
                    .colors
                    .is_empty()
            );
        }
    }
    #[test]
    fn all_supported_families_round_trip_through_typed_costs() {
        let cost = parse_authoring_mana_cost(Some("{02}{G/U}{B/P}{2/W}{G/W/P}{X}{S}{C}")).unwrap();
        assert_eq!(
            cost.text.as_deref(),
            Some("{2}{G/U}{B/P}{2/W}{G/W/P}{X}{S}{C}")
        );
        assert_eq!(
            cost.symbols,
            ["2", "G/U", "B/P", "2/W", "G/W/P", "X", "S", "C"]
        );
        assert_eq!(cost.colors, ["W", "U", "B", "G"]);
        assert_eq!(
            parse_authoring_mana_cost(cost.text.as_deref()).unwrap(),
            cost
        );
    }
    #[test]
    fn precise_utf8_ranges_for_invalid_or_unsupported_tokens() {
        for (text, start, end, reason) in [
            ("{B}{Y}", 3, 6, "unsupported_mana_symbol"),
            ("{B}{G/W/X}", 3, 10, "unsupported_mana_symbol"),
            ("{B}{é}", 3, 7, "invalid_mana_cost"),
            ("{B}é", 3, 5, "invalid_mana_cost"),
            ("2BB", 0, 3, "invalid_mana_cost"),
            ("{B}{", 3, 4, "invalid_mana_cost"),
        ] {
            assert_eq!(
                parse_authoring_mana_cost(Some(text)).unwrap_err(),
                error(start, end, reason),
                "{text}"
            );
        }
        assert_eq!(
            parse_authoring_mana_cost(Some(&"{B}".repeat(700)))
                .unwrap_err()
                .reason,
            "cost_limit"
        );
    }
}
