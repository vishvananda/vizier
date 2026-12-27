use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicOutcome, ManaPaymentChoice};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn paid_count_survives_checkpoint_and_copies_are_not_cast() {
    const ID: &str = "00000000-0000-4000-8000-000000099109";
    let cards = serde_json::json!({"oracle_id":ID,"name":"Generic Free Replicate","layout":"normal","type_line":"Instant","mana_cost":"{0}","oracle_text":"Replicate {0}\nYou gain 3 life.","keywords":["Replicate"]}).to_string();
    let mut engine =
        engine_with_card_source_and_opening(MatchId([93; 16]), &cards, &[ID; 12], &[ID; 12], 6);
    let mut driver = Driver::new();
    let player = PlayerId(1);
    let object = object_in(&engine, Some(player), ZoneKind::Hand, ID);
    let result = driver.submit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(mut pending) = result else {
        panic!("replicate election: {result:?}");
    };
    let ability = pending.replicate_available[0];
    for _ in 0..2 {
        let old = pending.clone();
        let old_hash = engine.state().canonical_hash();
        let result = driver.submit(
            &mut engine,
            player,
            MagicCommand::ChoosePayment {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                choice: ManaPaymentChoice::Replicate { ability },
            },
            String::new(),
        );
        let MagicOutcome::SuspendedPayment(next) = result else {
            panic!("election: {result:?}");
        };
        pending = next;
        assert_eq!(
            engine.state().canonical_hash(),
            old_hash,
            "election spends no resource"
        );
        assert_ne!(pending.expected_revision, old.expected_revision);
        driver.checkpoint(&engine);
        let mut stale = engine.clone();
        let result = stale.submit(
            driver.meta(&stale, player),
            MagicCommand::ChoosePayment {
                decision_id: old.id,
                decision_revision: old.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
        assert!(
            matches!(result, MagicOutcome::Rejected(_)),
            "stale election: {result:?}"
        );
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
    driver.checkpoint(&engine);
    driver.pass_window(&mut engine);
    assert_eq!(engine.stack_objects().len(), 3);
    while !engine.stack_objects().is_empty() {
        driver.resolve(&mut engine);
    }
    assert_eq!(engine.active_game().players[&player].life.get(), 29);
    assert_eq!(
        engine.active_game().players[&player]
            .turn_usage
            .spells_cast
            .get(),
        1
    );
}

pub(crate) fn repeated_alternatives_refuse_work_bound_before_allocation() {
    const ID: &str = "00000000-0000-4000-8000-000000099110";
    let cards = serde_json::json!({"oracle_id":ID,"name":"Generic Alternative Replicate","layout":"normal","type_line":"Instant","mana_cost":"{0}","oracle_text":"Replicate {U/P}\nYou gain 3 life.","keywords":["Replicate"]}).to_string();
    let mut engine =
        engine_with_card_source_and_opening(MatchId([94; 16]), &cards, &[ID; 12], &[ID; 12], 6);
    let mut driver = Driver::new();
    let player = PlayerId(1);
    let object = object_in(&engine, Some(player), ZoneKind::Hand, ID);
    let result = driver.submit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(pending) = result else {
        panic!("{result:?}");
    };
    let ability = pending.replicate_available[0];
    let mut choices = crate::state::StackChoices::default();
    choices.extras_mut().replicate_payments.insert(ability, 11);
    let base = vec![crate::cardpack::CostPaymentOption {
        requirements: Vec::new(),
        life: 0,
        phyrexian: 0,
    }];
    assert!(
        super::add_costs(
            &engine,
            super::InFlightSubject::Cast(object),
            &choices,
            base
        )
        .is_none()
    );
    // A forged or exhausted election is refused without changing the cursor.
    let before = engine.serialization_record();
    let result = driver.submit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::Replicate {
                ability: vizier_content_magic::AbilityDefId::from_index(u32::MAX),
            },
        },
        String::new(),
    );
    assert!(matches!(result, MagicOutcome::Rejected(_)));
    assert_eq!(engine.serialization_record().state, before.state);
    assert_eq!(engine.serialization_record().in_flight, before.in_flight);
}

#[test]
fn multikicker_and_replicate_keep_separate_counts_and_reset_on_recast() {
    const ID: &str = "00000000-0000-4000-8000-000000099111";
    let cards = serde_json::json!({"oracle_id":ID,"name":"Generic Combined Costs","layout":"normal","type_line":"Instant","mana_cost":"{0}","oracle_text":"Multikicker {0}\nReplicate {0}\nYou gain 1 life.","keywords":["Multikicker","Replicate"]}).to_string();
    let mut engine =
        engine_with_card_source_and_opening(MatchId([95; 16]), &cards, &[ID; 12], &[ID; 12], 6);
    let mut driver = Driver::new();
    let player = PlayerId(1);
    for repeated in [true, false] {
        let object = object_in(&engine, Some(player), ZoneKind::Hand, ID);
        let result = driver.submit(
            &mut engine,
            player,
            MagicCommand::CastSpell { object },
            String::new(),
        );
        let MagicOutcome::SuspendedPayment(mut pending) = result else {
            panic!("{result:?}");
        };
        let ability = pending.replicate_available[0];
        if repeated {
            for choice in [
                ManaPaymentChoice::Kick,
                ManaPaymentChoice::Replicate { ability },
                ManaPaymentChoice::Kick,
            ] {
                let result = driver.submit(
                    &mut engine,
                    player,
                    MagicCommand::ChoosePayment {
                        decision_id: pending.id,
                        decision_revision: pending.expected_revision,
                        choice,
                    },
                    String::new(),
                );
                let MagicOutcome::SuspendedPayment(next) = result else {
                    panic!("{result:?}");
                };
                pending = next;
                driver.checkpoint(&engine);
            }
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
        if repeated {
            driver.pass_window(&mut engine);
        }
        assert_eq!(engine.stack_objects().len(), if repeated { 2 } else { 1 });
        for &object in engine.stack_objects() {
            let crate::state::ObjectRole::Spell(spell) =
                &engine.state.objects().get(object).unwrap().role
            else {
                panic!("spell");
            };
            assert_eq!(spell.choices.times_kicked, if repeated { 2 } else { 0 });
            assert_eq!(
                spell
                    .choices
                    .replicate_payments()
                    .get(&ability)
                    .copied()
                    .unwrap_or(0),
                u32::from(repeated)
            );
        }
        while !engine.stack_objects().is_empty() {
            driver.resolve(&mut engine);
        }
        driver.checkpoint(&engine);
    }
    assert_eq!(engine.active_game().players[&player].life.get(), 23);
    assert_eq!(
        engine.active_game().players[&player]
            .turn_usage
            .spells_cast
            .get(),
        2
    );
}
