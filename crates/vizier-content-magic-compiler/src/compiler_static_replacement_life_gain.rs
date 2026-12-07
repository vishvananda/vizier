//! Typed replacement for a fixed additive increase in life gain.
use crate::{AbilityAst, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr};
use vizier_rules::{Program, RestrictionKind};

pub(crate) fn increase_life_gain(amount: u32) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::Primitive(
            EffectPrimitive::IncreaseLifeGain {
                amount: NumberExpr::Constant(i64::from(amount)),
                recipient: EffectRecipient::AbilityController,
            },
        )),
        "replacement.increase_life_gain",
        "life.increase_gain",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::Primitive(EffectPrimitive::IncreaseLifeGain {
        amount: NumberExpr::Constant(amount),
        recipient: EffectRecipient::AbilityController,
    }) = effect
    else {
        return None;
    };
    (*amount >= 0).then(|| {
        crate::compiler_effects::constant_restriction_program(
            vec![*amount],
            RestrictionKind::IncreaseLifeGain,
        )
    })
}

#[cfg(test)]
pub(super) mod roundtrip_tests {
    use crate::*;
    use vizier_rules::{Operation, ProgramKind, RestrictionKind, ValueType};

    pub(crate) fn generic_increases_render_and_roundtrip() {
        for (amount, card_type) in [(0, "Artifact"), (1, "Creature"), (3, "Enchantment")] {
            let text =
                format!("If you would gain life, you gain that much life plus {amount} instead.");
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-000000008722","name":"Generic Life Increase","layout":"normal","type_line":"{card_type}","power":"2","toughness":"3","oracle_text":"{text}"}}"#
            );
            let card = compile_json_line(&source, &default_ruleset().unwrap()).unwrap();
            assert_eq!(
                crate::decode_static_restriction(&card.abilities[0].program),
                Ok(crate::StaticRestriction::IncreaseLifeGain { amount })
            );
            let evidence = draft_evidence(&[card]).unwrap();
            let bytes = compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = load_cardpack(&bytes).unwrap();
            assert_eq!(encode_cardpack(&loaded).unwrap(), bytes);
            let catalog = &loaded.catalog;
            let report = RulesTextRenderer::new(catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(catalog).unwrap(), text);
        }
        assert_eq!(RestrictionKind::IncreaseLifeGain.tag(), 130);
        assert_eq!(
            RestrictionKind::from_tag(130),
            Some(RestrictionKind::IncreaseLifeGain)
        );
    }

    pub(crate) fn decoder_refuses_invalid_increases_and_bindings() {
        let valid = crate::compiler_effects::constant_restriction_program(
            vec![2],
            RestrictionKind::IncreaseLifeGain,
        );
        assert_eq!(
            decode_static_restriction(&valid),
            Ok(StaticRestriction::IncreaseLifeGain { amount: 2 })
        );
        for mutation in 0..5 {
            let mut invalid = valid.clone();
            match mutation {
                0 => invalid.kind = ProgramKind::Resolution,
                1 => {
                    if let Operation::ConstInt { value, .. } = &mut invalid.operations[0] {
                        *value = -1;
                    }
                }
                2 => {
                    if let Operation::ConstInt { out, .. } = &mut invalid.operations[0] {
                        out.value_type = ValueType::Bool;
                    }
                }
                3 => {
                    if let Operation::EmitRestriction { inputs, .. } = &mut invalid.operations[1] {
                        inputs.clear();
                    }
                }
                4 => invalid.operations.push(Operation::Return),
                _ => unreachable!(),
            }
            assert!(
                decode_static_restriction(&invalid).is_err(),
                "mutation {mutation}"
            );
        }
    }
}
