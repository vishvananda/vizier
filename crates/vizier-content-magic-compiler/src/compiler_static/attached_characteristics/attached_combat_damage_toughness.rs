use super::{AbilityAst, EffectSpec, StaticPermanentEffect};

pub(crate) fn use_toughness(
    selector: crate::StaticPermanentSelector,
    power: i64,
    toughness: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector,
            effects: vec![
                StaticPermanentEffect::ModifyPowerToughness { power, toughness },
                StaticPermanentEffect::AssignCombatDamageEqualToToughness,
            ],
        }),
        "static.selected_permanent_effects",
        "continuous.selected_permanent_effects",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectSpec, StaticPermanentEffect};

    pub(crate) fn attached_combat_damage_uses_toughness_compiles_and_renders() {
        for (modifier, power, toughness) in [("+0/+2", 0, 2), ("+1/+3", 1, 3), ("-2/-0", -2, 0)] {
            let text = "Enchant creature\nEnchanted creature gets +0/+2 and assigns combat damage equal to its toughness rather than its power.\nEnchanted creature has \"{2}{W}: Untap this creature.\"".replace("+0/+2", modifier);
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000001701",
                "name": "Generic Toughness Aura",
                "layout": "normal",
                "mana_cost": "{2}{W}",
                "type_line": "Enchantment — Aura",
                "oracle_text": &text,
                "keywords": ["Enchant"]
            })
            .to_string();
            let ruleset = crate::default_ruleset().expect("ruleset");
            let compiled = crate::compile_json_line(&source, &ruleset).expect("compile Aura");
            assert!(matches!(
                compiled.abilities.iter().find(|ability| matches!(
                    &ability.ast,
                    AbilityAst::StaticEffects { effects, .. }
                        if effects.iter().any(|effect| matches!(
                            effect,
                            EffectSpec::StaticSelectedPermanentEffects { effects, .. }
                                if effects.contains(&StaticPermanentEffect::AssignCombatDamageEqualToToughness)
                        ))
                )).map(|ability| &ability.ast),
                Some(AbilityAst::StaticEffects { effects, .. })
                    if effects == &[EffectSpec::StaticSelectedPermanentEffects {
                        selector: super::super::attached_creature_selector(Vec::new()),
                        effects: vec![
                            StaticPermanentEffect::ModifyPowerToughness {
                                power,
                                toughness,
                            },
                            StaticPermanentEffect::AssignCombatDamageEqualToToughness,
                        ],
                    }]
            ));
            let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
            let artifact = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
            let pack = crate::load_cardpack(&artifact).expect("decode");
            let catalog = pack.catalog;
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).expect("rules text"), text);
        }
    }
}
