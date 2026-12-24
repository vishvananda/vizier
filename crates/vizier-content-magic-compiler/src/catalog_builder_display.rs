//! Display templates for abilities that node lowering emitted.
//!
//! Oracle Grammar attributes each ability's Oracle source text when the card
//! compiles. The catalog builder resolves the card's name and each subtype
//! word to registry IDs. Tap, untap and mana symbols in the remaining text
//! become symbol tokens.

use vizier_content_magic::{
    CardNameId, DisplayTemplate, DisplayWord, DisplayWordValue, RulesTextToken, SubtypeId,
};

#[cfg(test)]
use crate::CompiledAbility;
use crate::{SourceDisplay, SourceToken};

/// Syntax form and mechanic of a spell ability that node lowering emitted.
pub(crate) const NODE_SPELL: &str = "oracle.spell";

/// Syntax form and mechanic of an activated ability that node lowering
/// emitted.
pub(crate) const NODE_ACTIVATED: &str = "oracle.activated";

/// Syntax form and mechanic of an Aura's enchant ability that node
/// lowering emitted. The catalog marks it as the Aura spell.
pub(crate) const NODE_ENCHANT: &str = "oracle.enchant";

/// Syntax form and mechanic of a triggered ability that node lowering
/// emitted.
pub(crate) const NODE_TRIGGERED: &str = "oracle.triggered";

/// Syntax form and mechanic of a static ability that node lowering emitted.
pub(crate) const NODE_STATIC: &str = "oracle.static";

/// Syntax form and mechanic of a replacement ability that node lowering
/// emitted.
pub(crate) const NODE_REPLACEMENT: &str = "oracle.replacement";

/// Whether node lowering emitted this ability, so that its rules text is a
/// template and not decoded from its programs.
#[cfg(test)]
pub(crate) fn is_node_lowered(ability: &CompiledAbility) -> bool {
    ability.display.is_some()
}

/// The subtype names a display names, for the catalog's registries.
pub(crate) fn subtypes(display: &SourceDisplay) -> impl Iterator<Item = &str> {
    display.tokens.iter().filter_map(|token| match token {
        SourceToken::Subtype { name, .. } => Some(name.as_str()),
        SourceToken::Fixed(_) | SourceToken::SelfName { .. } => None,
    })
}

/// Resolve an attributed display to the definition's template.
///
/// Returns `None` when `subtype` finds no registry entry for a subtype.
pub(crate) fn template(
    display: &SourceDisplay,
    name: CardNameId,
    subtype: impl Fn(&str) -> Option<SubtypeId>,
) -> Option<DisplayTemplate> {
    let tokens = display
        .tokens
        .iter()
        .map(|token| {
            Some(match token {
                SourceToken::Fixed(token) => token.clone(),
                SourceToken::SelfName { short: false } => RulesTextToken::CardName(name),
                SourceToken::SelfName { short: true } => RulesTextToken::ShortCardName(name),
                SourceToken::Subtype {
                    name,
                    form,
                    article,
                    text,
                } => RulesTextToken::Word(DisplayWord {
                    value: DisplayWordValue::Subtype(subtype(name)?),
                    form: *form,
                    article: *article,
                    text: text.clone(),
                }),
            })
        })
        .collect::<Option<_>>()?;
    Some(DisplayTemplate { tokens })
}

/// Append source text, with tap, untap and mana symbols as symbol tokens.
#[cfg(any(test, feature = "oracle-grammar"))]
pub(crate) fn push_text(text: &str, tokens: &mut Vec<SourceToken>) {
    let mut pending = String::new();
    let mut rest = text;
    while let Some(next) = rest.chars().next() {
        if let Some((token, after)) = symbol(rest) {
            if !pending.is_empty() {
                tokens.push(SourceToken::Fixed(RulesTextToken::Text(std::mem::take(
                    &mut pending,
                ))));
            }
            tokens.push(SourceToken::Fixed(token));
            rest = after;
        } else {
            pending.push(next);
            rest = &rest[next.len_utf8()..];
        }
    }
    if !pending.is_empty() {
        tokens.push(SourceToken::Fixed(RulesTextToken::Text(pending)));
    }
}

/// A `{T}`, `{Q}` or mana symbol at the start of `rest`.
#[cfg(any(test, feature = "oracle-grammar"))]
fn symbol(rest: &str) -> Option<(RulesTextToken, &str)> {
    let inner = rest.strip_prefix('{')?;
    let (symbol, after) = inner.split_once('}')?;
    let token = match symbol {
        "T" => RulesTextToken::TapSymbol,
        "Q" => RulesTextToken::UntapSymbol,
        _ => RulesTextToken::ManaSymbol(super::costs::parse_mana_symbol(symbol).ok()?),
    };
    Some((token, after))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_content_magic::{DisplayWordForm, ManaKind, ManaSymbol};

    #[test]
    fn symbols_in_source_text_become_tokens() {
        let mut tokens = Vec::new();
        push_text("{2}{R}, {T}: Draw a card. {E}", &mut tokens);
        assert_eq!(
            tokens,
            [
                RulesTextToken::ManaSymbol(ManaSymbol::Generic(2)),
                RulesTextToken::ManaSymbol(ManaSymbol::Kind(ManaKind::Red)),
                RulesTextToken::Text(", ".to_owned()),
                RulesTextToken::TapSymbol,
                RulesTextToken::Text(": Draw a card. {E}".to_owned()),
            ]
            .map(SourceToken::Fixed)
        );
    }

    #[test]
    fn names_and_subtypes_resolve_to_registry_ids() {
        let island = SubtypeId::from_index(4);
        let lookup = |name: &str| (name == "Island").then_some(island);
        let name = CardNameId::from_index(3);
        let subtype = |name: &str| SourceToken::Subtype {
            name: name.to_owned(),
            form: DisplayWordForm::Singular,
            article: true,
            text: name.to_owned(),
        };
        let display = SourceDisplay {
            tokens: vec![
                SourceToken::SelfName { short: true },
                SourceToken::Fixed(RulesTextToken::Text(" destroys an ".to_owned())),
                subtype("Island"),
            ],
        };
        assert_eq!(subtypes(&display).collect::<Vec<_>>(), ["Island"]);
        assert_eq!(
            template(&display, name, lookup).unwrap().tokens,
            [
                RulesTextToken::ShortCardName(name),
                RulesTextToken::Text(" destroys an ".to_owned()),
                RulesTextToken::Word(DisplayWord {
                    value: DisplayWordValue::Subtype(island),
                    form: DisplayWordForm::Singular,
                    article: true,
                    text: "Island".to_owned(),
                }),
            ]
        );
        let unknown = SourceDisplay {
            tokens: vec![subtype("Goblin")],
        };
        assert_eq!(template(&unknown, name, lookup), None);
    }
}
