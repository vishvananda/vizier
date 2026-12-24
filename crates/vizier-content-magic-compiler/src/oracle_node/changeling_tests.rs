//! Changeling defines all creature types in every zone (rule 702.73a).
use super::CompilePath;
use vizier_content_magic::DefinedChoice;

fn source(text: &str, keywords: &[&str]) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f8d1", "name":"Type Probe",
        "layout":"normal", "mana_cost":"{1}", "type_line":"Creature — Shapeshifter",
        "power":"2", "toughness":"2", "oracle_text":text, "keywords":keywords,
    }))
    .unwrap()
}

#[test]
fn printed_changeling_uses_the_existing_all_zone_keyword() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "Changeling",
        "Changeling (This card is every creature type.)",
    ] {
        let card = source(text, &["Changeling"]);
        let (path, result) = compiler.compile_with_path(&card, &ruleset);
        assert_eq!(path, CompilePath::Node, "{text}");
        let node = result.unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        for subtype in ["Human", "Goblin", "Dragon"] {
            assert!(
                catalog.registries.subtypes.id_for(subtype).is_some(),
                "{subtype}"
            );
        }
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

/// "This object is every creature type" is a characteristic-defining
/// ability (rule 604.3). It states what changeling states, but it is not that
/// keyword.
#[test]
fn unnamed_all_types_definition_does_not_invent_changeling() {
    let card = source(
        "Type Probe is every creature type (even if this card isn't on the battlefield).",
        &[],
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &ruleset);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let node = result.unwrap();
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert!(catalog.faces.iter().all(|face| face.keywords.is_empty()));
    let abilities: Vec<_> = catalog.abilities.iter().map(|ability| ability.id).collect();
    let statements: Vec<_> = vizier_content_magic::defined_characteristics(&catalog, &abilities)
        .map(|(colors, choice, subtypes)| (colors, choice, subtypes.into_iter().flatten().count()))
        .collect();
    assert_eq!(statements, [(0, Some(DefinedChoice::EveryCreatureType), 0)]);
}

/// The engine reads the defining abilities that an object has as printed or
/// copied, not one that an effect gives it.
#[test]
fn a_granted_all_types_definition_refuses() {
    let card = source(
        "Creatures you control have \"This creature is every creature type.\"",
        &[],
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (_, result) = compiler.compile_with_path(&card, &ruleset);
    assert!(result.is_err(), "{result:?}");
}
