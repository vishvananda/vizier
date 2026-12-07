use super::super::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::{MagicCommand, MagicOutcome, ManaPaymentChoice, state::ZoneKind};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn identical_grant_sources_pay_and_trigger_independently() {
    const SPELL: &str = "00000000-0000-4000-8000-000000099310";
    const PAYER: &str = "00000000-0000-4000-8000-000000099311";
    const GRANT: &str = "00000000-0000-4000-8000-000000099312";
    let cards = [
        serde_json::json!({"oracle_id":SPELL,"name":"Generic Granted Spell","layout":"normal","type_line":"Instant","mana_cost":"{U}","oracle_text":"You gain 3 life."}),
        serde_json::json!({"oracle_id":PAYER,"name":"Generic Payer","layout":"normal","type_line":"Creature","mana_cost":"{U}","oracle_text":"","power":"1","toughness":"1"}),
        serde_json::json!({"oracle_id":GRANT,"name":"Generic Grant","layout":"normal","type_line":"Enchantment","mana_cost":"{U}","oracle_text":"Each noncreature spell you cast has conspire."}),
    ].map(|c| c.to_string()).join("\n");
    let opening = [SPELL, PAYER, PAYER, PAYER, PAYER, GRANT, GRANT];
    let mut engine =
        engine_with_card_source_and_opening(MatchId([179; 16]), &cards, &opening, &opening, 7);
    let player = PlayerId(1);
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap()
        .players
        .get_mut(&player)
        .unwrap()
        .unlimited_mana = true;
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let mut driver = Driver::new();
    for id in [PAYER, PAYER, PAYER, PAYER, GRANT, GRANT] {
        let object = object_in(&engine, Some(player), ZoneKind::Hand, id);
        driver.commit(&mut engine, player, MagicCommand::CastSpell { object });
        driver.resolve(&mut engine);
    }
    let opponent = PlayerId(2);
    let creature = object_in(&engine, Some(opponent), ZoneKind::Hand, PAYER);
    assert!(
        super::grants(
            &engine,
            super::super::in_flight::InFlightSubject::Cast(creature)
        )
        .is_empty(),
        "creature spells must not gain noncreature-only conspire"
    );
    driver.commit(&mut engine, player, MagicCommand::PassPriority);
    let opposing_spell = object_in(&engine, Some(opponent), ZoneKind::Hand, SPELL);
    assert!(
        super::grants(
            &engine,
            super::super::in_flight::InFlightSubject::Cast(opposing_spell)
        )
        .is_empty(),
        "opposing caster must not gain conspire"
    );
    driver.commit(&mut engine, opponent, MagicCommand::PassPriority);
    let object = object_in(&engine, Some(player), ZoneKind::Hand, SPELL);
    let result = driver.submit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(mut payment) = result else {
        panic!("{result:?}")
    };
    assert_eq!(payment.replicate_available.len(), 1);
    let ability = payment.replicate_available[0];
    for expected in [true, false] {
        let result = driver.submit(
            &mut engine,
            player,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::Replicate { ability },
            },
            String::new(),
        );
        let MagicOutcome::SuspendedPayment(next) = result else {
            panic!("{result:?}")
        };
        assert_eq!(next.replicate_available.contains(&ability), expected);
        payment = next;
    }
    let before = engine.state.canonical_hash();
    let result = driver.submit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Replicate { ability },
        },
        String::new(),
    );
    assert!(matches!(result, MagicOutcome::Rejected(_)));
    assert_eq!(engine.state.canonical_hash(), before);
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: payment.sacrifices.clone(),
            },
        },
    );
    if let Some(order) = engine.pending_trigger_order_decision() {
        assert_eq!(order.candidates.len(), 2);
        driver.commit(
            &mut engine,
            player,
            order.choose(order.candidates.clone()).unwrap(),
        );
    }
    assert_eq!(
        engine.stack_objects().len(),
        3,
        "two independent triggers and the spell"
    );
    let spell = engine.stack_objects()[0];
    assert!(
        engine
            .current_characteristics(spell)
            .unwrap()
            .abilities
            .contains(&ability)
    );
    driver.checkpoint(&engine);
    while !engine.stack_objects().is_empty() {
        driver.resolve(&mut engine);
    }
    assert_eq!(engine.active_game().players[&player].life.get(), 29);
    assert_eq!(
        engine.active_game().players[&player]
            .turn_usage
            .spells_cast
            .get(),
        7
    );
}
