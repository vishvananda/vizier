use crate::game::in_flight::InFlightSubject;
use crate::game::test_support::{Driver, FOREST, object_in};
use crate::state::ZoneKind;
use crate::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PaymentSelection, Target,
};
use vizier_core::{MatchId, PlayerId};

const SPELL: &str = "00000000-0000-4000-8000-000000007235";
const FODDER: &str = "00000000-0000-4000-8000-000000007236";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007235","name":"Checkpoint Reprise","layout":"normal","mana_cost":"{1}{R}","type_line":"Instant","oracle_text":"Destroy target artifact.\nFlashback {G}","keywords":["Flashback"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000007236","name":"Ordinary Graveyard Card","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}"#,
);

fn fixture() -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let setup = crate::PuzzleSetup {
        life: [20, 20],
        cards: [
            (SPELL, ZoneKind::Graveyard, PlayerId(1)),
            (FODDER, ZoneKind::Graveyard, PlayerId(1)),
            (FOREST, ZoneKind::Battlefield, PlayerId(1)),
            (FODDER, ZoneKind::Battlefield, PlayerId(2)),
        ]
        .map(|(oracle, zone, owner)| crate::PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .into(),
    };
    MagicEngine::new_puzzle(MatchId([235; 16]), [235; 32], pack, &setup).unwrap()
}

#[test]
fn suspended_flashback_payment_restores_without_granting_other_graveyard_casts() {
    let mut engine = fixture();
    let initial = engine.state.clone();
    let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, SPELL);
    let fodder = object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, FODDER);
    let target = object_in(&engine, None, ZoneKind::Battlefield, FODDER);
    let mut driver = Driver::new();
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: spell },
        String::new(),
    );
    let MagicOutcome::Suspended(targets) = outcome else {
        panic!("flashback targets: {outcome:?}")
    };
    driver.checkpoint(&engine);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        targets.choose_single(Target::Object(target)).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(pending) = outcome else {
        panic!("flashback payment: {outcome:?}")
    };
    driver.checkpoint(&engine);
    for subject in [
        InFlightSubject::Cast(fodder),
        InFlightSubject::CastBack(spell),
    ] {
        let mut denied = engine.clone();
        let cursor = denied.in_flight.as_mut().unwrap();
        cursor.subject = subject;
        cursor.refresh_hash();
        assert_eq!(
            denied.validate_in_flight(),
            Err(crate::EngineFault::InvalidInFlightCast)
        );
    }
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sources: vec![pending.sources[0]],
                ..Default::default()
            }),
        },
    );
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .len(),
        1
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(2))))
            .len(),
        1
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
}
