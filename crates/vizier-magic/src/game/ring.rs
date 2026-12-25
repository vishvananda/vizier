//! The Ring emblem and the Ring-bearer (rules 701.54a-e).
//!
//! The emblem's four abilities are ordinary compiled abilities. Ability 0 is a
//! static ability that the characteristic pass reads. The other three are
//! triggered abilities that watch the Ring-bearer, and this module observes
//! them, because no other observer of combat reads the command zone. The
//! emblem has an ability of level N once the Ring has tempted its player N
//! times (701.54c).
//!
//! Work: linear in the emblems of the game and the players, and for an attack
//! also in the declared attackers.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityTrait, TriggerControllerScope, TriggerEventKind,
};
use vizier_core::{EventSeq, ObjectId, PlayerId};

use super::query::RulesQuery;
use super::triggers::ObservedTrigger;
use super::{EngineFault, MagicEngine};
use crate::state::{
    CommittedEvent, DamageEvent, DamageRecipient, MagicEventKind, MagicState, ObjectReference,
    ObjectRole, Representation, TargetRef, TypedValue, ring,
};

/// The Ring emblem of the player, if they have it.
fn emblem_of(query: RulesQuery<'_>, object: ObjectId) -> Option<(ObjectId, PlayerId)> {
    let state = query.object(object)?;
    let ObjectRole::Emblem { controller } = state.role else {
        return None;
    };
    let Representation::Emblem { definition, .. } = &state.representation else {
        return None;
    };
    vizier_content_magic::is_ring_emblem(query.pack.catalog(), *definition)
        .then_some((object, controller))
}

