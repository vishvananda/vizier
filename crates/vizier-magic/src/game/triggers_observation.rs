use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, AbilityZone, TargetPredicate, TriggerEventKind, TriggerSubject,
};
use vizier_core::{ObjectId, PlayerId};

use super::EngineFault;
use crate::game::query::RulesQuery;
use crate::state::{
    ObjectReference, ObjectRole, RegionScope, ZoneChangeBatch, ZoneKind, ZoneMoveReason,
};

#[path = "triggers_nontoken_death.rs"]
mod nontoken_death;
pub(super) use nontoken_death::PermanentDeparture;

#[path = "ravenous.rs"]
mod ravenous;
pub(super) use ravenous::observed_x;
#[path = "triggers_spell_targets.rs"]
pub(super) mod spell_targets;

#[path = "triggers_hand_departure.rs"]
mod hand_departure;

/// Whether "if they entered or were cast from a graveyard" is a condition of
/// the whole group, whose members the body reads (rule 603.4).
fn asks_any_member(trigger: &vizier_content_magic::TriggerDefinition) -> bool {
    vizier_content_magic::event_members::keeps(trigger)
        && matches!(
            trigger.intervening_condition,
            Some(vizier_content_magic::TriggerConditionDefinition::CastFact(test))
                if matches!(test.fact, vizier_content_magic::CastFact::Arrived { .. })
        )
}

/// Whether one member of a group satisfies the condition of the group. A
/// trigger with no such condition needs none.
pub(super) fn holds_for_member(
    query: RulesQuery<'_>,
    controller: PlayerId,
    trigger: &vizier_content_magic::TriggerDefinition,
    observation: &ObservedZoneChange,
) -> bool {
    let Some(vizier_content_magic::TriggerConditionDefinition::CastFact(test)) =
        trigger.intervening_condition
    else {
        return true;
    };
    !asks_any_member(trigger)
        || super::super::cast_record::holds(
            query,
            observation.cast_record,
            observation.from_location,
            controller,
            test,
        )
}

fn cast_method_condition_matches(
    query: RulesQuery<'_>,
    controller: PlayerId,
    trigger: &vizier_content_magic::TriggerDefinition,
    observation: &ObservedZoneChange,
) -> bool {
    if let Some(vizier_content_magic::TriggerConditionDefinition::CastFact(test)) =
        trigger.intervening_condition
    {
        if test.fact == vizier_content_magic::CastFact::ManaPaid {
            return observation.mana_spent.any() != test.negated;
        }
        // A body that reads the members reads all of them, so one member
        // with the origin is enough for the whole group.
        if asks_any_member(trigger) {
            return true;
        }
        return super::super::cast_record::holds(
            query,
            observation.cast_record,
            observation.from_location,
            controller,
            test,
        );
    }
    if trigger.intervening_condition
        == Some(vizier_content_magic::TriggerConditionDefinition::SourceWasWebSlung)
        && observation.cast_method
            != Some(crate::state::CastMethod::Alternative(
                super::super::web_slinging::RULE,
            ))
    {
        return false;
    }
    if trigger.intervening_condition
        == Some(vizier_content_magic::TriggerConditionDefinition::SourceWasEvoked)
        && observation.cast_method
            != Some(crate::state::CastMethod::Alternative(
                super::super::evoke::EVOKE_CAST,
            ))
    {
        return false;
    }
    if trigger.intervening_condition
        == Some(vizier_content_magic::TriggerConditionDefinition::SourceSpectaclePaid)
        && observation.cast_method
            != Some(crate::state::CastMethod::Alternative(
                super::super::spectacle::RULE,
            ))
    {
        return false;
    }
    if trigger.intervening_condition
        == Some(vizier_content_magic::TriggerConditionDefinition::SourceProwlPaid)
        && observation.cast_method
            != Some(crate::state::CastMethod::Alternative(
                super::super::prowl::RULE,
            ))
    {
        return false;
    }
    true
}

#[cfg(test)]
#[path = "trigger_cast_zone_tests.rs"]
pub(super) mod cast_zone_tests;

#[cfg(test)]
#[path = "trigger_zone_characteristic_tests.rs"]
mod characteristic_tests;

#[cfg(test)]
#[path = "heroic_trigger_tests.rs"]
pub(super) mod heroic_tests;

#[cfg(test)]
#[path = "cast_predicate_tests.rs"]
mod cast_predicate_tests;

#[derive(Debug, Clone)]
pub(in crate::game) struct TriggerSource {
    pub(in crate::game) address: crate::state::FlowAddress,
    pub(in crate::game) reference: ObjectReference,
    pub(in crate::game) old_object: ObjectId,
    pub(in crate::game) abilities: Vec<AbilityDefId>,
    pub(in crate::game) controller: PlayerId,
    pub(in crate::game) last_known: bool,
    pub(in crate::game) stack_source: bool,
}

