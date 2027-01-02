use super::CompilePath;
use super::tests::probe_source;
use crate::{TriggerActivationKindFilter, TriggerSubject};
use vizier_content_magic::ManaKind;

#[test]
fn a_tap_for_one_kind_of_mana_is_the_event_of_a_triggered_mana_ability() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for (text, described) in [
        (
            "Whenever you tap a permanent for {C}, add an additional {C}.",
            false,
        ),
        (
            "Whenever you tap a land for {C}, add an additional {C}.",
            true,
        ),
    ] {
        let (path, result) = grammar.compile_with_path(&probe_source("Enchantment", text), &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let trigger = catalog.abilities[0].trigger.as_ref().unwrap();
        assert_eq!(trigger.subject, TriggerSubject::Any, "{text}");
        assert_eq!(trigger.object_filter.is_some(), described, "{text}");
        assert_eq!(
            trigger.activation_kind_filter,
            TriggerActivationKindFilter::ManaOfKind(ManaKind::Colorless),
            "{text}"
        );
    }
}

#[test]
fn another_effect_of_a_tap_for_one_kind_of_mana_is_refused() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for (text, gap) in [
        (
            "Whenever you tap a land for {C}, you gain 1 life.",
            "mana kind at an observer that does not add mana",
        ),
        (
            "Whenever you tap a land for {C}, you may add {C}.",
            "this mana trigger body",
        ),
    ] {
        let (_, result) = grammar.compile_with_path(&probe_source("Enchantment", text), &rules);
        let reason = format!("{:?}", result.unwrap_err());
        assert!(reason.contains(gap), "{text}: {reason}");
    }
}
