//! Validate references retained by each modal or alternative casting form.
use super::{
    ArtifactError, DefinitionCatalog, require_id, validate_additional_costs,
    validate_target_dependencies, validate_target_predicate,
};

pub(super) fn validate(
    catalog: &DefinitionCatalog,
    choice: &crate::ModeChoiceDefinition,
) -> Result<(), ArtifactError> {
    for cost in &choice.spree_costs {
        require_id(*cost, &catalog.costs)?;
    }
    if let Some(awaken) = &choice.awaken {
        require_id(awaken.mana_cost, &catalog.costs)?;
    }
    if let Some(cost) = &choice.cleave {
        require_id(cost.mana_cost, &catalog.costs)?;
        require_id(cost.mechanic, catalog.registries.mechanics.entries().len())?;
    }
    if let Some(cost) = choice.overload {
        require_id(cost, &catalog.costs)?;
    }
    for cost in [choice.entwine.as_ref(), choice.escalate.as_ref()]
        .into_iter()
        .flatten()
    {
        require_id(cost.mana_cost, &catalog.costs)?;
        validate_additional_costs(catalog, &cost.additional_costs)?;
    }
    match &choice.branch {
        Some(crate::CastingBranch::AdditionalCost(cost)) => {
            require_id(cost.mana_cost, &catalog.costs)?;
            validate_additional_costs(catalog, &cost.additional_costs)?;
        }
        Some(
            crate::CastingBranch::Kicker
            | crate::CastingBranch::Gift
            | crate::CastingBranch::Madness
            | crate::CastingBranch::Teamwork
            | crate::CastingBranch::TeamworkBoth
            | crate::CastingBranch::KickerModes
            | crate::CastingBranch::Bargain,
        )
        | None => {}
    }
    for mode in &choice.modes {
        require_id(mode.program, &catalog.programs)?;
        for contribution in &mode.continuous_programs {
            require_id(*contribution, &catalog.programs)?;
        }
        for token in &mode.token_definitions {
            require_id(*token, &catalog.tokens)?;
        }
        for target in &mode.targets {
            validate_target_predicate(
                &target.predicate,
                catalog.registries.card_types.entries().len(),
                catalog.registries.keywords.entries().len(),
                catalog.registries.subtypes.entries().len(),
                catalog.registries.supertypes.entries().len(),
            )?;
        }
        validate_target_dependencies(&mode.targets)?;
        super::validate_target_counts(catalog, &mode.targets)?;
        if let Some(choice) = &mode.resolution_object_choice {
            validate_target_predicate(
                &choice.predicate,
                catalog.registries.card_types.entries().len(),
                catalog.registries.keywords.entries().len(),
                catalog.registries.subtypes.entries().len(),
                catalog.registries.supertypes.entries().len(),
            )?;
        }
    }
    Ok(())
}
