//! Flashback uses the owner's graveyard and exiles the spell on departure (rule 702.34a).
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PaymentSelection, PuzzleCard,
    PuzzleSetup, Target,
};
use vizier_core::{MatchId, PlayerId};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "306593b0-6ea8-476f-a3f2-e17876c1bab4";
const FODDER: &str = "00000000-0000-4000-8000-00000000f202";
const LAND: &str = "00000000-0000-4000-8000-00000000f203";
const COUNTER: &str = "00000000-0000-4000-8000-00000000f204";
const ARTIFACT: &str = "00000000-0000-4000-8000-00000000f205";

fn game() -> (MagicEngine, Driver) {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Ancient Grudge","layout":"normal","mana_cost":"{{1}}{{R}}","type_line":"Instant","oracle_text":"Destroy target artifact.\nFlashback {{G}}","keywords":["Flashback"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Ordinary Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Counter Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Counter target spell."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Artifact Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Artifact","oracle_text":"{{0}}: You gain 1 life."}}"#
        ),
        SPELL, FODDER, LAND, COUNTER, ARTIFACT
    );
    let pack = node_fixture_pack(&source);
    let cards = [
        (SPELL, A, ZoneKind::Hand),
        (SPELL, A, ZoneKind::Graveyard),
        (SPELL, B, ZoneKind::Graveyard),
        (FODDER, A, ZoneKind::Graveyard),
        (FODDER, A, ZoneKind::Library),
        (FODDER, A, ZoneKind::Library),
        (LAND, A, ZoneKind::Battlefield),
        (ARTIFACT, B, ZoneKind::Battlefield),
        (COUNTER, B, ZoneKind::Hand),
    ]
    .into_iter()
    .map(|(id, owner, zone)| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([101; 16]),
        [101; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    (engine, Driver::new())
}

fn cast_from_graveyard(engine: &mut MagicEngine, driver: &mut Driver) {
    let ordinary = object_in(engine, Some(A), ZoneKind::Graveyard, FODDER);
    let foreign = object_in(engine, Some(B), ZoneKind::Graveyard, SPELL);
    for object in [ordinary, foreign] {
        let outcome = driver.submit(engine, A, MagicCommand::CastSpell { object }, String::new());
        assert!(
            matches!(outcome, MagicOutcome::Rejected(ref reason) if *reason != crate::CommandRejection::CommandIdPayloadMismatch),
            "{outcome:?}"
        );
        driver.next_command += 1;
    }
    let target = object_in(engine, None, ZoneKind::Battlefield, ARTIFACT);
    let spell = object_in(engine, Some(A), ZoneKind::Graveyard, SPELL);
    let outcome = driver.submit(
        engine,
        A,
        MagicCommand::CastSpell { object: spell },
        String::new(),
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("{outcome:?}")
    };
    let outcome = driver.submit(
        engine,
        A,
        decision.choose_single(Target::Object(target)).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("{outcome:?}")
    };
    driver.checkpoint(engine);
    assert_recipient_roots(engine);
    driver.commit(
        engine,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sources: vec![payment.sources[0]],
                ..Default::default()
            }),
        },
    );
    assert_recipient_roots(engine);
}

#[test]
fn graveyard_permission_pays_alternative_cost_and_exiles_after_resolution() {
    let (mut engine, mut driver) = game();
    cast_from_graveyard(&mut engine, &mut driver);
    driver.resolve(&mut engine);
    object_in(&engine, Some(B), ZoneKind::Graveyard, ARTIFACT);
    object_in(&engine, Some(A), ZoneKind::Hand, SPELL);
    object_in(&engine, None, ZoneKind::Exile, SPELL);
    assert_recipient_roots(&engine);
}

#[test]
fn countered_flashback_spell_is_exiled_instead_of_returning_to_graveyard() {
    let (mut engine, mut driver) = game();
    cast_from_graveyard(&mut engine, &mut driver);
    let flashback = engine.stack_objects()[0];
    driver.pass_holder(&mut engine);
    let counter = object_in(&engine, Some(B), ZoneKind::Hand, COUNTER);
    driver.cast_target(&mut engine, B, counter, Target::Object(flashback));
    driver.resolve(&mut engine);
    object_in(&engine, None, ZoneKind::Exile, SPELL);
    assert_recipient_roots(&engine);
}

#[test]
fn hand_cast_cannot_use_the_graveyard_alternative() {
    let (mut engine, mut driver) = game();
    let hand = object_in(&engine, Some(A), ZoneKind::Hand, SPELL);
    let target = object_in(&engine, None, ZoneKind::Battlefield, ARTIFACT);
    let outcome = driver.submit(
        &mut engine,
        A,
        MagicCommand::CastSpell { object: hand },
        String::new(),
    );
    let outcome = if let MagicOutcome::Suspended(decision) = outcome {
        driver.submit(
            &mut engine,
            A,
            decision.choose_single(Target::Object(target)).unwrap(),
            String::new(),
        )
    } else {
        outcome
    };
    let outcome = if let MagicOutcome::SuspendedPayment(payment) = outcome {
        driver.submit(
            &mut engine,
            A,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::AutoPay {
                    sacrifices: Vec::new(),
                },
            },
            String::new(),
        )
    } else {
        outcome
    };
    assert!(
        matches!(outcome, MagicOutcome::Rejected(ref reason) if *reason != crate::CommandRejection::CommandIdPayloadMismatch),
        "{outcome:?}"
    );
    object_in(&engine, Some(A), ZoneKind::Hand, SPELL);
    assert_recipient_roots(&engine);
}
