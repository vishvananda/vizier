use vizier_content_magic::StaticRestriction;
use vizier_core::{ObjectId, PlayerId};

use super::EngineFault;
use super::query::RulesQuery;
use crate::state::{EndReason, MagicEventKind, ObjectRole, PlayerParticipation, RuleTag, ZoneKind};

pub(super) const DIRECTED_LOSS_RULE: RuleTag = RuleTag(120_004);

pub(super) fn attempt(
    query: RulesQuery<'_>,
    player: PlayerId,
    reason: EndReason,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let Some(player_state) = query.player(player) else {
        return Err(EngineFault::TriggerPlayer);
    };
    if !matches!(player_state.participation, PlayerParticipation::Playing)
        || !allowed(query, player, reason)?
    {
        return Ok(None);
    }
    Ok(Some(MagicEventKind::ParticipationChanged {
        game: query.address().game,
        player,
        before: PlayerParticipation::Playing,
        after: PlayerParticipation::Lost {
            event: query.next_event(),
            reason,
        },
    }))
}

pub(super) fn allowed(
    query: RulesQuery<'_>,
    player: PlayerId,
    reason: EndReason,
) -> Result<bool, EngineFault> {
    if reason != EndReason::LifeTotal {
        return Ok(true);
    }
    Ok(!has_restriction(
        query,
        player,
        &StaticRestriction::CantLoseForLifeTotal,
    )?)
}

pub(super) fn has_restriction(
    query: RulesQuery<'_>,
    player: PlayerId,
    expected: &StaticRestriction,
) -> Result<bool, EngineFault> {
    let battlefield = query.location(ZoneKind::Battlefield, None);
    for source in query.objects_in(battlefield) {
        if source_has_restriction(query, *source, player, expected)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn source_has_restriction(
    query: RulesQuery<'_>,
    source: ObjectId,
    player: PlayerId,
    expected: &StaticRestriction,
) -> Result<bool, EngineFault> {
    let Some(object) = query.object(source) else {
        return Ok(false);
    };
    let ObjectRole::Permanent(permanent) = &object.role else {
        return Ok(false);
    };
    if permanent.phased_out {
        return Ok(false);
    }
    let characteristics = query
        .current_characteristics_shared(source)
        .map_err(|_| EngineFault::Characteristics)?;
    Ok(characteristics.controller == Some(player)
        && characteristics
            .abilities
            .iter()
            .filter_map(|ability| query.pack.catalog().ability(*ability))
            .flat_map(|ability| query.pack.ability_static_restrictions(ability))
            .any(|(_, restriction)| restriction == expected))
}
