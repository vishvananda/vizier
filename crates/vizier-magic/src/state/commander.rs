//! Commander is a designation of a physical card, never a copiable characteristic.
//! CR 903.3: it remains attached to that card as its object incarnations change.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeMap;
use vizier_content_magic::DefinitionCatalog;
use vizier_core::{ObjectId, PlayerId};

use super::{
    CardComponentId, CastMethod, CharacteristicError, CharacteristicRules, DesignationKindId,
    Duration, GameInstanceId, GameInt, MagicState, ObjectRole, ObjectState, RuleTag, RulesSource,
    TypedValue, ZoneKind, derive_controller,
};

pub const COMMANDER_DESIGNATION: DesignationKindId = DesignationKindId(23);
pub const COMMANDER_RULE: RuleTag = RuleTag(903_003);
pub const COMMANDER_TAX_RULE: RuleTag = RuleTag(903_008);
pub const COMMANDER_DAMAGE_RULE: RuleTag = RuleTag(903_010);

#[path = "commander_return.rs"]
pub(in crate::state) mod return_arrival;
pub(crate) use return_arrival::{COMMANDER_RETURN_ARRIVAL, COMMANDER_RETURN_RULE, return_answer};

/// Game-local history by physical commander component. The player in each key
/// is the caster or the damaged player, respectively.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommanderHistory {
    pub command_casts: BTreeMap<(CardComponentId, PlayerId), u32>,
    pub combat_damage: BTreeMap<(CardComponentId, PlayerId), GameInt>,
}

impl CommanderHistory {
    #[must_use]
    pub fn casts(&self, component: CardComponentId, caster: PlayerId) -> u32 {
        self.command_casts
            .get(&(component, caster))
            .copied()
            .unwrap_or(0)
    }

    #[must_use]
    pub fn damage_to(&self, component: CardComponentId, player: PlayerId) -> GameInt {
        self.combat_damage
            .get(&(component, player))
            .copied()
            .unwrap_or(GameInt::ZERO)
    }

    pub(crate) fn lethal_to(&self, player: PlayerId) -> bool {
        self.combat_damage
            .iter()
            .any(|((_, damaged), total)| *damaged == player && total.get() >= 21)
    }

    pub(super) fn is_valid(&self, state: &MagicState, game: &super::GameInstanceState) -> bool {
        let valid_key = |&(component, player): &(CardComponentId, PlayerId)| {
            game.players.contains_key(&player)
                && state.components.get(component).is_some_and(|component| {
                    component
                        .designations
                        .iter()
                        .any(|record| designating_player(record).is_some())
                })
        };
        self.command_casts
            .iter()
            .all(|(key, count)| *count > 0 && valid_key(key))
            && self
                .combat_damage
                .iter()
                .all(|(key, damage)| *damage > GameInt::ZERO && valid_key(key))
    }
}

pub(crate) fn components<'a>(
    state: &'a MagicState,
    object: &'a ObjectState,
) -> impl Iterator<Item = (CardComponentId, PlayerId)> + 'a {
    object
        .representation
        .card_like()
        .into_iter()
        .flat_map(|card| card.components().iter().copied())
        .filter_map(|id| {
            let component = state.components.get(id)?;
            let player = component.designations.iter().find_map(designating_player)?;
            Some((id, player))
        })
}

/// The casts from the command zone of the commander cards of the object, by
/// every player. A card that is no commander was never cast from there.
pub(crate) fn casts_of(
    state: &MagicState,
    game: &super::GameInstanceState,
    object: &ObjectState,
) -> Option<i64> {
    components(state, object).try_fold(0_i64, |total, (card, _)| {
        game.commander_history
            .command_casts
            .iter()
            .filter(|((component, _), _)| *component == card)
            .try_fold(total, |total, (_, casts)| {
                total.checked_add(i64::from(*casts))
            })
    })
}

/// The designating player of each commander component in this object. A merged
/// permanent may contain more than one commander; copies contain none of the
/// original card's components and cannot acquire the designation by copying it.
#[must_use]
pub fn commanders(state: &MagicState, object: ObjectId) -> Vec<PlayerId> {
    let Some(object) = state.objects().get(object) else {
        return Vec::new();
    };
    components(state, object)
        .map(|(_, player)| player)
        .collect()
}

/// Whether any physical component of this object carries a commander designation.
#[must_use]
pub fn is_commander(state: &MagicState, object: &super::ObjectState) -> bool {
    components(state, object).next().is_some()
}

pub(super) fn record_command_cast(
    state: &mut MagicState,
    transition: &super::ZoneTransition,
) -> Result<(), super::ZoneChangeError> {
    let game = transition.last_known.game;
    if !is_command_origin(state, transition) {
        return Ok(());
    }
    let Some(caster) = transition.successors.iter().find_map(|successor| {
        let ObjectRole::Spell(spell) = &successor.object.role else {
            return None;
        };
        if successor.object.game != game
            || spell.cast_from != transition.from.location
            || spell.cast_via == CastMethod::Copy
        {
            return None;
        }
        Some(spell.controller)
    }) else {
        return Ok(());
    };
    let commanders = components(state, &transition.last_known.object)
        .map(|(id, _)| id)
        .collect::<Vec<_>>();
    let game = state
        .instances
        .get_mut(game)
        .ok_or(super::ZoneChangeError::UnknownRegion)?;
    for component in commanders {
        let count = game
            .commander_history
            .command_casts
            .entry((component, caster))
            .or_default();
        *count = count
            .checked_add(1)
            .ok_or(super::ZoneChangeError::IdentityExhausted)?;
    }
    Ok(())
}

