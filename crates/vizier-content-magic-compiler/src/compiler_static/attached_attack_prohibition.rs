//! Attack-only attachment restrictions reuse the selected combat rule.
#[cfg(test)]
pub(crate) mod tests {
    use crate::compiler_static::attached_creature_selector;
    use crate::{AbilityAst, EffectSpec, ReminderPolicy, RulesTextRenderer, StaticPermanentEffect};
    use vizier_content_magic::{StaticOperation, decode_static_operations};

    pub(crate) fn assert_contract() {
        attack_only_compiles_decodes_roundtrips_and_renders();
    }

    fn attack_only_compiles_decodes_roundtrips_and_renders() {
        let ruleset = crate::default_ruleset().unwrap();
        for (type_line, text) in [
            (
                "Enchantment — Aura",
                "Enchant creature\nEnchanted creature can't attack.",
            ),
            (
                "Kindred Enchantment — Rebel Aura",
                "Enchant creature\nEnchanted creature can't attack.",
            ),
            (
                "Creature — Licid",
                "{W}, {T}: This creature loses this ability and becomes an Aura enchantment with enchant creature. Attach it to target creature. You may pay {W} to end this effect.\nEnchanted creature can't attack.",
            ),
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000f722",
                "name": "Generic Attack Restraint", "layout": "normal",
                "mana_cost": "{2}{W}", "type_line": type_line,
                "oracle_text": text, "power": "2", "toughness": "2"
            })
            .to_string();
            let compiled = crate::compile_json_line(&source, &ruleset).unwrap();
            let ability = compiled.abilities.last().unwrap();
            assert_eq!(
                decode_static_operations(&ability.program),
                Ok(vec![StaticOperation::CantAttack])
            );
            let AbilityAst::StaticEffects { effects, .. } = &ability.ast else {
                panic!("static ability");
            };
            assert_eq!(
                effects,
                &[EffectSpec::StaticSelectedPermanentEffects {
                    selector: attached_creature_selector(Vec::new()),
                    effects: vec![StaticPermanentEffect::RestrictAttacking],
                }]
            );
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let pack = crate::load_cardpack(&artifact).unwrap();
            assert_eq!(crate::encode_cardpack(&pack).unwrap(), artifact);
            let report = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
                .render_card(pack.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
        }
    }
}
