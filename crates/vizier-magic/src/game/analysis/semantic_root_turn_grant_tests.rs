//! Turn grants bind their public or retained sources before root admission.

use super::*;
use crate::game::test_support::Driver;
use crate::state::{PriorityState, StepKind};
use crate::{PuzzleCard, PuzzleSetup, SemanticDecisionKind};

fn scene(twin: bool) -> MagicEngine {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/player-view-turn-grants.jsonl"
    )))
    .unwrap();
    let rows = [
        ("Time Walk", PlayerId(1), ZoneKind::Hand, false),
        ("Island", PlayerId(1), ZoneKind::Battlefield, false),
        ("Forest", PlayerId(1), ZoneKind::Battlefield, false),
        (
            "Tawnos's Weaponry",
            PlayerId(1),
            ZoneKind::Battlefield,
            true,
        ),
    ];
    let mut cards = rows
        .into_iter()
        .map(|(name, owner, zone, tapped)| PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner,
            zone,
            tapped,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect::<Vec<_>>();
    for player in [PlayerId(1), PlayerId(2)] {
        let name = if player == PlayerId(2) && twin {
            "Island"
        } else {
            "Forest"
        };
        cards.extend((0..6).map(|_| PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner: player,
            zone: ZoneKind::Library,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        }));
    }
    MagicEngine::new_puzzle(
        MatchId([241; 16]),
        [242; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn queued_turn(twin: bool) -> (MagicEngine, Driver) {
    let mut engine = scene(twin);
    let mut driver = Driver::new();
    for activation in engine.available_mana_abilities(PlayerId(1)) {
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateManaAbility { activation },
        );
    }
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: spell },
    );
    driver.resolve(&mut engine);
    assert_eq!(engine.active_flow().turn.upcoming_turns_len(), 1);
    (engine, driver)
}

fn await_optional_untap(engine: &mut MagicEngine, driver: &mut Driver) {
    for _ in 0..32 {
        match &engine.active_flow().priority {
            PriorityState::Window { .. } => match driver.pass_holder(engine) {
                MagicOutcome::Committed(_) => {}
                MagicOutcome::SuspendedTapState(_) => return,
                outcome @ (MagicOutcome::SuspendedValueChoice(_)
                | MagicOutcome::Rejected(_)
                | MagicOutcome::SuspendedVariables(_)
                | MagicOutcome::SuspendedModes(_)
                | MagicOutcome::Suspended(_)
                | MagicOutcome::SuspendedObjectChoice(_)
                | MagicOutcome::SuspendedBasicLandType(_)
                | MagicOutcome::SuspendedTextWord(_)
                | MagicOutcome::SuspendedManaAbility(_)
                | MagicOutcome::SuspendedDamageOrder(_)
                | MagicOutcome::SuspendedReplacement(_)
                | MagicOutcome::SuspendedObjectGroup(_)
                | MagicOutcome::SuspendedProliferate(_)
                | MagicOutcome::SuspendedVenture(_)
                | MagicOutcome::SuspendedComponent(_)
                | MagicOutcome::SuspendedDiscardPlacement(_)
                | MagicOutcome::SuspendedPayment(_)
                | MagicOutcome::DecisionAborted
                | MagicOutcome::WorkYield(_)
                | MagicOutcome::Faulted(_)) => panic!("turn progress: {outcome:?}"),
            },
            PriorityState::Unavailable
                if engine.active_flow().turn.step == Some(StepKind::DeclareAttackers) =>
            {
                driver.commit(
                    engine,
                    PlayerId(1),
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: Vec::new(),
                        defender: PlayerId(2),
                        bands: Vec::new(),
                    },
                );
            }
            PriorityState::Unavailable
                if engine.active_flow().turn.step == Some(StepKind::DeclareBlockers) =>
            {
                driver.commit(
                    engine,
                    PlayerId(2),
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                );
            }
            state @ (PriorityState::Unavailable | PriorityState::TriggerPlacement { .. }) => {
                panic!("unexpected turn progress {state:?}")
            }
        }
    }
    panic!("optional untap not reached");
}

fn materialize(
    engine: &MagicEngine,
    viewer: PlayerId,
) -> (
    MagicEngine,
    BTreeMap<crate::AnalysisHandle, vizier_core::ObjectId>,
) {
    let graph = engine.semantic_reference_graph(viewer).unwrap();
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([243; 16]),
        [244; 32],
        engine.pack.clone(),
        &graph,
        &truth(engine, &graph),
    )
    .expect("queued turn source is bound");
    let (context, _) =
        crate::game::analysis::simulation_actions::Context::semantic_seed(&root, &bindings, viewer)
            .unwrap();
    assert_eq!(super::super::export(&root, &context).unwrap(), graph);
    (root, bindings)
}

fn rebuild(engine: &MagicEngine, viewer: PlayerId) -> HypotheticalPosition {
    let (root, bindings) = materialize(engine, viewer);
    HypotheticalPosition::new(root, 243, bindings)
}

