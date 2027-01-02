#![forbid(clippy::wildcard_enum_match_arm)]
//! Payloads produced by native actions rather than ordinary catalog observers.
//! Registration provenance does not replace recipient reference permissions.
use crate::game::evaluator::{RuntimeValue, literal_value};
use crate::state::TypedValue;
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityLinkRole, AbilityZone, CounterKind, DefinitionCatalog,
    TriggerEventKind, TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, ProgramKind, Register, ScheduleBoundaryKind, ValueType};

#[path = "trigger_capture_schema_registered_combat.rs"]
mod combat;
#[path = "trigger_capture_schema_registered_step.rs"]
pub(in crate::game) mod step;

pub(super) fn valid(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> bool {
    let Some(trigger) = ability.trigger.as_ref() else {
        return false;
    };
    if ability.kind != AbilityKind::Triggered
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_none()
    {
        return false;
    }
    // Token parameters belong to the existing catalog-bound token contract;
    // a reference-only registration must not bypass its definition checks.
    let resolution = catalog
        .program(ability.programs.resolution.expect("checked resolution"))
        .expect("checked program");
    if !ability.token_definitions.is_empty()
        || resolution
            .parameters
            .iter()
            .any(|parameter| parameter.value_type == ValueType::Definition)
    {
        return false;
    }
    if super::super::token_creation_reflexive::valid_capture(ability, catalog, values) {
        return true;
    }
    if ability.link.is_none() {
        return cleanup(ability, catalog, values);
    }
    let Some(caller) = caller(ability, catalog) else {
        return false;
    };
    // A modal creator states its registration in the program of a mode, so
    // this test reads the payload alone.
    if step::capture_free(ability, resolution, values) {
        return true;
    }
    let Some(program) = caller
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    if vizier_content_magic::scheduled_exile_return::is_payload(catalog, ability) {
        return matches!(values, [] | [TypedValue::Object(_)]);
    }
    match trigger.event {
        TriggerEventKind::Damage => {
            vizier_content_magic::delayed_damage_life_gain::is_linked_payload(catalog, ability)
                && (matches!(values, [TypedValue::Object(_)])
                    || matches!(values,[TypedValue::Player(_),TypedValue::Integer(amount)] if amount.get()>0))
        }
        TriggerEventKind::AttackerUnblocked => combat::unblocked(ability, program, values),
        TriggerEventKind::BecomesBlocking => {
            combat::blocking(ability, catalog, caller, program, values)
        }
        // A producer that keeps an object must give a value to a delayed
        // program that reads one. An empty payload is not enough then. A
        // declared capture that no instruction writes keeps nothing.
        TriggerEventKind::StepOrPhase => {
            (!values.is_empty()
                || !keeps_an_object(program)
                || !crate::game::schedule::reads_values(catalog, ability.id))
                && step::valid(ability, program, values)
        }
        TriggerEventKind::SpellCast => {
            trigger.subject == TriggerSubject::Any
                && trigger.step.is_none()
                && trigger.from_zone.is_none()
                && trigger.to_zone.is_none()
                && values.is_empty()
                && vizier_content_magic::scheduled_spell_cast_duration(program).is_some()
        }
        TriggerEventKind::Reflexive
        | TriggerEventKind::EvidenceCollected
        | TriggerEventKind::LastCounterRemoved(_)
        | TriggerEventKind::CounterRemoved(_)
        | TriggerEventKind::CountersRemoved(_)
        | TriggerEventKind::AnyCountersRemoved
        | TriggerEventKind::CountersPlaced(_)
        | TriggerEventKind::AnyCountersPlaced
        | TriggerEventKind::CounterPlaced(_)
        | TriggerEventKind::MiracleRevealed
        | TriggerEventKind::DayNightChanged
        | TriggerEventKind::FinishVoting
        | TriggerEventKind::RoomFullyUnlocked
        | TriggerEventKind::RoomDoorUnlocked
        | TriggerEventKind::TurnsFaceUp
        | TriggerEventKind::Transforms
        | TriggerEventKind::PhasesIn
        | TriggerEventKind::PhasesOut
        | TriggerEventKind::Mutates
        | TriggerEventKind::Specializes
        | TriggerEventKind::AttractionVisited
        | TriggerEventKind::ZoneChange
        | TriggerEventKind::AbilityActivated
        | TriggerEventKind::StateTrigger
        | TriggerEventKind::CombatBlock
        | TriggerEventKind::PermanentTapped
        | TriggerEventKind::LandPlayed
        | TriggerEventKind::AttackersDeclared
        | TriggerEventKind::BecomesBlocked
        | TriggerEventKind::BecomesUntapped
        | TriggerEventKind::ControllerChanged
        | TriggerEventKind::LifeChange
        | TriggerEventKind::BecomesTarget
        | TriggerEventKind::BecomesPlotted
        | TriggerEventKind::ClassLevel(_)
        | TriggerEventKind::BecomesMonstrous
        | TriggerEventKind::DrawCard
        | TriggerEventKind::ExertedAsAttacker
        | TriggerEventKind::CreatureBlocks
        | TriggerEventKind::SpellCopied
        | TriggerEventKind::LifeGain
        | TriggerEventKind::EnlistedAsAttacker
        | TriggerEventKind::SagaChapter(_)
        | TriggerEventKind::FinalChapterTriggered
        | TriggerEventKind::DungeonRoomEntered(_)
        | TriggerEventKind::PlayerAction(_)
        | TriggerEventKind::ObjectAct(_) => false,
    }
}

/// Whether an instruction of `program` keeps an object for what it schedules.
fn keeps_an_object(program: &vizier_rules::Program) -> bool {
    program.operations.iter().any(|operation| {
        matches!(operation, Operation::Capture { value, .. }
            if matches!(value.value_type, ValueType::Object | ValueType::Target))
    })
}

fn caller<'a>(
    ability: &AbilityDefinition,
    catalog: &'a DefinitionCatalog,
) -> Option<&'a AbilityDefinition> {
    let role = match ability.link?.role {
        AbilityLinkRole::Pair => AbilityLinkRole::LinkedReference,
        vizier_content_magic::DELAYED_FOLLOWUP_LINK_ROLE => AbilityLinkRole::Pair,
        AbilityLinkRole::Exiler
        | AbilityLinkRole::LinkedReference
        | AbilityLinkRole::Imprint
        | AbilityLinkRole::Custom(_) => return None,
    };
    let caller = catalog
        .linked_ability_with_role(ability.id, role)
        .and_then(|id| catalog.ability(id))?;
    let armed = if ability.link?.role == AbilityLinkRole::Pair {
        catalog.linked_ability_pair(caller.id)
    } else {
        catalog
            .linked_ability_with_role(caller.id, vizier_content_magic::DELAYED_FOLLOWUP_LINK_ROLE)
    };
    let (link, created) = (caller.link?, ability.link?);
    let linked = if role == AbilityLinkRole::LinkedReference {
        link.creates(created)
    } else {
        link.group == created.group && link.role == role
    };
    (caller.owner == ability.owner && linked && armed == Some(ability.id)).then_some(caller)
}

