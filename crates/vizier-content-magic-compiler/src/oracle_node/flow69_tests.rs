//! One ability that creates two triggered abilities (rule 603.7).

use vizier_content_magic::{
    AbilityDefinition, AbilityLinkRole, DefinitionCatalog, SECOND_CREATED_WATCH_LINK_ROLE,
};

use super::CompilePath;

const TWO: &str = "{4}, {T}: Whenever target creature deals combat damage to a non-Wall creature this turn, destroy that non-Wall creature. When the targeted creature leaves the battlefield this turn, sacrifice this artifact. Activate only before blockers are declared.";
const MODES: &str = "Choose one —\n• Until end of turn, whenever a creature is dealt damage, destroy it.\n• Until end of turn, whenever a creature dies, that creature's controller loses life equal to its toughness.";
const THIRD: &str = "\n• Until end of turn, whenever a creature attacks, you gain 1 life.";

fn built(text: &str) -> (DefinitionCatalog, vizier_rules::Ruleset) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = super::tests::probe_source("Artifact", text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    (catalog, linked)
}

/// The place of the payload that the second role names.
fn second(catalog: &DefinitionCatalog) -> (usize, AbilityDefinition) {
    (0..catalog.abilities.len())
        .map(|index| (index, catalog.abilities[index].clone()))
        .find(|(_, ability)| {
            ability
                .link
                .is_some_and(|link| link.role == SECOND_CREATED_WATCH_LINK_ROLE)
        })
        .expect("a second payload")
}

#[test]
fn two_different_creations_have_a_payload_each() {
    let (catalog, rules) = built(TWO);
    vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
    let (place, payload) = second(&catalog);

    // The action names an index that no payload has.
    let mut unnamed = catalog.clone();
    let link = unnamed.abilities[place].link.as_mut().unwrap();
    link.role = AbilityLinkRole::Custom(200);
    assert!(vizier_content_magic::validate_catalog(&unnamed, &rules).is_err());

    // One payload under two roles.
    let creator = catalog.ability(catalog.faces[0].abilities[0]).unwrap();
    let first = catalog
        .linked_ability_with_role(creator.id, vizier_content_magic::CREATED_WATCH_LINK_ROLE)
        .and_then(|id| catalog.ability(id))
        .unwrap();
    assert_ne!(first.id, payload.id);
    let mut twice = catalog.clone();
    twice.abilities[place].programs = first.programs.clone();
    twice.abilities[place].trigger = first.trigger.clone();
    assert!(vizier_content_magic::validate_catalog(&twice, &rules).is_err());
}

#[test]
fn a_third_different_creation_is_refused() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let accepted = |text: &str| {
        let source = super::tests::probe_source("Instant", text);
        compiler.compile_with_path(&source, &rules).1.is_ok()
    };
    assert!(accepted(MODES));
    assert!(!accepted(&format!("{MODES}{THIRD}")));
}
