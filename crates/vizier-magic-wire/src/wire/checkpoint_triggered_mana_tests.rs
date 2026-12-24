use super::{meta, object};
use crate::wire::checkpoint::{
    decode_checkpoint_bytes, decode_stored_command, encode_checkpoint_bytes, encode_stored_command,
};
use prost::Message;
use vizier_core::{MatchId, PlayerId};
use vizier_magic::state::ZoneKind;
use vizier_magic::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, ManaPaymentChoice,
    PuzzleCard, PuzzleSetup, TriggeredManaSelection,
};
use vizier_protocol::vizier::mtg::private::v2 as private;

const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-0000000003a2","name":"Paid Island","layout":"normal","type_line":"Land — Island","oracle_text":"{1}, {T}: Add {U}.","produced_mana":["U"]}
{"oracle_id":"00000000-0000-4000-8000-0000000003a3","name":"Test Snowfall","layout":"normal","mana_cost":"{2}{U}","type_line":"Enchantment","oracle_text":"Whenever an Island is tapped for mana, its controller may add an additional {U}. If that Island is snow, its controller may add an additional {U}{U} instead. Spend this mana only to pay cumulative upkeep costs."}
{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}"#;

fn island_fixture(
    snow: bool,
    paid: bool,
) -> (
    MagicEngine,
    CardPack,
    ManaAbilityActivation,
    TriggeredManaSelection,
) {
    let cards = if snow {
        CARDS.replace(
            "type_line\":\"Land — Island",
            "type_line\":\"Snow Land — Island",
        )
    } else {
        CARDS.to_owned()
    };
    let cards = if paid {
        cards
    } else {
        cards.replace("{1}, {T}: Add", "{T}: Add")
    };
    let pack = CardPack::from_json_lines(&cards).expect("pack");
    let island = pack.id_for_name("Paid Island").unwrap();
    let snowfall = pack.id_for_name("Test Snowfall").unwrap();
    let forest = pack.id_for_name("Forest").unwrap();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: [island, snowfall, forest]
            .into_iter()
            .map(|definition| PuzzleCard {
                definition,
                owner: PlayerId(1),
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect(),
    };
    let mut engine =
        MagicEngine::new_puzzle(MatchId([6; 16]), [21; 32], pack.clone(), &setup).unwrap();
    let forest = object(&engine, forest, ZoneKind::Battlefield);
    let outcome = engine.submit(
        meta(&engine, 1),
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: forest,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let activation = ManaAbilityActivation {
        source: object(&engine, island, ZoneKind::Battlefield),
        ability_ordinal: 0,
        mana_kind: None,
        sacrifice: None,
        counters_removed: None,
    };
    let selection = TriggeredManaSelection {
        produced_kind: None,
        source: object(&engine, snowfall, ZoneKind::Battlefield),
        ability: pack.abilities(snowfall)[0].id,
        amount: 1_u32.try_into().unwrap(),
    };
    (engine, pack, activation, selection)
}

fn fixture() -> (
    MagicEngine,
    CardPack,
    ManaAbilityActivation,
    TriggeredManaSelection,
) {
    island_fixture(false, true)
}

#[test]
fn optional_mana_checkpoint_preserves_choices_and_resumes() {
    for (snow, selected) in [
        (false, None),
        (false, Some(0)),
        (false, Some(1)),
        (true, None),
        (true, Some(0)),
        (true, Some(1)),
        (true, Some(2)),
    ] {
        let (mut engine, pack, activation, selection) = island_fixture(snow, true);
        let command = selected.map_or(MagicCommand::ActivateManaAbility { activation }, |amount| {
            let accepted = std::num::NonZeroU32::new(amount)
                .map(|amount| TriggeredManaSelection {
                    amount,
                    ..selection
                })
                .into_iter()
                .collect();
            MagicCommand::ActivateManaAbilityWithTriggeredMana {
                activation,
                accepted,
            }
        });
        let handles = [activation.source, selection.source];
        let public = crate::wire::encode_command(&command, |id| {
            handles
                .iter()
                .position(|expected| id == *expected)
                .map(|index| index as u64 + 1)
        })
        .expect("public command");
        assert_eq!(
            crate::wire::decode_command(
                public,
                |handle| {
                    let index = usize::try_from(handle.checked_sub(1)?).ok()?;
                    handles.get(index).copied()
                },
                &[]
            )
            .expect("decode public command"),
            command
        );
        let encoded = encode_stored_command(&command).encode_to_vec();
        assert_eq!(
            decode_stored_command(private::StoredMagicCommand::decode(encoded.as_slice()).unwrap())
                .unwrap(),
            command
        );
        let outcome = engine.submit(meta(&engine, 2), command);
        assert!(
            matches!(outcome, MagicOutcome::SuspendedPayment(_)),
            "{outcome:?}"
        );
        let bytes = encode_checkpoint_bytes(&engine);
        if selected.is_some() {
            let mut altered = private::PrivateCheckpoint::decode(bytes.as_slice()).unwrap();
            let choices = &mut altered.in_flight.as_mut().unwrap().paid_mana_triggers;
            let replacement = [selection];
            *choices = Some(super::super::triggered_mana::encode(
                if selected.is_some_and(|amount| amount != 0) {
                    &[]
                } else {
                    &replacement
                },
            ));
            assert!(decode_checkpoint_bytes(&altered.encode_to_vec(), pack.clone()).is_err());
        }
        let mut restored = decode_checkpoint_bytes(&bytes, pack.clone()).expect("pending restore");
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        for game in [&mut engine, &mut restored] {
            let payment = game.pending_payment().expect("payment");
            let outcome = game.submit(
                meta(game, 2),
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::auto_pay(),
                },
            );
            assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        }
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        let restored_again = decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack)
            .expect("completed restore");
        assert_eq!(
            restored_again.serialization_record(),
            engine.serialization_record()
        );
        let mana = &engine
            .state()
            .root_instance()
            .players
            .get(&PlayerId(1))
            .unwrap()
            .mana;
        assert_eq!(
            mana.iter()
                .filter(|unit| !unit.restrictions.is_empty())
                .map(|unit| unit.amount.get())
                .sum::<i64>(),
            i64::from(selected.unwrap_or(if snow { 2 } else { 1 })),
        );
    }
}

