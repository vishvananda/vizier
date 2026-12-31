//! Battles (rule 310): defense counters, the protector of a Siege and its
//! defeat.
//!
//! A Siege's protector is the opponent that its controller chose as it
//! entered (rule 310.12a). With one opponent there is no choice to record,
//! so the protector is that opponent. A Siege with more opponents and no
//! protector who can protect it asks its controller as a state-based action
//! (rules 704.5x and 704.5y). That also covers a Siege that entered without
//! the question, such as a token copy.
//!
//! Work: one test of one permanent is linear in the players, its abilities
//! and the waiting triggers and stack objects. The state-based action reads
//! each permanent of the battlefield once, and the characteristics of those
//! with a defense counter.

use vizier_content_magic::{CounterKind, TriggerEventKind};
use vizier_core::{ObjectId, PlayerId};

use super::query::{RulesQuery, location, objects_in};
use super::triggers::ObservedTrigger;
use crate::CardPack;
use crate::state::{
    CHOSEN_PLAYER_DESIGNATION, CounterBag, DamageEvent, DamageRecipient, DesignationOccurrenceId,
    DesignationState, Duration, GameInt, MagicEventKind, MagicState, ObjectReference, ObjectRole,
    RulesSource, TypedValue, ZoneKind,
};
use vizier_content_magic::TypeLine;

pub(crate) use crate::state::DEFENSE_COUNTER;

pub(super) fn is_battle(pack: &CardPack, types: &TypeLine) -> bool {
    pack.damageable_types()[2].is_some_and(|battle| types.card_types.contains(&battle))
}

pub(super) fn is_siege(pack: &CardPack, types: &TypeLine) -> bool {
    is_battle(pack, types)
        && pack
            .catalog()
            .registries
            .subtypes
            .id_for("Siege")
            .is_some_and(|siege| types.subtypes.contains(&siege))
}

/// The opponents of a player who are in the game, in turn order.
fn opponents(query: RulesQuery<'_>, player: PlayerId) -> impl Iterator<Item = PlayerId> {
    query
        .participating_players_iter()
        .filter(move |candidate| query.players_are_opponents(player, *candidate))
}

/// The protector of a battle on the battlefield (rule 310.9).
pub(super) fn protector(query: RulesQuery<'_>, battle: ObjectId) -> Option<PlayerId> {
    let current = query.current_characteristics_shared(battle).ok()?;
    if !is_battle(query.pack, &current.type_line) {
        return None;
    }
    let controller = current.controller?;
    // A battle with no battle type is protected by its controller.
    if !is_siege(query.pack, &current.type_line) {
        return Some(controller);
    }
    chosen_protector(query, battle, controller).or_else(|| {
        let mut candidates = opponents(query, controller);
        let first = candidates.next();
        first.filter(|_| candidates.next().is_none())
    })
}

fn chosen_protector(
    query: RulesQuery<'_>,
    battle: ObjectId,
    controller: PlayerId,
) -> Option<PlayerId> {
    query
        .chosen_player(battle)
        .filter(|chosen| opponents(query, controller).any(|player| player == *chosen))
}

/// A Siege that enters asks its controller for a protector when more than one
/// opponent can be it (rule 310.12a). A permanent with the defeat ability is a
/// Siege.
pub(super) fn add_protector_choice(
    view: &super::MagicEngine,
    controller: PlayerId,
    abilities: &[vizier_content_magic::AbilityDefId],
    choices: &mut Vec<crate::cardpack::EntryValueChoice>,
) {
    let query = view.rules_query();
    if abilities.iter().any(|ability| is_defeat(query, *ability))
        && opponents(query, controller).nth(1).is_some()
    {
        choices.push(crate::cardpack::EntryValueChoice::Value(
            vizier_content_magic::EntryValueKind::Opponent,
        ));
    }
}

/// The defense counters that a permanent with this printed or copied defense
/// enters with (rule 310.4b).
pub(super) fn add_entry_counters(counters: &mut CounterBag, defense: Option<GameInt>) {
    if let Some(defense) = defense
        && defense > GameInt::ZERO
    {
        counters.insert(DEFENSE_COUNTER, defense);
    }
}

pub(super) fn printed_defense(
    printed: Option<&vizier_content_magic::NumberExpr>,
) -> Result<Option<GameInt>, super::EngineFault> {
    match printed {
        None => Ok(None),
        Some(vizier_content_magic::NumberExpr::Constant(value)) => Ok(Some(GameInt::new(*value))),
        Some(_) => Err(super::EngineFault::ProgramEvaluation),
    }
}

/// The defense that a permanent of this card enters with: that of its
/// copiable values, else the printed one of the face that enters, which is
/// the default face where no other is named.
pub(super) fn initial_defense(
    pack: &CardPack,
    definition: vizier_content_magic::CardDefId,
    face: Option<vizier_content_magic::FaceDefId>,
    copied: Option<&crate::state::CopiableValues>,
) -> Result<Option<GameInt>, super::EngineFault> {
    match copied {
        Some(copied) => Ok(copied.defense),
        None => printed_defense(
            face.map_or_else(
                || pack.default_face(definition),
                |face| pack.catalog().face(face),
            )
            .and_then(|face| face.defense.as_ref()),
        ),
    }
}

fn is_defeat(query: RulesQuery<'_>, ability: vizier_content_magic::AbilityDefId) -> bool {
    query
        .pack
        .catalog()
        .ability(ability)
        .and_then(|ability| ability.trigger.as_ref())
        .is_some_and(|trigger| {
            matches!(
                trigger.event,
                TriggerEventKind::LastCounterRemoved(CounterKind::Defense)
            )
        })
}

