//! Captures, immediate effects and delayed registration are independent axes.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, CapturedRuleKind,
    DurationKind, IR_VERSION, IntegerComparison, Operation, Program, ProgramKind, QueryKind,
    Register, ScheduleBoundaryKind, ValueType,
};

use super::{DELAYED_TARGET_CAPTURE, SCHEDULED_OBJECT_CAPTURE};

type CaptureBinding = (CaptureSpec, Register);
type BindingOutput = (Vec<CaptureBinding>, Vec<Operation>, u16);
type ProgramOutput<'a> = (
    &'a mut u16,
    &'a mut Vec<Operation>,
    &'a mut BTreeSet<Capability>,
);

#[derive(Clone, Copy)]
pub(super) enum Recipient {
    Source,
    Target,
}

#[derive(Clone, Copy)]
pub(super) enum Immediate {
    None,
    Mana {
        color: crate::ManaColor,
        amount: u32,
    },
    Continuous {
        capture_target_power: bool,
        controller_capture: Option<u16>,
    },
    SetTappedAndContinuous {
        tapped: bool,
        controller_capture: u16,
    },
    ContinuousAndRules {
        rules: [CapturedRuleKind; 2],
    },
    ContinuousAndRule {
        rule: CapturedRuleKind,
    },
    Rule(CapturedRuleKind),
}

#[derive(Clone, Copy)]
pub(super) enum Registration {
    Boundary {
        boundary: ScheduleBoundaryKind,
        activation_threshold: Option<u32>,
    },
    ZoneChange,
    ZoneChangeSubjectPayload,
    SourceRelease,
    ZoneChangePair,
    ControllerChange,
    CombatBlock,
}

struct LoweringSetup {
    target: bool,
    threshold: Option<u32>,
    subject: Register,
    source: Register,
    ability: Register,
    controller_capture: Option<u16>,
    controller: Option<Register>,
    parameters: Vec<Register>,
    next_register: u16,
    source_target: Option<Register>,
}

