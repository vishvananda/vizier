//! Kicker guards the existing entry replacement, including its printed keyword rider.
use crate::{AbilityAst, AbilityKind, AbilitySpec, EffectCondition, EffectRecipient, EffectSpec};
use vizier_rules::{ActionKind, Capability, Operation, QueryKind, Register, ValueType};

pub(crate) fn guarded_entry(
    effects: Vec<EffectSpec>,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let mut effects = effects.into_iter();
    let mut ast = crate::ability_spec::static_effect_ast(effects.next()?);
    let AbilityAst::StaticEffects {
        effects: guarded, ..
    } = &mut ast
    else {
        return None;
    };
    guarded.extend(effects);
    for effect in guarded {
        *effect = EffectSpec::Conditional {
            condition: EffectCondition::SpellWasKicked,
            effect: Box::new(effect.clone()),
            otherwise: None,
        };
    }
    Some((ast, "static.kicked_entry", "replacement.kicked_entry"))
}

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
    let mut program = crate::compiler_source_counters::lower_effect(entry, spec.kind)?;
    program.operations.pop();
    if let Some(effect) = effects.next() {
        let EffectSpec::GrantKeyword {
            keyword,
            recipient: EffectRecipient::Source,
        } = effect?
        else {
            return None;
        };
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
    if effects.next().is_some() {
        return None;
    }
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
    Some(program)
}

#[cfg(test)]
#[path = "compiler_kicked_entry_tests.rs"]
pub(crate) mod tests;