/// Whether the battle is the source of a defeat ability that has triggered
/// and has not left the stack (rule 704.5v).
fn defeat_waiting(query: RulesQuery<'_>, battle: ObjectId, waiting: &[ObservedTrigger]) -> bool {
    let source = ObjectReference::Live(battle);
    waiting
        .iter()
        .any(|trigger| trigger.source == source && is_defeat(query, trigger.ability.id))
        || query.active_flow().pending_triggers.iter().any(|trigger| {
            matches!(&trigger.origin,
                crate::state::PendingTriggerOrigin::Card { source: pending, ability, .. }
                    if *pending == source && is_defeat(query, *ability))
        })
        || query
            .objects_in(query.location(ZoneKind::Stack, None))
            .iter()
            .filter_map(|id| query.object(*id))
            .any(|object| {
                matches!(&object.role, ObjectRole::StackAbility(ability)
                    if ability.source == source && is_defeat(query, ability.definition))
            })
}

/// Whether a state-based action puts this battle into its owner's graveyard
/// (rules 704.5v to 704.5y): it has no defense and no defeat is waiting, or no
/// player can protect it.
pub(super) fn is_lost(
    query: RulesQuery<'_>,
    battle: ObjectId,
    counters: &CounterBag,
    waiting: &[ObservedTrigger],
) -> bool {
    let defenseless = counters
        .get(&DEFENSE_COUNTER)
        .is_none_or(|defense| *defense <= GameInt::ZERO);
    // A Siege that waits for the choice of a protector is not lost.
    let unprotectable = protector(query, battle).is_none()
        && query
            .current_controller(battle)
            .ok()
            .flatten()
            .is_none_or(|controller| opponents(query, controller).next().is_none());
    (defenseless && !defeat_waiting(query, battle, waiting)) || unprotectable
}

/// A Siege whose controller must choose its protector.
pub(super) struct ProtectorChoice {
    pub battle: ObjectId,
    pub controller: PlayerId,
    pub candidates: Vec<PlayerId>,
}

/// The first Siege of the battlefield that needs a protector and has more than
/// one player who can be it.
pub(super) fn protector_choice(
    state: &MagicState,
    query: RulesQuery<'_>,
) -> Option<ProtectorChoice> {
    let battle_type = query.pack.damageable_types()[2]?;
    objects_in(state, location(state, ZoneKind::Battlefield, None))
        .iter()
        .find_map(|object| {
            let value = state.objects().get(*object)?;
            let ObjectRole::Permanent(permanent) = &value.role else {
                return None;
            };
            // A battle without a defense counter leaves the battlefield.
            if permanent.phased_out || !value.counters.contains_key(&DEFENSE_COUNTER) {
                return None;
            }
            let current = query.current_characteristics_shared(*object).ok()?;
            if !current.type_line.card_types.contains(&battle_type)
                || !is_siege(query.pack, &current.type_line)
            {
                return None;
            }
            let controller = current.controller?;
            if chosen_protector(query, *object, controller).is_some() {
                return None;
            }
            let candidates: Vec<_> = opponents(query, controller).collect();
            (candidates.len() > 1).then_some(ProtectorChoice {
                battle: *object,
                controller,
                candidates,
            })
        })
}

/// The event that records the chosen protector of a Siege.
pub(super) fn protector_record(
    state: &MagicState,
    battle: ObjectId,
    protector: PlayerId,
) -> Result<MagicEventKind, super::EngineFault> {
    let object = state
        .objects()
        .get(battle)
        .ok_or(super::EngineFault::StackObject)?;
    let id = object
        .designations
        .iter()
        .map(|value| value.id.0)
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or(super::EngineFault::EffectIdentity)?
        .max(state.next_transaction.0);
    let mut after: Vec<_> = object
        .designations
        .iter()
        .filter(|record| record.kind != CHOSEN_PLAYER_DESIGNATION || record.slot != 0)
        .cloned()
        .collect();
    after.push(DesignationState {
        id: DesignationOccurrenceId(id),
        kind: CHOSEN_PLAYER_DESIGNATION,
        slot: 0,
        value: TypedValue::Player(protector),
        source: RulesSource::Rule(super::state_based::STATE_BASED_RULE),
        created_at: state.next_timestamp,
        duration: Duration::Permanent,
    });
    Ok(MagicEventKind::ObjectDesignationsChanged {
        object: battle,
        before: object.designations.clone(),
        after: after.into(),
    })
}

/// The battles whose last defense counter this damage removed (rule 120.3h).
/// A battle that already had none survives only while its defeat waits.
pub(super) fn defeated_by(
    query: RulesQuery<'_>,
    damage: &DamageEvent,
    waiting: &[ObservedTrigger],
) -> std::collections::BTreeSet<ObjectId> {
    damage
        .assignments
        .iter()
        .flat_map(|assignment| &assignment.recipients)
        .filter_map(|recipient| match recipient {
            DamageRecipient::Object { object, amount } if amount.get() > 0 => Some(*object),
            DamageRecipient::Object { .. } | DamageRecipient::Player { .. } => None,
        })
        .filter(|object| {
            query
                .object(*object)
                .is_some_and(|state| !state.counters.contains_key(&DEFENSE_COUNTER))
                && query
                    .current_characteristics_shared(*object)
                    .is_ok_and(|current| is_battle(query.pack, &current.type_line))
                && !defeat_waiting(query, *object, waiting)
        })
        .collect()
}
