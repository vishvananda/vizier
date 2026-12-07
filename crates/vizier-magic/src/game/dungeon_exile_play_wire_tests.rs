//! The public codec and independent roots retain both pauses in a room cast.
use super::{BEHOLD_SPELL, DEVICE, DRAGON, SPELL_LAND, compile_pack};
use crate::game::hand_discard_player_view_tests::{pass, submit};
use crate::game::test_support::FOREST;
use vizier_core::{Hash256, MatchId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{CardLikeRepresentation, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, CardPack, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice,
    PendingObjectChoiceDecision, PlayerView, PuzzleCard, PuzzleSetup, SemanticLocation,
    SemanticRegionHandle, VentureOption, ViewerProjection,
};

const PLAYER: PlayerId = PlayerId(1);

fn room_offer(cards: &[(&str, ZoneKind)]) -> (MagicEngine, u64, PendingObjectChoiceDecision) {
    let compiled = compile_pack();
    let pack = CardPack::from_compiled_catalog(
        compiled.catalog,
        compiled.ruleset,
        compiled.canonical_hash,
    )
    .unwrap();
    let dungeon = *pack.catalog().dungeons.keys().next().unwrap();
    let cards = cards
        .iter()
        .copied()
        .map(|(oracle, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PLAYER,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect::<Vec<_>>();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([84; 16]),
        [85; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: cards.clone(),
        },
    )
    .unwrap();
    let context = engine.state().active_flow_context().unwrap();
    let device = context
        .objects()
        .find(|(_, object)| {
            object.representation.card_like().unwrap().card_definition()
                == Some(cards[0].definition)
        })
        .unwrap()
        .0;
    let mut id = 20;
    let activation = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: device,
            ability_ordinal: 0,
        },
    };
    assert!(matches!(
        submit(&mut engine, &mut id, PLAYER, activation),
        MagicOutcome::Committed(_)
    ));
    pass(&mut engine, &mut id);
    let MagicOutcome::SuspendedVenture(choice) = pass(&mut engine, &mut id) else {
        panic!("expected the dungeon choice");
    };
    let enter = choice.choose(VentureOption::Dungeon(dungeon)).unwrap();
    assert!(matches!(
        submit(&mut engine, &mut id, PLAYER, enter),
        MagicOutcome::Committed(_)
    ));
    pass(&mut engine, &mut id);
    let MagicOutcome::SuspendedObjectChoice(offer) = pass(&mut engine, &mut id) else {
        panic!("expected the exile offer");
    };
    (engine, id, offer)
}

#[test]
fn exile_play_room_roundtrips_the_face_offer_and_paused_stack() {
    let (mut engine, mut id, offer) = room_offer(&[
        (DEVICE, ZoneKind::Battlefield),
        (FOREST, ZoneKind::Battlefield),
        (FOREST, ZoneKind::Library),
        (SPELL_LAND, ZoneKind::Library),
    ]);
    let subject = engine.card_pack().id_for_oracle(SPELL_LAND).unwrap();
    let context = engine.state().active_flow_context().unwrap();
    let card = context
        .objects()
        .find(|(id, object)| {
            offer.candidates.contains(id)
                && object
                    .representation
                    .card_like()
                    .and_then(CardLikeRepresentation::card_definition)
                    == Some(subject)
        })
        .unwrap()
        .0;
    let selected = offer.choose(card).unwrap();
    let MagicOutcome::SuspendedModes(face) = submit(&mut engine, &mut id, PLAYER, selected) else {
        panic!("expected the modal faces");
    };
    wire_roots(&engine, true);
    let front = face.choose_modes(vec![face.modes[0]]).unwrap();
    let MagicOutcome::SuspendedPayment(payment) = submit(&mut engine, &mut id, PLAYER, front)
    else {
        panic!("expected the front's cost");
    };
    let payment = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice: ManaPaymentChoice::auto_pay(),
    };
    let outcome = submit(&mut engine, &mut id, PLAYER, payment);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)),
        "{outcome:?}"
    );
    wire_roots(&engine, false);
}

