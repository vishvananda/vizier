//! How many instances of an ability a permanent brings to a zone change (rules
//! 113.2c and 603.2). Layers list a statically granted ability once, so the
//! number comes from the grants: before the event for an ability that looks
//! back (rule 603.10a), after it for any other (rule 603.6a).

use std::collections::{BTreeMap, BTreeSet};

use super::super::EngineFault;
use super::super::observation::{self, TriggerSource};
use crate::game::{query::RulesQuery, trigger_once_each_turn};
use crate::state::{ObjectLocation, ObjectReference, ObjectRole, ZoneChangeBatch};
use vizier_content_magic::{AbilityDefId, AbilityDefinition, AbilityZone, TriggerEventKind};
use vizier_core::{ObjectId, PlayerId};

/// The permanents just before some of them left, with the abilities that look
/// back. This value lives only while staging the committed zone batch.
#[derive(Default)]
pub(in crate::game) struct Before {
    permanents: BTreeMap<ObjectId, Permanent>,
}

struct Permanent {
    controller: Option<PlayerId>,
    /// Each definition once, in layer order, with its number of instances.
    abilities: Vec<(AbilityDefId, usize)>,
}

fn looks_back(ability: &AbilityDefinition) -> bool {
    ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.observes(TriggerEventKind::ZoneChange)
            && trigger.from_zone == Some(AbilityZone::Battlefield)
            && trigger.to_zone != Some(AbilityZone::Battlefield)
    })
}

impl Before {
    /// The work is linear in the permanents and in their abilities.
    pub(super) fn snapshot(
        query: RulesQuery<'_>,
        battlefield: ObjectLocation,
    ) -> Result<Self, EngineFault> {
        let mut result = Self::default();
        let static_free = query.has_static_free_battlefield();
        for &object in query.battlefield_ability_sources(battlefield) {
            let Some(state) = query.object(object) else {
                continue;
            };
            let ObjectRole::Permanent(permanent) = &state.role else {
                continue;
            };
            if permanent.phased_out {
                continue;
            }
            if static_free && let Some((face, _)) = query.plain_static_free_face(object) {
                let mut counted = BTreeSet::new();
                let mut abilities = Vec::new();
                for ability in face
                    .abilities
                    .iter()
                    .filter_map(|id| query.pack.catalog().ability(*id))
                    .filter(|ability| {
                        looks_back(ability)
                            && !trigger_once_each_turn::observes_departure(ability)
                            && !observation::waits_in_graveyard(ability)
                    })
                {
                    if !counted.insert(ability.id) {
                        continue;
                    }
                    let count = if trigger_once_each_turn::uses_limit(ability) {
                        trigger_once_each_turn::unused_origins(query, object, ability.id)?.len()
                    } else {
                        face.abilities
                            .iter()
                            .filter(|&&id| id == ability.id)
                            .count()
                    };
                    abilities.push((ability.id, count));
                }
                if !abilities.is_empty() {
                    result.permanents.insert(
                        object,
                        Permanent {
                            controller: Some(permanent.base_controller),
                            abilities,
                        },
                    );
                }
                continue;
            }
            let current = query
                .current_characteristics_shared(object)
                .map_err(|_| EngineFault::Characteristics)?;
            let mut counted = BTreeSet::new();
            let mut abilities = Vec::new();
            for ability in current
                .abilities
                .iter()
                .filter_map(|id| query.pack.catalog().ability(*id))
                .filter(|ability| {
                    looks_back(ability)
                        && !trigger_once_each_turn::observes_departure(ability)
                        && !observation::waits_in_graveyard(ability)
                })
            {
                if !counted.insert(ability.id) {
                    continue;
                }
                let count = if trigger_once_each_turn::uses_limit(ability) {
                    trigger_once_each_turn::unused_origins(query, object, ability.id)?.len()
                } else {
                    query
                        .ability_instance_count(object, ability.id, &current.abilities)
                        .map_err(|_| EngineFault::Characteristics)?
                };
                abilities.push((ability.id, count));
            }
            result.permanents.insert(
                object,
                Permanent {
                    controller: current.controller,
                    abilities,
                },
            );
        }
        Ok(result)
    }

