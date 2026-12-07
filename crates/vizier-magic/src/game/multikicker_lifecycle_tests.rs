use super::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::{MagicCommand, MagicOutcome, ManaPaymentChoice, Target, state::ZoneKind};
use vizier_core::{MatchId, PlayerId};

#[test]
fn kicked_entry_capture_survives_departure_and_reentry_starts_unpaid() {
    const SUBJECT: &str = "00000000-0000-4000-8000-000000099112";
    const RETURN: &str = "00000000-0000-4000-8000-000000099113";
    let creature = serde_json::json!({"oracle_id":SUBJECT,"name":"Generic Counted Entry","layout":"normal","type_line":"Creature","power":"1","toughness":"2","mana_cost":"{0}","oracle_text":"Multikicker {0}\nWhen this creature enters, you gain 2 life for each time it was kicked.","keywords":["Multikicker"]});
    let bounce = serde_json::json!({"oracle_id":RETURN,"name":"Generic Return","layout":"normal","type_line":"Instant","mana_cost":"{0}","oracle_text":"Return target creature to its owner's hand."});
    let cards = format!("{creature}\n{bounce}");
    let mut engine = engine_with_card_source_and_opening(
        MatchId([96; 16]),
        &cards,
        &[SUBJECT, RETURN],
        &[SUBJECT, RETURN],
        2,
    );
    let mut driver = Driver::new();
    let player = PlayerId(1);
    for count in [2, 0] {
        let object = object_in(&engine, Some(player), ZoneKind::Hand, SUBJECT);
        let result = driver.submit(
            &mut engine,
            player,
            MagicCommand::CastSpell { object },
            String::new(),
        );
        let MagicOutcome::SuspendedPayment(mut pending) = result else {
            panic!("{result:?}");
        };
        for _ in 0..count {
            let result = driver.submit(
                &mut engine,
                player,
                MagicCommand::ChoosePayment {
                    decision_id: pending.id,
                    decision_revision: pending.expected_revision,
                    choice: ManaPaymentChoice::Kick,
                },
                String::new(),
            );
            let MagicOutcome::SuspendedPayment(next) = result else {
                panic!("{result:?}");
            };
            pending = next;
        }
        driver.commit(
            &mut engine,
            player,
            MagicCommand::ChoosePayment {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
        driver.pass_window(&mut engine);
        assert_eq!(
            engine.stack_objects().len(),
            1,
            "entry trigger remains pending"
        );
        if count > 0 {
            let permanent = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
            let bounce = object_in(&engine, Some(player), ZoneKind::Hand, RETURN);
            driver.cast_target(&mut engine, player, bounce, Target::Object(permanent));
            driver.resolve(&mut engine);
            let returned = object_in(&engine, Some(player), ZoneKind::Hand, SUBJECT);
            assert_ne!(
                permanent, returned,
                "a zone change creates a fresh incarnation"
            );
            driver.checkpoint(&engine);
        }
        driver.resolve(&mut engine);
        driver.checkpoint(&engine);
        assert_eq!(engine.active_game().players[&player].life.get(), 24);
    }
    assert_eq!(
        engine.active_game().players[&player]
            .turn_usage
            .spells_cast
            .get(),
        3
    );
}
