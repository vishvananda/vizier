//! Decode the complete entry-return program, including its choice contract.
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityZone, DefinitionCatalog, ResolutionObjectChoiceDefinition,
    TargetPredicate, TriggerControllerScope, TriggerEventKind, TriggerPlayer, TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("source entry chosen land return");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let land = catalog
        .registries
        .card_types
        .id_for("Land")
        .ok_or_else(invalid)?;
    let expected_choice = ResolutionObjectChoiceDefinition {
        predicate: TargetPredicate::SourceControllerPermanentTypes(vec![land]),
        source_player: TriggerPlayer::AbilityController,
        chooser: TriggerPlayer::AbilityController,
        minimum: 1,
        maximum: 1,
        reveal: false,
    };
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.object_filter.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || ability.resolution_object_choice.as_deref() != Some(&expected_choice)
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let program = ability
        .primary_program()
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let followup = crate::land_entry_return::decode(program).ok_or_else(invalid)?;
    let prefix = "When this land enters, return a land you control to its owner's hand.";
    let text = match followup {
        Some((subtype, count)) => {
            format!("{prefix} If another {subtype} was returned this way, surveil {count}.")
        }
        None => prefix.to_owned(),
    };
    Ok(vec![RulesTextToken::Text(text)])
}
