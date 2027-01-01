//! Replacements of a move to a graveyard read one pre-transition snapshot:
//! an exile, or an object's own move to its owner's library when it would die.
use super::RegionPlacement;
use super::{ZoneChangeContext, ZoneChangeError, ZoneChangeRequest, ZoneDestination};
use crate::exile_record::reading_card;
use crate::graveyard_exile_rule::{
    GraveyardExileRule, Moving, dying_to_library, rules_of, source_leaves_battlefield_exile,
    source_to_library_shuffled,
};
use crate::state::{
    CardSubstrate, EXILE_OWNED_CARDS_INSTEAD_OF_GRAVEYARD, EffectKind, GameInstanceState,
    MagicState, ObjectLocation, ObjectRole, RegionScope, TypedValue, VirtualObjectKind, ZoneKind,
    derive_characteristics_shared,
};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet, btree_map::Entry},
};
use vizier_content_magic::AbilityDefId;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn replace_requests<'a>(
    state: &MagicState,
    context: &ZoneChangeContext<'_>,
    requests: &'a [ZoneChangeRequest],
) -> Result<Cow<'a, [ZoneChangeRequest]>, ZoneChangeError> {
    let mut replaced = Cow::Borrowed(requests);
    if !context.catalog.programs.replaces_graveyard_moves() {
        return Ok(replaced);
    }
    let mut battlefield = BTreeMap::new();
    // The players whose cards a resolved effect exiles, read once a batch.
    let mut owners = None;
    for (index, request) in requests.iter().enumerate() {
        let ZoneDestination::Move { game, location, .. } = &request.destination else {
            continue;
        };
        if request.restoration {
            continue;
        }
        let instance = state
            .instances
            .get(*game)
            .ok_or(ZoneChangeError::UnknownRegion)?;
        if instance
            .regions
            .get(location.region)
            .is_none_or(|region| region.kind != ZoneKind::Graveyard)
        {
            continue;
        }
        let current = derive(state, context, request.object)?;
        let object = state
            .objects()
            .get(request.object)
            .ok_or(ZoneChangeError::UnknownObject)?;
        let on_battlefield = instance
            .regions
            .get(object.location.region)
            .is_some_and(|region| region.kind == ZoneKind::Battlefield);
        // An object's own rule of every zone is true of the object itself.
        let mut exiled = rules_of(context.catalog, request.object, &current)
            .any(|rule| rule.of_source_anywhere());
        if !exiled && is_card(object) {
            let owners = owners.get_or_insert_with(|| exiled_owners(state));
            exiled = !owners.is_empty() && owners.contains(&super::effective_owner(state, object)?);
        }
        let mut by = None;
        let mut body = None;
        let mut arrival = None;
        if !exiled {
            let rules = match battlefield.entry(*game) {
                Entry::Occupied(found) => found.into_mut(),
                Entry::Vacant(entry) => entry.insert(battlefield_rules(state, context, instance)?),
            };
            let moving = Moving {
                state,
                catalog: context.catalog,
                rules: context.characteristic_rules,
                game: instance,
                object: request.object,
                current: &current,
                on_battlefield,
                is_card: is_card(object),
            };
            if let Some(rule) = exiling_rule(&moving, rules)? {
                by = Some(rule.source());
                arrival = rule.counters();
                body = rule
                    .body()
                    .map(|ability| super::ExileBody::Static(rule.source(), ability));
                exiled = true;
            }
        }
        // Where an exile and the object's own rule both apply, the exile is
        // taken: a transition offers no choice of order. A caller that can
        // ask offers both before it proposes the move (rule 616.1).
        let (kind, scope, bottom) = if exiled {
            (ZoneKind::Exile, RegionScope::Shared, None)
        } else if let Some(bottom) =
            dying_to_library(context.catalog, &current).filter(|_| on_battlefield)
        {
            let owner = super::effective_owner(state, object)?;
            (ZoneKind::Library, RegionScope::Player(owner), Some(bottom))
        } else if source_to_library_shuffled(context.catalog, &current) {
            let owner = super::effective_owner(state, object)?;
            (ZoneKind::Library, RegionScope::Player(owner), Some(true))
        } else {
            continue;
        };
        let region = instance
            .regions
            .iter()
            .find_map(|(id, region)| (region.kind == kind && region.scope == scope).then_some(id))
            .ok_or(ZoneChangeError::UnknownRegion)?;
        let request = &mut replaced.to_mut()[index];
        request.exiled_with = by.and_then(|source| reading_card(state, context.catalog, source));
        request.exile_body = body;
        let ZoneDestination::Move {
            location,
            placement,
            counters,
            ..
        } = &mut request.destination
        else {
            unreachable!("checked move")
        };
        // The replaced move states the counters of the arrival (rule 122.6).
        if let Some(arrival) = arrival {
            *counters = arrival;
        }
        *location = ObjectLocation {
            region,
            container: None,
        };
        if let Some(bottom) = bottom {
            *placement = if bottom {
                RegionPlacement::Bottom
            } else {
                RegionPlacement::Top
            };
        }
    }
    Ok(replaced)
}

/// Whether a card, and not a token or a copy of a spell, is moving.
pub fn is_card_object(object: &crate::state::ObjectState) -> bool {
    is_card(object)
}

