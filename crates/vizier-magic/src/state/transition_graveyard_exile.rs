//! Graveyard-to-exile replacements read one pre-transition snapshot.
use super::{ZoneChangeContext, ZoneChangeError, ZoneChangeRequest, ZoneDestination};
use crate::state::{
    CardSubstrate, GameInstanceState, MagicState, ObjectLocation, ObjectRole, RegionScope,
    VirtualObjectKind, ZoneKind, derive_characteristics_shared,
};
use std::{
    borrow::Cow,
    collections::{BTreeMap, btree_map::Entry},
};
use vizier_content_magic::{StaticRestriction, decode_static_restriction};

pub(super) fn replace_requests<'a>(
    state: &MagicState,
    context: &ZoneChangeContext<'_>,
    requests: &'a [ZoneChangeRequest],
) -> Result<Cow<'a, [ZoneChangeRequest]>, ZoneChangeError> {
    let mut replaced = Cow::Borrowed(requests);
    let spell_types =
        ["Instant", "Sorcery"].map(|name| context.catalog.registries.card_types.id_for(name));
    let mut active_spell_card_rule = BTreeMap::new();
    for (index, request) in requests.iter().enumerate() {
        let ZoneDestination::Move { game, location, .. } = &request.destination else {
            continue;
        };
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
        let current = derive_characteristics_shared(
            state,
            context.catalog,
            context.characteristic_rules,
            request.object,
        )
        .map_err(ZoneChangeError::Characteristics)?;
        let marked = has_exile_rule(
            context,
            current.abilities.iter().copied(),
            &StaticRestriction::ExileSourceInsteadOfGraveyard,
        );
        if !marked {
            if !spell_types
                .into_iter()
                .flatten()
                .any(|kind| current.type_line.card_types.contains(&kind))
            {
                continue;
            }
            let card_like = state
                .objects()
                .get(request.object)
                .ok_or(ZoneChangeError::UnknownObject)?
                .representation
                .card_like();
            if !card_like.is_some_and(|card| match &card.top_component().substrate {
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
            }) {
                continue;
            }
            let active = match active_spell_card_rule.entry(*game) {
                Entry::Occupied(found) => *found.get(),
                Entry::Vacant(entry) => *entry.insert(has_battlefield_spell_card_replacement(
                    state, context, instance,
                )?),
            };
            if !active {
                continue;
            }
        }
        let exile = instance
            .regions
            .iter()
            .find_map(|(id, region)| {
                (region.kind == ZoneKind::Exile && region.scope == RegionScope::Shared)
                    .then_some(id)
            })
            .ok_or(ZoneChangeError::UnknownRegion)?;
        let ZoneDestination::Move { location, .. } = &mut replaced.to_mut()[index].destination
        else {
            unreachable!("checked move")
        };
        *location = ObjectLocation {
            region: exile,
            container: None,
        };
    }
    Ok(replaced)
}

fn has_exile_rule(
    context: &ZoneChangeContext<'_>,
    abilities: impl IntoIterator<Item = vizier_content_magic::AbilityDefId>,
    restriction: &StaticRestriction,
) -> bool {
    abilities
        .into_iter()
        .filter_map(|id| context.catalog.ability(id))
        .flat_map(|ability| ability.programs.continuous.iter().copied())
        .filter_map(|id| context.catalog.program(id))
        .any(|program| {
            decode_static_restriction(program).is_ok_and(|decoded| &decoded == restriction)
        })
}

fn has_battlefield_spell_card_replacement(
    state: &MagicState,
    context: &ZoneChangeContext<'_>,
    instance: &GameInstanceState,
) -> Result<bool, ZoneChangeError> {
    let Some(battlefield) = instance.regions.iter().find_map(|(_, region)| {
        (region.kind == ZoneKind::Battlefield && region.scope == RegionScope::Shared)
            .then_some(region)
    }) else {
        return Ok(false);
    };
    for object in &battlefield.loose_objects {
        let source = state
            .objects()
            .get(*object)
            .ok_or(ZoneChangeError::UnknownObject)?;
        if !matches!(&source.role, ObjectRole::Permanent(p) if !p.phased_out) {
            continue;
        }
        let current = derive_characteristics_shared(
            state,
            context.catalog,
            context.characteristic_rules,
            *object,
        )
        .map_err(ZoneChangeError::Characteristics)?;
        if has_exile_rule(
            context,
            current.abilities.iter().copied(),
            &StaticRestriction::ExileInstantOrSorceryCardsInsteadOfGraveyard,
        ) {
            return Ok(true);
        }
    }
    Ok(false)
}
