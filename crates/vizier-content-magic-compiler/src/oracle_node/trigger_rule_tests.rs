//! Rules about how often abilities trigger (rules 603.2 and 603.2d).

use vizier_content_magic::{
    DefinitionCatalog, TriggerCauseEvent, TriggerRuleDefinition, TriggerRuleEffect,
};

use super::CompilePath;

fn compile(text: &str) -> Result<crate::CompiledCard, String> {
    let source = super::tests::probe_source("Creature", text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|error| format!("{error:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

fn catalog(text: &str) -> DefinitionCatalog {
    let card = compile(text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    catalog
}

fn rules(text: &str) -> Vec<TriggerRuleDefinition> {
    catalog(text)
        .abilities
        .iter()
        .filter_map(|ability| ability.trigger_rule.as_deref().cloned())
        .collect()
}

#[test]
fn an_entry_that_causes_a_trigger_adds_a_time() {
    let rules = rules(
        "If an artifact or creature entering causes a triggered ability of a permanent you control to trigger, that ability triggers an additional time.",
    );
    let [rule] = rules.as_slice() else {
        panic!("{rules:?}");
    };
    assert_eq!(rule.effect, TriggerRuleEffect::AdditionalTime);
    assert!(rule.abilities.is_some());
    let cause = rule.cause.as_ref().expect("a cause");
    assert_eq!(cause.event, TriggerCauseEvent::Enters);
    assert!(cause.object.is_some());
}

#[test]
fn a_death_an_attack_and_a_draw_are_causes() {
    for (text, event) in [
        (
            "If a player drawing a card causes a triggered ability of a permanent you control to trigger, that ability triggers an additional time.",
            TriggerCauseEvent::Draws,
        ),
        (
            "If a creature dying causes a triggered ability of a permanent you control to trigger, that ability triggers an additional time.",
            TriggerCauseEvent::Dies,
        ),
        (
            "If a creature attacking causes a triggered ability of a permanent you control to trigger, that ability triggers an additional time.",
            TriggerCauseEvent::Attacks,
        ),
        (
            "If a creature you control attacking causes a triggered ability of a permanent you control to trigger, that ability triggers an additional time.",
            TriggerCauseEvent::Attacks,
        ),
    ] {
        let rules = rules(text);
        let [rule] = rules.as_slice() else {
            panic!("{text}: {rules:?}");
        };
        assert_eq!(rule.cause.as_ref().map(|cause| cause.event), Some(event));
    }
}

#[test]
fn a_rule_about_the_ability_alone_has_no_cause() {
    for text in [
        "If a triggered ability of a legendary creature you control triggers, that ability triggers an additional time.",
        "If a triggered ability of another Elemental you control triggers, it triggers an additional time.",
        "If a triggered ability of a creature you control with power 2 or less triggers, that ability triggers an additional time.",
    ] {
        let rules = rules(text);
        let [rule] = rules.as_slice() else {
            panic!("{text}: {rules:?}");
        };
        assert!(rule.cause.is_none(), "{text}");
        assert!(rule.abilities.is_some(), "{text}");
        assert_eq!(rule.effect, TriggerRuleEffect::AdditionalTime, "{text}");
    }
}

#[test]
fn a_prohibition_speaks_of_every_ability() {
    let rules = rules("Creatures entering don't cause abilities to trigger.");
    let [rule] = rules.as_slice() else {
        panic!("{rules:?}");
    };
    assert_eq!(rule.effect, TriggerRuleEffect::DoesNotTrigger);
    assert!(rule.abilities.is_none());
    assert_eq!(
        rule.cause.as_ref().map(|cause| cause.event),
        Some(TriggerCauseEvent::Enters)
    );
}

#[test]
fn entering_and_dying_are_two_prohibitions() {
    let rules = rules("Creatures entering or dying don't cause abilities to trigger.");
    let mut events = rules
        .iter()
        .map(|rule| {
            assert_eq!(rule.effect, TriggerRuleEffect::DoesNotTrigger);
            rule.cause.as_ref().expect("a cause").event
        })
        .collect::<Vec<_>>();
    events.sort_by_key(|event| *event == TriggerCauseEvent::Dies);
    assert_eq!(events, [TriggerCauseEvent::Enters, TriggerCauseEvent::Dies]);
}

#[test]
fn causes_and_abilities_the_engine_cannot_read_refuse() {
    for text in [
        // The triggers of one declaration do not name their attacker.
        "If a legendary creature attacking causes a triggered ability of a permanent you control to trigger, that ability triggers an additional time.",
        "If a creature you control dealing combat damage to a player causes a triggered ability of a permanent you control to trigger, that ability triggers an additional time.",
        "Room abilities of dungeons you own trigger an additional time.",
        "If a triggered ability of a colorless spell you control or another colorless permanent you control triggers, that ability triggers an additional time.",
    ] {
        assert!(compile(text).is_err(), "{text}");
    }
}
