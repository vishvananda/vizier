//! A source-only ordinary trigger cannot observe its event's object capture.
//! Keep a typed unused slot, not a fabricated historical object identity.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::{MagicEngine, SimulationError};
use vizier_content_magic::{AbilityDefId, AbilityDefinition, AbilityKind, TriggerEventKind};
use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

pub(super) fn permitted(engine: &MagicEngine, id: AbilityDefId) -> bool {
    let Some(definition) = engine.pack.catalog().ability(id) else {
        return false;
    };
    let Some(program) = definition
        .programs
        .resolution
        .and_then(|id| engine.pack.verified_program(id))
        .map(|(program, _)| program)
    else {
        return false;
    };
    let hideaway = hideaway(definition, program);
    let called_coins = crate::game::resolution_evaluation::called_coins::source_counter_series(
        definition,
        engine.pack.catalog(),
    );
    source_only(definition, hideaway || called_coins)
        && program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && (called_coins
            || program.parameters.iter().all(|parameter| {
                parameter.value_type == ValueType::Target
                    || (hideaway && parameter.value_type == ValueType::Player)
            }))
        && (called_coins || hideaway || operations(&program.operations))
}

// The default source-only trigger binds its Target inputs to the public
// local source. A linked program must have its own checked contract.
// Exclude staging contracts that can read the native capture independently.
// The event schema still requires exactly one object slot.
fn source_only(definition: &AbilityDefinition, checked_link: bool) -> bool {
    definition.kind == AbilityKind::Triggered
        && definition.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::ZoneChange
                && trigger.additional_events.is_empty()
                && trigger.captures.is_empty()
                && trigger.condition_program.is_none()
                && trigger.intervening_condition.is_none()
        })
        && definition.activation.is_none()
        && definition.additional_costs.is_empty()
        && definition.target_count_cost_increase.is_none()
        && definition.variable_mana_requirement.is_none()
        && definition.variable_mana_life_gain_bound.is_none()
        && definition.variable_maximum.is_none()
        && definition.resolution_payment.is_none()
        && definition.resolution_sacrifice.is_none()
        && definition.resolution_object_choice.is_none()
        && definition.resolution_number_choice.is_none()
        && definition.resolution_subgame.is_none()
        && definition.resolution_objects.is_empty()
        && definition.resolution_mana_spend_restrictions.is_empty()
        && definition.static_contributions.is_empty()
        && definition.targets.is_empty()
        && definition.mode_choice.is_none()
        && definition.traits.len() == 1
        && definition
            .traits
            .contains(&vizier_content_magic::AbilityTrait::TriggeredAbility)
        && definition.captures.is_empty()
        && (definition.link.is_none() || checked_link)
        && definition.token_definitions.is_empty()
        && definition.programs.condition.is_none()
        && definition.programs.cost.is_none()
        && definition.programs.replacement.is_none()
        && definition.programs.continuous.is_empty()
}

// Destruction consumes only its explicit Target/Bool operands. Other core
// actions can also read captures through their resolving context (Madness is
// one example). Queries, native extensions and capture loads remain outside
// this proof. Inspect every nested scope, even an unreachable branch. A new
// operation must receive an explicit decision here.
fn operations(values: &[Operation]) -> bool {
    values.iter().all(|operation| match operation {
        Operation::NativeCall { .. } | Operation::LoadCapture { .. } | Operation::Query { .. } => {
            false
        }
        Operation::ApplyAction { kind, .. } => *kind == ActionKind::DestroyObject,
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => operations(then_operations) && operations(else_operations),
        Operation::ForEach {
            operations: child, ..
        }
        | Operation::Simultaneous {
            operations: child, ..
        }
        | Operation::ProposeZoneMoveThen {
            operations: child, ..
        } => operations(child),
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }
        | Operation::ConstSubtype { .. }
        | Operation::ResolveRegion { .. }
        | Operation::Select { .. }
        | Operation::SelectMatching { .. }
        | Operation::SelectEntering { .. }
        | Operation::CountMoves { .. }
        | Operation::AggregateObjects { .. }
        | Operation::ValidateTarget { .. }
        | Operation::CalculateCost { .. }
        | Operation::PayCost { .. }
        | Operation::ChooseOutsideCard { .. }
        | Operation::Choose { .. }
        | Operation::Capture { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::IntegerFunction { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::AsTarget { .. }
        | Operation::ProposeEvent { .. }
        | Operation::ProposeEventWithResult { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::EmitContribution { .. }
        | Operation::EmitSpellCostAdjustment { .. }
        | Operation::ChangeSpell { .. }
        | Operation::EmitPlayPermission { .. }
        | Operation::EmitProtection { .. }
        | Operation::EmitProhibition { .. }
        | Operation::EmitGraveyardExile { .. }
        | Operation::EmitDamageRule { .. }
        | Operation::EmitRestriction { .. }
        | Operation::Return
        | Operation::Fail { .. } => true,
    })
}

pub(super) fn validate(
    engine: &MagicEngine,
    id: AbilityDefId,
    index: usize,
    count: usize,
) -> Result<(), SimulationError> {
    if index == 0 && count == 1 && permitted(engine, id) {
        Ok(())
    } else {
        Err(SimulationError::InvalidObservation)
    }
}

// Hideaway consumes its controller, tagged mode and count, plus the separately
// bound source/link. Neither native planner reads the zone event's object slot.
// Prove the complete pinned program, rather than admitting arbitrary actions
// beside a linked trigger or allowing extra instructions to observe the witness.
fn hideaway(definition: &AbilityDefinition, program: &vizier_rules::Program) -> bool {
    use vizier_content_magic::{AbilityLinkRole, TriggerSubject};
    use vizier_rules::HideawayProcedureKind;
    if !definition
        .trigger
        .as_ref()
        .is_some_and(|trigger| trigger.subject == TriggerSubject::Source)
    {
        return false;
    }
    let Some(link) = definition.link else {
        return false;
    };
    match vizier_content_magic::decode_hideaway(program) {
        Some((HideawayProcedureKind::Inspect, _)) => link.role == AbilityLinkRole::Exiler,
        Some((HideawayProcedureKind::ReturnToHand, _)) => {
            link.role == AbilityLinkRole::LinkedReference
        }
        None => false,
    }
}