#[derive(Debug, Clone)]
pub(in crate::game) struct ObservedZoneChange {
    pub(super) hand_caster: Option<PlayerId>,
    pub(super) gift: crate::state::GiftPromise,
    pub(super) kicker_payment: KickerPayment,
    pub(super) mana_spent: super::super::mana_spent::CastingMana,
    pub(super) repeated_cost_payments:
        std::collections::BTreeMap<vizier_content_magic::AbilityDefId, u32>,
    pub(super) bargained: crate::state::BargainPayment,
    pub(super) offspring: crate::state::OffspringCost,
    pub(super) cast_method: Option<crate::state::CastMethod>,
    /// How the predecessor spell was cast; absent when there was no spell.
    pub(super) cast_record: Option<super::super::cast_record::CastRecord>,
    pub(in crate::game) old_object: ObjectId,
    pub(super) old_lki: Option<crate::state::LastKnownId>,
    pub(super) successor: Option<ObjectId>,
    pub(in crate::game) from: Option<AbilityZone>,
    pub(super) from_location: Option<crate::state::ObjectLocation>,
    pub(in crate::game) to: Option<AbilityZone>,
    pub(super) reason: ZoneMoveReason,
    pub(super) reference: ObjectReference,
    pub(super) card_types: Vec<vizier_content_magic::CardTypeId>,
    pub(super) subtypes: Vec<vizier_content_magic::SubtypeId>,
    pub(super) controller: Option<PlayerId>,
    pub(super) battlefield_actor: Option<PlayerId>,
    pub(super) colors: vizier_content_magic::ColorSet,
    pub(super) historic: super::super::query_historic_target::HistoricStatus,
    pub(in crate::game) creature: bool,
    pub(super) permanent: bool,
    pub(super) spell: bool,
    pub(super) permanent_departure: PermanentDeparture,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum KickerPayment {
    Paid(u32),
    Unpaid,
}

impl KickerPayment {
    fn for_object(object: &crate::state::ObjectState) -> Self {
        let times = crate::game::kicker_record::times_kicked(object);
        if times > 0 {
            Self::Paid(times)
        } else {
            Self::Unpaid
        }
    }
}

pub(super) fn repeated_payments(
    role: &ObjectRole,
) -> std::collections::BTreeMap<vizier_content_magic::AbilityDefId, u32> {
    if let ObjectRole::Spell(spell) = role {
        spell.choices.replicate_payments().clone()
    } else {
        std::collections::BTreeMap::new()
    }
}

fn gift_for_role(role: &ObjectRole) -> crate::state::GiftPromise {
    match role {
        ObjectRole::Spell(spell) => spell.choices.gift,
        _ => crate::state::GiftPromise::Unannounced,
    }
}

pub(super) fn trigger_sources(
    query: RulesQuery<'_>,
    batch: &ZoneChangeBatch,
) -> Result<Vec<TriggerSource>, EngineFault> {
    let battlefield = query
        .optional_location(ZoneKind::Battlefield, None)
        .ok_or(EngineFault::ZoneTriggerRegion)?;
    let mut sources = Vec::new();
    let static_free = query.has_static_free_battlefield();
    for object in query.battlefield_ability_sources(battlefield) {
        let Some(object_state) = query.object(*object) else {
            continue;
        };
        let ObjectRole::Permanent(permanent) = &object_state.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let (controller, abilities) =
            if static_free && let Some((face, _)) = query.plain_static_free_face(*object) {
                let abilities = source_abilities(
                    query,
                    &face.abilities,
                    &[
                        TriggerEventKind::ZoneChange,
                        TriggerEventKind::SpellCast,
                        TriggerEventKind::SpellCopied,
                    ],
                );
                (Some(permanent.base_controller), abilities)
            } else {
                let current = query
                    .current_characteristics_shared(*object)
                    .map_err(|_| EngineFault::Characteristics)?;
                let abilities = source_abilities(
                    query,
                    &current.abilities,
                    &[
                        TriggerEventKind::ZoneChange,
                        TriggerEventKind::SpellCast,
                        TriggerEventKind::SpellCopied,
                    ],
                );
                (current.controller, abilities)
            };
        if abilities.is_empty() {
            continue;
        }
        sources.push(TriggerSource {
            address: query.address(),
            reference: ObjectReference::Live(*object),
            old_object: *object,
            abilities,
            controller: controller.ok_or(EngineFault::CreatureOwner)?,
            last_known: false,
            stack_source: false,
        });
    }

    if let Some(stack) = query.optional_location(ZoneKind::Stack, None) {
        for object in query.objects_in(stack) {
            let Some(object_state) = query.object(*object) else {
                continue;
            };
            if !matches!(object_state.role, ObjectRole::Spell(_)) {
                continue;
            }
            let Some(definition) = super::card_definition(object_state) else {
                continue;
            };
            let face = object_state
                .representation
                .card_like()
                .map(|card| card.face.face);
            let printed = query
                .pack
                .trigger_definitions_for_face(definition, face, TriggerEventKind::SpellCast)
                .iter()
                .filter(|ability| ability.active_zones.zones.contains(&AbilityZone::Stack))
                .map(|ability| ability.id)
                .collect();
            let mut abilities = if query.pack.has_conspire() {
                super::super::conspire_grant::stack_abilities(
                    query.pack.catalog(),
                    object_state,
                    printed,
                )
            } else {
                printed
            };
            abilities = super::super::replicate_grant::stack_abilities(
                query.pack.catalog(),
                object_state,
                abilities,
            );
            // A card keeps the triggers that it perpetually gained, and its
            // spell has them (rule 113.6).
            let catalog = query.pack.catalog();
            abilities.extend(
                crate::state::perpetual::granted_abilities(&object_state.designations).filter(
                    |id| {
                        catalog.ability(*id).is_some_and(|ability| {
                            ability.active_zones.zones.contains(&AbilityZone::Stack)
                                && ability.trigger.as_ref().is_some_and(|trigger| {
                                    trigger.observes(TriggerEventKind::SpellCast)
                                })
                        })
                    },
                ),
            );
            if abilities.is_empty() {
                continue;
            }
            let Some(controller) = super::object_controller(object_state) else {
                continue;
            };
            sources.push(TriggerSource {
                address: query.address(),
                reference: ObjectReference::Live(*object),
                old_object: *object,
                abilities,
                controller,
                last_known: false,
                stack_source: true,
            });
        }
    }
    for transition in &batch.transitions {
        if batch.game != query.address().game {
            continue;
        }
        let from = zone_at(query, transition.from.location)?;
        let known = &transition.last_known;
        let ids = &known.characteristics.abilities;
        let (abilities, controller) = if from == AbilityZone::Graveyard {
            // The old card supplies the ability even when its successor
            // is hidden. Its owner controls the trigger (113.8, 603.10a).
            let abilities = ids
                .iter()
                .copied()
                .filter(|id| {
                    query.pack.catalog().ability(*id).is_some_and(|ability| {
                        observes_own_graveyard_departure(ability)
                            || crate::cardpack::graveyard_departure_observer(ability)
                    })
                })
                .collect();
            (abilities, known.effective_owner)
        } else if from == AbilityZone::Battlefield {
            if matches!(&known.object.role, ObjectRole::Permanent(permanent) if permanent.phased_out)
            {
                continue;
            }
            let Some(controller) = known.characteristics.controller else {
                continue;
            };
            let abilities = source_abilities(query, ids, &[TriggerEventKind::ZoneChange]);
            (abilities, controller)
        } else {
            continue;
        };
        if abilities.is_empty() {
            continue;
        }
        let reference = ObjectReference::LastKnown(transition.last_known.id);
        if !sources.iter().any(|source| source.reference == reference) {
            sources.push(TriggerSource {
                address: query.address(),
                reference,
                old_object: transition.old_object,
                abilities,
                controller,
                last_known: true,
                stack_source: false,
            });
        }
    }
    sources.extend(super::super::haunt::sources(query, batch)?);
    sources.extend(hand_departure::sources(query, batch)?);
    Ok(sources)
}

/// An arrival on the battlefield still observes the entering permanent.
fn observes_own_graveyard_departure(ability: &AbilityDefinition) -> bool {
    ability.active_zones.zones == [AbilityZone::Graveyard]
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::ZoneChange
                && trigger.subject == TriggerSubject::Source
                && trigger.from_zone == Some(AbilityZone::Graveyard)
                && matches!(
                    trigger.to_zone,
                    Some(AbilityZone::Hand | AbilityZone::Library | AbilityZone::Exile)
                )
        })
}

/// An ability that functions only in a graveyard does not wait on the
/// battlefield (rule 113.6m), so a permanent neither has it for an event nor
/// had it just before one.
pub(super) fn waits_in_graveyard(ability: &vizier_content_magic::AbilityDefinition) -> bool {
    ability.active_zones.zones == [AbilityZone::Graveyard]
        && (crate::cardpack::graveyard_zone_observer(ability)
            || observes_own_graveyard_departure(ability))
}

fn source_abilities(
    query: RulesQuery<'_>,
    ids: &[AbilityDefId],
    events: &[TriggerEventKind],
) -> Vec<AbilityDefId> {
    ids.iter()
        .copied()
        .filter(|id| {
            query
                .pack
                .catalog()
                .ability(*id)
                .filter(|ability| !waits_in_graveyard(ability))
                .and_then(|ability| ability.trigger.as_ref())
                .is_some_and(|trigger| events.iter().any(|event| trigger.observes(*event)))
        })
        .collect()
}

