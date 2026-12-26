//! A public continuation may be reconstructed by a waiting player, but only
//! the production decision authority may supply its answer.
use super::*;
use crate::{
    PlayerView, PlayerViewError, RecipientCheckpoint, RecipientCheckpointError,
    SemanticDecisionControl, SemanticPendingModes, SemanticPendingSubject, SimulationError,
};
use vizier_core::ValidateDomain;

fn entry_game(text: &str) -> (CardPack, MagicEngine) {
    let pack = CardPack::from_json_lines(&format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-000000000963","name":"Entry Prism","layout":"normal","mana_cost":"{{0}}","type_line":"Artifact","oracle_text":"{text}"}}"#
    )).expect("entry pack");
    let card = pack.id_for_name("Entry Prism").unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([88; 16]),
        [88; 32],
        pack.clone(),
        [(PlayerId(1), vec![card; 2]), (PlayerId(2), vec![card; 2])],
        1,
    )
    .expect("game");
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    for (player, id, command) in [
        (PlayerId(1), 1, MagicCommand::CastSpell { object: source }),
        (PlayerId(1), 2, MagicCommand::PassPriority),
        (PlayerId(2), 3, MagicCommand::PassPriority),
    ] {
        let outcome = engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(id),
                actor: ActorId(u64::from(player.0)),
                player,
                base_revision: engine.state.revision,
                origin: CommandOrigin::Player,
            },
            command,
        );
        assert!(
            !matches!(
                outcome,
                MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
            ),
            "{outcome:?}"
        );
    }
    (pack, engine)
}

fn assert_wait(player: &PlayerView) {
    assert!(player.view().mode.is_none());
    assert!(player.view().decision.is_none());
    assert!(player.view().basic_land_type.is_none());
    assert!(player.view().payment.is_none());
    assert!(player.decision_parent().is_none());
    assert!(player.view().bounded_choice_commands(16).is_err());
}

#[test]
fn public_entry_choices_rebuild_for_both_seats_and_keep_answer_authority() {
    for text in [
        "As this artifact enters, choose a color.",
        "As this artifact enters, choose a basic land type.",
        "As this artifact enters, choose an opponent.",
    ] {
        let (pack, engine) = entry_game(text);
        let original = HypotheticalPosition::new(engine.clone(), 88, BTreeMap::new());
        let expected = original.pending_answers(16).expect("original domain");
        assert!(!expected.choices.is_empty());
        for viewer in [PlayerId(1), PlayerId(2)] {
            let player = projected_view(&engine, viewer);
            let graph = player.recipient().graph();
            assert_eq!(
                graph.decision_control,
                Some(SemanticDecisionControl {
                    subject: PlayerId(1),
                    authority: PlayerId(1),
                })
            );
            assert!(graph.pending_entry_values.is_some());
            if viewer == PlayerId(2) {
                assert_wait(&player);
            }
            let card = pack.id_for_name("Entry Prism").unwrap();
            let decks =
                BTreeMap::from([(PlayerId(1), vec![card; 2]), (PlayerId(2), vec![card; 2])]);
            let hypothesis = crate::sample_root_hypothesis(
                &pack,
                graph,
                player.recipient().knowledge(),
                player.recipient().rights(),
                &decks,
                [89; 32],
            )
            .expect("sample from the view");
            let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
                MatchId([89; 16]),
                [89; 32],
                pack.clone(),
                graph,
                &hypothesis,
            )
            .expect("fresh public-wait root");
            assert_eq!(root.semantic_reference_graph(viewer).unwrap(), *graph);
            let rebuilt_view = projected_view(&root, viewer);
            if viewer == PlayerId(2) {
                assert_wait(&rebuilt_view);
            }
            let rebuilt = HypotheticalPosition::new(root, 89, bindings);
            assert_eq!(rebuilt.pending_answers(16).unwrap(), expected);
            for answer in &expected.choices {
                let mut unauthorized = answer.clone();
                unauthorized.player = PlayerId(2);
                assert_eq!(
                    rebuilt.fork_after_answer(&unauthorized, 1024).err(),
                    Some(SimulationError::InvalidAction)
                );
                let SimulationTransition::Complete {
                    position: actual, ..
                } = original.fork_after_answer(answer, 1024).unwrap()
                else {
                    panic!("original resume")
                };
                let SimulationTransition::Complete {
                    position: restored, ..
                } = rebuilt.fork_after_answer(answer, 1024).unwrap()
                else {
                    panic!("root resume")
                };
                assert_eq!(
                    restored.engine.semantic_reference_graph(viewer).unwrap(),
                    actual.engine.semantic_reference_graph(viewer).unwrap()
                );
            }
        }
    }
}

