use super::*;
use crate::wire::recipient_test_games::{OTHER, decklists, game, pack, step};

/// A request whose prefix holds the actions a random game offered.
fn request(pack: &CardPack) -> RecipientSearchRequest {
    let mut engine = game(pack, 3);
    let mut state = 11;
    let mut prefix = Vec::new();
    for index in 0..30 {
        let actions = engine.semantic_legal_actions(64).expect("actions");
        prefix.extend(actions.actions.into_iter().take(2));
        assert!(step(&mut engine, &mut state, 4_000 + index), "game ended");
    }
    RecipientSearchRequest {
        root_epoch: 4,
        decklists: decklists(pack),
        prefix,
        seed: [9; 32],
        worlds: 3,
        limits: SearchLimits::default(),
        objective: Some(TurnObjective {
            player: PlayerId(1),
            last_turn: 2,
        }),
    }
}

fn rejection(pack: &CardPack, message: &wire::SearchRequest) -> WireErrorKind {
    decode_recipient_search_request(&message.encode_to_vec(), pack)
        .expect_err("rejected")
        .kind
}

#[test]
fn search_requests_round_trip_to_identical_bytes() {
    let pack = pack();
    let request = request(&pack);
    assert!(request.prefix.len() >= 30);
    assert!(
        request
            .prefix
            .iter()
            .any(|action| !matches!(action.kind, vizier_magic::SimulationActionKind::Pass))
    );
    let bytes = encode_recipient_search_request(&request);
    let decoded = decode_recipient_search_request(&bytes, &pack).expect("decode");
    assert_eq!(decoded.prefix, request.prefix);
    assert_eq!(decoded.decklists, request.decklists);
    assert_eq!(decoded.objective, request.objective);
    assert_eq!(encode_recipient_search_request(&decoded), bytes);
}

#[test]
fn search_requests_reject_malformed_fields_and_foreign_content() {
    let pack = pack();
    let message = wire::SearchRequest::decode(&*encode_recipient_search_request(&request(&pack)))
        .expect("message");
    let mut version = message.clone();
    version.schema_version += 1;
    assert_eq!(
        rejection(&pack, &version),
        WireErrorKind::UnsupportedVersion
    );
    let mut epoch = message.clone();
    epoch.root_epoch = 0;
    assert_eq!(rejection(&pack, &epoch), WireErrorKind::InvalidId);
    let mut unordered = message.clone();
    unordered.decklists.reverse();
    assert_eq!(rejection(&pack, &unordered), WireErrorKind::InvalidId);
    let foreign = CardPack::from_json_lines(OTHER).expect("pack");
    assert_eq!(
        rejection(&foreign, &message),
        WireErrorKind::InvalidContentReference
    );
    let mut long = message.clone();
    long.prefix = vec![long.prefix[0].clone(); MAXIMUM_RECIPIENT_SEARCH_PREFIX + 1];
    assert_eq!(rejection(&pack, &long), WireErrorKind::CollectionTooLarge);
    let mut seed = message.clone();
    seed.seed.pop();
    assert_eq!(rejection(&pack, &seed), WireErrorKind::InvalidHash);
    let mut objective = message.clone();
    objective.objective.as_mut().expect("objective").player = 0;
    assert_eq!(rejection(&pack, &objective), WireErrorKind::InvalidId);
    let mut limits = message;
    limits.limits = None;
    assert_eq!(rejection(&pack, &limits), WireErrorKind::MissingField);
    assert_eq!(
        decode_recipient_search_request(
            &vec![0; MAXIMUM_RECIPIENT_SEARCH_REQUEST_BYTES + 1],
            &pack
        )
        .expect_err("oversized")
        .kind,
        WireErrorKind::MessageTooLarge
    );
    assert_eq!(
        decode_recipient_search_request(&[0xff], &pack)
            .expect_err("malformed")
            .kind,
        WireErrorKind::MalformedProtobuf
    );
}
