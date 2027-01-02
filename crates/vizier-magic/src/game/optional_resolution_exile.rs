//! An optional move of one announced permanent to face-up exile (603.5).
//! Both seats can see the resolving stack marker. No other card is offered.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::MagicEngine;
use crate::state::{ObjectRole, StackAbilityState, TargetRef};
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityTrait, TargetChooser, TargetObjectDomain,
    TargetPredicate,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{Operation, Program, ProgramKind, ProposalKind, RegionKind, ValueType};

pub(in crate::game) fn supports(definition: &AbilityDefinition, program: &Program) -> bool {
    let [group] = definition.targets.as_slice() else {
        return false;
    };
    // A card in another zone is not an announced permanent. Its optional
    // exile is the instruction of its own program.
    if definition.kind != AbilityKind::Triggered
        || !matches!(
            &group.predicate,
            TargetPredicate::Permanent
                | TargetPredicate::PermanentTypes(_)
                | TargetPredicate::ObjectMatching {
                    domain: TargetObjectDomain::Permanent,
                    ..
                }
        )
        || !definition
            .traits
            .contains(&AbilityTrait::OptionalResolution)
        || group.chooser != TargetChooser::AbilityController
        || group.minimum != 1
        || group.maximum != 1
        || definition.mode_choice.is_some()
        || definition.resolution_payment.is_some()
        || definition.resolution_sacrifice.is_some()
        || definition.resolution_number_choice.is_some()
        || definition.resolution_object_choice.is_some()
        || program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
    {
        return false;
    }
    let [object, controller] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::ResolveRegion {
            out,
            kind: RegionKind::Exile,
            owner: None,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    object.value_type == ValueType::Target
        && controller.value_type == ValueType::Player
        && target == object
        && inputs.as_slice() == [*object, *out, *controller]
}

pub(in crate::game) fn ability(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<&StackAbilityState> {
    let stack = match &engine.rules_query().object(object)?.role {
        ObjectRole::StackAbility(stack) => stack,
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::Spell(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => return None,
    };
    let catalog = engine.pack.catalog();
    let definition = catalog.ability(stack.definition)?;
    supports(definition, catalog.program(stack.program)?).then_some(stack)
}

pub(in crate::game) fn choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let stack = ability(engine, object)?;
    let definition = engine.pack.catalog().ability(stack.definition)?;
    // An illegal sole target skips the decision entirely (608.2b).
    let mut targets = stack.choices.targets();
    let target = targets.next()?;
    let permanent = match target {
        TargetRef::Object(id) => engine.rules_query().object(*id)?,
        TargetRef::Player(_) | TargetRef::Team(_) => return None,
    };
    match &permanent.role {
        ObjectRole::Permanent(_) => {}
        ObjectRole::StackAbility(_)
        | ObjectRole::ZoneCard
        | ObjectRole::Spell(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => return None,
    }
    if targets.next().is_some()
        || !crate::game::query::target_matches(
            engine,
            &definition.targets[0].predicate,
            stack.controller,
            &stack.source,
            Some(&stack.choices.variables),
            target,
        )
    {
        return None;
    }
    super::choice(engine, object, stack)
}