#[test]
fn optional_mana_codec_rejects_missing_fields_and_orphan_choices() {
    let (_, _, activation, selection) = fixture();
    let command = MagicCommand::ActivateManaAbilityWithTriggeredMana {
        activation,
        accepted: vec![selection],
    };
    let wire = encode_stored_command(&command);
    for field in 0..5 {
        let mut wire = wire.clone();
        let Some(private::stored_magic_command::Kind::ActivateManaWithTriggers(value)) =
            &mut wire.kind
        else {
            panic!("command")
        };
        match field {
            0 => value.activation = None,
            1 => value.selections = None,
            2 => value.selections.as_mut().unwrap().accepted[0].source = None,
            3 => value.selections.as_mut().unwrap().accepted[0].ability = None,
            4 => value.selections.as_mut().unwrap().accepted[0].amount = 0,
            _ => unreachable!(),
        }
        assert!(decode_stored_command(wire).is_err());
    }
    assert!(
        super::super::triggered_mana::decode_pending(
            None,
            Some(private::StoredTriggeredManaSelections { accepted: vec![] }),
            None,
            None,
        )
        .is_err()
    );
    let unknown = private::StoredMagicCommand::decode([0x92, 0x02, 0x00].as_slice()).unwrap();
    assert!(decode_stored_command(unknown).is_err());
    let oversized = private::StoredTriggeredManaSelections {
        accepted: vec![
            private::StoredTriggeredManaSelection::default();
            crate::wire::MAXIMUM_COLLECTION_ITEMS + 1
        ],
    };
    assert!(super::super::triggered_mana::decode(oversized).is_err());
}

#[test]
fn previous_codec_checkpoint_is_refused() {
    let (engine, pack, _, _) = fixture();
    let bytes = encode_checkpoint_bytes(&engine);
    let mut checkpoint = private::PrivateCheckpoint::decode(bytes.as_slice()).unwrap();
    checkpoint
        .state
        .as_mut()
        .unwrap()
        .header
        .as_mut()
        .unwrap()
        .state_codec_version = 66;
    assert!(decode_checkpoint_bytes(&checkpoint.encode_to_vec(), pack).is_err());
}

#[test]
fn priority_mana_checkpoint_retains_the_pending_trigger_question() {
    let (mut engine, pack, activation, selection) = island_fixture(true, false);
    let outcome = engine.submit(
        meta(&engine, 2),
        MagicCommand::ActivateManaAbility { activation },
    );
    let MagicOutcome::SuspendedModes(request) = outcome else {
        panic!("{outcome:?}")
    };
    let bytes = encode_checkpoint_bytes(&engine);
    let mut malformed = private::PrivateCheckpoint::decode(bytes.as_slice()).unwrap();
    let pending = malformed.in_flight.as_mut().unwrap();
    pending.paid_mana_triggers = Some(super::super::triggered_mana::encode(&[selection]));
    assert!(decode_checkpoint_bytes(&malformed.encode_to_vec(), pack.clone()).is_err());
    let mut restored = decode_checkpoint_bytes(&bytes, pack).expect("pending mana decision");
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    for game in [&mut engine, &mut restored] {
        let result = game.submit(
            meta(game, 2),
            MagicCommand::ChooseModes {
                decision_id: request.id,
                decision_revision: request.expected_revision,
                modes: vec![*request.modes.last().unwrap()],
            },
        );
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    }
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
}
