//! What a search node costs on the bench boards, as counts. Each cut of the
//! state representation pass (design/bot-state-representation.md) lands as
//! an assertion here: derivations, index builds and memo renewals per
//! transition or projection, so a regression is a failing one-second test.
use crate::bench_boards;
use crate::state::profile::{TransitionCounts, begin_transition_counts, finish_transition_counts};
use crate::{HypotheticalPosition, SimulationAction, SimulationActionKind, SimulationTransition};

const STEP_WORK: u32 = 4_096;

fn counted(run: impl FnOnce()) -> TransitionCounts {
    begin_transition_counts();
    run();
    finish_transition_counts()
}

fn pass(position: &HypotheticalPosition) -> HypotheticalPosition {
    let pass = SimulationAction {
        player: position.actor(),
        kind: SimulationActionKind::Pass,
    };
    match position.fork_after(&pass, STEP_WORK).expect("pass") {
        SimulationTransition::Complete { position, .. } => position,
        SimulationTransition::WorkLimit { .. } | SimulationTransition::Illegal { .. } => {
            panic!("a pass completes")
        }
    }
}

fn index_builds(counts: &TransitionCounts) -> [usize; 4] {
    [
        counts.characteristic_index_builds,
        counts.static_source_index_builds,
        counts.conditional_duration_index_builds,
        counts.proposal_index_builds,
    ]
}

/// A fork shares its parent's indexes: a child of a warm position projects
/// and transitions without building one.
#[test]
fn a_fork_of_a_warm_position_builds_no_index() {
    let pack = bench_boards::pack();
    let root = bench_boards::position(&pack, "wide");
    // A transition warms every index the next one reads.
    let warm = pass(&root);
    let _ = warm.legal_actions(64).expect("actions");

    let child = warm.fork();
    let projected = counted(|| {
        let _ = child.legal_actions(64).expect("actions");
    });
    assert_eq!(index_builds(&projected), [0; 4], "{projected:?}");

    let passed = counted(|| {
        let _ = pass(&child);
    });
    assert_eq!(index_builds(&passed), [0; 4], "{passed:?}");
}

/// A child's invalidation replaces the child's index alone: the parent's
/// stays valid and is not rebuilt.
#[test]
fn a_child_invalidation_leaves_the_parent_index() {
    let pack = bench_boards::pack();
    let root = bench_boards::position(&pack, "t25");
    let _ = root.legal_actions(64).expect("actions");
    let parent_state = &root.engine().state;
    let rules = root.engine().characteristic_rules.clone();

    // A land destruction spell on a Forest: the resolution's zone change
    // invalidates the child's static-source and characteristic indexes.
    let cast = root
        .decisions(64, STEP_WORK)
        .expect("decisions")
        .edges
        .into_iter()
        .find(|edge| {
            edge.decision
                .steps
                .first()
                .is_some_and(|step| matches!(step.kind, SimulationActionKind::Cast(_)))
        })
        .expect("a spell to cast");
    let (child, _) = cast
        .reached(&root, STEP_WORK)
        .expect("cast")
        .expect("complete");
    let resolved = pass(&pass(&child));
    let _ = resolved.legal_actions(64).expect("actions");

    assert!(
        parent_state
            .validate_characteristic_effect_index()
            .expect("index"),
        "the parent's characteristic index is what a full scan builds"
    );
    assert!(
        parent_state
            .validate_static_contribution_source_index(pack.catalog(), &rules)
            .expect("index"),
        "the parent's static-source index is what a full scan builds"
    );
    let reread = counted(|| {
        let _ = root.legal_actions(64).expect("actions");
    });
    assert_eq!(index_builds(&reread), [0; 4], "{reread:?}");
}

/// Every position within `depth` decisions of the root, at most `width`
/// children each: enough of the tree to walk, on a board that offers
/// thousands of declarations.
fn explore(root: &HypotheticalPosition, depth: usize, width: usize) -> Vec<HypotheticalPosition> {
    let mut found = vec![root.clone()];
    let mut frontier = vec![root.clone()];
    for _ in 0..depth {
        let mut next = Vec::new();
        for position in &frontier {
            if position.terminal().is_some() {
                continue;
            }
            let decisions = position.decisions(64, STEP_WORK).expect("decisions");
            for edge in decisions.edges.iter().take(width) {
                let Some((reached, _)) = edge.reached(position, STEP_WORK).expect("edge") else {
                    continue;
                };
                next.push(reached);
            }
        }
        found.extend(next.iter().cloned());
        frontier = next;
    }
    found
}

fn derivations(counts: &TransitionCounts) -> [usize; 2] {
    [
        counts.characteristic_derivations,
        counts.characteristic_controller_derivations,
    ]
}

/// A pass changes priority and nothing else: on the vanilla board every
/// entry survives it, and the child projects from its parent's memo.
#[test]
fn a_pass_on_the_wide_board_derives_nothing() {
    let pack = bench_boards::pack();
    let root = bench_boards::position(&pack, "wide");
    let _ = root.legal_actions(64).expect("actions");

    let counts = counted(|| {
        let child = pass(&root);
        let _ = child.legal_actions(64).expect("actions");
    });
    assert_eq!(derivations(&counts), [0, 0], "{counts:?}");
}

/// Under a Crusade every derivation reads its source, and a pass changes
/// only priority, a cursor: every board-dependent entry survives it too.
#[test]
fn a_pass_on_the_lord_board_derives_nothing() {
    let pack = bench_boards::pack();
    let root = bench_boards::position(&pack, "lord");
    let _ = root.legal_actions(64).expect("actions");

    let counts = counted(|| {
        let child = pass(&root);
        let _ = child.legal_actions(64).expect("actions");
    });
    assert_eq!(derivations(&counts), [0, 0], "{counts:?}");
}

/// Every memo hit through forks and transitions of every kind the boards
/// offer agrees with a fresh derivation, and so does every entry that was
/// never read.
#[test]
fn explores_verify_every_memo_entry() {
    let pack = bench_boards::pack();
    for name in ["wide", "lord", "t25", "t26", "t21"] {
        let root = bench_boards::position(&pack, name);
        let _verification = crate::state::MemoVerification::enter();
        let positions = explore(&root, 2, 6);
        assert!(positions.len() > 1, "{name} explores");
        for position in &positions {
            let engine = position.engine();
            crate::state::verify_remembered(
                &engine.state,
                engine.pack.catalog(),
                &engine.characteristic_rules,
            );
        }
    }
}

/// The actor read from the flow at a declaration agrees with the actor the
/// projection offers, on every explored position of every board.
#[test]
fn the_flow_names_the_actor_the_projection_offers() {
    let pack = bench_boards::pack();
    for name in bench_boards::NAMES {
        let root = bench_boards::position(&pack, name);
        for position in explore(&root, 2, 6) {
            let engine = position.engine();
            assert_eq!(
                position.actor(),
                super::super::hypothetical::projected_decision_actor(engine),
                "{name}"
            );
        }
    }
}
