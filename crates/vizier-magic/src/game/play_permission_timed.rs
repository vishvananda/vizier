//! The permissions that a resolution gave a player for a time (rule 611.2a):
//! for a zone of theirs, or for the cards of the exile record of its source,
//! also a card that is exiled later (rule 611.2c).
//!
//! A permission with a use limit ends with the turn (the compiler refuses
//! another), and its one use ends its effect.
//!
//! Work for one card: one pass over the active effects, then one predicate
//! per permission found.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{StaticPlayPermission, contributed_play_permissions};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{PlayFrequency, PlayPermissionCards, PlayZone};

use super::Live;
use crate::game::MagicEngine;
use crate::game::query::RulesQuery;
use crate::state::{
    EffectId, MagicEventKind, ObjectReference, ObjectRole, RulesSource, ZoneChangeRequest,
    exile_record,
};

/// Whether the record of `source` holds `card`, and `player` may look at it
/// (rule 406.3b).
fn recorded(engine: &MagicEngine, player: PlayerId, card: ObjectId, source: &RulesSource) -> bool {
    let RulesSource::Object(source) = source else {
        return false;
    };
    let query = engine.rules_query();
    // The effect of an activated or triggered ability names the ability. The
    // record is on the source of that ability: the object that still is
    // there, or what was last known of it (rule 608.2h).
    let Some(named) = query.reference_object(source) else {
        return false;
    };
    let mut source = match &named.role {
        ObjectRole::StackAbility(ability) => ability.source.clone(),
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::Spell(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => source.clone(),
    };
    if let ObjectReference::LastKnown(known) = source
        && let Some(snapshot) = query.last_known(known)
    {
        source = ObjectReference::Live(snapshot.object.id);
    }
    if query.resume_information_reference(&mut source).is_none()
        || !exile_record::cards(&engine.state, &source).contains(&card)
    {
        return false;
    }
    let hidden = query
        .object(card)
        .and_then(|row| row.representation.card_like())
        .is_none_or(|card| card.face.face_down.is_some());
    !hidden || query.object_knowledge(player, card).0 != 0
}

/// The rows of the rules of `player` that name the zone of `card`.
pub(super) fn rows<'a>(
    engine: &'a MagicEngine,
    player: PlayerId,
    card: ObjectId,
    zone: PlayZone,
    applies: impl Fn(&StaticPlayPermission<'_>, PlayPermissionCards) -> bool,
) -> Vec<Live<'a>> {
    let query = engine.rules_query();
    let pack = &engine.pack;
    let catalog = pack.catalog();
    let mut found = Vec::new();
    for (effect, source, program) in
        crate::game::player_rule_effect::play_permissions(query, player)
    {
        let rows = catalog
            .program(program)
            .and_then(contributed_play_permissions)
            .unwrap_or_default();
        for row in rows {
            let named = match row.permission.cards {
                PlayPermissionCards::ZoneCards => applies(&row, PlayPermissionCards::ZoneCards),
                PlayPermissionCards::ExiledWith => {
                    zone == PlayZone::Exile
                        && applies(&row, PlayPermissionCards::ExiledWith)
                        && recorded(engine, player, card, source)
                }
                PlayPermissionCards::OwnCard
                | PlayPermissionCards::Granted
                | PlayPermissionCards::Marked(_) => false,
            };
            // A zone permission of a player is for their own zone.
            let own = row.permission.cards != PlayPermissionCards::ZoneCards
                || query.owner(card) == Some(player);
            if named && own {
                found.push(Live {
                    source: card,
                    ability: None,
                    limited: (row.permission.frequency != PlayFrequency::Unlimited)
                        .then_some(effect),
                    row,
                    substitutions: Vec::new(),
                });
            }
        }
    }
    found
}

/// Whether a rule of `player` names the exiled `card` through a record.
pub(super) fn records(engine: &MagicEngine, player: PlayerId, card: ObjectId) -> bool {
    let query = engine.rules_query();
    let catalog = engine.pack.catalog();
    crate::game::player_rule_effect::play_permissions(query, player).any(|(_, source, program)| {
        catalog
            .program(program)
            .and_then(contributed_play_permissions)
            .is_some_and(|rows| {
                rows.iter()
                    .any(|row| row.permission.cards == PlayPermissionCards::ExiledWith)
            })
            && recorded(engine, player, card, source)
    })
}

/// The limited rule that the play of `card` uses: the oldest, where no
/// permission without a limit allows the play.
pub(in crate::game) fn used(limited: &[EffectId]) -> Option<EffectId> {
    limited.iter().copied().min()
}

/// The ends of the limited rules that the casts of `requests` use.
pub(in crate::game) fn spent(
    query: RulesQuery<'_>,
    requests: &[ZoneChangeRequest],
) -> impl Iterator<Item = MagicEventKind> {
    requests
        .iter()
        .filter_map(move |request| ended(query, request.used_rule?))
}

/// The end of the effect of a limited rule.
pub(in crate::game) fn ended(query: RulesQuery<'_>, effect: EffectId) -> Option<MagicEventKind> {
    let before = query.magic_state().effects().get(effect)?.clone();
    Some(MagicEventKind::EffectRemoved {
        effect,
        before: Box::new(before),
    })
}
