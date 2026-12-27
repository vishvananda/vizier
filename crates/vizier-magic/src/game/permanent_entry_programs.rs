//! Evaluate Magic entry replacement programs against the pre-entry view.
use super::evaluator::{ProgramEffect, RuntimeValue, evaluate_verified};
use super::{EngineFault, MagicEngine};
use vizier_content_magic::AbilityDefId;
use vizier_core::PlayerId;

/// The entry abilities of the permanent spell `object` and what their entry
/// programs do.
pub(super) fn of_spell(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
    definition: vizier_content_magic::CardDefId,
    copy: Option<&crate::state::CopyState>,
    controller: PlayerId,
) -> Result<(Vec<AbilityDefId>, Vec<ProgramEffect>), EngineFault> {
    let abilities =
        super::modal_dfc_entry::spell_entry_abilities(engine, object, definition, copy)?;
    let effects = evaluate(engine, &abilities, controller)?;
    Ok((abilities, effects))
}

pub(super) fn evaluate(
    engine: &MagicEngine,
    abilities: &[AbilityDefId],
    controller: PlayerId,
) -> Result<Vec<ProgramEffect>, EngineFault> {
    let mut effects = Vec::new();
    for (program, verification) in engine.pack.entry_event_programs(abilities) {
        effects.extend(
            evaluate_verified(
                &engine.rules_query(),
                engine.pack.ruleset(),
                program,
                verification,
                vec![RuntimeValue::Player(controller)],
            )
            .map_err(|_| EngineFault::ProgramEvaluation)?,
        );
    }
    Ok(effects)
}

pub(super) fn counters(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
    abilities: &[AbilityDefId],
    controller: PlayerId,
    designations: &[crate::state::DesignationState],
    copy: Option<&crate::state::CopyState>,
) -> Result<
    std::collections::BTreeMap<crate::state::CounterKindId, crate::state::GameInt>,
    EngineFault,
> {
    use crate::state::{ObjectReference, ObjectRole, VariableId};
    let definition = engine
        .card_definition(object)
        .ok_or(EngineFault::SpellDefinition)?;
    let chosen_x = engine.state.objects().get(object).and_then(|state| {
        let ObjectRole::Spell(spell) = &state.role else {
            return None;
        };
        spell.cost.chosen_variables.get(&VariableId(0)).copied()
    });
    let source = super::entry_counters::EntryCounterSource {
        object: ObjectReference::Live(object),
        sunburst_counter: super::sunburst::entry_counter(
            engine, object, controller, abilities, copy,
        )?,
    };
    let mut counters = super::entry_counters::with_entry_choices(
        engine.rules_query(),
        object,
        designations,
        |query| {
            query.entry_counters_for_spell(
                abilities,
                chosen_x,
                &source,
                designations,
                controller,
                object,
            )
        },
    )
    .map_err(|_| EngineFault::ProgramEvaluation)?;
    // A spell cast as its back face enters with what that face prints.
    let face = engine
        .state
        .objects()
        .get(object)
        .and_then(|state| state.representation.card_like())
        .map(|card| card.face.face);
    if let Some(loyalty) = super::planeswalker_loyalty::initial_loyalty(
        &engine.pack,
        definition,
        face,
        copy.map(|copy| &copy.copiable),
        chosen_x,
    )?
    .map(|loyalty| super::compleated::loyalty(engine, object, abilities, loyalty))
        && loyalty > crate::state::GameInt::ZERO
    {
        counters.insert(crate::state::LOYALTY_COUNTER, loyalty);
    }
    let defense = super::battle::initial_defense(
        &engine.pack,
        definition,
        face,
        copy.map(|copy| &copy.copiable),
    )?;
    super::battle::add_entry_counters(&mut counters, defense);
    Ok(counters)
}
