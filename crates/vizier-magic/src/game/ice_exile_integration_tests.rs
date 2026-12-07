use super::*;
use crate::state::{ManaRequirement, ObjectRole, ZoneKind};

const CUSTOM_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000090001","name":"First Bottle Spell","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","keywords":[],"power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000090002","name":"Second Bottle Spell","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","keywords":[],"power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000090003","name":"Cauldron Exiled Spell","layout":"normal","mana_cost":"{U}","type_line":"Creature","oracle_text":"","keywords":[],"power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000090004","name":"Other Blue Spell","layout":"normal","mana_cost":"{U}","type_line":"Creature","oracle_text":"","keywords":[],"power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000090005","name":"Exile Test Filler","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","keywords":[],"power":"1","toughness":"1"}"#,
);

fn exile_witness(opening: &[&str]) -> Witness {
    let canonical = include_str!("../../../../fixtures/cards/sets/ICE/candidates.jsonl");
    let names = ["Elkin Bottle", "Ice Cauldron", "Island"];
    let mut lines = canonical
        .lines()
        .filter(|line| {
            names
                .iter()
                .any(|name| line.contains(&format!(r#""name":"{name}""#)))
        })
        .map(str::to_owned)
        .collect::<Vec<_>>();
    lines.extend(CUSTOM_CARDS.lines().map(str::to_owned));
    let pack = CardPack::from_json_lines(&lines.join("\n")).expect("exile integration pack");
    let definition = |name| pack.id_for_name(name).expect("card definition");
    let mut first = vec![definition("Exile Test Filler"); 12];
    first.extend(opening.iter().map(|name| definition(name)));
    let second = vec![definition("Exile Test Filler"); first.len()];
    let engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"ice-exile-tests!"),
        [73; 32],
        pack,
        [(A, first), (B, second)],
        opening.len(),
    )
    .expect("engine");
    Witness { engine, command: 1 }
}

fn settle_payment(w: &mut Witness, outcome: MagicOutcome) -> MagicOutcome {
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        return outcome;
    };
    w.answer(
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    )
}

fn resolve_with_object_choice(w: &mut Witness, selected: ObjectId) {
    for _ in 0..2 {
        let holder = w.engine.priority_holder().expect("priority holder");
        let outcome = w.act(holder, MagicCommand::PassPriority);
        if let MagicOutcome::SuspendedObjectChoice(choice) = outcome {
            committed(&w.answer(A, choice.choose(selected).expect("legal object choice")));
            return;
        }
        committed(&outcome);
    }
    panic!("resolution did not request an object");
}

fn exiled_with_name(w: &Witness, name: &str) -> ObjectId {
    let definition = w.engine.pack.id_for_name(name).expect("definition");
    w.engine
        .objects_in(w.engine.location(ZoneKind::Exile, None))
        .iter()
        .copied()
        .find(|object| w.engine.card_definition(*object) == Some(definition))
        .expect("named exiled card")
}

fn enter_precombat_main(w: &mut Witness) {
    for _ in 0..12 {
        let turn = &w.engine.active_flow().turn;
        if turn.phase == crate::state::PhaseKind::PrecombatMain && turn.step.is_none() {
            return;
        }
        let holder = w.engine.priority_holder().expect("priority before main");
        committed(&w.act(holder, MagicCommand::PassPriority));
    }
    panic!("precombat main was not reached");
}

fn activate_cauldron_for_x(w: &mut Witness, cauldron: ObjectId, value: i64) {
    let MagicOutcome::SuspendedVariables(variable) = w.act(A, activate(cauldron, 0)) else {
        panic!("Ice Cauldron X choice");
    };
    let outcome = w.answer(
        A,
        variable
            .choose(crate::state::VariableId(0), value.into())
            .expect("legal X choice"),
    );
    committed(&settle_payment(w, outcome));
}

