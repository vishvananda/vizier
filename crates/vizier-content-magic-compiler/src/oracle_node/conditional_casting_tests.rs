//! A printed alternative mana cost with a condition program (rule 118.9).

use vizier_rules::ProgramKind;

use super::CompilePath;
use crate::{AbilityKind, AbilityZone, ManaCostExpr, ManaSymbol};

const MECHANIC: &str = "casting.conditional_alternative_cost";

fn source(mana_cost: &str, text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000c0a1", "name":"Conditional Price",
        "layout":"normal", "mana_cost":mana_cost, "type_line":"Sorcery", "keywords":[],
        "oracle_text":text
    }))
    .unwrap()
}

#[test]
fn free_and_mana_costs_keep_a_condition_program() {
    for (text, symbol) in [
        (
            "If an opponent controls a Plains and you control a Swamp, you may cast this spell without paying its mana cost.\nDraw a card.",
            ManaSymbol::Generic(0),
        ),
        (
            "If you control a Swamp, you may pay {2} rather than pay this spell's mana cost.\nDraw a card.",
            ManaSymbol::Generic(2),
        ),
    ] {
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source("{4}{U}", text), &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        let ability = card
            .abilities
            .iter()
            .find(|ability| ability.mechanic_id == MECHANIC)
            .unwrap();
        assert_eq!(ability.spec.kind, AbilityKind::Activated, "{text}");
        assert_eq!(ability.spec.active_zones, [AbilityZone::Hand], "{text}");
        assert_eq!(
            ability.spec.activation.as_ref().unwrap().mana_cost,
            Some(ManaCostExpr {
                symbols: vec![symbol]
            }),
            "{text}"
        );
        assert_eq!(
            ability.condition_program.as_ref().unwrap().kind,
            ProgramKind::TriggerCondition,
            "{text}"
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        assert!(
            catalog
                .abilities
                .iter()
                .any(|ability| ability.programs.condition.is_some()),
            "{text}"
        );
    }
}

#[test]
fn other_costs_and_conditions_refuse() {
    let rules = crate::default_ruleset().unwrap();
    for (mana_cost, text) in [
        // The spell is itself a sorcery card in the counted hand.
        (
            "{4}{B}",
            "If there are no sorcery cards in your hand, you may cast this spell without paying its mana cost.\nDraw a card.",
        ),
        (
            "{X}{B}",
            "If you control a Swamp, you may cast this spell without paying its mana cost.\nDraw X cards.",
        ),
    ] {
        let (path, result) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source(mana_cost, text), &rules);
        assert!(path != CompilePath::Node || result.is_err(), "{text}");
    }
}

#[test]
fn a_modal_spell_refuses_the_alternative_cost() {
    let text = "If you control a Swamp, you may cast this spell without paying its mana cost.\nChoose one —\n• Draw a card.\n• You gain 3 life.";
    let audits = super::tests::audit("Sorcery", text);
    assert!(
        audits
            .iter()
            .flat_map(|ability| &ability.refusals)
            .any(|refusal| refusal.capability
                == super::NodeCapability::Slot("alternative cost of a modal spell")),
        "{audits:?}"
    );
}
