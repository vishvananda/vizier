//! A paid object and the resolving ability source are distinct (rules 602.2b and 611.2c).
use super::test_support::{
    CARDS, FOREST, assert_recipient_roots, node_fixture_pack, setup_battlefield_with_pack,
};
use crate::{AbilityActivation, MagicCommand, MagicOutcome, ManaPaymentChoice};
use vizier_core::{MatchId, PlayerId};

const GENERAL: &str = "00000000-0000-4000-8000-00000000f861";
const ORC: &str = "00000000-0000-4000-8000-00000000f862";

#[test]
fn sacrificed_orc_does_not_replace_the_source_of_other_orcs() {
    let general = serde_json::json!({"oracle_id":GENERAL,"name":"General Probe","layout":"normal","mana_cost":"{0}","type_line":"Creature — Orc Warrior","power":"2","toughness":"2","oracle_text":"{T}, Sacrifice another Orc or Goblin: Other Orc creatures get +1/+1 until end of turn."});
    let orc = serde_json::json!({"oracle_id":ORC,"name":"Orc Probe","layout":"normal","mana_cost":"{0}","type_line":"Creature — Orc Warrior","power":"2","toughness":"2","oracle_text":""});
    let forest = CARDS.lines().find(|line| line.contains(FOREST)).unwrap();
    let pack = node_fixture_pack(&format!("{general}\n{orc}\n{forest}"));
    let (mut engine, _, mut driver, first, second) =
        setup_battlefield_with_pack(MatchId([126; 16]), pack, &[GENERAL, ORC, ORC], &[ORC]);
    driver.enter_main(&mut engine);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: first[0],
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("payment: {outcome:?}");
    };
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![first[1]],
            },
        },
    );
    driver.resolve(&mut engine);
    let power = |object| {
        engine
            .current_characteristics(object)
            .unwrap()
            .power
            .unwrap()
            .get()
    };
    assert_eq!(power(first[0]), 2);
    assert_eq!(power(first[2]), 3);
    assert_eq!(power(second[0]), 3);
    assert_recipient_roots(&engine);
}
