//! Lower a bounded object selection to an integer register.
use std::collections::BTreeSet;
use vizier_content_magic::bound_library_search::NameFilter;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation, Program,
    ProgramKind, ProposalKind, QueryKind, RegionKind, Register, SelectorKind, ValueType,
};

use crate::ability_spec::{
    ObjectCount, ObjectCountAmount, ObjectCountComparison, ObjectCountConsumer,
};
use crate::compiler_object_set::{
    RegisterAllocator, filter_existing_objects, select_objects, select_region_objects,
};
use crate::{
    AbilityKind, EffectPlayer, EffectRecipient, EffectSpec, ObjectNumericValue, ObjectSetSelector,
};

pub(super) fn effect(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::CountedObjects { amount, consumer } = effect else {
        return None;
    };
    let target_type = match consumer {
        ObjectCountConsumer::DamageTarget => Some(ValueType::Target),
        ObjectCountConsumer::MillTarget => Some(ValueType::Player),
        ObjectCountConsumer::GainLife { to_target }
            if *to_target || amount.any_count(ObjectCount::uses_player_target) =>
        {
            Some(ValueType::Player)
        }
        ObjectCountConsumer::Draw | ObjectCountConsumer::GainLife { .. } => None,
        ObjectCountConsumer::CreateTokens { token } => {
            return crate::compiler_token::lower_counted(kind, amount, token, false);
        }
        ObjectCountConsumer::ModifyPowerToughness { .. } => return None,
    };
    if amount.any_count(ObjectCount::uses_player_target) && target_type != Some(ValueType::Player) {
        return None;
    }
    let (mut program, bindings, mut registers) =
        invocation(kind, target_type, excludes_source(amount))?;
    append_effect(&mut program, &mut registers, bindings, amount, consumer)?;
    program.operations.push(Operation::Return);
    Some(program)
}

pub(super) fn excludes_source(amount: &ObjectCountAmount) -> bool {
    amount.any_count(|count| {
        matches!(count, ObjectCount::Battlefield { selection, .. }
            if selection.exclude_source)
            || matches!(count, ObjectCount::TransitionBefore { selection, .. } if selection.exclude_source)
    })
}

pub(super) fn invocation(
    kind: AbilityKind,
    target: Option<ValueType>,
    source: bool,
) -> Option<(Program, CountBindings<'static>, RegisterAllocator)> {
    let kind = match kind {
        AbilityKind::Activated | AbilityKind::Spell => ProgramKind::Resolution,
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Static => return None,
    };
    let mut registers = RegisterAllocator::at(0);
    let bindings = CountBindings {
        target: target.map(|ty| registers.next(ty)),
        source: source.then(|| registers.next(ValueType::Object)),
        controller: registers.next(ValueType::Player),
        receipts: &[],
    };
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: bindings
            .target
            .into_iter()
            .chain(bindings.source)
            .chain([bindings.controller])
            .collect(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: Vec::new(),
    };
    if let Some(target) = bindings.target {
        program.operations.push(Operation::ValidateTarget {
            target,
            target_spec: 1,
        });
        program
            .required_capabilities
            .insert(Capability::TargetValidation);
    }
    Some((program, bindings, registers))
}

#[derive(Clone, Copy)]
pub(super) struct CountBindings<'a> {
    pub(super) source: Option<Register>,
    pub(super) controller: Register,
    pub(super) target: Option<Register>,
    pub(super) receipts: &'a [(u32, Register)],
}

pub(super) fn append_effect(
    program: &mut Program,
    registers: &mut RegisterAllocator,
    bindings: CountBindings<'_>,
    amount: &ObjectCountAmount,
    consumer: &ObjectCountConsumer,
) -> Option<()> {
    if let ObjectCountConsumer::MillTarget = consumer {
        let count = append_amount(program, registers, bindings, amount)?;
        crate::compiler_ordered_zones::append_mill(program, registers, bindings.target?, count);
        return Some(());
    }
    if let ObjectCountConsumer::CreateTokens { token } = consumer {
        return crate::compiler_token::append_counted(
            program, registers, bindings, amount, token, false,
        );
    }
    let (kind, capability, recipient) = match consumer {
        ObjectCountConsumer::Draw => (
            ProposalKind::Draw,
            Capability::DrawProposal,
            bindings.controller,
        ),
        ObjectCountConsumer::DamageTarget => (
            ProposalKind::Damage,
            Capability::DamageProposal,
            bindings.target?,
        ),
        ObjectCountConsumer::GainLife { to_target } => (
            ProposalKind::LifeChange,
            Capability::LifeChangeProposal,
            if *to_target {
                bindings.target?
            } else {
                bindings.controller
            },
        ),
        ObjectCountConsumer::ModifyPowerToughness { .. }
        | ObjectCountConsumer::CreateTokens { .. }
        | ObjectCountConsumer::MillTarget => return None,
    };
    let amount = append_amount(program, registers, bindings, amount)?;
    program.required_capabilities.insert(capability);
    program.operations.push(Operation::ProposeEvent {
        kind,
        inputs: vec![recipient, amount],
    });
    Some(())
}