pub(super) fn lower_delayed_spell_cast(effect_duration: DurationKind) -> Program {
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let target = Register::new(2, ValueType::Target);
    let duration = Register::new(3, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateDelayedTriggeredAbility,
        )]),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: source,
            },
            Operation::ConstDuration {
                out: duration,
                value: effect_duration,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateDelayedTriggeredAbility,
                inputs: vec![ability, target, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

/// The caller supplies the contribution programs and linked payload separately.
/// Neither their count nor the delayed action selects a resolution template.
pub(super) fn lower(
    recipient: Recipient,
    immediate: Immediate,
    registration: Registration,
    effect_duration: DurationKind,
) -> Option<Program> {
    lower_parts(recipient, immediate, registration, Some(effect_duration))
}

pub(super) fn lower_boundary_only(
    recipient: Recipient,
    boundary: vizier_rules::ScheduleBoundaryKind,
) -> Option<Program> {
    let mut program = lower_parts(
        recipient,
        Immediate::None,
        Registration::Boundary {
            boundary,
            activation_threshold: None,
        },
        None,
    )?;
    program.kind = ProgramKind::TriggerResolution;
    Some(program)
}

fn lower_parts(
    recipient: Recipient,
    immediate: Immediate,
    registration: Registration,
    effect_duration: Option<DurationKind>,
) -> Option<Program> {
    let LoweringSetup {
        target,
        threshold,
        subject,
        source,
        ability,
        controller_capture,
        controller,
        parameters,
        mut next_register,
        source_target,
    } = lowering_setup(recipient, immediate, registration)?;
    let zone_change = matches!(
        registration,
        Registration::ZoneChange
            | Registration::ZoneChangeSubjectPayload
            | Registration::ZoneChangePair
    );
    let source_release = matches!(registration, Registration::SourceRelease);
    let combat_block = matches!(registration, Registration::CombatBlock);
    let (mut operations, mut capabilities) = initial_target_validation(target, subject);
    let (mut bindings, binding_operations, updated_next_register) = schedule_bindings(
        registration,
        subject,
        source,
        controller_capture,
        controller,
        next_register,
    );
    operations.extend(binding_operations);
    next_register = updated_next_register;
    let subject_tag = if zone_change {
        DELAYED_TARGET_CAPTURE
    } else {
        SCHEDULED_OBJECT_CAPTURE
    };
    if let Immediate::Continuous {
        capture_target_power: true,
        ..
    } = immediate
    {
        if !target {
            return None;
        }
        capture_target_power(
            subject,
            subject_tag,
            &mut next_register,
            &mut bindings,
            &mut operations,
        );
        capabilities.insert(Capability::StateQuery);
    }
    operations.extend(bindings.iter().map(|(capture, value)| Operation::Capture {
        capture_tag: capture.tag,
        value: *value,
    }));
    let duration = register(&mut next_register, ValueType::Duration);
    // Reserve registration registers before rule operands to retain the
    // published register layout; their semantic ownership remains separate.
    let threshold_registers = threshold.map(|_| {
        [
            register(&mut next_register, ValueType::Int),
            register(&mut next_register, ValueType::Int),
            register(&mut next_register, ValueType::Bool),
        ]
    });
    let boundary = match registration {
        Registration::Boundary { .. } => {
            Some(register(&mut next_register, ValueType::ScheduleBoundary))
        }
        Registration::ZoneChange
        | Registration::ZoneChangeSubjectPayload
        | Registration::ZoneChangePair
        | Registration::SourceRelease
        | Registration::ControllerChange
        | Registration::CombatBlock => None,
    };
    if effect_duration.is_some() || !matches!(immediate, Immediate::None) {
        append_immediate(
            immediate,
            effect_duration?,
            subject,
            ability,
            duration,
            controller,
            (&mut next_register, &mut operations, &mut capabilities),
        )?;
    }
    match registration {
        Registration::Boundary {
            boundary: value, ..
        } => {
            let boundary = boundary?;
            let condition =
                threshold
                    .zip(threshold_registers)
                    .map(|(value, [count, limit, met])| {
                        capabilities.insert(Capability::StateQuery);
                        operations.extend([
                            Operation::Query {
                                out: count,
                                kind: QueryKind::AbilityActivationsThisTurn,
                                inputs: vec![source, ability],
                            },
                            Operation::ConstInt {
                                out: limit,
                                // A mana program is evaluated while paying the
                                // activation, before this use is recorded.
                                value: i64::from(value)
                                    - i64::from(matches!(immediate, Immediate::Mana { .. })),
                            },
                            Operation::CompareInt {
                                out: met,
                                left: count,
                                right: limit,
                                comparison: IntegerComparison::GreaterThanOrEqual,
                            },
                        ]);
                        met
                    });
            operations.push(Operation::ConstScheduleBoundary {
                out: boundary,
                value,
            });
            let scheduled = action(ActionKind::ScheduleProgram, vec![ability, boundary]);
            operations.push(match condition {
                Some(condition) => Operation::If {
                    condition,
                    then_operations: vec![scheduled],
                    else_operations: Vec::new(),
                },
                None => scheduled,
            });
            capabilities.insert(Capability::CoreAction(ActionKind::ScheduleProgram));
        }
        Registration::SourceRelease | Registration::CombatBlock => {
            let delayed_subject = if source_release || combat_block {
                let target = register(&mut next_register, ValueType::Target);
                operations.push(Operation::AsTarget {
                    out: target,
                    input: source,
                });
                target
            } else {
                subject
            };
            operations.push(action(
                ActionKind::CreateDelayedTriggeredAbility,
                vec![ability, delayed_subject, duration],
            ));
            capabilities.insert(Capability::CoreAction(
                ActionKind::CreateDelayedTriggeredAbility,
            ));
        }
        Registration::ZoneChange
        | Registration::ZoneChangeSubjectPayload
        | Registration::ZoneChangePair => {
            let paired = matches!(registration, Registration::ZoneChangePair);
            operations.extend(zone_change_registration(
                paired,
                (ability, subject, source, source_target, duration),
            )?);
            capabilities.insert(Capability::CoreAction(
                ActionKind::CreateDelayedTriggeredAbility,
            ));
        }
        Registration::ControllerChange => {
            let watcher_duration = register(&mut next_register, ValueType::Duration);
            operations.extend([
                Operation::ConstDuration {
                    out: watcher_duration,
                    value: DurationKind::Permanent,
                },
                action(
                    ActionKind::CreateDelayedTriggeredAbility,
                    vec![ability, subject, watcher_duration],
                ),
            ]);
            capabilities.insert(Capability::CoreAction(
                ActionKind::CreateDelayedTriggeredAbility,
            ));
        }
    }
    operations.push(Operation::Return);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: bindings.into_iter().map(|(capture, _)| capture).collect(),
        required_capabilities: capabilities,
        operations,
    })
}

