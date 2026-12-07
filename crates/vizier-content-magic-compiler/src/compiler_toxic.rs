//! Toxic contributes its printed value to combat damage's poison consequence.
use std::collections::BTreeSet;

use vizier_rules::{ContributionKind, Operation, Program, ProgramKind, Register, ValueType};

pub(super) fn toxic(amount: u32) -> (crate::AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(crate::EffectSpec::Toxic(amount)),
        "keyword.toxic",
        "toxic.combat_damage_poison",
    )
}

pub(super) fn program(amount: u32) -> Program {
    let value = Register::new(0, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstInt {
                out: value,
                value: i64::from(amount),
            },
            Operation::EmitContribution {
                kind: ContributionKind::Toxic,
                inputs: vec![value],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn validate_source_keyword(
    card: &crate::source::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if card
        .keywords
        .iter()
        .any(|keyword| keyword.eq_ignore_ascii_case("Toxic"))
        && !abilities
            .iter()
            .any(|ability| ability.mechanic_id == "toxic.combat_damage_poison")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 5,
            detail: "Toxic requires its printed numeric value".to_owned(),
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        ReminderPolicy, RulesTextRenderer, StaticOperation, build_catalog, compile_json_line,
        default_ruleset, ruleset_for_cards,
    };

    pub(crate) fn numeric_values_compile_decode_and_render() {
        let base = default_ruleset().unwrap();
        for (text, expected, rendered_text) in [
            ("Toxic 0", vec![0], "Toxic 0"),
            ("Toxic 1", vec![1], "Toxic 1"),
            ("Toxic 2", vec![2], "Toxic 2"),
            ("Toxic 3", vec![3], "Toxic 3"),
            ("Toxic 12", vec![12], "Toxic 12"),
            ("Flying, toxic 2", vec![2], "Flying\nToxic 2"),
            ("Toxic 2, flying", vec![2], "Toxic 2\nFlying"),
            ("Toxic 1\nToxic 2", vec![1, 2], "Toxic 1\nToxic 2"),
            (
                "Toxic 2 (Players dealt combat damage by this creature also get two poison counters.)",
                vec![2],
                "Toxic 2",
            ),
        ] {
            let keywords = if text.starts_with("Flying") {
                vec!["Flying", "Toxic"]
            } else if text.contains("flying") {
                vec!["Toxic", "Flying"]
            } else {
                vec!["Toxic"]
            };
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000a701",
                "name": "Generic Toxic Subject", "layout": "normal", "type_line": "Creature — Scout",
                "oracle_text": text, "power": "3", "toughness": "4", "keywords": keywords,
            }).to_string();
            let compiled = compile_json_line(&source, &base).expect("numeric toxic compiles");
            let amounts = compiled
                .abilities
                .iter()
                .filter_map(
                    |ability| match crate::decode_static_operation(&ability.program) {
                        Ok(StaticOperation::Toxic { amount }) => Some(amount),
                        _ => None,
                    },
                )
                .collect::<Vec<_>>();
            assert_eq!(amounts, expected);
            let ruleset = ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
            let catalog = build_catalog(vec![compiled], &ruleset).unwrap();
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            let plain = rendered.plain_text(&catalog).unwrap();
            assert_eq!(plain, rendered_text);
        }
    }

    pub(crate) fn malformed_values_and_unprinted_keyword_reject() {
        for text in [
            "",
            "Toxic",
            "Toxic -1",
            "Toxic X",
            "Toxic 2 damage",
            "Toxic 4294967296",
            "Toxic +2",
        ] {
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-00000000a702","name":"Generic Invalid Subject","layout":"normal","type_line":"Creature","oracle_text":"{text}","power":"1","toughness":"1","keywords":["Toxic"]}}"#
            );
            assert!(
                compile_json_line(&source, &default_ruleset().unwrap()).is_err(),
                "{text}"
            );
        }
        assert_eq!(
            vizier_rules::ContributionKind::from_tag(39),
            Some(ContributionKind::Toxic)
        );
    }
}
