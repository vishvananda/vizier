//! Ascend is a static keyword on permanents and a resolution action on spells.
use crate::{
    AbilityKind, EffectCondition, EffectSpec, PermanentSetCondition, PermanentSetPredicate,
    PermanentSetQuantifier,
};

pub(super) fn required_capabilities(
    card: &crate::CompiledCard,
) -> std::collections::BTreeSet<vizier_rules::Capability> {
    if card.card.keywords.iter().any(|name| name == "Ascend") {
        vizier_content_magic::ascend_program::spell().required_capabilities
    } else {
        std::collections::BTreeSet::new()
    }
}

pub(super) fn lower_spell(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    (spec.kind == AbilityKind::Spell
        && spec.targets.is_empty()
        && spec.effects == [EffectSpec::Ascend])
    .then(vizier_content_magic::ascend_program::spell)
}

/// A spell branch reads the persistent blessing after resolution begins.
pub(super) fn lower_branch(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    use vizier_rules::{Capability, Operation, QueryKind, Register, ValueType};
    let [
        EffectSpec::Conditional {
            condition: EffectCondition::SourceControllerHasCitysBlessing,
            effect,
            otherwise: Some(otherwise),
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Spell {
        return None;
    }
    let mut high_spec = spec.clone();
    high_spec.effects = vec![effect.as_ref().clone()];
    // Both branches must use the same continuous contribution shape; the
    // selected branch supplies its own captured values at resolution.
    let high_contributions = crate::compiler_continuous_effect::contributions(&high_spec);
    let mut low_spec = spec.clone();
    low_spec.effects = vec![otherwise.as_ref().clone()];
    let low_contributions = crate::compiler_continuous_effect::contributions(&low_spec);
    if high_contributions != low_contributions {
        return None;
    }
    let mut high = crate::compiler::lower_spec(&high_spec);
    let mut low = crate::compiler::lower_spec(&low_spec);
    if high.parameters != low.parameters
        || high.operations == [Operation::Return]
        || low.operations == [Operation::Return]
    {
        return None;
    }
    let player = *high
        .parameters
        .iter()
        .find(|p| p.value_type == ValueType::Player)?;
    let next = crate::compiler_schedule::plan::maximum_register_index(&high)
        .max(crate::compiler_schedule::plan::maximum_register_index(&low))
        .checked_add(1)?;
    let holds = Register::new(next, ValueType::Bool);
    if high.operations.pop()? != Operation::Return || low.operations.pop()? != Operation::Return {
        return None;
    }
    high.required_capabilities.extend(low.required_capabilities);
    high.required_capabilities.insert(Capability::StateQuery);
    high.operations = vec![
        Operation::Query {
            out: holds,
            kind: QueryKind::PlayerHasCitysBlessing,
            inputs: vec![player],
        },
        Operation::If {
            condition: holds,
            then_operations: high.operations,
            else_operations: low.operations,
        },
        Operation::Return,
    ];
    Some(high)
}

/// Shared captured-effect contributions for either branch of a blessing guard.
pub(super) fn branch_contributions(
    spec: &crate::AbilitySpec,
) -> Option<Vec<vizier_rules::Program>> {
    let [
        EffectSpec::Conditional {
            condition: EffectCondition::SourceControllerHasCitysBlessing,
            effect,
            otherwise: Some(otherwise),
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Spell {
        return None;
    }
    let mut high = spec.clone();
    high.effects = vec![effect.as_ref().clone()];
    let mut low = spec.clone();
    low.effects = vec![otherwise.as_ref().clone()];
    let first = crate::compiler_continuous_effect::contributions(&high);
    let second = crate::compiler_continuous_effect::contributions(&low);
    (first == second).then_some(first)
}

pub(crate) fn lower_condition(
    condition: &EffectCondition,
    negated: bool,
) -> Option<PermanentSetCondition> {
    matches!(condition, EffectCondition::SourceControllerHasCitysBlessing).then_some(
        PermanentSetCondition {
            negated,
            quantifier: PermanentSetQuantifier::SourceControllerHasCitysBlessing,
            predicate: PermanentSetPredicate::default(),
        },
    )
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if !matches!(effect, EffectSpec::Ascend) {
        return false;
    }
    hash.bytes(b"ascend-v1");
    true
}

#[cfg(test)]
#[path = "compiler_ascend_printed_branch_tests.rs"]
mod printed_branch_tests;
