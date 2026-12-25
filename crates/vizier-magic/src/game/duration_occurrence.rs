//! Ends the effects that last until a player does something (rule 611.2a).

use vizier_rules::DurationEvent;

use crate::state::{Duration, MagicEventKind, MagicState, ObjectRole, ZoneTransition};

use super::EngineFault;
use super::query_environment::RulesEnvironment;

/// The removals that one zone change causes. Only a change in which a creature
/// spell is cast or a player planeswalks reads the effects, once for each.
pub(super) fn after_event(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    event: &MagicEventKind,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let MagicEventKind::ZoneChanged(batch) = event else {
        return Ok(Vec::new());
    };
    let mut happened = Vec::new();
    for transition in &batch.transitions {
        let Some(game) = transition.successors.first().map(|row| row.object.game) else {
            continue;
        };
        if super::player_action_triggers::is_planeswalk(state, queries.pack, transition) {
            happened.push((game, DurationEvent::Planeswalk));
        }
        if casts_creature_spell(state, queries, transition)? {
            happened.push((game, DurationEvent::CreatureSpellCast));
        }
    }
    if happened.is_empty() {
        return Ok(Vec::new());
    }
    Ok(state
        .active_effects()
        .filter(|(_, value)| {
            matches!(value.duration, Duration::UntilOccurrence { scope, event }
                if happened.contains(&(scope.game, event)))
        })
        .map(|(effect, value)| MagicEventKind::EffectRemoved {
            effect,
            before: Box::new(value.clone()),
        })
        .collect())
}

/// Rule 601.2a: a spell that was already a spell is not cast again.
fn casts_creature_spell(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    transition: &ZoneTransition,
) -> Result<bool, EngineFault> {
    if matches!(transition.last_known.object.role, ObjectRole::Spell(_)) {
        return Ok(false);
    }
    let Some(spell) = transition
        .successors
        .iter()
        .find(|row| matches!(row.object.role, ObjectRole::Spell(_)))
    else {
        return Ok(false);
    };
    let characteristics = queries
        .query(state)
        .current_characteristics_shared(spell.object.id)
        .map_err(|_| EngineFault::Characteristics)?;
    Ok(characteristics
        .type_line
        .card_types
        .iter()
        .any(|card_type| queries.pack.creature_type() == Some(*card_type)))
}

#[cfg(test)]
#[path = "duration_occurrence_tests.rs"]
mod tests;
