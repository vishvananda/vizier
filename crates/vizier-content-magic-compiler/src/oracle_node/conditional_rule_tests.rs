//! Rules of a static ability that hold only under a condition.

use crate::gather::Gather as _;
use vizier_content_magic::{
    AbilityDefinition, DefinitionCatalog, PermanentSetQuantifier, StaticLandPlayPermission,
    StaticOperation, StaticRestriction, UntapRestrictionSubject, decode_static_cost_modifier,
    decode_static_land_play_permission, decode_static_operations, decode_static_restriction,
};
use vizier_rules::Program;

use super::{CompilePath, NodeCapability};

fn source(type_line: &str, text: &str) -> crate::CardSource {
    super::tests::probe_source(type_line, text)
}

fn catalog(type_line: &str, text: &str) -> DefinitionCatalog {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source(type_line, text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
}

fn refusals(type_line: &str, text: &str) -> Vec<NodeCapability> {
    crate::OracleGrammarCompiler::shared()
        .unwrap()
        .audit_nodes(&source(type_line, text))
        .expect("readable faces")
        .iter()
        .flat_map(|audit| &audit.refusals)
        .map(|refusal| refusal.capability)
        .gather()
}

/// The one rule that a contribution with a guard program selects the source
/// for.
fn guarded_contribution(catalog: &DefinitionCatalog, text: &str) -> StaticOperation {
    let mut found = Vec::new();
    for ability in &catalog.abilities {
        for contribution in &ability.static_contributions {
            let condition = contribution.condition.as_ref().expect(text);
            let PermanentSetQuantifier::Program(program) = condition.quantifier else {
                panic!("{text}: {condition:?}");
            };
            assert!(!condition.negated, "{text}");
            // The loader and the engine read the same program on the ability.
            assert_eq!(ability.programs.condition, Some(program), "{text}");
            let rule = catalog.program(contribution.program).expect(text);
            found.extend(decode_static_operations(rule).expect(text));
        }
    }
    assert_eq!(found.len(), 1, "{text}: {found:?}");
    found.remove(0)
}

/// The rule of the one ability that keeps it behind its own guard program.
fn guarded_ability<'a>(catalog: &'a DefinitionCatalog, text: &str) -> &'a Program {
    let guarded: Vec<&AbilityDefinition> = catalog
        .abilities
        .iter()
        .filter(|ability| ability.programs.condition.is_some())
        .collect();
    let [ability] = guarded.as_slice() else {
        panic!("{text}: {} guarded abilities", guarded.len());
    };
    assert!(ability.static_contributions.is_empty(), "{text}");
    let [rule] = ability.programs.continuous.as_slice() else {
        panic!("{text}: {:?}", ability.programs.continuous);
    };
    catalog.program(*rule).expect(text)
}

#[test]
fn a_guarded_combat_rule_selects_its_source_under_one_program() {
    for (text, expected) in [
        (
            "This creature can't attack unless you control another artifact.",
            StaticOperation::CantAttack,
        ),
        (
            "This creature can't attack unless there are seven or more cards in your graveyard.",
            StaticOperation::CantAttack,
        ),
        (
            "This creature can't block unless you control another Minotaur.",
            StaticOperation::CantBlock,
        ),
        (
            "This creature attacks each combat if able unless you control another Ally.",
            StaticOperation::AttacksEachCombatIfAble,
        ),
    ] {
        let catalog = catalog("Creature", text);
        assert_eq!(guarded_contribution(&catalog, text), expected, "{text}");
    }
    for text in [
        "This creature can't be blocked as long as there are seven or more cards in your graveyard.",
        "This creature can't be blocked as long as you've drawn two or more cards this turn.",
    ] {
        let catalog = catalog("Creature", text);
        assert!(
            matches!(
                guarded_contribution(&catalog, text),
                StaticOperation::CantBeBlockedByBlockerPowerAtLeast { .. }
            ),
            "{text}"
        );
    }
}

#[test]
fn a_guarded_land_play_stays_on_its_ability() {
    let text = "As long as you control another Elf, you may play an additional land on each of your turns.";
    let catalog = catalog("Creature — Elf", text);
    assert!(matches!(
        decode_static_land_play_permission(guarded_ability(&catalog, text)),
        Ok(StaticLandPlayPermission::Additional(1))
    ));
}

#[test]
fn a_guarded_block_capacity_and_untap_rule_stay_on_their_abilities() {
    let text =
        "This creature can block an additional creature each combat as long as you're the monarch.";
    let monarch = catalog("Creature", text);
    assert!(matches!(
        decode_static_restriction(guarded_ability(&monarch, text)),
        Ok(StaticRestriction::AdditionalBlockCapacity { additional: 1 })
    ));
    let text = "This creature doesn't untap during your untap step if an opponent controls two or more creatures.";
    let untap = catalog("Creature", text);
    assert!(matches!(
        decode_static_restriction(guarded_ability(&untap, text)),
        Ok(StaticRestriction::DoesNotUntapDuringControllersUntapStep {
            subject: UntapRestrictionSubject::Source
        })
    ));
}

#[test]
fn a_guarded_cost_rule_stays_on_its_ability() {
    for text in [
        "Noncreature spells you cast cost {1} less to cast as long as there are three or more Lesson cards in your graveyard.",
        "During turns other than yours, spells you cast cost {1} less to cast.",
    ] {
        let catalog = catalog("Creature", text);
        assert!(
            decode_static_cost_modifier(guarded_ability(&catalog, text)).is_ok(),
            "{text}"
        );
    }
}

#[test]
fn a_guarded_damage_rule_stays_on_its_ability() {
    let text = "If you control a creature, damage that would reduce your life total to less than 1 reduces it to 1 instead.";
    let floor = catalog("Enchantment", text);
    assert!(matches!(
        decode_static_restriction(guarded_ability(&floor, text)),
        Ok(StaticRestriction::DamageInterception { .. })
    ));
}

#[test]
fn a_rule_whose_reader_asks_no_guard_is_refused_by_name() {
    {
        let (text, slot) = (
            "Players can't play lands as long as ten or more lands are on the battlefield.",
            "guarded land prohibition",
        );
        let refusals = refusals("Creature", text);
        assert!(
            refusals.contains(&NodeCapability::Engine(slot)),
            "{text}: {refusals:?}"
        );
    }
}

#[test]
fn a_condition_that_a_guard_cannot_ask_is_refused() {
    // No static ability has a defending player of its own.
    let text = "This creature can't block if defending player controls an untapped land.";
    let rules = crate::default_ruleset().unwrap();
    let (_, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source("Creature", text), &rules);
    assert!(result.is_err(), "{text}");
}