fn append_immediate(
    immediate: Immediate,
    effect_duration: DurationKind,
    subject: Register,
    ability: Register,
    duration: Register,
    controller: Option<Register>,
    (next_register, operations, capabilities): ProgramOutput<'_>,
) -> Option<()> {
    match immediate {
        Immediate::None => operations.push(Operation::ConstDuration {
            out: duration,
            value: effect_duration,
        }),
        Immediate::Mana { color, amount } => {
            let controller = controller?;
            let resource = register(next_register, ValueType::Int);
            let amount_register = register(next_register, ValueType::Int);
            capabilities.insert(Capability::CoreAction(ActionKind::AddResource));
            operations.extend([
                Operation::ConstInt {
                    out: resource,
                    value: color as i64,
                },
                Operation::ConstInt {
                    out: amount_register,
                    value: i64::from(amount),
                },
                action(
                    ActionKind::AddResource,
                    vec![controller, resource, amount_register],
                ),
            ]);
            operations.push(Operation::ConstDuration {
                out: duration,
                value: effect_duration,
            });
        }
        Immediate::Continuous { .. } => {
            capabilities.insert(Capability::CoreAction(ActionKind::CreateContinuousEffect));
            operations.extend([
                Operation::ConstDuration {
                    out: duration,
                    value: effect_duration,
                },
                action(ActionKind::CreateContinuousEffect, vec![ability, duration]),
            ]);
        }
        Immediate::SetTappedAndContinuous { tapped, .. } => {
            let tapped_value = register(next_register, ValueType::Bool);
            capabilities.insert(Capability::CoreAction(ActionKind::SetObjectTapped));
            capabilities.insert(Capability::CoreAction(ActionKind::CreateContinuousEffect));
            operations.extend([
                Operation::ConstBool {
                    out: tapped_value,
                    value: tapped,
                },
                action(ActionKind::SetObjectTapped, vec![subject, tapped_value]),
                Operation::ConstDuration {
                    out: duration,
                    value: effect_duration,
                },
                action(ActionKind::CreateContinuousEffect, vec![ability, duration]),
            ]);
        }
        Immediate::ContinuousAndRules { rules } => {
            let continuous_duration = register(next_register, ValueType::Duration);
            capabilities.insert(Capability::CoreAction(ActionKind::CreateContinuousEffect));
            operations.extend([
                Operation::ConstDuration {
                    out: continuous_duration,
                    value: effect_duration.clone(),
                },
                action(
                    ActionKind::CreateContinuousEffect,
                    vec![ability, continuous_duration],
                ),
            ]);
            for rule in rules {
                let rule_duration = register(next_register, ValueType::Duration);
                let lowered = crate::compiler_rule_effect::lower(
                    rule,
                    subject,
                    rule_duration,
                    register(next_register, ValueType::CapturedRule),
                    effect_duration.clone(),
                )?;
                capabilities.insert(lowered.capability);
                operations.extend(lowered.operations);
            }
            operations.push(Operation::ConstDuration {
                out: duration,
                value: effect_duration,
            });
        }
        Immediate::ContinuousAndRule { rule } => {
            let continuous_duration = register(next_register, ValueType::Duration);
            capabilities.insert(Capability::CoreAction(ActionKind::CreateContinuousEffect));
            operations.extend([
                Operation::ConstDuration {
                    out: continuous_duration,
                    value: effect_duration.clone(),
                },
                action(
                    ActionKind::CreateContinuousEffect,
                    vec![ability, continuous_duration],
                ),
            ]);
            let rule_duration = register(next_register, ValueType::Duration);
            let lowered = crate::compiler_rule_effect::lower(
                rule,
                subject,
                rule_duration,
                register(next_register, ValueType::CapturedRule),
                effect_duration.clone(),
            )?;
            capabilities.insert(lowered.capability);
            operations.extend(lowered.operations);
            operations.push(Operation::ConstDuration {
                out: duration,
                value: effect_duration,
            });
        }
        Immediate::Rule(rule) => {
            let rule = crate::compiler_rule_effect::lower(
                rule,
                subject,
                duration,
                register(next_register, ValueType::CapturedRule),
                effect_duration,
            )?;
            capabilities.insert(rule.capability);
            operations.extend(rule.operations);
        }
    }
    Some(())
}

