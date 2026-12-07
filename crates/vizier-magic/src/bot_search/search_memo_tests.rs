//! A game's searches share what they work out about its positions, and the
//! sharing changes no decision.

use std::sync::Arc;

use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

use super::{MaterialEvaluator, SearchLimits, SearchMemo, minimax};
use crate::{CardPack, MagicEngine, MagicOutcome};

fn game() -> (CardPack, MagicEngine) {
    let pack = crate::bench_boards::pack();
    let id = |name: &str| pack.id_for_name(name).expect("card");
    let green = [vec![id("Forest"); 20], vec![id("Grizzly Bears"); 20]].concat();
    let white = [vec![id("Plains"); 20], vec![id("Savannah Lions"); 20]].concat();
    let live = MagicEngine::new_with_opening_hands(
        MatchId([7; 16]),
        [3; 32],
        pack.clone(),
        [(PlayerId(1), green), (PlayerId(2), white)],
        7,
    )
    .expect("engine");
    (pack, live)
}

const LIMITS: SearchLimits = SearchLimits {
    max_depth: 3,
    max_nodes: 300,
    max_rules_work: 1_000_000,
    work_per_transition: 10_000,
    actions_per_node: 256,
    table_entries: 4096,
    deadline: None,
};

/// Plays a decision's steps on the live engine, as the harness does.
fn play(live: &mut MagicEngine, decision: &crate::SimulationDecision) {
    for step in &decision.steps {
        let id = live
            .in_flight
            .as_ref()
            .map_or(live.state.revision.0 + 10_000, |pending| {
                pending.meta.command_id.0
            });
        let actor = ActorId(u64::from(step.player.0));
        let (meta, command) = live
            .semantic_dispatch(step, actor, ClientCommandId(id))
            .expect("dispatch");
        let outcome = live.submit(meta, command);
        assert!(
            !matches!(
                outcome,
                MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_) | MagicOutcome::WorkYield(_)
            ),
            "{outcome:?}"
        );
    }
}

/// Every search of a game reads back what the searches before it worked
/// out -- keys, facts, actions, leaf values -- and decides what a search
/// with nothing to read back decides, by the same number of nodes and
/// leaves. Under test every fact read back is also computed from the
/// position and required equal.
#[test]
fn a_shared_memo_changes_no_decision_and_hands_keys_back() {
    let (pack, mut live) = game();
    let evaluator = MaterialEvaluator::new(pack);
    let memo = SearchMemo::default();
    for _ in 0..60 {
        if live.project(PlayerId(1)).terminal.is_some() {
            break;
        }
        let actor = live.semantic_actor();
        let alone = minimax(&live.omniscient_search_root(), &evaluator, actor, LIMITS)
            .expect("search alone");
        let shared = minimax(
            &live
                .omniscient_search_root()
                .sharing_memo(Arc::clone(&memo)),
            &evaluator,
            actor,
            LIMITS,
        )
        .expect("search sharing the memo");
        assert_eq!(alone.action, shared.action);
        assert_eq!(alone.score, shared.score);
        assert_eq!(alone.stats.nodes, shared.stats.nodes);
        assert_eq!(alone.stats.evaluations, shared.stats.evaluations);
        let decision = alone.action.or(alone.partial_action).expect("a decision");
        play(&mut live, &decision);
    }
    let memo = memo.lock().expect("memo");
    assert!(memo.keys_read_back() > 0);
    assert!(memo.values_read_back() > 0);
}
