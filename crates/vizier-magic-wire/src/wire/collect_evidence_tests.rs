use vizier_core::{MatchId, PlayerId};
use vizier_magic::state::{GameInstanceId, MagicEventKind};
use vizier_protocol::vizier::mtg::v2 as wire;

pub(crate) fn collection_event_round_trips_and_requires_game_and_player() {
    let event = MagicEventKind::EvidenceCollected {
        game: GameInstanceId::from_index(3),
        player: PlayerId(2),
        reflexive: None,
    };
    let wire = super::event::encode_event_kind(&event);
    assert_eq!(
        super::event::decode_event_kind(wire.clone(), MatchId([59; 16])).unwrap(),
        event
    );
    let Some(wire::magic_event_kind::Kind::EvidenceCollected(mut payload)) = wire.kind else {
        panic!("distinct collection event wire tag");
    };
    let complete = payload;
    payload.game = None;
    assert!(
        super::event::decode_event_kind(
            wire::MagicEventKind {
                kind: Some(wire::magic_event_kind::Kind::EvidenceCollected(payload)),
            },
            MatchId([59; 16])
        )
        .is_err()
    );
    let mut payload = complete;
    payload.player = None;
    assert!(
        super::event::decode_event_kind(
            wire::MagicEventKind {
                kind: Some(wire::magic_event_kind::Kind::EvidenceCollected(payload)),
            },
            MatchId([59; 16])
        )
        .is_err()
    );
}