    /// The sources that observe this event.
    pub(in crate::game::triggers) fn sources(
        &self,
        query: RulesQuery<'_>,
        batch: &ZoneChangeBatch,
    ) -> Result<Vec<TriggerSource>, EngineFault> {
        let mut sources = observation::trigger_sources(query, batch)?;
        self.restore(query, batch, &mut sources)?;
        Ok(sources)
    }

    /// A permanent that stays still has, for this event, an ability whose grant
    /// left with it (rule 603.10a).
    fn restore(
        &self,
        query: RulesQuery<'_>,
        batch: &ZoneChangeBatch,
        sources: &mut Vec<TriggerSource>,
    ) -> Result<(), EngineFault> {
        if self.permanents.is_empty() || batch.game != query.address().game {
            return Ok(());
        }
        let departed: BTreeSet<ObjectId> = batch
            .transitions
            .iter()
            .map(|transition| transition.old_object)
            .collect();
        let listed: BTreeMap<ObjectId, usize> = sources
            .iter()
            .enumerate()
            .filter(|(_, source)| {
                !source.stack_source && matches!(source.reference, ObjectReference::Live(_))
            })
            .map(|(index, source)| (source.old_object, index))
            .collect();
        for (&object, permanent) in &self.permanents {
            if departed.contains(&object) || query.object(object).is_none() {
                continue;
            }
            let index = listed.get(&object).copied();
            let present: BTreeSet<AbilityDefId> = index
                .map(|index| sources[index].abilities.iter().copied().collect())
                .unwrap_or_default();
            let mut lost = permanent
                .abilities
                .iter()
                .filter(|(ability, count)| *count > 0 && !present.contains(ability))
                .map(|(ability, _)| *ability)
                .peekable();
            if lost.peek().is_none() {
                continue;
            }
            match index {
                Some(index) => sources[index].abilities.extend(lost),
                None => sources.push(TriggerSource {
                    address: query.address(),
                    reference: ObjectReference::Live(object),
                    old_object: object,
                    abilities: lost.collect(),
                    controller: permanent.controller.ok_or(EngineFault::CreatureOwner)?,
                    last_known: false,
                    stack_source: false,
                }),
            }
        }
        Ok(())
    }

    /// The instances of `ability` that `source` brings to this event. `None`
    /// means that the source is not a permanent, and that each listed ability is
    /// one instance. Visit a counted definition once.
    pub(in crate::game::triggers) fn instances(
        &self,
        query: RulesQuery<'_>,
        source: &TriggerSource,
        ability: &AbilityDefinition,
    ) -> Result<Option<usize>, EngineFault> {
        let limited = trigger_once_each_turn::uses_limit(ability);
        if looks_back(ability)
            && let Some(permanent) = self.permanents.get(&source.old_object)
        {
            let before = permanent
                .abilities
                .iter()
                .find(|(id, _)| *id == ability.id)
                .map_or(0, |(_, count)| *count);
            // A surviving source counts its limited instances when it spends them.
            return Ok(Some(
                if limited && matches!(source.reference, ObjectReference::Live(_)) {
                    before.min(1)
                } else {
                    before
                },
            ));
        }
        let ObjectReference::Live(object) = source.reference else {
            return Ok(None);
        };
        if source.stack_source
            || !matches!(
                query.object(object).map(|state| &state.role),
                Some(ObjectRole::Permanent(_))
            )
        {
            return Ok(None);
        }
        if limited {
            return Ok(Some(1));
        }
        query
            .ability_instance_count(object, ability.id, &source.abilities)
            .map(Some)
            .map_err(|_| EngineFault::Characteristics)
    }
}