fn emblems(query: RulesQuery<'_>) -> impl Iterator<Item = (ObjectId, PlayerId)> + '_ {
    super::triggers::step_sources::command_zone(query)
        .filter_map(move |object| emblem_of(query, object))
}

pub(super) fn has_emblem(query: RulesQuery<'_>, player: PlayerId) -> bool {
    emblems(query).any(|(_, owner)| owner == player)
}

/// The abilities of the emblem that watch this event, for a player whom the
/// Ring has tempted enough times.
fn abilities(
    query: RulesQuery<'_>,
    emblem: ObjectId,
    owner: PlayerId,
    event: TriggerEventKind,
) -> Result<Vec<&AbilityDefinition>, EngineFault> {
    let count = query
        .player(owner)
        .map_or(0, |player| ring::temptations(&player.designations));
    let definition = query
        .object(emblem)
        .and_then(|object| match &object.representation {
            Representation::Emblem { definition, .. } => Some(*definition),
            Representation::CardLike(_)
            | Representation::Ability { .. }
            | Representation::InherentAbility(_) => None,
        })
        .ok_or(EngineFault::AbilityDefinition)?;
    let face = crate::state::emblem::ability_face(query.pack.catalog(), definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    Ok(face
        .abilities
        .iter()
        .filter_map(|id| query.pack.catalog().ability(*id))
        .filter(|ability| {
            ability.kind == AbilityKind::Triggered
                && ability.traits.iter().all(|value| {
                    if let AbilityTrait::ClassLevel(level) = value {
                        count >= i64::from(*level)
                    } else {
                        true
                    }
                })
                && ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(event))
        })
        .collect())
}

/// Whether the object is one that the ability of the emblem watches.
fn watches(
    query: RulesQuery<'_>,
    ability: &AbilityDefinition,
    owner: PlayerId,
    object: ObjectId,
) -> bool {
    ability.trigger.as_ref().is_some_and(|trigger| {
        (trigger.controller_scope != TriggerControllerScope::SourceController
            || query.controller(object) == Some(owner))
            && trigger.object_filter.as_ref().is_none_or(|predicate| {
                super::query::predicate_matches(
                    query,
                    predicate,
                    owner,
                    None,
                    &TargetRef::Object(object),
                )
            })
    })
}

fn observed(
    query: RulesQuery<'_>,
    ability: &AbilityDefinition,
    (emblem, controller): (ObjectId, PlayerId),
    caused_by: EventSeq,
    captured: Vec<TypedValue>,
) -> ObservedTrigger {
    ObservedTrigger {
        address: query.address(),
        ability: ability.clone(),
        source: ObjectReference::Live(emblem),
        controller,
        caused_by,
        captured,
    }
}

/// "Whenever your Ring-bearer attacks."
pub(super) fn observe_attack(
    engine: &MagicEngine,
    attackers: &[ObjectId],
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    for (emblem, owner) in emblems(query) {
        for ability in abilities(query, emblem, owner, TriggerEventKind::AttackersDeclared)? {
            // The body reads no value of the attacker, so it keeps none.
            if attackers
                .iter()
                .any(|attacker| watches(query, ability, owner, *attacker))
            {
                output.push(observed(
                    query,
                    ability,
                    (emblem, owner),
                    caused_by,
                    Vec::new(),
                ));
            }
        }
    }
    Ok(())
}

/// "Whenever your Ring-bearer becomes blocked by a creature." The ability
/// gets the blocking creature.
pub(super) fn observe_blocked(
    engine: &MagicEngine,
    attacker: ObjectId,
    blocker: ObjectId,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    for (emblem, owner) in emblems(query) {
        for ability in abilities(query, emblem, owner, TriggerEventKind::CombatBlock)? {
            if watches(query, ability, owner, attacker) {
                output.push(observed(
                    query,
                    ability,
                    (emblem, owner),
                    caused_by,
                    vec![TypedValue::Object(ObjectReference::Live(blocker))],
                ));
            }
        }
    }
    Ok(())
}

/// "Whenever your Ring-bearer deals combat damage to a player."
pub(super) fn observe_damage(
    query: RulesQuery<'_>,
    damage: &DamageEvent,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    for (emblem, owner) in emblems(query) {
        for ability in abilities(query, emblem, owner, TriggerEventKind::Damage)? {
            for assignment in damage.assignments.iter().filter(|value| value.combat) {
                let ObjectReference::Live(source) = assignment.source else {
                    continue;
                };
                if !watches(query, ability, owner, source) {
                    continue;
                }
                for recipient in &assignment.recipients {
                    let DamageRecipient::Player { amount, .. } = recipient else {
                        continue;
                    };
                    if *amount > crate::state::GameInt::ZERO
                        && super::damage_triggers::recipient_in_game(query, recipient)
                    {
                        output.push(observed(
                            query,
                            ability,
                            (emblem, owner),
                            caused_by,
                            Vec::new(),
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}

/// A creature stops being the Ring-bearer when it leaves the battlefield or
/// another player gains control of it (rule 701.54a). A phased-out creature
/// keeps the designation.
pub(super) fn after_event(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    prior: &[MagicEventKind],
    _event: &CommittedEvent,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let address = state.active_flow_address();
    let Some(game) = state.instances.get(address.game) else {
        return Ok(Vec::new());
    };
    let mut changes = Vec::new();
    for (player, record) in &game.players {
        if !record
            .designations
            .iter()
            .any(|value| value.kind == ring::BEARER)
        {
            continue;
        }
        // A departure binds the record to the last known creature, so that
        // record names no live creature.
        let bearer = ring::bearer(&record.designations);
        let keeps = match bearer
            .and_then(|bearer| state.objects().get(bearer))
            .map(|object| &object.role)
        {
            Some(ObjectRole::Permanent(permanent)) if permanent.phased_out => true,
            Some(ObjectRole::Permanent(_)) => {
                let query = RulesQuery::for_flow(state, address, pack, rules)
                    .map_err(|_| EngineFault::InvalidInFlightCursor)?;
                bearer.and_then(|bearer| query.controller(bearer)) == Some(*player)
            }
            Some(
                ObjectRole::ZoneCard
                | ObjectRole::Spell(_)
                | ObjectRole::StackAbility(_)
                | ObjectRole::InherentAbility(_)
                | ObjectRole::Emblem { .. },
            )
            | None => false,
        };
        if keeps {
            continue;
        }
        // An earlier consequence of the same event may have changed the list.
        let before = prior
            .iter()
            .rev()
            .find_map(|kind| {
                if let MagicEventKind::PlayerDesignationsChanged {
                    player: changed,
                    after,
                    ..
                } = kind
                    && changed == player
                {
                    Some(after.clone())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| record.designations.clone());
        let mut after = before.clone();
        after.retain(|value| value.kind != ring::BEARER);
        changes.push(MagicEventKind::PlayerDesignationsChanged {
            game: address.game,
            player: *player,
            before,
            after,
        });
    }
    Ok(changes)
}
