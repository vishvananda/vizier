use super::*;
use crate::state::{Color, ModeId, TypedValue};

const ORACLE: &str = "00000000-0000-4000-8000-000000000964";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000964","name":"Checkpoint Prism","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"As this artifact enters, choose a color, an opponent, a color, and a basic land type."}"#;

fn pending_engine() -> (MagicEngine, CardPack, MagicOutcome) {
    let pack = CardPack::from_json_lines(CARDS).expect("prism pack");
    let definition = pack.id_for_oracle(ORACLE).expect("prism");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [12; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![definition; 10]),
            (PlayerId(2), vec![definition; 10]),
        ],
        1,
    )
    .expect("engine");
    let spell = object(&engine, definition, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(meta(&engine, 1), MagicCommand::CastSpell { object: spell }),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        engine.submit(meta(&engine, 2), MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    let outcome = engine.submit(
        player_meta(&engine, PlayerId(2), 3),
        MagicCommand::PassPriority,
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedModes(_)),
        "{outcome:?}"
    );
    (engine, pack, outcome)
}

#[test]
fn checkpoint_round_trips_each_entry_value_and_rejects_wrong_stored_request() {
    let (mut engine, pack, mut outcome) = pending_engine();
    for ordinal in 0..4 {
        let bytes = encode_checkpoint_bytes(&engine);
        let mut restored = decode_checkpoint_bytes(&bytes, pack.clone()).expect("entry checkpoint");
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        let answer = match &outcome {
            MagicOutcome::SuspendedModes(choice) => {
                choice.choose_one(ModeId(ordinal + 1)).expect("color")
            }
            MagicOutcome::Suspended(choice) => choice
                .choose_single(Target::Player(PlayerId(2)))
                .expect("opponent"),
            MagicOutcome::SuspendedBasicLandType(choice) => {
                choice.choose(vizier_content_magic::BasicLandType::Forest)
            }
            other => panic!("entry request: {other:?}"),
        };
        let meta = meta(&engine, 3);
        outcome = engine.submit(meta, answer.clone());
        assert_eq!(restored.submit(meta, answer.clone()), outcome);
        assert_eq!(
            restored.submit(meta, answer),
            outcome,
            "idempotent restored answer"
        );
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)));
    let restored = decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack.clone())
        .expect("completed checkpoint");
    let permanent = object(
        &restored,
        pack.id_for_oracle(ORACLE).expect("prism"),
        ZoneKind::Battlefield,
    );
    let values = &restored
        .state()
        .objects()
        .get(permanent)
        .expect("permanent")
        .designations;
    assert_eq!(
        values.iter().map(|value| &value.value).collect::<Vec<_>>(),
        [
            &TypedValue::Color(Color::White),
            &TypedValue::Player(PlayerId(2)),
            &TypedValue::Color(Color::Black),
            &TypedValue::BasicLandType(vizier_content_magic::BasicLandType::Forest),
        ]
    );

    let (engine, pack, _) = pending_engine();
    let mut checkpoint =
        private::PrivateCheckpoint::decode(encode_checkpoint_bytes(&engine).as_slice())
            .expect("proto");
    let stored = checkpoint
        .idempotency
        .iter_mut()
        .find(|stored| {
            matches!(
                stored
                    .outcome
                    .as_ref()
                    .and_then(|outcome| outcome.kind.as_ref()),
                Some(private::stored_outcome::Kind::SuspendedModes(_))
            )
        })
        .expect("stored modes");
    let Some(private::stored_outcome::Kind::SuspendedModes(modes)) = stored
        .outcome
        .as_mut()
        .and_then(|outcome| outcome.kind.as_mut())
    else {
        panic!("modes");
    };
    modes.modes.pop();
    assert!(
        decode_checkpoint_bytes(&checkpoint.encode_to_vec(), pack).is_err(),
        "stored options must match the pinned domain"
    );
}

#[test]
fn checkpoint_rejects_oversized_and_wrong_typed_entry_prefixes() {
    let (mut engine, pack, outcome) = pending_engine();
    let MagicOutcome::SuspendedModes(choice) = outcome else {
        panic!("color");
    };
    engine.submit(
        meta(&engine, 3),
        choice.choose_one(ModeId(1)).expect("white"),
    );
    let checkpoint =
        private::PrivateCheckpoint::decode(encode_checkpoint_bytes(&engine).as_slice())
            .expect("proto");
    for oversized in [false, true] {
        let mut invalid = checkpoint.clone();
        let Some(private::in_flight_action::Stage::EntryValues(progress)) = invalid
            .in_flight
            .as_mut()
            .and_then(|cursor| cursor.stage.as_mut())
        else {
            panic!("entry prefix");
        };
        if oversized {
            progress
                .chosen
                .resize(16, private::EntryValueSelection { value: None });
        } else {
            progress.chosen[0].value = Some(crate::wire::domain_codec::encode_typed(
                &TypedValue::Player(PlayerId(2)),
            ));
        }
        assert!(decode_checkpoint_bytes(&invalid.encode_to_vec(), pack.clone()).is_err());
    }
}
