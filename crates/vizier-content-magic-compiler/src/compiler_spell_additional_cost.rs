//! Typed lowering for spell additional costs that affect resolution.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IntegerComparison, Operation,
    Program, ProgramKind, QueryKind, Register, SelectorKind, ValueType,
};

use crate::{
    AbilityKind, AbilityZone, AdditionalCostSpec, CounterChangeAmount, CounterKind,
    EffectCondition, EffectRecipient, EffectSpec, PermanentType, TargetSpecPredicate,
    ZoneMoveDestination,
};

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Spell
        || spec.additional_costs
            != [AdditionalCostSpec::Exile(
                TargetSpecPredicate::SourceControllerPermanentTypes(vec![PermanentType::Creature]),
            )]
    {
        return None;
    }
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.predicate
            != (TargetSpecPredicate::SourceControllerZoneCards {
                zone: AbilityZone::Graveyard,
                card_types: vec![PermanentType::Creature],
            })
    {
        return None;
    }
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(movement)),
        EffectSpec::Conditional {
            condition: EffectCondition::AdditionalCostObjectHasPermanentSubtype(subtype),
            effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
        optional: false,
        counter: Some(counter),
        amount: CounterChangeAmount::Fixed(1),
        recipient: EffectRecipient::Target,
    }) = effect.as_ref()
    else {
        return None;
    };
    (*movement == ZoneMoveDestination::SourceControllerBattlefield.into()
        && crate::compiler_clause_parts::valid_subtype(subtype))
    .then(|| program(subtype, *counter))
}

fn program(subtype_name: &str, counter_kind: CounterKind) -> Program {
    let object = Register::new(0, ValueType::Object);
    let target = Register::new(1, ValueType::Target);
    let controller = Register::new(2, ValueType::Player);
    let ability = Register::new(3, ValueType::Ability);
    let objects = Register::new(4, ValueType::ObjectSet);
    let subtype = Register::new(5, ValueType::Subtype);
    let matching = Register::new(6, ValueType::ObjectSet);
    let matching_count = Register::new(7, ValueType::Int);
    let zero = Register::new(8, ValueType::Int);
    let condition_holds = Register::new(9, ValueType::Bool);
    let region = Register::new(10, ValueType::Region);
    let counter = Register::new(11, ValueType::Int);
    let amount = Register::new(12, ValueType::Int);
    let ordinal = Register::new(13, ValueType::Int);
    let grant = Register::new(14, ValueType::Bool);
    let exile = Register::new(15, ValueType::Bool);

    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![object, target, controller, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::TargetValidation,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::CounterChangeProposal,
            Capability::CoreAction(ActionKind::CounteredObjectRelocation),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::AsObjectSet {
                out: objects,
                input: object,
            },
            Operation::ConstSubtype {
                out: subtype,
                value: subtype_name.to_owned(),
            },
            Operation::Select {
                out: matching,
                selector: SelectorKind::ObjectsInSetWithSubtype,
                inputs: vec![objects, subtype],
                maximum: 1,
            },
            Operation::Query {
                out: matching_count,
                kind: QueryKind::ObjectSetSize,
                inputs: vec![matching],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CompareInt {
                out: condition_holds,
                left: matching_count,
                right: zero,
                comparison: IntegerComparison::GreaterThan,
            },
            Operation::ResolveRegion {
                out: region,
                kind: vizier_rules::RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: counter,
                value: counter_kind.runtime_tag(),
            },
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ConstInt {
                out: ordinal,
                value: 0,
            },
            Operation::ConstBool {
                out: grant,
                value: false,
            },
            Operation::ConstBool {
                out: exile,
                value: false,
            },
            Operation::ApplyAction {
                kind: ActionKind::CounteredObjectRelocation,
                inputs: vec![
                    target,
                    region,
                    controller,
                    ability,
                    ordinal,
                    grant,
                    exile,
                    counter,
                    amount,
                    condition_holds,
                ],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
