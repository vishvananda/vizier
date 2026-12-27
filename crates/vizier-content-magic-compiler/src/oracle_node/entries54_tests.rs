//! Accepted readings and near misses of replaced keyword actions.
use super::{CompilePath, tests::probe_source};

fn compiles(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(type_line, text);
    let (path, result) = grammar.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|refusal| format!("{refusal:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

/// Rule 614.1a. Only an action of any creature of yours has a body in its
/// place.
#[test]
fn a_replaced_action_is_of_your_creatures() {
    for text in [
        "If a creature you control would explore, instead it explores, then it explores again.",
        "If a creature you control would explore, instead you scry 1, then that creature \
         explores.",
        "If a creature you control would connive, instead you draw a card, then that creature \
         connives.",
    ] {
        compiles("Enchantment", text).unwrap();
    }
    let tribe = "If a Merfolk you control would explore, instead you scry 1, then that \
                 creature explores.";
    let refusal = compiles("Enchantment", tribe).unwrap_err();
    assert!(refusal.contains("but of your creatures"), "{refusal}");
}

/// "Proliferate twice" is read for your proliferation.
#[test]
fn a_repeated_proliferation_is_read() {
    let text = "If you would proliferate, proliferate twice instead.";
    compiles("Enchantment", text).unwrap();
}

/// A counted number is read at entry and again for the turn face up.
#[test]
fn a_counted_number_is_read_for_entry_and_face_up() {
    let text = "As this creature enters or is turned face up, put X +1/+1 counters on it, where X is the \
                number of other creatures you control.";
    compiles("Creature — Centaur", text).unwrap();
}

/// Rules 614.1e and 708.11. The host that is chosen as the Aura is turned face
/// up is a creature; another kind of host is not read.
#[test]
fn a_host_chosen_as_an_aura_turns_face_up_is_a_creature() {
    let text = "As this Aura is turned face up, you may attach it to a creature.";
    compiles("Enchantment — Aura", text).unwrap();
    let text = "As this Aura is turned face up, you may attach it to a land.";
    let refusal = compiles("Enchantment — Aura", text).unwrap_err();
    assert!(refusal.contains("turns face up"), "{refusal}");
}
