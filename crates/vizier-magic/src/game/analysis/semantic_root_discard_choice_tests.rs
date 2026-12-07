//! Evaluated discard batches retain their choices without repeating draws.

use std::collections::BTreeMap;

use super::{FOREST, MOUNTAIN, projected_view, truth};
use crate::game::analysis::simulation_actions::Context;
use crate::state::ZoneKind;
use crate::{
    AbilityActivation, CommandOrigin, HypotheticalPosition, MagicCommand, MagicCommandMeta,
    MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticObjectChoiceOrigin,
    SimulationTransition, ViewerProjection,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

fn pending_discard(hidden_mountains: bool) -> MagicEngine {
    let pack = crate::game::test_support::supported_playtest_pack();
    let bazaar = pack.id_for_name("Bazaar of Baghdad").expect("Bazaar");
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let card = |definition, owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![card(bazaar, PlayerId(1), ZoneKind::Battlefield)];
    cards.push(card(forest, PlayerId(1), ZoneKind::Hand));
    cards.push(card(mountain, PlayerId(1), ZoneKind::Hand));
    cards.extend((0..8).map(|_| card(forest, PlayerId(1), ZoneKind::Library)));
    let hidden = if hidden_mountains { mountain } else { forest };
    cards.extend((0..8).map(|_| card(hidden, PlayerId(2), ZoneKind::Library)));
    let mut engine = MagicEngine::new_puzzle(
        MatchId([211; 16]),
        [212; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("discard puzzle");
    let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    for (player, id, command) in [
        (
            PlayerId(1),
            1,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        ),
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
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    engine
        .pending_object_choice_decision()
        .expect("discard prompt");
    engine
}

#[test]
fn evaluated_discard_rebuilds_every_selection_without_repeating_draws() {
    let mut engine = pending_discard(false);
    for chosen in 0..3 {
        let viewer = PlayerId(1);
        let mut projection = ViewerProjection::for_player_view(viewer, 7);
        let view = super::try_projected_view_with_projection(&engine, viewer, &mut projection)
            .expect("discard view");
        let graph = view.recipient().graph().clone();
        let choice = graph
            .pending_object_choice
            .as_ref()
            .expect("discard continuation");
        assert_eq!(choice.origin, SemanticObjectChoiceOrigin::EvaluatedDiscard);
        assert_eq!(choice.chosen.len(), chosen);
        assert_eq!(choice.candidates.len(), 4 - chosen);
        let opponent = projected_view(&engine, PlayerId(2));
        assert!(opponent.recipient().graph().pending_object_choice.is_none());
        assert!(opponent.view().object_choice.is_none());
        let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([213; 16]),
            [214; 32],
            engine.card_pack().clone(),
            &graph,
            &truth(&engine, &graph),
        )
        .expect("independent discard root");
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
                6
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
        let rebuilt = HypotheticalPosition::new(root, 2, bindings);
        let answers = native.pending_answers(16).expect("native answers");
        assert_eq!(rebuilt.pending_answers(16).expect("root answers"), answers);
        let answer = answers.choices.last().expect("discard answer");
        let SimulationTransition::Complete {
            position: native, ..
        } = native
            .fork_after_answer(answer, 100_000)
            .expect("native answer")
        else {
            panic!("native answer did not complete")
        };
        let SimulationTransition::Complete {
            position: rebuilt, ..
        } = rebuilt
            .fork_after_answer(answer, 100_000)
            .expect("root answer")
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
                .expect("native result"),
        );
        engine = *native.engine;
    }
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .len(),
        1
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .len(),
        3
    );
    assert!(engine.pending_object_choice_decision().is_none());
}

#[test]
fn evaluated_discard_is_private_and_rejects_forged_candidates() {
    let engine = pending_discard(false);
    let twin = pending_discard(true);
    let graph = projected_view(&engine, PlayerId(1))
        .recipient()
        .graph()
        .clone();
    assert_eq!(
        graph,
        *projected_view(&twin, PlayerId(1)).recipient().graph()
    );
    for mutation in 0..4 {
        let mut forged = graph.clone();
        let choice = forged.pending_object_choice.as_mut().expect("choice");
        match mutation {
            0 => choice.candidates.reverse(),
            1 => {
                choice.candidates.pop();
            }
            2 => choice.chosen = vec![choice.candidates[0]; 2],
            3 => choice.decision_player = PlayerId(2),
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph_with_bindings(
                MatchId([215; 16]),
                [216; 32],
                engine.card_pack().clone(),
                &forged,
                &truth(&engine, &graph),
            )
            .is_err(),
            "forgery {mutation} admitted"
        );
    }
}
