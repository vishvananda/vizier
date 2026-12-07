//! Energy casting specializes the existing exile/cast owner; counters stay shared.

use super::{EngineFault, MagicEngine, query::RulesQuery};
use crate::state::{CastMethod, GameInt, MagicEventKind, ObjectRole, TargetRef, ZoneKind};
use vizier_core::{ObjectId, PlayerId};

pub(super) const ENERGY_CAST: crate::state::RuleTag = crate::state::RuleTag(70_286);

#[cfg(test)]
#[path = "energy_cast_tests.rs"]
pub(crate) mod tests;

pub(super) fn is_procedure(engine: &MagicEngine, program: vizier_content_magic::ProgramId) -> bool {
    engine
        .pack
        .verified_program(program)
        .is_some_and(|(program, _)| vizier_content_magic::energy_cast::is_procedure(program))
}

pub(super) fn observed_hand_caster(query: RulesQuery<'_>, role: &ObjectRole) -> Option<PlayerId> {
    let ObjectRole::Spell(spell) = role else {
        return None;
    };
    (spell.cast_via != CastMethod::Copy
        && spell.cast_from == query.location(ZoneKind::Hand, Some(spell.controller)))
    .then_some(spell.controller)
}

pub(super) fn affordable(engine: &MagicEngine, player: PlayerId, value: i64) -> bool {
    value >= 0
        && engine.player(player).is_some_and(|state| {
            state
                .counters
                .get(&super::counter_kind::ENERGY_COUNTER)
                .copied()
                .unwrap_or(GameInt::ZERO)
                .get()
                >= value
        })
}

pub(super) fn payment(
    engine: &MagicEngine,
    card: ObjectId,
    player: PlayerId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let face =
        if engine.in_flight.as_ref().is_some_and(|cursor| {
            cursor.subject == super::in_flight::InFlightSubject::CastBack(card)
        }) {
            engine
                .card_definition(card)
                .and_then(|definition| engine.pack.modal_back_face(definition))
        } else if engine.chose_adventure_face(card) {
            engine.card_definition(card).and_then(|definition| {
                super::adventure_layout::spell_face(&engine.pack, definition)
            })
        } else {
            engine.selected_spell_face(card)
        }
        .ok_or(EngineFault::SpellDefinition)?;
    let value = engine
        .pack
        .mana_value(face, &std::collections::BTreeMap::new())
        .ok_or(EngineFault::SpellDefinition)?
        .get();
    if !affordable(engine, player, value) {
        return Err(EngineFault::ProgramEvaluation);
    }
    let mut events = Vec::new();
    super::source_counter::change_target(
        engine,
        &TargetRef::Player(player),
        vizier_content_magic::CounterKind::Energy.runtime_tag(),
        -value,
        &mut events,
    )?;
    Ok(events)
}
