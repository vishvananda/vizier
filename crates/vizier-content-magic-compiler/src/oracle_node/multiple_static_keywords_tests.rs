//! A single static effect can grant several abilities (rules 604.1 and 613.1).
use super::CompilePath;

fn source(name: &str, type_line: &str, text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f8e1", "name":name,
        "layout":"normal", "mana_cost":"{1}", "type_line":type_line,
        "oracle_text":text, "power": if type_line.starts_with("Creature") { Some("2") } else { None },
        "toughness": if type_line.starts_with("Creature") { Some("2") } else { None },
    })).unwrap()
}

#[test]
fn multiple_keywords_keep_one_selector_and_bind_each_keyword() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let card = source(
        "Unflinching Courage",
        "Enchantment — Aura",
        "Enchant creature\nEnchanted creature gets +2/+2 and has trample and lifelink.",
    );
    let (path, result) = compiler.compile_with_path(&card, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let node = result.unwrap();
    let ability = node
        .abilities
        .iter()
        .find(|ability| ability.static_selector.is_some())
        .unwrap();
    assert_eq!(
        ability.keywords,
        [
            crate::GrantedKeyword::Trample,
            crate::GrantedKeyword::Lifelink
        ]
    );
    assert!(ability.spec.effects.is_empty());
    let operations = vizier_content_magic::decode_static_operations(&ability.program).unwrap();
    assert_eq!(operations.len(), 3);
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    crate::draft_evidence(std::slice::from_ref(&node)).unwrap();
    let mut altered = node;
    let ability = altered
        .abilities
        .iter_mut()
        .find(|ability| ability.static_selector.is_some())
        .unwrap();
    let before = ability.evidence_hash();
    ability.keywords.pop();
    assert_ne!(before, ability.evidence_hash());
    assert!(crate::draft_evidence(&[altered]).is_err());
}

#[test]
fn a_condition_guards_every_keyword_on_an_attached_creature() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let card = source(
        "Guarded Aura",
        "Enchantment — Aura",
        "Enchant creature\nAs long as you control a creature, enchanted creature has flying and vigilance.",
    );
    let (path, result) = compiler.compile_with_path(&card, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let node = result.unwrap();
    let ability = node
        .abilities
        .iter()
        .find(|ability| ability.static_condition.is_some())
        .unwrap();
    assert_eq!(
        ability.keywords,
        [
            crate::GrantedKeyword::Flying,
            crate::GrantedKeyword::Vigilance
        ]
    );
    assert_eq!(
        vizier_content_magic::decode_static_operations(&ability.program)
            .unwrap()
            .len(),
        2
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}
