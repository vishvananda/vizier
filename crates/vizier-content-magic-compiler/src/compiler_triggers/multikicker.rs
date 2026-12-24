//! Casting-history-dependent entry effects use a captured count, never live state.
use crate::{
    AbilityKind, AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, NumberQuery,
};
use vizier_rules::{Capability, Operation, Program, ProposalKind, Register, ValueType};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Triggered || !spec.targets.is_empty() {
        return None;
    }
    let [
        EffectSpec::Primitive(EffectPrimitive::LifeGain {
            amount: NumberExpr::Extension(NumberQuery::TimesKicked(multiplier)),
            recipient: EffectRecipient::AbilityController,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let trigger = spec.trigger.as_ref()?;
    if *multiplier == 0
        || trigger.subject != crate::TriggerSubject::Source
        || trigger.to_zone != Some(crate::AbilityZone::Battlefield)
    {
        return None;
    }
    let mut program =
        crate::compiler_effects::captured_player_amount_effect_trigger(ProposalKind::LifeChange);
    let player = program.parameters[0];
    let count = program.parameters[1];
    let factor = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    program
        .required_capabilities
        .insert(Capability::LifeChangeProposal);
    program.operations = vec![
        Operation::ConstInt {
            out: factor,
            value: i64::from(*multiplier),
        },
        Operation::CheckedMultiply {
            out: amount,
            left: count,
            right: factor,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![player, amount],
        },
        Operation::Return,
    ];
    Some(program)
}
