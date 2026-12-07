use crate::{AbilityKind, EffectDuration, EffectRecipient, EffectSpec, NumberExpr};
use vizier_rules::{Capability, Operation, Program, ProposalKind, Register, ValueType};

pub(super) fn paid_creature_damage(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::ObjectValueChange {
            object: EffectRecipient::AdditionalCostObject,
            player: EffectRecipient::Target,
            value: crate::ObjectNumericValue::Power,
            proposal: ProposalKind::Damage,
            divisor: 1,
        },
        EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: NumberExpr::Constant(cards),
            recipient: EffectRecipient::AbilityController,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    let cards = u16::try_from(*cards).ok()?;
    if spec.kind != AbilityKind::Spell
        || target.minimum != 1
        || target.maximum != 1
        || !matches!(
            spec.additional_costs.as_slice(),
            [crate::AdditionalCostSpec::Sacrifice(crate::TargetSpecPredicate::PermanentTypes(types))]
                if types.as_slice() == [crate::PermanentType::Creature]
        )
        || !(1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(&cards)
    {
        return None;
    }
    Some(vizier_content_magic::paid_creature_damage_draw::program(
        cards,
    ))
}

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::CantBeBlockedUntilEndOfTurn {
            recipient: EffectRecipient::Target,
        },
        EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: NumberExpr::Constant(draw_count),
            recipient: EffectRecipient::AbilityController,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Spell
        || spec.targets.len() != 1
        || spec.targets[0].minimum != 1
        || spec.targets[0].maximum != 1
        || spec.duration != Some(EffectDuration::UntilEndOfTurn)
        || *draw_count < 0
    {
        return None;
    }

    let mut program =
        crate::compiler_continuous_effect::target_resolution(EffectDuration::UntilEndOfTurn);
    let controller = Register::new(3, ValueType::Player);
    let count = Register::new(4, ValueType::Int);
    program.parameters.push(controller);
    program
        .required_capabilities
        .insert(Capability::DrawProposal);
    let _ = program.operations.pop();
    program.operations.extend([
        Operation::ConstInt {
            out: count,
            value: *draw_count,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: vec![controller, count],
        },
        Operation::Return,
    ]);
    Some(program)
}
