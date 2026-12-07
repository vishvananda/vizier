//! Spell instructions that combine a combat restriction with a controller draw.

#[cfg(test)]
use crate::{AbilityAst, EffectRecipient, EffectSpec};

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn assert_composed_draw_contract() {
        compiled_spell_applies_unblockable_and_draw_effects();
        generic_composed_draw_counts_round_trip_through_rules_text();
    }

    fn compiled_spell_applies_unblockable_and_draw_effects() {
        let source = serde_json::json!({
            "oracle_id": "2516949d-75bb-4aea-a41d-0298bb129471",
            "name": "Slip Through Space",
            "layout": "normal",
            "mana_cost": "{U}",
            "type_line": "Sorcery",
            "keywords": ["Devoid"],
            "set": "OGW",
            "collector_number": "47",
            "color_identity": ["U"],
            "oracle_text": "Devoid (This card has no color.)\nTarget creature can't be blocked this turn.\nDraw a card."
        })
        .to_string();
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source, &ruleset).expect("compiled spell");
        let ability = &compiled.abilities[0];
        assert!(matches!(
            &ability.ast,
            AbilityAst::SpellEffects(spell)
                if spell.targets.len() == 1
                    && spell.effects.as_slice() == [
                        EffectSpec::CantBeBlockedUntilEndOfTurn { recipient: EffectRecipient::Target },
                        EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                            count: crate::NumberExpr::Constant(1),
                            recipient: crate::EffectRecipient::AbilityController,
                        })
                    ]
        ));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateContinuousEffect,
                ..
            }
        )));
        assert!(ability.program.operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Draw,
                ..
            }
        )));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        crate::catalog_ability_shapes(&catalog).expect("typed decoder accepts composed spell");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rendered text"),
            "Devoid\nTarget creature can't be blocked this turn.\nDraw a card."
        );
    }

    fn generic_composed_draw_counts_round_trip_through_rules_text() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for draw in ["Draw two cards.", "Draw three cards."] {
            let oracle = format!("Target creature can't be blocked this turn.\n{draw}");
            let mut source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000007289",
                "name": "Generic Combat Insight",
                "layout": "normal", "mana_cost": "{U}", "type_line": "Instant",
                "oracle_text": oracle,
            });
            let compiled = crate::compile_json_line(&source.to_string(), &ruleset)
                .expect("generic composition");
            let original = compiled.abilities[0].clone();
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
            crate::catalog_ability_shapes(&catalog).expect("typed decoder");
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
                .plain_text(&catalog)
                .expect("complete rules text");
            assert_eq!(rendered, oracle);
            source["name"] = serde_json::Value::String("Unrelated Combat Insight".to_owned());
            let renamed = crate::compile_json_line(&source.to_string(), &ruleset)
                .expect("renamed card compiles independently of identity");
            assert_eq!(renamed.abilities[0].spec, original.spec);
            assert_eq!(renamed.abilities[0].program, original.program);
            assert_eq!(
                renamed.abilities[0].continuous_programs,
                original.continuous_programs
            );
        }
    }
}
