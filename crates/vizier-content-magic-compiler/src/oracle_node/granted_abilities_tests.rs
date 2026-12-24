//! A static or resolving effect gives an object a whole ability, which the
//! owner of the printed ability lowers.

use super::CompilePath;
use crate::OracleGrammarCompiler;

fn card(type_line: &str, text: &str) -> crate::CardSource {
    let creature = type_line.starts_with("Creature");
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f0b1",
        "name": "Grant Probe",
        "layout": "normal",
        "mana_cost": "{2}",
        "type_line": type_line,
        "oracle_text": text,
        "power": creature.then_some("2"),
        "toughness": creature.then_some("2"),
        "keywords": [],
    }))
    .expect("card source")
}

/// Compiles on the node path and admits the card to a catalog.
fn accept(type_line: &str, text: &str) -> crate::CompiledCard {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&card(type_line, text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let node = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    node
}

fn refuses(type_line: &str, text: &str) {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let (_, result) = compiler.compile_with_path(&card(type_line, text), &rules);
    assert!(result.is_err(), "{text} must refuse");
}

fn triggers(card: &crate::CompiledCard) -> Vec<&crate::TriggerEventKind> {
    card.abilities
        .iter()
        .filter(|ability| !ability.intrinsic)
        .filter_map(|ability| ability.spec.trigger.as_ref())
        .map(|trigger| &trigger.event)
        .collect()
}

/// The predicate of a zone selection names a subtype that only it prints.
#[test]
fn a_zone_grant_registers_the_subtypes_of_its_predicate() {
    accept(
        "Creature — Human",
        "Each historic card in your hand has cycling {2}{W}.",
    );
}

/// "With its [cost] kicker" gives the counters and the keyword only for that
/// cost (rule 702.33e).
#[test]
fn each_kicker_cost_gives_its_counters_and_keyword() {
    accept(
        "Creature — Volver",
        "Kicker {1}{R} and/or {G}\n\
         If this creature was kicked with its {1}{R} kicker, it enters with two +1/+1 counters \
         on it and with first strike.\n\
         If this creature was kicked with its {G} kicker, it enters with a +1/+1 counter on it \
         and with trample.",
    );
}

#[test]
fn a_group_gains_the_trigger_of_a_keyword() {
    use crate::TriggerEventKind as Event;
    for (text, event) in [
        (
            "Creatures you control have exalted.",
            Event::AttackersDeclared,
        ),
        (
            "Other creatures you control have persist.",
            Event::ZoneChange,
        ),
        ("Creatures you control have ward {1}.", Event::BecomesTarget),
        (
            "Creatures you control have afflict 2.",
            Event::BecomesBlocked,
        ),
    ] {
        assert_eq!(triggers(&accept("Enchantment", text)), [&event], "{text}");
    }
}

#[test]
fn a_keyword_with_a_delayed_ability_links_it_to_its_companion() {
    let card = accept("Enchantment", "Creatures you control have myriad.");
    let companions = card
        .abilities
        .iter()
        .filter(|ability| !ability.intrinsic)
        .collect::<Vec<_>>();
    let [companion, delayed] = companions.as_slice() else {
        panic!("companion and its delayed ability: {companions:?}");
    };
    let (companion, delayed) = (companion.link.unwrap(), delayed.link.unwrap());
    assert_eq!(companion.role, crate::AbilityLinkRole::LinkedReference);
    assert_eq!(delayed.role, crate::AbilityLinkRole::Pair);
    assert_eq!(companion.group, delayed.group);
}

#[test]
fn a_condition_guards_the_ability_a_source_gives_itself() {
    let card = accept(
        "Creature — Wizard",
        "As long as there are seven or more cards in your graveyard, this creature has \"{T}: Draw a card.\"",
    );
    let grant = card
        .abilities
        .iter()
        .find(|ability| ability.intrinsic)
        .unwrap();
    assert!(grant.static_condition.is_some());
    assert_eq!(
        grant.static_selector.as_ref().unwrap().object_relation,
        crate::StaticObjectRelation::Source
    );
    assert!(
        card.abilities
            .iter()
            .any(|ability| !ability.intrinsic && ability.spec.activation.is_some())
    );
}

#[test]
fn a_resolving_effect_gives_the_trigger_of_a_keyword() {
    for text in [
        "Target creature gains persist until end of turn.",
        "Target creature gains undying until end of turn.",
        "Creatures you control gain afterlife 1 until end of turn.",
    ] {
        assert_eq!(
            triggers(&accept("Instant", text)),
            [&crate::TriggerEventKind::ZoneChange],
            "{text}"
        );
    }
}

/// The granted trigger keeps its delayed exile as a linked ability.
#[test]
fn a_resolving_effect_gives_myriad() {
    let card = accept("Instant", "Target creature gains myriad until end of turn.");
    assert!(triggers(&card).contains(&&crate::TriggerEventKind::AttackersDeclared));
}

/// The condition counts cards in a graveyard, which no layer changes. So the
/// color of layer 5 and the ability of layer 6 share it (rule 613.1).
#[test]
fn a_condition_guards_a_color_with_the_ability_a_source_gives_itself() {
    use vizier_content_magic::StaticOperation;
    let card = accept(
        "Creature \u{2014} Wizard",
        "As long as there are seven or more cards in your graveyard, this creature is black and has \"{T}: Draw a card.\"",
    );
    let mut operations = Vec::new();
    for ability in card.abilities.iter().filter(|ability| ability.intrinsic) {
        assert!(ability.static_condition.is_some());
        assert_eq!(
            ability.static_selector.as_ref().unwrap().object_relation,
            crate::StaticObjectRelation::Source
        );
        operations
            .extend(vizier_content_magic::decode_static_operations(&ability.program).unwrap());
    }
    assert!(
        operations.contains(&StaticOperation::SetColorSet(
            crate::ManaColor::Black.runtime_bit()
        )),
        "{operations:?}"
    );
    let companion = card
        .abilities
        .iter()
        .find(|ability| !ability.intrinsic)
        .unwrap();
    assert!(companion.spec.activation.is_some());
    assert!(
        operations.iter().any(|operation| matches!(
            operation,
            StaticOperation::GrantAbility { ordinal, .. } if *ordinal == companion.ordinal
        )),
        "{operations:?}"
    );
}

/// An exert is one choice for each creature, so a grant of an exert trigger
/// cannot trigger once for each instance.
#[test]
fn a_granted_exert_trigger_is_refused() {
    refuses(
        "Enchantment",
        "Creatures you control have \"You may exert this creature as it attacks. When you do, draw a card.\"",
    );
}

/// Rule 613.8a: the engine orders a color change after what its condition
/// reads.
#[test]
fn a_colored_condition_is_granted() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let text = "As long as you control a black permanent, this creature is black and has \"{T}: Draw a card.\"";
    let (_, result) = compiler.compile_with_path(&card("Creature — Wizard", text), &rules);
    assert!(result.is_ok(), "{text}: {result:?}");
}