pub(super) fn zone_observations(
    query: RulesQuery<'_>,
    batch: &ZoneChangeBatch,
    drawing_player: Option<PlayerId>,
) -> Result<Vec<ObservedZoneChange>, EngineFault> {
    let game = query.address().game;
    let mut observations = Vec::new();
    for transition in &batch.transitions {
        let phased_out = matches!(&transition.last_known.object.role, ObjectRole::Permanent(permanent) if permanent.phased_out);
        let from = (batch.game == game && !phased_out)
            .then(|| zone_at(query, transition.from.location))
            .transpose()?;
        // A card has no controller. The player who discarded or milled it is
        // the player of the hand or library that it left.
        let discarding_player = if from == Some(AbilityZone::Hand)
            && matches!(transition.reason, ZoneMoveReason::Discard(_))
            || from == Some(AbilityZone::Library) && transition.reason == ZoneMoveReason::Mill
        {
            match query
                .active_game()
                .regions
                .get(transition.from.location.region)
            {
                Some(region) => match region.scope {
                    RegionScope::Player(player) => Some(player),
                    // Do not substitute a card's controller for the player
                    // who discarded it when the hand is not player-scoped.
                    RegionScope::Shared | RegionScope::Team(_) | RegionScope::Flow(_) => {
                        return Err(EngineFault::ZoneTriggerRegion);
                    }
                },
                None => return Err(EngineFault::ZoneTriggerRegion),
            }
        } else {
            None
        };
        let mut seen_graveyard = false;
        if transition.successors.is_empty() && from.is_some() {
            observations.push(ObservedZoneChange {
                hand_caster: super::super::energy_cast::observed_hand_caster(query, &transition.last_known.object.role),
                gift: gift_for_role(&transition.last_known.object.role),
                offspring: super::super::offspring::paid(&transition.last_known.object.role),
                kicker_payment: KickerPayment::for_object(&transition.last_known.object),
                mana_spent: super::super::mana_spent::CastingMana::from_role(&transition.last_known.object.role),
                repeated_cost_payments: repeated_payments(&transition.last_known.object.role),
                bargained: matches!(&transition.last_known.object.role, ObjectRole::Spell(spell) if spell.choices.bargained.is_paid()).into(),
                cast_method: super::super::evoke::observed_cast_method(
                    &transition.last_known.object.role,
                ),
                cast_record: super::super::cast_record::CastRecord::from_role(
                    &transition.last_known.object.role,
                ),
                old_object: transition.old_object,
                old_lki: Some(transition.last_known.id),
                successor: None,
                from,
                from_location: from.map(|_| transition.from.location),
                to: None,
                battlefield_actor: None,
                reason: transition.reason,
                reference: ObjectReference::LastKnown(transition.last_known.id),
                card_types: transition
                    .last_known
                    .characteristics
                    .type_line
                    .card_types
                    .to_vec(),
                subtypes: transition
                    .last_known
                    .characteristics
                    .type_line
                    .subtypes
                    .to_vec(),
                controller: discarding_player.or(transition.last_known.characteristics.controller),
                colors: transition.last_known.characteristics.colors,
                historic: super::super::query_historic_target::status(
                    query.pack.catalog(),
                    &transition.last_known.characteristics.type_line.card_types,
                    &transition.last_known.characteristics.type_line.supertypes,
                    &transition.last_known.characteristics.type_line.subtypes,
                ),
                creature: transition
                    .last_known
                    .characteristics
                    .type_line
                    .card_types
                    .iter()
                    .any(|card_type| query.pack.creature_type() == Some(*card_type)),
                permanent: matches!(transition.last_known.object.role, ObjectRole::Permanent(_)),
                spell: matches!(transition.last_known.object.role, ObjectRole::Spell(_)),
                permanent_departure: PermanentDeparture::observe(
                    true, &mut seen_graveyard, from, None, &transition.last_known.object,
                ),
            });
        }
        for (index, successor) in transition.successors.iter().enumerate() {
            let to = (successor.object.game == game)
                .then(|| zone_at(query, successor.to.location))
                .transpose()?;
            if from.is_none() && to.is_none() {
                continue;
            }
            let departed_battlefield =
                from == Some(AbilityZone::Battlefield) && to != Some(AbilityZone::Battlefield);
            let departing = departed_battlefield || to.is_none();
            let derived;
            let characteristics: &crate::state::CurrentCharacteristics = if departing {
                &transition.last_known.characteristics
            } else {
                derived = query
                    .current_characteristics_shared(successor.object.id)
                    .map_err(|_| EngineFault::Characteristics)?;
                &derived
            };
            observations.push(ObservedZoneChange {
                hand_caster: super::super::energy_cast::observed_hand_caster(query, &transition.last_known.object.role),
                gift: gift_for_role(&transition.last_known.object.role),
                offspring: super::super::offspring::paid(&transition.last_known.object.role),
                kicker_payment: KickerPayment::for_object(&transition.last_known.object),
                mana_spent: super::super::mana_spent::CastingMana::from_role(&transition.last_known.object.role),
                repeated_cost_payments: repeated_payments(&transition.last_known.object.role),
                bargained: matches!(&transition.last_known.object.role, ObjectRole::Spell(spell) if spell.choices.bargained.is_paid()).into(),
                cast_method: super::super::evoke::observed_cast_method(
                    &transition.last_known.object.role,
                ),
                cast_record: super::super::cast_record::CastRecord::from_role(
                    &transition.last_known.object.role,
                ),
                old_object: transition.old_object,
                old_lki: Some(transition.last_known.id),
                successor: Some(successor.object.id),
                from,
                from_location: from.map(|_| transition.from.location),
                to,
                battlefield_actor: if to == Some(AbilityZone::Battlefield)
                    && from != Some(AbilityZone::Battlefield)
                    && let ObjectRole::Permanent(permanent) = &successor.object.role
                {
                    Some(transition.battlefield_actor.unwrap_or(match &transition.last_known.object.role {
                        ObjectRole::Spell(spell) => spell.controller,
                        ObjectRole::ZoneCard | ObjectRole::Permanent(_) | ObjectRole::StackAbility(_)
                        | ObjectRole::InherentAbility(_) | ObjectRole::Emblem { .. } => permanent.base_controller,
                    }))
                } else {
                    None
                },
                reason: transition.reason,
                reference: if departing {
                    ObjectReference::LastKnown(transition.last_known.id)
                } else {
                    ObjectReference::Live(successor.object.id)
                },
                card_types: characteristics.type_line.card_types.to_vec(),
                subtypes: characteristics.type_line.subtypes.to_vec(),
                controller: discarding_player.or(drawing_player).or(characteristics.controller),
                colors: characteristics.colors,
                historic: super::super::query_historic_target::status(
                    query.pack.catalog(),
                    &characteristics.type_line.card_types,
                    &characteristics.type_line.supertypes,
                    &characteristics.type_line.subtypes,
                ),
                creature: characteristics
                    .type_line
                    .card_types
                    .iter()
                    .any(|card_type| query.pack.creature_type() == Some(*card_type)),
                permanent: if departing {
                    matches!(transition.last_known.object.role, ObjectRole::Permanent(_))
                } else {
                    matches!(successor.object.role, ObjectRole::Permanent(_))
                },
                spell: if departing {
                    matches!(transition.last_known.object.role, ObjectRole::Spell(_))
                } else {
                    matches!(successor.object.role, ObjectRole::Spell(_))
                },
                permanent_departure: PermanentDeparture::observe(
                    index == 0, &mut seen_graveyard, from, to, &transition.last_known.object,
                ),
            });
        }
    }
    Ok(observations)
}

/// A newly created token enters the battlefield without a predecessor zone.
pub(super) fn created_observation(
    query: RulesQuery<'_>,
    id: ObjectId,
) -> Result<Option<ObservedZoneChange>, EngineFault> {
    let Some(object) = query.object(id) else {
        return Ok(None);
    };
    if object.game != query.address().game
        || zone_at(query, object.location)? != AbilityZone::Battlefield
        || !matches!(object.role, ObjectRole::Permanent(_))
    {
        return Ok(None);
    }
    let characteristics = query
        .current_characteristics_shared(id)
        .map_err(|_| EngineFault::Characteristics)?;
    Ok(Some(ObservedZoneChange {
        hand_caster: super::super::energy_cast::observed_hand_caster(query, &object.role),
        gift: gift_for_role(&object.role),
        offspring: super::super::offspring::paid(&object.role),
        kicker_payment: KickerPayment::for_object(object),
        mana_spent: super::super::mana_spent::CastingMana::from_role(&object.role),
        repeated_cost_payments: repeated_payments(&object.role),
        bargained:
            matches!(&object.role, ObjectRole::Spell(spell) if spell.choices.bargained.is_paid())
                .into(),
        cast_method: super::super::evoke::observed_cast_method(&object.role),
        cast_record: super::super::cast_record::CastRecord::from_role(&object.role),
        old_object: id,
        old_lki: None,
        successor: Some(id),
        from: None,
        from_location: None,
        to: Some(AbilityZone::Battlefield),
        reason: ZoneMoveReason::Ordinary,
        reference: ObjectReference::Live(id),
        card_types: characteristics.type_line.card_types.to_vec(),
        subtypes: characteristics.type_line.subtypes.to_vec(),
        controller: characteristics.controller,
        battlefield_actor: query.owner(id),
        colors: characteristics.colors,
        historic: super::super::query_historic_target::status(
            query.pack.catalog(),
            &characteristics.type_line.card_types,
            &characteristics.type_line.supertypes,
            &characteristics.type_line.subtypes,
        ),
        creature: characteristics
            .type_line
            .card_types
            .iter()
            .any(|card_type| query.pack.creature_type() == Some(*card_type)),
        permanent: true,
        spell: false,
        permanent_departure: PermanentDeparture::default(),
    }))
}

/// Whether the observation condition excludes this zone change: a departure
/// without death, an arrival from elsewhere, or a sacrifice to exploit (rules
/// 700.4 and 702.110b).
fn excluded_zone_change(
    trigger: &vizier_content_magic::TriggerDefinition,
    observation: &ObservedZoneChange,
) -> bool {
    use vizier_content_magic::TriggerObservationCondition as Condition;
    trigger.observation_condition == Some(Condition::LeavesWithoutDying)
        && observation.to == Some(AbilityZone::Graveyard)
        || trigger.observation_condition == Some(Condition::OriginNotBattlefield)
            && observation.from == Some(AbilityZone::Battlefield)
        || trigger.observation_condition == Some(Condition::Exploited)
            && !matches!(observation.reason, ZoneMoveReason::Exploit(_))
}

/// A discard cost does not come from a resolving effect, even when the
/// payment is made during the resolution of another object.
fn discarded_by_effect(reason: ZoneMoveReason) -> bool {
    matches!(
        reason,
        ZoneMoveReason::Discard(crate::state::DiscardCause::Effect)
    )
}

/// Whether a spell or ability that an opponent of `controller` controls
/// resolves now, and so causes the event. A cost or a turn-based action has no
/// such cause.
fn caused_by_opponent(query: RulesQuery<'_>, controller: vizier_core::PlayerId) -> bool {
    super::super::counter_actor::resolving_controller(query).is_some_and(|cause| {
        crate::state::players_are_opponents(query.active_game(), controller, cause)
    })
}

