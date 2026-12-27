//! The gift of a play permission: the ability or keyword that the spell or
//! land gets which the permission allowed (rules 400.7a, 601.3 and 611.2).
//!
//! A permission with a gift states more than a plain one, so the player who
//! also has a plain way to make the same play chooses between them as they
//! announce it. The choice is kept where an offered cost is kept. A land play
//! takes the plain way.
//!
//! The gift is a continuous effect on the spell, which follows the spell to
//! its permanent. It does not depend on the permission's source.
//!
//! Work: one pass over the programs of each permission that the play can use.

#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_content_magic::{
    AbilityDefId, PLAY_RIDER_LINK_ROLE, PlayGift, ProgramId, decode_play_rider,
};
use vizier_core::{ObjectId, PlayerId};

use super::EngineFault;
use super::effect_creation::locked_affected_set;
use super::play_permission::Grants;
use super::query::RulesQuery;
use crate::CardPack;
use crate::state::{
    ContinuousEffect, ContinuousLayer, Duration, EffectId, EffectKind, EffectState, LayerPart,
    MagicEventKind, ObjectReference, RulesSource, TurnIdRef, TypedValue,
};

/// The gift that the permission of `ability` states, with its program.
pub(super) fn of(pack: &CardPack, ability: AbilityDefId) -> Option<(ProgramId, PlayGift)> {
    pack.catalog()
        .ability(ability)?
        .programs
        .continuous
        .iter()
        .find_map(|id| Some((*id, decode_play_rider(pack.catalog().program(*id)?)?)))
}

/// Whether `ability` is a permission with a gift. A chosen one stands in the
/// place of an offered cost, and is none.
pub(super) fn has(pack: &CardPack, ability: AbilityDefId) -> bool {
    of(pack, ability).is_some()
}

/// Whether `ability` is a play permission that a player can name as the one
/// that they use (rule 601.2b).
pub(super) fn is_permission(pack: &CardPack, ability: AbilityDefId) -> bool {
    has(pack, ability)
        || super::graveyard_spell_permission::decode_grant(pack, ability).is_some()
        || pack.catalog().ability(ability).is_some_and(|ability| {
            ability
                .programs
                .continuous
                .iter()
                .filter_map(|id| pack.catalog().program(*id))
                .any(vizier_content_magic::has_static_play_permission)
        })
}

/// Leave the permissions that this cast can use. `elected` is the permission
/// with a gift that the player chose, and `plain` says whether something else
/// than the listed permissions allows the cast.
pub(super) fn settle(
    grants: &mut Grants,
    elected: Option<AbilityDefId>,
    gives: impl Fn(AbilityDefId) -> bool,
    plain: bool,
) {
    // An ability can offer a cost beside a permission without a limit. Its
    // choice is then that of the cost, and the permissions stay.
    if let Some(elected) = elected
        && (gives(elected)
            || grants.once.iter().any(|key| key.ability == elected)
            || grants
                .termed
                .iter()
                .any(|termed| termed.key.ability == elected))
    {
        grants.unlimited = false;
        grants.once.retain(|key| key.ability == elected);
        grants.once.truncate(1);
        grants.timed.clear();
        grants.termed.retain(|termed| termed.key.ability == elected);
        grants.termed.truncate(1);
        return;
    }
    let plain = plain
        || grants.unlimited
        || !grants.once.is_empty()
        || !grants.timed.is_empty()
        || grants
            .termed
            .iter()
            .any(|termed| !gives(termed.key.ability));
    if plain {
        grants.termed.retain(|termed| !gives(termed.key.ability));
    } else {
        // Two permissions of one ability give the same: either one serves.
        let mut seen = BTreeSet::new();
        grants
            .termed
            .retain(|termed| seen.insert(termed.key.ability));
    }
}

/// The permissions that the player can choose between, one for each ability:
/// a gift beside a plain permission, two gifts that differ, or two limited
/// permissions that differ.
pub(super) fn choosable(
    grants: &Grants,
    gives: impl Fn(AbilityDefId) -> bool,
    plain: bool,
) -> Vec<AbilityDefId> {
    // Without a gift, the player chooses between limited permissions of
    // different abilities, and an unlimited one asks nothing.
    if !grants.termed.iter().any(|termed| gives(termed.key.ability)) {
        let mut found = grants
            .once
            .iter()
            .map(|key| key.ability)
            .chain(grants.termed.iter().map(|termed| termed.key.ability))
            .collect::<Vec<_>>();
        found.sort_unstable();
        found.dedup();
        if plain || grants.unlimited || !grants.timed.is_empty() || found.len() < 2 {
            found.clear();
        }
        return found;
    }
    let plain = plain
        || grants.unlimited
        || !grants.once.is_empty()
        || !grants.timed.is_empty()
        || grants
            .termed
            .iter()
            .any(|termed| !gives(termed.key.ability));
    let mut found = grants
        .termed
        .iter()
        .map(|termed| termed.key.ability)
        .filter(|ability| gives(*ability))
        .collect::<Vec<_>>();
    found.sort_unstable();
    found.dedup();
    // One gift and nothing else leaves no choice.
    if !plain && found.len() < 2 {
        found.clear();
    }
    found
}

