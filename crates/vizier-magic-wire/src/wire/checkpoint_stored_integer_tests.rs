use super::*;
use vizier_core::CheckedI64;

const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000073","name":"Checkpoint Shapeshifter","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Shapeshifter","oracle_text":"As this creature enters, choose a number between 0 and 7.\nAt the beginning of your upkeep, you may choose a number between 0 and 7.\nCheckpoint Shapeshifter's power is equal to the last chosen number and its toughness is equal to 7 minus that number.","power":"*","toughness":"7-*"}"#;

#[test]
fn checkpoint_restores_suspended_entry_integer_and_stored_value() {
    let pack = CardPack::from_json_lines(CARDS).expect("stored integer pack");
    let definition = pack
        .id_for_oracle("00000000-0000-4000-8000-000000000073")
        .expect("Shapeshifter");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let deck = vec![definition; 10];
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [12; 32],
        pack.clone(),
        [(p1, deck.clone()), (p2, deck)],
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
    let outcome = engine.submit(player_meta(&engine, p2, 3), MagicCommand::PassPriority);
    let MagicOutcome::SuspendedVariables(decision) = outcome else {
        panic!("entry integer decision: {outcome:?}");
    };

    let bytes = encode_checkpoint_bytes(&engine);
    let mut restored = decode_checkpoint_bytes(&bytes, pack.clone()).expect("choice checkpoint");
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    let answer = decision
        .choose_x(CheckedI64::new(3))
        .expect("number in range");
    let expected = engine.submit(player_meta(&engine, p1, 3), answer.clone());
    let actual = restored.submit(player_meta(&restored, p1, 3), answer);
    assert!(matches!(actual, MagicOutcome::Committed(_)), "{actual:?}");
    assert_eq!(actual, expected);
    assert_eq!(restored.state(), engine.state());

    let restored_again = decode_checkpoint_bytes(&encode_checkpoint_bytes(&restored), pack)
        .expect("stored value checkpoint");
    assert_eq!(restored_again.state(), restored.state());
    let permanent = object(&restored_again, definition, ZoneKind::Battlefield);
    let characteristics = restored_again
        .current_characteristics(permanent)
        .expect("stored characteristics");
    assert_eq!(characteristics.power, Some(CheckedI64::new(3)));
    assert_eq!(characteristics.toughness, Some(CheckedI64::new(4)));
}
