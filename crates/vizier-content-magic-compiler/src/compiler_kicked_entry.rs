//! Kicker guards the existing entry replacement, including its printed keyword rider.
use crate::{AbilityKind, AbilitySpec, EffectCondition, EffectRecipient, EffectSpec};
use vizier_rules::{ActionKind, Capability, Operation, QueryKind, Register, ValueType};

pub(super) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    if spec.kind != AbilityKind::Static {
        return None;
    }
    let mut effects = spec.effects.iter().map(|effect| match effect {
        EffectSpec::Conditional {
            condition: EffectCondition::SpellWasKicked,
            effect,
            otherwise: None,
        } => Some(effect.as_ref()),
        _ => None,
    });
    let entry = effects.next()??;
    if !matches!(
        entry,
        EffectSpec::EntersWithCounters {
            count: crate::EntryCounterAmount::Expression(_),
            ..
        }
    ) {
        return None;
    }
    let program = crate::compiler_source_counters::lower_effect(entry, spec.kind)?;
    let rider = match effects.next() {
        None => None,
        Some(Some(EffectSpec::GrantKeyword {
            keyword,
            recipient: EffectRecipient::Source,
        })) => Some(*keyword),
        _ => return None,
    };
    if effects.next().is_some() {
        return None;
    }
    Some(guard(program, rider.map(Rider::Keyword)))
}

/// What a paid kicker gives the entering object besides its counters.
#[derive(Clone, Copy)]
pub(crate) enum Rider {
    Keyword(crate::GrantedKeyword),
    /// An ability of the card that it has only through this entry. The
    /// ordinal is bound when the card gets its ability numbers.
    Ability,
}

/// The entry program `program` also gives the entering object `keyword`.
pub(crate) fn grant(
    program: vizier_rules::Program,
    keyword: crate::GrantedKeyword,
) -> vizier_rules::Program {
    with_rider(program, Some(Rider::Keyword(keyword)))
}

/// The payment guards every change to the entering object, including
/// a keyword granted alongside the counters.
pub(crate) fn guard(program: vizier_rules::Program, rider: Option<Rider>) -> vizier_rules::Program {
    let mut program = with_rider(program, rider);
    program.operations.pop();
    let entry = std::mem::take(&mut program.operations);
    let kicked = Register::new(3, ValueType::Bool);
    program.required_capabilities.insert(Capability::StateQuery);
    program.operations = vec![
        Operation::Query {
            out: kicked,
            kind: QueryKind::SpellWasKicked,
            inputs: Vec::new(),
        },
        Operation::If {
            condition: kicked,
            then_operations: entry,
            else_operations: Vec::new(),
        },
        Operation::Return,
    ];
    program
}

/// The entry program with what it also grants.
pub(crate) fn with_rider(
    mut program: vizier_rules::Program,
    rider: Option<Rider>,
) -> vizier_rules::Program {
    let Some(rider) = rider else {
        return program;
    };
    program.operations.pop();
    let (kind, value) = match rider {
        Rider::Keyword(keyword) => (ActionKind::GrantEntryKeyword, keyword.runtime_tag()),
        Rider::Ability => (ActionKind::GrantEntryAbility, 0),
    };
    let operand = Register::new(4, ValueType::Int);
    program
        .required_capabilities
        .insert(Capability::CoreAction(kind));
    program.operations.extend([
        Operation::ConstInt {
            out: operand,
            value,
        },
        Operation::ApplyAction {
            kind,
            inputs: vec![program.parameters[0], operand],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    program
}

/// Name the granted ability in a program that `guard` gave an ability rider.
pub(crate) fn bind_ability(program: &mut vizier_rules::Program, ordinal: u32) {
    let Some(Operation::If {
        then_operations, ..
    }) = program
        .operations
        .iter_mut()
        .find(|operation| matches!(operation, Operation::If { .. }))
    else {
        unreachable!("an ability rider is under the kicker guard");
    };
    let [
        ..,
        Operation::ConstInt { value, .. },
        Operation::ApplyAction { .. },
    ] = then_operations.as_mut_slice()
    else {
        unreachable!("an ability rider ends the guarded entry");
    };
    *value = i64::from(ordinal);
}

#[cfg(test)]
#[path = "compiler_kicked_entry_tests.rs"]
pub(crate) mod tests;
