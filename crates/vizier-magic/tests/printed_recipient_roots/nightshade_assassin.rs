//! Printed optional hand reveal through independent recipient roots.
use crate::common::{finish_payment, pass, region, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, root_with_graph, tap_mana};
use vizier_core::{Hash256, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{DecisionValue, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticLocation,
    SemanticRegionHandle, Target, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ASSASSIN: &str = "370c5e5f-709b-415b-9b65-3f224d6ef1c7";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn target(game: &MagicEngine) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, BEAR)
}

fn visible_other_hand(game: &MagicEngine) -> Vec<vizier_core::CardDefId> {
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
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
    let decoded = vizier_magic_wire::decode_player_view(&bytes, game.card_pack()).unwrap();
    decoded
        .recipient()
        .graph()
        .visible_other_hands
        .iter()
        .filter(|card| card.owner == A)
        .map(|card| card.definition)
        .collect()
}

fn before_trigger(extra_black: usize) -> MagicEngine {
    let pack = wire_pack(include_str!("nightshade_assassin_sources.jsonl"));
    let mut rows = vec![
        (ASSASSIN, A, ZoneKind::Hand, 0),
        (BEAR, B, ZoneKind::Battlefield, 3),
        (FOREST, A, ZoneKind::Hand, 0),
        (ASSASSIN, B, ZoneKind::Hand, 0),
        (SWAMP, A, ZoneKind::Library, 0),
        (SWAMP, B, ZoneKind::Library, 0),
    ];
    rows.extend(std::iter::repeat_n(
        (ASSASSIN, A, ZoneKind::Hand, 0),
        extra_black,
    ));
    rows.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Battlefield, 0), 4));
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone, counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: counters,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([118; 16]),
        [118; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..8 {
        if game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .phase
            == PhaseKind::PrecombatMain
        {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, SWAMP, 4);
    let source = object_in(&game, Some(A), ZoneKind::Hand, ASSASSIN);
    let result = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: source },
    );
    finish_payment(&mut game, &mut id, result);
    for _ in 0..8 {
        if game.pending_target_decision().is_some() {
            break;
        }
        let result = pass(&mut game, &mut id);
        assert!(
            matches!(
                result,
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ),
            "advance: {result:?}"
        );
    }
    let choice = game.pending_target_decision().expect("entry target");
    let chosen = target(&game);
    id = game.pending_command_id().unwrap().0;
    let result = submit(
        &mut game,
        &mut id,
        A,
        choice.choose_single(Target::Object(chosen)).unwrap(),
    );
    finish_payment(&mut game, &mut id, result);
    game
}

fn offer(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..8 {
        if game.pending_value_decision().is_some() {
            return;
        }
        let result = pass(game, id);
        assert!(
            matches!(
                result,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
            ),
            "offer: {result:?}"
        );
    }
    panic!("missing optional payment offer");
}

fn answer_offer(game: &mut MagicEngine, id: &mut u64, accept: bool) -> vizier_core::StateRevision {
    let choice = game.pending_value_decision().unwrap();
    let revision = choice.expected_revision;
    *id = game.pending_command_id().unwrap().0;
    let result = submit(
        game,
        id,
        A,
        MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: DecisionValue::Bool(accept),
        },
    );
    assert!(
        matches!(
            result,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
        ),
        "answer: {result:?}"
    );
    revision
}

fn power(game: &MagicEngine) -> i64 {
    game.current_characteristics(target(game))
        .unwrap()
        .power
        .unwrap()
        .get()
}