fn sparse_reexport(engine: &MagicEngine, viewer: PlayerId) {
    let player = projected_view(engine, viewer);
    let graph = player.recipient().graph();
    let facts = crate::RecipientPaymentFacts::from_view(
        engine.card_pack(),
        graph,
        player.recipient().knowledge(),
        player.recipient().rights(),
    )
    .unwrap();
    let (root, bindings) = MagicEngine::from_payment_facts_with_bindings(
        MatchId([243; 16]),
        [244; 32],
        engine.pack.clone(),
        graph,
        &facts,
    )
    .unwrap();
    let (context, _) =
        crate::game::analysis::simulation_actions::Context::semantic_seed(&root, &bindings, viewer)
            .unwrap();
    assert_eq!(super::super::export(&root, &context).unwrap(), *graph);
}

#[test]
fn queued_extra_turn_source_survives_optional_untap_reconstruction() {
    let mut graphs = Vec::new();
    for twin in [false, true] {
        let (mut engine, mut driver) = queued_turn(twin);
        for viewer in [PlayerId(1), PlayerId(2)] {
            rebuild(&engine, viewer);
            sparse_reexport(&engine, viewer);
        }
        await_optional_untap(&mut engine, &mut driver);
        let viewer = PlayerId(1);
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        assert!(graph.pending_optional_untap.is_some());
        assert_eq!(graph.turn.upcoming_turns_len(), 1);
        graphs.push(graph);
        let rebuilt = rebuild(&engine, viewer);
        sparse_reexport(&engine, viewer);
        let original = HypotheticalPosition::new(engine.clone(), 241, BTreeMap::new());
        let answers = original.pending_answers(64).unwrap();
        assert_eq!(rebuilt.pending_answers(64).unwrap(), answers);
        assert_eq!(answers.choices.len(), 2);
        for answer in answers.choices {
            assert!(matches!(
                answer.kind,
                SemanticDecisionKind::TappedState { .. }
            ));
            let SimulationTransition::Complete {
                position: native, ..
            } = original.fork_after_answer(&answer, 100_000).unwrap()
            else {
                panic!("native answer");
            };
            let SimulationTransition::Complete { position: root, .. } =
                rebuilt.fork_after_answer(&answer, 100_000).unwrap()
            else {
                panic!("root answer");
            };
            assert_eq!(
                root.engine.semantic_reference_graph(viewer).unwrap(),
                native.engine.semantic_reference_graph(viewer).unwrap()
            );
            assert_eq!(root.engine.active_flow().turn.upcoming_turns_len(), 0);
            assert_eq!(root.engine.active_player(), Some(viewer));
            let SemanticDecisionKind::TappedState { tapped, .. } = answer.kind else {
                unreachable!()
            };
            // Checkpoint complete engines before search drops their journal.
            for mut checked in [engine.clone(), materialize(&engine, viewer).0] {
                let cursor = checked.in_flight.as_ref().unwrap();
                let command = MagicCommand::ChooseTappedState {
                    decision_id: cursor.decision,
                    decision_revision: cursor.decision_revision,
                    tapped,
                };
                let mut mirror = Driver::new();
                mirror.next_command = cursor.meta.command_id.0;
                mirror.checkpoint(&checked);
                mirror.commit(&mut checked, viewer, command);
            }
        }
    }
    assert_eq!(graphs[0], graphs[1], "opponent libraries stay hidden");
}

#[test]
fn public_turn_and_phase_grants_bind_live_sources_in_recipient_roots() {
    use crate::game::semantic_setup::SemanticSetup;
    use crate::state::{MagicEventKind, ObjectReference, PhaseGrant, PhaseKind, TurnGrant};
    let mut setup = SemanticSetup::new(scene(false)).unwrap();
    let engine = setup.engine();
    let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let before = engine.active_flow().turn.clone();
    let mut after = before.clone();
    let created_at = engine.state.next_timestamp;
    let schedule = after.schedule_mut();
    schedule.upcoming_turns = [
        TurnGrant {
            player: PlayerId(2),
            source: Some(ObjectReference::Live(source)),
            created_at,
        },
        TurnGrant {
            player: PlayerId(1),
            source: None,
            created_at,
        },
    ]
    .into();
    schedule.extra_phases = [PhaseGrant {
        upkeep_only: false,
        phase: PhaseKind::Combat,
        source: ObjectReference::Live(source),
        created_at,
    }]
    .into();
    setup
        .stage(vec![MagicEventKind::TurnChanged {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            before,
            after,
        }])
        .unwrap();
    let engine = setup.finish_at_observed_boundary().unwrap();
    for viewer in [PlayerId(1), PlayerId(2)] {
        rebuild(&engine, viewer);
        sparse_reexport(&engine, viewer);
        let mut invalid = engine.semantic_reference_graph(viewer).unwrap();
        invalid.turn.schedule_mut().extra_phases[0].source =
            crate::SemanticObjectReference::Present(crate::AnalysisHandle(u64::MAX));
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([243; 16]),
                [244; 32],
                engine.pack.clone(),
                &invalid,
                &truth(&engine, &invalid),
            )
            .is_err(),
            "unbound grant source rejects"
        );
    }
}
