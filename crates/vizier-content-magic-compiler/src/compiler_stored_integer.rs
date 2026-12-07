use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

use crate::{
    AbilityAst, AbilityKind, EffectRecipient, EffectSpec, TriggerControllerScope, TriggerEventKind,
    TriggerSpec, TriggerStep, TriggerSubject,
};

pub(crate) fn entry_life_payment() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::LifePaymentOnEntry {
            slot: 0,
            maximum: crate::CharacteristicCount::OpponentsWhiteNontokenPermanentsAndGraveyardCards,
        }),
        "static.entry_pay_life_bounded",
        "choice.object_integer",
    )
}

pub(super) fn entry_choice(minimum: i64, maximum: i64) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::Primitive(
            crate::EffectPrimitive::ChooseStoredInteger {
                timing: crate::StoredIntegerTiming::Entry,
                recipient: crate::EffectRecipient::Source,
                slot: 0,
                minimum,
                maximum,
                optional: false,
            },
        )),
        "static.choose_stored_integer_as_enters",
        "choice.object_integer",
    )
}

pub(super) fn upkeep_choice(
    minimum: i64,
    maximum: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: TriggerEventKind::StepOrPhase,
                step: Some(TriggerStep::Upkeep),
                source_tap_condition: crate::SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::SourceController,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![crate::AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(
                crate::EffectPrimitive::ChooseStoredInteger {
                    timing: crate::StoredIntegerTiming::Resolution,
                    recipient: EffectRecipient::Source,
                    slot: 0,
                    minimum,
                    maximum,
                    optional: true,
                },
            )],
            duration: None,
        },
        "trigger.step_choose_stored_integer",
        "choice.object_integer",
    )
}

pub(crate) fn entry_life_characteristics() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast_with_zones(
            EffectSpec::Primitive(crate::EffectPrimitive::DefineCharacteristics {
                definitions: crate::CharacteristicValues {
                    values: [
                        Some(crate::CharacteristicExpression::EntryLifePaid),
                        Some(crate::CharacteristicExpression::EntryLifePaid),
                    ],
                    keys: std::marker::PhantomData,
                },
            }),
            vec![crate::AbilityZone::Any],
        ),
        "static.entry_life_paid_power_toughness",
        "continuous.characteristic_defining_power_toughness",
    )
}

pub(super) fn characteristic_definition(total: i64) -> (AbilityAst, &'static str, &'static str) {
    let stored = crate::CharacteristicExpression::StoredInteger {
        slot: 0,
        default: 0,
    };
    (
        crate::ability_spec::static_effect_ast_with_zones(
            EffectSpec::Primitive(crate::EffectPrimitive::DefineCharacteristics {
                definitions: crate::CharacteristicValues {
                    values: [
                        Some(stored.clone()),
                        Some(crate::CharacteristicExpression::Subtract(
                            Box::new(crate::CharacteristicExpression::Constant(total)),
                            Box::new(stored),
                        )),
                    ],
                    keys: std::marker::PhantomData,
                },
            }),
            vec![crate::AbilityZone::Any],
        ),
        "static.define_characteristic_axes",
        "continuous.characteristic_defining_power_toughness",
    )
}

pub(super) fn lower_effect(kind: AbilityKind, effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::Primitive(crate::EffectPrimitive::ChooseStoredInteger {
        timing: crate::StoredIntegerTiming::Resolution,
        recipient,
        slot,
        minimum,
        maximum,
        optional,
    }) = effect
    else {
        return None;
    };
    if *recipient != EffectRecipient::Source || minimum > maximum {
        return None;
    }
    let program_kind = match kind {
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Activated | AbilityKind::Spell => ProgramKind::Resolution,
        AbilityKind::Static => return None,
    };
    let source = Register::new(0, ValueType::Target);
    let chosen = Register::new(1, ValueType::Int);
    let slot_register = Register::new(2, ValueType::Int);
    let minimum_register = Register::new(3, ValueType::Int);
    let maximum_register = Register::new(4, ValueType::Int);
    let optional_register = Register::new(5, ValueType::Bool);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: program_kind,
        parameters: vec![source, chosen],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ChooseObjectInteger),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: slot_register,
                value: i64::from(*slot),
            },
            Operation::ConstInt {
                out: minimum_register,
                value: *minimum,
            },
            Operation::ConstInt {
                out: maximum_register,
                value: *maximum,
            },
            Operation::ConstBool {
                out: optional_register,
                value: *optional,
            },
            Operation::ApplyAction {
                kind: ActionKind::ChooseObjectInteger,
                inputs: vec![
                    source,
                    chosen,
                    slot_register,
                    minimum_register,
                    maximum_register,
                    optional_register,
                ],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

pub(super) fn lower_entry_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::Primitive(crate::EffectPrimitive::ChooseStoredInteger {
        timing: crate::StoredIntegerTiming::Entry,
        recipient: EffectRecipient::Source,
        slot,
        minimum,
        maximum,
        optional: false,
    }) = *effect
    else {
        return None;
    };
    lower_entry(slot, minimum, maximum)
}

pub(super) fn lower_entry(slot: u16, minimum: i64, maximum: i64) -> Option<Program> {
    (minimum <= maximum).then(|| {
        let slot_register = Register::new(0, ValueType::Int);
        let minimum_register = Register::new(1, ValueType::Int);
        let maximum_register = Register::new(2, ValueType::Int);
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Replacement,
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::CoreAction(ActionKind::ChooseEntryObjectInteger),
            ]),
            operations: vec![
                Operation::ConstInt {
                    out: slot_register,
                    value: i64::from(slot),
                },
                Operation::ConstInt {
                    out: minimum_register,
                    value: minimum,
                },
                Operation::ConstInt {
                    out: maximum_register,
                    value: maximum,
                },
                Operation::ApplyAction {
                    kind: ActionKind::ChooseEntryObjectInteger,
                    inputs: vec![slot_register, minimum_register, maximum_register],
                    continuation_slot: Some(0),
                    item_bound: 1,
                },
                Operation::Return,
            ],
        }
    })
}

pub(super) fn lower_entry_life_payment(slot: u16, maximum: crate::CharacteristicCount) -> Program {
    let source = Register::new(0, ValueType::Object);
    let slot_register = Register::new(1, ValueType::Int);
    let minimum_register = Register::new(2, ValueType::Int);
    let selector_register = Register::new(3, ValueType::Int);
    let maximum_register = Register::new(4, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ChooseEntryObjectInteger),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: slot_register,
                value: i64::from(slot),
            },
            Operation::ConstInt {
                out: minimum_register,
                value: 0,
            },
            Operation::ConstInt {
                out: selector_register,
                value: maximum.runtime_tag(),
            },
            Operation::Query {
                out: maximum_register,
                kind: vizier_rules::QueryKind::ObjectCharacteristicCount,
                inputs: vec![source, selector_register],
            },
            Operation::ApplyAction {
                kind: ActionKind::ChooseEntryObjectInteger,
                inputs: vec![slot_register, minimum_register, maximum_register],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
