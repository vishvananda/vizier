use super::{AbilityAst, EffectSpec, StaticPermanentEffect, attached_creature_selector};

pub(crate) fn attached_creature_combat_prohibition() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector: attached_creature_selector(Vec::new()),
            effects: vec![
                StaticPermanentEffect::RestrictAttacking,
                StaticPermanentEffect::RestrictBlocking,
            ],
        }),
        "static.attached_combat_prohibition",
        "combat.attached_combat_prohibition",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{ReminderPolicy, RulesTextRenderer};
    use vizier_content_magic::{StaticOperation, decode_static_operations};

    pub(crate) fn attached_prohibition_compiles_decodes_roundtrips_and_renders() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for type_line in ["Enchantment — Aura", "Kindred Enchantment — Rebel Aura"] {
            let text = "Enchant creature\nEnchanted creature can't attack or block.";
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000f702",
                "name": "Generic Combat Restraint",
                "layout": "normal", "mana_cost": "{1}{W}",
                "type_line": type_line, "oracle_text": text, "keywords": ["Enchant"]
            })
            .to_string();
            let compiled = crate::compile_json_line(&source, &ruleset).expect("compile Aura");
            let static_ability = compiled.abilities.last().expect("static restriction");
            assert_eq!(
                decode_static_operations(&static_ability.program),
                Ok(vec![
                    StaticOperation::CantAttack,
                    StaticOperation::CantBlock
                ])
            );
            let AbilityAst::StaticEffects { effects, .. } = &static_ability.ast else {
                panic!("static ability");
            };
            let [EffectSpec::StaticSelectedPermanentEffects { selector, effects }] =
                effects.as_slice()
            else {
                panic!("selected restrictions");
            };
            assert_eq!(selector, &attached_creature_selector(Vec::new()));
            assert_eq!(
                effects,
                &[
                    StaticPermanentEffect::RestrictAttacking,
                    StaticPermanentEffect::RestrictBlocking
                ]
            );
            let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
            let artifact = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
            let pack = crate::load_cardpack(&artifact).expect("decode");
            assert_eq!(crate::encode_cardpack(&pack).expect("encode"), artifact);
            let catalog = pack.catalog;
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).expect("rules text"), text);
        }
    }
}
