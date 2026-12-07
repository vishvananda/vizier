//! Payers order the runs of a frozen per-attacker payment.

use std::collections::BTreeSet;
use vizier_core::{ObjectId, PlayerId};

use super::{EngineFault, MagicEngine, MagicOutcome, combat_action_effect, faulted};
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::{PendingObjectChoiceDecision, trigger_reference::reference_controller};
use crate::state::{ObjectReference, StackChoices, TargetRef, ZoneKind};

pub(super) enum Progress {
    Order {
        player: PlayerId,
        candidates: Vec<ObjectId>,
    },
    Payment(Vec<TargetRef>),
}

pub(super) fn begin(engine: &MagicEngine, targets: &[TargetRef]) -> Result<Progress, EngineFault> {
    progress(engine, targets, &[]).ok_or(EngineFault::ProgramEvaluation)
}

fn progress(engine: &MagicEngine, targets: &[TargetRef], chosen: &[ObjectId]) -> Option<Progress> {
    let mut remaining = targets
        .iter()
        .map(|target| match target {
            TargetRef::Object(object) => Some((*object, engine.controller(*object)?)),
            TargetRef::Player(_) | TargetRef::Team(_) => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let mut ordered = Vec::with_capacity(targets.len());
    let mut chosen = chosen.iter();
    for player in engine.players_in_apnap_order() {
        let mut candidates = Vec::new();
        remaining.retain(|(object, controller)| {
            if *controller == player {
                candidates.push(*object);
                false
            } else {
                true
            }
        });
        candidates.sort_unstable();
        while candidates.len() > 1 {
            let Some(choice) = chosen.next() else {
                return Some(Progress::Order { player, candidates });
            };
            let index = candidates.binary_search(choice).ok()?;
            ordered.push(TargetRef::Object(candidates.remove(index)));
        }
        ordered.extend(candidates.into_iter().map(TargetRef::Object));
    }
    (remaining.is_empty() && chosen.next().is_none()).then_some(Progress::Payment(ordered))
}

fn payment_program(engine: &MagicEngine, object: ObjectId) -> Option<(Vec<TargetRef>, i64)> {
    use super::ProgramEffect;
    match combat_action_effect(engine, object)? {
        ProgramEffect::CombatTargetPayment {
            targets,
            full_payment,
            partial_payment,
            color: None,
            ..
        } if engine.rules_query().stack_spell(object).is_some() => Some((
            targets,
            super::first_spell_payment(full_payment, partial_payment),
        )),
        ProgramEffect::CombatTargetPayment {
            targets,
            full_payment,
            partial_payment,
            unpaid_blockers_gain_first_strike,
            color,
            ..
        } if super::supports_ability_payment(
            full_payment,
            partial_payment,
            unpaid_blockers_gain_first_strike,
            color,
        ) =>
        {
            Some((targets, full_payment))
        }
        _ => None,
    }
}

pub(in crate::game) fn current_choice(
    engine: &MagicEngine,
    object: ObjectId,
    chosen: &[ObjectId],
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let (targets, _) = payment_program(engine, object)?;
    let Progress::Order { player, candidates } = progress(engine, &targets, chosen)? else {
        return None;
    };
    Some((player, candidates))
}

pub(in crate::game) fn pending_order(engine: &MagicEngine, object: ObjectId) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        matches!(cursor.subject,
            InFlightSubject::ResolutionAbility(source) | InFlightSubject::ResolutionSpell(source)
                if source == object)
            && matches!(&cursor.stage, InFlightStage::ObjectChoice { chosen, .. }
                if current_choice(engine, object, chosen).is_some())
    })
}

pub(in crate::game) fn finish_choice(
    engine: &mut MagicEngine,
    object: ObjectId,
    selected: ObjectId,
    chosen: &[ObjectId],
    cursor: &mut InFlightAction,
) -> MagicOutcome {
    let Some((targets, payment)) = payment_program(engine, object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let mut chosen = chosen.to_vec();
    chosen.push(selected);
    match progress(engine, &targets, &chosen) {
        Some(Progress::Order { player, candidates }) => {
            let continue_choice = if cursor.subject == InFlightSubject::ResolutionSpell(object) {
                InFlightAction::continue_spell_resolution_object_choice
            } else {
                InFlightAction::continue_ability_object_choice
            };
            if let Err(error) = continue_choice(cursor, object, player, candidates.clone(), chosen)
            {
                return faulted(error);
            }
            let Some(authority) = engine.decision_authority(player) else {
                return faulted(EngineFault::InvalidInFlightCursor);
            };
            MagicOutcome::SuspendedObjectChoice(PendingObjectChoiceDecision {
                id: cursor.decision,
                player,
                authority,
                source: object,
                expected_revision: cursor.decision_revision,
                candidates,
            })
        }
        Some(Progress::Payment(ordered)) => start_payment(engine, cursor, &ordered, payment),
        None => faulted(EngineFault::InvalidInFlightCursor),
    }
}

fn start_payment(
    engine: &mut MagicEngine,
    cursor: &mut InFlightAction,
    ordered: &[TargetRef],
    payment: i64,
) -> MagicOutcome {
    let Some(player) = ordered
        .first()
        .and_then(|target| controller(engine, target))
    else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if let Err(error) =
        cursor.begin_payment_for_player(player, super::ordered_payment_choices(0, payment, ordered))
    {
        return faulted(error);
    }
    engine.in_flight = Some(cursor.clone());
    engine.pending_payment().map_or_else(
        || faulted(EngineFault::PaymentProjection),
        MagicOutcome::SuspendedPayment,
    )
}

pub(super) fn locked_targets(
    engine: &MagicEngine,
    choices: &StackChoices,
    current: &[TargetRef],
) -> Option<Vec<TargetRef>> {
    let query = engine.rules_query();
    if !super::retains_ordered_payment_objects(choices)
        || choices.ordered_objects.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return None;
    }
    let mut unique = BTreeSet::new();
    let mut targets = Vec::with_capacity(choices.ordered_objects.len());
    let mut departed = false;
    for reference in &choices.ordered_objects {
        let mut reference = reference.clone();
        query.resume_information_reference(&mut reference)?;
        let object = query.reference_object(&reference)?;
        if object.location != query.location(ZoneKind::Battlefield, None)
            || !unique.insert(object.id)
        {
            return None;
        }
        departed |= matches!(reference, ObjectReference::LastKnown(_));
        targets.push(TargetRef::Object(object.id));
    }
    if choices.variables.get(&super::TARGET_INDEX)?.get() == 0
        && ((!departed && current.len() != targets.len())
            || current.iter().any(|item| !targets.contains(item)))
    {
        return None;
    }
    let player_order = engine.players_in_apnap_order();
    let mut last = 0;
    for target in &targets {
        let payer = controller(engine, target)?;
        let rank = player_order.iter().position(|player| *player == payer)?;
        if rank < last {
            return None;
        }
        last = rank;
    }
    Some(targets)
}

pub(in crate::game) fn controller(engine: &MagicEngine, target: &TargetRef) -> Option<PlayerId> {
    let TargetRef::Object(object) = target else {
        return None;
    };
    let query = engine.rules_query();
    let mut reference = ObjectReference::Live(*object);
    query.resume_information_reference(&mut reference)?;
    reference_controller(query, &reference)
}
