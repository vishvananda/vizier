use super::history::{
    A, B, BEAR, Hand, MEMNITE, MOUNTAIN, SPELL, THOPTER, before_cast, cast, issued,
};
use crate::common::{pass, region, view_roundtrip_and_root};
use crate::knight::{object_in, root};
use vizier_core::Hash256;
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{DecisionValue, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, SimulationError, ViewerProjection,
};

fn assert_private_hand(game: &MagicEngine) {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: game.match_id().0,
            recipient: B,
            rules: game.card_pack().ruleset().hash(),
            content: game.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = ViewerProjection::for_player_view(B, 7);
    let view = game
        .player_view(&mut projection, cursor, |player, kind| {
            Some(vizier_magic_wire::SemanticLocation {
                region: vizier_magic_wire::SemanticRegionHandle(
                    u64::from(player.0) * 10 + kind as u64 + 1,
                ),
                container: None,
            })
        })
        .unwrap();
    let decoded = vizier_magic_wire::decode_player_view(
        &vizier_magic_wire::encode_player_view(&view).unwrap(),
        game.card_pack(),
    )
    .unwrap();
    assert_eq!(decoded, view);
    assert!(decoded.recipient().graph().visible_other_hands.is_empty());
}

fn await_choice(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..12 {
        if game.pending_value_decision().is_some() {
            return;
        }
        let result = pass(game, id);
        assert!(
            matches!(
                result,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
            ),
            "resolving printed spell: {result:?}"
        );
    }
    panic!("repeat choice");
}

fn choose(game: &mut MagicEngine, answer: bool) {
    let choice = game.pending_value_decision().expect("repeat choice");
    assert_eq!(choice.authority, A);
    assert!(choice.candidates.contains(&DecisionValue::Bool(answer)));
    assert!(
        game.project_with(&mut ViewerProjection::for_player_view(B, 7))
            .value_choice
            .is_none(),
        "observer has no private decision authority"
    );
    let command = MagicCommand::ChooseValue {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        value: DecisionValue::Bool(answer),
    };
    let id = game.pending_command_id().unwrap();
    let result = issued(game, command, id);
    assert!(
        matches!(
            result,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ),
        "repeat answer: {result:?}"
    );
}

fn definition_count(game: &MagicEngine, oracle: &str, zone: ZoneKind) -> usize {
    let definition = game.card_pack().id_for_oracle(oracle).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    let owner = (zone != ZoneKind::Battlefield).then_some(A);
    flow.objects_in(flow.location(zone, owner).unwrap())
        .unwrap()
        .iter()
        .copied()
        .filter(|object| {
            flow.objects()
                .find(|(id, _)| id == object)
                .unwrap()
                .1
                .representation
                .card_like()
                .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                == Some(definition)
        })
        .count()
}

fn resolve_without_choice(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..12 {
        assert!(
            game.pending_value_decision().is_none(),
            "empty discard must not ask for a repeat"
        );
        if definition_count(game, SPELL, ZoneKind::Graveyard) == 1 {
            return;
        }
        let outcome = pass(game, id);
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "empty discard must resolve without a choice: {outcome:?}"
        );
    }
    panic!("empty discard did not resolve");
}

pub(super) fn run_case(hand: Hand, answers: &[bool]) {
    let (native, _) = before_cast(hand);
    assert_private_hand(&native);
    // The live game and each independently decoded recipient root begin at the
    // same ordinary priority boundary. No recipient receives the other's hand.
    for initial_viewer in [None, Some(A), Some(B)] {
        let mut game = match initial_viewer {
            None => native.clone(),
            Some(viewer) => root(&native, viewer).expect("initial serialized recipient root"),
        };
        let mut id = 1000;
        cast(&mut game, &mut id);
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "carnage", "spell on stack");
        }
        let cards_after_cast = match hand {
            Hand::Mixed => 2,
            Hand::One => 1,
            Hand::Empty => 0,
        };
        assert_eq!(region(&game, A, ZoneKind::Hand).len(), cards_after_cast);
        if answers.is_empty() {
            resolve_without_choice(&mut game, &mut id);
        }
        for (index, answer) in answers.iter().copied().enumerate() {
            await_choice(&mut game, &mut id);
            for viewer in [A, B] {
                view_roundtrip_and_root(&game, viewer, "carnage", "repeat choice");
            }
            assert_private_hand(&game);
            assert!(
                matches!(root(&game, B), Err(SimulationError::IncompleteKnowledge)),
                "observer cannot manufacture chooser authority"
            );
            // At every suspension resume from the decoded chooser root, as
            // well as directly on the live branch in the native iteration.
            if initial_viewer.is_some() {
                game = root(&game, A).expect("chooser's serialized continuation");
            }
            let before = definition_count(&game, BEAR, ZoneKind::Graveyard)
                + definition_count(&game, MOUNTAIN, ZoneKind::Graveyard);
            if matches!(hand, Hand::One) {
                assert!(region(&game, A, ZoneKind::Hand).is_empty());
            }
            choose(&mut game, answer);
            if answer {
                if index + 1 < answers.len() {
                    await_choice(&mut game, &mut id);
                } else {
                    assert!(
                        game.pending_value_decision().is_none(),
                        "empty repeat must not ask for another choice"
                    );
                }
                let after = definition_count(&game, BEAR, ZoneKind::Graveyard)
                    + definition_count(&game, MOUNTAIN, ZoneKind::Graveyard);
                let expected = match hand {
                    Hand::Mixed => 2,
                    Hand::One | Hand::Empty => 1,
                };
                assert_eq!(after, expected, "only available cards can be discarded");
                assert!(after >= before);
            }
        }
        assert!(
            game.pending_value_decision().is_none(),
            "resolution leaves no repeat choice"
        );
        object_in(&game, Some(A), ZoneKind::Graveyard, SPELL);
        let (bear_count, land_count, remaining) = match (hand, answers.len()) {
            (Hand::Mixed, 1) => {
                let bears = definition_count(&game, BEAR, ZoneKind::Graveyard);
                let lands = definition_count(&game, MOUNTAIN, ZoneKind::Graveyard);
                assert_eq!(bears + lands, 1, "one random discard");
                (bears, lands, 1)
            }
            (Hand::Mixed, _) => (1, 1, 0),
            (Hand::One, _) => (1, 0, 0),
            (Hand::Empty, _) => (0, 0, 0),
        };
        assert_eq!(
            definition_count(&game, BEAR, ZoneKind::Graveyard),
            bear_count
        );
        assert_eq!(
            definition_count(&game, MOUNTAIN, ZoneKind::Graveyard),
            land_count
        );
        assert_eq!(region(&game, A, ZoneKind::Hand).len(), remaining);
        let thopters = match hand {
            Hand::Mixed => 3,
            Hand::One | Hand::Empty => 4,
        };
        assert_eq!(
            definition_count(&game, THOPTER, ZoneKind::Graveyard),
            if bear_count == 1 { thopters } else { 0 },
            "damage kills the 0/2 creatures"
        );
        assert_eq!(definition_count(&game, MEMNITE, ZoneKind::Graveyard), 0);
        assert_eq!(
            definition_count(&game, THOPTER, ZoneKind::Battlefield),
            if bear_count == 1 { 0 } else { thopters }
        );
        assert_eq!(
            definition_count(&game, MEMNITE, ZoneKind::Battlefield),
            if matches!(hand, Hand::Empty) { 1 } else { 0 }
        );
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "carnage", "resolved");
        }
    }
}
