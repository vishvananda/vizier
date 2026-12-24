//! A node activation exiles exactly one creature card from the payer's graveyard.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard,
    PuzzleSetup,
};
use vizier_core::{MatchId, PlayerId};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const HOST: &str = "00000000-0000-4000-8000-00000000e801";
const CREATURE: &str = "00000000-0000-4000-8000-00000000e802";
const OTHER: &str = "00000000-0000-4000-8000-00000000e803";

fn game(own_creature: bool) -> MagicEngine {
    let host = serde_json::json!({"oracle_id":HOST,"name":"Graveyard Cost Probe","layout":"normal","mana_cost":"{0}","type_line":"Creature — Cleric","power":"1","toughness":"1","oracle_text":"{0}, Exile a creature card from your graveyard: You gain 1 life."});
    let creature = serde_json::json!({"oracle_id":CREATURE,"name":"Cost Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""});
    let other = serde_json::json!({"oracle_id":OTHER,"name":"Cost Relic","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}: You gain 1 life."});
    let pack = node_fixture_pack(&format!("{host}\n{creature}\n{other}"));
    let mut cards = vec![
        (HOST, A, ZoneKind::Battlefield),
        (CREATURE, B, ZoneKind::Graveyard),
        (CREATURE, A, ZoneKind::Hand),
        (OTHER, A, ZoneKind::Graveyard),
    ];
    if own_creature {
        cards.push((CREATURE, A, ZoneKind::Graveyard));
    }
    let cards = cards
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
    MagicEngine::new_puzzle(
        MatchId([180; 16]),
        [180; 32],
        pack,
        &PuzzleSetup {
            life: [20; 2],
            cards,
        },
    )
    .unwrap()
}

#[test]
fn payment_requires_the_payers_graveyard_and_a_creature_card() {
    let mut engine = game(true);
    let source = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    let own = object_in(&engine, Some(A), ZoneKind::Graveyard, CREATURE);
    let enemy = object_in(&engine, Some(B), ZoneKind::Graveyard, CREATURE);
    let wrong_type = object_in(&engine, Some(A), ZoneKind::Graveyard, OTHER);
    let wrong_zone = object_in(&engine, Some(A), ZoneKind::Hand, CREATURE);
    let mut driver = Driver::new();
    let MagicOutcome::SuspendedPayment(payment) = driver.submit(
        &mut engine,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    ) else {
        panic!("exile choice")
    };
    assert_eq!(payment.sacrifices, vec![own]);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    for sacrifices in [
        vec![],
        vec![enemy],
        vec![wrong_type],
        vec![wrong_zone],
        vec![own, own],
    ] {
        let result = driver.submit(
            &mut engine,
            A,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::AutoPay { sacrifices },
            },
            String::new(),
        );
        assert!(matches!(result, MagicOutcome::Rejected(_)), "{result:?}");
    }
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![own],
            },
        },
    );
    assert!(
        !engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(A)))
            .contains(&own)
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(B)))
            .contains(&enemy)
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(engine.player(A).unwrap().life.get(), 21);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn opposing_and_noncreature_cards_do_not_make_the_cost_payable() {
    let mut engine = game(false);
    let source = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    let mut driver = Driver::new();
    let result = driver.submit(
        &mut engine,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    assert!(matches!(result, MagicOutcome::Rejected(_)), "{result:?}");
    assert_recipient_roots(&engine);
}
