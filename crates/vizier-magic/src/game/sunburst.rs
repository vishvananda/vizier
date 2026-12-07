//! Inspect the incoming permanent under CR 614.12, before placing its counters.
use super::{EngineFault, MagicEngine, command::InitialMutation};
use crate::state::{
    CauseRef, CopyState, MagicEventKind, ObjectReference, RegionPlacement, RulesSource,
    ZoneChangeRequest, ZoneKind,
};
use vizier_content_magic::{AbilityDefId, CounterKind, StaticOperation};
use vizier_core::{ClientCommandId, ObjectId, PlayerId};

pub(super) fn entry_counter(
    engine: &MagicEngine,
    object: ObjectId,
    controller: PlayerId,
    abilities: &[AbilityDefId],
    copy: Option<&CopyState>,
) -> Result<Option<CounterKind>, EngineFault> {
    let instances = abilities
        .iter()
        .copied()
        .filter(|id| {
            engine.pack.catalog().ability(*id).is_some_and(|ability| {
                ability
                    .programs
                    .replacement
                    .and_then(|id| engine.pack.catalog().program(id))
                    .and_then(|program| vizier_content_magic::decode_static_operation(program).ok())
                    == Some(StaticOperation::Sunburst)
            })
        })
        .collect::<Vec<_>>();
    if instances.is_empty() {
        return Ok(None);
    }
    let mut request = ZoneChangeRequest::move_to(
        object,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Battlefield, None),
        RegionPlacement::Top,
        super::actions::permanent(controller, engine.state.next_timestamp, false),
    );
    if let Some(copy) = copy {
        request = request.with_copy_state(copy.clone());
    }
    // This disposable preview uses the ordinary zone and layer owners. It does
    // not commit a transition, consume payment, run SBAs or publish triggers.
    let (state, events) = engine.preview_initial_mutations(
        &engine.state,
        RulesSource::Object(ObjectReference::Live(object)),
        CauseRef::Command(ClientCommandId(0)),
        vec![InitialMutation::ZoneChanges(vec![request])],
    )?;
    let entrant = events
        .iter()
        .find_map(|event| {
            let MagicEventKind::ZoneChanged(batch) = &event.kind else {
                return None;
            };
            batch
                .transitions
                .iter()
                .find(|transition| transition.old_object == object)
                .and_then(|transition| transition.successors.first())
                .map(|successor| successor.object.id)
        })
        .ok_or(EngineFault::ProgramEvaluation)?;
    let values = crate::state::derive_characteristics(
        &state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        entrant,
    )
    .map_err(|_| EngineFault::Characteristics)?;
    if !instances.iter().any(|id| values.abilities.contains(id)) {
        return Ok(None);
    }
    let copiable = crate::state::derive_copiable_values(
        &state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        entrant,
    )
    .map_err(|_| EngineFault::Characteristics)?;
    let creature = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature");
    Ok(Some(
        if creature.is_some_and(|id| copiable.type_line.card_types.contains(&id)) {
            CounterKind::PlusOnePlusOne
        } else {
            CounterKind::Charge
        },
    ))
}

#[cfg(test)]
#[path = "sunburst_tests.rs"]
pub(crate) mod tests;
