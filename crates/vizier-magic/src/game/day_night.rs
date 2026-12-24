//! CR 702.145 and 730: game designation and immediate bound-face alignment.
use super::{EngineFault, query::RulesQuery};
use crate::CardPack;
use crate::state::{
    CharacteristicRules, DayNight, FaceOrientation, MagicEventKind, MagicState, ObjectRole,
    ZoneKind,
};
use vizier_content_magic::Layout;

pub(super) fn synchronize(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let query = RulesQuery::for_flow(state, state.active_flow_address(), pack, rules)
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    if super::turn::in_opening_setup(state) {
        return Ok(Vec::new());
    }
    let [daybound, nightbound] = pack.bound_keywords;
    if daybound.is_none() && nightbound.is_none() {
        return Ok(Vec::new());
    }
    let mut bound = Vec::new();
    let mut saw_day = false;
    let mut saw_night = false;
    for object in query.objects_in(query.location(ZoneKind::Battlefield, None)) {
        let Some(object_state) = query.object(*object) else {
            continue;
        };
        if !matches!(&object_state.role, ObjectRole::Permanent(p) if !p.phased_out) {
            continue;
        }
        let characteristics = query
            .current_characteristics_shared(*object)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        let day = daybound.is_some_and(|id| characteristics.keywords.contains(&id));
        let night = nightbound.is_some_and(|id| characteristics.keywords.contains(&id));
        saw_day |= day;
        saw_night |= night;
        if day || night {
            bound.push((*object, day, night));
        }
    }
    let designation = query.active_game().day_night;
    if designation == DayNight::Neither {
        let after = if saw_day {
            DayNight::Day
        } else if saw_night {
            DayNight::Night
        } else {
            return Ok(Vec::new());
        };
        return Ok(vec![MagicEventKind::DayNightChanged {
            game: query.address().game,
            before: designation,
            after,
        }]);
    }
    let mut mutations = Vec::new();
    for (object, day, night) in bound {
        let Some(card) = query
            .object(object)
            .and_then(|s| s.representation.card_like())
        else {
            continue;
        };
        if card.face.face_down.is_some() {
            continue;
        }
        let Some(definition) = card
            .card_definition()
            .and_then(|id| pack.catalog().card(id))
        else {
            continue;
        };
        if definition.layout != Layout::Transform {
            continue;
        }
        let [front, back] = definition.faces.as_slice() else {
            continue;
        };
        let next = match designation {
            DayNight::Night if day && card.face.face == *front => {
                Some((*back, FaceOrientation::Transformed))
            }
            DayNight::Day if night && card.face.face == *back => {
                Some((*front, FaceOrientation::Normal))
            }
            _ => None,
        };
        if let Some((face, orientation)) = next {
            let before = card.face.clone();
            let mut after = before.clone();
            after.face = face;
            after.orientation = orientation;
            mutations.push(MagicEventKind::FaceStateChanged {
                object,
                before,
                after,
            });
        }
    }
    Ok(mutations)
}

/// Rule 731.1: an instruction that it becomes day or night. Nothing changes
/// when the game already has that designation.
pub(super) fn designate(
    game: &crate::state::GameInstanceState,
    night: bool,
) -> Option<MagicEventKind> {
    let after = if night {
        DayNight::Night
    } else {
        DayNight::Day
    };
    (game.day_night != after).then(|| MagicEventKind::DayNightChanged {
        game: game.id,
        before: game.day_night,
        after,
    })
}

/// Called before the untap queries, and before turn-usage counters reset.
pub(super) fn turn_start(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let query = RulesQuery::for_flow(state, state.active_flow_address(), pack, rules)
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    let restrictions = query.live_static_restrictions()?;
    if restrictions
        .iter()
        .any(|r| r.restriction == vizier_content_magic::StaticRestriction::PlayersSkipUntapSteps)
    {
        return Ok(Vec::new());
    }
    let before = query.active_game().day_night;
    let turn = &query.active_flow().turn;
    let spells = query
        .player(turn.player.id())
        .filter(|player| player.turn_usage.turn == turn.turn)
        .map_or(0, |player| player.turn_usage.spells_cast.get());
    let after = before.next_untap(spells);
    Ok(if after == before {
        Vec::new()
    } else {
        vec![MagicEventKind::DayNightChanged {
            game: query.address().game,
            before,
            after,
        }]
    })
}
