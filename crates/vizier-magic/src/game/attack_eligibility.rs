//! Records which battlefield incarnations could have attacked at declaration.
use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};

use super::{EngineFault, MagicEngine, query::RulesQuery};
use crate::state::{
    DesignationOccurrenceId, DesignationState, Duration, MagicEventKind, ObjectReference, RuleTag,
    RulesSource, TurnIdRef, TypedValue, ZoneKind,
};

pub(crate) use crate::state::COULD_ATTACK;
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
    let duration = Duration::UntilEndOfTurn(TurnIdRef {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        turn: engine.active_flow().turn.turn,
    });
    if !crate::state::verifying_memos() && query.has_vanilla_combat_battlefield() {
        return query
            .objects_in(query.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .filter(|&object| engine.can_attack(object, player))
            .map(|object| event(engine, object, &duration))
            .filter_map(Result::transpose)
            .collect();
    }
    let declared = declared.iter().copied().collect::<BTreeSet<_>>();
    let mut solitary = Vec::new();
    let mut groups = Vec::new();
    for &object in query.objects_in(query.location(ZoneKind::Battlefield, None)) {
        if !engine.can_attack(object, player) {
            continue;
        }
        // An unaccepted attack cost never makes this creature a required attacker.
        if !declared.contains(&object)
            && super::combat_attack_payment::attacker_has_cost(engine, object)?
        {
            continue;
        }
        let needs = super::combat_companion::needs(
            engine,
            object,
            super::combat_companion::Declared::Attack,
        );
        if crate::state::attacks_alone(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            object,
        )
        .map_err(|_| EngineFault::Characteristics)?
        {
            if super::combat_companion::met(&needs, [].iter()) {
                solitary.push(object);
            }
        } else {
            groups.push((object, needs));
        }
    }
    // A companion condition is monotone among the creatures that can attack
    // together. Recompute until all members can appear in the same declaration.
    loop {
        let members = groups.iter().map(|(object, _)| *object).collect::<Vec<_>>();
        groups.retain(|(object, needs)| {
            super::combat_companion::met(needs, members.iter().filter(|other| *other != object))
        });
        if groups.len() == members.len() {
            break;
        }
    }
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
