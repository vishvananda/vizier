use crate::{CardTypeId, SubtypeId};

use super::super::super::token::TermCase;
use super::RulesTextToken;

pub(in crate::rules_text) fn conditional_attached_subject(
    catalog: &crate::DefinitionCatalog,
    selector: &crate::StaticSelectorDefinition,
) -> Result<Option<Vec<RulesTextToken>>, crate::rules_text::RulesTextErrorKind> {
    let [subtype] = selector.subtypes.as_slice() else {
        return Ok(None);
    };
    if selector.object_relation != crate::StaticObjectRelation::AttachedToSource
        || selector.permanent_types.as_slice()
            != catalog.registries.card_types.id_for("Creature").as_slice()
    {
        return Ok(None);
    }
    let mut subject = selector.clone();
    subject.subtypes.clear();
    let mut output = super::TokenBuilder::default();
    output.text("As long as ");
    output.extend(
        super::super::super::static_render::static_subject(catalog, Some(&subject), false)?.0,
    );
    output.text(" is a ");
    output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
    output.text(", it");
    Ok(Some(output.finish()))
}

pub(in crate::rules_text) fn replace_source_subject(
    tokens: &mut [RulesTextToken],
    source_type: CardTypeId,
    granted_type: Option<CardTypeId>,
    aura_subtype: Option<SubtypeId>,
) {
    // object_subject emits a demonstrative immediately before its typed noun.
    // Other occurrences of the same type may be targets or token definitions.
    for index in 1..tokens.len() {
        let (before, after) = tokens.split_at_mut(index);
        if !matches!(before.last(), Some(RulesTextToken::Text(text))
            if text.ends_with("This ") || text.ends_with("this "))
        {
            continue;
        }
        match &mut after[0] {
            RulesTextToken::CardType(card_type, _) if *card_type == source_type => {
                after[0] = granted_type.map_or_else(
                    || RulesTextToken::Text("permanent".to_owned()),
                    |id| RulesTextToken::CardType(id, TermCase::Lowercase),
                );
            }
            RulesTextToken::Subtype(subtype, _) if Some(*subtype) == aura_subtype => {
                after[0] = granted_type.map_or_else(
                    || RulesTextToken::Text("permanent".to_owned()),
                    |id| RulesTextToken::CardType(id, TermCase::Lowercase),
                );
            }
            _ => {}
        }
    }
}
