use crate::{BasicLandType, PermanentType, TargetSpecPredicate};

pub(crate) fn controlled_snow_land(land_type: Option<BasicLandType>) -> TargetSpecPredicate {
    TargetSpecPredicate::PermanentCharacteristics {
        required_types: vec![PermanentType::Land],
        required_supertypes: vec!["Snow".to_owned()],
        required_subtypes: land_type
            .map(|land_type| vec![land_type.oracle_name().to_owned()])
            .unwrap_or_default(),
        required_keywords: Vec::new(),
        required_colors: Vec::new(),
        excluded_types: Vec::new(),
        excluded_colors: Vec::new(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: crate::TargetSpecControllerRelation::SourceController,
        owner: crate::TargetSpecOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AdditionalCostSpec;

    fn lowered_cost(cost: &str, ruleset: &vizier_rules::Ruleset) -> Option<AdditionalCostSpec> {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000186",
            "name": "Generic Snow Payment", "layout": "normal",
            "type_line": "Creature", "power": "2", "toughness": "2",
            "oracle_text": format!("{cost}: This creature gets +1/+1 until end of turn."),
        })
        .to_string();
        let card = crate::compile_oracle_fixture(&source, ruleset).ok()?;
        let [cost] = card.abilities.first()?.spec.additional_costs.as_slice() else {
            return None;
        };
        Some(cost.clone())
    }

    #[test]
    fn snow_tap_and_sacrifice_costs_share_the_same_land_predicate() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let snow_land = controlled_snow_land(None);
        assert_eq!(
            lowered_cost("Tap an untapped snow land you control", &ruleset),
            Some(AdditionalCostSpec::Exhaust(snow_land.clone()))
        );
        assert_eq!(
            lowered_cost("Sacrifice a snow land", &ruleset),
            Some(AdditionalCostSpec::Sacrifice(snow_land))
        );
        assert_eq!(
            lowered_cost("Sacrifice a snow Swamp", &ruleset),
            Some(AdditionalCostSpec::Sacrifice(controlled_snow_land(Some(
                BasicLandType::Swamp
            ))))
        );
    }
}
