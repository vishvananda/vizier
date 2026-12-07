use super::*;
use crate::state::ZoneKind;
use vizier_magic::{PuzzleCard, PuzzleSetup};

const CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/random-discard-placement.jsonl"
));

fn card(
    definition: vizier_content_magic::CardDefId,
    owner: PlayerId,
    zone: ZoneKind,
) -> PuzzleCard {
    PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    }
}

fn pending_random_placement() -> (MagicEngine, CardPack) {
    let pack = CardPack::from_json_lines(CARDS).expect("random discard pack");
    let random = pack.id_for_name("Random Test").expect("random spell");
    let leng = pack.id_for_name("Library of Leng").expect("Leng");
    let bears = pack.id_for_name("Grizzly Bears").expect("Bears");
    let mut cards = vec![
        card(random, PlayerId(1), ZoneKind::Hand),
        card(leng, PlayerId(2), ZoneKind::Battlefield),
    ];
    cards.extend((0..3).map(|_| card(bears, PlayerId(2), ZoneKind::Hand)));
    for player in [PlayerId(1), PlayerId(2)] {
        cards.extend((0..10).map(|_| card(bears, player, ZoneKind::Library)));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([6; 16]),
        [81; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("random puzzle");
    let spell = object(&engine, random, ZoneKind::Hand);
    let outcome = engine.submit(
        player_meta(&engine, PlayerId(1), 1),
        MagicCommand::CastSpell { object: spell },
    );
    let MagicOutcome::Suspended(targets) = outcome else {
        panic!("random spell target: {outcome:?}")
    };
    let target = targets
        .choose_single(Target::Player(PlayerId(2)))
        .expect("second player");
    assert!(matches!(
        engine.submit(player_meta(&engine, PlayerId(1), 1), target),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        engine.submit(
            player_meta(&engine, PlayerId(1), 2),
            MagicCommand::PassPriority
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        engine.submit(
            player_meta(&engine, PlayerId(2), 3),
            MagicCommand::PassPriority
        ),
        MagicOutcome::SuspendedDiscardPlacement(_)
    ));
    (engine, pack)
}

#[test]
fn random_discard_witness_survives_checkpoint_and_resumes_exact_selection() {
    let (mut engine, pack) = pending_random_placement();
    let before = engine.serialization_record();
    let witness = before
        .in_flight
        .as_ref()
        .expect("pending cursor")
        .random_discard_witnesses
        .first()
        .expect("random witness")
        .clone();
    let mut forged = before.clone();
    let cursor = forged.in_flight.as_mut().expect("cursor");
    cursor.random_discard_witnesses[0].event.selected.reverse();
    cursor.refresh_hash();
    assert!(MagicEngine::from_serialization_record(pack.clone(), forged).is_err());
    let bytes = encode_checkpoint_bytes(&engine);
    let mut restored = decode_checkpoint_bytes(&bytes, pack.clone()).expect("checkpoint");
    assert_eq!(restored.serialization_record(), before);
    let decision = engine
        .pending_discard_placement_decision()
        .expect("placement");
    assert_eq!(decision.cards, witness.event.selected);
    let command = decision.choose(vec![decision.cards[0]]).expect("answer");
    let meta = player_meta(&engine, PlayerId(2), 3);
    let expected = engine.submit(meta, command.clone());
    assert!(
        matches!(expected, MagicOutcome::Committed(_)),
        "{expected:?}"
    );
    assert_eq!(restored.submit(meta, command), expected);
    assert_eq!(restored.state(), engine.state());
    assert_eq!(restored.batches(), engine.batches());

    let mut corrupt = private::PrivateCheckpoint::decode(bytes.as_slice()).expect("message");
    corrupt
        .in_flight
        .as_mut()
        .expect("cursor")
        .random_discard_witnesses[0]
        .event
        .as_mut()
        .expect("event")
        .selected
        .reverse();
    assert!(decode_checkpoint_bytes(&corrupt.encode_to_vec(), pack).is_err());
}
