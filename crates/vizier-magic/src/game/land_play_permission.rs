use vizier_content_magic::{
    FaceDefId, StaticLandPlayPermission, decode_static_land_play_permission,
};
use vizier_core::{ObjectId, PlayerId};

use super::{EngineFault, MagicEngine};
use crate::state::{
    CopyState, DesignationState, MagicEventKind, ObjectRole, TargetRef, Timestamp, TurnUsageKind,
    ZoneKind,
};

/// The record of a play of the land `object` from outside the hand (rule
/// 305.1). Only a play from exile is read by a game that records no acts of
/// players.
fn play_outside_hand(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
) -> Option<crate::state::PerformedKeywordAction> {
    let region = engine.rules_query().object(object)?.location.region;
    if region == engine.location(ZoneKind::Exile, None).region {
        return Some(crate::state::PerformedKeywordAction::PlayLandFromExile);
    }
    let hand = engine.location(ZoneKind::Hand, Some(player)).region;
    (region != hand && engine.pack.tracks_player_acts())
        .then_some(crate::state::PerformedKeywordAction::PlayLandElsewhere)
}

/// Build the movement and usage events for an authorized land play, after the
/// reveals and life its entry offers cost. The caller owns timing and priority,
/// including when the play is part of resolution.
pub(super) fn entry_events(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
    face: Option<FaceDefId>,
    mut designations: Vec<DesignationState>,
    copy: Option<&CopyState>,
) -> Result<Option<Vec<MagicEventKind>>, EngineFault> {
    // A copy enters with the abilities that it copies (CR 614.12a).
    let abilities = match copy {
        Some(copy) => copy.copiable.abilities.to_vec(),
        None => engine
            .rules_query()
            .land_entry_abilities(object, player, face)?
            .clone(),
    };
    let applied = match copy {
        Some(copy) => {
            let original =
                super::copy_entry::values(engine, object).ok_or(EngineFault::Characteristics)?;
            super::copy_entry_changes::applied(engine, object, player, &original, copy)?
        }
        None => None,
    };
    let tapped_last = super::entry_payment::chose_tapped_last(&designations);
    let mut offers = super::entry_payment::settle(
        engine,
        player,
        object,
        &abilities,
        &mut designations,
        &std::collections::BTreeSet::new(),
    )?;
    // A rule that says untapped beats the land's own program, unless the
    // controller applied that program last (rule 616.1e).
    if offers.tapped && !tapped_last {
        let entrant = super::entry_restriction::Entrant::Move { object, copy, face };
        offers.tapped = engine.rules_query().entry_tap_by_rule(player, entrant)?
            != super::entry_restriction::EntryTap::Untapped;
    }
    // The sacrifices are over before the land moves: what follows reads the
    // game after them.
    let paid = super::entry_payment::pay(engine, player, object, &offers)?;
    let engine = paid.after.as_deref().unwrap_or(engine);
    let timestamp = Timestamp(engine.state.next_timestamp.0.saturating_add(1));
    let Some(mut request) = super::zone_move::plan_land_entry(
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
    if let Some(copy) = copy {
        let added = match &applied {
            Some(applied) => Some((
                applied.counters(engine, object, player, copy)?,
                applied.tapped(),
            )),
            None => None,
        };
        super::resolution_evaluation::entry_copy::apply_to_move(
            engine,
            &mut request,
            copy.clone(),
            added.as_ref(),
        )?;
    }
    super::entry_payment::apply_to_request(engine, &offers, &mut request)?;
    let request = if offers.to_graveyard {
        request
    } else {
        request.with_battlefield_actor(player)
    };
    // A land that is also a creature was not cast.
    let request = super::uncast_entry::replace_requests(
        &engine.state,
        &engine.pack,
        &engine.characteristic_rules,
        std::slice::from_ref(&request),
    )?
    .into_owned();
    let mut batch = engine
        .zone_batch(&request)
        .map_err(|_| EngineFault::ZoneChange)?;
    let successor = batch
        .transitions
        .first_mut()
        .and_then(|transition| transition.successors.first_mut())
        .ok_or(EngineFault::ZoneChange)?;
    let successor_id = successor.object.id;
    successor.object.designations =
        crate::state::perpetual::carried(&successor.object.designations, designations);
    let before = engine
        .player(player)
        .expect("validated player")
        .turn_usage
        .clone();
    let mut after = before.clone();
    after
        .record(TurnUsageKind::LandPlay, 1_i64.into())
        .map_err(|_| EngineFault::LandCountOverflow)?;
    let mut events = paid.events;
    if offers.life > 0 {
        super::trigger_effect::push_life_change(engine, &mut events, player, -offers.life)?;
    }
    super::entry_payment::counter_events(engine, player, &offers.player_counters, &mut events)?;
    // A rule of a player with a use limit ends as it is used.
    events.extend(
        super::play_permission::land_use(engine, player, object)
            .and_then(|used| super::play_permission::timed::ended(engine.rules_query(), used)),
    );
    // A play under a grant with a count of uses takes one of them, before the
    // move replaces the card that the grant names (rule 400.7).
    events.extend(super::play_grant::spend(
        engine.rules_query(),
        player,
        object,
    ));
    // Read before the move: the move replaces the card (rule 400.7).
    let grant = face
        .or_else(|| {
            let card = engine.rules_query().object(object)?;
            Some(card.representation.card_like()?.face.face)
        })
        .and_then(|face| super::play_permission::land_grant(engine, player, object, face));
    let elsewhere = play_outside_hand(engine, player, object);
    events.push(MagicEventKind::ZoneChanged(batch));
    if let Some(action) = elsewhere {
        events.push(MagicEventKind::KeywordActionPerformed {
            game: engine.state.active_game_id(),
            player,
            action,
            amount: 0,
            object: None,
            other: None,
        });
    }
    if let (Some(applied), Some(copy)) = (&applied, &copy) {
        applied.append_effects(
            engine,
            &engine.state,
            successor_id,
            player,
            copy,
            &mut events,
        )?;
    }
    if let Some(key) = grant {
        super::play_rider::land_events(engine, key, successor_id, &mut events)?;
    }
    events.push(MagicEventKind::TurnUsageChanged {
        game: engine.state.active_game_id(),
        player,
        before,
        after,
    });
    Ok(Some(events))
}

pub(super) fn can_play_during_resolution(
    engine: &MagicEngine,
    player: PlayerId,
    card: ObjectId,
    face: Option<FaceDefId>,
) -> bool {
    engine.land_play_allowed(player)
        && !engine.described_land_prohibited(player, card, face)
        && engine.players_can_play_lands() == Ok(true)
        && engine.lands_can_enter_battlefield() == Ok(true)
        && engine.card_definition(card).is_some_and(|definition| {
            engine.original_expansion_action_allowed(definition) == Ok(true)
        })
        && super::land_entry_values::choices(engine, card, face, player, &[]).is_some()
}

impl MagicEngine {
    pub(super) fn players_can_play_lands(&self) -> Result<bool, super::EngineFault> {
        Ok(!self.live_static_restrictions()?.iter().any(|restriction| {
            restriction.restriction == vizier_content_magic::StaticRestriction::PlayersCantPlayLands
        }))
    }

    pub(super) fn lands_can_enter_battlefield(&self) -> Result<bool, super::EngineFault> {
        self.rules_query().lands_can_enter_battlefield()
    }

    pub(super) fn land_play_allowed(&self, player: PlayerId) -> bool {
        if self.active_player() != Some(player) || self.land_play_prohibited(player) {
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
                StaticLandPlayPermission::Additional(additional)
                | StaticLandPlayPermission::EachPlayerAdditional(additional) => {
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
        let resolved = super::player_rule_effect::land_plays(self.rules_query(), player);
        // A face-up scheme or plane permits from the command zone (rules
        // 901.7 and 904.8).
        let face_up = super::triggers::step_sources::face_up_cards(self.rules_query());
        self.objects_in(self.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .chain(face_up)
            .flat_map(|source| {
                match self.state.objects().get(source).map(|object| &object.role) {
                    Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out => {}
                    Some(ObjectRole::ZoneCard) => {}
                    Some(
                        ObjectRole::Permanent(_)
                        | ObjectRole::Spell(_)
                        | ObjectRole::StackAbility(_)
                        | ObjectRole::InherentAbility(_)
                        | ObjectRole::Emblem { .. },
                    )
                    | None => return Vec::new(),
                }
                let Ok(characteristics) = crate::state::derive_characteristics_shared(
                    &self.state,
                    self.pack.catalog(),
                    &self.characteristic_rules,
                    source,
                ) else {
                    return Vec::new();
                };
                // Another player's permanent gives only what it gives to
                // each player.
                let own = characteristics.controller == Some(player);
                characteristics
                    .abilities
                    .iter()
                    .filter_map(|ability| self.pack.catalog().ability(*ability))
                    .flat_map(|ability| {
                        let permissions = ability
                            .programs
                            .continuous
                            .iter()
                            .filter_map(|program| self.pack.catalog().program(*program))
                            .filter_map(|program| decode_static_land_play_permission(program).ok())
                            .filter(|permission| own || reaches_each_player(*permission))
                            .collect::<Vec<_>>();
                        // A guard that cannot be read permits nothing.
                        let applies = permissions.is_empty()
                            || self
                                .rules_query()
                                .static_guard_holds(source, ability.programs.condition)
                                .is_ok_and(|holds| holds);
                        if applies { permissions } else { Vec::new() }
                    })
                    .collect::<Vec<_>>()
            })
            .chain(resolved)
            .collect()
    }
}

/// Whether a permanent gives this permission also to the players who do not
/// control it.
const fn reaches_each_player(permission: StaticLandPlayPermission) -> bool {
    match permission {
        StaticLandPlayPermission::EachPlayerAdditional(_) => true,
        StaticLandPlayPermission::Additional(_)
        | StaticLandPlayPermission::Unlimited
        | StaticLandPlayPermission::FromGraveyard => false,
    }
}
