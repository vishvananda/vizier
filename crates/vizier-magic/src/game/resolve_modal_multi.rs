//! Evaluate each selected mode against its own target slice before committing effects.
use vizier_content_magic::AbilityDefinition;
use vizier_core::ObjectId;

use crate::state::{ObjectReference, SpellState};

use crate::game::resolution_evaluation::mode_choices;

use super::{
    AbilityTargetQueries, MagicEngine, ProgramEffect, evaluate_verified,
    spell_mode_program_inputs_for_source,
};

pub(super) fn evaluate(
    engine: &MagicEngine,
    object: ObjectId,
    spell: &SpellState,
    ability: &AbilityDefinition,
) -> Option<Vec<ProgramEffect>> {
    let choice = ability.mode_choice.as_ref()?;
    let mut effects = Vec::new();
    let mut target_offset = 0_usize;
    for selected in &spell.choices.modes {
        let mode = choice
            .modes
            .iter()
            .find(|mode| mode.ordinal == selected.0)?;
        let local = mode_choices(&spell.choices, target_offset, mode.targets.len())?;
        target_offset += mode.targets.len();
        let (program, verification) = engine.pack.verified_program(mode.program)?;
        let body = engine
            .pack
            .fused_spell_body(ability, mode.ordinal)
            .unwrap_or(ability);
        let mut local_ability = body.clone();
        local_ability
            .token_definitions
            .clone_from(&mode.token_definitions);
        let parameters = spell_mode_program_inputs_for_source(
            engine.pack.catalog(),
            program,
            ability,
            &local_ability,
            &local,
            spell.controller,
            &ObjectReference::Live(object),
        )?;
        let queries = AbilityTargetQueries {
            observation: crate::game::query::TargetObservation::default(),
            query: engine.rules_query(),
            ability: body.id,
            groups: &mode.targets,
            choices: &local,
            source_controller: spell.controller,
            source: ObjectReference::Live(object),
            variables: Some(&local.variables),
            settled: None,
        };
        effects.extend(
            evaluate_verified(
                &queries,
                engine.pack.ruleset(),
                program,
                verification,
                parameters,
            )
            .ok()?,
        );
    }
    Some(effects)
}
