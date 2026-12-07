//! Soulbond is decoded from its complete non-targeting trigger contract.
use super::super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog, TriggerCapture,
    TriggerConditionDefinition, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

pub(in crate::rules_text) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("soulbond typed contract");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = catalog
        .program(ability.programs.resolution.ok_or_else(invalid)?)
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || !ability.targets.is_empty()
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || ability.activation.is_some()
        || ability.resolution_payment.is_some()
        || ability
            .resolution_object_choice
            .as_ref()
            .is_none_or(|choice| {
                choice.minimum != 0
                    || choice.maximum != 1
                    || choice.reveal
                    || choice.source_player != crate::TriggerPlayer::AbilityController
                    || choice.chooser != crate::TriggerPlayer::AbilityController
                    || catalog
                        .registries
                        .card_types
                        .id_for("Creature")
                        .is_none_or(|creature| {
                            choice.predicate
                                != crate::TargetPredicate::SourceControllerPermanentTypes(vec![
                                    creature,
                                ])
                        })
            })
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.subject != TriggerSubject::Any
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.intervening_condition != Some(TriggerConditionDefinition::SoulbondAvailable)
        || trigger.captures != [TriggerCapture::ZoneChangeSuccessor]
        || !trigger.additional_events.is_empty()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || trigger.condition_program.is_some()
        || trigger.step.is_some()
        || *program != crate::soulbond_program::program()
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text("Soulbond".to_owned())])
}
