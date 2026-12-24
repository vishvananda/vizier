#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        AbilityZone, ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line,
        default_ruleset, ruleset_for_cards,
    };

    pub(crate) fn cycling_oracle_compiles_and_renders_from_typed_ability() {
        let base = default_ruleset().expect("ruleset");
        for (text, bare) in [
            (
                "Cycling {2} ({2}, Discard this card: Draw a card.)",
                "Cycling {2}",
            ),
            ("Cycling {U}", "Cycling {U}"),
            ("Cycling {1}{B}", "Cycling {1}{B}"),
        ] {
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-00000000c029","name":"Generic Cycler","layout":"normal","mana_cost":"{{3}}","type_line":"Creature — Beast","oracle_text":"{text}","power":"2","toughness":"2","keywords":["Cycling"]}}"#
            );
            let compiled = crate::compiler::compile_oracle_fixture(&source, &base)
                .expect("cycling Oracle text");
            let spec = &compiled.abilities[0].spec;
            assert_eq!(spec.active_zones, [AbilityZone::Hand]);
            assert_eq!(
                spec.activation
                    .as_ref()
                    .expect("cycling activation")
                    .source_disposition,
                crate::ActivationSourceDisposition::Cycle
            );
            let ruleset =
                ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("card ruleset");
            let catalog = build_catalog(vec![compiled], &ruleset).expect("catalog");
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).expect("plain text"), bare);
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::Standard)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert!(
                report
                    .plain_text(&catalog)
                    .expect("reminder text")
                    .starts_with(bare)
            );
        }
        let near_miss = r#"{"oracle_id":"00000000-0000-4000-8000-00000000c02a","name":"Generic Near Miss","layout":"normal","type_line":"Creature — Beast","oracle_text":"Recycling {2}","power":"2","toughness":"2","keywords":["Cycling"]}"#;
        assert!(compile_json_line(near_miss, &base).is_err());
    }
}
