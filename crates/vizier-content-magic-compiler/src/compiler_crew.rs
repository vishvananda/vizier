#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn assert_crew_threshold_lowers_as_shared_tap_cost_and_type_change() {
        for (text, threshold) in [("Crew 1", 1), ("Crew 3", 3), ("Crew 6", 6)] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000006903",
                "name": "Generic Vehicle", "layout": "normal", "type_line": "Artifact — Vehicle",
                "mana_cost": "{2}", "power": "3", "toughness": "4", "oracle_text": text,
                "keywords": ["Crew"],
            });
            let card =
                crate::compile_json_line(&source.to_string(), &crate::default_ruleset().unwrap())
                    .expect("Crew");
            assert_eq!(
                card.abilities[0].spec.additional_costs,
                [crate::AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::TapCreaturesTotalPower {
                        minimum_power: threshold,
                        exclude_source: true,
                    }
                )]
            );
            assert!(card.abilities[0].continuous_programs.iter().any(|program| {
                program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        vizier_rules::Operation::EmitContribution {
                            kind: vizier_rules::ContributionKind::ChangeCardTypes,
                            ..
                        }
                    )
                })
            }));
        }
    }
}
