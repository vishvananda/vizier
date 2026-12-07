use vizier_content_magic::{
    FaceDefId, StaticLandPlayPermission, decode_static_land_play_permission,
};
use vizier_core::{ObjectId, PlayerId};

use super::{EngineFault, MagicEngine};
use crate::state::{
    DesignationState, MagicEventKind, ObjectRole, TargetRef, Timestamp, TurnUsageKind, ZoneKind,
};

/// Build the movement and usage events for an authorized land play. The caller
/// owns timing and priority, including when the play is part of resolution.
pub(super) fn entry_events(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
    face: Option<FaceDefId>,
    designations: Vec<DesignationState>,
) -> Result<Option<[MagicEventKind; 2]>, EngineFault> {
    let timestamp = Timestamp(engine.state.next_timestamp.0.saturating_add(1));
    let Some(request) = super::zone_move::plan_land_entry(
        engine.rules_query(),
        &TargetRef::Object(object),
        engine.location(ZoneKind::Battlefield, None),
        player,
        timestamp,
        face,
    )?
    else {
        return Ok(None);
    };
    let mut batch = engine
        .zone_batch(&[request.with_battlefield_actor(player)])
        .map_err(|_| EngineFault::ZoneChange)?;
    let successor = batch
        .transitions
        .first_mut()
        .and_then(|transition| transition.successors.first_mut())
        .ok_or(EngineFault::ZoneChange)?;
    successor.object.designations = designations;
    let before = engine
        .player(player)
        .expect("validated player")
        .turn_usage
        .clone();
    let mut after = before.clone();
    after
        .record(TurnUsageKind::LandPlay, 1_i64.into())
        .map_err(|_| EngineFault::LandCountOverflow)?;
    Ok(Some([
        MagicEventKind::ZoneChanged(batch),
        MagicEventKind::TurnUsageChanged {
            game: engine.state.active_game_id(),
            player,
            before,
            after,
        },
    ]))
}

pub(super) fn can_play_during_resolution(
    engine: &MagicEngine,
    player: PlayerId,
    card: ObjectId,
    face: Option<FaceDefId>,
) -> bool {
    engine.land_play_allowed(player)
        && engine.players_can_play_lands() == Ok(true)
        && engine.lands_can_enter_battlefield() == Ok(true)
        && engine.card_definition(card).is_some_and(|definition| {
            engine.original_expansion_action_allowed(definition) == Ok(true)
        })
        && super::land_entry_values::choices(engine, card, face, player).is_some()
}

impl MagicEngine {
    pub(super) fn players_can_play_lands(&self) -> Result<bool, super::EngineFault> {
        Ok(!self
            .live_static_restrictions()?
            .into_iter()
            .any(|restriction| {
                restriction.restriction
                    == vizier_content_magic::StaticRestriction::PlayersCantPlayLands
            }))
    }

    pub(super) fn lands_can_enter_battlefield(&self) -> Result<bool, super::EngineFault> {
        self.rules_query().lands_can_enter_battlefield()
    }

    pub(super) fn land_play_allowed(&self, player: PlayerId) -> bool {
        if self.active_player() != Some(player) {
            return false;
        }
        let Some(state) = self.player(player) else {
            return false;
        };
        let mut limit = 1_u64;
        for permission in self.live_land_play_permissions(player) {
            match permission {
                StaticLandPlayPermission::Unlimited => return true,
                StaticLandPlayPermission::FromGraveyard => {}
                StaticLandPlayPermission::Additional(additional) => {
                    limit = limit.saturating_add(u64::from(additional));
                }
            }
        }
        u64::try_from(state.turn_usage.lands_played.get()).is_ok_and(|played| played < limit)
    }

    pub(super) fn live_land_play_permissions(
        &self,
        player: PlayerId,
    ) -> Vec<StaticLandPlayPermission> {
        self.objects_in(self.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .flat_map(|source| {
                let Some(ObjectRole::Permanent(permanent)) =
                    self.state.objects().get(source).map(|object| &object.role)
                else {
                    return Vec::new();
                };
                if permanent.phased_out {
                    return Vec::new();
                }
                let Ok(characteristics) = crate::state::derive_characteristics_shared(
                    &self.state,
                    self.pack.catalog(),
                    &self.characteristic_rules,
                    source,
                ) else {
                    return Vec::new();
                };
                if characteristics.controller != Some(player) {
                    return Vec::new();
                }
                characteristics
                    .abilities
                    .iter()
                    .filter_map(|ability| self.pack.catalog().ability(*ability))
                    .flat_map(|ability| ability.programs.continuous.iter())
                    .filter_map(|program| self.pack.catalog().program(*program))
                    .filter_map(|program| decode_static_land_play_permission(program).ok())
                    .collect::<Vec<_>>()
            })
            .collect()
    }
}
