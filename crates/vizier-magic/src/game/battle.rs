//! Battles (rule 310): defense counters, the protector of a Siege and its
//! defeat.
//!
//! A Siege's protector is the opponent that its controller chose as it
//! entered (rule 310.12a). With one opponent there is no choice to record,
//! so the protector is that opponent. A battle with no chosen protector, or
//! with a protector who can't protect it any more, takes the first opponent
//! of its controller in turn order.
//!
//! Work: one test of one permanent, linear in the players, its abilities and
//! the waiting triggers and stack objects.

use vizier_content_magic::{CounterKind, TriggerEventKind};
use vizier_core::{ObjectId, PlayerId};

use super::query::RulesQuery;
use super::triggers::ObservedTrigger;
use crate::CardPack;
use crate::state::{
    CounterBag, DamageEvent, DamageRecipient, GameInt, ObjectReference, ObjectRole, ZoneKind,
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
    query
        .chosen_player(battle)
        .filter(|chosen| opponents(query, controller).any(|player| player == *chosen))
        .or_else(|| opponents(query, controller).next())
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
/// copiable values, else the printed one of its default face.
pub(super) fn initial_defense(
    pack: &CardPack,
    definition: vizier_content_magic::CardDefId,
    copied: Option<&crate::state::CopiableValues>,
) -> Result<Option<GameInt>, super::EngineFault> {
    match copied {
        Some(copied) => Ok(copied.defense),
        None => printed_defense(
            pack.default_face(definition)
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
    (defenseless && !defeat_waiting(query, battle, waiting)) || protector(query, battle).is_none()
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
