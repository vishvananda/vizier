//! Counter placement on an untargeted object set, lowered to the shared
//! counter-change proposal.
use std::collections::BTreeSet;

use crate::{
    AbilityKind, AbilitySpec, AbilityZone, EffectRecipient, EffectSpec, ObjectNumericValue,
    TriggerEventKind, TriggerSubject,
};
use vizier_rules::{
    Capability, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind,
    ProposalKind, QueryKind, Register, SelectorKind, ValueType,
};

#[derive(Clone, Copy)]
enum PlacementAmount {
    Fixed(i64),
    PerObject(ObjectNumericValue),
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if let Some(program) = lower_targeted(spec) {
        return Some(program);
    }
    let (counter, amount, selection, required_keyword, explicit_simultaneous) =
        match spec.effects.as_slice() {
            [
                EffectSpec::Primitive(crate::EffectPrimitive::PlaceCountersOnSet {
                    counter,
                    amount,
                    selection,
                }),
            ] => (
                *counter,
                PlacementAmount::Fixed(*amount),
                &selection.selector,
                selection.required_keyword,
                selection.explicit_simultaneous,
            ),
            [
                EffectSpec::PlaceCountersByObjectValue {
                    counter,
                    amount,
                    selection,
                },
            ] => (
                *counter,
                PlacementAmount::PerObject(*amount),
                selection,
                None,
                false,
            ),
            _ => return None,
        };
    if !spec.targets.is_empty() {
        return None;
    }
    set_program(
        spec.kind,
        counter,
        amount,
        selection,
        required_keyword,
        explicit_simultaneous || fixed_placement_is_simultaneous(spec),
    )
}

pub(crate) fn each(
    counter: crate::CounterKind,
    amount: ObjectNumericValue,
    selection: &crate::ObjectSetSelector,
) -> Option<Program> {
    set_program(
        AbilityKind::Triggered,
        counter,
        PlacementAmount::PerObject(amount),
        selection,
        None,
        true,
    )
}

fn set_program(
    ability_kind: AbilityKind,
    counter: crate::CounterKind,
    amount: PlacementAmount,
    selection: &crate::ObjectSetSelector,
    required_keyword: Option<crate::GrantedKeyword>,
    simultaneous: bool,
) -> Option<Program> {
    let controller = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let mut allocator = crate::compiler_object_set::RegisterAllocator::after(source);
    let (mut operations, objects) = crate::compiler_object_set::select_objects(
        selection,
        Some(source),
        Some((EffectRecipient::AbilityController, controller)),
        &mut allocator,
    )?;
    let object = allocator.next(ValueType::Object);
    let target = allocator.next(ValueType::Target);
    let kind = allocator.next(ValueType::Int);
    let count = allocator.next(ValueType::Int);
    let placement = [
        Operation::AsTarget {
            out: target,
            input: object,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs: vec![target, kind, count],
        },
    ];
    let iterate = |collection, operations| Operation::ForEach {
        collection,
        item: object,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations,
    };
    let mut required_capabilities = BTreeSet::from([
        Capability::CandidateSelection,
        Capability::RegionQuery,
        Capability::CounterChangeProposal,
    ]);
    let constant_kind = Operation::ConstInt {
        out: kind,
        value: counter.runtime_tag(),
    };
    let placement = match amount {
        PlacementAmount::Fixed(amount) => {
            let mut operations = vec![
                constant_kind,
                Operation::ConstInt {
                    out: count,
                    value: amount,
                },
            ];
            if simultaneous {
                let recipients = if let Some(keyword) = required_keyword {
                    let value = allocator.next(ValueType::Int);
                    let selected = allocator.next(ValueType::ObjectSet);
                    operations.push(Operation::ConstInt {
                        out: value,
                        value: keyword.runtime_tag(),
                    });
                    operations.push(Operation::Select {
                        out: selected,
                        selector: SelectorKind::ObjectsInSetWithKeyword,
                        inputs: vec![objects, value],
                        maximum: MAXIMUM_BOUNDED_ITEMS,
                    });
                    selected
                } else {
                    objects
                };
                operations.push(iterate(recipients, placement.to_vec()));
                Operation::Simultaneous {
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                    operations,
                }
            } else {
                if required_keyword.is_some() {
                    return None;
                }
                operations.extend(placement);
                iterate(objects, operations)
            }
        }
        PlacementAmount::PerObject(amount) => {
            required_capabilities.insert(Capability::StateQuery);
            let zero = allocator.next(ValueType::Int);
            let value = allocator.next(ValueType::Int);
            // A negative amount never removes counters from a placement.
            let mut body = vec![
                Operation::Query {
                    out: value,
                    kind: match amount {
                        ObjectNumericValue::Power => QueryKind::ObjectPower,
                        ObjectNumericValue::Toughness => QueryKind::ObjectToughness,
                        ObjectNumericValue::ManaValue => QueryKind::ObjectManaValue,
                    },
                    inputs: vec![object],
                },
                Operation::CheckedSubtractFloorZero {
                    out: count,
                    left: value,
                    right: zero,
                },
            ];
            body.extend(placement);
            Operation::Simultaneous {
                maximum: MAXIMUM_BOUNDED_ITEMS,
                operations: vec![
                    constant_kind,
                    Operation::ConstInt {
                        out: zero,
                        value: 0,
                    },
                    iterate(objects, body),
                ],
            }
        }
    };
    operations.extend([placement, Operation::Return]);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: match ability_kind {
            AbilityKind::Triggered => ProgramKind::TriggerResolution,
            AbilityKind::Activated | AbilityKind::Spell => ProgramKind::Resolution,
            AbilityKind::Static => return None,
        },
        parameters: vec![controller, source],
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}

