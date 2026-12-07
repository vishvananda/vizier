//! Decode champion from its linked pair rather than the imported Oracle label.
use super::fragments::{TokenBuilder, indefinite_article_for_text};
use super::token::{
    RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken, TermCase,
};
use crate::{AbilityDefId, AbilityDefinition, AbilityLinkRole, DefinitionCatalog, TargetPredicate};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("champion linked triggers")
}

pub(crate) fn valid_trigger(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    entry: bool,
) -> bool {
    crate::source_zone_trigger_contract::valid(
        catalog,
        ability,
        entry,
        &if entry {
            crate::champion_program::entry()
        } else {
            crate::champion_program::leave()
        },
        0,
    )
}

pub(super) fn render_group(
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
    reminder: bool,
) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
    if !ids.iter().filter_map(|id| catalog.ability(*id)).any(|a| {
        a.programs.resolution.and_then(|id| catalog.program(id))
            == Some(&crate::champion_program::entry())
    }) {
        return Ok(None);
    }
    let [entry, leave] = ids else {
        return Err(invalid());
    };
    let entry = catalog.ability(*entry).ok_or_else(invalid)?;
    let leave = catalog.ability(*leave).ok_or_else(invalid)?;
    if !valid_trigger(catalog, entry, true)
        || !valid_trigger(catalog, leave, false)
        || entry.owner != leave.owner
        || entry.ordinal != leave.ordinal
        || entry.link.is_none_or(|link| {
            link.role != AbilityLinkRole::Exiler
                || leave.link.is_none_or(|other| {
                    other.group != link.group || other.role != AbilityLinkRole::LinkedReference
                })
        })
        || leave.resolution_object_choice.is_some()
    {
        return Err(invalid());
    }
    let choice = entry
        .resolution_object_choice
        .as_ref()
        .ok_or_else(invalid)?;
    if choice.minimum != 0
        || choice.maximum != 1
        || choice.reveal
        || choice.source_player != crate::TriggerPlayer::AbilityController
        || choice.chooser != crate::TriggerPlayer::AbilityController
    {
        return Err(invalid());
    }
    let mut nouns = vec![];
    match &choice.predicate {
        TargetPredicate::PermanentTypes(types) => {
            for id in types {
                let term = catalog.registries.card_types.get(*id).ok_or_else(invalid)?;
                nouns.push((
                    term.external_id.to_lowercase(),
                    RulesTextToken::CardType(*id, TermCase::Lowercase),
                ));
            }
        }
        TargetPredicate::PermanentSubtypes(subtypes) => {
            for id in subtypes {
                let term = catalog.registries.subtypes.get(*id).ok_or_else(invalid)?;
                nouns.push((
                    term.external_id.clone(),
                    RulesTextToken::Subtype(*id, TermCase::Canonical),
                ));
            }
        }
        _ => return Err(invalid()),
    }
    let first = nouns.first().ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.text("Champion ");
    output.text(indefinite_article_for_text(&first.0));
    for (index, (_, token)) in nouns.iter().enumerate() {
        if index != 0 {
            output.text(" or ");
        }
        output.token(token.clone());
    }
    if reminder {
        output.text(" (When this enters, sacrifice it unless you exile another ");
        for (index, (_, token)) in nouns.iter().enumerate() {
            if index != 0 {
                output.text(" or ");
            }
            output.token(token.clone());
        }
        output.text(" you control. When this leaves the battlefield, that card returns to the battlefield.)");
    }
    Ok(Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens: output.finish(),
    }))
}
