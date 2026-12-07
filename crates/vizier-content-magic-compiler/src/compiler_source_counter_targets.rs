#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn counter_bounded_destruction_roundtrips_and_renders() {
        for (kind, subject, target) in [
            ("Enchantment", "this enchantment", "lands"),
            ("Artifact", "this artifact", "creatures"),
        ] {
            let text = format!(
                "{{R}}, Sacrifice {subject}: Destroy up to X target {target}, where X is the number of verse counters on {subject}."
            );
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000001392", "name":"Generic Counter Expenditure", "layout":"normal", "type_line":kind, "oracle_text":text}).to_string();
            let card =
                crate::compile_json_line(&source, &crate::default_ruleset().unwrap()).unwrap();
            assert_eq!(
                card.abilities[0].spec.targets[0].count_binding,
                crate::TargetCountBinding::UpToSourceCounters(crate::CounterKind::Verse)
            );
            assert_eq!(
                card.abilities[0]
                    .spec
                    .activation
                    .as_ref()
                    .unwrap()
                    .source_disposition,
                crate::ActivationSourceDisposition::Sacrifice
            );
            assert!(
                card.abilities[0]
                    .program
                    .operations
                    .iter()
                    .any(|op| matches!(
                        op,
                        vizier_rules::Operation::Select {
                            selector: vizier_rules::SelectorKind::LegalTargets,
                            ..
                        }
                    ))
            );
            let evidence = crate::draft_evidence(&[card]).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            let ability = &loaded.catalog.abilities[0];
            assert_eq!(
                ability.targets[0].maximum_source_counter,
                Some(crate::CounterKind::Verse)
            );
            assert!(
                !ability
                    .traits
                    .contains(&crate::AbilityTrait::TargetsEqualChosenX)
            );
            let report =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
        }
    }
}
