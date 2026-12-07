//! Render the public, untargeted allocation and its typed amount source.
use super::{
    RulesTextErrorKind, RulesTextToken, fragments::TokenBuilder, misc_render::resolution_program,
};
use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, SourceTapCondition,
    TriggerControllerScope, TriggerEventKind, TriggerStep, TriggerSubject,
    counter_distribution::{DistributionAmount, decode},
};
use vizier_rules::{Operation, ProgramKind};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("resolution counter distribution");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let (counter, amount) = decode(resolution_program(catalog, ability)?).ok_or_else(invalid)?;
    if !ability.targets.is_empty()
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.exclude_source
        || trigger.object_filter.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    match amount {
        DistributionAmount::CreatureDeathsWithLifeGain => {
            let guard = trigger
                .condition_program
                .and_then(|id| catalog.program(id))
                .ok_or_else(invalid)?;
            if trigger.event != TriggerEventKind::StepOrPhase
                || trigger.step != Some(TriggerStep::End)
                || trigger.subject != TriggerSubject::Any
                || trigger.controller_scope != TriggerControllerScope::SourceController
                || trigger.from_zone.is_some()
                || trigger.to_zone.is_some()
                || guard.kind != ProgramKind::TriggerCondition
                || !crate::static_program::death_history::guard(&guard.operations).is_some_and(
                    |(then, otherwise)| {
                        then.is_empty() && matches!(otherwise, [Operation::Fail { code: 1 }])
                    },
                )
            {
                return Err(invalid());
            }
            output.text("At the beginning of your end step, if one or more creatures died this turn, you gain that much life and distribute that many ");
        }
        DistributionAmount::DepartedSourceCounters => {
            if trigger.event != TriggerEventKind::ZoneChange
                || trigger.subject != TriggerSubject::Source
                || trigger.controller_scope != TriggerControllerScope::Any
                || trigger.from_zone != Some(AbilityZone::Battlefield)
                || trigger.to_zone != Some(AbilityZone::Graveyard)
                || trigger.condition_program.is_some()
            {
                return Err(invalid());
            }
            output.text("When this creature dies, you may distribute a number of ");
            output.token(RulesTextToken::Counter(counter));
            output.text("s equal to the number of ");
        }
    }
    output.token(RulesTextToken::Counter(counter));
    if amount == DistributionAmount::DepartedSourceCounters {
        output.text("s on this creature");
    } else {
        output.text("s");
    }
    output.text(" among any number of creatures you control.");
    Ok(output.finish())
}
