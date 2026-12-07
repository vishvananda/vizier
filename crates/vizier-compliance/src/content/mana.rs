use super::{
    AbilityAst, ComplianceError, EffectRecipient, EffectSpec, ManaColor, NumberExpr,
    StructuredAbility, ability_ordinal, activation_mana_cost, activation_source_disposition,
    composed_mana, mana_kind_operand, mana_spend_restriction, positive_i64_operand,
    positive_u32_operand, proto, rule_key_operand,
};

pub(super) fn structured_mana(
    index: usize,
    ability: &proto::AbilityDefinition,
) -> Result<StructuredAbility, ComplianceError> {
    let (operation, damage) = match ability.operations.as_slice() {
        [mana] => (mana, None),
        [mana, damage] if damage.operation_key == "mana_controller_damage" => (mana, Some(damage)),
        _ => {
            return Err(ComplianceError::invalid(
                "local mana ability requires mana then optional damage",
            ));
        }
    };
    let [kind, amount] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local mana operation requires one kind and one amount",
        ));
    };
    let (colors, amount, chooses_kind) = match operation.operation_key.as_str() {
        "add_mana_choice" => {
            let mut colors = vec![mana_kind_operand(kind)?, mana_kind_operand(amount)?];
            if colors[0] == colors[1] {
                return Err(ComplianceError::invalid("mana choices must be distinct"));
            }
            colors.sort_unstable();
            (colors, 1, true)
        }
        "add_mana" if rule_key_operand(kind) == Some("any_color") => (
            vec![
                ManaColor::White,
                ManaColor::Blue,
                ManaColor::Black,
                ManaColor::Red,
                ManaColor::Green,
            ],
            positive_u32_operand(amount, "mana amount")?,
            true,
        ),
        "add_mana" => (
            vec![mana_kind_operand(kind)?],
            positive_u32_operand(amount, "mana amount")?,
            false,
        ),
        _ => {
            return Err(ComplianceError::unsupported(
                "local mana operation is outside the implemented portable vocabulary",
            ));
        }
    };
    let mut ast = composed_mana(
        ability
            .activation_mana_cost
            .as_ref()
            .map(activation_mana_cost)
            .transpose()?,
        ability.taps_source,
        ability.sacrifices_source,
        colors,
        amount,
        chooses_kind,
    );
    let AbilityAst::ActivatedEffects {
        activation,
        effects,
        ..
    } = &mut ast
    else {
        return Err(ComplianceError::fault(
            "local mana construction did not produce an activated ability",
        ));
    };
    if let Some(damage) = damage {
        let [amount] = damage.operands.as_slice() else {
            return Err(ComplianceError::invalid("mana damage needs one amount"));
        };
        effects.push(EffectSpec::Primitive(
            vizier_content_magic::EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Constant(positive_i64_operand(amount, "mana damage")?),
                recipient: EffectRecipient::AbilityController,
            },
        ));
    }
    activation.source_disposition = activation_source_disposition(ability)?;
    activation.mana_spend_restrictions = ability
        .mana_spend_restrictions
        .iter()
        .map(mana_spend_restriction)
        .collect::<Result<Vec<_>, _>>()?;
    activation.mana_spend_restrictions.sort_unstable();
    activation.mana_spend_restrictions.dedup();
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast,
    })
}
