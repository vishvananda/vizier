//! How an object arrives on the battlefield.
use oracle_ir_grammar::model::ir;

use super::bindings::Scope;
use super::context::Lowering;
use super::tests::audit;

fn lowers(type_line: &str, text: &str) {
    let rows = audit(type_line, text);
    assert!(
        !rows.is_empty() && rows.iter().all(|row| row.lowered.is_some()),
        "{text}: {rows:?}"
    );
}

/// The engine asks for the host of each Aura that enters without being cast
/// (rule 303.4f): from a single move, a group move and a token copy.
#[test]
fn an_arrival_that_can_be_an_aura_lowers() {
    for text in [
        "Return target permanent card from your graveyard to the battlefield.",
        "Return all enchantment cards from your graveyard to the battlefield.",
        "Return all artifact and enchantment cards from all graveyards to the battlefield under their owners' control.",
        "Create a token that's a copy of target permanent.",
        "For each token you control, create a token that's a copy of that permanent.",
    ] {
        lowers("Sorcery", text);
    }
}

#[test]
fn an_ability_returns_a_group_with_counters() {
    // No card prints this group move, so the test builds it.
    let objects: ir::ObjectSet = serde_json::from_value(serde_json::json!({
        "kind":"Zone","args":{
            "scope":{"Players":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"zone":"Graveyard"}},
            "kind":"Card","filter":{"kind":"CardType","args":"Enchantment"}
        }
    }))
    .expect("object set");
    let destination: ir::MovementDestination = serde_json::from_value(serde_json::json!({
        "Battlefield":{
            "controller":{"Player":{"kind":"AbilityController"}},
            "arrival":{"controller":null,"tapped":false,"states":[],
                "counters":[[{"PowerToughness":[1,1]},{"kind":"Constant","args":1}]]}
        }
    }))
    .expect("destination");
    super::movement::lower_set_or_object(
        &mut Lowering::default(),
        &mut Scope::default(),
        &objects,
        &destination,
    )
    .expect("countered group of an ability");
}

/// Rule 400.7d. The card still has the record of its cast when its entry
/// condition is read.
#[test]
fn an_entry_condition_reads_how_the_card_was_cast() {
    for text in [
        "This creature enters with two -1/-1 counters on it if you cast it from your hand.",
        "This creature enters with three +1/+1 counters on it if you didn't cast it from your hand.",
        // The value of X of the spell that became the permanent.
        "This creature enters with X +1/+1 counters on it. If X is 5 or more, it enters with an additional X +1/+1 counters on it.",
    ] {
        lowers("Creature \u{2014} Spirit", text);
    }
}

/// A condition that reads the source stands beside the card that the event
/// made: "that player" is the owner of the card (rule 603.4).
#[test]
fn a_condition_on_the_source_keeps_the_card_of_the_event() {
    lowers(
        "Enchantment",
        "Whenever a card is put into an opponent's graveyard from anywhere, if this enchantment has three or more quest counters on it, you may have that player lose 2 life. If you do, you gain 2 life.",
    );
}

/// "When you do, if it has ...": the clause of a reflexive ability reads the
/// source of the ability that creates it (rules 603.4 and 603.12).
#[test]
fn a_reflexive_clause_reads_the_source() {
    lowers(
        "Enchantment",
        "At the beginning of your upkeep, put a quest counter on this enchantment. When you do, if it has four or more quest counters on it, draw a card.",
    );
}