/// A move from or to a zone of the source's controller names that player's
/// own zone.
fn source_controllers_zone_holds(
    query: RulesQuery<'_>,
    source: &TriggerSource,
    trigger: &vizier_content_magic::TriggerDefinition,
    observation: &ObservedZoneChange,
) -> bool {
    if trigger.observation_condition
        == Some(vizier_content_magic::TriggerObservationCondition::FromSourceControllersZone)
    {
        let kind = match trigger.from_zone {
            Some(AbilityZone::Graveyard) => ZoneKind::Graveyard,
            Some(AbilityZone::Hand) => ZoneKind::Hand,
            Some(AbilityZone::Library) => ZoneKind::Library,
            _ => return false,
        };
        let from = observation
            .old_lki
            .and_then(|id| query.reference_object(&ObjectReference::LastKnown(id)))
            .map(|object| object.location);
        if from != Some(query.location(kind, Some(source.controller))) {
            return false;
        }
    }
    if matches!(
        trigger.observation_condition,
        Some(
            vizier_content_magic::TriggerObservationCondition::ToSourceControllersZone
                | vizier_content_magic::TriggerObservationCondition::CausedByOpponentToOwnZone
        )
    ) {
        let kind = match trigger.to_zone {
            Some(AbilityZone::Graveyard) => ZoneKind::Graveyard,
            Some(AbilityZone::Hand) => ZoneKind::Hand,
            Some(AbilityZone::Library) => ZoneKind::Library,
            _ => return false,
        };
        let to = observation
            .successor
            .and_then(|successor| query.object(successor))
            .map(|object| object.location);
        if to != Some(query.location(kind, Some(source.controller))) {
            return false;
        }
    }
    true
}

pub(super) fn trigger_matches(
    query: RulesQuery<'_>,
    source: &TriggerSource,
    ability: &AbilityDefinition,
    observation: &ObservedZoneChange,
) -> Result<bool, EngineFault> {
    if source.address != query.address() || query.reference_object(&source.reference).is_none() {
        return Ok(false);
    }
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
    if matches!(
        trigger.captures.as_slice(),
        [vizier_content_magic::TriggerCapture::SquadPayments(_)]
    ) && observation
        .repeated_cost_payments
        .get(&ability.id)
        .copied()
        .unwrap_or(0)
        == 0
    {
        return Ok(false);
    }
    if !super::super::haunt::matches_observation(query, source, ability, observation)
        || trigger.event != TriggerEventKind::ZoneChange
        || (trigger.captures == [vizier_content_magic::TriggerCapture::BattlefieldEntryActor]
            && observation.battlefield_actor.is_none())
    {
        return Ok(false);
    }
    if observation
        .permanent_departure
        .excludes_secondary_source(trigger)
    {
        return Ok(false);
    }
    if !payment_condition_matches(query, trigger, observation)
        || !cast_method_condition_matches(query, source.controller, trigger, observation)
    {
        return Ok(false);
    }
    // "A spell or ability an opponent controls causes you to discard" (rules
    // 603.2 and 701.9).
    if matches!(
        trigger.observation_condition,
        Some(
            vizier_content_magic::TriggerObservationCondition::CausedByOpponent
                | vizier_content_magic::TriggerObservationCondition::CausedByOpponentToOwnZone
        )
    ) && (!caused_by_opponent(query, source.controller)
        || (trigger.zone_change_reason == vizier_content_magic::ZoneChangeReasonFilter::Discard
            && !discarded_by_effect(observation.reason)))
    {
        return Ok(false);
    }
    if !source_controllers_zone_holds(query, source, trigger, observation) {
        return Ok(false);
    }
    // An announcement origin is immutable. Copies placed on the stack were
    // not cast; the caster must also be the entering ability's controller.
    if trigger.intervening_condition
        == Some(vizier_content_magic::TriggerConditionDefinition::SourceWasCast)
        && (!matches!(
            observation.cast_method,
            Some(crate::state::CastMethod::Normal | crate::state::CastMethod::Alternative(_))
        ) || observation.controller != Some(source.controller))
    {
        return Ok(false);
    }
    if trigger.intervening_condition
        == Some(vizier_content_magic::TriggerConditionDefinition::SoulbondAvailable)
        && !super::super::soulbond::observation_holds(
            query,
            &source.reference,
            &observation.reference,
            source.controller,
        )?
    {
        return Ok(false);
    }
    if trigger.subject == TriggerSubject::EnteredTappedPermanent {
        let ObjectReference::Live(entered) = observation.reference else {
            return Ok(false);
        };
        if observation.to != Some(AbilityZone::Battlefield)
            || !matches!(query.object(entered).map(|object| &object.role),
                Some(ObjectRole::Permanent(permanent)) if permanent.tapped)
        {
            return Ok(false);
        }
    }
    // The excluded zone of the printed event: a permanent that dies, or a card
    // from the battlefield.
    if excluded_zone_change(trigger, observation) {
        return Ok(false);
    }
    let observes_departure = super::super::haunt::keyword(query, ability)
        || trigger.from_zone == Some(AbilityZone::Battlefield)
            && trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.from_zone == Some(AbilityZone::Hand)
            && trigger.subject == TriggerSubject::Source
        || observes_own_graveyard_departure(ability)
        // Rule 603.10a: a permanent that leaves with the cards sees them go.
        || trigger.from_zone == Some(AbilityZone::Graveyard)
            && trigger.subject != TriggerSubject::Source
        || super::zone::grouped::arrives_hidden(trigger);
    if source.last_known && !observes_departure {
        return Ok(false);
    }
    let excluded_source = match source.reference {
        ObjectReference::Live(object) => {
            object == observation.old_object
                || observation.reference == ObjectReference::Live(object)
        }
        ObjectReference::LastKnown(lki) => Some(lki) == observation.old_lki,
    };
    let animate_dead_departure = trigger.to_zone != Some(AbilityZone::Battlefield)
        && super::super::ordered_zones::definition_has_action(
            query.pack,
            ability,
            vizier_rules::ActionKind::SacrificeObject,
        );
    Ok(
        (!animate_dead_departure || observation.to != Some(AbilityZone::Battlefield))
            && zone_matches(trigger.from_zone, observation.from)
            && zone_matches(trigger.to_zone, observation.to)
            && source_reason_matches(
                trigger.zone_change_reason,
                query.craft_activator,
                source,
                excluded_source,
                observation,
            )
            && (trigger.zone_change_reason
                != vizier_content_magic::ZoneChangeReasonFilter::ExploitedBySource
                || observation.reason == ZoneMoveReason::Exploit(source.old_object))
            && (!trigger.exclude_source || !excluded_source)
            && super::super::zone_trigger_subject::matches(
                query,
                trigger.subject,
                &source.reference,
                source.old_object,
                observation.old_object,
                observation.old_lki,
                excluded_source || arrived_itself(trigger, source, observation),
            )
            && super::super::zone_trigger_subject::matches_filter_scope(
                trigger.subject,
                excluded_source,
                trigger.object_filter.as_ref().is_none_or(|predicate| {
                    if let TargetPredicate::ObjectMatching {
                        domain,
                        predicate,
                        inputs,
                    } = predicate
                        && (*domain == vizier_content_magic::TargetObjectDomain::Permanent
                            || *domain == vizier_content_magic::TargetObjectDomain::Graveyard
                                && (matches!(
                                    trigger.subject,
                                    TriggerSubject::Any | TriggerSubject::SimultaneousMatching
                                ) || super::zone::grouped::observes_discards(trigger)))
                    {
                        let member =
                            if *domain == vizier_content_magic::TargetObjectDomain::Permanent {
                                observed_permanent(observation)
                            } else if super::zone::grouped::observes_discards(trigger) {
                                super::zone::grouped::discarded_card(observation)
                            } else {
                                super::zone::grouped::graveyard_card(trigger, observation)
                            };
                        return member.is_some_and(|member| {
                            super::super::query::bound_predicate_holds(
                                query,
                                source.controller,
                                Some(&source.reference),
                                &member,
                                (predicate, inputs),
                                &super::super::text_words::ability_substitutions(
                                    query,
                                    &source.reference,
                                    ability.id,
                                ),
                            )
                        });
                    }
                    let predicate = super::super::text_words::ability_predicate(
                        query,
                        &source.reference,
                        ability.id,
                        predicate,
                    );
                    if let ObjectReference::Live(entered) = observation.reference
                        && observation.to == Some(AbilityZone::Battlefield)
                        && observation.from != Some(AbilityZone::Battlefield)
                    {
                        match predicate.as_ref() {
                            TargetPredicate::PermanentCharacteristics { .. } => {
                                return super::super::query::permanent_characteristics_match(
                                    query,
                                    entered,
                                    &predicate,
                                    Some(source.controller),
                                    Some(&source.reference),
                                );
                            }
                            TargetPredicate::ObjectNumericComparison(comparison) => {
                                return super::super::query::numeric_target_matches(
                                    query,
                                    entered,
                                    comparison,
                                    Some(&std::collections::BTreeMap::new()),
                                );
                            }
                            _ => {}
                        }
                    }
                    if trigger.from_zone == Some(AbilityZone::Battlefield)
                        && trigger.to_zone == Some(AbilityZone::Graveyard)
                        && let TargetPredicate::ObjectNumericComparison(comparison) =
                            predicate.as_ref()
                    {
                        return observation.old_lki.is_some_and(|id| {
                            super::super::query::death_numeric_matches(query, id, comparison)
                        });
                    }
                    object_matches(observation, trigger.to_zone, &predicate)
                }),
                if trigger.controller_scope
                    == vizier_content_magic::TriggerControllerScope::AttachedController
                {
                    // The player that the source is attached to (rule 303.4).
                    matches!(source.reference, ObjectReference::Live(object)
                    if query.attached_player(object).is_some_and(|player| {
                        observation.controller == Some(player)
                    }))
                } else {
                    super::trigger_controller::observation_matches_in(
                        query.active_game(),
                        trigger.controller_scope,
                        source.controller,
                        observation.controller,
                    )
                },
            ),
    )
}

