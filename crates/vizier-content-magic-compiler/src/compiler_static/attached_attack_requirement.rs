//! Attached creature modifiers with an attack-each-combat requirement.
use crate::{AbilityAst, EffectSpec, StaticPermanentEffect};

#[cfg(test)]
pub(crate) mod tests {

    pub(crate) fn attached_pump_and_attack_requirement_compiles_and_renders() {
        let oracle_text =
            "Enchant creature\nEnchanted creature gets +3/+3 and attacks each combat if able.";
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000000185",
            "name":"Any Attacking Aura",
            "layout":"normal",
            "mana_cost":"{2}{R}",
            "type_line":"Enchantment — Aura",
            "oracle_text":oracle_text,
            "colors":["R"],
            "keywords":["Enchant"]
        })
        .to_string();
        let base = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source, &base).expect("Aura compile");
        let linked =
            crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("link Aura");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let ability = catalog
            .abilities
            .iter()
            .find(|ability| !ability.static_contributions.is_empty())
            .expect("attached static contribution");
        let contribution = ability.static_contributions.first().expect("contribution");
        let static_operations = catalog
            .static_operations(contribution.program)
            .unwrap_or_else(|error| {
                panic!(
                    "typed static operations {error:?}: {:#?}",
                    catalog.program(contribution.program)
                )
            });
        assert_eq!(
            static_operations,
            &[
                crate::StaticOperation::ModifyPowerToughness {
                    power: 3,
                    toughness: 3,
                    keyword: None,
                },
                crate::StaticOperation::AttacksEachCombatIfAble,
            ],
        );
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rules text"),
            oracle_text
        );
    }
}

pub(crate) fn require_each_combat() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector: super::attached_creature_selector(Vec::new()),
            effects: vec![StaticPermanentEffect::RequireAttackEachCombatIfAble],
        }),
        "static.selected_permanent_effects",
        "continuous.selected_permanent_effects",
    )
}

#[cfg(test)]
pub(crate) mod requirement_tests {
    use crate::{AbilityAst, EffectSpec, StaticPermanentEffect};

    pub(crate) fn attached_attack_requirement_compiles_and_renders() {
        let text = "Enchant creature\nEnchanted creature attacks each combat if able.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f714",
            "name": "Generic Forced Attack Aura",
            "layout": "normal",
            "mana_cost": "{2}{R}",
            "type_line": "Enchantment — Aura",
            "oracle_text": text,
            "keywords": ["Enchant"]
        })
        .to_string();
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source, &ruleset).expect("compile Aura");
        assert!(matches!(
            compiled.abilities.last().map(|ability| &ability.ast),
            Some(AbilityAst::StaticEffects { effects, .. })
                if effects == &[EffectSpec::StaticSelectedPermanentEffects {
                    selector: super::super::attached_creature_selector(Vec::new()),
                    effects: vec![StaticPermanentEffect::RequireAttackEachCombatIfAble],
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
