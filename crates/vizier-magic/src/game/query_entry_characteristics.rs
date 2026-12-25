//! Rule 614.12 applies existing continuous effects to the prospective permanent.
use vizier_content_magic::{AbilityDefId, FaceDefId, TypeLine};
use vizier_core::{ObjectId, PlayerId};

use super::RulesQuery;
use crate::game::EngineFault;
use crate::state::{
    CauseRef, CopyState, CurrentCharacteristics, MagicEventKind, ObjectProvenance, ObjectState,
    RegionPlacement, RuleTag, RulesSource, ZoneChangeBatch, ZoneChangeContext, ZoneChangeRequest,
    ZoneKind, propose_zone_changes,
};

const RULE: RuleTag = RuleTag(614_012);

impl RulesQuery<'_> {
    pub(in crate::game) fn land_entry_abilities(
        &self,
        object: ObjectId,
        controller: PlayerId,
        face: Option<FaceDefId>,
    ) -> Result<Vec<AbilityDefId>, EngineFault> {
        if let Some(abilities) = self.hidden_entrant_abilities(object, face)? {
            return Ok(abilities);
        }
        // A plain entry can use its copiable abilities directly. Stage the
        // proposed entrant when an existing effect could change them.
        if self.effects().next().is_some()
            || !self
                .state
                .has_no_static_characteristic_sources(
                    self.address().game,
                    self.pack.catalog(),
                    self.characteristic_rules,
                )
                .map_err(|_| EngineFault::Characteristics)?
        {
            return self
                .prospective_permanent(object, controller, None, face)
                .map(|characteristics| characteristics.abilities.into_vec());
        }
        let entrant = self.object(object).ok_or(EngineFault::Characteristics)?;
        let mut abilities = if let Some(face) = face {
            self.pack
                .catalog()
                .face(face)
                .map(|face| face.abilities.clone())
                .ok_or(EngineFault::Characteristics)?
        } else {
            crate::state::copiable_ability_ids(
                entrant,
                self.pack.catalog(),
                self.characteristic_rules,
            )
            .map_err(|_| EngineFault::Characteristics)?
            .into_owned()
        };
        // What the card has perpetually gained applies to its own entry.
        abilities.extend(crate::state::perpetual::granted_abilities(
            &entrant.designations,
        ));
        Ok(abilities)
    }

    /// A card exiled face down is played face up (rule 406.3), so the land
    /// has what its card prints. `None` for any other entrant.
    fn hidden_entrant_abilities(
        &self,
        object: ObjectId,
        face: Option<FaceDefId>,
    ) -> Result<Option<Vec<AbilityDefId>>, EngineFault> {
        let entrant = self.object(object).ok_or(EngineFault::Characteristics)?;
        let Some(card) = entrant
            .representation
            .card_like()
            .filter(|card| card.face.face_down.is_some())
        else {
            return Ok(None);
        };
        let printed = self.pack.abilities_of_face(face.unwrap_or(card.face.face));
        Ok(Some(
            printed
                .into_iter()
                .map(|ability| ability.id)
                .chain(crate::state::perpetual::granted_abilities(
                    &entrant.designations,
                ))
                .collect(),
        ))
    }

    pub(in crate::game) fn prospective_permanent_types(
        &self,
        object: ObjectId,
        controller: PlayerId,
        copy: Option<&CopyState>,
        face: Option<FaceDefId>,
    ) -> Result<TypeLine, EngineFault> {
        self.prospective_permanent(object, controller, copy, face)
            .map(|characteristics| characteristics.type_line)
    }

    /// Read the entrant as it would exist on the battlefield (rule 614.12).
    pub(in crate::game) fn with_entrant<T>(
        &self,
        controller: PlayerId,
        entrant: crate::game::entry_restriction::Entrant<'_>,
        read: impl FnOnce(RulesQuery<'_>, ObjectId) -> Result<T, EngineFault>,
    ) -> Result<T, EngineFault> {
        match entrant {
            crate::game::entry_restriction::Entrant::Move { object, copy, face } => self
                .with_prospective_entry(&self.entry_request(object, controller, copy, face), read),
            crate::game::entry_restriction::Entrant::Created(planned) => {
                self.with_prospective_created_permanent(planned, read)
            }
            crate::game::entry_restriction::Entrant::Melded {
                retirement,
                planned,
            } => self.with_staged_changes(
                &RulesSource::Rule(RULE),
                CauseRef::Rule(RULE),
                &[MagicEventKind::ZoneChanged(retirement.clone())],
                |preview| preview.with_prospective_created_permanent(planned, read),
            ),
        }
    }

    fn entry_request(
        &self,
        object: ObjectId,
        controller: PlayerId,
        copy: Option<&CopyState>,
        face: Option<FaceDefId>,
    ) -> ZoneChangeRequest {
        let mut request = ZoneChangeRequest::move_to(
            object,
            self.address().game,
            self.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            crate::game::actions::permanent(controller, self.next_timestamp(), false),
        );
        if let Some(copy) = copy {
            request = request.with_copy_state(copy.clone());
        }
        if let Some(face) = face {
            request = request.with_face(face);
        }
        request
    }

    pub(in crate::game) fn with_prospective_created_permanent<T>(
        &self,
        planned: &ObjectState,
        read: impl FnOnce(RulesQuery<'_>, ObjectId) -> Result<T, EngineFault>,
    ) -> Result<T, EngineFault> {
        if let Some(from) = self.moving_card(planned) {
            return self.with_planned_entry(from, planned, read);
        }
        let mut object = planned.clone();
        // Other uncommitted entrants may reserve earlier IDs. This preview
        // evaluates one entrant on its own against the current battlefield.
        let id = self
            .state
            .objects()
            .next_ids_with_limit(1, crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
            .map_err(|_| EngineFault::Arena)?[0];
        object.id = id;
        object.provenance = ObjectProvenance::created(id, self.state.next_event);
        self.with_staged_changes(
            &RulesSource::Rule(RULE),
            CauseRef::Rule(RULE),
            &[MagicEventKind::ObjectCreated {
                object: Box::new(object),
                placement: RegionPlacement::Top,
            }],
            |preview| read(preview, id),
        )
    }

    /// The object that `planned` is now, when a card or a resolving spell
    /// becomes the permanent. A new token has no earlier object.
    fn moving_card(&self, planned: &ObjectState) -> Option<ObjectId> {
        let mut objects = planned
            .representation
            .card_like()?
            .components()
            .iter()
            .map(|component| self.state.components.get(*component)?.current_object);
        let first = objects.next()??;
        objects.all(|object| object == Some(first)).then_some(first)
    }

    /// Move the card in the preview and give the arrival its planned state.
    fn with_planned_entry<T>(
        &self,
        from: ObjectId,
        planned: &ObjectState,
        read: impl FnOnce(RulesQuery<'_>, ObjectId) -> Result<T, EngineFault>,
    ) -> Result<T, EngineFault> {
        let mut batch = self.proposed_move(&ZoneChangeRequest::move_to(
            from,
            self.address().game,
            self.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            planned.role.clone(),
        ))?;
        let arrival = &mut batch
            .transitions
            .first_mut()
            .and_then(|transition| transition.successors.first_mut())
            .ok_or(EngineFault::ZoneChange)?
            .object;
        let (id, provenance) = (arrival.id, arrival.provenance.clone());
        *arrival = planned.clone();
        arrival.id = id;
        arrival.provenance = provenance;
        self.with_staged_changes(
            &RulesSource::Rule(RULE),
            CauseRef::Rule(RULE),
            &[MagicEventKind::ZoneChanged(batch)],
            |preview| read(preview, id),
        )
    }

    fn prospective_permanent(
        &self,
        object: ObjectId,
        controller: PlayerId,
        copy: Option<&CopyState>,
        face: Option<FaceDefId>,
    ) -> Result<CurrentCharacteristics, EngineFault> {
        let request = self.entry_request(object, controller, copy, face);
        self.with_prospective_entry(&request, |preview, id| {
            preview
                .current_characteristics(id)
                .map_err(|_| EngineFault::Characteristics)
        })
    }

    /// The transition that one move would make, without its replacements.
    pub(in crate::game) fn proposed_move(
        &self,
        request: &ZoneChangeRequest,
    ) -> Result<ZoneChangeBatch, EngineFault> {
        propose_zone_changes(
            self.state,
            &ZoneChangeContext {
                catalog: self.pack.catalog(),
                characteristic_rules: self.characteristic_rules,
            },
            std::slice::from_ref(request),
        )
        .map_err(|_| EngineFault::ZoneChange)
    }

    fn with_prospective_entry<T>(
        &self,
        request: &ZoneChangeRequest,
        read: impl FnOnce(RulesQuery<'_>, ObjectId) -> Result<T, EngineFault>,
    ) -> Result<T, EngineFault> {
        let batch = self.proposed_move(request)?;
        let successor = batch
            .transitions
            .first()
            .and_then(|transition| transition.successors.first())
            .ok_or(EngineFault::ZoneChange)?
            .object
            .id;
        // Stage one ordinary move on a disposable state. Do not run entry
        // replacements recursively or observe the proposed move as a trigger.
        self.with_staged_changes(
            &RulesSource::Rule(RULE),
            CauseRef::Rule(RULE),
            &[MagicEventKind::ZoneChanged(batch)],
            |preview| read(preview, successor),
        )
    }

    fn should_preview_riot(&self, base: &[AbilityDefId]) -> Result<bool, EngineFault> {
        if !self.pack.has_riot() {
            return Ok(false);
        }
        Ok(self.effects().next().is_some()
            || base.iter().any(|id| {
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

    /// Count the separate as-enters abilities, not just unique definition IDs.
    /// Multiple existing permanents may grant the same Riot definition.
    fn riot_instances_of(&self, entrant: ObjectId) -> Result<u32, EngineFault> {
        let current = self
            .current_characteristics_shared(entrant)
            .map_err(|_| EngineFault::Characteristics)?;
        let definitions: std::collections::BTreeSet<_> = current
            .abilities
            .iter()
            .copied()
            .filter(|id| self.pack.is_riot_ability(*id))
            .collect();
        let mut total = 0u32;
        for id in definitions {
            let instances = self
                .ability_instance_count(entrant, id, &current.abilities)
                .map_err(|_| EngineFault::Characteristics)?;
            total = total
                .checked_add(u32::try_from(instances).map_err(|_| EngineFault::ProgramEvaluation)?)
                .ok_or(EngineFault::ProgramEvaluation)?;
        }
        Ok(total)
    }

    /// Query the combined meld result after staging its real component retirements.
    pub(in crate::game) fn riot_instances_for_meld_join(
        &self,
        join: &crate::state::MeldJoinPlan,
    ) -> Result<u32, EngineFault> {
        if !self.pack.has_riot() {
            return Ok(0);
        }
        let MagicEventKind::ObjectCreated { object, .. } = &join.creation else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        let id = object.id;
        self.with_staged_changes(
            &RulesSource::Rule(RULE),
            CauseRef::Rule(RULE),
            &[
                MagicEventKind::ZoneChanged(join.retirement.clone()),
                join.creation.clone(),
            ],
            |preview| preview.riot_instances_of(id),
        )
    }

    pub(in crate::game) fn riot_instances_for_entry_move(
        &self,
        movement: &ZoneChangeRequest,
        base: &[AbilityDefId],
    ) -> Result<u32, EngineFault> {
        if !self.should_preview_riot(base)? {
            return Ok(self.pack.riot_instances(base));
        }
        self.with_prospective_entry(movement, |preview, id| preview.riot_instances_of(id))
    }

    pub(in crate::game) fn riot_instances_for_entry_creation(
        &self,
        planned: &ObjectState,
        base: &[AbilityDefId],
    ) -> Result<u32, EngineFault> {
        if !self.should_preview_riot(base)? {
            return Ok(self.pack.riot_instances(base));
        }
        self.with_prospective_created_permanent(planned, |preview, id| {
            preview.riot_instances_of(id)
        })
    }
}