/// The effect that gives `object`, a spell or the permanent of a played
/// land, the gift of the permission of `ability`.
pub(super) fn effect(
    query: RulesQuery<'_>,
    id: EffectId,
    player: PlayerId,
    source: ObjectReference,
    ability: AbilityDefId,
    (program, gift): (ProgramId, PlayGift),
    object: ObjectId,
) -> Result<MagicEventKind, EngineFault> {
    let turn = || TurnIdRef {
        game: query.address().game,
        flow: query.active_flow_id(),
        turn: query.active_flow().turn.turn,
    };
    let (operation, value, duration) = match gift {
        PlayGift::Ability => {
            let granted = query
                .pack
                .catalog()
                .linked_ability_with_role(ability, PLAY_RIDER_LINK_ROLE)
                .ok_or(EngineFault::AbilityDefinition)?;
            (
                super::command::GRANTED_ABILITY_INSTANCE_EFFECT,
                TypedValue::AbilityDefinition(granted),
                Duration::Permanent,
            )
        }
        PlayGift::KeywordThisTurn(keyword) => {
            let keyword = query
                .pack
                .catalog()
                .registries
                .keywords
                .id_for(keyword.oracle_name())
                .ok_or(EngineFault::Characteristics)?;
            (
                super::command::GRANT_KEYWORD_EFFECT,
                TypedValue::KeywordAbility(keyword),
                Duration::UntilEndOfTurn(turn()),
            )
        }
    };
    Ok(MagicEventKind::EffectCreated(Box::new(EffectState {
        id,
        game: query.address().game,
        flow: Some(query.active_flow_id()),
        source: RulesSource::Object(source),
        controller: Some(player),
        created_at: query.next_timestamp(),
        duration,
        program,
        kind: EffectKind::Continuous(ContinuousEffect {
            affected: locked_affected_set(query, object),
            duration_conditions: Vec::new(),
            parts: vec![LayerPart {
                layer: ContinuousLayer::Ability,
                operation,
                capture_range: 0..2,
                timestamp: query.next_timestamp(),
                depends_on: Vec::new(),
                reads: Vec::new(),
                writes: Vec::new(),
            }],
        }),
        captured: vec![TypedValue::Object(ObjectReference::Live(object)), value],
    })))
}

/// The gift of the permission that the paid cast used, made as the spell is
/// on the stack.
pub(super) fn for_staged_cast(
    query: RulesQuery<'_>,
    request: &crate::state::ZoneChangeRequest,
    batch: &crate::state::ZoneChangeBatch,
) -> Result<Option<MagicEventKind>, EngineFault> {
    use crate::state::{ObjectRole, ZoneDestination};
    let Some(grant) = request.graveyard_cast_grant else {
        return Ok(None);
    };
    let invalid = EngineFault::InvalidResolutionEffect;
    let ZoneDestination::Move { role, .. } = &request.destination else {
        return Err(invalid);
    };
    let ObjectRole::Spell(spell) = role.as_ref() else {
        return Err(invalid);
    };
    let arrived = batch
        .transitions
        .iter()
        .find(|transition| transition.old_object == request.object)
        .and_then(|transition| transition.successors.first())
        .ok_or(invalid)?
        .object
        .id;
    let Some(gift) = of(query.pack, grant.ability) else {
        return Ok(None);
    };
    // A cost of the cast can take the source away. The gift stays.
    let mut source = ObjectReference::Live(grant.source);
    query
        .resume_information_reference(&mut source)
        .ok_or(invalid)?;
    let id = query
        .next_effect_ids(1)?
        .pop()
        .ok_or(EngineFault::EffectIdentity)?;
    effect(
        query,
        id,
        spell.controller,
        source,
        grant.ability,
        gift,
        arrived,
    )
    .map(Some)
}

/// The gift and the use record of the permission of `key` for a land that was
/// played by it, which is the permanent `arrived`.
pub(super) fn land_events(
    engine: &super::MagicEngine,
    key: super::graveyard_spell_permission::GrantKey,
    arrived: ObjectId,
    events: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    // Earlier events of this play can create effects too.
    let used = events
        .iter()
        .filter(|event| matches!(event, MagicEventKind::EffectCreated(_)))
        .count();
    let mut ids = query
        .next_effect_ids(used + 2)?
        .into_iter()
        .skip(used)
        .peekable();
    let first = *ids.peek().ok_or(EngineFault::EffectIdentity)?;
    if let Some(record) = super::graveyard_spell_permission::land_usage_event(query, first, key)? {
        events.push(record);
        ids.next();
    }
    if let Some(gift) = of(query.pack, key.ability) {
        // The permanent does not exist yet, so its set is a locked one.
        events.push(effect(
            query,
            ids.next().ok_or(EngineFault::EffectIdentity)?,
            key.player,
            ObjectReference::Live(key.source),
            key.ability,
            gift,
            arrived,
        )?);
    }
    Ok(())
}
