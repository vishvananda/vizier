#[cfg(test)]
pub(crate) mod tests {
    use crate::{EffectSpec, GrantedKeyword, StaticPermanentEffect, TargetSpecPredicate};

    pub(crate) fn enchant_creature_with_another_aura_requires_existing_aura_attachment() {
        let rules = crate::default_ruleset().expect("ruleset");
        let source = serde_json::json!({
            "oracle_id": "0f5ac364-447b-4c43-9aed-6098dc0bab82",
            "name": "Daybreak Coronet",
            "layout": "normal",
            "mana_cost": "{W}{W}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature with another Aura attached to it\nEnchanted creature gets +3/+3 and has first strike, vigilance, and lifelink. (Damage dealt by the creature also causes its controller to gain that much life.)",
            "keywords": ["Enchant"],
            "set": "FUT",
            "collector_number": "21",
            "power": null,
            "toughness": null
        })
        .to_string();
        let compiled = crate::compile_json_line(&source, &rules).expect("compile Aura selector");

        assert!(matches!(
            compiled.abilities[0].spec.targets.as_slice(),
            [target] if target.predicate == TargetSpecPredicate::CreatureWithAttachedAura
        ));
        assert!(compiled.abilities.iter().any(|ability| matches!(
            ability.spec.effects.as_slice(),
            [EffectSpec::StaticSelectedPermanentEffects { selector, effects }]
                if selector.attached_to_source()
                    && effects == &[
                        StaticPermanentEffect::ModifyPowerToughness { power: 3, toughness: 3 },
                        StaticPermanentEffect::GrantKeyword(GrantedKeyword::FirstStrike),
                        StaticPermanentEffect::GrantKeyword(GrantedKeyword::Vigilance),
                        StaticPermanentEffect::GrantKeyword(GrantedKeyword::Lifelink),
                    ]
        )));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled))
            .expect("link Aura card ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("build Aura catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
    }
}
