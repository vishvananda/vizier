use super::super::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::state::{ObjectRole, StackChoices, ZoneKind};
use crate::{MagicCommand, MagicOutcome, ManaPaymentChoice};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn one_payment_per_instance_is_atomic_and_copies_are_not_cast() {
    const SPELL: &str = "00000000-0000-4000-8000-000000099171";
    const PAYER: &str = "00000000-0000-4000-8000-000000099172";
    let cards = [
        serde_json::json!({"oracle_id":SPELL,"name":"Generic Conspire Payment","layout":"normal","type_line":"Instant","mana_cost":"{U}","oracle_text":"Conspire\nYou gain 3 life.","keywords":["Conspire"]}),
        serde_json::json!({"oracle_id":PAYER,"name":"Generic Conspire Payer","layout":"normal","type_line":"Creature","mana_cost":"{U}","oracle_text":"","power":"1","toughness":"1"}),
    ].map(|c| c.to_string()).join("\n");
    let opening = [SPELL, PAYER, PAYER, SPELL, PAYER, PAYER];
    let mut engine =
        engine_with_card_source_and_opening(MatchId([178; 16]), &cards, &opening, &opening, 6);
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
    for _ in 0..2 {
        let object = object_in(&engine, Some(player), ZoneKind::Hand, PAYER);
        driver.commit(&mut engine, player, MagicCommand::CastSpell { object });
        driver.resolve(&mut engine);
    }
    let object = object_in(&engine, Some(player), ZoneKind::Hand, SPELL);
    let result = driver.submit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(unpaid) = result else {
        panic!("{result:?}")
    };
    assert_eq!(unpaid.replicate_available.len(), 1);
    let ability = unpaid.replicate_available[0];
    let before = engine.state.canonical_hash();
    let result = driver.submit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: unpaid.id,
            decision_revision: unpaid.expected_revision,
            choice: ManaPaymentChoice::Replicate { ability },
        },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(paid) = result else {
        panic!("{result:?}")
    };
    assert_eq!(
        before,
        engine.state.canonical_hash(),
        "election does not tap creatures"
    );
    assert!(paid.replicate_available.is_empty());
    assert_eq!(paid.sacrifices.len(), 2, "summoning-sick creatures can pay");
    for count in [0, 2, u32::MAX] {
        let mut forged = StackChoices::default();
        forged
            .extras_mut()
            .replicate_payments
            .insert(ability, count);
        assert!(
            engine
                .spell_payment_options_with_static_modifiers(
                    super::super::in_flight::InFlightSubject::Cast(object),
                    &forged
                )
                .is_none()
        );
    }
    driver.checkpoint(&engine);
    let payers = paid.sacrifices.clone();
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: paid.id,
            decision_revision: paid.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: payers.clone(),
            },
        },
    );
    for payer in payers {
        assert!(
            matches!(&engine.state.objects().get(payer).unwrap().role, ObjectRole::Permanent(p) if p.tapped)
        );
    }
    driver.checkpoint(&engine);
    while !engine.stack_objects().is_empty() {
        driver.resolve(&mut engine);
    }
    assert_eq!(engine.active_game().players[&player].life.get(), 26);
    assert_eq!(
        engine.active_game().players[&player]
            .turn_usage
            .spells_cast
            .get(),
        3
    );
}