pub(super) fn is_command_origin(state: &MagicState, transition: &super::ZoneTransition) -> bool {
    state
        .instances
        .region_kind(transition.last_known.game, transition.from.location.region)
        == Some(ZoneKind::Command)
}

pub(super) fn damage_components<'a>(
    state: &'a MagicState,
    assignment: &'a super::DamageSourceAssignment,
) -> impl Iterator<Item = CardComponentId> + 'a {
    let source = if assignment.combat {
        match assignment.source {
            super::ObjectReference::Live(object) => state.objects().get(object),
            super::ObjectReference::LastKnown(reference) => {
                state.last_known.get(reference).map(|record| &record.object)
            }
        }
    } else {
        None
    };
    source
        .into_iter()
        .flat_map(|object| components(state, object).map(|(id, _)| id))
}

pub(super) fn record_combat_damage(
    state: &mut MagicState,
    event: &super::DamageEvent,
) -> Result<(), super::EventApplyError> {
    for assignment in &event.assignments {
        let components = damage_components(state, assignment).collect::<Vec<_>>();
        for component in components {
            for &recipient in &assignment.recipients {
                if let super::DamageRecipient::Player {
                    game,
                    player,
                    amount,
                } = recipient
                {
                    let instance = state
                        .instances
                        .get_mut(game)
                        .ok_or(super::EventApplyError::UnknownGame)?;
                    let total = instance
                        .commander_history
                        .combat_damage
                        .entry((component, player))
                        .or_insert(GameInt::ZERO);
                    *total = total
                        .checked_add(amount)
                        .map_err(|_| super::EventApplyError::DamageOverflow)?;
                }
            }
        }
    }
    Ok(())
}

/// Whether this player currently controls at least one of their own commanders.
/// A stolen opposing commander, an eligible legendary creature, and a phased-out
/// commander all fail. Control is read through layers 1–2, avoiding recursion
/// through the layer-6 and layer-7 bonuses guarded by this very predicate.
///
/// # Errors
/// Propagates characteristic derivation errors for a designated permanent.
pub fn controls_own_commander(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    game: GameInstanceId,
    player: PlayerId,
) -> Result<bool, CharacteristicError> {
    super::note_board_read();
    let Some(instance) = state.instances.get(game) else {
        return Err(CharacteristicError::UnknownObject);
    };
    for (id, object) in state.objects().iter() {
        if object.game != game
            || !matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
            || instance
                .regions
                .get(object.location.region)
                .is_none_or(|region| region.kind != ZoneKind::Battlefield)
            || !commanders(state, id).contains(&player)
        {
            continue;
        }
        if derive_controller(state, catalog, rules, id)? == Some(player) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Plan a format-setup designation on an owned physical card. Printed eligibility
/// and deck construction are validated by the format adapter before this call.
/// An existing designation is immutable; ordinary effects never call this hook.
#[must_use]
pub fn plan_designation(
    component: &super::CardComponentState,
    player: PlayerId,
    occurrence: super::DesignationOccurrenceId,
    timestamp: super::Timestamp,
) -> Option<Vec<super::DesignationState>> {
    struct Access<'a> {
        component: &'a super::CardComponentState,
        player: PlayerId,
        occurrence: super::DesignationOccurrenceId,
        timestamp: super::Timestamp,
    }
    impl vizier_engine::designation_unique::DesignationAccess for Access<'_> {
        type Record = super::DesignationState;
        fn eligible(&self) -> bool {
            self.component.owner == super::ComponentOwner::Player(self.player)
        }
        fn records(&self) -> &[Self::Record] {
            &self.component.designations
        }
        fn kind(record: &Self::Record) -> DesignationKindId {
            record.kind
        }
        fn create(&self, kind: DesignationKindId) -> Self::Record {
            super::DesignationState {
                id: self.occurrence,
                kind,
                slot: 0,
                value: TypedValue::Player(self.player),
                source: RulesSource::Rule(COMMANDER_RULE),
                created_at: self.timestamp,
                duration: Duration::Permanent,
            }
        }
    }
    vizier_engine::designation_unique::plan_unique(
        &Access {
            component,
            player,
            occurrence,
            timestamp,
        },
        COMMANDER_DESIGNATION,
    )
}

/// Decode the canonical stored designation without reconstructing it from text.
#[must_use]
pub fn designating_player(record: &super::DesignationState) -> Option<PlayerId> {
    if record.kind != COMMANDER_DESIGNATION
        || record.slot != 0
        || record.duration != Duration::Permanent
        || record.source != RulesSource::Rule(COMMANDER_RULE)
    {
        return None;
    }
    match record.value {
        TypedValue::Player(player) => Some(player),
        TypedValue::Bool(_)
        | TypedValue::Integer(_)
        | TypedValue::Object(_)
        | TypedValue::Component(_)
        | TypedValue::AbilityDefinition(_)
        | TypedValue::BasicLandType(_)
        | TypedValue::CardDefinition(_)
        | TypedValue::CardName(_)
        | TypedValue::CreatureType(_)
        | TypedValue::CardType(_)
        | TypedValue::Color(_)
        | TypedValue::KeywordAbility(_)
        | TypedValue::Rule(_) => None,
    }
}

#[cfg(test)]
pub(crate) mod tests;
