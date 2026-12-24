//! Counts current objects in the activating player's exact activation domain.

use crate::game::{EngineFault, query::RulesQuery};
use crate::state::{
    CardSubstrate, CurrentCharacteristics, ObjectRole, VirtualObjectKind, ZoneKind,
};
use vizier_content_magic::ActivationObjectCount;
use vizier_core::PlayerId;

pub(in crate::game) fn bounded(
    query: RulesQuery<'_>,
    player: PlayerId,
    source: vizier_core::ObjectId,
    ability: vizier_content_magic::AbilityDefId,
    selector: ActivationObjectCount,
    stop_at: i64,
) -> Result<i64, EngineFault> {
    match selector {
        ActivationObjectCount::GraveyardCards => {
            let region = query.location(ZoneKind::Graveyard, Some(player));
            let mut matched = 0;
            for &object in query.objects_in(region) {
                if query.object(object).is_some_and(|object| {
                    object.representation.card_like().is_some_and(|card| {
                        match card.top_component().substrate {
                            CardSubstrate::Components { .. }
                            | CardSubstrate::Virtual {
                                kind: VirtualObjectKind::Conjured,
                                ..
                            } => true,
                            CardSubstrate::Token { .. }
                            | CardSubstrate::Virtual {
                                kind: VirtualObjectKind::SpellCopy | VirtualObjectKind::RulesCreated,
                                ..
                            }
                            | CardSubstrate::Opaque { .. } => false,
                        }
                    })
                }) {
                    matched += 1;
                    if matched == stop_at {
                        break;
                    }
                }
            }
            Ok(matched)
        }
        ActivationObjectCount::ControlledCardType(kind) => {
            let Some(kind) = query.pack.permanent_type_id(kind) else {
                return Ok(0);
            };
            battlefield(query, player, stop_at, |current| {
                current.type_line.card_types.contains(&kind)
            })
        }
        ActivationObjectCount::ControlledSnowPermanents => {
            let Some(snow) = query.pack.catalog().registries.supertypes.id_for("Snow") else {
                return Ok(0);
            };
            battlefield(query, player, stop_at, |current| {
                current.type_line.supertypes.contains(&snow)
            })
        }
        ActivationObjectCount::ControlledLandTypes(mask) => {
            let changes = crate::game::text_words::ability_substitutions(
                query,
                &crate::state::ObjectReference::Live(source),
                ability,
            );
            let mut types = vizier_content_magic::BasicLandType::ALL
                .into_iter()
                .filter(|kind| mask & kind.runtime_bit() != 0)
                .filter_map(|kind| {
                    let kind = crate::state::substitute_basic_land_type(kind, &changes);
                    query
                        .pack
                        .catalog()
                        .registries
                        .subtypes
                        .id_for(kind.oracle_name())
                });
            let (first, second) = (types.next(), types.next());
            battlefield(query, player, stop_at, |current| {
                current
                    .type_line
                    .subtypes
                    .iter()
                    .any(|id| Some(*id) == first || Some(*id) == second)
            })
        }
        ActivationObjectCount::ControlledColor(color) => {
            battlefield(query, player, stop_at, |current| {
                current.colors.contains(color)
            })
        }
    }
}

fn battlefield(
    query: RulesQuery<'_>,
    player: PlayerId,
    stop_at: i64,
    qualifies: impl Fn(&CurrentCharacteristics) -> bool,
) -> Result<i64, EngineFault> {
    let mut matched = 0;
    let region = query.location(ZoneKind::Battlefield, None);
    for &object in query.objects_in(region) {
        if !query.object(object).is_some_and(|object| {
            matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        }) {
            continue;
        }
        let current = query
            .current_characteristics_shared(object)
            .map_err(|_| EngineFault::Characteristics)?;
        if current.controller == Some(player) && qualifies(&current) {
            matched += 1;
            if matched == stop_at {
                break;
            }
        }
    }
    Ok(matched)
}
