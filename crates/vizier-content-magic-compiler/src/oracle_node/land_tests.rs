//! Empty faces and the intrinsic mana abilities of basic land types.

use super::CompilePath;
use crate::{CardSource, OracleGrammarCompiler};

fn source(type_line: &str, text: &str) -> CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f305",
        "name": "Generic Node Land", "layout": "normal", "type_line": type_line,
        "oracle_text": text, "keywords": [],
        "power": type_line.contains("Creature").then_some("1"),
        "toughness": type_line.contains("Creature").then_some("1"),
    }))
    .expect("source")
}

#[test]
fn only_eligible_empty_faces_need_no_printed_program() {
    let compiler = OracleGrammarCompiler::shared().expect("grammar");
    let ruleset = crate::default_ruleset().expect("ruleset");
    let vanilla = source("Creature — Bird", "");
    let (path, result) = compiler.compile_with_path(&vanilla, &ruleset);
    assert_eq!(path, CompilePath::Node);
    assert!(result.expect("vanilla").abilities.is_empty());
    for kind in ["Artifact", "Land", "Sorcery"] {
        assert!(
            compiler.compile(&source(kind, ""), &ruleset).is_err(),
            "{kind}"
        );
    }
}

#[test]
fn each_basic_land_type_supplies_its_missing_unrestricted_activation() {
    let compiler = OracleGrammarCompiler::shared().expect("grammar");
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (kind, text, count) in [
        ("Basic Land — Island", "", 1),
        ("Land — Forest Island", "({T}: Add {G} or {U}.)", 2),
        ("Land — Plains", "{T}: Add {W}.", 1),
        ("Land — Plains Swamp", "{T}: Add {W}.", 2),
        ("Land — Plains", "{T}: Add {U}.", 2),
        ("Land — Plains", "{1}, {T}: Add {W}.", 2),
        ("Land — Plains", "This land enters tapped.", 2),
    ] {
        let card = source(kind, text);
        let (path, result) = compiler.compile_with_path(&card, &ruleset);
        assert_eq!(path, CompilePath::Node, "{kind}: {text}");
        let land = result.expect("node land");
        assert_eq!(land.abilities.len(), count, "{kind}: {text}");
    }
}

#[test]
fn controlled_subtype_conjunction_is_immediate_mana_with_separate_predicates() {
    use vizier_rules::{ObjectPredicate, Operation, ProgramKind};
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (first, second, output) in [
        ("Power-Plant", "Tower", "{C}{C}"),
        ("Mine", "Tower", "{C}{C}"),
        ("Mine", "Power-Plant", "{C}{C}{C}"),
    ] {
        let text = format!(
            "{{T}}: Add {{C}}. If you control an Urza's {first} and an Urza's {second}, add {output} instead."
        );
        let card = source("Land", &text);
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let node = result.unwrap();
        let ability = &node.abilities[0];
        assert!(ability.spec.activation.as_ref().unwrap().mana_ability);
        assert_eq!(ability.program.kind, ProgramKind::ActivatedCost);
        let predicates: Vec<_> = ability
            .program
            .operations
            .iter()
            .filter_map(|op| {
                if let Operation::SelectMatching { predicate, .. } = op {
                    Some(predicate)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(predicates.len(), 2);
        for predicate in predicates {
            if let ObjectPredicate::All(parts) = predicate {
                assert_eq!(
                    parts
                        .iter()
                        .filter(|part| matches!(part, ObjectPredicate::Subtype(_)))
                        .count(),
                    2
                );
                assert!(
                    parts
                        .iter()
                        .any(|part| matches!(part, ObjectPredicate::ControlledBy(_)))
                );
            } else {
                panic!("expected one conjunction per selected permanent: {predicate:?}");
            }
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
