//! Exact surrounding graph for a temporary first-strike and Rampage grant.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, DurationKind, Operation, Program, ProgramKind, ValueType,
};

use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityTrait, AbilityZone, DefinitionCatalog,
    GrantedKeyword, StaticOperation, TargetChooser, TargetGroupDefinition, TargetPredicate,
    decode_static_operation,
};

const TARGET: [CaptureSpec; 1] = [CaptureSpec {
    tag: 0,
    kind: CaptureKind::LockedTarget,
    value_type: ValueType::Target,
}];

pub(crate) fn decode(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<(i64, bool)> {
    if !crate::ability_contract::unstaged_metadata(ability)
        || ability.kind != AbilityKind::Spell
        || ability.active_zones.zones.as_slice() != [AbilityZone::Stack]
        || ability.traits != BTreeSet::from([AbilityTrait::SpellAbility])
        || ability.trigger.is_some()
        || !ability.static_contributions.is_empty()
        || ability.captures != TARGET
        || ability.targets.as_slice()
            != [TargetGroupDefinition {
                maximum_source_counter: None,
                minimum: 1,
                maximum: 1,
                predicate: TargetPredicate::PermanentTypes(vec![
                    catalog.registries.card_types.id_for("Creature")?,
                ]),
                distinct: true,
                chooser: TargetChooser::AbilityController,
            }]
    {
        return None;
    }
    let resolution = ability.programs.resolution?;
    let [keyword, grant] = ability.programs.continuous.as_slice() else {
        return None;
    };
    if ability.programs
        != (AbilityPrograms {
            resolution: Some(resolution),
            continuous: vec![*keyword, *grant],
            ..AbilityPrograms::default()
        })
        || !target_resolution(catalog.program(resolution)?)
    {
        return None;
    }
    let keyword = contribution(catalog.program(*keyword)?)?;
    if keyword
        != (StaticOperation::GrantKeyword {
            target_capture: 0,
            keyword: GrantedKeyword::FirstStrike,
        })
    {
        return None;
    }
    let StaticOperation::GrantAbility {
        independent: false,
        ordinal,
        only_if_no_rampage,
    } = contribution(catalog.program(*grant)?)?
    else {
        return None;
    };
    let trigger = catalog.ability(catalog.ability_on_owner(ability.owner, ordinal)?)?;
    Some((
        super::decode_rampage_trigger(catalog, trigger)?,
        only_if_no_rampage,
    ))
}

fn contribution(program: &Program) -> Option<StaticOperation> {
    if !super::program::current(program)
        || program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || program.captures != TARGET
    {
        return None;
    }
    decode_static_operation(program).ok()
}

fn target_resolution(program: &Program) -> bool {
    let [target, ability] = program.parameters.as_slice() else {
        return false;
    };
    if !super::program::current(program)
        || program.kind != ProgramKind::Resolution
        || target.value_type != ValueType::Target
        || ability.value_type != ValueType::Ability
        || program.captures != TARGET
    {
        return false;
    }
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::Capture {
            capture_tag: 0,
            value: captured,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    validated == target
        && captured == target
        && duration.value_type == ValueType::Duration
        && inputs.as_slice() == [*ability, *duration]
}
