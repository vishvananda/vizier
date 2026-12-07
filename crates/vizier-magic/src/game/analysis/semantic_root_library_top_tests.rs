//! Ordered hand-to-library answers preserve their production draw prefix.
use std::collections::BTreeMap;

use super::{FOREST, MOUNTAIN, projected_view, truth};
use crate::game::analysis::simulation_actions::Context;
use crate::state::ZoneKind;
use crate::{
    CommandOrigin, HypotheticalPosition, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaPaymentChoice, PuzzleCard, PuzzleSetup, SemanticDecisionAnswer, SemanticDecisionKind,
    SimulationTransition, ViewerProjection,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

fn pending_library_top(hidden_mountains: bool) -> MagicEngine {
    let pack = crate::game::test_support::supported_playtest_pack();
    let brainstorm = pack.id_for_name("Brainstorm").expect("Brainstorm");
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let island = pack.id_for_name("Island").expect("Island");
    let card = |definition, owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(brainstorm, PlayerId(1), ZoneKind::Hand),
        card(mountain, PlayerId(1), ZoneKind::Hand),
        card(island, PlayerId(1), ZoneKind::Battlefield),
    ];
    cards.extend((0..8).map(|_| card(forest, PlayerId(1), ZoneKind::Library)));
    let hidden = if hidden_mountains { mountain } else { forest };
    cards.extend((0..8).map(|_| card(hidden, PlayerId(2), ZoneKind::Library)));
    let mut engine = MagicEngine::new_puzzle(
        MatchId([215; 16]),
        [216; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("library-top puzzle");
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    for (step, (player, id)) in [
        (PlayerId(1), 1),
        (PlayerId(1), 1),
        (PlayerId(1), 2),
        (PlayerId(2), 3),
    ]
    .into_iter()
    .enumerate()
    {
        let command = match step {
            0 => MagicCommand::CastSpell { object: source },
            1 => {
                let payment = engine.pending_payment().expect("payment");
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::auto_pay(),
                }
            }
            _ => MagicCommand::PassPriority,
        };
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
        let expected = match step {
            0 => matches!(outcome, MagicOutcome::SuspendedPayment(_)),
            1 | 2 => matches!(outcome, MagicOutcome::Committed(_)),
            3 => matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)),
            _ => unreachable!(),
        };
        assert!(expected, "step {step}: {outcome:?}");
    }
    engine
        .pending_object_group_decision()
        .expect("library-top prompt");
    assert!(
        engine
            .in_flight
            .as_ref()
            .and_then(|cursor| cursor.evaluation.as_ref())
            .is_some()
    );
    engine
}

