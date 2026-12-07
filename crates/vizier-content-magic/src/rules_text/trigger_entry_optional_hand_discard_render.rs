//! Render an Aura's private, optional, filtered hand-discard trigger.

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, TargetPredicate, TriggerControllerScope,
    TriggerEventKind, TriggerSubject,
};
use vizier_rules::ActionKind;

use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _source: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "optional hand discard trigger",
        ))?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.object_filter.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || ability.targets.len() != 1
        || ability.targets[0].predicate != TargetPredicate::Player
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "optional hand discard trigger axes",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "optional hand discard resolution",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let [player, chooser, count] =
        decoder.action(ActionKind::TargetHandOptionalNonlandDiscardByChooser)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "optional hand discard operands",
        ));
    };
    decoder.require_validated_target(*player)?;
    decoder.require_player_parameter(*chooser)?;
    if program.kind != vizier_rules::ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || program.parameters.as_slice() != [*player, *chooser]
        || !matches!(program.operations.as_slice(), [
            vizier_rules::Operation::ValidateTarget { target, target_spec: 1 },
            vizier_rules::Operation::ConstInt { out, value: 1 },
            vizier_rules::Operation::ApplyAction { kind: ActionKind::TargetHandOptionalNonlandDiscardByChooser, inputs, continuation_slot: Some(0), item_bound: 1 },
            vizier_rules::Operation::Return,
        ] if target == player && out == count && inputs.as_slice() == [*player, *chooser, *count])
        || decoder.integer(*count)? != 1
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "optional nonland hand discard count",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("When this Aura enters, look at target player's hand. You may choose a nonland card from it. That player discards that card.");
    Ok(output.finish())
}
