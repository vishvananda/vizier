//! Compose combat mutations against the staged combat graph.

use super::{EngineFault, MagicEngine, evaluator::ProgramEffect};
use crate::state::{AttackOrigin, BlockStatus, CombatState, MagicEventKind, ObjectReference};
use vizier_core::{EventSeq, PlayerId};

pub(in crate::game) use vizier_rules::CombatMembershipKind as MembershipChange;

pub(super) fn plan(
    engine: &MagicEngine,
    effect: &ProgramEffect,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<bool, EngineFault> {
    let ProgramEffect::ChangeCombatMembership { kind, objects } = effect else {
        return Ok(false);
    };
    // The statuses that this effect sets name one new event.
    let caused_by = engine.state.next_event;
    let game = engine.state.active_game_id();
    let flow = engine.active_flow_id();
    if let Some(MagicEventKind::CombatChanged { after, .. }) =
        mutations.iter_mut().rev().find(|event| {
            matches!(event, MagicEventKind::CombatChanged { game: event_game, flow: event_flow, .. }
            if *event_game == game && *event_flow == flow)
        })
    {
        if let Some(combat) = after {
            apply(engine, *kind, objects, combat, caused_by);
        }
    } else if let Some(before) = engine.active_flow().combat.as_ref() {
        let mut after = before.clone();
        apply(engine, *kind, objects, &mut after, caused_by);
        if *before != after {
            mutations.push(MagicEventKind::CombatChanged {
                game,
                flow,
                before: Some(Box::new(before.clone())),
                after: Some(Box::new(after)),
            });
        }
    }
    if *kind == MembershipChange::BecomeBlocked {
        observe_blocked(engine, caused_by, mutations)?;
    }
    Ok(true)
}

/// Rules 509.1h and 509.3c: a creature that an effect blocks triggers its
/// becomes-blocked abilities. No creature starts to block it.
fn observe_blocked(
    engine: &MagicEngine,
    caused_by: EventSeq,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let Some(combat) = mutations.iter().rev().find_map(|event| match event {
        MagicEventKind::CombatChanged {
            after: Some(after), ..
        } => Some(after.clone()),
        _ => None,
    }) else {
        return Ok(());
    };
    let blocked = combat
        .attackers
        .iter()
        .filter(|attack| attack.block_status == BlockStatus::BecameBlocked { event: caused_by })
        .map(|attack| attack.attacker)
        .collect::<Vec<_>>();
    if blocked.is_empty() {
        return Ok(());
    }
    let mut observed = Vec::new();
    super::described_subjects::observe_blocks(engine, &combat, &[], caused_by, &mut observed)?;
    for attacker in blocked {
        observed.extend(super::delayed_destruction::becomes_blocked_triggers(
            engine, &combat, attacker, caused_by,
        )?);
    }
    super::trigger_rule::apply_uncaused(engine.rules_query(), &mut observed, 0)?;
    engine.retain_declaration_triggers(&mut observed)?;
    mutations.extend(engine.combat_block_history_mutations(&combat)?);
    mutations.extend(super::triggers::enqueue_triggers(&engine.state, observed)?);
    Ok(())
}

fn apply(
    engine: &MagicEngine,
    kind: MembershipChange,
    objects: &[ObjectReference],
    combat: &mut CombatState,
    caused_by: EventSeq,
) {
    let live = objects.iter().filter_map(|object| match object {
        ObjectReference::Live(object) => Some(*object),
        ObjectReference::LastKnown(_) => None,
    });
    match kind {
        MembershipChange::Remove => {
            for object in live {
                super::regeneration::remove_from_combat(combat, object);
            }
        }
        // A creature with one possible defender has nothing to choose.
        MembershipChange::Reselect => {
            let selected = live.collect::<std::collections::BTreeSet<_>>();
            for attacker in &mut combat.attackers {
                if selected.contains(&attacker.attacker)
                    && offers_a_choice(engine, attacker.controller)
                {
                    attacker.origin = AttackOrigin::Reselecting;
                }
            }
        }
        MembershipChange::BecomeUnblocked => {
            let selected = live.collect::<std::collections::BTreeSet<_>>();
            for attacker in &mut combat.attackers {
                if selected.contains(&attacker.attacker) {
                    attacker.block_status = BlockStatus::Unblocked;
                }
            }
        }
        // Rule 702.22h: a blocked creature's whole band becomes blocked. A
        // creature that is already blocked does not become blocked again.
        MembershipChange::BecomeBlocked => {
            let selected = live
                .flat_map(|object| super::combat::band_members(combat, object))
                .collect::<std::collections::BTreeSet<_>>();
            for attacker in &mut combat.attackers {
                if selected.contains(&attacker.attacker)
                    && attacker.block_status == BlockStatus::Unblocked
                {
                    attacker.block_status = BlockStatus::BecameBlocked { event: caused_by };
                }
            }
        }
    }
}

fn offers_a_choice(engine: &MagicEngine, attacker: PlayerId) -> bool {
    engine
        .legal_defenders(attacker)
        .into_iter()
        .flat_map(|defender| super::attack_defenders::choices(engine, attacker, defender))
        .nth(1)
        .is_some()
}
