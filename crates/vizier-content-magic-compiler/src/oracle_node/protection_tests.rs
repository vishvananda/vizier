//! Tests of protection from a quality that the shared object predicate
//! states (rule 702.16).

use super::CompilePath;
use crate::OracleGrammarCompiler;
use crate::gather::Gather as _;
use vizier_content_magic::StaticOperation;
use vizier_rules::{ObjectNumber, ObjectPredicate};

fn card(type_line: &str, text: &str, keywords: &[&str]) -> crate::CardSource {
    let creature = type_line.starts_with("Creature");
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f0c1",
        "name": "Ward Probe",
        "layout": "normal",
        "mana_cost": "{2}",
        "type_line": type_line,
        "oracle_text": text,
        "power": creature.then_some("2"),
        "toughness": creature.then_some("2"),
        "keywords": keywords,
    }))
    .expect("card source")
}

/// Compiles on the node path and admits the card to a catalog.
fn accept(
    source: &crate::CardSource,
) -> (crate::CompiledCard, vizier_content_magic::DefinitionCatalog) {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let node = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    (node, catalog)
}

fn qualities(node: &crate::CompiledCard) -> Vec<(ObjectPredicate, Vec<String>)> {
    node.abilities
        .iter()
        .filter_map(|ability| {
            if let Ok(StaticOperation::ProtectionFromObjects { quality, operands }) =
                vizier_content_magic::decode_static_operation(&ability.program)
            {
                let subtypes = operands
                    .into_iter()
                    .filter_map(|operand| match operand {
                        vizier_content_magic::RuleOperand::Word(word) => Some(word),
                        vizier_content_magic::RuleOperand::You
                        | vizier_content_magic::RuleOperand::ChosenPlayer
                        | vizier_content_magic::RuleOperand::Source
                        | vizier_content_magic::RuleOperand::SourcePower
                        | vizier_content_magic::RuleOperand::SourceToughness
                        | vizier_content_magic::RuleOperand::HostPower
                        | vizier_content_magic::RuleOperand::HostToughness
                        | vizier_content_magic::RuleOperand::Number(_)
                        | vizier_content_magic::RuleOperand::Counted { .. } => None,
                    })
                    .collect();
                Some((quality, subtypes))
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn a_printed_subtype_quality_names_the_type_and_renders() {
    let text = "Protection from Vampires";
    let (node, catalog) = accept(&card("Creature — Human", text, &["Protection"]));
    assert_eq!(
        qualities(&node),
        vec![(ObjectPredicate::Subtype(0), vec!["Vampire".to_owned()])]
    );
    // No face has the type, so the quality must register it.
    assert!(catalog.registries.subtypes.id_for("Vampire").is_some());
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
}

#[test]
fn each_quality_is_its_own_ability() {
    let (node, _) = accept(&card(
        "Creature — Angel",
        "Protection from Demons and from Dragons",
        &["Protection"],
    ));
    assert_eq!(node.abilities.len(), 2);
    let words = qualities(&node)
        .into_iter()
        .flat_map(|(_, subtypes)| subtypes)
        .gather::<Vec<_>>();
    assert_eq!(words, ["Demon", "Dragon"]);
}

#[test]
fn a_mana_value_bound_is_part_of_the_quality() {
    let (node, _) = accept(&card(
        "Creature — Kithkin",
        "Protection from mana value 3 or greater",
        &["Protection"],
    ));
    assert!(matches!(
        qualities(&node).as_slice(),
        [(
            ObjectPredicate::Compare {
                number: ObjectNumber::ManaValue,
                value: 3,
                ..
            },
            _
        )]
    ));
}

#[test]
fn printed_multicolored_keeps_its_own_contribution() {
    let (node, _) = accept(&card(
        "Creature — Sliver",
        "Protection from multicolored",
        &["Protection"],
    ));
    let [ability] = node.abilities.as_slice() else {
        panic!("one ability");
    };
    assert_eq!(
        vizier_content_magic::decode_static_operation(&ability.program),
        Ok(StaticOperation::ProtectionFromMulticolored {
            source_attachment_exempt: false
        })
    );
}

#[test]
fn static_and_temporary_grants_use_the_same_quality() {
    accept(&card(
        "Enchantment",
        "Creatures you control have protection from Zombies.",
        &[],
    ));
    accept(&card(
        "Artifact — Equipment",
        "Equipped creature has protection from creatures.\nEquip {2}",
        &["Equip"],
    ));
    for text in [
        "Target creature gains protection from artifacts until end of turn.",
        "Target creature gains protection from creatures until end of turn.",
    ] {
        let (node, _) = accept(&card("Instant", text, &[]));
        assert_eq!(node.abilities.len(), 2, "{text}");
    }
}

/// Protection from everything is the conjunction with no members (rule
/// 702.16j).
#[test]
fn printed_protection_from_everything_has_the_empty_conjunction() {
    let (node, _) = accept(&card("Creature — Human", "Protection from everything", &[]));
    let qualities: Vec<&ObjectPredicate> = node
        .abilities
        .iter()
        .flat_map(|ability| &ability.program.operations)
        .filter_map(|operation| {
            if let vizier_rules::Operation::EmitProtection { quality, inputs } = operation {
                assert!(inputs.is_empty());
                Some(quality)
            } else {
                None
            }
        })
        .gather();
    assert_eq!(qualities, [&ObjectPredicate::All(Vec::new())]);
}

#[test]
fn qualities_the_source_cannot_answer_refuse() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for (type_line, text) in [
        ("Creature — Human", "Protection from each of your opponents"),
        ("Creature — Human", "Protection from creatures with flying"),
        ("Creature — Human", "Protection from creatures you control"),
    ] {
        let (_, result) = compiler.compile_with_path(&card(type_line, text, &[]), &rules);
        assert!(result.is_err(), "{text} must refuse");
    }
    let each = "Target creature gains protection from Demons and from Dragons until end of turn.";
    let (_, result) = compiler.compile_with_path(&card("Instant", each, &[]), &rules);
    result.unwrap();
}
