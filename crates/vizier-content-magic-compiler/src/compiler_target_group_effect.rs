//! Lift an independently applied target effect over its announced legal target set.
use crate::{AbilityKind, AbilitySpec, EffectRecipient, EffectSpec};
use vizier_rules::{
    Capability, IterationAuthority, Operation, Program, Register, SelectorKind, ValueType,
};

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    if !independent_effect(&spec.effects)
        || spec.kind != AbilityKind::Spell
        || target.minimum != 0
        || target.maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || spec.mode_choice.is_some()
    {
        return None;
    }
    let mut scalar = spec.clone();
    scalar.targets[0].minimum = 1;
    scalar.targets[0].maximum = 1;
    scalar.target_count_cost_increase = None;
    lift(crate::compiler::lower_spec(&scalar), 1, target.maximum)
}

/// Apply a scalar instruction only to the legal announced members of one group.
pub(super) fn lift(mut program: Program, group_id: u32, maximum: u16) -> Option<Program> {
    let subject = *program.parameters.first()?;
    if subject.value_type != ValueType::Target
        || program.parameters[1..]
            .iter()
            .any(|r| r.value_type == ValueType::Target)
        || program.operations.pop()? != Operation::Return
    {
        return None;
    }
    let mut next = crate::compiler::spell_cantrip::next_register_index(&program)?;
    program.parameters.remove(0);
    let ability = if let Some(r) = program
        .parameters
        .iter()
        .find(|r| r.value_type == ValueType::Ability)
    {
        *r
    } else {
        let r = Register::new(next, ValueType::Ability);
        next = next.checked_add(1)?;
        program.parameters.push(r);
        r
    };
    let group = Register::new(next, ValueType::Int);
    let targets = Register::new(next.checked_add(1)?, ValueType::TargetSet);
    let operations = std::mem::take(&mut program.operations);
    program
        .required_capabilities
        .insert(Capability::CandidateSelection);
    program.operations = vec![
        Operation::ConstInt {
            out: group,
            value: i64::from(group_id),
        },
        Operation::Select {
            out: targets,
            selector: SelectorKind::LegalTargetsInGroup,
            inputs: vec![ability, group],
            maximum,
        },
        Operation::ForEach {
            collection: targets,
            item: subject,
            maximum,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        Operation::Return,
    ];
    Some(program)
}

// Set-wide procedures (division, connive, and moves with riders) retain their
// existing lowering owners. Only independent target effects can be lifted.
fn independent_effect(effects: &[EffectSpec]) -> bool {
    matches!(
        effects,
        [EffectSpec::CreateRuleEffect {
            recipient: EffectRecipient::Target,
            ..
        } | EffectSpec::Pump {
            recipient: EffectRecipient::Target,
            ..
        } | EffectSpec::GrantKeyword {
            recipient: EffectRecipient::Target,
            ..
        }]
    )
}
