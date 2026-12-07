use super::{
    AbilityAst, ComplianceError, StructuredAbility, ability_ordinal, ordinary_activation, proto,
};
use vizier_content_magic::{AbilityZone, EffectRecipient, EffectSpec, NumberExpr};

pub(super) fn structured(
    index: usize,
    ability: &proto::AbilityDefinition,
    mana_cost: vizier_content_magic::ManaCostExpr,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    if !operation.operands.is_empty() {
        return Err(ComplianceError::invalid("cycling fixture has no operands"));
    }
    let activation = activation(ability, mana_cost)?;
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(
                vizier_content_magic::EffectPrimitive::Draw {
                    count: NumberExpr::Constant(1),
                    recipient: EffectRecipient::AbilityController,
                },
            )],
            duration: None,
        },
    })
}

pub(super) fn activation(
    ability: &proto::AbilityDefinition,
    mana_cost: vizier_content_magic::ManaCostExpr,
) -> Result<vizier_content_magic::ActivationSpec, ComplianceError> {
    if ability.taps_source
        || ability.sacrifices_source
        || !ability.costs.is_empty()
        || ability.source_disposition != proto::ActivationSourceDisposition::Unspecified as i32
    {
        return Err(ComplianceError::invalid(
            "cycling fixture has only a mana and discard cost",
        ));
    }
    let mut activation = ordinary_activation(mana_cost, false);
    activation.active_zones = Some(vec![AbilityZone::Hand]);
    activation.source_disposition = vizier_content_magic::ActivationSourceDisposition::Discard;
    Ok(activation)
}
