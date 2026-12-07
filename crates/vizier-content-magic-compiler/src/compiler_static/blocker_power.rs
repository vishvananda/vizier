#[path = "lower_power.rs"]
pub(super) mod lower_power;

#[cfg(test)]
pub(crate) mod tests {
    use crate::{ReminderPolicy, RulesTextRenderer, StaticRestriction};

    pub(crate) fn blocker_power_thresholds_compile_decode_and_render_from_typed_ir() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for maximum_power in [0, 2, 7] {
            let clause = format!(
                "This creature can't be blocked by creatures with power {maximum_power} or less."
            );
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000f701",
                "name": format!("Generic Threshold {maximum_power}"),
                "layout": "normal", "mana_cost": "{2}", "type_line": "Creature — Beast",
                "oracle_text": clause, "power": "4", "toughness": "4"
            });
            let compiled =
                crate::compile_json_line(&source.to_string(), &ruleset).expect("compile");
            assert_eq!(
                crate::decode_static_restriction(&compiled.abilities[0].program),
                Ok(StaticRestriction::CantBeBlockedByBlockerPowerAtMost { maximum_power })
            );
            let evidence = crate::draft_evidence(&[compiled]).expect("draft evidence");
            let artifact =
                crate::compile_cardpack_artifact(&source.to_string(), &evidence).expect("artifact");
            let pack = crate::load_cardpack(&artifact).expect("decode restriction tag");
            assert_eq!(crate::encode_cardpack(&pack).expect("encode"), artifact);
            let catalog = pack.catalog;
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).expect("render"), clause);
        }
    }
}
