use super::CompilePath;
use super::tests::probe_source;
use crate::{TargetSpecPredicate, TriggerEventKind, TriggerSubject};

fn admit(text: &str, event: TriggerEventKind, subject: TriggerSubject) {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source("Enchantment", text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap();
    let trigger = card.abilities[0].spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, event, "{text}");
    assert_eq!(trigger.subject, subject, "{text}");
    assert!(
        matches!(
            trigger.object_filter,
            Some(TargetSpecPredicate::ObjectMatching { .. })
        ),
        "{text}"
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let definition = catalog.abilities[0].trigger.as_ref().unwrap();
    assert!(definition.described_subject().is_some(), "{text}");
}

#[test]
fn a_described_permanent_is_the_subject_of_each_collected_event() {
    use TriggerEventKind::{AttackersDeclared, BecomesBlocked, BecomesBlocking, PermanentTapped};
    for (text, event) in [
        (
            "Whenever a Dragon you control attacks, you gain 1 life.",
            AttackersDeclared,
        ),
        (
            "Whenever a creature you control with defender blocks, you gain 2 life.",
            BecomesBlocking,
        ),
        (
            "Whenever a creature you control becomes blocked, you gain 1 life.",
            BecomesBlocked,
        ),
        (
            "Whenever a Dwarf you control becomes tapped, you gain 1 life.",
            PermanentTapped,
        ),
        (
            "Whenever another creature you control attacks, it gets +0/+1 until end of turn.",
            AttackersDeclared,
        ),
        // The observed permanent supplies "it".
        (
            "Whenever a creature you control attacks, destroy it.",
            AttackersDeclared,
        ),
    ] {
        admit(text, event, TriggerSubject::Any);
    }
    admit(
        "Whenever a creature you control attacks alone, you gain 1 life.",
        AttackersDeclared,
        TriggerSubject::LoneAttacker,
    );
    admit(
        "Whenever a creature you control is turned face up, you gain 1 life.",
        TriggerEventKind::TurnsFaceUp,
        TriggerSubject::Any,
    );
}

#[test]
fn events_without_a_collector_and_unsafe_bindings_are_refused() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Whenever a creature you control explores, you gain 1 life.",
        "Whenever a creature you control attacks and isn't blocked, you gain 1 life.",
    ] {
        let (_, result) = grammar.compile_with_path(&probe_source("Enchantment", text), &rules);
        assert!(result.is_err(), "{text}");
    }
}
