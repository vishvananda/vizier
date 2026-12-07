//! Sample a checked fixed batch and invoke its linked count consumer once.

use crate::game::evaluator::{ProgramEffect, RuntimeValue};
use crate::game::{EngineFault, MagicEngine, random_outcome, text_words};
use crate::state::{MagicEventKind, StackAbilityKind, StackAbilityState};
use vizier_content_magic::AbilityDefId;
use vizier_core::RngSnapshot;
use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, ValueType};

pub(super) struct BatchResolution {
    pub(super) rng: RngSnapshot,
    pub(super) events: Vec<MagicEventKind>,
    pub(super) effects: Vec<ProgramEffect>,
}

pub(super) fn resolve(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    primary: AbilityDefId,
    count: u16,
    mut rng: RngSnapshot,
) -> Result<BatchResolution, EngineFault> {
    if primary != ability.definition
        || !matches!(ability.kind, StackAbilityKind::Triggered { .. })
        || !(1..=MAXIMUM_BOUNDED_ITEMS).contains(&count)
    {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let catalog = engine.pack.catalog();
    let linked = catalog
        .linked_ability_pair(primary)
        .and_then(|id| catalog.ability(id))
        .ok_or(EngineFault::AbilityDefinition)?;
    let program_id = linked
        .programs
        .resolution
        .ok_or(EngineFault::AbilityProgram)?;
    let (program, verification) = engine
        .pack
        .verified_program(program_id)
        .ok_or(EngineFault::AbilityProgram)?;
    if program
        .parameters
        .iter()
        .map(|parameter| parameter.value_type)
        .ne([ValueType::Int, ValueType::Object, ValueType::Ability])
    {
        return Err(EngineFault::AbilityProgram);
    }
    let mut events = Vec::with_capacity(usize::from(count));
    let mut outcomes = 0;
    for _ in 0..count {
        let (heads, after, event) = random_outcome::binary(engine, rng)?;
        outcomes += i64::from(heads);
        rng = after;
        events.push(event);
    }
    let mut linked_state = ability.clone();
    linked_state.definition = linked.id;
    linked_state.program = program_id;
    let mut effects = super::evaluate_stack_program(
        engine.rules_query(),
        &linked_state,
        linked,
        program,
        verification,
        vec![
            RuntimeValue::Int(outcomes),
            RuntimeValue::Object(ability.source.clone()),
            RuntimeValue::Ability(primary),
        ],
    )
    .map_err(|_| EngineFault::ProgramEvaluation)?;
    text_words::program_effects(engine, &ability.source, &mut effects);
    if effects.iter().any(|effect| {
        matches!(
            effect,
            ProgramEffect::ResolveRandomBinaryOutcome { .. }
                | ProgramEffect::SampleFixedCoinBatch { .. }
                | ProgramEffect::SampleUncalledCoinsPerObject { .. }
                | ProgramEffect::StartCalledCoinSeries { .. }
                | ProgramEffect::PlaceRandomMissingCounter { .. }
        )
    }) {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    Ok(BatchResolution {
        rng,
        events,
        effects,
    })
}
