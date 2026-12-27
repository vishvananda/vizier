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

use vizier_content_magic::{FaceDefId, StaticPlayPermission, contributed_play_permissions};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{PlayFrequency, PlayPermissionCards, PlayZone};

use super::Live;
use crate::game::MagicEngine;
use crate::game::graveyard_spell_permission::GrantKey;
use crate::game::query::RulesQuery;
use crate::state::{
    EffectId, MagicEventKind, ObjectReference, ObjectRole, RulesSource, StackChoices,
    ZoneChangeRequest, exile_record,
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
pub(super) fn rows(
    engine: &MagicEngine,
    player: PlayerId,
    card: ObjectId,
    zone: PlayZone,
    applies: impl Fn(&StaticPlayPermission<'_>, PlayPermissionCards) -> bool,
) -> Vec<Live<'_>> {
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
                PlayPermissionCards::ExiledWith(owner) => {
                    zone == PlayZone::Exile
                        && applies(&row, PlayPermissionCards::ExiledWith(owner))
                        && recorded(engine, player, card, source)
                }
                PlayPermissionCards::Marked(mark) => {
                    zone == PlayZone::Exile
                        && applies(&row, PlayPermissionCards::Marked(mark))
                        && super::marked::names_card(query, player, card, &row)
                }
                PlayPermissionCards::OwnCard | PlayPermissionCards::Granted => false,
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
                    .any(|row| matches!(row.permission.cards, PlayPermissionCards::ExiledWith(_)))
            })
            && recorded(engine, player, card, source)
    })
}

/// A rule of a player that waives the mana cost of a cast (rule 118.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::game) enum FreeRule {
    /// The rule has no use limit.
    Lasting,
    /// The cast is the one use of the rule.
    Once(EffectId),
    /// An ability of a permanent states the rule; its use limit is its own.
    Stated(GrantKey),
}

/// The rule of `player` that lets them cast `face` of the exiled `card`
/// without paying its mana cost. A cast that an instruction offers takes the
/// terms of that offer only, so no rule waives its cost.
pub(in crate::game) fn free_rule(
    engine: &MagicEngine,
    player: PlayerId,
    card: ObjectId,
    face: FaceDefId,
) -> Option<FreeRule> {
    if crate::game::resolution_evaluation::draw_cast::instruction(engine).is_some() {
        return None;
    }
    let found = rows(engine, player, card, PlayZone::Exile, |row, cards| {
        row.permission.cards == cards && row.permission.terms.free && row.permission.spells()
    });
    let mut limited = Vec::new();
    for permission in &found {
        if !super::accepts(
            &engine.pack,
            Some((engine.rules_query(), card)),
            face,
            &std::collections::BTreeMap::new(),
            &permission.row,
            &permission.substitutions,
        ) {
            continue;
        }
        match permission.limited {
            Some(effect) => limited.push(effect),
            None => return Some(FreeRule::Lasting),
        }
    }
    if let Some(effect) = used(&limited) {
        return Some(FreeRule::Once(effect));
    }
    super::cast_grants(engine, player, card, face, &StackChoices::default())
        .termed
        .iter()
        .find(|termed| termed.terms.free)
        .map(|termed| FreeRule::Stated(termed.key))
}

/// What a rule that waives the mana cost leaves to the caster of a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::game) enum Waiver {
    /// The rule is the only permission for the cast.
    Only,
    /// Another permission lets the player cast the card and pay for it.
    Choice,
}

/// The place of a waiving rule in the cast of the exiled `card`.
pub(in crate::game) fn waiver(
    engine: &MagicEngine,
    player: PlayerId,
    card: ObjectId,
    back: bool,
) -> Option<Waiver> {
    let query = engine.rules_query();
    let exile = query.location(crate::state::ZoneKind::Exile, None);
    if query.object(card).is_none_or(|row| row.location != exile) {
        return None;
    }
    let face = super::announced_face(engine, card, back)?;
    free_rule(engine, player, card, face)?;
    Some(if pays(engine, player, card, face, back) {
        Waiver::Choice
    } else {
        Waiver::Only
    })
}

/// Whether a permission that keeps the cost lets `player` cast the card: a
/// grant, a permission that is not of an exile record, or a rule of a record.
fn pays(
    engine: &MagicEngine,
    player: PlayerId,
    card: ObjectId,
    face: FaceDefId,
    back: bool,
) -> bool {
    let declined = StackChoices {
        waiver_declined: true,
        ..StackChoices::default()
    };
    let kept = super::cast_grants(engine, player, card, face, &declined);
    crate::game::play_grant::may_cast_for_cost(engine, player, card, back)
        || crate::game::exile_play_permission::allows_without_grant(engine, player, card)
        || kept.unlimited
        || !(kept.once.is_empty() && kept.termed.is_empty() && kept.timed.is_empty())
}

/// Whether a rule waives the mana cost of the cast of `card`, of the face
/// that the player announces.
pub(in crate::game) fn waives(engine: &MagicEngine, player: PlayerId, card: ObjectId) -> bool {
    // Only a permission for an exile record waives a cost here.
    let query = engine.rules_query();
    if query
        .object(card)
        .is_none_or(|row| row.location != query.location(crate::state::ZoneKind::Exile, None))
    {
        return false;
    }
    let back = engine.in_flight.as_ref().is_some_and(|cursor| {
        cursor.subject == crate::game::in_flight::InFlightSubject::CastBack(card)
    });
    super::announced_face(engine, card, back)
        .is_some_and(|face| free_rule(engine, player, card, face).is_some())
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