#[test]
fn printed_assassin_trigger_priority_and_payment_authority() {
    let native = before_trigger(2);
    for viewer in [A, B] {
        let mut game = root(&native, viewer).expect("root after target announcement");
        let mut id = 17000 + u64::from(viewer.0) * 100;
        let revision = game.state().revision();
        let premature = submit(&mut game, &mut id, B, MagicCommand::PassPriority);
        assert!(
            matches!(premature, MagicOutcome::Rejected(_)),
            "{premature:?}"
        );
        assert_eq!(game.state().revision(), revision);
        let first = submit(&mut game, &mut id, A, MagicCommand::PassPriority);
        assert!(matches!(first, MagicOutcome::Committed(_)), "{first:?}");
        let second = submit(&mut game, &mut id, B, MagicCommand::PassPriority);
        assert!(
            matches!(
                second,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
            ),
            "{second:?}"
        );
        let offer = game
            .pending_value_decision()
            .expect("optional reveal offer");
        assert_eq!((offer.player, offer.authority), (A, A));
        id = game.pending_command_id().unwrap().0;
        let revision = game.state().revision();
        let unauthorized = submit(
            &mut game,
            &mut id,
            B,
            MagicCommand::ChooseValue {
                decision_id: offer.id,
                decision_revision: offer.expected_revision,
                value: DecisionValue::Bool(true),
            },
        );
        assert!(
            matches!(unauthorized, MagicOutcome::Rejected(_)),
            "{unauthorized:?}"
        );
        assert_eq!(game.state().revision(), revision);
        answer_offer(&mut game, &mut id, true);
        let group = game
            .pending_object_group_decision()
            .expect("reveal selection");
        let first = group.candidates[0];
        id = game.pending_command_id().unwrap().0;
        let revision = game.state().revision();
        let duplicate = submit(
            &mut game,
            &mut id,
            A,
            MagicCommand::ChooseObjectGroup {
                decision_id: group.id,
                decision_revision: group.expected_revision,
                objects: vec![first, first],
            },
        );
        assert!(
            matches!(duplicate, MagicOutcome::Rejected(_)),
            "{duplicate:?}"
        );
        assert_eq!(game.state().revision(), revision);
        let result = submit(&mut game, &mut id, A, group.choose(vec![first]).unwrap());
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
        assert_eq!(power(&game), 4);
    }
}

#[test]
fn printed_assassin_offer_selection_and_reveal_from_serialized_roots() {
    let native = before_trigger(2);
    assert!(visible_other_hand(&native).is_empty());
    for (index, viewer) in [Some(A), Some(B), None].into_iter().enumerate() {
        let mut branch = match viewer {
            Some(viewer) => root(&native, viewer).expect("root before offer"),
            None => native.clone(),
        };
        let mut id = 6000 + u64::try_from(index).unwrap() * 100;
        offer(&mut branch, &mut id);
        view_roundtrip_and_root(&branch, A, "assassin", "offer-owner");
        view_roundtrip_and_root(&branch, B, "assassin", "offer-observer");
        answer_offer(&mut branch, &mut id, true);
        let decision = branch
            .pending_object_group_decision()
            .expect("private hand selection");
        assert_eq!((decision.minimum, decision.maximum), (0, 2));
        assert!(visible_other_hand(&branch).is_empty());
        view_roundtrip_and_root(&branch, A, "assassin", "selection-owner");
        view_roundtrip_and_root(&branch, B, "assassin", "selection-observer");
        assert!(root(&branch, B).is_err());
        let forest = branch.card_pack().id_for_oracle(FOREST).unwrap();
        assert!(
            root_with_graph(&branch, A, |graph| {
                let illegal = graph
                    .recipient_hand
                    .iter()
                    .find(|card| card.definition == forest)
                    .unwrap()
                    .handle;
                let pending = graph.pending_object_group.as_mut().unwrap();
                pending.candidates.push(illegal);
                pending.maximum += 1;
            })
            .is_err(),
            "forged nonblack candidate"
        );
        let mut chosen = if viewer.is_some() {
            root(&branch, A).expect("independent chooser root at selection")
        } else {
            branch.clone()
        };
        let group = chosen.pending_object_group_decision().unwrap();
        let first = group.candidates[0];
        let nonblack = object_in(&chosen, Some(A), ZoneKind::Hand, FOREST);
        let foreign = object_in(&chosen, Some(B), ZoneKind::Hand, ASSASSIN);
        for bad in [vec![first, first], vec![nonblack], vec![foreign]] {
            let mut chosen_id = chosen.pending_command_id().unwrap().0;
            let revision = chosen.state().revision();
            let result = submit(
                &mut chosen,
                &mut chosen_id,
                A,
                MagicCommand::ChooseObjectGroup {
                    decision_id: group.id,
                    decision_revision: group.expected_revision,
                    objects: bad,
                },
            );
            assert!(
                matches!(result, MagicOutcome::Rejected(_)),
                "invalid selection: {result:?}"
            );
            assert_eq!(chosen.state().revision(), revision);
        }
        assert!(group.expected_revision.0 > 0);
        let mut chosen_id = chosen.pending_command_id().unwrap().0;
        let result = submit(
            &mut chosen,
            &mut chosen_id,
            A,
            MagicCommand::ChooseObjectGroup {
                decision_id: group.id,
                decision_revision: vizier_core::StateRevision(group.expected_revision.0 - 1),
                objects: vec![first],
            },
        );
        assert!(
            matches!(result, MagicOutcome::Rejected(_)),
            "stale selection: {result:?}"
        );
        let mut chosen_id = chosen.pending_command_id().unwrap().0;
        let outcome = submit(
            &mut chosen,
            &mut chosen_id,
            A,
            group.choose(vec![first]).unwrap(),
        );
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "reveal and modifier: {outcome:?}"
        );
        assert_eq!(power(&chosen), 4);
        let visible = visible_other_hand(&chosen);
        assert_eq!(
            visible,
            vec![chosen.card_pack().id_for_oracle(ASSASSIN).unwrap()]
        );
        assert_eq!(region(&chosen, A, ZoneKind::Hand).len(), 3);
        assert!(root_with_graph(&chosen, B, |_| {}).is_ok());
    }
    assert_eq!(power(&native), 5);
}

