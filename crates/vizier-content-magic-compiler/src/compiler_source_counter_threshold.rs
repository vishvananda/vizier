pub(crate) fn upkeep_counter_then_destroy(
    counter: CounterKind,
    threshold: u32,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(crate::ability_spec::step_trigger_spec(
                TriggerStep::Upkeep,
                TriggerControllerScope::SourceController,
                SourceTapCondition::Any,
            )),
            active_zones: vec![crate::AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![
                EffectSpec::ChangeSourceCounters {
                    counter,
                    amount: crate::ResolutionNumberExpression::Constant(1),
                    maximum: None,
                },
                EffectSpec::Conditional {
                    condition: crate::EffectCondition::SourceCounterCountAfterChangeAtLeast {
                        counter,
                        change: 1,
                        threshold,
                    },
                    effect: Box::new(EffectSpec::DestroyObject {
                        recipient: EffectRecipient::Source,
                        regeneration_allowed: true,
                    }),
                    otherwise: None,
                },
            ],
            duration: None,
        },
        "trigger.upkeep_counter_then_destroy_at_threshold",
        "counter.change_source_then_destroy_at_threshold",
    )
}

fn counter_then_destroy_program(counter: CounterKind, amount: u32, threshold: u32) -> Program {
    let source = Register::new(0, ValueType::Target);
    let counter_kind = Register::new(1, ValueType::Int);
    let current = Register::new(2, ValueType::Int);
    let amount_register = Register::new(3, ValueType::Int);
    let threshold_register = Register::new(5, ValueType::Int);
    let at_threshold = Register::new(6, ValueType::Bool);
    let regeneration = Register::new(7, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CounterChangeProposal,
            Capability::CoreAction(ActionKind::DestroyObject),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::ConstInt {
                out: amount_register,
                value: i64::from(amount),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![source, counter_kind, amount_register],
            },
            Operation::Query {
                out: current,
                kind: QueryKind::ObjectCounterCount,
                inputs: vec![source, counter_kind],
            },
            Operation::ConstInt {
                out: threshold_register,
                value: i64::from(threshold),
            },
            Operation::CompareInt {
                out: at_threshold,
                left: current,
                right: threshold_register,
                comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
            },
            Operation::ConstBool {
                out: regeneration,
                value: true,
            },
            Operation::If {
                condition: at_threshold,
                then_operations: vec![Operation::ApplyAction {
                    kind: ActionKind::DestroyObject,
                    inputs: vec![source, regeneration],
                    continuation_slot: None,
                    item_bound: 1,
                }],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

fn counter_removal_then_sacrifice_program(counter: CounterKind) -> Program {
    let source = Register::new(0, ValueType::Target);
    let counter_kind = Register::new(1, ValueType::Int);
    let current = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    let threshold = Register::new(4, ValueType::Int);
    let remains = Register::new(5, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CounterChangeProposal,
            Capability::CoreAction(ActionKind::SacrificeObject),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::ConstInt {
                out: amount,
                value: -1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![source, counter_kind, amount],
            },
            Operation::Query {
                out: current,
                kind: QueryKind::ObjectCounterCount,
                inputs: vec![source, counter_kind],
            },
            Operation::ConstInt {
                out: threshold,
                value: 1,
            },
            Operation::CompareInt {
                out: remains,
                left: current,
                right: threshold,
                comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
            },
            Operation::If {
                condition: remains,
                then_operations: Vec::new(),
                else_operations: vec![Operation::ApplyAction {
                    kind: ActionKind::SacrificeObject,
                    inputs: vec![source],
                    continuation_slot: None,
                    item_bound: 1,
                }],
            },
            Operation::Return,
        ],
    }
}

fn counter_removal_then_sacrifice(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::ChangeSourceCounters {
            counter,
            amount: crate::ResolutionNumberExpression::Constant(-1),
            maximum: None,
        },
        EffectSpec::Conditional {
            condition: crate::EffectCondition::Not(inner),
            effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let crate::EffectCondition::SourceCounterCountAfterChangeAtLeast {
        counter: condition_counter,
        change: -1,
        threshold: 1,
    } = inner.as_ref()
    else {
        return None;
    };
    if counter != condition_counter
        || !matches!(
            effect.as_ref(),
            EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice
        )
    {
        return None;
    }
    Some(counter_removal_then_sacrifice_program(*counter))
}

fn source_counter_clear_program(counter: CounterKind, ability_kind: crate::AbilityKind) -> Program {
    let source = Register::new(0, ValueType::Target);
    let counter_kind = Register::new(1, ValueType::Int);
    let current = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: if ability_kind == crate::AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CounterChangeProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::Query {
                out: current,
                kind: QueryKind::ObjectCounterCount,
                inputs: vec![source, counter_kind],
            },
            Operation::CheckedNegate {
                out: amount,
                input: current,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![source, counter_kind, amount],
            },
            Operation::Return,
        ],
    }
}
