//! Independent recipient roots for the shared discover exile/cast procedure.
use super::{answer_cascade, assert_future, fixture, pass, rebuild, root};
use vizier_core::PlayerId;
use vizier_magic::{MagicCommandMeta, MagicOutcome, SemanticPendingSubject};

fn pending(source: &str, count: usize) -> vizier_magic::MagicEngine {
    let mut engine = fixture(source, count, false);
    for next in 1000..1012 {
        if engine.pending_object_choice_decision().is_some() {
            return engine;
        }
        pass(&mut engine, next);
    }
    panic!("bounded discover prefix");
}

pub(super) fn roots_resume_and_reject_forged_exile() {
    for (source, count) in [
        (
            include_str!(
                "../../../compliance/cases/foundation/02-casting/discover-casts-equal-nonland.mtg"
            ),
            1,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/02-casting/discover-spell-casts-equal-nonland.mtg"
            ),
            1,
        ),
        (
            include_str!("../../../compliance/cases/foundation/02-casting/discover-chosen-x.mtg"),
            4,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/02-casting/discover-source-dies.mtg"
            ),
            1,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/02-casting/discover-return-target.mtg"
            ),
            1,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/02-casting/discover-return-no-target.mtg"
            ),
            1,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/02-casting/discover-counter-saved-value.mtg"
            ),
            3,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/02-casting/discover-counter-chosen-x.mtg"
            ),
            3,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/02-casting/discover-counter-uncounterable.mtg"
            ),
            3,
        ),
    ] {
        let engine = pending(source, count);
        let chooser = engine.pending_object_choice_decision().unwrap().player;
        let wrong_player = PlayerId(if chooser == PlayerId(1) { 2 } else { 1 });
        for viewer in [PlayerId(1), PlayerId(2)] {
            for cast in [false, true] {
                let mut rebuilt = root(&engine, viewer);
                let mut native = engine.clone();
                answer_cascade(&mut native, cast);
                answer_cascade(&mut rebuilt, cast);
                assert_future(&native, &rebuilt);
            }
            let graph = engine.semantic_reference_graph(viewer).unwrap();
            let subject = match graph.pending_object_choice.as_ref().unwrap().subject {
                SemanticPendingSubject::ResolutionAbility(handle) => handle,
                other => panic!("direct discovery subject: {other:?}"),
            };
            for mutation in 0..3 {
                let mut wrong = graph.clone();
                if mutation == 0 {
                    wrong
                        .pending_object_choice
                        .as_mut()
                        .unwrap()
                        .decision_player = wrong_player;
                } else if mutation == 1 {
                    wrong
                        .pending_object_choice
                        .as_mut()
                        .unwrap()
                        .candidates
                        .clear();
                } else {
                    let prefix = &mut wrong
                        .stack
                        .iter_mut()
                        .find(|row| row.object == subject)
                        .unwrap()
                        .references
                        .ordered;
                    prefix.push(prefix[0]);
                }
                assert!(
                    rebuild(&engine, &wrong).is_err(),
                    "mutation {mutation}; {viewer:?}"
                );
            }
            let mut rebuilt = root(&engine, viewer);
            let choice = rebuilt.pending_object_choice_decision().unwrap();
            let meta = MagicCommandMeta {
                match_id: rebuilt.match_id(),
                command_id: rebuilt.pending_command_id().unwrap(),
                actor: vizier_core::ActorId(u64::from(wrong_player.0)),
                player: wrong_player,
                base_revision: rebuilt.state().revision(),
                origin: vizier_magic::CommandOrigin::Player,
            };
            assert!(matches!(
                rebuilt.submit(meta, choice.cancel()),
                MagicOutcome::Rejected(_)
            ));
            let stale = MagicCommandMeta {
                actor: vizier_core::ActorId(u64::from(chooser.0)),
                player: chooser,
                base_revision: vizier_core::StateRevision(0),
                ..meta
            };
            assert!(matches!(
                rebuilt.submit(stale, choice.cancel()),
                MagicOutcome::Rejected(_)
            ));
        }
    }
    modal_cast_announcements_resume_through_roots();
}

fn modal_cast_announcements_resume_through_roots() {
    // Abrade provides a real modal spell at discover's threshold, and the
    // Colossapede supplies a legal creature target after the choice is rebuilt.
    let source = include_str!(
        "../../../compliance/cases/foundation/02-casting/discover-casts-equal-nonland.mtg"
    )
    .replace(
        "03ce2235-50d9-4f67-b588-166b9b37c664",
        "f9db72dc-9a5b-48a4-a86e-7464d9a2166a",
    )
    .replace(
        "state {",
        "state { card oracle \"b2cede1a-3a76-4658-bd12-e9df464d61e5\" as $modal_target { owner = B; zone = battlefield; }",
    );
    assert!(source.contains("f9db72dc-9a5b-48a4-a86e-7464d9a2166a"));
    assert!(!source.contains("03ce2235-50d9-4f67-b588-166b9b37c664"));
    let mut native = pending(&source, 1);
    let choice = native.pending_object_choice_decision().unwrap();
    super::submit(
        &mut native,
        choice.player,
        choice.choose(choice.candidates[0]).unwrap(),
        1501,
    );
    let mut rebuilt = root(&native, PlayerId(1));
    for engine in [&mut native, &mut rebuilt] {
        let modes = engine.pending_mode_decision().unwrap();
        super::submit(
            engine,
            modes.player,
            vizier_magic::MagicCommand::ChooseModes {
                decision_id: modes.id,
                decision_revision: modes.expected_revision,
                modes: vec![vizier_magic::state::ModeId(1)],
            },
            1502,
        );
    }
    assert_future(&native, &rebuilt);
    // Rebuild again at the target choice, so inheritance alone cannot mask a
    // recipient reconstruction that dropped the parent evaluator.
    rebuilt = root(&native, PlayerId(1));
    for engine in [&mut native, &mut rebuilt] {
        let targets = engine.pending_target_decision().unwrap();
        let object = engine
            .state()
            .active_flow_context()
            .unwrap()
            .objects_in(
                engine
                    .state()
                    .active_flow_context()
                    .unwrap()
                    .location(vizier_magic::state::ZoneKind::Battlefield, None)
                    .unwrap(),
            )
            .unwrap()[0];
        super::submit(
            engine,
            targets.player,
            vizier_magic::MagicCommand::ChooseTargets {
                decision_id: targets.id,
                decision_revision: targets.expected_revision,
                groups: vec![vizier_magic::TargetSelection {
                    group_id: targets.groups[0].id,
                    targets: vec![vizier_magic::Target::Object(object)],
                    divisions: Vec::new(),
                }],
            },
            1503,
        );
        super::finish(engine);
    }
    assert_future(&native, &rebuilt);
}