#[test]
fn evaluated_library_top_rebuilds_without_repeating_draws() {
    let engine = pending_library_top(false);
    let viewer = PlayerId(1);
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let view = super::try_projected_view_with_projection(&engine, viewer, &mut projection)
        .expect("library-top view");
    let graph = view.recipient().graph().clone();
    let choice = graph
        .pending_object_group
        .as_ref()
        .expect("ordered hand choice");
    assert_eq!(
        (choice.minimum, choice.maximum, choice.ordered),
        (2, 2, true)
    );
    assert_eq!(choice.candidates.len(), 4);
    let opponent = projected_view(&engine, PlayerId(2));
    assert!(opponent.recipient().graph().pending_object_group.is_none());
    assert!(opponent.view().object_group.is_none());
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([217; 16]),
        [218; 32],
        engine.card_pack().clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent ordered root");
    let (context, _) = Context::semantic_seed(&root, &bindings, viewer).expect("root context");
    assert_eq!(
        super::super::export(&root, &context).expect("root graph"),
        graph
    );
    for state in [&engine, &root] {
        assert_eq!(
            state
                .objects_in(state.location(ZoneKind::Hand, Some(viewer)))
                .len(),
            4
        );
        assert_eq!(
            state
                .objects_in(state.location(ZoneKind::Library, Some(viewer)))
                .len(),
            5
        );
    }
    let original_bindings: BTreeMap<_, _> = graph
        .battlefield
        .iter()
        .map(|row| row.handle)
        .chain(graph.stack.iter().map(|row| row.object))
        .chain(graph.recipient_hand.iter().map(|row| row.handle))
        .chain(
            graph
                .zones
                .iter()
                .flat_map(|zone| zone.cards.iter().map(|row| row.handle)),
        )
        .map(|handle| {
            (
                handle,
                projection.resolve(handle.0).expect("original binding"),
            )
        })
        .collect();
    let native = HypotheticalPosition::new(engine.clone(), 1, original_bindings);
    let rebuilt = HypotheticalPosition::new(root, 2, bindings.clone());
    let answers = native.pending_answers(64).expect("native answers");
    assert_eq!(rebuilt.pending_answers(64).expect("root answers"), answers);
    // Pick two distinct faces and test both orders; candidate order is not
    // the player's top-to-bottom answer.
    let mountain = graph
        .recipient_hand
        .iter()
        .find(|row| {
            row.definition
                == engine
                    .card_pack()
                    .id_for_oracle(MOUNTAIN)
                    .expect("Mountain")
        })
        .expect("Mountain hand")
        .handle;
    let forest = choice
        .candidates
        .iter()
        .copied()
        .find(|handle| *handle != mountain)
        .expect("Forest hand");
    for objects in [vec![mountain, forest], vec![forest, mountain]] {
        let answer = SemanticDecisionAnswer {
            player: viewer,
            kind: SemanticDecisionKind::Objects {
                kind: choice.kind,
                objects: objects.clone(),
            },
        };
        let SimulationTransition::Complete {
            position: native, ..
        } = native
            .fork_after_answer(&answer, 100_000)
            .expect("native ordered answer")
        else {
            panic!("native answer did not complete")
        };
        let SimulationTransition::Complete {
            position: rebuilt, ..
        } = rebuilt
            .fork_after_answer(&answer, 100_000)
            .expect("root ordered answer")
        else {
            panic!("root answer did not complete")
        };
        assert_eq!(
            rebuilt
                .engine
                .semantic_reference_graph(viewer)
                .expect("root result"),
            native
                .engine
                .semantic_reference_graph(viewer)
                .expect("native result")
        );
        assert_eq!(
            rebuilt
                .engine
                .objects_in(rebuilt.engine.location(ZoneKind::Hand, Some(viewer)))
                .len(),
            2
        );
        let library = rebuilt
            .engine
            .objects_in(rebuilt.engine.location(ZoneKind::Library, Some(viewer)));
        assert_eq!(library.len(), 7);
        assert_eq!(
            library
                .iter()
                .rev()
                .take(2)
                .map(|object| rebuilt
                    .engine
                    .card_definition(*object)
                    .expect("placed card"))
                .collect::<Vec<_>>(),
            objects
                .iter()
                .map(|handle| graph
                    .recipient_hand
                    .iter()
                    .find(|row| row.handle == *handle)
                    .expect("selected hand card")
                    .definition)
                .collect::<Vec<_>>()
        );
        assert!(rebuilt.engine.pending_object_group_decision().is_none());
    }
}

#[test]
fn evaluated_library_top_is_private_and_rejects_forged_groups() {
    let engine = pending_library_top(false);
    let twin = pending_library_top(true);
    let graph = projected_view(&engine, PlayerId(1))
        .recipient()
        .graph()
        .clone();
    assert_eq!(
        graph,
        *projected_view(&twin, PlayerId(1)).recipient().graph()
    );
    for mutation in 0..6 {
        let mut forged = graph.clone();
        let choice = forged.pending_object_group.as_mut().expect("group");
        match mutation {
            0 => choice.candidates.reverse(),
            1 => {
                choice.candidates.pop();
            }
            2 => choice.ordered = false,
            3 => choice.maximum = 1,
            4 => choice.decision_player = PlayerId(2),
            5 => choice.source = Some(graph.battlefield[0].handle),
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph_with_bindings(
                MatchId([219; 16]),
                [220; 32],
                engine.card_pack().clone(),
                &forged,
                &truth(&engine, &graph),
            )
            .is_err(),
            "forgery {mutation} admitted"
        );
    }
}
