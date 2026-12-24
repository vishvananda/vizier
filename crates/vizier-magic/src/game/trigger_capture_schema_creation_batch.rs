//! Exact created incarnations retained by a typed batch’s delayed exile or
//! sacrifice.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::TypedValue;
use vizier_content_magic::{AbilityDefinition, AbilityKind, AbilityLinkRole, DefinitionCatalog};

pub(super) fn valid(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> bool {
    let Some(producer) = catalog
        .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
        .and_then(|id| catalog.ability(id))
    else {
        return false;
    };
    producer
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .is_some_and(|program| end_step_batch(producer.kind, program))
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| {
                *program == vizier_content_magic::captured_set_exile_program()
                    || *program == vizier_content_magic::mobilize_program::sacrifice_program()
            })
        && catalog.linked_ability_pair(producer.id) == Some(ability.id)
        && !values.is_empty()
        && values.len() <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        && values.iter().all(|value| match value {
            TypedValue::Object(_) => true,
            TypedValue::AbilityDefinition(_)
            | TypedValue::BasicLandType(_)
            | TypedValue::Bool(_)
            | TypedValue::CardDefinition(_)
            | TypedValue::CardName(_)
            | TypedValue::Color(_)
            | TypedValue::Component(_)
            | TypedValue::Integer(_)
            | TypedValue::KeywordAbility(_)
            | TypedValue::Player(_)
            | TypedValue::CreatureType(_)
            | TypedValue::CardType(_)
            | TypedValue::Rule(_) => false,
        })
}

/// Both creation programs schedule the same public list of incarnations.
/// The printed count identifies the program, not how many tokens entered
/// after replacements. Verify the complete producer and its boundary.
fn end_step_batch(kind: AbilityKind, program: &vizier_rules::Program) -> bool {
    use vizier_content_magic::token_lifecycle_program::{fixed_batch, source_power_batch};
    let end = vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End);
    if kind == AbilityKind::Activated
        && (program == &source_power_batch(end)
            || program == &vizier_content_magic::encore_program::program())
    {
        return true;
    }
    let [vizier_rules::Operation::ConstInt { value, .. }, ..] = program.operations.as_slice()
    else {
        return false;
    };
    let Some(mut expected) = fixed_batch(*value, end) else {
        return false;
    };
    match kind {
        AbilityKind::Triggered => expected.kind = vizier_rules::ProgramKind::TriggerResolution,
        AbilityKind::Spell | AbilityKind::Activated => {}
        AbilityKind::Static => return false,
    }
    program == &expected
}

#[test]
fn only_exact_creation_programs_can_supply_end_step_captures() {
    use vizier_content_magic::token_lifecycle_program::{fixed_batch, source_power_batch};
    use vizier_rules::{ScheduleBoundaryKind as Boundary, ScheduleStep};
    let end = Boundary::any(ScheduleStep::End);
    let activated =
        |program: &vizier_rules::Program| end_step_batch(AbilityKind::Activated, program);
    assert!(activated(&source_power_batch(end)));
    assert!(!end_step_batch(
        AbilityKind::Spell,
        &source_power_batch(end)
    ));
    let mut fixed = fixed_batch(2, end).unwrap();
    assert!(activated(&fixed));
    assert!(end_step_batch(AbilityKind::Spell, &fixed));
    assert!(!end_step_batch(AbilityKind::Static, &fixed));
    assert!(!end_step_batch(AbilityKind::Triggered, &fixed));
    fixed.kind = vizier_rules::ProgramKind::TriggerResolution;
    assert!(end_step_batch(AbilityKind::Triggered, &fixed));
    assert!(!end_step_batch(AbilityKind::Spell, &fixed));
    assert!(!activated(&fixed));
    fixed.operations.swap(1, 2);
    assert!(!end_step_batch(AbilityKind::Triggered, &fixed));
    assert!(!activated(
        &fixed_batch(2, Boundary::controller(ScheduleStep::End)).unwrap()
    ));
    assert!(!activated(
        &fixed_batch(2, Boundary::any(ScheduleStep::Upkeep)).unwrap()
    ));
}
