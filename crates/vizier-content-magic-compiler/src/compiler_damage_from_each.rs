//! Lower source-attributed damage through two legal announced target groups.

use std::collections::BTreeSet;
use vizier_content_magic::filtered_source_damage::SourceFilter;
use vizier_rules::{
    ActionKind, Capability, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Program,
    ProgramKind, RegionKind, Register, SelectorKind, ValueType,
};

use crate::{
    AbilityKind, AbilitySpec, EffectSpec, PermanentType, SourcePowerDamage, TargetSpecPredicate,
};

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    match (spec.kind, spec.effects.as_slice()) {
        (
            AbilityKind::Spell,
            [EffectSpec::AttributedPowerDamage(SourcePowerDamage::AnnouncedTargets)],
        ) => announced_source_program(spec),
        (
            AbilityKind::Spell,
            [EffectSpec::AttributedPowerDamage(SourcePowerDamage::CreatureSelfDamage)],
        ) if spec.targets.is_empty() => Some(battlefield_source_program()),
        (_, [EffectSpec::AttributedPowerDamage(SourcePowerDamage::FilteredSources(filter))]) => {
            filtered_source_program(spec, filter)
        }
        _ => None,
    }
}

fn filtered_source_program(spec: &AbilitySpec, filter: &SourceFilter) -> Option<Program> {
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    if target.minimum != 1
        || target.maximum != 1
        || target.count_binding != crate::TargetCountBinding::Fixed
    {
        return None;
    }
    let expected = match (spec.kind, filter) {
        (AbilityKind::Spell, SourceFilter::ControlledCreatureSubtypes { first, second })
            if !first.is_empty() && !second.is_empty() && first != second =>
        {
            crate::compiler_fight::fight_creature(
                crate::TargetSpecControllerRelation::NotSourceController,
                false,
            )
        }
        (AbilityKind::Triggered, SourceFilter::OtherControlledSubtype { subtype })
            if !subtype.is_empty() =>
        {
            TargetSpecPredicate::OpponentPermanentTypes(vec![PermanentType::Creature])
        }
        _ => return None,
    };
    (target.predicate == expected).then(|| filter.program())
}

fn announced_source_program(spec: &AbilitySpec) -> Option<Program> {
    let [sources, recipient] = spec.targets.as_slice() else {
        return None;
    };
    if sources.minimum > 1
        || sources.maximum != 2
        || !sources.distinct
        || sources.predicate
            != TargetSpecPredicate::SourceControllerPermanentTypes(vec![PermanentType::Creature])
        || recipient.minimum != 1
        || recipient.maximum != 1
        || !matches!(
            &recipient.predicate,
            TargetSpecPredicate::OpponentPermanentTypes(types)
            | TargetSpecPredicate::PermanentTypesOtherThanTarget { target_group: 1, card_types: types }
            if types.as_slice() == [PermanentType::Creature]
        )
    {
        return None;
    }
    Some(announced_program())
}

pub(crate) fn announced_program() -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let source_group = Register::new(1, ValueType::Int);
    let sources = Register::new(2, ValueType::TargetSet);
    let recipient_group = Register::new(3, ValueType::Int);
    let recipients = Register::new(4, ValueType::TargetSet);
    let recipient = Register::new(5, ValueType::Target);
    let kind = ActionKind::ApplySourcePowerDamageToTarget;
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DamageProposal,
            Capability::CoreAction(kind),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: source_group,
                value: 1,
            },
            Operation::Select {
                out: sources,
                selector: SelectorKind::LegalTargetsInGroup,
                inputs: vec![ability, source_group],
                maximum: 2,
            },
            Operation::ConstInt {
                out: recipient_group,
                value: 2,
            },
            Operation::Select {
                out: recipients,
                selector: SelectorKind::LegalTargetsInGroup,
                inputs: vec![ability, recipient_group],
                maximum: 1,
            },
            Operation::ForEach {
                collection: recipients,
                item: recipient,
                maximum: 1,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ApplyAction {
                    kind,
                    inputs: vec![sources, recipient],
                    continuation_slot: None,
                    item_bound: 2,
                }],
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn battlefield_source_program() -> Program {
    let battlefield = Register::new(0, ValueType::Region);
    let creature_type = Register::new(1, ValueType::Int);
    let creatures = Register::new(2, ValueType::ObjectSet);
    let action = ActionKind::ApplyObjectPowerDamageToSelf;
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::DamageProposal,
            Capability::CoreAction(action),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: battlefield,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: creature_type,
                value: i64::from(PermanentType::Creature.runtime_bit()),
            },
            Operation::Select {
                out: creatures,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![battlefield, creature_type],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![creatures],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}
