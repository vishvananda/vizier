//! Readers of an object filter take the shared object predicate.

use vizier_content_magic::DefinitionCatalog;

use super::CompilePath;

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

fn refused(type_line: &str, text: &str) -> bool {
    crate::OracleGrammarCompiler::shared()
        .unwrap()
        .audit_nodes(&source(type_line, text))
        .expect("readable faces")
        .iter()
        .any(|audit| !audit.refusals.is_empty())
}

#[test]
fn a_filtered_attack_declaration_counts_the_described_attackers() {
    use vizier_content_magic::{TriggerObservationCondition, TriggerSubject};
    let catalog = catalog(
        "Creature — Bird",
        "Whenever you attack with two or more creatures with flying, draw a card.",
    );
    let trigger = catalog
        .abilities
        .iter()
        .find_map(|ability| ability.trigger.as_ref())
        .expect("a trigger");
    assert_eq!(trigger.subject, TriggerSubject::SimultaneousMatching);
    assert!(trigger.object_filter.is_some());
    assert_eq!(
        trigger.observation_condition,
        Some(TriggerObservationCondition::DeclaredAttackers {
            minimum: 2,
            with_source: false,
        })
    );
}

#[test]
fn a_block_prohibition_keeps_the_blockers_filter() {
    use vizier_content_magic::{StaticOperation, decode_static_operation};
    let described = |type_line: &str, text: &str| {
        catalog(type_line, text)
            .abilities
            .iter()
            .flat_map(|ability| &ability.static_contributions)
            .count()
    };
    for text in [
        "This creature can't be blocked by Dinosaurs.",
        "This creature can't be blocked except by creatures with defender.",
        "This creature can't be blocked by creature tokens.",
    ] {
        assert_eq!(described("Creature — Bear", text), 1, "{text}");
        let catalog = catalog("Creature — Bear", text);
        assert!(
            catalog
                .abilities
                .iter()
                .flat_map(|ability| &ability.static_contributions)
                .filter_map(|part| catalog.program(part.program))
                .any(|program| matches!(
                    decode_static_operation(program),
                    Ok(StaticOperation::CantBeBlockedByDescribed { .. })
                )),
            "{text}"
        );
    }
    // An attachment is not a fact that the blocking test reads.
    assert!(refused(
        "Creature — Bear",
        "This creature can't be blocked by enchanted creatures.",
    ));
    // The other side of a block: the predicate tests each attacker.
    let blocker = catalog("Creature — Bear", "This creature can't block Humans.");
    assert!(
        blocker
            .abilities
            .iter()
            .flat_map(|ability| &ability.static_contributions)
            .filter_map(|part| blocker.program(part.program))
            .any(|program| matches!(
                decode_static_operation(program),
                Ok(StaticOperation::CantBlockDescribed { operands, .. })
                    if operands == [vizier_content_magic::RuleOperand::Word("Human".into())]
            ))
    );
}

#[test]
fn untap_and_face_up_events_test_the_filter_on_each_permanent() {
    use vizier_content_magic::TriggerEventKind;
    for (text, event) in [
        (
            "Whenever a permanent you control becomes untapped, you gain 1 life.",
            TriggerEventKind::BecomesUntapped,
        ),
        (
            "Whenever a permanent you control is turned face up, you gain 1 life.",
            TriggerEventKind::TurnsFaceUp,
        ),
    ] {
        let catalog = catalog("Enchantment", text);
        let trigger = catalog
            .abilities
            .iter()
            .find_map(|ability| ability.trigger.as_ref())
            .expect("a trigger");
        assert_eq!(trigger.event, event, "{text}");
        assert!(trigger.described_subject().is_some(), "{text}");
    }
    // No collector of an exploring creature tests a filter.
    assert!(refused(
        "Enchantment",
        "Whenever a creature you control explores, you gain 1 life.",
    ));
}

#[test]
fn a_library_top_filter_is_a_permission_over_the_shared_predicate() {
    use vizier_content_magic::decode_static_play_permissions;
    for text in [
        "You may cast instant and sorcery spells from the top of your library.",
        "You may play lands and cast spells from the top of your library.",
    ] {
        let catalog = catalog("Enchantment", text);
        assert!(
            catalog
                .abilities
                .iter()
                .flat_map(|ability| &ability.programs.continuous)
                .filter_map(|program| catalog.program(*program))
                .any(|program| decode_static_play_permissions(program).is_some()),
            "{text}"
        );
    }
    // A chosen creature type is not a fact of the played card alone.
    assert!(refused(
        "Enchantment",
        "As this enchantment enters, choose a creature type.\nYou may cast creature spells of the chosen type from the top of your library.",
    ));
}

#[test]
fn a_described_targeting_subject_is_the_shared_predicate() {
    for text in [
        "Whenever a creature becomes the target of a spell or ability, destroy that creature.",
        "Whenever a Cleric creature you control becomes the target of a spell or ability, it gets +0/+2 until end of turn.",
    ] {
        let catalog = catalog("Enchantment", text);
        assert!(
            catalog.abilities.iter().any(|ability| ability
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.described_subject().is_some())),
            "{text}"
        );
    }
}