/// The permanent a zone change is about: as it exists after it enters
/// (rule 603.6a), or as it last existed before it leaves (rule 603.10a).
pub(super) fn observed_permanent(observation: &ObservedZoneChange) -> Option<ObjectReference> {
    let battlefield = Some(AbilityZone::Battlefield);
    if observation.from == battlefield {
        observation.old_lki.map(ObjectReference::LastKnown)
    } else if observation.to == battlefield {
        matches!(observation.reference, ObjectReference::Live(_))
            .then(|| observation.reference.clone())
    } else {
        None
    }
}

/// Whether the source is the card that arrived, for an ability that sees its
/// own arrival in a graveyard from anywhere. A permanent that dies leaves
/// last known information behind, so the observation does not name the card
/// (rule 603.6c).
fn arrived_itself(
    trigger: &vizier_content_magic::TriggerDefinition,
    source: &TriggerSource,
    observation: &ObservedZoneChange,
) -> bool {
    matches!(
        trigger.from_zone,
        None | Some(AbilityZone::Hand | AbilityZone::Library)
    ) && trigger.to_zone == Some(AbilityZone::Graveyard)
        && matches!(source.reference, ObjectReference::Live(object)
            if observation.successor == Some(object))
}

pub(super) fn delayed_zone_trigger_matches(
    ability: &AbilityDefinition,
    observation: &ObservedZoneChange,
) -> Result<bool, EngineFault> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.controller_scope != vizier_content_magic::TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::Any
    {
        return Err(EngineFault::UnsupportedTriggerEffect);
    }
    Ok(zone_matches(trigger.from_zone, observation.from)
        && zone_matches(trigger.to_zone, observation.to)
        && zone_change_filter_matches(trigger.zone_change_reason, observation)
        && trigger
            .object_filter
            .as_ref()
            .is_none_or(|predicate| object_matches(observation, trigger.to_zone, predicate)))
}

fn source_reason_matches(
    filter: vizier_content_magic::ZoneChangeReasonFilter,
    activator: Option<PlayerId>,
    source: &TriggerSource,
    same: bool,
    observation: &ObservedZoneChange,
) -> bool {
    if filter == vizier_content_magic::ZoneChangeReasonFilter::WhileControllerActivatesCraft {
        craft_departure(
            activator,
            source.controller,
            source.last_known && same,
            observation.from,
            observation.to,
        )
    } else {
        zone_change_filter_matches(filter, observation)
    }
}

/// Only the departing object's own ability uses this activation window.
/// Its controller comes from the last known characteristics (603.10a).
fn craft_departure(
    activator: Option<PlayerId>,
    controller: PlayerId,
    same_departure: bool,
    from: Option<AbilityZone>,
    to: Option<AbilityZone>,
) -> bool {
    same_departure
        && activator == Some(controller)
        && from == Some(AbilityZone::Battlefield)
        && to == Some(AbilityZone::Exile)
}

fn zone_change_filter_matches(
    filter: vizier_content_magic::ZoneChangeReasonFilter,
    observation: &ObservedZoneChange,
) -> bool {
    if filter == vizier_content_magic::ZoneChangeReasonFilter::DiesOrExiled {
        // CR 700.4 defines the transition, not a creature requirement. Object
        // selectors enforce type requirements; bound references retain identity.
        return observation.from == Some(AbilityZone::Battlefield)
            && (observation.to == Some(AbilityZone::Exile)
                || observation.to == Some(AbilityZone::Graveyard));
    }
    reason_matches(filter, observation.reason)
}

fn reason_matches(
    filter: vizier_content_magic::ZoneChangeReasonFilter,
    reason: ZoneMoveReason,
) -> bool {
    match filter {
        vizier_content_magic::ZoneChangeReasonFilter::Any => true,
        vizier_content_magic::ZoneChangeReasonFilter::DiesOrExiled
        | vizier_content_magic::ZoneChangeReasonFilter::WhileControllerActivatesCraft => false,
        vizier_content_magic::ZoneChangeReasonFilter::ExploitedBySource => {
            matches!(reason, ZoneMoveReason::Exploit(_))
        }
        vizier_content_magic::ZoneChangeReasonFilter::Sacrifice => matches!(
            reason,
            ZoneMoveReason::Sacrifice | ZoneMoveReason::Exploit(_)
        ),
        vizier_content_magic::ZoneChangeReasonFilter::NotSacrifice => !matches!(
            reason,
            ZoneMoveReason::Sacrifice | ZoneMoveReason::Exploit(_)
        ),
        vizier_content_magic::ZoneChangeReasonFilter::Cycling => {
            matches!(
                reason,
                ZoneMoveReason::Discard(crate::state::DiscardCause::Cycling)
            )
        }
        vizier_content_magic::ZoneChangeReasonFilter::Discard => {
            matches!(reason, ZoneMoveReason::Discard(_))
        }
        vizier_content_magic::ZoneChangeReasonFilter::Mill
        | vizier_content_magic::ZoneChangeReasonFilter::MillByEachPlayer => {
            reason == ZoneMoveReason::Mill
        }
    }
}

fn zone_matches(expected: Option<AbilityZone>, actual: Option<AbilityZone>) -> bool {
    expected.is_none_or(|expected| expected == AbilityZone::Any || actual == Some(expected))
}

pub(super) fn zone_at(
    query: RulesQuery<'_>,
    location: crate::state::ObjectLocation,
) -> Result<AbilityZone, EngineFault> {
    let zone = query
        .active_game()
        .regions
        .get(location.region)
        .map(|region| region.kind)
        .ok_or(EngineFault::ZoneTriggerRegion)?;
    Ok(match zone {
        ZoneKind::Library => AbilityZone::Library,
        ZoneKind::Hand => AbilityZone::Hand,
        ZoneKind::Graveyard => AbilityZone::Graveyard,
        ZoneKind::Battlefield => AbilityZone::Battlefield,
        ZoneKind::Stack => AbilityZone::Stack,
        ZoneKind::Exile => AbilityZone::Exile,
        ZoneKind::Command => AbilityZone::Command,
        ZoneKind::Ante => AbilityZone::Ante,
    })
}

pub(super) fn is_spell_cast(observation: &ObservedZoneChange) -> bool {
    observation.spell && observation.to == Some(AbilityZone::Stack)
}

