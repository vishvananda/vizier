//! The abilities that a permanent has as it enters (rules 603.6d and 614.12).
//!
//! An entry ability can be one that the card does not print: a static ability
//! on the battlefield gives it, such as unleash or "enters with a counter".
//! Every entry path reads its entry abilities from here. Work: one staged
//! change of one object for an entrant, and only when the pack can grant an
//! entry ability and something on the battlefield can change abilities.

use std::borrow::Cow;
use std::collections::BTreeMap;
use vizier_content_magic::{AbilityDefId, FaceDefId};
use vizier_core::{ObjectId, PlayerId};

use super::RulesQuery;
use crate::game::EngineFault;
use crate::state::{
    CardSubstrate, CopyState, CounterKindId, GameInt, MagicEventKind, ObjectRole, ObjectState,
    ZoneChangeRequest,
};

impl RulesQuery<'_> {
    /// The entry abilities of a card that moves as `controller`'s permanent,
    /// whose own abilities are `own`.
    pub(in crate::game) fn entering_abilities<'a>(
        &self,
        object: ObjectId,
        controller: PlayerId,
        copy: Option<&CopyState>,
        face: Option<FaceDefId>,
        own: Cow<'a, [AbilityDefId]>,
    ) -> Result<Cow<'a, [AbilityDefId]>, EngineFault> {
        if !self.may_change_entry_abilities(&own)? {
            return Ok(own);
        }
        let request = self.entry_request(object, controller, copy, face);
        self.with_prospective_entry(&request, |preview, id| {
            preview.held_as_it_enters(id, own.into_owned())
        })
        .map(Cow::Owned)
    }

    /// As `entering_abilities`, for a move that is planned already.
    pub(in crate::game) fn entering_abilities_of_move(
        &self,
        movement: &ZoneChangeRequest,
        own: Vec<AbilityDefId>,
    ) -> Result<Vec<AbilityDefId>, EngineFault> {
        if !self.may_change_entry_abilities(&own)? {
            return Ok(own);
        }
        self.with_prospective_entry(movement, |preview, id| preview.held_as_it_enters(id, own))
    }

    /// As `entering_abilities`, for a permanent that is created.
    pub(in crate::game) fn entering_abilities_of_creation(
        &self,
        planned: &ObjectState,
        own: Vec<AbilityDefId>,
    ) -> Result<Vec<AbilityDefId>, EngineFault> {
        if !self.may_change_entry_abilities(&own)? {
            return Ok(own);
        }
        self.with_prospective_created_permanent(planned, |preview, id| {
            preview.held_as_it_enters(id, own)
        })
    }

    /// The entry abilities of a melded permanent, read after its two
    /// components leave exile.
    pub(in crate::game) fn entering_abilities_of_meld(
        &self,
        join: &crate::state::MeldJoinPlan,
        own: Vec<AbilityDefId>,
    ) -> Result<Vec<AbilityDefId>, EngineFault> {
        if !self.may_change_entry_abilities(&own)? {
            return Ok(own);
        }
        let MagicEventKind::ObjectCreated { object, .. } = &join.creation else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        let id = object.id;
        self.with_staged_changes(
            &crate::state::RulesSource::Rule(RULE),
            crate::state::CauseRef::Rule(RULE),
            &[
                MagicEventKind::ZoneChanged(join.retirement.clone()),
                join.creation.clone(),
            ],
            |preview| preview.held_as_it_enters(id, own),
        )
    }

    /// Give each created permanent of `events` the entry counters of the
    /// abilities that it gains (rules 122.6a and 614.12). The counters of
    /// its own abilities are there already. The permanents of one creation
    /// are alike, so the first one answers for all.
    pub(in crate::game) fn add_gained_entry_counters(
        &self,
        events: &mut [MagicEventKind],
    ) -> Result<(), EngineFault> {
        if !self.pack.grants_entry_abilities() {
            return Ok(());
        }
        let mut gained = None;
        for event in events {
            let MagicEventKind::ObjectCreated { object, .. } = event else {
                continue;
            };
            let ObjectRole::Permanent(permanent) = &object.role else {
                continue;
            };
            let controller = permanent.base_controller;
            if gained.is_none() {
                gained = Some(self.gained_entry_counters(object, controller)?);
            }
            for (kind, amount) in gained.iter().flatten() {
                let held = object.counters.entry(*kind).or_insert(GameInt::ZERO);
                *held = held
                    .checked_add(*amount)
                    .map_err(|_| EngineFault::ProgramEvaluation)?;
            }
            object.keyword_counter_stamps = crate::state::keyword_counter_stamps::initial(
                &object.counters,
                object.entered_location_at,
            );
        }
        Ok(())
    }

    fn gained_entry_counters(
        &self,
        planned: &ObjectState,
        controller: PlayerId,
    ) -> Result<BTreeMap<CounterKindId, GameInt>, EngineFault> {
        let card = planned
            .representation
            .card_like()
            .ok_or(EngineFault::Characteristics)?;
        let own = if let Some(copy) = &card.copy {
            copy.copiable.abilities.to_vec()
        } else if let CardSubstrate::Token { definition, .. } = &card.substrate {
            self.pack
                .catalog()
                .token(*definition)
                .ok_or(EngineFault::AbilityDefinition)?
                .abilities
                .clone()
        } else {
            return Ok(BTreeMap::new());
        };
        let mut gained = self.entering_abilities_of_creation(planned, own.clone())?;
        for id in own {
            if let Some(index) = gained.iter().position(|held| *held == id) {
                gained.remove(index);
            }
        }
        if gained.is_empty() {
            return Ok(BTreeMap::new());
        }
        self.entry_counters_for_abilities(&gained, None, None, controller, Some(planned.id))
    }

    fn may_change_entry_abilities(&self, own: &[AbilityDefId]) -> Result<bool, EngineFault> {
        // Humility and the like take an entry ability away (rule 613.1f).
        if self.entry_abilities_may_be_lost()? {
            return Ok(true);
        }
        if !self.pack.grants_entry_abilities() {
            return Ok(false);
        }
        Ok(self.effects().next().is_some()
            || own.iter().any(|id| {
                self.pack
                    .catalog()
                    .ability(*id)
                    .is_some_and(|ability| !ability.static_contributions.is_empty())
            })
            || !self
                .state
                .has_no_static_characteristic_sources(
                    self.address().game,
                    self.pack.catalog(),
                    self.characteristic_rules,
                )
                .map_err(|_| EngineFault::Characteristics)?)
    }

    /// Whether a static ability on the battlefield takes abilities away.
    pub(in crate::game) fn entry_abilities_may_be_lost(&self) -> Result<bool, EngineFault> {
        Ok(!self
            .state
            .static_ability_removal_sources(
                self.address().game,
                self.pack.catalog(),
                self.characteristic_rules,
            )
            .map_err(|_| EngineFault::Characteristics)?
            .is_empty())
    }

    /// `own` without the abilities that `entrant` lost, and one
    /// entry for each instance of a replacement ability that it gained:
    /// each instance applies by itself (rules 113.2c and 614.1c).
    pub(in crate::game) fn held_as_it_enters(
        &self,
        entrant: ObjectId,
        own: Vec<AbilityDefId>,
    ) -> Result<Vec<AbilityDefId>, EngineFault> {
        let current = self
            .current_characteristics_shared(entrant)
            .map_err(|_| EngineFault::Characteristics)?;
        let replaces = |id: &AbilityDefId| {
            self.pack
                .catalog()
                .ability(*id)
                .is_some_and(|ability| ability.programs.replacement.is_some())
        };
        let mut entering = own;
        let lost = self.entry_abilities_may_be_lost()?;
        entering.retain(|id| !(lost || replaces(id)) || current.abilities.contains(id));
        let gained: std::collections::BTreeSet<_> =
            current.abilities.iter().copied().filter(replaces).collect();
        for id in gained {
            let instances = self
                .ability_instance_count(entrant, id, &current.abilities)
                .map_err(|_| EngineFault::Characteristics)?;
            let held = entering.iter().filter(|held| **held == id).count();
            entering.extend(std::iter::repeat_n(id, instances.saturating_sub(held)));
        }
        Ok(entering)
    }
}

const RULE: crate::state::RuleTag = crate::state::RuleTag(614_012);
