//! Payments made by carrying out instructions, on printed cards.
use crate::gather::Gather as _;
use crate::oracle_node::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

#[test]
fn performed_face_down_zone_moves_feed_exclusion_by_membership() {
    for (type_line, text) in [
        (
            "Artifact",
            "Whenever you draw a card, exile the top card of your library face down.\nAt the beginning of your upkeep, you may exile all cards from your hand face down. If you do, put all other cards you own exiled with this artifact into your hand.",
        ),
        (
            "Enchantment",
            "When this enchantment enters, exile the top five cards of your library face down.\nAt the beginning of your upkeep, you may exile all cards from your hand face down. If you do, put all other cards you own exiled with this enchantment into your hand.\nAt the beginning of your end step, discard a card.\nWhen you lose control of this enchantment, put all cards exiled with this enchantment into their owner's graveyard.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn hidden_payment_membership_requires_the_same_performed_successors() {
    use super::paid;
    use oracle_ir_grammar::model::ir;
    use oracle_ir_grammar::model::ir::CostObjectView::{Inputs, Performed};
    use oracle_ir_grammar::model::ir::ObjectPhase::{After, Before};

    let mut scope = super::Scope::default();
    let set = scope.emitter.register(vizier_rules::ValueType::ObjectSet);
    scope.paid.insert(
        (7, 0),
        paid::Paid {
            before: Err("hidden hand"),
            after: Ok(paid::Side {
                set,
                facts: paid::Facts::Number,
            }),
            one: false,
            exiled: false,
            entered: false,
        },
    );
    let mut lowering = super::Lowering::default();
    let mut members = |result, part, view, phase| {
        let cards = ir::ObjectSet::CostObjects {
            payment: ir::PaymentRef::Resolution(ir::ResultId(result)),
            component: vec![part],
            view,
            phase,
        };
        assert!(paid::exiled(&scope, &cards).is_none());
        paid::acted(&mut lowering, &scope, &cards).and_then(Result::ok)
    };
    assert_eq!(members(7, 0, Performed, After), Some(set));
    assert_eq!(members(8, 0, Performed, After), None);
    assert_eq!(members(7, 1, Performed, After), None);
    assert_eq!(members(7, 0, Inputs, After), None);
    assert_eq!(members(7, 0, Performed, Before), None);
}

#[test]
fn an_accepted_payment_gates_its_consequence() {
    for (type_line, text) in [
        (
            "Creature — Beast",
            "Whenever this creature becomes blocked, you may have it deal damage equal to its power to target creature. If you do, this creature assigns no combat damage this turn.",
        ),
        (
            "Creature — Elf Scout Ranger Ally",
            "Whenever this creature or another Ally you control enters, you may create a 2/2 green Wolf creature token. If you do, put a +1/+1 counter on this creature.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn another_player_can_pay_to_stop_the_effect() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Destroy target nonbasic land unless its controller has Node Probe deal 6 damage to them.",
        ),
        (
            "Instant",
            "Target opponent may have Node Probe deal 4 damage to them. If that player doesn't, you draw three cards.",
        ),
        (
            "Instant",
            "Node Probe deals 3 damage to target creature unless that creature's controller has Node Probe deal 5 damage to them.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn a_sacrifice_pays_only_from_what_the_payer_controls() {
    for (type_line, text) in [
        (
            "Sorcery",
            "You may sacrifice two Foods. If you do, create a 7/7 green Giant creature token. Otherwise, create three Food tokens.",
        ),
        (
            "Creature — Demon",
            "At the beginning of your end step, target opponent may sacrifice two nonland, nontoken permanents of their choice. If they don't, you draw two cards.",
        ),
        (
            "Enchantment",
            "At the beginning of each opponent's upkeep, Node Probe deals 2 damage to that player unless they sacrifice a creature of their choice.",
        ),
        (
            "Sorcery",
            "Target opponent sacrifices a green or white creature of their choice. If that player does, they lose 2 life.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn a_named_permanent_is_sacrificed_without_a_choice() {
    for (type_line, text) in [
        (
            "Enchantment",
            "When a creature you control dies, sacrifice this enchantment. If you do, create four 1/1 colorless Spirit creature tokens.",
        ),
        (
            "Legendary Snow Enchantment",
            "At the beginning of your upkeep, if you control ten or more snow permanents, sacrifice Node Probe. If you do, create Marit Lage, a legendary 20/20 black Avatar creature token with flying and indestructible.",
        ),
        (
            "Artifact",
            "When this artifact has three or more plague counters on it, sacrifice it. If you do, destroy all nonland permanents.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn a_payer_taps_or_moves_the_named_number_of_objects() {
    for (type_line, text) in [
        (
            "Creature — Merfolk Citizen",
            "Whenever this creature attacks, you may tap an untapped creature you control. If you do, draw a card.",
        ),
        (
            "Creature — Cat",
            "When this creature enters, you may return another creature you control to its owner's hand. If you do, put a +1/+1 counter on this creature.",
        ),
        (
            "Creature — Human Warrior",
            "Whenever this creature enters, you may exile target creature card from a graveyard. If you do, you gain 1 life.",
        ),
        (
            "Creature — Cleric",
            "When this creature enters, you may return another target nonland permanent you control to its owner's hand. If you do, you gain 2 life.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn a_recorded_payment_reference_names_only_its_result_and_unqualified_object() {
    use oracle_ir_grammar::model::ir;

    let program = |id, by| -> ir::Program {
        serde_json::from_value(serde_json::json!({
            "instructions": [{"kind":"Effect", "args": {
                "result": u32::MAX,
                "operation": {"kind":"PutCounters", "args": {"placements": [{
                    "amount": {"kind":"ObjectProperty", "args": {
                        "object": {"kind":"Recorded", "args": {"result":id, "by":by}},
                        "property":"Power", "information":"CurrentOrLastKnown"
                    }},
                    "kind":{"PowerToughness":[1,1]},
                    "recipients":{"kind":"Objects", "args": {
                        "kind":"One", "args":{"kind":"Source"}
                    }},
                    "selection":null
                }]}}
            }}]
        }))
        .unwrap()
    };
    let unqualified = program(7, serde_json::Value::Null);
    assert!(super::paid::recorded_by(&unqualified, 7));
    assert!(!super::paid::recorded_by(&unqualified, 8));
    let qualified = program(7, serde_json::json!({"kind":"AbilityController"}));
    assert!(!super::paid::recorded_by(&qualified, 7));
}

#[test]
fn returned_payment_object_supplies_its_last_known_power() {
    let text = "Vigilance\nAt the beginning of your end step, you may return another creature you control to its owner's hand, then put a number of +1/+1 counters equal to that creature's power on this creature.";
    assert_eq!(
        refusals("Creature — Ogre Citizen", text),
        Vec::<String>::new()
    );
}

#[test]
fn a_missing_departure_receipt_cannot_supply_a_recorded_payment_object() {
    use oracle_ir_grammar::model::ir;

    let object = ir::ObjectRef::Recorded {
        result: ir::ResultId(7),
        by: None,
    };
    let mut lowering = super::Lowering::default();
    let scope = super::Scope::default();
    assert!(super::paid::recorded_one(&mut lowering, &scope, &object, 7).is_err());
}

#[test]
fn a_paid_exile_takes_one_of_each_set_or_the_whole_public_set() {
    for (type_line, text) in [
        (
            "Enchantment — Saga",
            "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — Create a 1/1 white Human creature token with ward {2} and a 4/4 white Alien Rhino creature token.\nII — Investigate.\nIII — You may exile a Human you control and an artifact you control. If you do, search your library for a Doctor card, put it onto the battlefield, then shuffle.",
        ),
        (
            "Enchantment — Saga",
            "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after IV.)\nI, II, III — Exile cards from the top of your library until you exile a legendary card. You may play that card for as long as this Saga remains on the battlefield. Put the rest of those exiled cards on the bottom of your library in a random order.\nIV — Choose up to three Doctors. You may exile all other creatures. If you do, this Saga deals 13 damage to you.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn one_paid_sacrifice_names_its_new_card() {
    for (type_line, text) in [
        (
            "Artifact",
            "If a source an opponent controls would deal damage to you, prevent 1 of that damage.\n{2}, {T}, Sacrifice this artifact: You may sacrifice a creature. If you do, return that card to the battlefield under its owner's control with three +1/+1 counters on it and you become the monarch.",
        ),
        (
            "Sorcery",
            "You may sacrifice a Klingon or Warrior. If you do, return all other Klingon and Warrior creature cards from your graveyard to the battlefield.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn the_test_for_suspend_joins_the_gain() {
    let exile = "Exile target creature and put two time counters on it.";
    let accepted = format!("{exile} If it doesn't have suspend, it gains suspend.");
    assert_eq!(refusals("Instant", &accepted), Vec::<String>::new());
}

#[test]
fn one_counter_removal_names_permanents_and_suspended_cards() {
    let pays = |object: &str| {
        refusals(
            "Creature — Elemental",
            &format!(
                "{{1}}, Remove a time counter from {object}: This creature gets +2/+0 until end of turn."
            ),
        )
    };
    let none = Vec::<String>::new();
    assert_eq!(
        pays("a permanent you control or suspended card you own"),
        none
    );
    // A payment of two kinds admits every permanent that you control.
    assert_ne!(
        pays("a creature you control or suspended card you own"),
        none
    );
}