#[test]
fn printed_assassin_accepting_zero_and_declining_remain_legal() {
    let native = before_trigger(1);
    for accept in [false, true] {
        let mut game = root(&native, A).unwrap();
        let mut id = 11000;
        offer(&mut game, &mut id);
        answer_offer(&mut game, &mut id, accept);
        if accept {
            let group = game
                .pending_object_group_decision()
                .expect("zero is a selectable subset");
            id = game.pending_command_id().unwrap().0;
            let outcome = submit(&mut game, &mut id, A, group.choose(Vec::new()).unwrap());
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "zero: {outcome:?}"
            );
        }
        assert_eq!(power(&game), 5);
        assert!(visible_other_hand(&game).is_empty());
    }
}

#[test]
fn printed_assassin_hidden_tail_does_not_change_selected_count_or_disclose_other_cards() {
    for count in [1, 2] {
        let original = before_trigger(count);
        let mut game = root(&original, A).unwrap();
        let mut id = 13000;
        offer(&mut game, &mut id);
        answer_offer(&mut game, &mut id, true);
        let group = game.pending_object_group_decision().unwrap();
        assert_eq!(usize::try_from(group.maximum).unwrap(), count);
        id = game.pending_command_id().unwrap().0;
        let outcome = submit(
            &mut game,
            &mut id,
            A,
            group.choose(vec![group.candidates[0]]).unwrap(),
        );
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "reveal: {outcome:?}"
        );
        assert_eq!(power(&game), 4);
        assert_eq!(
            visible_other_hand(&game),
            vec![game.card_pack().id_for_oracle(ASSASSIN).unwrap()]
        );
    }
}

#[test]
fn printed_assassin_no_matching_hand_cards_finishes_without_an_extra_question() {
    let original = before_trigger(0);
    for viewer in [A, B] {
        let mut game = root(&original, viewer).unwrap();
        let mut id = 15000 + u64::from(viewer.0) * 100;
        offer(&mut game, &mut id);
        answer_offer(&mut game, &mut id, true);
        assert!(game.pending_object_group_decision().is_none());
        assert_eq!(power(&game), 5);
        assert!(visible_other_hand(&game).is_empty());
    }
}
