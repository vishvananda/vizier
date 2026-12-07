use super::{
    AbilityAst, ActivationTiming, ComplianceError, EffectSpec, TargetSpec, TargetSpecPredicate,
    ordinary_activation, proto, rule_key_operand, target_subtype_operand,
};

pub(super) fn land_type_counter(
    mana_cost: vizier_content_magic::ManaCostExpr,
    taps_source: bool,
    operands: &[proto::Value],
) -> Result<AbilityAst, ComplianceError> {
    let [target, land, counter, subtype, timing] = operands else {
        return Err(ComplianceError::invalid(
            "local basic-land type counter requires five typed operands",
        ));
    };
    if rule_key_operand(target) != Some("target")
        || rule_key_operand(land) != Some("land")
        || rule_key_operand(counter) != Some("mire")
        || rule_key_operand(timing) != Some("controller_upkeep")
    {
        return Err(ComplianceError::unsupported(
            "local basic-land type counter is outside the implemented vocabulary",
        ));
    }
    if target_subtype_operand(subtype)? != "Swamp" {
        return Err(ComplianceError::unsupported(
            "local basic-land type counter currently supports Swamp",
        ));
    }
    let mut activation = ordinary_activation(mana_cost, taps_source);
    activation.timing =
        ActivationTiming::during_step(vizier_content_magic::TriggerStep::Upkeep, true);
    Ok(AbilityAst::ActivatedEffects {
        additional_costs: Vec::new(),
        activation,
        targets: vec![TargetSpec {
            count_binding: vizier_content_magic::TargetCountBinding::Fixed,
            minimum: 1,
            maximum: 1,
            predicate: TargetSpecPredicate::PermanentCharacteristics {
                required_types: vec![vizier_content_magic::PermanentType::Land],
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
                required_keywords: Vec::new(),
                required_colors: Vec::new(),
                excluded_types: Vec::new(),
                excluded_colors: Vec::new(),
                excluded_supertypes: Vec::new(),
                excluded_subtypes: vec!["Swamp".to_owned()],
                excluded_keywords: Vec::new(),
                controller: vizier_content_magic::TargetSpecControllerRelation::Any,
                owner: vizier_content_magic::TargetSpecOwnerRelation::Any,
                nontoken: false,
                attacking: None,
                exclude_source: false,
                comparisons: Vec::new(),
            },
            distinct: true,
            chooser: vizier_content_magic::TargetChooser::AbilityController,
        }],
        mode_choice: None,
        effects: vec![EffectSpec::PutCounterSetBasicLandType {
            counter: vizier_content_magic::CounterKind::Mire,
            land_type: vizier_content_magic::BasicLandType::Swamp,
        }],
        duration: None,
    })
}