fn fixed_placement_is_simultaneous(spec: &AbilitySpec) -> bool {
    // Dedicated spells and guarded triggers may assemble this effect with a
    // different verified program. Ordinary source-entry and activated
    // placements prepare one indexed batch for the current recipient set.
    spec.kind == AbilityKind::Activated
        || spec.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::ZoneChange
                && trigger.subject == TriggerSubject::Source
                && trigger.from_zone.is_none()
                && trigger.to_zone == Some(AbilityZone::Battlefield)
                && trigger.additional_events.is_empty()
                && trigger.observation_condition.is_none()
                && trigger.intervening_condition.is_none()
                && trigger.object_filter.is_none()
                && trigger.resolution_payment.is_none()
                && trigger.resolution_sacrifice.is_none()
        })
}

fn lower_targeted(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::PlaceCountersOnSet {
            counter,
            amount,
            selection,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if selection.required_keyword.is_some() || selection.explicit_simultaneous {
        return None;
    }
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    if target.predicate != crate::TargetSpecPredicate::Player
        || target.minimum != 1
        || target.maximum != 1
        || selection.selector.controller != Some(EffectRecipient::Target)
    {
        return None;
    }
    let targeted = true;
    let controller = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let mut allocator = crate::compiler_object_set::RegisterAllocator::after(source);
    let (mut operations, objects) = crate::compiler_object_set::select_objects(
        &selection.selector,
        Some(source),
        Some((
            if targeted {
                EffectRecipient::Target
            } else {
                EffectRecipient::AbilityController
            },
            controller,
        )),
        &mut allocator,
    )?;
    if targeted {
        operations.insert(
            0,
            Operation::ValidateTarget {
                target: controller,
                target_spec: 1,
            },
        );
    }
    let object = allocator.next(ValueType::Object);
    let target = allocator.next(ValueType::Target);
    let kind = allocator.next(ValueType::Int);
    let count = allocator.next(ValueType::Int);
    let each = Operation::ForEach {
        collection: objects,
        item: object,
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations: vec![
            Operation::ConstInt {
                out: kind,
                value: counter.runtime_tag(),
            },
            Operation::ConstInt {
                out: count,
                value: *amount,
            },
            Operation::AsTarget {
                out: target,
                input: object,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![target, kind, count],
            },
        ],
    };
    operations.push(if targeted {
        Operation::Simultaneous {
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            operations: vec![each],
        }
    } else {
        each
    });
    operations.push(Operation::Return);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: match spec.kind {
            AbilityKind::Triggered => ProgramKind::TriggerResolution,
            AbilityKind::Activated | AbilityKind::Spell => ProgramKind::Resolution,
            AbilityKind::Static => return None,
        },
        parameters: vec![controller, source],
        captures: Vec::new(),
        required_capabilities: {
            let mut capabilities = std::collections::BTreeSet::from([
                Capability::CandidateSelection,
                Capability::RegionQuery,
                Capability::CounterChangeProposal,
            ]);
            if targeted {
                capabilities.insert(Capability::TargetValidation);
            }
            capabilities
        },
        operations,
    })
}
