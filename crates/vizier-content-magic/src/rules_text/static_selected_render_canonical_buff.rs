use crate::{
    CardTypeChangeMode, DefinitionCatalog, NumberExpr, RulesTextToken, StaticOperation,
    StaticSelectorDefinition,
};

use super::super::fragments::{TokenBuilder, append_power_toughness_modifier};
use super::super::static_render::static_subject;
use super::super::token::TermCase;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Option<Vec<RulesTextToken>> {
    let (power, toughness, keywords, subtype) = buff_parts(operations)?;
    let mut output = TokenBuilder::default();
    output.extend(static_subject(catalog, Some(selector), true).ok()?.0);
    output.text(" gets ");
    append_power_toughness_modifier(
        &mut output,
        NumberExpr::Constant(*power),
        NumberExpr::Constant(*toughness),
    );
    output.text(if subtype.is_some() {
        ", has "
    } else {
        " and has "
    });
    for (index, operation) in keywords.iter().enumerate() {
        let StaticOperation::GrantSelectedKeyword(keyword) = operation else {
            return None;
        };
        if index > 0 {
            output.text(if index + 1 == keywords.len() {
                if keywords.len() > 2 {
                    ", and "
                } else {
                    " and "
                }
            } else {
                ", "
            });
        }
        output.token(RulesTextToken::Keyword(
            catalog.registries.keywords.id_for(keyword.oracle_name())?,
            TermCase::Lowercase,
        ));
    }
    if let Some(subtype) = subtype {
        let article = if subtype.starts_with(['A', 'E', 'I', 'O', 'U']) {
            "an"
        } else {
            "a"
        };
        output.text(format!(", and is {article} "));
        output.token(RulesTextToken::Subtype(
            catalog.registries.subtypes.id_for(subtype)?,
            TermCase::Canonical,
        ));
        output.text(" in addition to its other types.");
    } else {
        output.text(".");
    }
    Some(output.finish())
}

fn buff_parts(
    operations: &[StaticOperation],
) -> Option<(&i64, &i64, &[StaticOperation], Option<&str>)> {
    let [
        StaticOperation::ModifyPowerToughness {
            power,
            toughness,
            keyword: None,
        },
        remaining @ ..,
    ] = operations
    else {
        return None;
    };
    let (keywords, subtype) = match remaining.last() {
        Some(StaticOperation::ChangeSelectedCardTypes {
            card_types: [None, None, None, None],
            subtype: Some(subtype),
            type_change: CardTypeChangeMode::RetainExisting,
        }) => (&remaining[..remaining.len() - 1], Some(*subtype)),
        _ => (remaining, None),
    };
    (!keywords.is_empty()
        && keywords
            .iter()
            .all(|operation| matches!(operation, StaticOperation::GrantSelectedKeyword(_))))
    .then_some((power, toughness, keywords, subtype))
}
