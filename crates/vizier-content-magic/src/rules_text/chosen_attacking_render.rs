//! Decode the hand choice and the exact ordinary combat entry program.
use super::fragments::TokenBuilder;
use super::token::{RulesTextToken, TermCase};
use crate::{AbilityDefinition, DefinitionCatalog, TargetPredicate, TriggerPlayer};

pub(super) fn effect(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<Vec<RulesTextToken>> {
    let program = catalog.program(ability.programs.resolution?)?;
    if !crate::chosen_attacking_program::supports(ability, program) {
        return None;
    }
    let choice = ability.resolution_object_choice.as_ref()?;
    let TargetPredicate::ZoneCards {
        zone,
        card_types,
        required_supertypes,
        required_subtypes,
    } = &choice.predicate
    else {
        return None;
    };
    let creature = catalog.registries.card_types.id_for("Creature")?;
    if *zone != crate::AbilityZone::Hand
        || card_types != &[creature]
        || !required_supertypes.is_empty()
        || choice.source_player != TriggerPlayer::AbilityController
        || choice.chooser != TriggerPlayer::AbilityController
        || choice.minimum != 0
        || choice.maximum != 1
        || !choice.reveal
    {
        return None;
    }
    let mut out = TokenBuilder::default();
    out.text("you may put ");
    let noun = required_subtypes
        .first()
        .and_then(|id| catalog.registries.subtypes.get(*id))
        .map_or("creature", |term| term.external_id.as_str());
    out.text(super::fragments::indefinite_article_for_text(noun));
    for subtype in required_subtypes {
        catalog.registries.subtypes.get(*subtype)?;
        out.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
        out.text(" ");
    }
    out.text("creature card from your hand onto the battlefield tapped and attacking.");
    Some(out.finish())
}
