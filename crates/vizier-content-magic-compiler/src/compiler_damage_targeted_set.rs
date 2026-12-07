use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, IntegerComparison, IntegerDivisionRounding,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind,
    Register, SelectorKind, ValueType,
};

use crate::{
    AbilityAst, EffectSpec, NumberExpr, NumberVariable, TargetSpecPredicate, ability_spec::one,
    ability_spec::spell_effects,
};

pub(crate) fn damage_divided_among_opponents_creatures() -> (AbilityAst, &'static str, &'static str)
{
    (
        spell_effects(
            vec![one(TargetSpecPredicate::OpponentPlayer)],
            vec![EffectSpec::EvenlyDividedDamage {
                amount: NumberExpr::Variable(NumberVariable::ChosenX),
                recipients: crate::EvenlyDividedDamageRecipients::TargetControllerCreatures,
            }],
            None,
        ),
        "damage.target_opponent_creature_even_division",
        "damage.target_controller_even_division",
    )
}

pub(super) fn lower_effects(spec: &crate::AbilitySpec) -> Option<Program> {
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.predicate != TargetSpecPredicate::OpponentPlayer
    {
        return None;
    }
    let [
        EffectSpec::EvenlyDividedDamage {
            amount: NumberExpr::Variable(NumberVariable::ChosenX),
            recipients: crate::EvenlyDividedDamageRecipients::TargetControllerCreatures,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(target_controller_creatures_program())
}

fn target_controller_creatures_program() -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let amount = Register::new(1, ValueType::Int);
    let group = Register::new(2, ValueType::Int);
    let targets = Register::new(3, ValueType::TargetSet);
    let target = Register::new(4, ValueType::Target);
    let controller = Register::new(5, ValueType::Player);
    let battlefield = Register::new(6, ValueType::Region);
    let creature_type = Register::new(7, ValueType::Int);
    let creatures = Register::new(8, ValueType::ObjectSet);
    let controlled_creatures = Register::new(9, ValueType::ObjectSet);
    let creature_count = Register::new(10, ValueType::Int);
    let zero = Register::new(11, ValueType::Int);
    let has_creatures = Register::new(12, ValueType::Bool);
    let share = Register::new(13, ValueType::Int);
    let creature = Register::new(14, ValueType::Object);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability, amount],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DamageProposal,
            Capability::RegionQuery,
            Capability::StateQuery,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: group,
                value: 1,
            },
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargetsInGroup,
                inputs: vec![ability, group],
                maximum: 1,
            },
            Operation::ResolveRegion {
                out: battlefield,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: creature_type,
                value: i64::from(crate::PermanentType::Creature.runtime_bit()),
            },
            Operation::Select {
                out: creatures,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![battlefield, creature_type],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ForEach {
                collection: targets,
                item: target,
                maximum: 1,
                authority: vizier_rules::IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::Query {
                        out: controller,
                        kind: QueryKind::TargetController,
                        inputs: vec![target],
                    },
                    Operation::Select {
                        out: controlled_creatures,
                        selector: SelectorKind::ObjectsInSetControlledByPlayer,
                        inputs: vec![creatures, controller],
                        maximum: MAXIMUM_BOUNDED_ITEMS,
                    },
                    Operation::Query {
                        out: creature_count,
                        kind: QueryKind::ObjectSetSize,
                        inputs: vec![controlled_creatures],
                    },
                    Operation::ConstInt {
                        out: zero,
                        value: 0,
                    },
                    Operation::CompareInt {
                        out: has_creatures,
                        left: creature_count,
                        right: zero,
                        comparison: IntegerComparison::GreaterThan,
                    },
                    Operation::If {
                        condition: has_creatures,
                        then_operations: vec![
                            Operation::CheckedDivide {
                                out: share,
                                dividend: amount,
                                divisor: creature_count,
                                rounding: IntegerDivisionRounding::Floor,
                            },
                            Operation::Simultaneous {
                                maximum: MAXIMUM_BOUNDED_ITEMS,
                                operations: vec![Operation::ForEach {
                                    collection: controlled_creatures,
                                    item: creature,
                                    maximum: MAXIMUM_BOUNDED_ITEMS,
                                    authority: vizier_rules::IterationAuthority::FiniteCollection,
                                    operations: vec![Operation::ProposeEvent {
                                        kind: ProposalKind::Damage,
                                        inputs: vec![creature, share],
                                    }],
                                }],
                            },
                        ],
                        else_operations: Vec::new(),
                    },
                ],
            },
            Operation::Return,
        ],
    }
}