fn lowering_setup(
    recipient: Recipient,
    immediate: Immediate,
    registration: Registration,
) -> Option<LoweringSetup> {
    let target = matches!(recipient, Recipient::Target);
    let zone_change = matches!(
        registration,
        Registration::ZoneChange
            | Registration::ZoneChangeSubjectPayload
            | Registration::ZoneChangePair
    );
    let source_release = matches!(registration, Registration::SourceRelease);
    // A zone-change registration observes a target and retains its source for
    // the linked payload. A source-only binding cannot express that contract.
    if (zone_change || source_release) && !target {
        return None;
    }
    let threshold = match registration {
        Registration::Boundary {
            activation_threshold,
            ..
        } => activation_threshold,
        Registration::ZoneChange
        | Registration::ZoneChangeSubjectPayload
        | Registration::ZoneChangePair
        | Registration::SourceRelease
        | Registration::ControllerChange
        | Registration::CombatBlock => None,
    };
    let subject = Register::new(
        0,
        if target {
            ValueType::Target
        } else {
            ValueType::Object
        },
    );
    let separate_source = target && (zone_change || source_release || threshold.is_some());
    let source = if separate_source {
        Register::new(1, ValueType::Object)
    } else {
        subject
    };
    let ability = Register::new(if separate_source { 2 } else { 1 }, ValueType::Ability);
    let controller_capture = controller_capture(immediate);
    if controller_capture.is_some()
        && !source_release
        && !matches!(registration, Registration::ControllerChange)
    {
        return None;
    }
    let controller =
        controller_capture.map(|_| Register::new(ability.index + 1, ValueType::Player));
    let controller = controller.or_else(|| {
        matches!(immediate, Immediate::Mana { .. })
            .then(|| Register::new(ability.index + 1, ValueType::Player))
    });
    let parameters = if matches!(immediate, Immediate::Mana { .. }) {
        // A mana ability cannot target. Use the payer-first input layout
        // shared by other mana producers, with the linked definition last.
        if target {
            return None;
        }
        vec![controller?, source, ability]
    } else {
        std::iter::once(subject)
            .chain(separate_source.then_some(source))
            .chain([ability])
            .chain(controller)
            .collect()
    };
    let mut next_register = ability.index + 1 + u16::from(controller.is_some());
    let source_target = matches!(registration, Registration::ZoneChangePair)
        .then(|| register(&mut next_register, ValueType::Target));
    Some(LoweringSetup {
        target,
        threshold,
        subject,
        source,
        ability,
        controller_capture,
        controller,
        parameters,
        next_register,
        source_target,
    })
}

fn initial_target_validation(
    target: bool,
    subject: Register,
) -> (Vec<Operation>, BTreeSet<Capability>) {
    if !target {
        return (Vec::new(), BTreeSet::new());
    }
    (
        vec![Operation::ValidateTarget {
            target: subject,
            target_spec: 1,
        }],
        BTreeSet::from([Capability::TargetValidation]),
    )
}

fn controller_capture(immediate: Immediate) -> Option<u16> {
    match immediate {
        Immediate::None
        | Immediate::Mana { .. }
        | Immediate::Rule(_)
        | Immediate::ContinuousAndRules { .. }
        | Immediate::ContinuousAndRule { .. } => None,
        Immediate::Continuous {
            controller_capture, ..
        } => controller_capture,
        Immediate::SetTappedAndContinuous {
            controller_capture, ..
        } => Some(controller_capture),
    }
}

