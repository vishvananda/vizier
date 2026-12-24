//! Replacement events, conditional entry counters, described prevention and
//! coin outcome bodies: one accepted reading and its near misses.

use super::NodeCapability;
use crate::CardSource;
use crate::gather::Gather as _;
use vizier_rules::{DamageSideForm, ObjectPredicate, Operation};

fn probe(type_line: &str, text: &str) -> CardSource {
    let mut source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f102",
        "name": "Replacement Body Probe",
        "layout": "normal",
        "mana_cost": "{1}",
        "type_line": type_line,
        "oracle_text": text,
        "keywords": [],
    }))
    .expect("card source");
    if type_line.contains("Creature") {
        source.power = Some("1".to_owned());
        source.toughness = Some("1".to_owned());
    }
    source
}

fn compiles(type_line: &str, text: &str) {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    compiler
        .compile(&probe(type_line, text), &ruleset)
        .unwrap_or_else(|error| panic!("{text}: {error:?}"));
}

fn refuses(type_line: &str, text: &str, capability: NodeCapability) {
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let audits = compiler
        .audit_nodes(&probe(type_line, text))
        .unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let refusals: Vec<_> = audits
        .iter()
        .flat_map(|audit| &audit.refusals)
        .map(|refusal| refusal.capability)
        .gather();
    assert!(refusals.contains(&capability), "{text}: {refusals:?}");
}

/// The life gain of an opponent has an owner now; `event_programs_tests` holds
/// its program and its near misses.
#[test]
fn a_replaced_event_without_an_owner_names_its_engine_gap() {
    compiles(
        "Enchantment",
        "If an effect would create one or more tokens under your control, it creates twice that many of those tokens instead.",
    );
    refuses(
        "Enchantment",
        "If you would proliferate, proliferate twice instead.",
        NodeCapability::Engine("no replacement of proliferating"),
    );
}

#[test]
fn a_state_condition_gates_entry_counters() {
    compiles(
        "Creature — Bear",
        "This creature enters with a +1/+1 counter on it if an opponent lost life this turn.",
    );
    compiles(
        "Creature — Bear",
        "This creature enters with a +1/+1 counter on it if you control a permanent with mana value 4 or greater.",
    );
    // "Another" names the entering permanent, which has no verified read.
    refuses(
        "Creature — Bear",
        "This creature enters with two -1/-1 counters on it unless you've cast another red spell this turn.",
        NodeCapability::Engine("an entry condition cannot read the entering permanent"),
    );
}

#[test]
fn described_sources_prevent_damage_to_described_players() {
    compiles(
        "Instant",
        "Prevent all damage that creatures would deal to players this turn.",
    );
    compiles(
        "Instant",
        "Prevent all damage that would be dealt this turn by non-Human sources.",
    );
    // The stored effect names the program of its mode, so it can hold a
    // described set.
    compiles(
        "Instant",
        "Choose one —\n• Prevent all damage that black sources and red sources would deal this turn.\n• Draw a card.",
    );
}

/// "Black sources and red sources" is one set of the sources of either color,
/// which one effect reads again when damage would be dealt (rules 609.7b and
/// 615.1).
#[test]
fn sources_of_two_colors_are_one_described_set() {
    let text = "Prevent all damage that black sources and red sources would deal this turn.";
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .compile(&probe("Instant", text), &ruleset)
        .unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let program = &card.abilities[0].program;
    let effects = super::replacements_tests::damage_effects(program);
    let [(values, _)] = effects.as_slice() else {
        panic!("{program:?}");
    };
    // The sources, the recipients and the destination of the effect.
    assert_eq!(
        values[8..11],
        [
            Some(DamageSideForm::Described.tag()),
            Some(DamageSideForm::Any.tag()),
            Some(DamageSideForm::Any.tag())
        ]
    );
    let predicates: Vec<_> = program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::SelectMatching { predicate, .. } = operation {
                Some(predicate.clone())
            } else {
                None
            }
        })
        .gather();
    // Black and red, as color bits.
    assert_eq!(
        predicates,
        [ObjectPredicate::Any(vec![
            ObjectPredicate::Colors(4),
            ObjectPredicate::Colors(8)
        ])]
    );
}

#[test]
fn coin_outcomes_use_the_ordinary_owners() {
    compiles(
        "Creature — Fish",
        "{R}: Flip a coin. If you win the flip, return this creature to its owner's hand. If you lose the flip, sacrifice this creature.",
    );
    // The source's untap beside a target has the ordinary owner.
    compiles(
        "Creature — Goblin Artificer",
        "{R}, {T}: Flip a coin. If you win the flip, destroy target artifact and untap this creature. If you lose the flip, sacrifice this creature.",
    );
    // A chosen sacrifice pauses, which an outcome cannot do.
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let ruleset = crate::default_ruleset().expect("ruleset");
    let chosen = "{R}: Flip a coin. If you lose the flip, sacrifice a land.";
    assert!(
        compiler
            .compile(&probe("Creature — Fish", chosen), &ruleset)
            .is_err()
    );
}