pub(super) fn spell_cast_matches(
    query: RulesQuery<'_>,
    ability: &AbilityDefinition,
    observation: &ObservedZoneChange,
    source_controller: vizier_core::PlayerId,
    source: &ObjectReference,
) -> Result<bool, EngineFault> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
    if !trigger.observes(TriggerEventKind::SpellCast)
        && !trigger.observes(TriggerEventKind::SpellCopied)
    {
        return Ok(false);
    }
    let game = query.active_game();
    if matches!(
        trigger.captures.as_slice(),
        [vizier_content_magic::TriggerCapture::ReplicatePayments(_)
            | vizier_content_magic::TriggerCapture::ConspirePaid]
    ) && (source != &observation.reference
        || super::super::replicate::captured_count(query, ability.id, source)? == 0)
    {
        return Ok(false);
    }
    if matches!(trigger.intervening_condition, Some(vizier_content_magic::TriggerConditionDefinition::SourceCasualtyPaid(_) | vizier_content_magic::TriggerConditionDefinition::SourceCasualtyVariablePaid))
        && (source != &observation.reference
            || !query.reference_object(source).is_some_and(|object| matches!(&object.role, ObjectRole::Spell(spell) if spell.choices.casualty_paid.is_paid())))
    {
        return Ok(false);
    }
    if trigger.captures == [vizier_content_magic::TriggerCapture::PriorSpellsCastThisTurn]
        && (source != &observation.reference
            || !ability.active_zones.zones.contains(&AbilityZone::Stack))
    {
        return Ok(false);
    }
    if source == &observation.reference && !own_payment_condition_holds(query, trigger, source) {
        return Ok(false);
    }
    let observation_matches = match trigger.observation_condition.as_ref() {
        None
        | Some(
            vizier_content_magic::TriggerObservationCondition::OnlyOnceEachTurn
            // The graveyard is read only after the caster and spell filters below.
            | vizier_content_magic::TriggerObservationCondition::SpellNameInCasterGraveyard,
        ) => true,
        Some(vizier_content_magic::TriggerObservationCondition::CausedByOpponent) => {
            caused_by_opponent(query, source_controller)
        }
        Some(
            mark @ (vizier_content_magic::TriggerObservationCondition::CardPlayed
            | vizier_content_magic::TriggerObservationCondition::CardPlayedFromExile
            | vizier_content_magic::TriggerObservationCondition::CardPlayedOutsideHand),
        ) => {
            super::super::land_play_triggers::is_card(
                query.reference_object(&observation.reference),
            ) && observation.controller.is_some_and(|player| {
                super::super::land_play_triggers::played_from(
                    query,
                    mark,
                    player,
                    observation.from_location,
                )
            })
        }
        Some(vizier_content_magic::TriggerObservationCondition::SpellCastOutsideHand) => {
            observation.from_location.is_some_and(|origin| {
                super::super::cast_origin::outside_hand(query, source_controller, origin)
            })
        }
        Some(vizier_content_magic::TriggerObservationCondition::SpellCastFromHand) => {
            observation.from_location.is_some_and(|origin| {
                !super::super::cast_origin::outside_hand(query, source_controller, origin)
            })
        }
        Some(vizier_content_magic::TriggerObservationCondition::SpellManaValueParity { odd }) => {
            query.object_reference_mana_value_is_odd(&observation.reference) == Some(*odd)
        }
        Some(vizier_content_magic::TriggerObservationCondition::SpellManaValueAtMost(maximum)) => {
            crate::game::evaluator::RuntimeQueries::object_mana_value(
                &query,
                &observation.reference,
            )
            .is_some_and(|value| value <= i64::from(*maximum))
        }
        Some(vizier_content_magic::TriggerObservationCondition::SpellManaValueAtLeast(minimum)) => {
            crate::game::evaluator::RuntimeQueries::object_mana_value(
                &query,
                &observation.reference,
            )
            .is_some_and(|value| value >= i64::from(*minimum))
        }
        // Read the graveyard only after the caster and spell filters below.
        Some(vizier_content_magic::TriggerObservationCondition::SpellCardProperty(property)) => {
            crate::game::evaluator::RuntimeQueries::object_has_card_property(
                &query,
                &observation.reference,
                *property,
            ) == Some(true)
        }
        Some(vizier_content_magic::TriggerObservationCondition::SpellTargetsPermanentTypes(types)) => {
            spell_targets::matches(
                query,
                &observation.reference,
                source_controller,
                source,
                types,
            )
        }
        Some(vizier_content_magic::TriggerObservationCondition::QualifiedSpellCastOrdinal {
            qualifier,
            ordinal,
        }) => {
            if let (Some(player), ObjectReference::Live(spell)) = (observation.controller, &observation.reference) {
                super::super::cast_origin::qualifiers(query, *spell)?.any(|actual| actual == *qualifier)
                    && game.players.get(&player).is_some_and(|state| {
                        super::spell_ordinal::observed_is_casters_ordinal(
                            state.turn_usage.qualified_spells_cast[qualifier.index()].get(),
                            *ordinal,
                        )
                    })
            } else {
                false
            }
        }
        // One pass over the players: each keeps the count of their own casts.
        Some(vizier_content_magic::TriggerObservationCondition::TurnSpellOrdinal {
            qualifier,
            ordinal,
        }) => {
            let counted = match (qualifier, &observation.reference) {
                (None, _) => true,
                (Some(qualifier), ObjectReference::Live(spell)) => {
                    super::super::cast_origin::qualifiers(query, *spell)?.any(|actual| actual == *qualifier)
                }
                (Some(_), _) => false,
            };
            counted
                && super::spell_ordinal::observed_is_ordinal(
                    game.players
                        .values()
                        .map(|state| match qualifier {
                            Some(qualifier) => {
                                state.turn_usage.qualified_spells_cast[qualifier.index()].get()
                            }
                            None => state.turn_usage.spells_cast.get(),
                        })
                        .fold(0, i64::saturating_add),
                    *ordinal,
                )
        }
        Some(vizier_content_magic::TriggerObservationCondition::SpellCastOrdinal(ordinal)) => {
            observation.controller.is_some_and(|player| {
                game.players.get(&player).is_some_and(|state| {
                    super::spell_ordinal::observed_is_casters_ordinal(
                        state.turn_usage.spells_cast.get(),
                        *ordinal,
                    )
                })
            })
        }
        Some(
            vizier_content_magic::TriggerObservationCondition::HauntedCreatureDies
            | vizier_content_magic::TriggerObservationCondition::FromSourceControllersZone
            | vizier_content_magic::TriggerObservationCondition::ToSourceControllersZone
            | vizier_content_magic::TriggerObservationCondition::CausedByOpponentToOwnZone
            | vizier_content_magic::TriggerObservationCondition::DrawOrdinal(_)
            | vizier_content_magic::TriggerObservationCondition::ExceptFirstDrawOfDrawStep
            | vizier_content_magic::TriggerObservationCondition::ManaSpentReaches(_)
            | vizier_content_magic::TriggerObservationCondition::CounterTotalReaches(_)
            | vizier_content_magic::TriggerObservationCondition::LifeLostExactly(_)
            | vizier_content_magic::TriggerObservationCondition::LeavesWithoutDying
            | vizier_content_magic::TriggerObservationCondition::OriginNotBattlefield
            | vizier_content_magic::TriggerObservationCondition::CountersBy(_)
            | vizier_content_magic::TriggerObservationCondition::Exploited
            | vizier_content_magic::TriggerObservationCondition::NotDeclaredAsAttacker
            | vizier_content_magic::TriggerObservationCondition::FirstAttackThisTurn
            | vizier_content_magic::TriggerObservationCondition::FirstForObjectThisTurn
            | vizier_content_magic::TriggerObservationCondition::FriendlyTargetOrdinal(_)
            | vizier_content_magic::TriggerObservationCondition::PermanentSet(_)
            | vizier_content_magic::TriggerObservationCondition::SourceSaddled
            | vizier_content_magic::TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(_)
            | vizier_content_magic::TriggerObservationCondition::DeclaredAttackers { .. }
            | vizier_content_magic::TriggerObservationCondition::DeclaredAttackersBeside { .. }
            | vizier_content_magic::TriggerObservationCondition::AttackGroup { .. }
            | vizier_content_magic::TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(_)
            | vizier_content_magic::TriggerObservationCondition::SourceHasKeyword(_)
            | vizier_content_magic::TriggerObservationCondition::ActsOn(_)
            | vizier_content_magic::TriggerObservationCondition::DamagedPermanent(_)
            | vizier_content_magic::TriggerObservationCondition::RecipientDamageEquals(_)
            | vizier_content_magic::TriggerObservationCondition::DamageEqualsToughness(_)
            | vizier_content_magic::TriggerObservationCondition::StackCause { .. },
        ) => false,
    };
    let controller_matches = match trigger.controller_scope {
        vizier_content_magic::TriggerControllerScope::Any => true,
        vizier_content_magic::TriggerControllerScope::SourceController => {
            observation.controller == Some(source_controller)
        }
        vizier_content_magic::TriggerControllerScope::OpponentOfSourceController => {
            observation.controller.is_some_and(|controller| {
                crate::state::players_are_opponents(game, source_controller, controller)
            })
        }
        // "Enchanted player" and "the chosen player" cast it.
        vizier_content_magic::TriggerControllerScope::AttachedController => {
            matches!(source, ObjectReference::Live(object)
            if query.attached_player(*object).is_some_and(|player| {
                observation.controller == Some(player)
            }))
        }
        vizier_content_magic::TriggerControllerScope::ChosenPlayer => {
            matches!(source, ObjectReference::Live(object)
            if query.chosen_player(*object).is_some_and(|player| {
                observation.controller == Some(player)
            }))
        }
    };
    Ok(trigger.step.is_none()
        && trigger
            .from_zone
            .is_none_or(|origin| observation.from == Some(origin))
        && trigger.to_zone.is_none()
        && match trigger.subject {
            TriggerSubject::Any => true,
            TriggerSubject::Source => &observation.reference == source,
            _ => false,
        }
        && controller_matches
        && observation_matches
        && trigger.object_filter.as_ref().is_none_or(|predicate| {
            // Spell casts observe the type line on the stack. Zone-change
            // filters keep their separate permanent requirement (700.6).
            if *predicate == TargetPredicate::Historic {
                return observation.spell
                    && observation.historic
                        == super::super::query_historic_target::HistoricStatus::Historic;
            }
            // The predicate reads the spell on the stack, with its chosen
            // face and X and the effects that apply there (rule 601.2i).
            // A computed bound is read from the source as the spell is cast.
            let bounded = super::super::query_target_bounds::read(
                query,
                predicate,
                source_controller,
                source,
                None,
                super::super::query::TargetObservation::default(),
            );
            let predicate = bounded.as_ref().unwrap_or(predicate);
            if let TargetPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Spell,
                predicate,
                inputs,
            } = predicate
            {
                return observation.spell
                    && cast_spell_predicate_holds(
                        query,
                        source_controller,
                        source,
                        &observation.reference,
                        (predicate, inputs),
                        &super::super::text_words::ability_substitutions(query, source, ability.id),
                    );
            }
            if matches!(
                predicate,
                TargetPredicate::SpellTargetingSource | TargetPredicate::StackObject(_)
            ) {
                let ObjectReference::Live(spell) = observation.reference else {
                    return false;
                };
                crate::game::query::target_matches_with_context(
                    query,
                    predicate,
                    source_controller,
                    source,
                    None,
                    &crate::state::TargetRef::Object(spell),
                    crate::game::query::TargetingContext::default(),
                )
            } else {
                let predicate = super::super::text_words::ability_predicate(
                    query, source, ability.id, predicate,
                );
                object_matches(observation, trigger.to_zone, &predicate)
            }
        })
        && (trigger.observation_condition
            != Some(vizier_content_magic::TriggerObservationCondition::SpellNameInCasterGraveyard)
            || shares_name_in_caster_graveyard(query, observation)?))
}

