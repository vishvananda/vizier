//! Tests of prowess, flanking and protection that an effect or a token gives.

use oracle_ir_grammar::model::ir;

use super::CompilePath;
use crate::OracleGrammarCompiler;
use crate::gather::Gather as _;
use vizier_rules::{ObjectPredicate, Operation};

fn card(type_line: &str, text: &str, keywords: &[&str]) -> crate::CardSource {
    let creature = type_line.starts_with("Creature");
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f0a1",
        "name": "Grant Probe",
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

fn refuses(type_line: &str, text: &str) {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let (_, result) = compiler.compile_with_path(&card(type_line, text, &[]), &rules);
    assert!(result.is_err(), "{text} must refuse");
}

#[test]
fn token_with_prowess_keeps_its_ability_and_text() {
    for text in [
        "Create two 1/1 red Goblin Wizard creature tokens with prowess.",
        "Create a 4/4 red Dragon Elemental creature token with flying and prowess.",
    ] {
        let source = card("Instant", text, &[]);
        let (_, catalog) = accept(&source);
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn static_grants_bind_a_companion_trigger() {
    for (text, event) in [
        (
            "Creatures you control have prowess.",
            crate::TriggerEventKind::SpellCast,
        ),
        (
            "Other creatures you control have prowess.",
            crate::TriggerEventKind::SpellCast,
        ),
        (
            "All Sliver creatures have flanking.",
            crate::TriggerEventKind::CreatureBlocks,
        ),
    ] {
        let (node, _) = accept(&card("Creature — Sliver", text, &[]));
        assert!(
            node.abilities.iter().any(|ability| ability
                .spec
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.event == event)),
            "{text}"
        );
    }
}

#[test]
fn temporary_flanking_grants_the_ability_and_the_marker() {
    let (node, _) = accept(&card(
        "Artifact",
        "{1}, {T}: Target creature gains flanking until end of turn.",
        &[],
    ));
    assert!(node.abilities.iter().any(|ability| {
        ability
            .keywords
            .contains(&vizier_content_magic::GrantedKeyword::Flanking)
    }));
    assert!(node.abilities.iter().any(|ability| {
        ability
            .spec
            .trigger
            .as_ref()
            .is_some_and(|trigger| trigger.event == crate::TriggerEventKind::CreatureBlocks)
    }));
}

#[test]
fn temporary_color_protection_captures_the_color_set() {
    let (node, _) = accept(&card(
        "Creature — Goblin",
        "{R}: This creature gains protection from red until end of turn.",
        &[],
    ));
    assert!(matches!(
        vizier_content_magic::decode_static_operation(&node.abilities[0].continuous_programs[0]),
        Ok(vizier_content_magic::StaticOperation::ProtectionFromCapturedColors { .. })
    ));
}

#[test]
fn static_color_protection_compiles_one_part_per_color() {
    accept(&card(
        "Enchantment",
        "All creatures have protection from red.",
        &[],
    ));
    let (node, _) = accept(&card(
        "Artifact",
        "Creatures you control have flying and protection from black and from red.",
        &[],
    ));
    assert_eq!(node.abilities.len(), 3);
}

/// Protection from everything has a quality that every object has: the
/// conjunction with no members (rule 702.16j).
#[test]
fn static_protection_from_everything_has_the_empty_conjunction() {
    let (node, _) = accept(&card(
        "Enchantment",
        "All creatures have protection from everything.",
        &[],
    ));
    let qualities: Vec<&ObjectPredicate> = node
        .abilities
        .iter()
        .flat_map(|ability| &ability.program.operations)
        .filter_map(|operation| {
            if let Operation::EmitProtection { quality, inputs } = operation {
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
fn other_protection_qualities_and_recipients_refuse() {
    {
        let (type_line, text) = (
            "Enchantment",
            "All creatures have protection from creatures you control.",
        );
        refuses(type_line, text);
    }
}

/// A granted ability ends as any other change does (rule 611.2a).
#[test]
fn a_keyword_ability_grant_takes_an_indefinite_duration() {
    accept(&card(
        "Sorcery",
        "Put a +1/+1 counter on target creature. It gains prowess.",
        &[],
    ));
}

#[test]
fn a_token_takes_flanking_with_its_combat_trigger() {
    let source = card(
        "Instant",
        "Create a 1/1 white Knight creature token with flanking.",
        &[],
    );
    let (compiled, catalog) = accept(&source);
    // Another creature's flanking does not observe this token (702.25a).
    assert_eq!(
        compiled.tokens[0].spec.keywords,
        [crate::GrantedKeyword::Flanking]
    );
    assert!(
        compiled.tokens[0]
            .abilities
            .iter()
            .any(|ability| ability.intrinsic && ability.mechanic_id == "keyword.flanking")
    );
    // The engine reads flanking from the program of the ability (702.25b).
    assert!(catalog.tokens[0].abilities.iter().any(|id| {
        catalog
            .ability(*id)
            .is_some_and(|ability| vizier_content_magic::flanking::is_flanking(&catalog, ability))
    }));
}

#[test]
fn a_flanking_marker_alone_is_not_a_grant() {
    let mut lowering = super::context::Lowering::default();
    assert!(super::keyword::granted(&mut lowering, &ir::Keyword::Flanking).is_ok());
    assert!(super::keyword::marker(&mut lowering, &ir::Keyword::Flanking).is_err());
    assert!(super::keyword::companion(&ir::Keyword::Skulk).is_none());
}
