//! "Exile that spell instead of putting it into your graveyard as it
//! resolves" (rules 608.2m and 614.6). A record of the spell names where it
//! goes. An exiled card then becomes plotted or gains suspend, or goes on the
//! record of exiled cards; a record can also send the card to its owner's
//! hand. A spell that
//! is countered or fizzles does not resolve, so no record moves it.
//!
//! Work: one pass over the effects for each resolving spell, and one for each
//! arrival of a marked move.

#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use vizier_core::{CheckedI64, ObjectId};
use vizier_rules::ResolveInstead;

use super::EngineFault;
use super::query::RulesQuery;
use crate::CardPack;
use crate::state::{
    CharacteristicRules, MagicEventKind, MagicState, ObjectReference, ObjectRole, RegionPlacement,
    RuleTag, RulesSource, ZoneChangeBatch, ZoneChangeRequest, ZoneDestination, ZoneKind,
};

const PLOTTED_AS_RESOLVED: RuleTag = RuleTag(608_201);
const SUSPENDED_AS_RESOLVED: RuleTag = RuleTag(608_202);

/// The move of a resolving spell that a record sends to exile. It replaces
/// only a move to the graveyard.
pub(super) fn replacement_move(
    query: RulesQuery<'_>,
    object: ObjectId,
    ordinary: &ZoneChangeRequest,
) -> Result<Option<ZoneChangeRequest>, EngineFault> {
    let ZoneDestination::Move { location, .. } = &ordinary.destination else {
        return Ok(None);
    };
    if *location != query.location(ZoneKind::Graveyard, query.owner(object)) {
        return Ok(None);
    }
    if !query.has_effects() {
        return Ok(None);
    }
    let Some((instead, source)) = super::spell_change::resolves_instead(query, object)? else {
        return Ok(None);
    };
    let exile = |object| {
        ZoneChangeRequest::move_to(
            object,
            query.address().game,
            query.location(ZoneKind::Exile, None),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )
    };
    let (marker, counters) = match instead {
        ResolveInstead::Hand => {
            return Ok(Some(ZoneChangeRequest::move_to(
                object,
                query.address().game,
                query.location(ZoneKind::Hand, query.owner(object)),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )));
        }
        ResolveInstead::Plotted => (PLOTTED_AS_RESOLVED, 0),
        ResolveInstead::Suspended(counters) => (SUSPENDED_AS_RESOLVED, counters),
        ResolveInstead::Exiled => {
            let mut request = exile(object);
            // Rule 607.2a: the card is on the record of the object whose
            // ability exiles it.
            if let RulesSource::Object(ObjectReference::Live(source)) = source {
                request.exiled_with = super::exile_record::reading_card(
                    query.magic_state(),
                    query.pack.catalog(),
                    *source,
                );
            }
            return Ok(Some(request));
        }
    };
    let request = exile(object).with_cast_method(Some(marker));
    Ok(Some(if counters > 0 {
        request.with_counters(BTreeMap::from([(
            super::TIME_COUNTER,
            CheckedI64::new(i64::from(counters)),
        )]))
    } else {
        request
    }))
}

/// Make each card that such a move put into exile plotted or suspended.
pub(super) fn exile_events(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    batch: &ZoneChangeBatch,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let query = RulesQuery::new(state, pack, rules);
    let mut events = Vec::new();
    let exile = query.location(ZoneKind::Exile, None);
    for transition in &batch.transitions {
        let ObjectRole::Spell(spell) = &transition.last_known.object.role else {
            continue;
        };
        for successor in &transition.successors {
            let object = &successor.object;
            let marker = object
                .representation
                .card_like()
                .and_then(|card| card.face.cast_method);
            if object.location != exile
                || marker != Some(PLOTTED_AS_RESOLVED) && marker != Some(SUSPENDED_AS_RESOLVED)
            {
                continue;
            }
            let id = state
                .effects()
                .next_ids(events.len() + 1)
                .map_err(|_| EngineFault::EffectIdentity)?[events.len()];
            events.extend(if marker == Some(PLOTTED_AS_RESOLVED) {
                Some(super::gained_suspend::plotted(
                    query,
                    spell.program,
                    object.id,
                    id,
                ))
            } else {
                super::gained_suspend::suspended(query, spell.program, object.id, id)?
            });
        }
    }
    Ok(events)
}