/// The players whose cards are exiled instead of reaching their graveyard
/// for the rest of the turn. The effect is removed as the turn ends.
fn exiled_owners(state: &MagicState) -> BTreeSet<PlayerId> {
    state
        .effects()
        .iter()
        .filter_map(|(_, effect)| {
            if let EffectKind::Query(rule) = &effect.kind
                && rule.query == EXILE_OWNED_CARDS_INSTEAD_OF_GRAVEYARD
                && let [TypedValue::Player(player)] = effect.captured.as_slice()
            {
                Some(*player)
            } else {
                None
            }
        })
        .collect()
}

/// Not a token and not a copy of a spell.
fn is_card(object: &crate::state::ObjectState) -> bool {
    object
        .representation
        .card_like()
        .is_some_and(|card| match &card.top_component().substrate {
            CardSubstrate::Components { .. }
            | CardSubstrate::Opaque { .. }
            | CardSubstrate::Virtual {
                kind: VirtualObjectKind::Conjured | VirtualObjectKind::RulesCreated,
                ..
            } => true,
            CardSubstrate::Token { .. }
            | CardSubstrate::Virtual {
                kind: VirtualObjectKind::SpellCopy,
                ..
            } => false,
        })
}

/// The first of `rules` that exiles the moving object.
fn exiling_rule<'a>(
    moving: &Moving<'_>,
    rules: &'a [GraveyardExileRule],
) -> Result<Option<&'a GraveyardExileRule>, ZoneChangeError> {
    for rule in rules {
        if moving
            .exiled_by(rule)
            .ok_or(ZoneChangeError::TransitionMismatch)?
        {
            return Ok(Some(rule));
        }
    }
    Ok(None)
}

/// The static exiles of a move to a graveyard, for a caller that offers them
/// beside other replacements of the same death (rule 616.1). The rules of the
/// battlefield are derived once for every permanent that the caller asks
/// about.
#[derive(Default)]
pub struct DyingExiles {
    battlefield: Option<Vec<GraveyardExileRule>>,
}

/// One static rule that would exile a permanent as it dies.
pub struct DyingExile {
    pub source: ObjectId,
    /// The ability of the rule, when it has an event body.
    pub body: Option<AbilityDefId>,
    /// The counters that the card has as it arrives in exile.
    pub counters: Option<crate::state::CounterBag>,
}

impl DyingExiles {
    /// Every rule that would exile the permanent `id` as it dies: its own
    /// first, then the rules of the battlefield.
    pub fn sources(
        &mut self,
        state: &MagicState,
        context: &ZoneChangeContext<'_>,
        id: ObjectId,
    ) -> Result<Vec<DyingExile>, ZoneChangeError> {
        let mut found = Vec::new();
        if !context.catalog.programs.replaces_graveyard_moves() {
            return Ok(found);
        }
        let current = derive(state, context, id)?;
        if rules_of(context.catalog, id, &current).any(|rule| rule.of_source_anywhere())
            || source_leaves_battlefield_exile(context.catalog, &current)
        {
            found.push(DyingExile {
                source: id,
                body: None,
                counters: None,
            });
        }
        let instance = state
            .instances
            .get(state.active_game_id())
            .ok_or(ZoneChangeError::UnknownRegion)?;
        let rules = match &mut self.battlefield {
            Some(rules) => rules,
            empty @ None => empty.insert(battlefield_rules(state, context, instance)?),
        };
        let object = state
            .objects()
            .get(id)
            .ok_or(ZoneChangeError::UnknownObject)?;
        let moving = Moving {
            state,
            catalog: context.catalog,
            rules: context.characteristic_rules,
            game: instance,
            object: id,
            current: &current,
            on_battlefield: true,
            is_card: is_card(object),
        };
        for rule in rules.iter().filter(|rule| !rule.of_source_anywhere()) {
            if moving
                .exiled_by(rule)
                .ok_or(ZoneChangeError::TransitionMismatch)?
            {
                found.push(DyingExile {
                    source: rule.source(),
                    body: rule.body(),
                    counters: rule.counters(),
                });
            }
        }
        Ok(found)
    }
}

fn derive(
    state: &MagicState,
    context: &ZoneChangeContext<'_>,
    object: ObjectId,
) -> Result<std::sync::Arc<crate::state::CurrentCharacteristics>, ZoneChangeError> {
    derive_characteristics_shared(state, context.catalog, context.characteristic_rules, object)
        .map_err(ZoneChangeError::Characteristics)
}

/// The graveyard replacements of the permanents of one game.
fn battlefield_rules(
    state: &MagicState,
    context: &ZoneChangeContext<'_>,
    instance: &GameInstanceState,
) -> Result<Vec<GraveyardExileRule>, ZoneChangeError> {
    let Some(battlefield) = instance.regions.iter().find_map(|(_, region)| {
        (region.kind == ZoneKind::Battlefield && region.scope == RegionScope::Shared)
            .then_some(region)
    }) else {
        return Ok(Vec::new());
    };
    let mut rules = Vec::new();
    for object in &battlefield.loose_objects {
        let source = state
            .objects()
            .get(*object)
            .ok_or(ZoneChangeError::UnknownObject)?;
        if !matches!(&source.role, ObjectRole::Permanent(p) if !p.phased_out) {
            continue;
        }
        let current = derive(state, context, *object)?;
        rules.extend(rules_of(context.catalog, *object, &current));
    }
    Ok(rules)
}