#[test]
fn exile_play_room_keeps_hidden_payment_eligibility_private() {
    for (hand_card, count) in [(DRAGON, 2), (FOREST, 0)] {
        let (mut engine, mut id, offer) = room_offer(&[
            (DEVICE, ZoneKind::Battlefield),
            (BEHOLD_SPELL, ZoneKind::Library),
            (BEHOLD_SPELL, ZoneKind::Library),
            (hand_card, ZoneKind::Hand),
        ]);
        assert_eq!(offer.candidates.len(), count);
        let owner = roundtrip(&engine, &mut ViewerProjection::for_player_view(PLAYER, 1));
        let own_choice = owner.view().object_choice.as_ref().unwrap();
        assert_eq!(own_choice.candidates.len(), count);
        assert!(own_choice.cancelable);
        let opponent = PlayerId(2);
        let waiting = roundtrip(&engine, &mut ViewerProjection::for_player_view(opponent, 1));
        let graph = waiting.recipient().graph();
        assert_eq!(graph.draw_cast_source.as_ref().unwrap().drawn.len(), 2);
        assert!(graph.is_private_wait_for(opponent));
        assert!(graph.visible_other_hands.is_empty());
        assert!(waiting.view().object_choice.is_none());
        if count != 0 {
            rejects_exposed_eligibility(&engine, &owner, &waiting);
        }
        assert!(matches!(
            submit(&mut engine, &mut id, PLAYER, offer.cancel()),
            MagicOutcome::Committed(_)
        ));
    }
}

fn rejects_exposed_eligibility(engine: &MagicEngine, owner: &PlayerView, waiting: &PlayerView) {
    let mut graph = waiting.recipient().graph().clone();
    let mut choice = owner
        .recipient()
        .graph()
        .pending_object_choice
        .clone()
        .unwrap();
    let source = graph.draw_cast_source.as_ref().unwrap();
    choice.subject = vizier_magic_wire::SemanticPendingSubject::ResolutionAbility(source.source);
    choice.candidates = source.drawn.clone();
    graph.pending_object_choice = Some(choice);
    let recipient = vizier_magic_wire::RecipientCheckpoint::new(
        waiting.recipient().knowledge().clone(),
        graph,
        waiting.recipient().rights().clone(),
    )
    .unwrap();
    assert!(matches!(
        PlayerView::from_parts(
            engine.card_pack(),
            waiting.match_id(),
            waiting.projection_epoch(),
            waiting.view().clone(),
            recipient,
            (
                waiting.text_recipes().clone(),
                waiting.trigger_text_recipes().clone()
            ),
            None,
        ),
        Err(vizier_magic_wire::PlayerViewError::InconsistentFact(
            "decision.exile_offer.private"
        ))
    ));
}

fn roundtrip(engine: &MagicEngine, projection: &mut ViewerProjection) -> PlayerView {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: projection.viewer(),
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let view = engine
        .player_view(projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
    let decoded = vizier_magic_wire::decode_player_view(&bytes, engine.card_pack()).unwrap();
    assert_eq!(decoded, view);
    decoded
}

fn wire_roots(engine: &MagicEngine, face_choice: bool) {
    for viewer in [PLAYER, PlayerId(2)] {
        let mut projection = ViewerProjection::for_player_view(viewer, 1);
        let decoded = roundtrip(engine, &mut projection);
        assert_eq!(
            decoded.view().mode.is_some(),
            face_choice && viewer == PLAYER
        );
        let graph = decoded.recipient().graph();
        let mut truth = engine
            .recipient_audit_successors(&projection, &decoded)
            .unwrap();
        truth.rights = engine.recipient_hidden_rights(viewer).unwrap();
        for id in [PLAYER, PlayerId(2)] {
            truth.hands.insert(id, Vec::new());
            truth.libraries.insert(id, Vec::new());
        }
        let root = MagicEngine::from_semantic_graph(
            MatchId([86; 16]),
            [87; 32],
            engine.card_pack().clone(),
            graph,
            &truth,
        );
        if face_choice && viewer != PLAYER {
            assert!(graph.is_private_wait_for(viewer));
            assert!(matches!(
                root,
                Err(vizier_magic_wire::SimulationError::IncompleteKnowledge)
            ));
            continue;
        }
        let root = root.unwrap_or_else(|error| {
            panic!("independent wire root for {viewer:?}, face choice {face_choice}: {error:?}")
        });
        if face_choice {
            assert_eq!(
                root.pending_mode_decision().unwrap().modes,
                graph.pending_modes.as_ref().unwrap().modes
            );
        } else {
            assert_eq!(
                root.pending_object_choice_decision()
                    .unwrap()
                    .candidates
                    .len(),
                1
            );
        }
    }
}
