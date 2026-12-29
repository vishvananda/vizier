//! Exponential Growth's announced count uses the explicit doubling change.
use super::*;
use crate::oracle_node::{CompilePath, NodeAbility};
use vizier_rules::{IntegerFunction, QueryKind};

fn printed_source() -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "18616f70-e30c-4ff7-b62a-55939a96ca1b",
        "name": "Exponential Growth", "layout": "normal",
        "mana_cost": "{X}{X}{G}{G}", "type_line": "Sorcery",
        "oracle_text": "Until end of turn, double target creature's power X times.",
        "keywords": ["Double"]
    }))
    .unwrap()
}

#[test]
fn printed_announced_doubling_uses_signed_checked_arithmetic() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = printed_source();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let audits = compiler.audit_nodes(&source).unwrap();
    let [audit] = audits.as_slice() else {
        panic!("{audits:?}")
    };
    let Some(node @ NodeAbility::Spell(_)) = &audit.lowered else {
        panic!("{audit:?}")
    };
    assert!(node.keyword_actions().contains("Double"));
    let ability = &card.abilities[0];
    assert_eq!(ability.spec.targets.len(), 1);
    assert_eq!(ability.continuous_programs.len(), 1);
    let program = &ability.program;
    let ops = &program.operations;
    let powers: Vec<_> = ops
        .iter()
        .filter_map(|op| {
            if let Operation::Query {
                out,
                kind: QueryKind::TargetPower | QueryKind::ObjectPower,
                ..
            } = op
            {
                Some(*out)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(powers.len(), 1, "{ops:#?}");
    for count in [
        ops.iter()
            .filter(|op| {
                matches!(
                    op,
                    Operation::IntegerFunction {
                        function: IntegerFunction::Power,
                        ..
                    }
                )
            })
            .count(),
        ops.iter()
            .filter(|op| matches!(op, Operation::CheckedSubtract { .. }))
            .count(),
        ops.iter()
            .filter(|op| matches!(op, Operation::CheckedMultiply { .. }))
            .count(),
    ] {
        assert_eq!(count, 1, "{ops:#?}");
    }
    let (power_out, inputs) = ops
        .iter()
        .find_map(|op| {
            if let Operation::IntegerFunction {
                out,
                function: IntegerFunction::Power,
                inputs,
            } = op
            {
                Some((*out, inputs))
            } else {
                None
            }
        })
        .expect("power function");
    assert_eq!(inputs.len(), 2);
    assert!(
        ops.iter()
            .any(|op| matches!(op, Operation::ConstInt { out, value: 2 } if *out == inputs[0]))
    );
    assert!(
        program.parameters.contains(&inputs[1]),
        "exponent must be announced X: {ops:#?}"
    );
    let delta = ops
        .iter()
        .find_map(|op| {
            if let Operation::CheckedSubtract { out, left, right } = op
                && *left == power_out
                && ops
                    .iter()
                    .any(|op| matches!(op, Operation::ConstInt { out, value: 1 } if out == right))
            {
                Some(*out)
            } else {
                None
            }
        })
        .expect("checked 2^X - 1");
    let bonus = ops
        .iter()
        .find_map(|op| {
            if let Operation::CheckedMultiply { out, left, right } = op
                && *left == powers[0]
                && *right == delta
            {
                Some(*out)
            } else {
                None
            }
        })
        .expect("signed target power times factor");
    assert!(
        !ops.iter().any(|op| matches!(op,
            Operation::CheckedSubtractFloorZero { left, .. } if *left == powers[0] || *left == bonus
        )),
        "target power and bonus must retain their sign: {ops:#?}"
    );
    assert!(
        ops.iter().any(
            |op| matches!(op, Operation::Capture { capture_tag: 1, value } if *value == bonus)
        )
    );
    let zero = ops
        .iter()
        .find_map(|op| {
            if let Operation::Capture {
                capture_tag: 2,
                value,
            } = op
            {
                Some(*value)
            } else {
                None
            }
        })
        .expect("captured toughness modifier");
    assert!(
        ops.iter()
            .any(|op| matches!(op, Operation::ConstInt { out, value: 0 } if *out == zero))
    );
    assert!(
        ability.continuous_programs[0]
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::EmitContribution {
                    kind: ContributionKind::ModifyPowerToughness,
                    ..
                }
            ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn schema_248_double_stats_accepts_announced_x_and_rejects_unowned_counts() {
    let change: ir::Change = serde_json::from_value(serde_json::json!({
        "kind": "DoubleStats", "args": { "stats": "Power", "times": { "kind": "AnnouncedX" } }
    }))
    .unwrap();
    let ir::Change::DoubleStats { stats, times } = change else {
        panic!("DoubleStats")
    };
    assert!(matches!(times, ir::Expr::AnnouncedX));
    assert_eq!(double_axes(&stats, &times), Some((true, false)));
    for count in [0, 2, 3] {
        assert_eq!(double_axes(&stats, &ir::Expr::Constant(count)), None);
    }
}
