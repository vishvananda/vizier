use vizier_content_magic::ColorSet;
use vizier_core::{ObjectId, PlayerId};

use super::{EngineFault, MagicEngine};
use crate::state::{RelationEndpoint, RelationKind, TargetRef, ZoneChangeRequest, ZoneKind};

#[cfg(test)]
#[path = "return_target_and_auras_tests.rs"]
mod tests;

pub(super) fn prepare(
    engine: &MagicEngine,
    target: &TargetRef,
    player: PlayerId,
    colors: ColorSet,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    match target {
        TargetRef::Object(target) => hand_requests(engine, *target, Some((player, colors))),
        TargetRef::Player(_) | TargetRef::Team(_) => Ok(Vec::new()),
    }
}

pub(super) fn prepare_all(
    engine: &MagicEngine,
    target: &TargetRef,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    match target {
        TargetRef::Object(target) => hand_requests(engine, *target, None),
        TargetRef::Player(_) | TargetRef::Team(_) => Ok(Vec::new()),
    }
}

fn hand_requests(
    engine: &MagicEngine,
    target: ObjectId,
    filter: Option<(PlayerId, ColorSet)>,
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    if engine.state.objects().get(target).is_none() {
        return Ok(Vec::new());
    }
    let target_owner = engine.owner(target).ok_or(EngineFault::CreatureOwner)?;
    let mut auras = engine
        .state
        .relations()
        .iter()
        .filter_map(|(_, relation)| {
            if relation.kind != RelationKind::Attachment
                || relation.to != RelationEndpoint::Object(target)
            {
                return None;
            }
            let RelationEndpoint::Object(aura) = relation.from else {
                return None;
            };
            let aura_type = engine.pack.catalog().registries.subtypes.id_for("Aura")?;
            let current = engine.current_characteristics(aura).ok()?;
            (current.type_line.subtypes.contains(&aura_type)
                && filter.is_none_or(|(player, colors)| {
                    engine.owner(aura) == Some(player) && current.colors.bits() & colors.bits() != 0
                }))
            .then_some(aura)
        })
        .collect::<Vec<_>>();
    auras.sort_unstable();
    auras.dedup();

    let mut objects = Vec::with_capacity(auras.len() + 1);
    objects.push((target, target_owner));
    objects.extend(
        auras
            .into_iter()
            .filter_map(|aura| engine.owner(aura).map(|owner| (aura, owner))),
    );
    Ok(objects
        .into_iter()
        .map(|(object, owner)| {
            ZoneChangeRequest::move_to(
                object,
                engine.state.active_game_id(),
                engine.location(ZoneKind::Hand, Some(owner)),
                crate::state::RegionPlacement::Top,
                crate::state::ObjectRole::ZoneCard,
            )
        })
        .collect())
}

#[cfg(test)]
#[path = "return_target_and_all_auras_tests.rs"]
mod all_tests;
