use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::game::{MagicCommand, MagicOutcome, ManaPaymentChoice};
use crate::state::{ModeId, ObjectRole, ZoneKind};
use vizier_core::{MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-000000015304";
const FODDER: &str = "00000000-0000-4000-8000-000000015305";

pub(crate) fn announced_x_payment_and_copy_exceptions() {
    crate::game::resolution_evaluation::resource_payment::replay::tests::resource_replay_refuses_other_side_effects();
    for chosen in [0, 2, 7] {
        exercise(chosen);
    }
}

fn exercise(chosen: i64) {
    let source = [
        serde_json::json!({"oracle_id":SUBJECT,"name":"Generic Loyalty Copier","layout":"normal","type_line":"Legendary Planeswalker","mana_cost":"{0}","loyalty":"3","oracle_text":"Casualty X. The copy isn't legendary and has starting loyalty X.\n+1: You gain 1 life.","keywords":["Casualty"]}),
        serde_json::json!({"oracle_id":FODDER,"name":"Generic Power Payment","layout":"normal","type_line":"Creature","mana_cost":"{0}","power":"7","toughness":"8","oracle_text":""}),
    ].map(|card| card.to_string()).join("\n");
    let mut engine = engine_with_card_source_and_opening(
        MatchId([156; 16]),
        &source,
        &[SUBJECT, FODDER, FODDER, SUBJECT],
        &[FODDER, FODDER, FODDER, FODDER],
        4,
    );
    let mut driver = Driver::new();
    let player = PlayerId(1);
    let fodder = object_in(&engine, Some(player), ZoneKind::Hand, FODDER);
    driver.commit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object: fodder },
    );
    driver.resolve(&mut engine);
    let fodder = object_in(&engine, None, ZoneKind::Battlefield, FODDER);
    let object = object_in(&engine, Some(player), ZoneKind::Hand, SUBJECT);
    let outcome = driver.submit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object },
        String::new(),
    );
    let MagicOutcome::SuspendedModes(modes) = outcome else {
        panic!("election: {outcome:?}");
    };
    driver.checkpoint(&engine);
    let outcome = driver.submit(
        &mut engine,
        player,
        modes.choose_modes(vec![ModeId(2)]).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedVariables(variable) = outcome else {
        panic!("X announcement: {outcome:?}");
    };
    assert_eq!(variable.variables[0].maximum.get(), 7);
    driver.checkpoint(&engine);
    let outcome = driver.submit(
        &mut engine,
        player,
        variable.choose_x(chosen.into()).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("payment: {outcome:?}");
    };
    assert_eq!(payment.sacrifices, vec![fodder]);
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![fodder],
            },
        },
    );
    driver.checkpoint(&engine);
    driver.pass_window(&mut engine); // Casualty trigger makes the modified spell copy.
    driver.checkpoint(&engine);
    let copy = engine
        .stack_objects()
        .iter()
        .copied()
        .find(|id| {
            engine
                .state
                .objects()
                .get(*id)
                .and_then(|object| object.representation.card_like())
                .is_some_and(|card| card.copy.is_some())
        })
        .unwrap();
    let copied = engine
        .state
        .objects()
        .get(copy)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .copy
        .as_ref()
        .unwrap();
    assert_eq!(copied.copiable.loyalty.unwrap().get(), chosen);
    let legendary = engine
        .card_pack()
        .catalog()
        .registries
        .supertypes
        .id_for("Legendary")
        .unwrap();
    assert!(!copied.copiable.type_line.supertypes.contains(&legendary));
    assert!(matches!(
        engine.state.objects().get(copy).unwrap().role,
        ObjectRole::Spell(_)
    ));
    driver.resolve(&mut engine);
    driver.resolve(&mut engine);
    driver.checkpoint(&engine);
    let originals = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    assert_eq!(originals.len(), if chosen == 0 { 1 } else { 2 });
}
