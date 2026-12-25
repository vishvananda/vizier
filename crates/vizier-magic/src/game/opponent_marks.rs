//! Two records of what an opponent's spell or ability did to a player this
//! turn: it destroyed a noncreature permanent of theirs (rule 701.8), or it
//! countered a creature spell that they cast (rule 701.6). Each mark adds one
//! to a tally of that player.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::{ObjectId, PlayerId};

use super::EngineFault;
use super::damage_interception_policy::is_creature;
use super::query::RulesQuery;
use crate::state::{CastMethod, MagicEventKind, ObjectRole, PerformedKeywordAction};

/// The marks of the permanents that the resolving spell or ability destroys
/// now. The work is linear in them.
pub(super) fn destroyed(
    query: RulesQuery<'_>,
    objects: &[ObjectId],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut marks = Vec::new();
    // A destruction is planned before the resolution is recorded, and then
    // the spell or ability that resolves is the top of the stack.
    let by = super::counter_actor::resolving_controller(query).or_else(|| {
        let top = query.stack_objects().last()?;
        query.controller(*top)
    });
    let Some(by) = by else {
        return Ok(marks);
    };
    if !query.pack.tracks_player_acts() {
        return Ok(marks);
    }
    for &object in objects {
        let controller = query
            .current_controller(object)
            .map_err(|_| EngineFault::Characteristics)?;
        if let Some(player) = controller
            && query.players_are_opponents(player, by)
            && !is_creature(&query, object)?
        {
            marks.push(mark(
                query,
                player,
                PerformedKeywordAction::LoseNoncreatureToOpponent,
            ));
        }
    }
    Ok(marks)
}

/// The mark of a spell that the spell or ability of `by` counters now. A copy
/// was not cast (rule 707.10).
pub(super) fn countered(
    query: RulesQuery<'_>,
    target: ObjectId,
    by: PlayerId,
) -> Result<Option<MagicEventKind>, EngineFault> {
    if !query.pack.tracks_player_acts() {
        return Ok(None);
    }
    let Some(ObjectRole::Spell(spell)) = query.object(target).map(|object| &object.role) else {
        return Ok(None);
    };
    if spell.cast_via == CastMethod::Copy
        || !query.players_are_opponents(spell.controller, by)
        || !is_creature(&query, target)?
    {
        return Ok(None);
    }
    Ok(Some(mark(
        query,
        spell.controller,
        PerformedKeywordAction::LoseCreatureSpellToOpponent,
    )))
}

fn mark(query: RulesQuery<'_>, player: PlayerId, action: PerformedKeywordAction) -> MagicEventKind {
    MagicEventKind::KeywordActionPerformed {
        game: query.address().game,
        player,
        action,
        object: None,
        other: None,
        amount: 0,
    }
}
