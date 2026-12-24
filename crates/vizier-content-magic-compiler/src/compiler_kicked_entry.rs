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
    Some(guard(program, rider))
}

/// The entry program `program` also gives the entering object `keyword`.
pub(crate) fn grant(
    mut program: vizier_rules::Program,
    keyword: crate::GrantedKeyword,
) -> vizier_rules::Program {
    program.operations.pop();
    let keyword_value = Register::new(4, ValueType::Int);
    program
        .required_capabilities
        .insert(Capability::CoreAction(ActionKind::GrantEntryKeyword));
    program.operations.extend([
        Operation::ConstInt {
            out: keyword_value,
            value: keyword.runtime_tag(),
        },
        Operation::ApplyAction {
            kind: ActionKind::GrantEntryKeyword,
            inputs: vec![program.parameters[0], keyword_value],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    program
}

/// The payment guards every change to the entering object, including
/// a keyword granted alongside the counters.
pub(crate) fn guard(
    program: vizier_rules::Program,
    rider: Option<crate::GrantedKeyword>,
) -> vizier_rules::Program {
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

/// The entry program with the keyword that it also grants.
pub(crate) fn with_rider(
    mut program: vizier_rules::Program,
    rider: Option<crate::GrantedKeyword>,
) -> vizier_rules::Program {
    if rider.is_none() {
        return program;
    }
    program.operations.pop();
    if let Some(keyword) = rider {
        let keyword_value = Register::new(4, ValueType::Int);
        program
            .required_capabilities
            .insert(Capability::CoreAction(ActionKind::GrantEntryKeyword));
        program.operations.extend([
            Operation::ConstInt {
                out: keyword_value,
                value: keyword.runtime_tag(),
            },
            Operation::ApplyAction {
                kind: ActionKind::GrantEntryKeyword,
                inputs: vec![program.parameters[0], keyword_value],
                continuation_slot: None,
                item_bound: 1,
            },
        ]);
    }
    program.operations.push(Operation::Return);
    program
}

#[cfg(test)]
#[path = "compiler_kicked_entry_tests.rs"]
pub(crate) mod tests;
