//! "Kicker {X}": the election of the kicker announces its X (rules 601.2b and
//! 702.33a). The election stands in the payment, so the announcement goes back
//! to its variable stage and then returns to the payment.
//! A kicker that determines the target count is instead announced with
//! the mana cost's X, before any targets (rules 601.2b–c).
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{AbilityDefinition, TargetGroupDefinition, TargetRelation};
use vizier_core::CheckedI64;
use vizier_engine::target::{SelectionLimits, validate_selection};
use vizier_engine::target_relation::TargetGroupRule;

use super::command::faulted;
use super::in_flight::{InFlightStage, InFlightSubject};
use super::{EngineFault, MagicEngine, MagicOutcome, PendingVariable};
use crate::state::{StackChoices, VariableId};

/// The second number states how many times to pay multikicker. After
/// announcement the kicker record holds this choice.
const REPETITIONS: VariableId = VariableId(1);

fn per_kick(group: &TargetGroupDefinition) -> bool {
    super::query_target_relations::stated(&group.predicate)
        .any(|relation| matches!(relation, TargetRelation::AdditionalPerKick))
}

pub(super) fn counts_targets(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    matches!(subject, InFlightSubject::Cast(_))
        && engine
            .ability_for_subject(subject)
            .is_some_and(|ability| ability.targets.iter().any(per_kick))
}

/// Check immutable group identities, multiplicities and exclusions during
/// payment and on the stack. A departed target still counts here (608.2b).
pub(super) fn valid_targets(ability: &AbilityDefinition, choices: &StackChoices) -> bool {
    if !ability.targets.iter().any(per_kick) {
        return true;
    }
    if choices.target_groups.len() != ability.targets.len()
        || choices.second_kicker != crate::state::SecondKickerPayment::Unpaid
        || choices.times_kicked > u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return false;
    }
    for (index, (spec, group)) in ability
        .targets
        .iter()
        .zip(&choices.target_groups)
        .enumerate()
    {
        if usize::try_from(group.restriction.0) != Ok(index + 1) {
            return false;
        }
        let mut limits = SelectionLimits {
            minimum: u32::from(spec.minimum),
            maximum: u32::from(spec.maximum),
            allow_repeated: !spec.distinct,
        };
        if per_kick(spec) {
            limits.minimum += choices.times_kicked;
            limits.maximum = limits.minimum.min(limits.maximum);
        }
        let excluded =
            super::query_target_offers::excluded_announced_targets(Some(choices), &spec.predicate);
        if !validate_selection(&group.targets, limits, |target| {
            Ok::<_, std::convert::Infallible>(!excluded.contains(target))
        })
        .unwrap_or(false)
        {
            return false;
        }
    }
    true
}

/// Bound the election by the candidates and the available mana at minimum
/// X. The ordinary variable answer checks the combined cost at the actual X.
/// Only casts with this relation need another target query.
pub(super) fn repetitions(
    engine: &MagicEngine,
    player: vizier_core::PlayerId,
    subject: InFlightSubject,
    x: &PendingVariable,
) -> Option<PendingVariable> {
    if !counts_targets(engine, subject) {
        return None;
    }
    let ability = engine.ability_for_subject(subject)?;
    let groups = engine.legal_target_groups_for_subject_with_variables(subject, None);
    let mut maximum = u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS);
    for group in &groups {
        maximum = maximum.saturating_sub(group.minimum);
    }
    for (group, spec) in groups.iter().zip(&ability.targets) {
        if !per_kick(spec) {
            continue;
        }
        let mut available = u32::try_from(group.legal_targets.len()).ok()?;
        // An earlier required target in the same domain occupies one place.
        for relation in &group.relations {
            if let TargetGroupRule::OtherThanGroup(id) = relation.rule
                && groups.iter().any(|other| {
                    other.id == id
                        && other.minimum == 1
                        && other.legal_targets == group.legal_targets
                })
            {
                available = available.saturating_sub(1);
            }
        }
        maximum = maximum.min(available.saturating_sub(group.minimum));
    }
    let payable = |count| {
        let Ok(times_kicked) = u32::try_from(count) else {
            return false;
        };
        let choices = StackChoices {
            times_kicked,
            variables: std::collections::BTreeMap::from([(x.id, x.minimum)]),
            ..StackChoices::default()
        };
        engine.subject_can_pay(player, subject, &choices)
    };
    let maximum = super::variable::greatest_payable(0, i64::from(maximum), &payable);
    Some(PendingVariable::interval(
        REPETITIONS,
        CheckedI64::ZERO,
        CheckedI64::new(maximum),
    ))
}

pub(super) fn record_repetitions(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &mut StackChoices,
) -> bool {
    if !choices.variables.contains_key(&REPETITIONS) || !counts_targets(engine, subject) {
        return true;
    }
    let Some(count) = choices.variables.remove(&REPETITIONS) else {
        return false;
    };
    let Ok(times) = u32::try_from(count.get()) else {
        return false;
    };
    choices.times_kicked = times;
    true
}

/// Whether the cost of the kicker that the player elects has an X. A spell
/// whose form is the election asks it with the form.
pub(super) fn is_variable(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    let InFlightSubject::Cast(object) = subject else {
        return false;
    };
    !super::casting_branch::kicks(engine, subject)
        && engine
            .card_definition(object)
            .and_then(|definition| engine.pack.default_face(definition))
            .and_then(|face| face.kicker_cost)
            .is_some_and(|cost| engine.pack.cost_contains_x(cost.mana_cost))
}

/// Whether the choices elect the kicker and still lack its X.
pub(super) fn awaits(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> bool {
    choices.times_kicked > 0
        && !choices.variables.contains_key(&VariableId(0))
        && is_variable(engine, subject)
}

/// The elected kicker has its X, and no other X is announced.
pub(super) fn valid(choices: &StackChoices) -> bool {
    choices.variables.len() == 1
        && choices
            .variables
            .get(&VariableId(0))
            .is_some_and(|value| *value >= CheckedI64::ZERO)
}

/// Ask X, with the choices of the payment in flight.
pub(super) fn ask(engine: &mut MagicEngine, range: PendingVariable) -> MagicOutcome {
    let Some(in_flight) = engine.in_flight.as_mut() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let InFlightStage::Payment(choices) = &in_flight.stage else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let choices = choices.clone();
    if let Err(error) = in_flight.begin_variables(vec![range], choices) {
        return faulted(error);
    }
    engine.pending_variable_decision().map_or_else(
        || faulted(EngineFault::InvalidInFlightCursor),
        MagicOutcome::SuspendedVariables,
    )
}

/// Go back to the payment with X.
pub(super) fn resume_payment(engine: &mut MagicEngine, choices: StackChoices) -> MagicOutcome {
    let Some(in_flight) = engine.in_flight.as_mut() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if let Err(error) = in_flight.begin_payment(choices) {
        return faulted(error);
    }
    engine.pending_payment().map_or_else(
        || faulted(EngineFault::PaymentProjection),
        MagicOutcome::SuspendedPayment,
    )
}
