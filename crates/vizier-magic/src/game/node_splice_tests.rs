//! A spliced card contributes its verified spell program while staying in hand.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const HOST: &str = "c81ca8ff-92f3-481e-82f7-0673b6c74ea0";
const SPLICE: &str = "e19c0205-67e3-4e44-995b-751e18fdaafd";
const ISLAND: &str = "00000000-0000-4000-8000-00000000f511";
const FOREST: &str = "00000000-0000-4000-8000-00000000f512";

#[test]
fn real_vital_surge_splices_onto_an_arcane_spell() {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Reach Through Mists","layout":"normal","mana_cost":"{{U}}","type_line":"Instant — Arcane","oracle_text":"Draw a card."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Vital Surge","layout":"normal","mana_cost":"{{1}}{{G}}","type_line":"Instant — Arcane","oracle_text":"You gain 3 life.\nSplice onto Arcane {{1}}{{G}}","keywords":["Splice"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Island","layout":"normal","type_line":"Basic Land — Island","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#
        ),
        HOST, SPLICE, ISLAND, FOREST
    );
    let pack = node_fixture_pack(&source);
    let place = |id, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        place(HOST, A, ZoneKind::Hand),
        place(SPLICE, A, ZoneKind::Hand),
        place(FOREST, A, ZoneKind::Library),
        place(FOREST, B, ZoneKind::Library),
        place(ISLAND, A, ZoneKind::Battlefield),
        place(FOREST, A, ZoneKind::Battlefield),
        place(FOREST, A, ZoneKind::Battlefield),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([81; 16]),
        [81; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    for _ in 0..3 {
        let activation = *engine.available_mana_abilities(A).first().unwrap();
        driver.commit(
            &mut engine,
            A,
            MagicCommand::ActivateManaAbility { activation },
        );
    }
    let host = object_in(&engine, Some(A), ZoneKind::Hand, HOST);
    let text = object_in(&engine, Some(A), ZoneKind::Hand, SPLICE);
    let outcome = driver.submit(
        &mut engine,
        A,
        MagicCommand::CastSpell { object: host },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(original) = outcome else {
        panic!("{outcome:?}")
    };
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    let outcome = driver.submit(
        &mut engine,
        A,
        MagicCommand::ChoosePayment {
            decision_id: original.id,
            decision_revision: original.expected_revision,
            choice: ManaPaymentChoice::Splice {
                source: text,
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(elected) = outcome else {
        panic!("{outcome:?}")
    };
    assert!(elected.expected_revision.0 > original.expected_revision.0);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ChoosePayment {
            decision_id: elected.id,
            decision_revision: elected.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(engine.player(A).unwrap().mana.is_empty());
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    object_in(&engine, Some(A), ZoneKind::Hand, SPLICE);
    object_in(&engine, Some(A), ZoneKind::Hand, FOREST);
    object_in(&engine, Some(A), ZoneKind::Graveyard, HOST);
    assert_eq!(engine.player(A).unwrap().life.get(), 23);
    assert_recipient_roots(&engine);
}
