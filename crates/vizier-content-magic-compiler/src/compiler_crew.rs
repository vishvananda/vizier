use crate::{
    AbilityAst, AdditionalCostSpec, CardTypeChangeMode, EffectDuration, EffectRecipient,
    EffectSpec, ManaCostExpr, PermanentType,
};

pub(crate) fn crew(minimum_power: u16) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation: crate::ability_spec::ordinary_activation(
                ManaCostExpr {
                    symbols: Vec::new(),
                },
                false,
            ),
            additional_costs: vec![AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::TapCreaturesTotalPower {
                    minimum_power,
                    exclude_source: true,
                },
            )],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::ChangeCardTypes {
                recipient: EffectRecipient::Source,
                card_types: vec![PermanentType::Artifact, PermanentType::Creature],
                subtype: None,
                type_change: CardTypeChangeMode::RetainExisting,
            }],
            duration: Some(EffectDuration::UntilEndOfTurn),
        },
        "keyword.crew",
        "continuous.crew",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, AdditionalCostSpec, EffectSpec};

    pub(crate) fn assert_crew_threshold_lowers_as_shared_tap_cost_and_type_change() {
        for (text, threshold) in [("Crew 1", 1), ("Crew 3", 3), ("Crew 6", 6)] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000006903",
                "name": "Generic Vehicle", "layout": "normal", "type_line": "Artifact — Vehicle",
                "mana_cost": "{2}", "power": "3", "toughness": "4", "oracle_text": text,
                "keywords": ["Crew"],
            });
            let ruleset = crate::default_ruleset().expect("ruleset");
            let card = crate::compile_oracle_fixture(&source.to_string(), &ruleset).expect("Crew");
            assert!(
                matches!(&card.abilities[0].ast, AbilityAst::ActivatedEffects { additional_costs, effects, .. }
                    if additional_costs.as_slice() == [AdditionalCostSpec::Extension(crate::AdditionalCostExtension::TapCreaturesTotalPower { minimum_power: threshold, exclude_source: true })]
                        && matches!(effects.as_slice(), [EffectSpec::ChangeCardTypes { .. }]))
            );
        }
    }
}
