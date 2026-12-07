//! Adjacent unconditional draw and payment-conditioned scry resolve in printed order.
use crate::{AbilitySpec, EffectCondition, EffectRecipient, EffectSpec};

pub(super) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    let [
        draw @ EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            recipient: EffectRecipient::AbilityController,
            ..
        }),
        rider @ EffectSpec::Conditional {
            condition: EffectCondition::SpellManaSpentAtLeast { .. },
            effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    crate::compiler_ordered_zones::scry_count(effect)?;
    let mut one = spec.clone();
    one.effects = vec![draw.clone()];
    let mut program = crate::compiler::lower_spec(&one);
    one.effects = vec![rider.clone()];
    let tail = crate::compiler_adamant::lower(&one)?;
    if program.parameters != tail.parameters
        || !program.captures.is_empty()
        || !tail.captures.is_empty()
    {
        return None;
    }
    // Keep the draw's integer separate from the scry region register.
    let vizier_rules::Operation::CompareInt { out: holds, .. } = tail.operations.get(3)? else {
        return None;
    };
    let fresh =
        vizier_rules::Register::new(holds.index.checked_add(1)?, vizier_rules::ValueType::Int);
    let [
        vizier_rules::Operation::ConstInt { out, .. },
        vizier_rules::Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::Draw,
            inputs,
        },
        vizier_rules::Operation::Return,
    ] = program.operations.as_mut_slice()
    else {
        return None;
    };
    *out = fresh;
    *inputs.get_mut(1)? = fresh;
    program.operations.pop();
    program.operations.extend(tail.operations);
    program
        .required_capabilities
        .extend(tail.required_capabilities);
    Some(program)
}
