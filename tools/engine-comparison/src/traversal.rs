use crate::measure::{Sample, measure};
use crate::{accepted, cantrip_driver as c, vizier_driver as v};
use cantrip_engine::Game;
use std::hint::black_box;
use vizier_magic::{MagicCommand, MagicEngine};

pub struct VizierRoot {
    engine: MagicEngine,
    command: v::Command,
    group: &'static str,
}
pub struct CantripRoot {
    engine: Game,
    command: c::Command,
}

pub fn vizier_roots(t: &v::Transcript) -> Vec<VizierRoot> {
    verify_vizier_chain(t);
    let mut engine = t.initial.clone();
    let mut roots = Vec::new();
    for (meta, command) in &t.commands {
        let group = match command {
            MagicCommand::PassPriority
                if engine.project(vizier_core::PlayerId(1)).priority.stack_size > 0 =>
            {
                "stack_pass"
            }
            MagicCommand::PassPriority => "pass",
            MagicCommand::ActivateManaAbility { .. } => "mana",
            MagicCommand::PlayLand { .. } => "land",
            MagicCommand::CastSpell { .. } => "cast",
            MagicCommand::DeclareAttackers { .. } | MagicCommand::DeclareBlockers { .. } => {
                "combat"
            }
            _ => "choice",
        };
        let parent = engine.serialization_record();
        let mut expected = engine.clone();
        let expected_outcome = expected.submit(*meta, command.clone());
        accepted(&expected_outcome);
        expected.experimental_trim_search_history();
        let (outcome, rewind) = engine.experimental_reversible_submit(*meta, command.clone());
        assert_eq!(outcome, expected_outcome);
        assert_eq!(
            engine.serialization_record(),
            expected.serialization_record()
        );
        rewind.apply(&mut engine);
        assert_eq!(
            engine.serialization_record(),
            parent,
            "rewind failed for {command:?}"
        );
        assert_eq!(
            engine.state().canonical_hash(),
            expected_parent_hash(&parent)
        );
        let (_, mut edge) = engine.experimental_record_edge(*meta, command.clone());
        edge.undo(&mut engine);
        assert_eq!(engine.serialization_record(), parent);
        edge.redo(&mut engine);
        assert_eq!(
            engine.serialization_record(),
            expected.serialization_record(),
            "redo failed for {command:?}"
        );
        edge.undo(&mut engine);
        assert_eq!(engine.serialization_record(), parent);
        roots.push(VizierRoot {
            engine: engine.clone(),
            command: (*meta, command.clone()),
            group,
        });
        engine = expected;
    }
    roots
}

fn verify_vizier_chain(t: &v::Transcript) {
    let mut engine = t.initial.clone();
    for _ in 0..2 {
        let mut parents = Vec::new();
        for (meta, command) in &t.commands {
            let before = engine.serialization_record();
            let (outcome, rewind) = engine.experimental_reversible_submit(*meta, command.clone());
            accepted(&outcome);
            parents.push((before, rewind));
        }
        assert_eq!(engine.state(), t.final_engine.state());
        for (parent, rewind) in parents.into_iter().rev() {
            rewind.apply(&mut engine);
            assert_eq!(engine.serialization_record(), parent, "multi-level undo");
        }
        assert_eq!(
            engine.serialization_record(),
            t.initial.serialization_record()
        );
    }
    let (mut meta, command) = t.commands[0].clone();
    meta.match_id = vizier_core::MatchId([0; 16]);
    let before = engine.serialization_record();
    let (outcome, rewind) = engine.experimental_reversible_submit(meta, command);
    assert!(matches!(outcome, vizier_magic::MagicOutcome::Rejected(_)));
    rewind.apply(&mut engine);
    assert_eq!(
        engine.serialization_record(),
        before,
        "rejected submit undo"
    );
}

fn expected_parent_hash(record: &vizier_magic::MagicEngineRecord) -> vizier_core::Hash256 {
    record.state.canonical_hash()
}

pub fn cantrip_roots(t: &c::Transcript) -> Vec<CantripRoot> {
    let mut engine = t.initial.fork_for_search();
    let mut roots = Vec::new();
    for command in &t.commands {
        let parent = engine.state.clone();
        let root = engine.at;
        let mut fresh = engine.fork_for_search();
        c::submit(&mut fresh, command);
        c::submit(&mut engine, command);
        assert_eq!(engine.state, fresh.state);
        let child = engine.at;
        engine.goto(root);
        assert_eq!(engine.state, parent);
        roots.push(CantripRoot {
            engine: engine.fork_for_search(),
            command: command.clone(),
        });
        engine.goto(child);
        assert_eq!(engine.state, fresh.state);
    }
    roots
}

