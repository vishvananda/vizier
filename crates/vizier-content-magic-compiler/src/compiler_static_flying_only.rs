//! Intrinsic blocker qualification, independent of a creature's own evasion.

pub(crate) fn block_only_flying() -> (crate::AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(crate::EffectSpec::StaticEffectDiscardMayTopdeck(
            crate::StaticRuleEffect::CanBlockOnlyFlying,
        )),
        "static.can_block_only_flying",
        "combat.flying_only_block_restriction",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{ReminderPolicy, RulesTextRenderer, StaticRestriction};

    pub(crate) fn flying_only_compiles_decodes_and_renders() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (name, oracle) in [
            (
                "Generic Sky Guard",
                "This creature can block only creatures with flying.",
            ),
            (
                "Generic Spider",
                "Reach\nThis creature can block only creatures with flying.",
            ),
            (
                "Generic Cloud",
                "Flying\nThis creature can block only creatures with flying.",
            ),
            (
                "Generic Named Guard",
                "Generic Named Guard can block only creatures with flying.",
            ),
        ] {
            let keywords: Vec<String> = oracle
                .lines()
                .filter(|line| matches!(*line, "Flying" | "Reach"))
                .map(str::to_owned)
                .collect();
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000f199",
                "name": name, "layout": "normal", "mana_cost": "{2}",
                "type_line": "Creature", "oracle_text": oracle,
                "power": "2", "toughness": "3", "keywords": keywords
            })
            .to_string();
            let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("compile");
            assert_eq!(
                crate::decode_static_restriction(&compiled.abilities.last().unwrap().program),
                Ok(StaticRestriction::CanBlockOnlyFlying)
            );
            let evidence = crate::draft_evidence(&[compiled]).expect("draft evidence");
            let artifact =
                crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
            let pack = crate::load_cardpack(&artifact).expect("decode restriction tag");
            assert_eq!(crate::encode_cardpack(&pack).unwrap(), artifact);
            let catalog = pack.catalog;
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert_eq!(
                crate::normalize_oracle_for_comparison(
                    &report.plain_text(&catalog).unwrap(),
                    &keywords
                )
                .unwrap(),
                crate::normalize_oracle_for_comparison(
                    &oracle.replace(name, "This creature"),
                    &keywords
                )
                .unwrap()
            );
        }
    }

    pub(crate) fn class_decoder_requires_one_unmodified_battlefield_restriction() {
        let ruleset = crate::default_ruleset().unwrap();
        for prefix in ["", "Flying\n", "Reach\n"] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000f199",
                "name": "Generic Sky Guard", "layout": "normal", "mana_cost": "{2}",
                "type_line": "Creature", "power": "2", "toughness": "3",
                "oracle_text": format!("{prefix}This creature can block only creatures with flying.")
            }).to_string();
            let compiled = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let artifact = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
            let catalog = crate::load_cardpack(&artifact).unwrap().catalog;
            let ability = catalog
                .abilities
                .iter()
                .find(|ability| crate::decode_block_only_flying(&catalog, ability))
                .unwrap();
            assert!(!crate::decode_cant_block(&catalog, ability));
            let mut altered = ability.clone();
            altered.active_zones.zones.clear();
            assert!(!crate::decode_block_only_flying(&catalog, &altered));
            let mut altered = ability.clone();
            altered
                .programs
                .continuous
                .push(ability.programs.continuous[0]);
            assert!(!crate::decode_block_only_flying(&catalog, &altered));
        }
    }
}
