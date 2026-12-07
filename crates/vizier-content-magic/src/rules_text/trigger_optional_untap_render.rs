use crate::{
    AbilityDefinition, AbilityTrait, DefinitionCatalog, TargetControllerRelation, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerStep,
};

use super::AbilitySource;
use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, object_subject, target_phrase};
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "optional untap trigger",
        ))?;
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one optional untap target",
        ));
    };
    if trigger.event != TriggerEventKind::StepOrPhase
        || !trigger.additional_events.is_empty()
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.exclude_source
        || trigger.subject != crate::TriggerSubject::Any
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.predicate
            != TargetPredicate::TappedCreatureControlledBy(
                TargetControllerRelation::OpponentOfSourceController,
            )
        || !ability.traits.contains(&AbilityTrait::OptionalResolution)
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || ability.resolution_number_choice.is_some()
        || ability.resolution_subgame.is_some()
        || !ability.resolution_objects.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "optional untap target and source trigger",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "optional untap resolution program",
        ))?;
    ProgramDecoder::new(program)?.may_untap_target_and_source()?;

    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, you may untap target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(". If you do, untap ");
    output.extend(object_subject(catalog, face, false));
    output.text(".");
    Ok(output.finish())
}
