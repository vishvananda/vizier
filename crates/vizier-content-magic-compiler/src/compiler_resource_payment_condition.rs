//! A conditional gain after resource payment observes the final payment state.
use crate::compiler_object_set::{RegisterAllocator, select_objects};
use crate::{EffectCondition, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr};
use vizier_rules::{
    Capability, IntegerComparison, Operation, Program, ProposalKind, QueryKind, Register, ValueType,
};

pub(crate) fn controlled_subtype_gain(
    subtypes: Vec<String>,
    amount: &NumberExpr,
) -> Option<EffectSpec> {
    let mut result = None;
    for subtype in subtypes.into_iter().rev() {
        let mut selector = crate::compiler_object_set::creature_selector(
            None,
            Some(EffectRecipient::AbilityController),
        );
        selector.permanent_types.clear();
        selector.required_subtypes = vec![subtype];
        result = Some(EffectSpec::Conditional {
            condition: EffectCondition::ObjectSetNonEmpty(Box::new(selector)),
            effect: Box::new(EffectSpec::Primitive(EffectPrimitive::LifeGain {
                amount: amount.clone(),
                recipient: EffectRecipient::AbilityController,
            })),
            otherwise: result.map(Box::new),
        });
    }
    result
}

pub(super) fn append(mut program: Program, effect: &EffectSpec) -> Option<Program> {
    let [player] = program.parameters.as_slice() else {
        return None;
    };
    let player = *player;
    let mut registers = RegisterAllocator::at(crate::compiler::spell_cantrip::next_register_index(
        &program,
    )?);
    program.operations.pop()?;
    program
        .operations
        .extend(lower(effect, player, &mut registers)?);
    program.operations.push(Operation::Return);
    program.required_capabilities.extend([
        Capability::RegionQuery,
        Capability::CandidateSelection,
        Capability::StateQuery,
        Capability::LifeChangeProposal,
    ]);
    Some(program)
}

fn lower(
    effect: &EffectSpec,
    player: Register,
    registers: &mut RegisterAllocator,
) -> Option<Vec<Operation>> {
    match effect {
        EffectSpec::Primitive(EffectPrimitive::LifeGain {
            amount: NumberExpr::Constant(value),
            recipient: EffectRecipient::AbilityController,
        }) => {
            let amount = registers.next(ValueType::Int);
            Some(vec![
                Operation::ConstInt {
                    out: amount,
                    value: *value,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![player, amount],
                },
            ])
        }
        EffectSpec::Conditional {
            condition: EffectCondition::ObjectSetNonEmpty(selector),
            effect,
            otherwise,
        } => {
            let (mut operations, objects) = select_objects(
                selector,
                None,
                Some((EffectRecipient::AbilityController, player)),
                registers,
            )?;
            let count = registers.next(ValueType::Int);
            let zero = registers.next(ValueType::Int);
            let condition = registers.next(ValueType::Bool);
            operations.extend([
                Operation::Query {
                    out: count,
                    kind: QueryKind::ObjectSetSize,
                    inputs: vec![objects],
                },
                Operation::ConstInt {
                    out: zero,
                    value: 0,
                },
                Operation::CompareInt {
                    out: condition,
                    left: count,
                    right: zero,
                    comparison: IntegerComparison::GreaterThan,
                },
                Operation::If {
                    condition,
                    then_operations: lower(effect, player, registers)?,
                    else_operations: otherwise.as_ref().map_or_else(
                        || Some(Vec::new()),
                        |effect| lower(effect, player, registers),
                    )?,
                },
            ]);
            Some(operations)
        }
        _ => None,
    }
}