#[test]
fn public_wait_admission_rejects_missing_foreign_and_conflicting_control() {
    let (pack, engine) = entry_game("As this artifact enters, choose a color.");
    let player = projected_view(&engine, PlayerId(2));
    let checkpoint = player.recipient();
    for control in [
        None,
        Some(SemanticDecisionControl {
            subject: PlayerId(2),
            authority: PlayerId(1),
        }),
        Some(SemanticDecisionControl {
            subject: PlayerId(1),
            authority: PlayerId(99),
        }),
    ] {
        let mut graph = checkpoint.graph().clone();
        graph.decision_control = control;
        assert_eq!(
            RecipientCheckpoint::new(
                checkpoint.knowledge().clone(),
                graph,
                checkpoint.rights().clone()
            )
            .err(),
            Some(RecipientCheckpointError::Graph(
                SimulationError::InvalidObservation
            ))
        );
    }
    let mut forged = checkpoint.graph().clone();
    forged.decision_control.as_mut().unwrap().authority = PlayerId(2);
    let forged_checkpoint = RecipientCheckpoint::new(
        checkpoint.knowledge().clone(),
        forged.clone(),
        checkpoint.rights().clone(),
    )
    .expect("valid seat is not proof of authority");
    assert_eq!(
        PlayerView::from_parts(
            &pack,
            player.match_id(),
            player.projection_epoch(),
            player.view().clone(),
            forged_checkpoint,
            (
                player.text_recipes().clone(),
                player.trigger_text_recipes().clone()
            ),
            None
        )
        .err(),
        Some(PlayerViewError::InconsistentFact("decision.continuation"))
    );
    assert_eq!(
        MagicEngine::from_semantic_graph(
            MatchId([90; 16]),
            [90; 32],
            pack,
            &forged,
            &truth(&engine, &forged)
        )
        .err(),
        Some(SimulationError::InvalidObservation)
    );
    let mut multiple = checkpoint.graph().clone();
    multiple.pending_modes = Some(SemanticPendingModes {
        offered: None,
        suspended_payment: None,
        mana_ability: None,
        collect_evidence: None,
        waiver_declined: false,
        gift: crate::state::GiftPromise::Unannounced,
        subject: SemanticPendingSubject::ResolutionSpell(
            multiple.pending_entry_values.as_ref().unwrap().spell,
        ),
        command_player: PlayerId(2),
        decision_player: PlayerId(1),
        minimum: 1,
        maximum: 1,
        modes: vec![crate::state::ModeId(1)],
    });
    assert_eq!(
        RecipientCheckpoint::new(
            checkpoint.knowledge().clone(),
            multiple,
            checkpoint.rights().clone()
        )
        .err(),
        Some(RecipientCheckpointError::Graph(
            SimulationError::InvalidObservation
        ))
    );
}

#[test]
fn an_authority_cannot_drop_its_actionable_public_prompt() {
    let (pack, engine) = entry_game("As this artifact enters, choose a color.");
    let player = projected_view(&engine, PlayerId(1));
    let mut dropped = player.view().clone();
    dropped.mode = None;
    assert_eq!(
        PlayerView::from_parts(
            &pack,
            player.match_id(),
            player.projection_epoch(),
            dropped,
            player.recipient().clone(),
            (
                player.text_recipes().clone(),
                player.trigger_text_recipes().clone()
            ),
            None
        )
        .err(),
        Some(PlayerViewError::InconsistentFact("decision.continuation"))
    );
}

