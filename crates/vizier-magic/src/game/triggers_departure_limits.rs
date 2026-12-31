//! A one-use departure trigger observes abilities as they existed before the move.

use super::observation::{self, ObservedZoneChange, TriggerSource};
use super::{EngineFault, ObservedTrigger};
use crate::game::trigger_rule::{Cause, Rules};
use crate::game::{query::RulesQuery, query_environment::RulesEnvironment, trigger_once_each_turn};
use crate::state::{
    MagicEventKind, MagicState, ObjectReference, ObjectRole, TypedValue, ZoneChangeBatch, ZoneKind,
};
use vizier_content_magic::{AbilityDefId, AbilityZone};
use vizier_core::EventSeq;

#[path = "triggers_instances.rs"]
pub(super) mod instances;

/// The pre-event ability occurrences and their remaining allowances. This
/// value lives only while staging the committed zone batch.
#[derive(Default)]
pub(in crate::game) struct DepartureLimits {
    candidates: Vec<Candidate>,
    /// The rules about how often abilities trigger, as the event began.
    pub(super) trigger_rules: Option<crate::game::trigger_rule::Departing>,
    /// The instances of abilities that look back, as the event began.
    pub(super) before: instances::Before,
}

struct Candidate {
    source: TriggerSource,
    ability: AbilityDefId,
    origins: Vec<trigger_once_each_turn::AbilityOrigin>,
}

impl DepartureLimits {
    pub(in crate::game) fn snapshot(
        state: &MagicState,
        queries: RulesEnvironment<'_>,
        batch: &ZoneChangeBatch,
    ) -> Result<Self, EngineFault> {
        let mut result = Self {
            trigger_rules: crate::game::trigger_rule::Departing::snapshot(state, queries, batch)?,
            ..Self::default()
        };
        let Some(context) = state.active_or_enclosing_flow(batch.game) else {
            return Ok(result);
        };
        let query = queries
            .for_flow(state, context.address())
            .map_err(|_| EngineFault::ZoneTriggerRegion)?;
        let Some(battlefield) = query.optional_location(ZoneKind::Battlefield, None) else {
            return Ok(result);
        };
        if !batch
            .transitions
            .iter()
            .any(|change| change.from.location == battlefield)
        {
            return Ok(result);
        }
        result.before = instances::Before::snapshot(query, battlefield)?;
        if !queries.pack.has_limited_departure_observers() {
            return Ok(result);
        }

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
            let (controller, live_abilities);
            let ability_ids: &[AbilityDefId] =
                if static_free && let Some((face, _)) = query.plain_static_free_face(object) {
                    if !face.abilities.iter().any(|id| {
                        query
                            .pack
                            .catalog()
                            .ability(*id)
                            .is_some_and(trigger_once_each_turn::observes_departure)
                    }) {
                        continue;
                    }
                    controller = Some(permanent.base_controller);
                    &face.abilities
                } else {
                    live_abilities = query
                        .current_characteristics_shared(object)
                        .map_err(|_| EngineFault::Characteristics)?;
                    controller = live_abilities.controller;
                    &live_abilities.abilities
                };
            for ability in ability_ids
                .iter()
                .filter_map(|id| query.pack.catalog().ability(*id))
                .filter(|ability| trigger_once_each_turn::observes_departure(ability))
            {
                let origins = trigger_once_each_turn::unused_origins(query, object, ability.id)?;
                if !origins.is_empty() {
                    let reference = batch
                        .transitions
                        .iter()
                        .find(|change| change.old_object == object)
                        .map_or(ObjectReference::Live(object), |change| {
                            ObjectReference::LastKnown(change.last_known.id)
                        });
                    result.candidates.push(Candidate {
                        source: TriggerSource {
                            address: query.address(),
                            last_known: matches!(reference, ObjectReference::LastKnown(_)),
                            reference: reference.clone(),
                            old_object: object,
                            abilities: Vec::new(),
                            controller: controller.ok_or(EngineFault::CreatureOwner)?,
                            stack_source: false,
                        },
                        ability: ability.id,
                        origins,
                    });
                }
            }
        }
        Ok(result)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.candidates.is_empty()
    }

    pub(super) fn collect(
        &mut self,
        query: RulesQuery<'_>,
        (rules, causes): (&Rules, &[Cause]),
        observed: &ObservedZoneChange,
        caused_by: EventSeq,
        output: &mut Vec<ObservedTrigger>,
        designations: &mut Vec<MagicEventKind>,
    ) -> Result<(), EngineFault> {
        if observed.from != Some(AbilityZone::Battlefield) {
            return Ok(());
        }
        for entry in &mut self.candidates {
            if entry.origins.is_empty() || entry.source.address != query.address() {
                continue;
            }
            let ability = query
                .pack
                .catalog()
                .ability(entry.ability)
                .ok_or(EngineFault::AbilityDefinition)?;
            if !observation::trigger_matches(query, &entry.source, ability, observed)? {
                continue;
            }
            // A prohibited trigger does not spend a limit, and no rule adds an
            // instance beyond one.
            if rules.instances(query, &entry.source.reference, ability, causes) == 0
                || !trigger_once_each_turn::event_holds(
                    query,
                    &entry.source.reference,
                    entry.source.controller,
                    ability,
                )?
            {
                continue;
            }
            let origins = std::mem::take(&mut entry.origins);
            let count = origins.len();
            // Pre-event instances can trigger even if they disappear. Only
            // surviving instances can spend a persistent allowance.
            if let ObjectReference::Live(source) = entry.source.reference {
                let current =
                    trigger_once_each_turn::ability_origins(query, source, entry.ability)?;
                trigger_once_each_turn::spend(
                    query,
                    source,
                    entry.ability,
                    origins
                        .into_iter()
                        .filter(|origin| current.contains(origin)),
                    designations,
                )?;
            }
            output.extend(std::iter::repeat_n(
                ObservedTrigger {
                    address: entry.source.address,
                    ability: ability.clone(),
                    source: entry.source.reference.clone(),
                    controller: entry.source.controller,
                    caused_by,
                    captured: if super::zone::grouped::observes(ability) {
                        Vec::new()
                    } else {
                        vec![TypedValue::Object(observed.reference.clone())]
                    },
                },
                count,
            ));
        }
        Ok(())
    }
}
