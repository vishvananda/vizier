use super::super::evaluator::ProgramCapture;
use super::super::query::RulesQuery;
use super::{EngineFault, targeted_grant_ability_program};

pub(super) fn continuous_effect_count(
    engine: RulesQuery<'_>,
    ability: vizier_content_magic::AbilityDefId,
    resolution: Option<vizier_content_magic::ProgramId>,
    captures: &[ProgramCapture],
) -> Result<usize, EngineFault> {
    let ability = engine
        .pack
        .catalog()
        .continuous_program_owner(ability)
        .ok_or(EngineFault::Characteristics)?;
    let contributions = contributions(ability, resolution);
    if contributions.is_empty() {
        return Err(EngineFault::Characteristics);
    }
    let mana_marker_active = mana_marker_active(engine, contributions, captures)?;
    let mut grouped = false;
    let mut standalone = 0usize;
    for contribution in contributions {
        let program = engine
            .pack
            .catalog()
            .program(*contribution)
            .ok_or(EngineFault::Characteristics)?;
        let operation = vizier_content_magic::decode_static_operation(program)
            .map_err(|_| EngineFault::Characteristics)?;
        let mana_marker = mana_production_marker(&operation);
        if mana_marker_active && mana_marker.is_none() {
            continue;
        }
        if let Some(creation) = creation_marker(&operation)
            && !captures.iter().any(|capture| capture.tag == creation)
        {
            continue;
        }
        if let Some(marker) = mana_marker
            && !captures.iter().any(|capture| capture.tag == marker)
        {
            continue;
        }
        let target_capture = characteristic_target_capture(program, &operation)?;
        if target_capture.is_some()
            && !captures
                .iter()
                .any(|capture| Some(capture.tag) == target_capture)
        {
            continue;
        }
        if mana_marker.is_some() || super::is_query_operation(&operation) {
            standalone = standalone
                .checked_add(1)
                .ok_or(EngineFault::EffectIdentity)?;
        } else {
            grouped = true;
        }
    }
    standalone
        .checked_add(usize::from(grouped))
        .ok_or(EngineFault::EffectIdentity)
}

pub(super) fn mana_production_marker(
    operation: &vizier_content_magic::StaticOperation,
) -> Option<u16> {
    match operation {
        vizier_content_magic::StaticOperation::ChooseLandTapColor { marker_capture }
        | vizier_content_magic::StaticOperation::ReplaceManaProduction { marker_capture, .. }
        | vizier_content_magic::StaticOperation::AddManaOnTap { marker_capture, .. } => {
            Some(*marker_capture)
        }
        _ => None,
    }
}

/// The capture that a creation wrote for a contribution that names no object.
/// Another creation of the same ability does not write it.
pub(super) fn creation_marker(operation: &vizier_content_magic::StaticOperation) -> Option<u16> {
    if let vizier_content_magic::StaticOperation::RuleMatching {
        creation_capture, ..
    }
    | vizier_content_magic::StaticOperation::PlayerRule { creation_capture } = operation
    {
        Some(*creation_capture)
    } else {
        None
    }
}

pub(super) fn mana_marker_active(
    engine: RulesQuery<'_>,
    contributions: &[vizier_content_magic::ProgramId],
    captures: &[ProgramCapture],
) -> Result<bool, EngineFault> {
    contributions
        .iter()
        .map(|contribution| {
            let program = engine
                .pack
                .catalog()
                .program(*contribution)
                .ok_or(EngineFault::Characteristics)?;
            let operation = vizier_content_magic::decode_static_operation(program)
                .map_err(|_| EngineFault::Characteristics)?;
            Ok(mana_production_marker(&operation)
                .is_some_and(|marker| captures.iter().any(|capture| capture.tag == marker)))
        })
        .try_fold(false, |active, marker| Ok(active || marker?))
}

pub(super) fn characteristic_target_capture(
    program: &vizier_rules::Program,
    operation: &vizier_content_magic::StaticOperation,
) -> Result<Option<u16>, EngineFault> {
    match operation {
        vizier_content_magic::StaticOperation::CantBeBlocked { target_capture }
        | vizier_content_magic::StaticOperation::CantBeRegenerated { target_capture } => {
            Ok(Some(*target_capture))
        }
        vizier_content_magic::StaticOperation::GrantAbility { .. }
            if targeted_grant_ability_program(program) =>
        {
            Ok(program.captures.first().map(|capture| capture.tag))
        }
        _ => operation
            .characteristic_target_capture_for_program(program)
            .map_err(|_| EngineFault::Characteristics),
    }
}

/// A mode's contribution scope is selected by its verified resolution program.
pub(super) fn contributions(
    ability: &vizier_content_magic::AbilityDefinition,
    resolution: Option<vizier_content_magic::ProgramId>,
) -> &[vizier_content_magic::ProgramId] {
    if let Some(program) = resolution
        && let Some(choice) = &ability.mode_choice
        && let Some(mode) = choice.modes.iter().find(|mode| mode.program == program)
    {
        return &mode.continuous_programs;
    }
    &ability.programs.continuous
}
