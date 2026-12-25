//! Bottom the uncast exile set with a deterministic, recorded random order.
use super::super::command::{InitialMutation, InitialPlan};
use super::super::{EngineFault, MagicEngine};
use crate::state::{ObjectReference, RegionPlacement, ZoneChangeRequest, ZoneKind};
use vizier_core::ObjectId;

pub(super) fn cleanup(
    engine: &MagicEngine,
    object: ObjectId,
    cast: Option<ObjectId>,
) -> Result<InitialPlan, EngineFault> {
    let ability = super::ability(engine, object).ok_or(EngineFault::StackObject)?;
    if super::super::energy_cast::is_procedure(engine, ability.program) {
        return super::context::finish(engine, object);
    }
    let hand_hit = super::discover::hand_hit(engine, &ability).filter(|card| Some(*card) != cast);
    let exile = engine.location(ZoneKind::Exile, None);
    let mut cards = ability
        .choices
        .ordered_objects
        .iter()
        .filter_map(|reference| match reference {
            ObjectReference::Live(card)
                if Some(*card) != cast
                    && Some(*card) != hand_hit
                    && engine
                        .state
                        .active_object(*card)
                        .is_some_and(|state| state.location == exile) =>
            {
                Some(*card)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    let mut events = Vec::new();
    // Every path of a discover ends here, so this records the act one time
    // (rule 701.57b).
    if let Some(limit) = super::discover::limit(engine, &ability) {
        events.push(crate::state::MagicEventKind::KeywordActionPerformed {
            game: engine.state.active_game_id(),
            player: ability.controller,
            action: crate::state::PerformedKeywordAction::Discover,
            amount: u64::try_from(limit).map_err(|_| EngineFault::ProgramEvaluation)?,
            object: None,
            other: None,
        });
    }
    let mut rng = engine.state.rng;
    for upper in (2..=cards.len()).rev() {
        let domain = u64::try_from(upper).map_err(|_| EngineFault::ProgramEvaluation)?;
        let (index, after, event) =
            super::super::random_outcome::index(engine.state.active_game_id(), rng, domain)?;
        cards.swap(
            upper - 1,
            usize::try_from(index).map_err(|_| EngineFault::ProgramEvaluation)?,
        );
        rng = after;
        events.push(event);
    }
    let library = engine.location(ZoneKind::Library, Some(ability.controller));
    let mut requests = cards
        .into_iter()
        .map(|card| {
            ZoneChangeRequest::move_to(
                card,
                engine.state.active_game_id(),
                library,
                RegionPlacement::Bottom,
                crate::state::ObjectRole::ZoneCard,
            )
        })
        .collect::<Vec<_>>();
    if let Some(card) = hand_hit {
        requests.push(ZoneChangeRequest::move_to(
            card,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Hand, Some(ability.controller)),
            RegionPlacement::Top,
            crate::state::ObjectRole::ZoneCard,
        ));
    }
    let mut mutations = Vec::new();
    if !requests.is_empty() {
        mutations.push(InitialMutation::ZoneChanges(requests));
    }
    let mut finish = super::context::finish(engine, object)?;
    if let Some(InitialMutation::Events(after)) = finish.mutations.last_mut() {
        events.append(after);
        *after = events;
    } else if !events.is_empty() {
        mutations.push(InitialMutation::Events(events));
    }
    if super::super::resolution_evaluation::discover_evaluation(engine).is_some() {
        // Clear the consumed exile references before the cleanup moves rebind
        // them to last-known incarnations in the canonical stack choices.
        finish.mutations.extend(mutations);
        mutations = finish.mutations;
    } else {
        mutations.extend(finish.mutations);
    }
    Ok(InitialPlan {
        lifelink: Vec::new(),
        mutations,
        mana_activations: Vec::new(),
    })
}
