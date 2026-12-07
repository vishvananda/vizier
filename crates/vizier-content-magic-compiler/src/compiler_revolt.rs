//! Revolt and disappear share one typed condition observing departure control.
use crate::{AbilityAst, AbilityKind, EffectCondition, EffectSpec, TriggerConditionSpec};
use vizier_rules::{Capability, Operation, Program, ProgramKind, QueryKind, Register, ValueType};

pub(super) fn departure_trigger(
    mut ast: AbilityAst,
    syntax: &'static str,
    word: Option<&str>,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    if trigger.intervening_condition.is_some() {
        return None;
    }
    trigger.intervening_condition =
        Some(TriggerConditionSpec::SourceControllerPermanentLeftBattlefieldThisTurn);
    Some((
        ast,
        match syntax {
            "trigger.step_add_source_counter_named" => "trigger.departure_source_counter_named",
            "trigger.step_add_source_counter_short_named" => {
                "trigger.departure_source_counter_short_named"
            }
            _ => "trigger.revolt",
        },
        match word {
            Some("disappear") => "disappear.trigger",
            Some(_) => "revolt.trigger",
            None => "departure_history.trigger",
        },
    ))
}

pub(super) fn condition_program() -> Program {
    let controller = Register::new(0, ValueType::Player);
    let holds = Register::new(1, ValueType::Bool);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: [Capability::StateQuery].into(),
        operations: vec![
            Operation::Query {
                out: holds,
                kind: QueryKind::PlayerPermanentLeftBattlefieldThisTurn,
                inputs: vec![controller],
            },
            Operation::If {
                condition: holds,
                then_operations: Vec::new(),
                else_operations: vec![Operation::Fail { code: 1 }],
            },
            Operation::Return,
        ],
    }
}

pub(super) fn lower_entry(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::Conditional {
        condition: EffectCondition::SourceControllerPermanentLeftBattlefieldThisTurn,
        effect,
        otherwise: None,
    } = effect
    else {
        return None;
    };
    if !matches!(
        effect.as_ref(),
        EffectSpec::EntersWithCounters {
            count: crate::EntryCounterAmount::Expression(_),
            ..
        }
    ) {
        return None;
    }
    let mut program = crate::compiler_source_counters::lower_effect(effect, kind)?;
    let incoming = *program.parameters.first()?;
    let controller = Register::new(3, ValueType::Player);
    let holds = Register::new(4, ValueType::Bool);
    program.operations.pop();
    let entry = std::mem::take(&mut program.operations);
    program.required_capabilities.insert(Capability::StateQuery);
    program.operations = vec![
        Operation::Query {
            out: controller,
            kind: QueryKind::TargetController,
            inputs: vec![incoming],
        },
        Operation::Query {
            out: holds,
            kind: QueryKind::PlayerPermanentLeftBattlefieldThisTurn,
            inputs: vec![controller],
        },
        Operation::If {
            condition: holds,
            then_operations: entry,
            else_operations: Vec::new(),
        },
        Operation::Return,
    ];
    Some(program)
}