pub fn run_vizier(roots: &[VizierRoot], round: usize, repeats: usize) -> Vec<Sample> {
    let mut samples = Vec::new();
    for group in [
        "all",
        "pass",
        "stack_pass",
        "mana",
        "land",
        "cast",
        "choice",
        "combat",
    ] {
        let selected: Vec<_> = roots
            .iter()
            .filter(|r| group == "all" || r.group == group)
            .collect();
        if selected.is_empty() {
            continue;
        }
        for undo in if round.is_multiple_of(2) {
            [false, true]
        } else {
            [true, false]
        } {
            let mut working: Vec<_> = selected.iter().map(|r| r.engine.clone()).collect();
            let label = format!(
                "{}_{}",
                if undo {
                    "make_unmake"
                } else {
                    "clone_make_drop"
                },
                group
            );
            let sample = measure("vizier", &label, round, repeats * selected.len(), || {
                for _ in 0..repeats {
                    for (root, work) in selected.iter().zip(&mut working) {
                        if undo {
                            let (outcome, rewind) = work.experimental_reversible_submit(
                                root.command.0,
                                root.command.1.clone(),
                            );
                            black_box(outcome);
                            rewind.apply(work);
                        } else {
                            let mut child = root.engine.clone();
                            black_box(child.submit(root.command.0, root.command.1.clone()));
                            child.experimental_trim_search_history();
                            black_box(child);
                        }
                    }
                }
            });
            for (root, work) in selected.iter().zip(&working) {
                assert_eq!(root.engine.state(), work.state());
            }
            samples.push(sample);
        }
    }
    samples.extend(vizier_cached(roots, round, repeats));
    samples
}

fn vizier_cached(roots: &[VizierRoot], round: usize, repeats: usize) -> Vec<Sample> {
    let mut working: Vec<_> = roots
        .iter()
        .map(|root| {
            let mut engine = root.engine.clone();
            let (_, mut edge) =
                engine.experimental_record_edge(root.command.0, root.command.1.clone());
            let child = engine.clone();
            edge.undo(&mut engine);
            (engine, edge, child)
        })
        .collect();
    let mut samples = Vec::new();
    for redo in if round.is_multiple_of(2) {
        [false, true]
    } else {
        [true, false]
    } {
        let label = if redo {
            "cached_redo_undo_all"
        } else {
            "cached_clone_drop_all"
        };
        samples.push(measure(
            "vizier",
            label,
            round,
            repeats * roots.len(),
            || {
                for _ in 0..repeats {
                    for (engine, edge, child) in &mut working {
                        if redo {
                            edge.redo(engine);
                            edge.undo(engine);
                        } else {
                            black_box(child.clone());
                        }
                    }
                }
            },
        ));
    }
    for (root, (engine, _, _)) in roots.iter().zip(&working) {
        assert_eq!(root.engine.state(), engine.state());
    }
    samples
}

pub fn run_cantrip(roots: &[CantripRoot], round: usize, repeats: usize) -> Vec<Sample> {
    let mut samples = Vec::new();
    for undo in if round.is_multiple_of(2) {
        [false, true]
    } else {
        [true, false]
    } {
        let mut working: Vec<_> = roots.iter().map(|r| r.engine.fork_for_search()).collect();
        let label = if undo {
            "fresh_make_unmake_drop_all"
        } else {
            "clone_make_drop_all"
        };
        samples.push(measure(
            "cantrip",
            label,
            round,
            repeats * roots.len(),
            || {
                for _ in 0..repeats {
                    for (root, work) in roots.iter().zip(&mut working) {
                        if undo {
                            let at = work.at;
                            c::submit(work, &root.command);
                            work.goto(at);
                            // Discard the explored edge so the next answer really runs.
                            // Tree disposal/replacement is timed, just as child disposal
                            // is timed in the cloning arm. Keep the working state hot.
                            let root = work.tree.next();
                            work.tree = cantrip_engine::tree::Tree::rooted(
                                root,
                                (work.state.mark(), work.log.len()),
                            );
                            work.at = root;
                        } else {
                            let mut child = root.engine.fork_for_search();
                            c::submit(&mut child, &root.command);
                            black_box(child);
                        }
                    }
                }
            },
        ));
        for (root, work) in roots.iter().zip(&working) {
            assert_eq!(root.engine.state, work.state);
        }
    }
    let mut working: Vec<_> = roots
        .iter()
        .map(|r| {
            let mut game = r.engine.fork_for_search();
            let parent = game.at;
            c::submit(&mut game, &r.command);
            let child = game.at;
            game.goto(parent);
            (game, parent, child)
        })
        .collect();
    let children: Vec<_> = working
        .iter_mut()
        .map(|(game, parent, child)| {
            game.goto(*child);
            let copy = game.fork_for_search();
            game.goto(*parent);
            copy
        })
        .collect();
    for redo in if round.is_multiple_of(2) {
        [false, true]
    } else {
        [true, false]
    } {
        let label = if redo {
            "cached_redo_undo_all"
        } else {
            "cached_clone_drop_all"
        };
        samples.push(measure(
            "cantrip",
            label,
            round,
            repeats * roots.len(),
            || {
                for _ in 0..repeats {
                    if redo {
                        for (game, parent, child) in &mut working {
                            game.goto(*child);
                            game.goto(*parent);
                        }
                    } else {
                        for child in &children {
                            black_box(child.fork_for_search());
                        }
                    }
                }
            },
        ));
    }
    for (root, (engine, _, _)) in roots.iter().zip(&working) {
        assert_eq!(root.engine.state, engine.state);
    }
    samples
}
