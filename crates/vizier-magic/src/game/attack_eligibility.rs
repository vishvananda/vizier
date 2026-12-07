//! Records which battlefield incarnations could have attacked at declaration.
use std::collections::BTreeSet;

use vizier_content_magic::StaticRestriction;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{Operation, QueryKind};

use super::{EngineFault, MagicEngine, query::RulesQuery};
use crate::state::{
    DesignationKindId, DesignationOccurrenceId, DesignationState, Duration, MagicEventKind,
    ObjectReference, RuleTag, RulesSource, TurnIdRef, TypedValue, ZoneKind,
};

pub(crate) const COULD_ATTACK: DesignationKindId = DesignationKindId(31);
pub(crate) const DECLARE_ATTACKERS: RuleTag = RuleTag(508_010);

pub(super) fn record(
    engine: &MagicEngine,
    player: PlayerId,
    declared: &[ObjectId],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    if !engine.pack.tracks_attack_eligibility() {
        return Ok(Vec::new());
    }
    let query = engine.rules_query();
    let declared = declared.iter().copied().collect::<BTreeSet<_>>();
    let mut solitary = Vec::new();
    let mut groups = Vec::new();
    for &object in query.objects_in(query.location(ZoneKind::Battlefield, None)) {
        if !engine.can_attack(object, player) {
            continue;
        }
        // An unaccepted attack cost never makes this creature a required attacker.
        if !declared.contains(&object)
            && (crate::state::attack_controller_mana_cost(
                &engine.state,
                engine.pack.catalog(),
                &engine.characteristic_rules,
                object,
            )
            .map_err(|_| EngineFault::Characteristics)?
                != 0
                || !crate::state::attack_land_sacrifice_requirements(
                    &engine.state,
                    engine.pack.catalog(),
                    &engine.characteristic_rules,
                    object,
                )
                .map_err(|_| EngineFault::Characteristics)?
                .is_empty())
        {
            continue;
        }
        let minimum = engine
            .static_restrictions(object)
            .ok_or(EngineFault::Characteristics)?
            .into_iter()
            .filter_map(|restriction| match restriction {
                StaticRestriction::CantAttackUnlessOtherCreaturesAttack { minimum } => {
                    Some(usize::from(minimum))
                }
                _ => None,
            })
            .max()
            .unwrap_or(0);
        if crate::state::attacks_alone(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            object,
        )
        .map_err(|_| EngineFault::Characteristics)?
        {
            if minimum == 0 {
                solitary.push(object);
            }
        } else {
            groups.push((object, minimum));
        }
    }
    // A companion condition is monotone among the creatures that can attack
    // together. Recompute until all members can appear in the same declaration.
    loop {
        let count = groups.len();
        groups.retain(|(_, minimum)| *minimum < count);
        if groups.len() == count {
            break;
        }
    }
    let duration = Duration::UntilEndOfTurn(TurnIdRef {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        turn: engine.active_flow().turn.turn,
    });
    solitary
        .into_iter()
        .chain(groups.into_iter().map(|(object, _)| object))
        .map(|object| event(engine, object, &duration))
        .filter_map(Result::transpose)
        .collect()
}

fn event(
    engine: &MagicEngine,
    object: ObjectId,
    duration: &Duration,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let state = engine
        .state
        .objects()
        .get(object)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let before = state.designations.clone();
    if before
        .iter()
        .any(|designation| designation.kind == COULD_ATTACK && designation.duration == *duration)
    {
        return Ok(None);
    }
    let mut after = before.clone();
    let mut id = engine.state.next_transaction.0;
    while before.iter().any(|designation| designation.id.0 == id) {
        id = id.checked_add(1).ok_or(EngineFault::ProgramEvaluation)?;
    }
    after.push(DesignationState {
        id: DesignationOccurrenceId(id),
        kind: COULD_ATTACK,
        slot: 0,
        value: TypedValue::Bool(true),
        source: RulesSource::Rule(DECLARE_ATTACKERS),
        duration: duration.clone(),
        created_at: engine.state.next_timestamp,
    });
    Ok(Some(MagicEventKind::ObjectDesignationsChanged {
        object,
        before,
        after,
    }))
}

pub(super) fn was_eligible(query: RulesQuery<'_>, object: &ObjectReference) -> Option<bool> {
    let state = query.reference_object(object)?;
    let turn = query.active_flow().turn.turn;
    Some(state.designations.iter().any(|designation| {
        designation.kind == COULD_ATTACK
            && designation.slot == 0
            && designation.value == TypedValue::Bool(true)
            && designation.source == RulesSource::Rule(DECLARE_ATTACKERS)
            && designation.duration
                == Duration::UntilEndOfTurn(TurnIdRef {
                    game: query.address().game,
                    flow: query.address().flow,
                    turn,
                })
    }))
}

pub(crate) fn uses_query(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| match operation {
        Operation::Query {
            kind: QueryKind::ObjectCouldAttackThisTurn,
            ..
        } => true,
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => uses_query(then_operations) || uses_query(else_operations),
        Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } => uses_query(operations),
        _ => false,
    })
}
