//! Magic's rider and state-access hooks for shared damage completion.
use super::super::infect::InfectTotals;
use crate::state::{
    CounterKindId, DAMAGE_COUNTERS, DEFENSE_COUNTER, DamageEvent, DamageLifeLoss, DamagePrevention,
    DamageRecipient, DamageSourceAssignment, EventApplyError, GameInstanceId, GameInt,
    LOYALTY_COUNTER, MagicState, ObjectReference, ObjectRole, reduce_loyalty,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::{EventSeq, ObjectId, PlayerId};

pub(super) struct Rules<'a> {
    pub state: &'a mut MagicState,
    pub event: EventSeq,
}
#[derive(Default)]
pub(super) struct Prepared {
    infect: InfectTotals,
    player_totals: BTreeMap<(GameInstanceId, PlayerId), GameInt>,
    object_totals: BTreeMap<ObjectId, GameInt>,
    deathtouch_sources: BTreeMap<ObjectId, Vec<ObjectReference>>,
    /// The counters that a recipient keeps, and the recipients without
    /// marked damage.
    kept: BTreeSet<(ObjectId, CounterKindId)>,
    unmarked: BTreeSet<ObjectId>,
}

impl vizier_engine::damage::CompletionRules for Rules<'_> {
    type Assignment = DamageSourceAssignment;
    type Prevention = DamagePrevention;
    type Result = DamageLifeLoss;
    type Prepared = Prepared;
    type Binding = GameInstanceId;
    type Output = ();
    type Error = EventApplyError;

    fn begin(&self, damage: &DamageEvent) -> Result<Prepared, Self::Error> {
        if damage.assignments.is_empty() && damage.prevention.is_empty() {
            return Err(EventApplyError::InvalidDamage);
        }
        let mut prevention_effects = BTreeSet::new();
        for result in &damage.prevention {
            match result {
                DamagePrevention::Shield(result)
                    if result.is_valid() && prevention_effects.insert(result.effect) => {}
                DamagePrevention::Receipt(receipt) if receipt.amount() > GameInt::ZERO => {
                    let game = super::damage_source_game(self.state, &receipt.source)?;
                    let correct_scope =
                        match receipt.recipient {
                            DamageRecipient::Player {
                                game: id, player, ..
                            } => {
                                game == id
                                    && self.state.instances.get(game).is_some_and(|instance| {
                                        instance.players.contains_key(&player)
                                    })
                            }
                            DamageRecipient::Object { object, .. } => self
                                .state
                                .objects()
                                .get(object)
                                .is_some_and(|state| state.game == game),
                        };
                    if !correct_scope {
                        return Err(EventApplyError::InvalidDamageScope);
                    }
                }
                DamagePrevention::Shield(_) | DamagePrevention::Receipt(_) => {
                    return Err(EventApplyError::InvalidDamage);
                }
            }
        }
        Ok(Prepared::default())
    }
    fn bind(&self, assignment: &DamageSourceAssignment) -> Result<GameInstanceId, Self::Error> {
        if !assignment.infect_recipients_are_valid() || assignment.recipients.is_empty() {
            return Err(EventApplyError::InvalidDamage);
        }
        super::damage_source_game(self.state, &assignment.source)
    }
    fn collect(
        &self,
        prepared: &mut Prepared,
        assignment: &DamageSourceAssignment,
        binding: &GameInstanceId,
        recipient: &DamageRecipient,
    ) -> Result<(), Self::Error> {
        let Prepared {
            infect,
            player_totals,
            object_totals,
            deathtouch_sources,
            kept,
            unmarked,
        } = prepared;
        let source_game = *binding;
        let exceptions = &assignment.exceptions;
        match *recipient {
            DamageRecipient::Player {
                game,
                player,
                amount,
            } => {
                if game != source_game {
                    return Err(EventApplyError::InvalidDamageScope);
                }
                if let Some(damage) = assignment
                    .infect
                    .as_ref()
                    .filter(|damage| !damage.creatures_only)
                {
                    if !damage.spared_players.contains(&player) {
                        infect.player(game, player, amount)?;
                    }
                } else {
                    super::add_damage_total(player_totals, (game, player), amount)?;
                }
            }
            DamageRecipient::Object { object, amount } => {
                if self
                    .state
                    .objects()
                    .get(object)
                    .is_none_or(|target| target.game != source_game)
                {
                    return Err(EventApplyError::InvalidDamageScope);
                }
                if let Some(damage) = assignment
                    .infect
                    .as_ref()
                    .filter(|damage| damage.creatures.contains(&object))
                {
                    if !damage.spared_creatures.contains(&object) {
                        infect.creature(object, amount)?;
                        if let Ok(at) = damage
                            .counted_creatures
                            .binary_search_by_key(&object, |(object, _)| *object)
                        {
                            infect.counted(object, damage.counted_creatures[at].1, amount)?;
                        }
                    }
                } else {
                    super::add_damage_total(object_totals, object, amount)?;
                }
                for (list, kind) in [
                    (&exceptions.keeps_loyalty, LOYALTY_COUNTER),
                    (&exceptions.keeps_defense, DEFENSE_COUNTER),
                ] {
                    if list.binary_search(&object).is_ok() {
                        kept.insert((object, kind));
                    }
                }
                if exceptions.unmarked.binary_search(&object).is_ok() {
                    unmarked.insert(object);
                }
                if assignment.deathtouch && amount > GameInt::ZERO {
                    deathtouch_sources
                        .entry(object)
                        .or_default()
                        .push(assignment.source.clone());
                }
            }
        }
        Ok(())
    }
    fn validate(
        &self,
        prepared: &mut Prepared,
        results: &[DamageLifeLoss],
    ) -> Result<(), Self::Error> {
        let mut previous = None;
        for result in results {
            let key = (result.game, result.player);
            let amount = prepared
                .player_totals
                .get_mut(&key)
                .ok_or(EventApplyError::InvalidDamage)?;
            if previous.is_some_and(|prior| prior >= key)
                || result.amount < GameInt::ZERO
                || result.amount >= *amount
            {
                return Err(EventApplyError::InvalidDamage);
            }
            previous = Some(key);
            *amount = result.amount;
        }
        super::validate_damage_totals(
            self.state,
            &prepared.player_totals,
            &prepared.object_totals,
        )?;
        prepared.infect.validate(self.state)
    }
    fn apply(&mut self, prepared: Prepared) -> Result<(), Self::Error> {
        let Prepared {
            infect,
            player_totals,
            object_totals,
            deathtouch_sources,
            kept,
            unmarked,
        } = prepared;
        let state = &mut *self.state;
        let event = self.event;
        infect.apply(state, &kept)?;
        for ((game, player), amount) in player_totals {
            let player = state
                .instances
                .get_mut(game)
                .and_then(|instance| instance.players.get_mut(&player))
                .ok_or(EventApplyError::UnknownPlayer)?;
            player.life = player
                .life
                .checked_sub(amount)
                .map_err(|_| EventApplyError::DamageOverflow)?;
        }
        for (object, amount) in object_totals {
            let object_state = state
                .objects_mut()
                .get_mut(object)
                .ok_or(EventApplyError::UnknownObject)?;
            let ObjectRole::Permanent(permanent) = &mut object_state.role else {
                return Err(EventApplyError::WrongObjectRole);
            };
            for kind in DAMAGE_COUNTERS {
                if kept.contains(&(object, kind)) {
                    continue;
                }
                let Some(before) = object_state.counters.get(&kind).copied() else {
                    continue;
                };
                if let Some(after) = reduce_loyalty(before, amount)? {
                    object_state.counters.insert(kind, after);
                } else {
                    object_state.counters.remove(&kind);
                }
            }
            if !unmarked.contains(&object) {
                permanent.damage.marked = permanent
                    .damage
                    .marked
                    .checked_add(amount)
                    .map_err(|_| EventApplyError::DamageOverflow)?;
                permanent.damage.last_marked_at = Some(event);
            }
        }
        for (object, sources) in deathtouch_sources {
            let object = state
                .objects_mut()
                .get_mut(object)
                .ok_or(EventApplyError::UnknownObject)?;
            let ObjectRole::Permanent(permanent) = &mut object.role else {
                return Err(EventApplyError::WrongObjectRole);
            };
            permanent.damage.deathtouch_sources.extend(sources);
        }
        Ok(())
    }
}
