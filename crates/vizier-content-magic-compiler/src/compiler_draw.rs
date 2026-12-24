//! Typed controller draw and draw-then-discard abilities.

#[cfg(test)]
use crate::{AbilityAst, EffectRecipient, EffectSpec, NumberExpr};

#[cfg(test)]
pub(crate) fn controller_draw_spell(count: u16) -> (AbilityAst, &'static str, &'static str) {
    controller_draw_with_count(NumberExpr::Constant(i64::from(count)))
}

#[cfg(test)]
pub(crate) fn controller_draw_with_count(
    count: NumberExpr,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                count,
                recipient: EffectRecipient::AbilityController,
            })],
            None,
        ),
        "spell.controller_draw",
        "draw.controller_numeric",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectRecipient, EffectSpec, NumberExpr};
    use vizier_rules::{Operation, ProposalKind};

    fn source(name: &str, type_line: &str, oracle: &str) -> String {
        serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000d003",
            "name": name,
            "layout": "normal",
            "mana_cost": "{1}{U}",
            "type_line": type_line,
            "oracle_text": oracle,
        })
        .to_string()
    }

    fn assert_proposal_and_rendering(type_line: &str, oracle: &str, count: i64) {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for name in ["Generic Insight", "Unrelated Archive"] {
            let compiled =
                crate::compile_oracle_fixture(&source(name, type_line, oracle), &ruleset)
                    .expect("controller draw compiles without card identity");
            let ability = &compiled.abilities[0];
            let effects = match &ability.ast {
                AbilityAst::SpellEffects(spell) => {
                    assert!(spell.targets.is_empty());
                    &spell.effects
                }
                AbilityAst::ActivatedEffects {
                    effects, targets, ..
                } => {
                    assert!(targets.is_empty());
                    effects
                }
                other => panic!("unexpected ability: {other:?}"),
            };
            if !crate::catalog_builder::display::is_node_lowered(ability) {
                assert_eq!(
                    effects.as_slice(),
                    [EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                        count: NumberExpr::Constant(count),
                        recipient: EffectRecipient::AbilityController,
                    })]
                );
            }
            assert!(ability.program.operations.iter().any(|operation| matches!(
                operation,
                Operation::ConstInt { value, .. } if *value == count
            )));
            assert!(ability.program.operations.iter().any(|operation| matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    ..
                }
            )));
            assert!(!ability.program.operations.iter().any(|operation| matches!(
                operation,
                Operation::ValidateTarget { .. } | Operation::NativeCall { .. }
            )));
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
            crate::catalog_ability_shapes(&catalog).expect("typed decoding");
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(
                rendered.plain_text(&catalog).expect("rendered text"),
                oracle
            );
        }
    }

    pub(crate) fn assert_counted_controller_draw_contract() {
        crate::compiler_object_count::tests::colored_draws_compile_decode_and_render();
        crate::compiler::spell_cantrip::sequence_tests::assert_controller_draw_sequence_contract();
        spells_compile_counted_controller_draws_and_render();
        activated_draw_uses_the_same_counted_grammar();
    }

    fn spells_compile_counted_controller_draws_and_render() {
        for type_line in ["Instant", "Sorcery"] {
            for (oracle, count) in [
                ("Draw a card.", 1),
                ("Draw two cards.", 2),
                ("Draw three cards.", 3),
            ] {
                assert_proposal_and_rendering(type_line, oracle, count);
            }
        }
    }

    fn activated_draw_uses_the_same_counted_grammar() {
        for (oracle, count) in [("{T}: Draw three cards.", 3), ("{T}: Draw two cards.", 2)] {
            assert_proposal_and_rendering("Artifact", oracle, count);
        }
    }
}