fn schedule_bindings(
    registration: Registration,
    subject: Register,
    source: Register,
    controller_capture: Option<u16>,
    controller: Option<Register>,
    mut next_register: u16,
) -> BindingOutput {
    let zone_change = matches!(
        registration,
        Registration::ZoneChange
            | Registration::ZoneChangeSubjectPayload
            | Registration::ZoneChangePair
    );
    let source_release = matches!(registration, Registration::SourceRelease);
    let combat_block = matches!(registration, Registration::CombatBlock);
    let mut bindings = Vec::new();
    if matches!(
        registration,
        Registration::ZoneChange | Registration::ZoneChangePair
    ) {
        bindings.push((
            CaptureSpec {
                tag: SCHEDULED_OBJECT_CAPTURE,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            },
            source,
        ));
    }
    if matches!(registration, Registration::ZoneChangeSubjectPayload) {
        bindings.push((
            CaptureSpec {
                tag: SCHEDULED_OBJECT_CAPTURE,
                kind: CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            },
            subject,
        ));
    }
    if source_release {
        bindings.extend([
            (
                CaptureSpec {
                    tag: SCHEDULED_OBJECT_CAPTURE,
                    kind: CaptureKind::LockedTarget,
                    value_type: ValueType::Target,
                },
                subject,
            ),
            (
                CaptureSpec {
                    tag: DELAYED_TARGET_CAPTURE,
                    kind: CaptureKind::SourceAtCreation,
                    value_type: ValueType::Object,
                },
                source,
            ),
        ]);
    }
    let mut operations = Vec::new();
    if let (Some(controller_capture), Some(controller)) = (controller_capture, controller) {
        let controller_target = register(&mut next_register, ValueType::Target);
        operations.push(Operation::AsTarget {
            out: controller_target,
            input: controller,
        });
        bindings.push((
            CaptureSpec {
                tag: controller_capture,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Target,
            },
            controller_target,
        ));
    }
    if !source_release && !combat_block {
        bindings.push((
            CaptureSpec {
                tag: if zone_change {
                    DELAYED_TARGET_CAPTURE
                } else {
                    SCHEDULED_OBJECT_CAPTURE
                },
                kind: if subject.value_type == ValueType::Target {
                    CaptureKind::LockedTarget
                } else {
                    CaptureKind::SourceAtCreation
                },
                value_type: subject.value_type,
            },
            subject,
        ));
    }
    (bindings, operations, next_register)
}

/// A paired registration observes both the target and the source, and either
/// departure runs the one linked payload bound to the same operands.
fn zone_change_registration(
    paired: bool,
    (ability, subject, source, source_target, duration): (
        Register,
        Register,
        Register,
        Option<Register>,
        Register,
    ),
) -> Option<Vec<Operation>> {
    let observe_subject = action(
        ActionKind::CreateDelayedTriggeredAbility,
        vec![ability, subject, duration],
    );
    if !paired {
        return Some(vec![observe_subject]);
    }
    let source_target = source_target?;
    Some(vec![
        Operation::AsTarget {
            out: source_target,
            input: source,
        },
        action(
            ActionKind::CreateDelayedTriggeredAbility,
            vec![ability, source_target, duration],
        ),
        observe_subject,
    ])
}

fn capture_target_power(
    subject: Register,
    subject_tag: u16,
    next_register: &mut u16,
    bindings: &mut Vec<(CaptureSpec, Register)>,
    operations: &mut Vec<Operation>,
) {
    let power = register(next_register, ValueType::Int);
    let zero = register(next_register, ValueType::Int);
    let nonnegative = register(next_register, ValueType::Int);
    operations.extend([
        Operation::Query {
            out: power,
            kind: QueryKind::TargetPower,
            inputs: vec![subject],
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CheckedSubtractFloorZero {
            out: nonnegative,
            left: power,
            right: zero,
        },
    ]);
    for (tag, value) in [(subject_tag + 1, nonnegative), (subject_tag + 2, zero)] {
        bindings.push((
            CaptureSpec {
                tag,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
            value,
        ));
    }
}

fn register(next: &mut u16, value_type: ValueType) -> Register {
    let result = Register::new(*next, value_type);
    *next += 1;
    result
}

fn action(kind: ActionKind, inputs: Vec<Register>) -> Operation {
    Operation::ApplyAction {
        kind,
        inputs,
        continuation_slot: None,
        item_bound: 1,
    }
}
