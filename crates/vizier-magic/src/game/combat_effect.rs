//! Compose combat mutations against the staged combat graph.

use super::{MagicEngine, evaluator::ProgramEffect};
use crate::state::{BlockStatus, CombatState, MagicEventKind, ObjectReference};

pub(in crate::game) use vizier_rules::CombatMembershipKind as MembershipChange;

pub(super) fn plan(
    engine: &MagicEngine,
    effect: &ProgramEffect,
    mutations: &mut Vec<MagicEventKind>,
) -> bool {
    let ProgramEffect::ChangeCombatMembership { kind, objects } = effect else {
        return false;
    };
    let game = engine.state.active_game_id();
    let flow = engine.active_flow_id();
    if let Some(MagicEventKind::CombatChanged { after, .. }) =
        mutations.iter_mut().rev().find(|event| {
            matches!(event, MagicEventKind::CombatChanged { game: event_game, flow: event_flow, .. }
            if *event_game == game && *event_flow == flow)
        })
    {
        if let Some(combat) = after {
            apply(*kind, objects, combat);
        }
    } else if let Some(before) = engine.active_flow().combat.as_ref() {
        let mut after = before.clone();
        apply(*kind, objects, &mut after);
        if *before != after {
            mutations.push(MagicEventKind::CombatChanged {
                game,
                flow,
                before: Some(before.clone()),
                after: Some(after),
            });
        }
    }
    true
}

fn apply(kind: MembershipChange, objects: &[ObjectReference], combat: &mut CombatState) {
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
        MembershipChange::BecomeUnblocked => {
            let selected = live.collect::<std::collections::BTreeSet<_>>();
            for attacker in &mut combat.attackers {
                if selected.contains(&attacker.attacker) {
                    attacker.block_status = BlockStatus::Unblocked;
                }
            }
        }
    }
}