fn restore_cauldron_mana(w: &mut Witness, cauldron: ObjectId) {
    committed(&w.act(
        A,
        MagicCommand::ActivateManaAbility {
            activation: crate::ManaAbilityActivation {
                source: cauldron,
                ability_ordinal: 1,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    ));
}

#[test]
fn concurrent_elkin_bottle_permissions_each_allow_their_card() {
    let mut w = exile_witness(&[
        "Elkin Bottle",
        "Elkin Bottle",
        "First Bottle Spell",
        "Second Bottle Spell",
    ]);
    w.engine
        .state
        .instances
        .get_mut(w.engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&A)
        .expect("player")
        .unlimited_mana = true;
    w.engine.initial_state = crate::game::share_state(w.engine.state.clone());
    let first_bottle = w.permanent("Elkin Bottle");
    let second_bottle = w.permanent("Elkin Bottle");
    let first_spell = w.object("First Bottle Spell", ZoneKind::Hand);
    let second_spell = w.object("Second Bottle Spell", ZoneKind::Hand);
    w.move_object(first_spell, ZoneKind::Library, ObjectRole::ZoneCard);
    w.move_object(second_spell, ZoneKind::Library, ObjectRole::ZoneCard);

    let outcome = w.act(A, activate(first_bottle, 0));
    committed(&settle_payment(&mut w, outcome));
    w.resolve();
    let outcome = w.act(A, activate(second_bottle, 0));
    committed(&settle_payment(&mut w, outcome));
    w.resolve();

    let first = exiled_with_name(&w, "First Bottle Spell");
    let second = exiled_with_name(&w, "Second Bottle Spell");
    assert!(crate::game::exile_play_permission::allows(
        &w.engine, A, first
    ));
    assert!(crate::game::exile_play_permission::allows(
        &w.engine, A, second
    ));
    committed(&w.act(A, MagicCommand::CastSpell { object: second }));
    w.resolve();
    committed(&w.act(A, MagicCommand::CastSpell { object: first }));
    w.resolve();
    let resolved = w.object("Second Bottle Spell", ZoneKind::Battlefield);
    let reexiled = w.move_object(resolved, ZoneKind::Exile, ObjectRole::ZoneCard);
    assert!(!crate::game::exile_play_permission::allows(
        &w.engine, A, reexiled
    ));
    assert!(matches!(
        w.act(A, MagicCommand::CastSpell { object: reexiled }),
        MagicOutcome::Rejected(CommandRejection::NotInHand)
    ));
    w.replay();
}

#[test]
fn ice_cauldron_restores_only_mana_for_its_exiled_card() {
    let mut w = exile_witness(&[
        "Ice Cauldron",
        "Island",
        "Island",
        "Cauldron Exiled Spell",
        "Other Blue Spell",
    ]);
    let cauldron = w.permanent("Ice Cauldron");
    let first_island = w.permanent("Island");
    let second_island = w.permanent("Island");
    w.mana(first_island);
    w.mana(second_island);

    activate_cauldron_for_x(&mut w, cauldron, 2);
    let selected = w.object("Cauldron Exiled Spell", ZoneKind::Hand);
    resolve_with_object_choice(&mut w, selected);
    let exiled = exiled_with_name(&w, "Cauldron Exiled Spell");
    assert_eq!(
        w.engine
            .state
            .objects()
            .get(cauldron)
            .expect("cauldron")
            .counters[&crate::game::CHARGE_COUNTER],
        1.into()
    );
    w.move_object(first_island, ZoneKind::Graveyard, ObjectRole::ZoneCard);
    w.move_object(second_island, ZoneKind::Graveyard, ObjectRole::ZoneCard);

    w.finish_turn();
    w.finish_turn();
    enter_precombat_main(&mut w);
    assert!(matches!(
        w.act(A, activate(cauldron, 0)),
        MagicOutcome::Rejected(_)
    ));
    restore_cauldron_mana(&mut w, cauldron);

    assert!(
        !w.engine
            .state
            .objects()
            .get(cauldron)
            .expect("cauldron")
            .counters
            .contains_key(&crate::game::CHARGE_COUNTER)
    );
    let pool = &w.engine.player(A).expect("player").mana;
    assert_eq!(pool.len(), 2);
    assert!(pool.iter().all(|unit| {
        unit.kind == crate::state::ManaKind::Blue
            && unit.amount.get() == 1
            && unit.expires == crate::state::ManaExpiry::Step
    }));
    let requirements = [ManaRequirement::Colored(
        crate::state::Color::Blue,
        1.into(),
    )];
    let other = w.object("Other Blue Spell", ZoneKind::Hand);
    assert!(w.engine.subject_has_plan(
        A,
        crate::game::in_flight::InFlightSubject::Cast(exiled),
        &requirements,
    ));
    assert!(!w.engine.subject_has_plan(
        A,
        crate::game::in_flight::InFlightSubject::Cast(other),
        &requirements,
    ));
    let cast = w.act(A, MagicCommand::CastSpell { object: exiled });
    committed(&settle_payment(&mut w, cast));
    w.resolve();
    let pool = &w.engine.player(A).expect("player").mana;
    assert_eq!(pool.len(), 1);
    assert_eq!(pool[0].kind, crate::state::ManaKind::Blue);
    assert_eq!(pool[0].amount.get(), 1);
    assert!(!w.engine.subject_has_plan(
        A,
        crate::game::in_flight::InFlightSubject::Cast(other),
        &requirements,
    ));
    assert!(matches!(
        w.act(A, MagicCommand::CastSpell { object: other }),
        MagicOutcome::Rejected(CommandRejection::CannotPay)
    ));
    w.replay();
}

#[test]
fn successive_ice_cauldron_exiles_keep_both_cast_permissions() {
    let mut w = exile_witness(&[
        "Ice Cauldron",
        "Island",
        "Island",
        "Cauldron Exiled Spell",
        "Other Blue Spell",
    ]);
    let cauldron = w.permanent("Ice Cauldron");
    let first_island = w.permanent("Island");
    let second_island = w.permanent("Island");

    w.mana(first_island);
    activate_cauldron_for_x(&mut w, cauldron, 1);
    let first = w.object("Cauldron Exiled Spell", ZoneKind::Hand);
    resolve_with_object_choice(&mut w, first);
    let first = exiled_with_name(&w, "Cauldron Exiled Spell");

    w.finish_turn();
    w.finish_turn();
    enter_precombat_main(&mut w);
    restore_cauldron_mana(&mut w, cauldron);

    w.finish_turn();
    w.finish_turn();
    enter_precombat_main(&mut w);
    w.mana(second_island);
    activate_cauldron_for_x(&mut w, cauldron, 1);
    let second = w.object("Other Blue Spell", ZoneKind::Hand);
    resolve_with_object_choice(&mut w, second);
    let second = exiled_with_name(&w, "Other Blue Spell");

    assert!(crate::game::exile_play_permission::allows(
        &w.engine, A, first
    ));
    assert!(crate::game::exile_play_permission::allows(
        &w.engine, A, second
    ));
    w.replay();
}

#[test]
fn ice_cauldron_replaces_its_note_when_no_card_is_exiled() {
    let mut w = exile_witness(&[
        "Ice Cauldron",
        "Island",
        "Island",
        "Cauldron Exiled Spell",
        "Other Blue Spell",
    ]);
    let cauldron = w.permanent("Ice Cauldron");
    let first_island = w.permanent("Island");
    let second_island = w.permanent("Island");
    let other = w.object("Other Blue Spell", ZoneKind::Hand);
    w.move_object(other, ZoneKind::Graveyard, ObjectRole::ZoneCard);

    w.mana(first_island);
    activate_cauldron_for_x(&mut w, cauldron, 1);
    let selected = w.object("Cauldron Exiled Spell", ZoneKind::Hand);
    resolve_with_object_choice(&mut w, selected);
    let exiled = exiled_with_name(&w, "Cauldron Exiled Spell");
    w.stock_libraries();

    w.finish_turn();
    w.finish_turn();
    enter_precombat_main(&mut w);
    restore_cauldron_mana(&mut w, cauldron);
    assert_eq!(w.engine.player(A).expect("player").mana.len(), 1);
    assert_eq!(exiled_with_name(&w, "Cauldron Exiled Spell"), exiled);

    w.finish_turn();
    w.finish_turn();
    enter_precombat_main(&mut w);
    let hand = w.engine.location(ZoneKind::Hand, Some(A));
    let drawn_nonlands = w
        .engine
        .objects_in(hand)
        .iter()
        .copied()
        .filter(|object| {
            w.engine
                .card_definition(*object)
                .is_some_and(|definition| !w.engine.pack.is_land(definition))
        })
        .collect::<Vec<_>>();
    for object in drawn_nonlands {
        w.move_object(object, ZoneKind::Graveyard, ObjectRole::ZoneCard);
    }
    w.mana(first_island);
    w.mana(second_island);
    activate_cauldron_for_x(&mut w, cauldron, 2);
    w.resolve();
    w.move_object(first_island, ZoneKind::Graveyard, ObjectRole::ZoneCard);
    w.move_object(second_island, ZoneKind::Graveyard, ObjectRole::ZoneCard);
    let (card, notes) = crate::game::linked_exile_mana::latest_notes(
        w.engine.rules_query(),
        &crate::state::ObjectReference::Live(cauldron),
    )
    .expect("latest activation note");
    let card = card.expect("the prior card remains linked while still exiled");
    assert_eq!(
        crate::game::linked_exile_mana::current_exiled_card(w.engine.rules_query(), &card),
        Some(crate::state::ObjectReference::Live(exiled))
    );
    assert!(crate::game::exile_play_permission::allows(
        &w.engine, A, exiled
    ));
    assert_eq!(
        notes,
        [
            (crate::state::ManaKind::Blue, 1),
            (crate::state::ManaKind::Blue, 1),
        ]
    );
    let other = w.object("Other Blue Spell", ZoneKind::Graveyard);
    let other = w.move_object(other, ZoneKind::Hand, ObjectRole::ZoneCard);

    w.finish_turn();
    w.finish_turn();
    enter_precombat_main(&mut w);
    restore_cauldron_mana(&mut w, cauldron);
    let pool = &w.engine.player(A).expect("player").mana;
    assert_eq!(pool.len(), 2);
    assert!(
        pool.iter()
            .all(|unit| { unit.kind == crate::state::ManaKind::Blue && unit.amount.get() == 1 })
    );
    let requirements = [ManaRequirement::Colored(
        crate::state::Color::Blue,
        1.into(),
    )];
    assert!(w.engine.subject_has_plan(
        A,
        crate::game::in_flight::InFlightSubject::Cast(exiled),
        &requirements,
    ));
    assert!(!w.engine.subject_has_plan(
        A,
        crate::game::in_flight::InFlightSubject::Cast(other),
        &requirements,
    ));
    assert!(matches!(
        w.act(A, MagicCommand::CastSpell { object: other }),
        MagicOutcome::Rejected(CommandRejection::CannotPay)
    ));
    let cast = w.act(A, MagicCommand::CastSpell { object: exiled });
    committed(&settle_payment(&mut w, cast));
    w.resolve();
    w.replay();
}