pub(super) fn append_amount(
    program: &mut Program,
    registers: &mut RegisterAllocator,
    bindings: CountBindings<'_>,
    amount: &ObjectCountAmount,
) -> Option<Register> {
    lower_amount(
        amount,
        bindings,
        &mut program.operations,
        registers,
        &mut program.required_capabilities,
    )
}

fn lower_amount(
    amount: &ObjectCountAmount,
    bindings: CountBindings<'_>,
    operations: &mut Vec<Operation>,
    registers: &mut RegisterAllocator,
    capabilities: &mut BTreeSet<Capability>,
) -> Option<Register> {
    match amount {
        ObjectCountAmount::Constant(value) => Some(constant(*value, operations, registers)),
        ObjectCountAmount::Count(count) => {
            lower_count(count, bindings, operations, registers, capabilities)
        }
        ObjectCountAmount::Add(left, right) => {
            let left = lower_amount(left, bindings, operations, registers, capabilities)?;
            let right = lower_amount(right, bindings, operations, registers, capabilities)?;
            let out = registers.next(ValueType::Int);
            operations.push(Operation::CheckedAdd { out, left, right });
            Some(out)
        }
        ObjectCountAmount::Scaled(amount, factor) => {
            let left = lower_amount(amount, bindings, operations, registers, capabilities)?;
            if factor.get() == 1 {
                return Some(left);
            }
            let right = constant(factor.get(), operations, registers);
            let out = registers.next(ValueType::Int);
            operations.push(Operation::CheckedMultiply { out, left, right });
            Some(out)
        }
        ObjectCountAmount::Divided {
            numerator,
            divisor,
            rounding,
        } => {
            let dividend = lower_amount(numerator, bindings, operations, registers, capabilities)?;
            if divisor.get() == 1 {
                return Some(dividend);
            }
            let divisor = constant(divisor.get(), operations, registers);
            let out = registers.next(ValueType::Int);
            operations.push(Operation::CheckedDivide {
                out,
                dividend,
                divisor,
                rounding: *rounding,
            });
            Some(out)
        }
        ObjectCountAmount::Negated(amount) => {
            let input = lower_amount(amount, bindings, operations, registers, capabilities)?;
            let out = registers.next(ValueType::Int);
            operations.push(Operation::CheckedNegate { out, input });
            Some(out)
        }
    }
}

fn constant(
    value: u32,
    operations: &mut Vec<Operation>,
    registers: &mut RegisterAllocator,
) -> Register {
    let out = registers.next(ValueType::Int);
    operations.push(Operation::ConstInt {
        out,
        value: i64::from(value),
    });
    out
}

fn lower_count(
    count: &ObjectCount,
    bindings: CountBindings<'_>,
    operations: &mut Vec<Operation>,
    registers: &mut RegisterAllocator,
    capabilities: &mut BTreeSet<Capability>,
) -> Option<Register> {
    if matches!(count, ObjectCount::ControllerHandSize) {
        let out = registers.next(ValueType::Int);
        operations.push(Operation::Query {
            out,
            kind: QueryKind::PlayerHandSize,
            inputs: vec![bindings.controller],
        });
        capabilities.insert(Capability::StateQuery);
        return Some(out);
    }
    if let ObjectCount::PlayerCards {
        region: RegionKind::Library,
        owner,
        card_types,
        names: None,
    } = count
        && card_types.is_empty()
    {
        let owner = match owner {
            EffectPlayer::AbilityController => bindings.controller,
            EffectPlayer::Target => bindings.target?,
            _ => return None,
        };
        let region = registers.next(ValueType::Region);
        let out = registers.next(ValueType::Int);
        operations.extend([
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Library,
                owner: Some(owner),
            },
            Operation::Query {
                out,
                kind: QueryKind::RegionObjectCount,
                inputs: vec![region],
            },
        ]);
        capabilities.insert(Capability::RegionQuery);
        return Some(out);
    }
    capabilities.extend([Capability::CandidateSelection, Capability::RegionQuery]);
    match count {
        ObjectCount::Battlefield {
            selection,
            comparison,
            names,
        } => {
            let selection_controller = if count.uses_player_target() {
                (EffectRecipient::Target, bindings.target?)
            } else {
                (EffectRecipient::AbilityController, bindings.controller)
            };
            lower(
                selection,
                *comparison,
                names.as_ref(),
                bindings.source,
                Some(selection_controller),
                operations,
                registers,
            )
        }
        ObjectCount::PlayerCards {
            region,
            owner: EffectPlayer::AbilityController,
            card_types,
            names,
        } => count_card_region(
            *region,
            Some(bindings.controller),
            card_types,
            None,
            names.as_ref(),
            operations,
            registers,
        ),
        ObjectCount::AllGraveyardCards {
            card_types,
            owned_by_controller,
            names,
        } => {
            let objects = select_across_graveyards(card_types, operations, registers);
            count_selected_cards(
                objects,
                owned_by_controller.then_some(bindings.controller),
                names.as_ref(),
                operations,
                registers,
            )
        }
        ObjectCount::SharedCards {
            region,
            owned_by_controller,
            card_types,
            names,
        } => count_card_region(
            *region,
            None,
            card_types,
            owned_by_controller.then_some(bindings.controller),
            names.as_ref(),
            operations,
            registers,
        ),
        ObjectCount::PlayerCards { .. } => None,
        ObjectCount::TransitionBefore { result, selection } => {
            let (_, objects) = bindings.receipts.iter().find(|(id, _)| id == result)?;
            let controller = if count.uses_player_target() {
                (EffectRecipient::Target, bindings.target?)
            } else {
                (EffectRecipient::AbilityController, bindings.controller)
            };
            let filtered = filter_existing_objects(
                operations,
                *objects,
                selection,
                bindings.source,
                Some(controller),
                registers,
            )?;
            count_selected_cards(filtered, None, None, operations, registers)
        }
        ObjectCount::ControllerHandSize => unreachable!("hand size is a scalar query"),
    }
}

