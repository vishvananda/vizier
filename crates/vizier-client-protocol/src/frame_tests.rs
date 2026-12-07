use std::error::Error;

use crate::vizier::{mtg::v2 as mtg, protocol::v1 as protocol};

use super::{
    FrameErrorKind, MAXIMUM_CLIENT_FRAME_BYTES, MAXIMUM_CUSTOM_DECK_CARDS, decode_client_frame,
    validate_deck_selection, validate_stop_profile, validate_yield,
};

#[test]
fn client_frame_limit_is_checked_before_decode() {
    let oversized = vec![0; MAXIMUM_CLIENT_FRAME_BYTES + 1];
    assert_eq!(
        decode_client_frame(&oversized)
            .expect_err("oversized frame")
            .kind,
        FrameErrorKind::FrameTooLarge
    );
}

#[test]
fn malformed_protobuf_preserves_the_decoder_source() {
    let error = decode_client_frame(&[0xff]).expect_err("malformed frame");
    assert_eq!(error.kind, FrameErrorKind::MalformedProtobuf);
    assert!(error.source().is_some());
}

#[test]
fn optional_delivery_preserves_legacy_and_rejects_zero() {
    use prost::Message;
    for delivery in [None, Some(1), Some(u64::MAX)] {
        super::nonzero_delivery(delivery).unwrap();
        let command = protocol::ClientCommand {
            player_view_delivery: delivery,
            ..protocol::ClientCommand::default()
        };
        let decision = protocol::ClientDecision {
            player_view_delivery: delivery,
            ..protocol::ClientDecision::default()
        };
        assert_eq!(
            protocol::ClientCommand::decode(command.encode_to_vec().as_slice())
                .unwrap()
                .player_view_delivery,
            delivery
        );
        assert_eq!(
            protocol::ClientDecision::decode(decision.encode_to_vec().as_slice())
                .unwrap()
                .player_view_delivery,
            delivery
        );
    }
    assert_eq!(
        super::nonzero_delivery(Some(0)).unwrap_err().kind,
        FrameErrorKind::InvalidSequence
    );
}

#[test]
fn custom_decks_are_nonempty_and_bounded_at_one_thousand_cards() {
    let definition = mtg::CardDefinitionId { value: 0 };
    let selection = |count| {
        protocol::local_seat_claim::Deck::CustomDeck(protocol::CustomDeck {
            cards: vec![definition; count],
        })
    };

    validate_deck_selection(Some(&selection(1))).expect("one-card custom deck");
    validate_deck_selection(Some(&selection(MAXIMUM_CUSTOM_DECK_CARDS)))
        .expect("maximum custom deck");
    assert_eq!(
        validate_deck_selection(Some(&selection(0)))
            .expect_err("empty custom deck")
            .kind,
        FrameErrorKind::EmptyCollection
    );
    assert_eq!(
        validate_deck_selection(Some(&selection(MAXIMUM_CUSTOM_DECK_CARDS + 1)))
            .expect_err("oversized custom deck")
            .kind,
        FrameErrorKind::CollectionTooLarge
    );
}

#[test]
fn stop_profiles_validate_steps_duplicates_and_bounds() {
    let valid = protocol::StopProfile {
        revision: 1,
        phase_stops: vec![protocol::PhaseStop {
            turn: protocol::TurnRelation::Own as i32,
            phase: mtg::MagicPhase::Combat as i32,
            step: Some(mtg::MagicStep::DeclareAttackers as i32),
        }],
        conditions: vec![protocol::StopCondition::StackChange as i32],
        auto_pass_without_useful_action: true,
    };
    validate_stop_profile(&valid).expect("valid stop profile");

    let mut wrong_phase = valid.clone();
    wrong_phase.phase_stops[0].phase = mtg::MagicPhase::PrecombatMain as i32;
    assert_eq!(
        validate_stop_profile(&wrong_phase)
            .expect_err("wrong phase")
            .kind,
        FrameErrorKind::InvalidPhaseStep
    );
    let mut duplicate = valid;
    duplicate.phase_stops.push(duplicate.phase_stops[0]);
    assert_eq!(
        validate_stop_profile(&duplicate)
            .expect_err("duplicate stop")
            .kind,
        FrameErrorKind::DuplicateKey
    );
}

#[test]
fn yield_kind_controls_phase_step_and_cursor_shape() {
    let valid = protocol::YieldPriority {
        yield_id: Some(protocol::YieldId { value: 1 }),
        kind: protocol::YieldKind::UntilStep as i32,
        turn: protocol::TurnRelation::Own as i32,
        phase: None,
        step: Some(mtg::MagicStep::DeclareAttackers as i32),
    };
    validate_yield(&valid).expect("valid yield");

    let mut missing_step = valid;
    missing_step.step = None;
    assert_eq!(
        validate_yield(&missing_step)
            .expect_err("missing step")
            .kind,
        FrameErrorKind::InvalidYield
    );
    let mut broken_relation = valid;
    broken_relation.turn = protocol::TurnRelation::Unspecified as i32;
    assert_eq!(
        validate_yield(&broken_relation)
            .expect_err("broken relation")
            .kind,
        FrameErrorKind::UnknownEnum
    );
}
