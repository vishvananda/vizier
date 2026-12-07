use super::*;
use crate::game::test_support::{self, Driver};
use crate::state::{CastMethod, ObjectRole, ZoneKind};
use crate::{MagicCommand, ManaPaymentChoice};
use vizier_core::MatchId;
const A: PlayerId = PlayerId(1);
const ID: &str = "00000000-0000-4000-8000-000000007188";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007188","name":"Generic Web-slinging Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"Web-slinging {0}\nWhen this creature enters, if it was cast using web-slinging, you gain 3 life.","power":"2","toughness":"3","keywords":["Web-slinging"]}"#;

fn board() -> (MagicEngine, Driver, ObjectId, ObjectId) {
    const PAYMENT: &str = "00000000-0000-4000-8000-000000007189";
    let payment_source = r#"{"oracle_id":"00000000-0000-4000-8000-000000007189","name":"Generic Return Mana Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"Haste\n{T}: Add {G}.","power":"1","toughness":"4","keywords":["Haste"]}"#;
    let mut engine = test_support::engine_with_card_source_and_opening(
        MatchId(*b"web-slinging-001"),
        &format!("{SOURCE}\n{payment_source}"),
        &[PAYMENT, ID, ID, ID, ID, ID, ID, ID, ID, ID, ID, ID],
        &[ID; 12],
        12,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let payment = test_support::object_in(&engine, Some(A), ZoneKind::Hand, PAYMENT);
    driver.commit(&mut engine, A, MagicCommand::CastSpell { object: payment });
    driver.resolve(&mut engine);
    let payment = test_support::object_in(&engine, None, ZoneKind::Battlefield, PAYMENT);
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ActivateManaAbility {
            activation: crate::ManaAbilityActivation {
                source: payment,
                ability_ordinal: 1,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    let subject = test_support::object_in(&engine, Some(A), ZoneKind::Hand, ID);
    (engine, driver, subject, payment)
}

pub(crate) fn elected_and_ordinary_casts_retain_payment_and_entry_condition_through_roots_and_replay()
 {
    for elected in [false, true] {
        let (mut engine, mut driver, subject, payment) = board();
        let life = engine.state.active_instance().players[&A].life.get();
        recipient::assert_roots(&engine, "initial");
        let MagicOutcome::SuspendedModes(modes) = driver.submit(
            &mut engine,
            A,
            MagicCommand::CastSpell { object: subject },
            "web-slinging election".into(),
        ) else {
            panic!("casting cost election");
        };
        driver.checkpoint(&engine);
        recipient::assert_roots(&engine, "election");
        let command = modes
            .choose_modes(vec![CAST_OPTIONS[usize::from(elected)]])
            .unwrap();
        if elected {
            let outcome = driver.submit(&mut engine, A, command, "web-slinging return".into());
            let MagicOutcome::SuspendedPayment(pending) = outcome else {
                panic!("return payment: {outcome:?}");
            };
            assert_eq!(pending.sacrifices, vec![payment]);
            driver.checkpoint(&engine);
            recipient::assert_roots(&engine, "payment");
            driver.commit(
                &mut engine,
                A,
                MagicCommand::ChoosePayment {
                    decision_id: pending.id,
                    decision_revision: pending.expected_revision,
                    choice: ManaPaymentChoice::AutoPay {
                        sacrifices: vec![payment],
                    },
                },
            );
        } else {
            driver.commit(&mut engine, A, command);
        }
        let stack = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
        let ObjectRole::Spell(spell) = &engine.state.active_object(stack).unwrap().role else {
            panic!("spell");
        };
        assert_eq!(spell.choices.web_slinging, elected);
        assert_eq!(
            spell.cast_via,
            if elected {
                CastMethod::Alternative(RULE)
            } else {
                CastMethod::Normal
            }
        );
        assert_eq!(engine.state.active_object(payment).is_none(), elected);
        driver.checkpoint(&engine);
        recipient::assert_roots(&engine, "cast");
        driver.resolve(&mut engine);
        assert_eq!(
            engine.state.active_instance().players[&A].life.get(),
            life + if elected { 3 } else { 0 }
        );
        recipient::assert_roots(&engine, "entry");
        driver.checkpoint(&engine);
    }
}

#[path = "web_slinging_recipient_tests.rs"]
mod recipient;
