//! Bloodrush is an ability word (CR 207.2c), not a new cost or effect.
//! The ordinary activation owns hand access, source discard, and target legality.
#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        AbilityZone, ActivationSourceDisposition, ReminderPolicy, RulesTextRenderer, build_catalog,
        compile_json_line, default_ruleset, ruleset_for_cards,
    };

    pub(crate) fn bloodrush_compiles_and_renders_from_typed_activation() {
        let base = default_ruleset().expect("ruleset");
        for (cost, stats) in [
            ("{R}", "+2/+1"),
            ("{G}", "+3/+2"),
            ("{R}", "+3/+3"),
            ("{1}{G}", "+2/+4"),
            ("{2}{R}", "+5/+1"),
        ] {
            let oracle = format!(
                "Bloodrush — {cost}, Discard this card: Target attacking creature gets {stats} until end of turn."
            );
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000002072",
                "name": "Generic Bloodrush Subject", "layout": "normal",
                "type_line": "Creature — Beast", "power": "2", "toughness": "3",
                "oracle_text": oracle, "keywords": ["Bloodrush"],
            })
            .to_string();
            let compiled = compile_json_line(&source, &base).expect("Oracle compilation");
            assert_eq!(
                compiled.abilities.len(),
                1,
                "ability word adds no intrinsic keyword"
            );
            let spec = &compiled.abilities[0].spec;
            let activation = spec.activation.as_ref().expect("bloodrush activation");
            assert_eq!(
                activation.source_disposition,
                ActivationSourceDisposition::Discard
            );
            assert_eq!(spec.active_zones, [AbilityZone::Hand]);
            assert_eq!(spec.targets.len(), 1);
            let ruleset =
                ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("ruleset");
            let catalog = build_catalog(vec![compiled], &ruleset).expect("catalog");
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(
                report.plain_text(&catalog).expect("typed rendering"),
                oracle
            );
        }
    }
}
