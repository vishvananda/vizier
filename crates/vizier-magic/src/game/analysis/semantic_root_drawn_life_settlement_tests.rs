//! Ordered life-or-library settlements use current hand facts and native futures.
use super::{
    choice_futures::every_answer, projected_view, truth, try_projected_view_with_projection,
};
use crate::game::semantic_setup::SemanticSetup;
use crate::game::test_support::Driver;
use crate::state::{
    DamageState, MagicEventKind, ObjectRole, PermanentState, PhaseKind, RegionPlacement, StepKind,
    Timestamp, TurnId, ZoneChangeRequest, ZoneKind,
};
use crate::{CardPack, MagicEngine, MagicOutcome, SemanticPendingSubject};
use std::sync::OnceLock;
use vizier_core::{MatchId, PlayerId};

const VIEWER: PlayerId = PlayerId(1);

fn pending(twin: bool, life: i64) -> MagicEngine {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            CardPack::from_json_lines(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/player-view-drawn-life.jsonl"
            )))
            .unwrap()
        })
        .clone();
    let forest = pack.id_for_name("Forest").unwrap();
    let library = pack.id_for_name("Sylvan Library").unwrap();
    let hidden = pack
        .id_for_name(if twin { "Island" } else { "Forest" })
        .unwrap();
    let mut cards = vec![forest; 8];
    cards.push(library);
    let topology =
        crate::state::TopologyDescriptor::standard_two_player([VIEWER, PlayerId(2)], life.into());
    let engine = MagicEngine::new_with_topology(
        MatchId([249; 16]),
        [249; 32],
        pack,
        &topology,
        [(VIEWER, cards), (PlayerId(2), vec![hidden; 8])].into(),
        0,
    )
    .unwrap();
    let mut setup = SemanticSetup::new(engine).unwrap();
    let engine = setup.engine();
    let source = engine
        .objects_in(engine.location(ZoneKind::Library, Some(VIEWER)))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(library))
        .unwrap();
    let timestamp = engine.state.next_timestamp;
    let role = ObjectRole::Permanent(PermanentState {
        base_controller: VIEWER,
        controlled_since: Timestamp(0),
        tapped: false,
        tap_state_epoch: timestamp,
        phased_out: false,
        damage: DamageState {
            marked: 0.into(),
            deathtouch_sources: Vec::new(),
            last_marked_at: None,
        },
        battlefield_timestamp: timestamp,
        last_declared_attacker_turn: None,
    });
    let mut moves = vec![ZoneChangeRequest::move_to(
        source,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Battlefield, None),
        RegionPlacement::Top,
        role,
    )];
    for player in [VIEWER, PlayerId(2)] {
        let card = engine
            .objects_in(engine.location(ZoneKind::Library, Some(player)))
            .iter()
            .copied()
            .find(|object| *object != source)
            .unwrap();
        moves.push(ZoneChangeRequest::move_to(
            card,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Hand, Some(player)),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        ));
    }
    let batch = engine.zone_batch(&moves).unwrap();
    let before = engine.active_flow().turn.clone();
    let mut after = before.clone();
    after.turn = TurnId(2);
    after.ordinal = 2;
    after.step_ordinal += 1;
    after.phase = PhaseKind::Beginning;
    after.step = Some(StepKind::Upkeep);
    setup
        .stage(vec![
            MagicEventKind::ZoneChanged(batch),
            MagicEventKind::TurnChanged {
                game: engine.state.active_game_id(),
                flow: engine.active_flow_id(),
                before,
                after,
            },
        ])
        .unwrap();
    let mut engine = setup.finish().unwrap();
    let mut driver = Driver::new();
    for _ in 0..8 {
        let outcome = driver.pass_holder(&mut engine);
        if let MagicOutcome::SuspendedObjectChoice(choice) = outcome {
            driver.checkpoint(&engine);
            let command = choice.choose(choice.candidates[0]).unwrap();
            let outcome = driver.submit(&mut engine, VIEWER, command, String::new());
            assert!(
                matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)),
                "{outcome:?}"
            );
            driver.checkpoint(&engine);
            return engine;
        }
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    panic!("drawn-card choice not reached");
}

