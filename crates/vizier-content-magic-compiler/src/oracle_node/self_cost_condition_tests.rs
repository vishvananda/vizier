//! A spell's own reduction with a condition program (rule 601.2f).

use vizier_content_magic::{StaticCostModifier, decode_static_cost_modifier};
use vizier_rules::ProgramKind;

use super::CompilePath;

fn source(type_line: &str, text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000c057", "name":"Conditional Discount",
        "layout":"normal", "mana_cost":"{4}{U}", "type_line":type_line, "keywords":[],
        "oracle_text":text
    }))
    .unwrap()
}

/// Test the modifier of the first ability, then link and validate the catalog.
fn assert_modifier(text: &str, expected: &StaticCostModifier<'static>) {
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source("Sorcery", text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap();
    let ability = &card.abilities[0];
    let condition = ability.condition_program.as_ref().unwrap();
    assert_eq!(condition.kind, ProgramKind::TriggerCondition, "{text}");
    let modifier = decode_static_cost_modifier(&ability.program).unwrap();
    assert_eq!(&modifier, expected, "{text}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert!(catalog.abilities[0].programs.condition.is_some(), "{text}");
}

#[test]
fn board_and_target_conditions_keep_a_typed_program() {
    for text in [
        "This spell costs {2} less to cast if you control a creature with flying.\nDraw a card.",
        "This spell costs {2} less to cast if an opponent controls seven or more lands.\nDraw a card.",
        "This spell costs {2} less to cast if your life total is 5 or less.\nDraw a card.",
    ] {
        assert_modifier(
            text,
            &StaticCostModifier::SelfSpellReductionIfCondition {
                generic: 2,
                colored: None,
            },
        );
    }
    assert_modifier(
        "This spell costs {2} less to cast if it targets an attacking creature.\nDestroy target creature.",
        &StaticCostModifier::SelfSpellReductionIfTargetMatches {
            generic: 2,
            colored: None,
            target: vizier_content_magic::CostTargetRole::Permanent,
        },
    );
}

/// Rule 118.7b. A colored unit that the cost cannot take reduces generic mana.
#[test]
fn a_conditional_reduction_of_colored_mana_keeps_the_color() {
    assert_modifier(
        "This spell costs {U} less to cast if you control a creature with flying.\nDraw a card.",
        &StaticCostModifier::SelfSpellReductionIfCondition {
            generic: 0,
            colored: Some(vizier_content_magic::ColoredCostReduction {
                units: [0, 1, 0, 0, 0],
                spills_into_generic: true,
            }),
        },
    );
}

/// The spell is on the stack as its cost is determined (rule 601.2a), so a
/// count of the cards in the zone it was cast from leaves it out.
#[test]
fn a_count_of_cards_in_the_graveyard_leaves_the_spell_out() {
    let units = [0, 1, 0, 0, 0];
    for (cost, generic, colored) in [
        ("{2}", 2, None),
        (
            "{U}",
            0,
            Some(vizier_content_magic::ColoredCostReduction {
                units,
                spills_into_generic: true,
            }),
        ),
    ] {
        assert_modifier(
            &format!(
                "This spell costs {cost} less to cast if you have nine or more cards in your graveyard.\nDraw a card."
            ),
            &StaticCostModifier::SelfSpellReductionIfCondition { generic, colored },
        );
    }
}

#[test]
fn inexact_amounts_and_conditions_refuse() {
    let rules = crate::default_ruleset().unwrap();
    for text in [
        "This spell costs {X} less to cast if you control a creature with flying.\nDraw a card.",
        "This spell costs {2} more to cast if you control a creature with flying.\nDraw a card.",
        // The number of hidden cards of one kind is not public.
        "This spell costs {2} less to cast if there are no sorcery cards in your hand.\nDraw a card.",
    ] {
        let (path, result) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source("Sorcery", text), &rules);
        assert!(path != CompilePath::Node || result.is_err(), "{text}");
    }
}
