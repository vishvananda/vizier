use super::*;
use crate::{
    ReminderPolicy, RulesTextRenderer, StaticOperation, build_catalog, compile_json_line,
    default_ruleset, ruleset_for_cards,
};

fn source(text: &str, keywords: &[&str]) -> String {
    serde_json::json!({"oracle_id": "00000000-0000-4000-8000-00000000b701", "name": "Generic Bloodthirst Subject",
        "layout": "normal", "type_line": "Creature", "oracle_text": text, "power": "2", "toughness": "2", "keywords": keywords}).to_string()
}

pub(crate) fn values_composition_and_repeated_instances_compile_render_and_roundtrip() {
    let base = default_ruleset().unwrap();
    for (text, amounts, rendered) in [
        ("Bloodthirst 0", vec![Some(0)], "Bloodthirst 0"),
        (
            "Bloodthirst 1 (If an opponent was dealt damage this turn, this creature enters with a +1/+1 counter on it.)",
            vec![Some(1)],
            "Bloodthirst 1",
        ),
        ("Bloodthirst 3", vec![Some(3)], "Bloodthirst 3"),
        ("Bloodthirst 12", vec![Some(12)], "Bloodthirst 12"),
        ("Bloodthirst X", vec![None], "Bloodthirst X"),
        (
            "Bloodthirst 1 (If an opponent was dealt damage this turn, this creature enters with a +1/+1 counter on it.)\nFlying",
            vec![Some(1)],
            "Bloodthirst 1\nFlying",
        ),
        (
            "Bloodthirst 1\nFirst strike",
            vec![Some(1)],
            "Bloodthirst 1\nFirst strike",
        ),
        (
            "Bloodthirst 1\nFlanking",
            vec![Some(1)],
            "Bloodthirst 1\nFlanking",
        ),
        (
            "Bloodthirst 6\nFlying",
            vec![Some(6)],
            "Bloodthirst 6\nFlying",
        ),
        (
            "Bloodthirst 1\nIslandwalk",
            vec![Some(1)],
            "Bloodthirst 1\nIslandwalk",
        ),
        (
            "Bloodthirst 2\nLifelink",
            vec![Some(2)],
            "Bloodthirst 2\nLifelink",
        ),
        (
            "Bloodthirst 2\nMenace",
            vec![Some(2)],
            "Bloodthirst 2\nMenace",
        ),
        (
            "Bloodthirst 2\nTrample",
            vec![Some(2)],
            "Bloodthirst 2\nTrample",
        ),
        (
            "Bloodthirst 1\nBloodthirst 2\nBloodthirst X",
            vec![Some(1), Some(2), None],
            "Bloodthirst 1\nBloodthirst 2\nBloodthirst X",
        ),
    ] {
        // Metadata order differs from the printed clause order on purpose.
        let mut keywords = [
            "Flying",
            "First strike",
            "Flanking",
            "Islandwalk",
            "Lifelink",
            "Menace",
            "Trample",
        ]
        .into_iter()
        .filter(|keyword| text.contains(keyword))
        .collect::<Vec<_>>();
        keywords.push("Bloodthirst");
        if text.contains("Islandwalk") {
            keywords.insert(0, "Landwalk");
        }
        let json = source(text, &keywords);
        let card = compile_json_line(&json, &base).expect("compile bloodthirst");
        let decoded = card
            .abilities
            .iter()
            .filter_map(|a| match crate::decode_static_operation(&a.program) {
                Ok(StaticOperation::Bloodthirst { amount }) => Some(amount),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(decoded, amounts);
        for a in &card.abilities {
            vizier_rules::verify(&a.program, &vizier_rules::NativeRegistry::default()).unwrap();
        }
        let linked = ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
        let catalog = build_catalog(vec![card.clone()], &linked).unwrap();
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), rendered);
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&json, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
    }
}

pub(crate) fn malformed_values_and_nearby_ir_are_rejected() {
    let base = default_ruleset().unwrap();
    for text in [
        "",
        "Bloodthirst",
        "Bloodthirst -1",
        "Bloodthirst +1",
        "Bloodthirst x",
        "Bloodthirst 1 damage",
        "Bloodthirst 4294967296",
    ] {
        assert!(
            compile_json_line(&source(text, &["Bloodthirst"]), &base).is_err(),
            "{text}"
        );
    }
    for amount in [Some(0), Some(2), None] {
        let original = program(amount);
        assert_eq!(
            crate::decode_static_operation(&original).unwrap(),
            StaticOperation::Bloodthirst { amount }
        );
        for mutation in 0..5 {
            let mut bad = original.clone();
            match mutation {
                0 => bad.kind = ProgramKind::Resolution,
                1 => {
                    if let Operation::Query { inputs, .. } = &mut bad.operations[1] {
                        inputs.clear();
                    }
                }
                2 => {
                    if let Operation::ConstInt { value, .. } = &mut bad.operations[2] {
                        *value = crate::CounterKind::Poison.runtime_tag();
                    }
                }
                3 => {
                    for op in &mut bad.operations {
                        if let Operation::CompareInt { comparison, .. } = op {
                            *comparison = IntegerComparison::GreaterThanOrEqual;
                        }
                    }
                }
                _ => {
                    for op in &mut bad.operations {
                        if let Operation::If {
                            else_operations, ..
                        } = op
                        {
                            else_operations.push(Operation::Return);
                        }
                    }
                }
            }
            assert!(
                crate::decode_static_operation(&bad).is_err(),
                "{mutation}: {bad:?}"
            );
        }
    }
    assert_eq!(QueryKind::OpponentsDamageThisTurn.tag(), 65);
    assert_eq!(
        QueryKind::from_tag(65),
        Some(QueryKind::OpponentsDamageThisTurn)
    );
    assert_eq!(QueryKind::from_tag(255), None);
}