#[test]
fn public_control_distinguishes_subject_from_authority() {
    let (_, mut engine) = entry_game("As this artifact enters, choose a color.");
    let source = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
    // As in the topology authority test, exercise the engine's separate seat
    // control domain. No root may infer this permission from the supplied seat.
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap()
        .decision_authority
        .insert(
            PlayerId(1),
            crate::state::DecisionAuthority::ControlledBy {
                player: PlayerId(2),
                source: crate::state::ObjectReference::Live(source),
            },
        );
    engine.state.validate().expect("controlled topology");
    let authority = projected_view(&engine, PlayerId(2));
    let waiting = projected_view(&engine, PlayerId(1));
    let control = Some(SemanticDecisionControl {
        subject: PlayerId(1),
        authority: PlayerId(2),
    });
    assert_eq!(authority.recipient().graph().decision_control, control);
    assert_eq!(waiting.recipient().graph().decision_control, control);
    let decision = authority
        .view()
        .mode
        .as_ref()
        .expect("authority's entry choice");
    assert_eq!(
        (decision.subject, decision.authority),
        (PlayerId(1), PlayerId(2))
    );
    assert_wait(&waiting);
    let original = HypotheticalPosition::new(engine.clone(), 91, BTreeMap::new());
    let answers = original
        .pending_answers(16)
        .expect("controlled entry answers");
    let answer = answers.choices.first().expect("entry answer");
    assert_eq!(answer.player, PlayerId(2));
    let mut unauthorized = answer.clone();
    unauthorized.player = PlayerId(1);
    assert_eq!(
        original.fork_after_answer(&unauthorized, 1024).err(),
        Some(SimulationError::InvalidAction)
    );
    let SimulationTransition::Complete {
        position: resumed, ..
    } = original
        .fork_after_answer(answer, 1024)
        .expect("authority resumes the rules subject")
    else {
        panic!("controlled entry resumes")
    };
    assert!(resumed.engine.in_flight.is_none());
    assert!(!resumed.engine.project(PlayerId(2)).battlefield.is_empty());
    // The graph has no topology-control construction yet. Until that exists,
    // root admission must refuse instead of trusting a forged authority seat.
    let graph = authority.recipient().graph();
    assert_eq!(
        MagicEngine::from_semantic_graph(
            MatchId([91; 16]),
            [91; 32],
            engine.pack.clone(),
            graph,
            &truth(&engine, graph)
        )
        .err(),
        Some(SimulationError::InvalidObservation)
    );
}

#[test]
fn a_wait_cannot_admit_private_choice_history_or_an_unannounced_subject() {
    let (pack, engine) = entry_game("As this artifact enters, choose a color.");
    let player = projected_view(&engine, PlayerId(2));
    let checkpoint = player.recipient();
    let mut private_prefix = checkpoint.graph().clone();
    private_prefix
        .pending_entry_values
        .as_mut()
        .unwrap()
        .chosen
        .push(Some(crate::SemanticEntryValue::Color(
            crate::state::Color::White,
        )));
    let mut unannounced = checkpoint.graph().clone();
    let spell = unannounced.pending_entry_values.take().unwrap().spell;
    unannounced.pending_modes = Some(SemanticPendingModes {
        offered: None,
        suspended_payment: None,
        mana_ability: None,
        collect_evidence: None,
        waiver_declined: false,
        gift: crate::state::GiftPromise::Unannounced,
        subject: SemanticPendingSubject::Cast(spell),
        command_player: PlayerId(1),
        decision_player: PlayerId(1),
        minimum: 1,
        maximum: 1,
        modes: vec![crate::state::ModeId(1)],
    });
    for graph in [private_prefix, unannounced] {
        let recipient = RecipientCheckpoint::new(
            checkpoint.knowledge().clone(),
            graph,
            checkpoint.rights().clone(),
        )
        .expect("control structure");
        assert_eq!(
            PlayerView::from_parts(
                &pack,
                player.match_id(),
                player.projection_epoch(),
                player.view().clone(),
                recipient,
                (
                    player.text_recipes().clone(),
                    player.trigger_text_recipes().clone()
                ),
                None
            )
            .err(),
            Some(PlayerViewError::InconsistentFact("decision.continuation"))
        );
    }
}