#[test]
fn drawn_life_queue_preserves_every_ordered_choice_payment_and_checkpoint() {
    let engine = pending(false, 20);
    for payment in every_answer(&engine, VIEWER, 6) {
        assert_eq!(
            payment.pending_payment_quote().map(|(_, _, life)| life),
            Some(4)
        );
        let graph = projected_view(&payment, VIEWER).recipient().graph().clone();
        assert_eq!(
            graph
                .pending_payment
                .as_ref()
                .unwrap()
                .drawn_card_life_queue
                .len(),
            2
        );
        for next in every_answer(&payment, VIEWER, 2) {
            assert_eq!(
                projected_view(&next, VIEWER)
                    .recipient()
                    .graph()
                    .pending_payment
                    .as_ref()
                    .unwrap()
                    .drawn_card_life_queue
                    .len(),
                1
            );
            for finished in every_answer(&next, VIEWER, 2) {
                assert!(finished.in_flight.is_none());
                assert!(finished.active_flow().stack.resolving.is_none());
                assert!(finished.stack_objects().is_empty());
                assert!([12, 16, 20].contains(&finished.player(VIEWER).unwrap().life.get()));
            }
        }
    }
}

#[test]
fn drawn_life_queue_rejects_foreign_undrawn_duplicate_and_missing_cards() {
    let engine = every_answer(&pending(false, 20), VIEWER, 6).remove(0);
    let mut projection = crate::ViewerProjection::for_player_view(VIEWER, 7);
    let graph = try_projected_view_with_projection(&engine, VIEWER, &mut projection)
        .unwrap()
        .recipient()
        .graph()
        .clone();
    let hypothesis = truth(&engine, &graph);
    let queue = &graph
        .pending_payment
        .as_ref()
        .unwrap()
        .drawn_card_life_queue;
    let drawn = crate::game::turn_history::drawn_this_turn(engine.rules_query(), VIEWER)
        .map(|(_, card)| card)
        .collect::<std::collections::BTreeSet<_>>();
    let old = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(VIEWER)))
        .iter()
        .find(|object| !drawn.contains(object))
        .unwrap();
    let old = crate::AnalysisHandle(projection.issued_handle(*old).unwrap());
    for mutation in 0..7 {
        let mut forged = graph.clone();
        let payment = forged.pending_payment.as_mut().unwrap();
        match mutation {
            0 => payment.drawn_card_life_queue = vec![queue[0], queue[0]],
            1 => payment.drawn_card_life_queue[0] = crate::AnalysisHandle(u64::MAX),
            2 => payment.drawn_card_life_queue.clear(),
            3 => payment.drawn_card_life_queue[0] = graph.battlefield[0].handle,
            4 => {
                payment.drawn_card_life_queue = graph
                    .recipient_hand
                    .iter()
                    .map(|card| card.handle)
                    .collect();
            }
            5 => {
                payment.subject =
                    SemanticPendingSubject::ResolutionSpell(graph.battlefield[0].handle);
            }
            6 => payment.drawn_card_life_queue[0] = old,
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([250; 16]),
                [250; 32],
                engine.pack.clone(),
                &forged,
                &hypothesis,
            )
            .is_err(),
            "mutation {mutation}"
        );
    }
    for mutation in 0..5 {
        let mut forged = engine.clone();
        let cursor = forged.in_flight.as_mut().unwrap();
        let selection = &mut cursor.object_group_selections[0];
        match mutation {
            0 => selection.objects[1] = selection.objects[0],
            1 => selection.objects.clear(),
            2 => selection.choice.source = None,
            3 => selection.choice.ordered = false,
            4 => cursor.decision_player = PlayerId(2),
            _ => unreachable!(),
        }
        cursor.refresh_hash();
        assert!(
            forged.validate_in_flight().is_err(),
            "native mutation {mutation}"
        );
        assert!(
            MagicEngine::from_serialization_record(
                forged.pack.clone(),
                forged.serialization_record(),
            )
            .is_err(),
            "checkpoint mutation {mutation}"
        );
    }
}

#[test]
fn drawn_life_queue_keeps_hidden_twins_private_and_offers_only_affordable_payments() {
    let first = pending(false, 20);
    let second = pending(true, 20);
    assert_eq!(
        projected_view(&first, VIEWER),
        projected_view(&second, VIEWER)
    );
    let first = every_answer(&first, VIEWER, 6).remove(0);
    let second = every_answer(&second, VIEWER, 6).remove(0);
    assert_eq!(
        projected_view(&first, VIEWER),
        projected_view(&second, VIEWER)
    );
    let other = projected_view(&first, PlayerId(2));
    assert!(other.recipient().graph().pending_payment.is_none());
    assert!(other.view().payment.is_none());
    let poor = every_answer(&pending(false, 3), VIEWER, 6).remove(0);
    for next in every_answer(&poor, VIEWER, 1) {
        for finished in every_answer(&next, VIEWER, 1) {
            assert_eq!(finished.player(VIEWER).unwrap().life.get(), 3);
            assert!(finished.in_flight.is_none());
        }
    }
}