/// Check the spell on the stack at the end of casting, after costs. No
/// graveyard object is bound to the trigger or consulted on resolution.
fn shares_name_in_caster_graveyard(
    query: RulesQuery<'_>,
    observation: &ObservedZoneChange,
) -> Result<bool, EngineFault> {
    let caster = observation
        .controller
        .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
    let graveyard = query
        .optional_location(ZoneKind::Graveyard, Some(caster))
        .ok_or(EngineFault::ZoneTriggerRegion)?;
    let names = query
        .object_card_names(&observation.reference)
        .ok_or(EngineFault::Characteristics)?;
    if names == [None, None] {
        return Ok(false);
    }
    for &object in query.objects_in(graveyard) {
        if !super::super::land_play_triggers::is_card(query.object(object)) {
            continue;
        }
        let card = query
            .object_card_names(&ObjectReference::Live(object))
            .ok_or(EngineFault::Characteristics)?;
        if card
            .into_iter()
            .flatten()
            .any(|name| names.contains(&Some(name)))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The predicate reads only a current spell in the active game's stack.
fn cast_spell_predicate_holds(
    query: RulesQuery<'_>,
    controller: PlayerId,
    source: &ObjectReference,
    reference: &ObjectReference,
    definition: (
        &vizier_rules::ObjectPredicate,
        &[vizier_content_magic::TargetPredicateInput],
    ),
    substitutions: &[crate::state::TextWordSubstitution],
) -> bool {
    let ObjectReference::Live(spell) = reference else {
        return false;
    };
    query.stack_spell(*spell).is_some()
        && super::super::query::bound_predicate_holds(
            query,
            controller,
            Some(source),
            reference,
            definition,
            substitutions,
        )
}

pub(super) fn object_matches(
    observation: &ObservedZoneChange,
    destination: Option<AbilityZone>,
    predicate: &TargetPredicate,
) -> bool {
    match predicate {
        TargetPredicate::Any => true,
        TargetPredicate::Player
        | TargetPredicate::CreatureOrPlaneswalker
        | TargetPredicate::PlayerOrPlaneswalker
        | TargetPredicate::OpponentPlayer
        | TargetPredicate::OpponentPlayerOrPlaneswalker
        | TargetPredicate::AttackingOrBlockingCreature
        | TargetPredicate::BlockingCreature
        | TargetPredicate::BlockingCreatureControlledBy(_)
        | TargetPredicate::SameController(_)
        | TargetPredicate::SameOwner(_)
        | TargetPredicate::UpToCount { .. }
        | TargetPredicate::Related { .. }
        | TargetPredicate::BlockedAttackingCreature
        | TargetPredicate::CreatureBlockedBySource
        | TargetPredicate::CreatureBlockingOrBlockedBySource
        | TargetPredicate::DefendingPlayerCreature
        | TargetPredicate::AttackingSourceControllerCreature { .. }
        | TargetPredicate::DefendingPlayerPermanentTypes(_)
        | TargetPredicate::SnowLand
        | TargetPredicate::TappedCreature
        | TargetPredicate::TappedCreatureControlledBy(_)
        | TargetPredicate::UntappedCreatureControlledBy(_)
        | TargetPredicate::CreaturePowerAtMost(_)
        | TargetPredicate::CreaturePowerToughness { .. }
        | TargetPredicate::CreatureToughnessAtMost { .. }
        | TargetPredicate::PermanentColors(_)
        | TargetPredicate::ActivePlayerContinuousCreatureWithoutSubtypes(_)
        | TargetPredicate::NonCommanderCreature
        | TargetPredicate::FaceDownCreature
        | TargetPredicate::PermanentNotEnchanted
        | TargetPredicate::CreatureWithAttachedAura
        | TargetPredicate::PermanentTypesOtherThanAttachedObject(_)
        | TargetPredicate::PermanentWithoutKeyword { .. }
        | TargetPredicate::SpellCharacteristics { .. }
        | TargetPredicate::SpellTargetingSourceControllerPermanent { .. }
        | TargetPredicate::SpellCardTypesTargetingSourceControllerPermanent { .. }
        | TargetPredicate::SpellTargetingSource
        | TargetPredicate::ActivatedOrTriggeredAbility
        | TargetPredicate::StackObject(_)
        | TargetPredicate::ActivatedAbilityFromSourceTypes(_)
        | TargetPredicate::SourceControllerPermanentTypes(_)
        | TargetPredicate::PermanentAttachedToTypes { .. }
        | TargetPredicate::PermanentAttachedToTypesByController { .. }
        | TargetPredicate::PermanentTypesMatchingTarget { .. }
        | TargetPredicate::CreatureWithoutSharedTypesWithTarget { .. }
        | TargetPredicate::PermanentOtherThanTarget { .. }
        | TargetPredicate::PermanentTypesOtherThanTarget { .. }
        | TargetPredicate::TeamworkConditionalManaValue { .. }
        | TargetPredicate::ObjectNumericComparison(_)
        | TargetPredicate::SpellOrPermanentColors(_)
        | TargetPredicate::SpellOrPermanentColorsConditional(_)
        | TargetPredicate::SpellOrCreatureColors(_)
        | TargetPredicate::CapturedCombatDamageGraveyardSpell
        | TargetPredicate::CapturedDamageRecipientCreature
        | TargetPredicate::AnteCard
        | TargetPredicate::SourceControllerGraveyardCreatureWithMutate
        | TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype { .. }
        | TargetPredicate::SourceControllerZoneCardsWithAnySubtype { .. }
        | TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue { .. }
        | TargetPredicate::SourceControllerLibraryCardWithSourceManaValue
        | TargetPredicate::SourceControllerLibraryCreatureCardWithSourceManaValue
        | TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue { .. }
        | TargetPredicate::SourceControllerZoneCards { .. }
        | TargetPredicate::SourceControllerZoneCardsWithColors { .. }
        | TargetPredicate::TargetPlayerZoneCards { .. }
        | TargetPredicate::ZoneCards { .. }
        | TargetPredicate::WhiteEnchantmentWithoutCumulativeUpkeep
        | TargetPredicate::SpellWithSingleTarget
        | TargetPredicate::SpellWithSingleTargetAtChosenXHalfManaValue
        | TargetPredicate::PlayerAttackedThisTurn
        | TargetPredicate::PlayerHolding { .. }
        | TargetPredicate::PermanentEnteredThisTurn { .. }
        | TargetPredicate::CreatureDealtDamageThisTurn
        // Zone changes and casts evaluate this predicate before they read
        // the fixed forms.
        | TargetPredicate::ObjectMatching { .. }
        // Only an announced target takes this form.
        | TargetPredicate::KindsMatching { .. } => false,
        TargetPredicate::PermanentCharacteristics { .. } => observation.permanent_departure.matches(
            destination,
            predicate,
            &observation.card_types,
            &observation.subtypes,
        ),
        TargetPredicate::SpellSubtypes(subtypes) => {
            observation.spell
                && subtypes
                    .iter()
                    .any(|subtype| observation.subtypes.contains(subtype))
        }
        TargetPredicate::Spell => observation.spell,
        TargetPredicate::SpellNoncreature => observation.spell && !observation.creature,
        TargetPredicate::GiftConditionalSpellTypes(card_types)
        | TargetPredicate::SpellTypes(card_types) => {
            observation.spell
                && card_types
                    .iter()
                    .copied()
                    .any(|card_type| observation.card_types.contains(&card_type))
        }
        TargetPredicate::SpellColors(colors) => {
            observation.spell
                && colors
                    .iter()
                    .copied()
                    .any(|color| observation.colors.contains(color))
        }
        TargetPredicate::Permanent => observation.permanent,
        TargetPredicate::Historic => {
            observation.permanent
                && observation.historic
                    == super::super::query_historic_target::HistoricStatus::Historic
        }
        TargetPredicate::OpponentPermanentTypes(card_types)
        | TargetPredicate::PermanentTypes(card_types) => {
            observation.permanent
                && card_types
                    .iter()
                    .copied()
                    .any(|card_type| observation.card_types.contains(&card_type))
        }
        TargetPredicate::PermanentSubtypes(subtypes) => {
            observation.permanent
                && subtypes
                    .iter()
                    .any(|subtype| observation.subtypes.contains(subtype))
        }
        TargetPredicate::PermanentTypesOrSubtypes {
            card_types,
            subtypes,
        } => {
            observation.permanent
                && (card_types
                    .iter()
                    .any(|card_type| observation.card_types.contains(card_type))
                    || subtypes
                        .iter()
                        .any(|subtype| observation.subtypes.contains(subtype)))
        }
        TargetPredicate::PermanentWithoutSubtypes(subtypes) => {
            observation.permanent
                && !subtypes
                    .iter()
                    .any(|subtype| observation.subtypes.contains(subtype))
        }
        TargetPredicate::PermanentTypeColors { card_types, colors } => {
            observation.permanent
                && card_types
                    .iter()
                    .copied()
                    .all(|card_type| observation.card_types.contains(&card_type))
                && colors
                    .iter()
                    .any(|color| observation.colors.contains(*color))
        }
        TargetPredicate::SpellOrPermanent => observation.spell || observation.permanent,
    }
}

/// "When you cast this spell, if it was kicked": the cast spell holds its own
/// payments, and the trigger does not exist without them (rule 603.4).
fn own_payment_condition_holds(
    query: RulesQuery<'_>,
    trigger: &vizier_content_magic::TriggerDefinition,
    source: &ObjectReference,
) -> bool {
    use vizier_content_magic::TriggerConditionDefinition as Condition;
    let Some(object) = query.reference_object(source) else {
        return true;
    };
    let ObjectRole::Spell(spell) = &object.role else {
        return true;
    };
    let condition = trigger.intervening_condition.as_ref();
    if let Some(Condition::SourceChosenXAtLeast { minimum }) = condition {
        return spell
            .cost
            .chosen_variables
            .get(&crate::state::VariableId(0))
            .is_some_and(|x| *x >= crate::state::GameInt::from(i64::from(*minimum)));
    }
    if let Some(Condition::SourceManaSpentAtLeast { color, minimum }) = condition {
        return super::super::mana_spent::CastingMana::from_role(&object.role).spent(*color)
            >= i64::from(*minimum);
    }
    if let Some(Condition::SourceOffspringPaid(_)) = condition {
        return super::super::offspring::paid(&object.role) == crate::state::OffspringCost::Paid;
    }
    !(condition == Some(&Condition::SourceWasKicked)
        && crate::game::kicker_record::times_kicked(object) == 0
        || condition == Some(&Condition::SourceWasBargained) && !spell.choices.bargained.is_paid()
        || condition == Some(&Condition::SourceGiftPromised)
            && gift_for_role(&object.role).recipient().is_none())
}

fn payment_condition_matches(
    query: RulesQuery<'_>,
    trigger: &vizier_content_magic::TriggerDefinition,
    observation: &ObservedZoneChange,
) -> bool {
    if let Some(vizier_content_magic::TriggerConditionDefinition::SourceChosenXAtLeast { minimum }) =
        trigger.intervening_condition
        && observed_x(query, observation) < crate::state::GameInt::from(i64::from(minimum))
    {
        return false;
    }
    if let Some(vizier_content_magic::TriggerConditionDefinition::SourceManaSpentAtLeast {
        color,
        minimum,
    }) = trigger.intervening_condition
    {
        let count = observation.mana_spent.spent(color);
        if count < i64::from(minimum) {
            return false;
        }
    }
    if trigger.intervening_condition
        == Some(vizier_content_magic::TriggerConditionDefinition::SourceGiftPromised)
        && observation.gift.recipient().is_none()
    {
        return false;
    }
    if trigger.intervening_condition
        == Some(vizier_content_magic::TriggerConditionDefinition::SourceWasBargained)
        && !observation.bargained.is_paid()
    {
        return false;
    }
    if matches!(
        trigger.intervening_condition,
        Some(vizier_content_magic::TriggerConditionDefinition::SourceOffspringPaid(_))
    ) && observation.offspring != crate::state::OffspringCost::Paid
    {
        return false;
    }
    if matches!(
        trigger.intervening_condition,
        Some(vizier_content_magic::TriggerConditionDefinition::SourceWasKicked)
    ) && !matches!(observation.kicker_payment, KickerPayment::Paid(_))
    {
        return false;
    }
    true
}

#[cfg(test)]
mod reason_tests {
    use super::reason_matches;
    use crate::state::{DiscardCause, ZoneMoveReason};
    use vizier_content_magic::ZoneChangeReasonFilter;

    #[test]
    fn craft_departure_checks_player_identity_and_actual_zones() {
        use vizier_content_magic::AbilityZone::{Battlefield, Exile, Graveyard};
        use vizier_core::PlayerId;
        let a = PlayerId(1);
        let b = PlayerId(2);
        for (payer, same, from, to, expected) in [
            (Some(a), true, Battlefield, Exile, true),
            (Some(b), true, Battlefield, Exile, false),
            (None, true, Battlefield, Exile, false),
            (Some(a), false, Battlefield, Exile, false),
            (Some(a), true, Graveyard, Exile, false),
            (Some(a), true, Battlefield, Graveyard, false),
        ] {
            assert_eq!(
                super::craft_departure(payer, a, same, Some(from), Some(to)),
                expected
            );
        }
        assert!(!reason_matches(
            ZoneChangeReasonFilter::WhileControllerActivatesCraft,
            ZoneMoveReason::Ordinary,
        ));
    }

    #[test]
    fn resolving_discard_excludes_costs_and_other_movements() {
        use super::discarded_by_effect;
        assert!(discarded_by_effect(ZoneMoveReason::Discard(
            DiscardCause::Effect
        )));
        assert!(!discarded_by_effect(ZoneMoveReason::Discard(
            DiscardCause::Cost
        )));
        assert!(!discarded_by_effect(ZoneMoveReason::Discard(
            DiscardCause::Cycling
        )));
        assert!(!discarded_by_effect(ZoneMoveReason::Ordinary));
    }

    #[test]
    fn nonsacrifice_filter_accepts_ordinary_and_discard_but_not_sacrifice() {
        assert!(reason_matches(
            ZoneChangeReasonFilter::NotSacrifice,
            ZoneMoveReason::Ordinary
        ));
        assert!(reason_matches(
            ZoneChangeReasonFilter::NotSacrifice,
            ZoneMoveReason::Discard(DiscardCause::Effect)
        ));
        assert!(!reason_matches(
            ZoneChangeReasonFilter::NotSacrifice,
            ZoneMoveReason::Sacrifice
        ));
    }
}
