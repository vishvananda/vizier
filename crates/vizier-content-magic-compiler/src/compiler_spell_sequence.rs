//! Regression coverage for the shared spell-cantrip owner.
#[cfg(test)]
use crate::{AbilityAst, EffectRecipient, EffectSpec, NumberExpr};

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use vizier_rules::{Operation, ProposalKind};

    fn source(type_line: &str, oracle: &str) -> String {
        serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000d04",
            "name": "Generic Effect Cantrip",
            "layout": "normal",
            "mana_cost": "{U}",
            "type_line": type_line,
            "oracle_text": oracle,
        })
        .to_string()
    }

    pub(crate) fn targeted_spell_effect_and_draw_resolve_as_one_ability() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (type_line, effect) in [
            ("Instant", "Tap target creature."),
            (
                "Instant",
                "Target blocking creature gets +2/+2 until end of turn.",
            ),
            ("Sorcery", "Target creature can't be blocked this turn."),
            ("Sorcery", "Target creature gains flying until end of turn."),
        ] {
            let oracle = format!("{effect}\nDraw a card.");
            let compiled =
                crate::compiler::compile_oracle_fixture(&source(type_line, &oracle), &ruleset)
                    .expect("effect cantrip compiles");

            assert_eq!(compiled.abilities.len(), 1, "{oracle}");
            let ability = &compiled.abilities[0];
            let AbilityAst::SpellEffects(spell) = &ability.ast else {
                panic!("expected one spell ability for {oracle}");
            };
            assert_eq!(spell.targets.len(), 1, "{oracle}");
            assert_eq!(spell.effects.len(), 2, "{oracle}");
            assert!(matches!(
                spell.effects.last(),
                Some(EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                    count: NumberExpr::Constant(1),
                    recipient: EffectRecipient::AbilityController,
                }))
            ));
            assert!(
                ability.program.operations.iter().any(|operation| matches!(
                    operation,
                    Operation::ProposeEvent {
                        kind: ProposalKind::Draw,
                        ..
                    }
                )),
                "draw proposal missing for {oracle}"
            );

            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(
                rendered.plain_text(&catalog).expect("rendered text"),
                oracle
            );
        }
    }

    pub(crate) fn cantrip_artifact_and_rendered_source_preserve_programs() {
        let ruleset = crate::default_ruleset().unwrap();
        for effect in [
            "Tap target creature.",
            "Target blocking creature gets +4/+4 until end of turn.",
            "Target creature can't be blocked this turn.",
            "Target creature gains flying until end of turn.",
        ] {
            let oracle = format!("{effect}\nDraw a card.");
            let source = source("Instant", &oracle);
            let compiled = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            crate::catalog_ability_shapes(&loaded.catalog).unwrap();
            let text = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                .render_card(loaded.catalog.cards[0].id)
                .plain_text(&loaded.catalog)
                .unwrap();
            assert_eq!(text, oracle);
        }
    }
    pub(crate) fn spell_clauses_with_a_draw_suffix_compile_as_one_resolution() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (type_line, first_clause) in [
            (
                "Instant",
                "Attacking creatures get -2/-0 until end of turn.",
            ),
            ("Instant", "Counter target spell."),
            ("Instant", "Counter target artifact spell."),
            (
                "Instant",
                "Counter target spell unless its controller pays {1}.",
            ),
            ("Instant", "Counter target creature spell."),
            ("Sorcery", "Destroy all enchantments."),
        ] {
            for (count, draw) in [(1, "Draw a card."), (2, "Draw two cards.")] {
                let text = format!("{first_clause}\n{draw}");
                let compiled = crate::compile_oracle_fixture(&source(type_line, &text), &ruleset)
                    .expect("composed spell compiles");
                let spell_abilities = compiled
                    .abilities
                    .iter()
                    .filter(|ability| ability.spec.kind == crate::AbilityKind::Spell)
                    .collect::<Vec<_>>();
                assert_eq!(spell_abilities.len(), 1, "{text}");
                let mechanic = spell_abilities[0].mechanic_id.clone();
                let AbilityAst::SpellEffects(spell) = &spell_abilities[0].ast else {
                    panic!("spell effects AST expected for {text}");
                };
                assert!(matches!(
                    spell.effects.last(),
                    Some(EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                        count: crate::NumberExpr::Constant(actual),
                        recipient: EffectRecipient::AbilityController,
                    })) if *actual == count
                ));
                let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
                let bytes =
                    crate::compile_oracle_fixture_artifact(&source(type_line, &text), &evidence)
                        .unwrap();
                let loaded = crate::load_cardpack(&bytes).unwrap();
                assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
                let catalog = &loaded.catalog;
                let report = crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
                    .render_card(catalog.cards[0].id);
                assert!(
                    report.errors.is_empty(),
                    "render errors: {:?}",
                    report.errors
                );
                let rendered = report.plain_text(catalog).expect("rendered text");
                assert_eq!(rendered, text, "mechanic={mechanic:?}");
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod opponent_tests {

    pub(crate) fn verify() {
        pump_draw_artifact_and_rules_text_roundtrip();
        compiled_spell_applies_opponent_pump_then_draws();
    }

    fn source(text: &str) -> String {
        serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000008821",
            "name": "Generic Pump Draw Spell",
            "layout": "normal",
            "mana_cost": "{U}",
            "type_line": "Instant",
            "oracle_text": text,
            "keywords": [],
            "colors": ["U"],
            "color_identity": ["U"]
        })
        .to_string()
    }

    fn pump_draw_artifact_and_rules_text_roundtrip() {
        let rules = crate::default_ruleset().expect("ruleset");
        for text in [
            "Creatures your opponents control get -4/-0 until end of turn.\nDraw a card.",
            "Creatures your opponents control get -2/-0 until end of turn.\nDraw a card.",
            "Creatures your opponents control get -1/-0 until end of turn.\nDraw two cards.",
            "Creatures your opponents control get -2/-0 until end of turn.\nDraw a card.\nCycling {2}",
        ] {
            let original = source(text);
            let card = crate::compile_json_line(&original, &rules).expect("compile sequence");
            let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("evidence");
            let bytes = crate::compile_cardpack_artifact(&original, &evidence).expect("artifact");
            let loaded = crate::load_cardpack(&bytes).expect("load");
            assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), bytes);
            let renderer =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None);
            let text_from_ir = renderer
                .render_card(loaded.catalog.cards[0].id)
                .plain_text(&loaded.catalog)
                .expect("source-blind text");
            assert_eq!(text_from_ir, text);
        }
    }

    fn compiled_spell_applies_opponent_pump_then_draws() {
        let source = serde_json::json!({
            "oracle_id": "88ce2017-83a6-4b55-afba-371875bf2172",
            "name": "Blinding Spray",
            "layout": "normal",
            "mana_cost": "{4}{U}",
            "type_line": "Instant",
            "oracle_text": "Creatures your opponents control get -4/-0 until end of turn.\nDraw a card.",
            "keywords": [],
            "colors": ["U"],
            "color_identity": ["U"],
            "set": "KTK",
            "collector_number": "32"
        })
        .to_string();
        let compiled =
            crate::compile_json_line(&source, &crate::default_ruleset().expect("ruleset"))
                .expect("spell effects compile");
        assert_eq!(compiled.abilities.len(), 1);
        let program = &compiled.abilities[0].program;
        let operations = &program.operations;
        let pump = operations
            .iter()
            .position(|operation| matches!(operation, vizier_rules::Operation::ForEach { .. }))
            .expect("pump iteration");
        let draw = operations
            .iter()
            .position(|operation| {
                matches!(
                    operation,
                    vizier_rules::Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::Draw,
                        ..
                    }
                )
            })
            .expect("draw proposal");
        assert!(pump < draw, "the draw follows the creature power reduction");
        let vizier_rules::Operation::ProposeEvent {
            inputs: draw_inputs,
            ..
        } = &operations[draw]
        else {
            unreachable!("draw proposal located above")
        };
        assert!(program.parameters.contains(&draw_inputs[0]));
        assert_eq!(draw_inputs[0].value_type, vizier_rules::ValueType::Player);
        assert!(
            !operations
                .iter()
                .any(|operation| matches!(operation, vizier_rules::Operation::NativeCall { .. }))
        );
    }
}