pub(in crate::game) fn cancellable_schedule_for(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
) -> Option<(vizier_content_magic::ProgramId, ScheduleBoundaryKind, u32)> {
    let producer = caller(ability, catalog)?.programs.resolution?;
    let (boundary, cost) =
        vizier_content_magic::scheduled_cancellation(catalog.program(producer)?)?;
    Some((producer, boundary, cost))
}

fn cleanup(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> bool {
    let trigger = ability.trigger.as_ref().expect("checked trigger");
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || trigger.step.is_some()
    {
        return false;
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .expect("checked resolution");
    let [
        constant,
        Operation::ApplyAction {
            kind: ActionKind::CreateMarkedLandCounterCleanup,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    let Some((register, expected)) = integer(constant) else {
        return false;
    };
    let [TypedValue::Integer(actual), objects @ ..] = values else {
        return false;
    };
    program.kind == ProgramKind::TriggerResolution
        && program.parameters.is_empty()
        && program.captures.is_empty()
        && inputs.as_slice() == [register]
        && CounterKind::from_runtime_tag(expected).is_some()
        && actual.get() == expected
        && (matches!(objects, [TypedValue::Integer(n)] if n.get()==0)
            || (!objects.is_empty()
                && objects
                    .iter()
                    .all(|value| matches!(value, TypedValue::Object(_)))
                && objects
                    .iter()
                    .filter_map(|value| match value {
                        TypedValue::Object(reference) => Some(reference),
                        TypedValue::Bool(_)
                        | TypedValue::Integer(_)
                        | TypedValue::Player(_)
                        | TypedValue::Component(_)
                        | TypedValue::AbilityDefinition(_)
                        | TypedValue::BasicLandType(_)
                        | TypedValue::CardDefinition(_)
                        | TypedValue::CardName(_)
                        | TypedValue::CreatureType(_)
                        | TypedValue::CardType(_)
                        | TypedValue::Color(_)
                        | TypedValue::KeywordAbility(_)
                        | TypedValue::Rule(_) => None,
                    })
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    == objects.len()))
}

fn integer(operation: &Operation) -> Option<(Register, i64)> {
    let (register, RuntimeValue::Int(value)) = literal_value(operation)? else {
        return None;
    };
    (register.value_type == ValueType::Int).then_some((register, value))
}

fn distinct(registers: &[Register]) -> bool {
    registers
        .iter()
        .map(|register| register.index)
        .collect::<std::collections::BTreeSet<_>>()
        .len()
        == registers.len()
}
