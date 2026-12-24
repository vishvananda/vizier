//! How an object arrives on the battlefield.
use oracle_ir_grammar::model::ir;

use super::NodeCapability;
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

fn refuses(type_line: &str, text: &str) {
    let rows = audit(type_line, text);
    assert!(
        rows.iter().any(|row| row.lowered.is_none()),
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
fn an_arrival_that_needs_more_than_its_host_refuses() {
    // The cursor stages no group that enters with counters. No card prints
    // this group move, so the test builds it.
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
    let mut lowering = Lowering::default();
    assert!(
        super::movement::lower_set_or_object(
            &mut lowering,
            &mut Scope::default(),
            &objects,
            &destination
        )
        .is_err()
    );
    let refusals = lowering.into_refusals();
    assert!(
        refusals.iter().any(|refusal| refusal.capability
            == NodeCapability::Engine("entry questions in a countered group entry")),
        "{refusals:?}"
    );
    // The choice of an entry copy still has no Aura host.
    refuses(
        "Creature \u{2014} Shapeshifter",
        "You may have this creature enter as a copy of any nonland permanent on the battlefield.",
    );
}

/// Rule 400.7d. The card still has the record of its cast when its entry
/// condition is read.
#[test]
fn an_entry_condition_reads_how_the_card_was_cast() {
    for text in [
        "This creature enters with two -1/-1 counters on it if you cast it from your hand.",
        "This creature enters with three +1/+1 counters on it if you didn't cast it from your hand.",
    ] {
        lowers("Creature \u{2014} Spirit", text);
    }
    // The value of X of the spell is not a fact of the cast record.
    refuses(
        "Creature \u{2014} Hydra",
        "This creature enters with X +1/+1 counters on it. If X is 5 or more, it enters with an additional X +1/+1 counters on it.",
    );
}
