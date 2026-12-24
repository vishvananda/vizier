//! One-axis base changes use the existing typed layer-7b operations.
use super::*;
use crate::oracle_node::CompilePath;

#[test]
fn one_axis_base_changes_bind_their_own_typed_value() {
    for (text, power) in [
        ("Target creature has base power 1 until end of turn.", true),
        (
            "Target creature has base toughness 1 until end of turn.",
            false,
        ),
    ] {
        let source = serde_json::from_value(serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000cb61","name":"Single Base Witness","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":text})).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, card) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
        let card = card.unwrap();
        let op = vizier_content_magic::decode_static_operation(
            &card.abilities[0].continuous_programs[0],
        )
        .unwrap();
        if power {
            assert!(matches!(
                op,
                vizier_content_magic::StaticOperation::SetCapturedBasePowerToughness {
                    toughness_capture: None,
                    ..
                }
            ));
        } else {
            assert!(matches!(
                op,
                vizier_content_magic::StaticOperation::SetCapturedBaseToughness { .. }
            ));
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn absent_both_axes_still_refuses_with_named_slot() {
    let mut lowering = Lowering::default();
    let change = ir::Change::SetBasePowerToughness {
        power: None,
        toughness: None,
    };
    assert!(lower_change(&mut lowering, &mut Scope::default(), &change, None).is_err());
    let refusals = lowering.into_refusals();
    assert_eq!(refusals.len(), 1);
    assert_eq!(refusals[0].form, "Change::SetBasePowerToughness");
    assert_eq!(
        refusals[0].capability,
        NodeCapability::Slot("one base characteristic")
    );
}

#[test]
fn one_axis_keeps_announced_x_binding_requirement() {
    let make = |mana| {
        serde_json::from_value(serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000cb66","name":"Variable Base Witness","layout":"normal","mana_cost":mana,"type_line":"Instant","oracle_text":"Target creature has base toughness X until end of turn."})).unwrap()
    };
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = grammar.compile_with_path(&make("{X}"), &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let audits = grammar.audit_nodes(&make("{0}")).unwrap();
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.form == "Expr::AnnouncedX"
                && refusal.capability
                    == NodeCapability::Engine("an X that this program does not hold")
                && refusal.path.to_string().ends_with(".toughness"))
    );
}
