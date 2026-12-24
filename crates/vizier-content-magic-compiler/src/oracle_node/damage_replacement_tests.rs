//! Static changes of damage before it is dealt (rules 614.1a and 615.1), and
//! the near misses that stay refused.

use super::CompilePath;
use super::tests::probe_source;
use vizier_content_magic::{DamageRuleInput, StaticDamageRule, StaticRestriction};
use vizier_rules::{
    DamageChange, DamageParty, DamageSourceKind, ObjectPredicate, PreventedDamage, ProtectedPlayers,
};

fn card_source(type_line: &str, text: &str) -> crate::CardSource {
    let mut source = probe_source(type_line, text);
    if type_line.contains("Creature") {
        source.power = Some("2".to_owned());
        source.toughness = Some("2".to_owned());
    }
    source
}

/// The typed damage rules of a card that compiles.
fn rules(type_line: &str, text: &str) -> Vec<StaticDamageRule> {
    let source = card_source(type_line, text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap_or_else(|error| {
        panic!("{text}: {error:?} {:?}", compiler.audit_nodes(&source));
    });
    let rules = card
        .abilities
        .iter()
        .filter_map(
            |ability| match crate::decode_static_restriction(&ability.program) {
                Ok(StaticRestriction::DamageRule(rule)) => Some(*rule),
                Ok(_) | Err(_) => None,
            },
        )
        .collect();
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    rules
}

fn rule(type_line: &str, text: &str) -> StaticDamageRule {
    let mut found = rules(type_line, text);
    assert_eq!(found.len(), 1, "{text}: {found:?}");
    found.remove(0)
}

fn refused(type_line: &str, text: &str) {
    let source = card_source(type_line, text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (_, card) = compiler.compile_with_path(&source, &ruleset);
    assert!(card.is_err(), "{text}");
}

fn described(party: &DamageParty<DamageRuleInput>) -> (&ObjectPredicate, &[DamageRuleInput]) {
    let DamageParty::Described { predicate, inputs } = party else {
        panic!("not a described set: {party:?}");
    };
    (predicate, inputs)
}

#[test]
fn a_source_filter_and_an_addition_lower_by_themselves() {
    let rule = rule(
        "Creature — Dwarf",
        "If a red source you control would deal damage to an opponent or a permanent an opponent controls, it deals that much damage plus 2 instead.",
    );
    assert_eq!(rule.change, DamageChange::Add(2));
    let [event] = rule.events.as_slice() else {
        panic!("{rule:?}");
    };
    assert_eq!(event.damage, PreventedDamage::All);
    assert_eq!(event.players, ProtectedPlayers::Opponents);
    let (_, inputs) = described(&event.source);
    assert_eq!(inputs, [DamageRuleInput::Controller]);
    let (objects, inputs) = described(event.objects.as_ref().expect("permanents"));
    assert_eq!(*objects, ObjectPredicate::ControlledByOpponentOf(0));
    assert_eq!(inputs, [DamageRuleInput::Controller]);
}

#[test]
fn each_change_of_the_amount_has_its_own_value() {
    for (text, change) in [
        (
            "If a source would deal damage to a permanent or player, it deals double that damage to that permanent or player instead.",
            DamageChange::Multiply(2),
        ),
        (
            "If a source would deal damage to you, prevent 1 of that damage.",
            DamageChange::Prevent(1),
        ),
        (
            "If a source would deal damage to another creature you control, prevent all but 1 of that damage.",
            DamageChange::PreventAllBut(1),
        ),
        (
            "If a source would deal damage to you or a permanent you control, prevent half that damage, rounded up.",
            DamageChange::PreventHalfRoundedUp,
        ),
        (
            "If a source would deal damage to a permanent or player, it deals half that damage, rounded down, to that permanent or player instead.",
            DamageChange::HalveRoundedDown,
        ),
    ] {
        assert_eq!(rule("Enchantment", text).change, change, "{text}");
    }
}

#[test]
fn the_kind_and_the_recipient_are_operands() {
    let noncombat = rule(
        "Enchantment",
        "Prevent all noncombat damage that would be dealt to creatures you control.",
    );
    assert_eq!(noncombat.change, DamageChange::PreventAll);
    let [event] = noncombat.events.as_slice() else {
        panic!("{noncombat:?}");
    };
    assert_eq!(event.damage, PreventedDamage::Noncombat);
    assert_eq!(event.players, ProtectedPlayers::None);
    assert!(matches!(event.source, DamageParty::Any));
    assert_eq!(event.source_kind, DamageSourceKind::Any);
}

#[test]
fn the_equipped_creature_is_the_host_of_the_source() {
    let found = rule(
        "Artifact — Equipment",
        "If equipped creature would deal combat damage, it deals double that damage instead.\nEquip {2}",
    );
    let [event] = found.events.as_slice() else {
        panic!("{found:?}");
    };
    assert_eq!(event.damage, PreventedDamage::Combat);
    assert!(matches!(event.source, DamageParty::Host));
}

#[test]
fn damage_to_and_by_one_creature_is_either_of_two_events() {
    let found = rule(
        "Creature — Wall",
        "Prevent all combat damage that would be dealt to and dealt by this creature.",
    );
    assert_eq!(found.change, DamageChange::PreventAll);
    assert_eq!(found.events.len(), 2, "{found:?}");
}

#[test]
fn operands_that_the_rule_cannot_state_are_refused() {
    for (type_line, text) in [
        // The amount is computed as the damage would be dealt.
        (
            "Creature — Human",
            "If a source you control would deal damage to a permanent or player, it deals that much damage plus X to that permanent or player instead, where X is this creature's power.",
        ),
        // The source and the recipient are compared with each other.
        (
            "Enchantment",
            "Prevent all damage that would be dealt to a creature by another creature if they share a color.",
        ),
    ] {
        refused(type_line, text);
    }
}