fn count_card_region(
    kind: RegionKind,
    region_owner: Option<Register>,
    card_types: &[vizier_content_magic::RegionCardType],
    owner_filter: Option<Register>,
    names: Option<&NameFilter>,
    operations: &mut Vec<Operation>,
    registers: &mut RegisterAllocator,
) -> Option<Register> {
    let mask = type_mask(card_types);
    let (selection, objects) = select_region_objects(kind, region_owner, mask, None, registers);
    operations.extend(selection);
    count_selected_cards(objects, owner_filter, names, operations, registers)
}

fn select_across_graveyards(
    card_types: &[vizier_content_magic::RegionCardType],
    operations: &mut Vec<Operation>,
    registers: &mut RegisterAllocator,
) -> Register {
    let players = registers.next(ValueType::PlayerSet);
    let objects = registers.next(ValueType::ObjectSet);
    operations.extend([
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: Vec::new(),
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Select {
            out: objects,
            selector: SelectorKind::ObjectsInGraveyardsOfPlayers,
            inputs: vec![players],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
    ]);
    let mask = type_mask(card_types);
    if mask == 0 {
        return objects;
    }
    let types = constant(u32::from(mask), operations, registers);
    let out = registers.next(ValueType::ObjectSet);
    operations.push(Operation::Select {
        out,
        selector: SelectorKind::ObjectsInSetByRegionCardType,
        inputs: vec![objects, types],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

fn type_mask(card_types: &[vizier_content_magic::RegionCardType]) -> u8 {
    card_types
        .iter()
        .fold(0, |mask, kind| mask | kind.runtime_bit())
}

fn count_selected_cards(
    mut objects: Register,
    owner_filter: Option<Register>,
    names: Option<&NameFilter>,
    operations: &mut Vec<Operation>,
    registers: &mut RegisterAllocator,
) -> Option<Register> {
    if let Some(owner) = owner_filter {
        let out = registers.next(ValueType::ObjectSet);
        operations.push(Operation::Select {
            out,
            selector: SelectorKind::ObjectsInSetOwnedByPlayer,
            inputs: vec![objects, owner],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        objects = out;
    }
    count_selected(objects, names, operations, registers)
}

pub(super) fn lower(
    selection: &ObjectSetSelector,
    comparison: Option<ObjectCountComparison>,
    names: Option<&NameFilter>,
    source: Option<Register>,
    controller: Option<(EffectRecipient, Register)>,
    operations: &mut Vec<Operation>,
    registers: &mut RegisterAllocator,
) -> Option<Register> {
    let (selection, mut objects) = select_objects(selection, source, controller, registers)?;
    operations.extend(selection);
    if let Some(filter) = comparison {
        let (selector, mut inputs) = match filter.property {
            ObjectNumericValue::ManaValue => {
                let any = registers.next(ValueType::Bool);
                operations.push(Operation::ConstBool {
                    out: any,
                    value: false,
                });
                (SelectorKind::ObjectsInSetByManaValue, vec![objects, any])
            }
            ObjectNumericValue::Power => (SelectorKind::ObjectsInSetByPower, vec![objects]),
            ObjectNumericValue::Toughness => return None,
        };
        let comparison = registers.next(ValueType::Int);
        let bound = registers.next(ValueType::Int);
        operations.extend([
            Operation::ConstInt {
                out: comparison,
                value: i64::from(filter.comparison.tag()),
            },
            Operation::ConstInt {
                out: bound,
                value: filter.value,
            },
        ]);
        inputs.extend([comparison, bound]);
        objects = registers.next(ValueType::ObjectSet);
        operations.push(Operation::Select {
            out: objects,
            selector,
            inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
    }
    count_selected(objects, names, operations, registers)
}

fn count_selected(
    mut objects: Register,
    names: Option<&NameFilter>,
    operations: &mut Vec<Operation>,
    registers: &mut RegisterAllocator,
) -> Option<Register> {
    if let Some(names) = names {
        objects = names.select(registers.index(), objects, operations)?;
        *registers = RegisterAllocator::after(objects);
    }
    let amount = registers.next(ValueType::Int);
    operations.push(Operation::Query {
        out: amount,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![objects],
    });
    Some(amount)
}

#[cfg(test)]
#[path = "compiler_object_count_tests.rs"]
pub(crate) mod tests;
