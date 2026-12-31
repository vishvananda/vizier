//! Persistent player-owned dungeon visits and completion history.
use super::dungeon::DungeonVisit;
use super::{
    EventApplyError, GameInstanceId, MagicState, ObjectRole, StateValidationError, ZoneKind,
};
use vizier_content_magic::{CardDefId, DefinitionCatalog};
use vizier_core::PlayerId;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DungeonProgress {
    pub visit: Option<DungeonVisit>,
    /// Completed definitions in completion order, including repeated visits.
    pub completed: Vec<CardDefId>,
}

pub(super) fn apply(
    state: &mut MagicState,
    game: GameInstanceId,
    player: PlayerId,
    before: &DungeonProgress,
    after: &DungeonProgress,
) -> Result<(), EventApplyError> {
    let instance = state
        .instances
        .get(game)
        .ok_or(EventApplyError::UnknownGame)?;
    if !instance.players.contains_key(&player)
        || instance.dungeons.get(&player).cloned().unwrap_or_default() != *before
        || !valid_history_change(
            before,
            after,
            !matches!(
                instance.players[&player].participation,
                super::PlayerParticipation::Playing
            ),
        )
    {
        return Err(EventApplyError::Precondition);
    }
    if let Some(visit) = after.visit {
        validate_visit(state, game, player, visit).map_err(|_| EventApplyError::Precondition)?;
        if let Some(old) = before.visit
            && (old.source() != visit.source() || old.definition() != visit.definition())
        {
            return Err(EventApplyError::Precondition);
        }
    }
    let instance = state
        .instances
        .get_mut(game)
        .ok_or(EventApplyError::UnknownGame)?;
    if *after == DungeonProgress::default() {
        instance.dungeons.remove(&player);
    } else {
        instance.dungeons.insert(player, after.clone());
    }
    Ok(())
}

fn valid_history_change(before: &DungeonProgress, after: &DungeonProgress, departed: bool) -> bool {
    if before.completed == after.completed {
        return departed || !(before.visit.is_some() && after.visit.is_none());
    }
    let Some(visit) = before.visit else {
        return false;
    };
    after.visit.is_none()
        && after.completed.len() == before.completed.len() + 1
        && after.completed.starts_with(&before.completed)
        && after.completed.last() == Some(&visit.definition())
}

fn validate_visit(
    state: &MagicState,
    game: GameInstanceId,
    player: PlayerId,
    visit: DungeonVisit,
) -> Result<(), StateValidationError> {
    let object = state
        .objects()
        .get(visit.source())
        .ok_or(StateValidationError::InvalidObjectShape)?;
    let instance = state
        .instances
        .get(game)
        .ok_or(StateValidationError::InvalidObjectShape)?;
    let region = instance
        .regions
        .get(object.location.region)
        .ok_or(StateValidationError::InvalidObjectShape)?;
    let card = object
        .representation
        .card_like()
        .ok_or(StateValidationError::InvalidObjectShape)?;
    if object.game != game
        || visit.owner() != player
        || region.kind != ZoneKind::Command
        || object.role != ObjectRole::ZoneCard
        || object.location.container.is_some()
        || card.intrinsic_owner() != Some(player)
        || card.card_definition() != Some(visit.definition())
    {
        return Err(StateValidationError::InvalidObjectShape);
    }
    Ok(())
}

pub(super) fn validate(state: &MagicState) -> Result<(), StateValidationError> {
    for (game, instance) in state.instances.iter() {
        for (player, progress) in &instance.dungeons {
            if !instance.players.contains_key(player) || *progress == DungeonProgress::default() {
                return Err(StateValidationError::InvalidObjectShape);
            }
            if let Some(visit) = progress.visit {
                validate_visit(state, game, *player, visit)?;
            }
        }
    }
    Ok(())
}

pub(super) fn valid_content(catalog: &DefinitionCatalog, progress: &DungeonProgress) -> bool {
    progress
        .completed
        .iter()
        .all(|card| catalog.dungeons.contains_key(card))
        && progress.visit.is_none_or(|visit| {
            catalog
                .dungeons
                .get(&visit.definition())
                .is_some_and(|dungeon| dungeon.room(visit.room()).is_some())
        })
}

pub(super) fn hash<H: super::hash_key::StateHasher>(hash: &mut H, value: &DungeonProgress) {
    hash.bool(value.visit.is_some());
    if let Some(visit) = value.visit {
        hash.object(visit.source());
        hash.u32(visit.definition().index());
        hash.u32(visit.owner().0);
        hash.u32(u32::from(visit.room().0));
    }
    hash.u64(value.completed.len() as u64);
    for card in &value.completed {
        hash.u32(card.index());
    }
}

#[cfg(feature = "test-support")]
pub mod tests {
    use super::{DungeonProgress, DungeonVisit, MagicState, ObjectRole, ZoneKind};
    use crate::state::{
        CardSubstrate, EventTransaction, IncrementalStateHash, MagicEventKind, RegionPlacement,
        Representation, VirtualObjectKind, apply_committed_event,
    };
    use vizier_content_magic::dungeon::DungeonRoomId;
    use vizier_core::PlayerId;

    fn event(state: &MagicState, kind: MagicEventKind) -> crate::state::CommittedEvent {
        crate::state::CommittedEvent {
            sequence: state.next_event,
            provenance: crate::state::EventProvenance {
                source: crate::state::RulesSource::Rule(crate::state::RuleTag(70149)),
                cause: crate::state::CauseRef::Rule(crate::state::RuleTag(70149)),
                parent: None,
                transaction: state.next_transaction,
            },
            visibility: crate::state::VisibilityScope::Public,
            kind,
        }
    }

    pub fn assert_replay_contract(mut state: MagicState, source_template: vizier_core::ObjectId) {
        let mut object = state.objects().get(source_template).unwrap().clone();
        object.id = state.objects().next_ids(1).unwrap()[0];
        object.location = state
            .flow_context(state.active_flow_address())
            .unwrap()
            .location(ZoneKind::Command, None)
            .unwrap();
        object.role = ObjectRole::ZoneCard;
        let Representation::CardLike(card) = &mut object.representation else {
            panic!("card");
        };
        let definition = card.card_definition().unwrap();
        card.substrate = CardSubstrate::Virtual {
            definition,
            owner: PlayerId(1),
            kind: VirtualObjectKind::RulesCreated,
            created_by: state.next_event,
        };
        let source = object.id;
        let created = event(
            &state,
            MagicEventKind::ObjectCreated {
                object: Box::new(object),
                placement: RegionPlacement::Top,
            },
        );
        apply_committed_event(&mut state, &created).unwrap();
        let initial = state.clone();
        let entered = DungeonProgress {
            visit: Some(DungeonVisit::from_record(
                source,
                definition,
                PlayerId(1),
                DungeonRoomId(7),
            )),
            completed: Vec::new(),
        };
        let changed = |state: &MagicState, before: DungeonProgress, after: DungeonProgress| {
            event(
                state,
                MagicEventKind::DungeonProgressChanged {
                    game: state.active_game_id(),
                    player: PlayerId(1),
                    before,
                    after,
                },
            )
        };
        let entry = changed(&state, DungeonProgress::default(), entered.clone());
        apply_committed_event(&mut state, &entry).unwrap();
        assert_eq!(state.active_instance().dungeons[&PlayerId(1)], entered);
        assert_ne!(state.canonical_hash(), initial.canonical_hash());
        let mut advanced = entered.clone();
        advanced.visit = Some(DungeonVisit::from_record(
            source,
            definition,
            PlayerId(1),
            DungeonRoomId(13),
        ));
        let advance = changed(&state, entered.clone(), advanced.clone());
        apply_committed_event(&mut state, &advance).unwrap();
        let checkpoint = MagicState::from_serialization_record(state.serialization_record());
        assert_eq!(checkpoint, state);
        let before = state.clone();
        let mut wrong_owner = advanced.clone();
        wrong_owner.visit = Some(DungeonVisit::from_record(
            source,
            definition,
            PlayerId(2),
            DungeonRoomId(13),
        ));
        assert!(
            apply_committed_event(&mut state, &changed(&before, advanced.clone(), wrong_owner))
                .is_err()
        );
        assert!(
            apply_committed_event(
                &mut state,
                &changed(&before, entered.clone(), advanced.clone())
            )
            .is_err()
        );
        assert!(
            apply_committed_event(
                &mut state,
                &changed(&before, advanced.clone(), DungeonProgress::default())
            )
            .is_err()
        );
        assert_eq!(state, before);
        let mut departed = state.clone();
        let participation = event(
            &departed,
            MagicEventKind::ParticipationChanged {
                game: departed.active_game_id(),
                player: PlayerId(1),
                before: crate::state::PlayerParticipation::Playing,
                after: crate::state::PlayerParticipation::Conceded {
                    event: departed.next_event,
                },
            },
        );
        apply_committed_event(&mut departed, &participation).unwrap();
        let abandoned = changed(&departed, advanced.clone(), DungeonProgress::default());
        apply_committed_event(&mut departed, &abandoned).unwrap();
        assert!(
            !departed
                .active_instance()
                .dungeons
                .contains_key(&PlayerId(1)),
            "departure does not record completion"
        );
        let completed = DungeonProgress {
            visit: None,
            completed: vec![definition],
        };
        let completion = changed(&state, advanced.clone(), completed.clone());
        {
            let mut transaction = EventTransaction::new(&mut state, 12);
            transaction.stage(&completion).unwrap();
            assert_eq!(
                transaction.state().active_instance().dungeons[&PlayerId(1)],
                completed
            );
            let invalid = changed(
                transaction.state(),
                DungeonProgress::default(),
                advanced.clone(),
            );
            assert!(transaction.stage(&invalid).is_err());
        }
        assert_eq!(
            state, before,
            "failed continuation rolls back visit and completion history"
        );
        apply_committed_event(&mut state, &completion).unwrap();
        assert_eq!(state.active_instance().dungeons[&PlayerId(1)], completed);
        let mut replayed = initial;
        let mut incremental = IncrementalStateHash::from_state(&replayed);
        for mutation in [entry, advance, completion] {
            apply_committed_event(&mut replayed, &mutation).unwrap();
            incremental.refresh_after_batch(&replayed, std::slice::from_ref(&mutation));
            assert_eq!(incremental.root(), replayed.canonical_hash());
        }
        assert_eq!(replayed, state);
    }
}

pub mod actions {
    //! Event proposals for the typed venture action, independent of printed names.
    use crate::state::dungeon::{DungeonVisit, VentureStep};
    use crate::state::{
        CardLikeRepresentation, CardSubstrate, CharacteristicRules, DungeonProgress,
        FaceOrientation, FaceState, MagicEventKind, MagicState, ObjectProvenance, ObjectRole,
        ObjectState, PlayerParticipation, RegionPlacement, Representation, VirtualObjectKind,
        ZoneChangeContext, ZoneChangeRequest, ZoneKind, propose_zone_changes,
    };
    use std::collections::BTreeMap;
    use vizier_content_magic::dungeon::DungeonRoomId;
    use vizier_content_magic::{CardDefId, DefinitionCatalog};
    use vizier_core::PlayerId;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum DungeonChoices {
        Dungeons(Vec<CardDefId>),
        Rooms(Vec<DungeonRoomId>),
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum DungeonActionError {
        Player,
        Definition,
        Choice,
        Arena,
        Zone,
    }

    fn progress(
        state: &MagicState,
        player: PlayerId,
    ) -> Result<DungeonProgress, DungeonActionError> {
        if !state
            .active_instance()
            .players
            .get(&player)
            .is_some_and(|player| player.participation == PlayerParticipation::Playing)
        {
            return Err(DungeonActionError::Player);
        }
        Ok(state
            .active_instance()
            .dungeons
            .get(&player)
            .cloned()
            .unwrap_or_default())
    }

    /// Offers only printed outgoing arrows, or admitted dungeon definitions.
    ///
    /// # Errors
    /// Rejects an absent player or a visit whose pinned diagram is missing.
    pub fn choices(
        state: &MagicState,
        catalog: &DefinitionCatalog,
        player: PlayerId,
    ) -> Result<DungeonChoices, DungeonActionError> {
        choices_for(
            state,
            catalog,
            player,
            super::values::DungeonEntrance::Ordinary,
        )
    }

    /// # Errors
    /// Refuses invalid players or missing pinned dungeon definitions.
    pub fn choices_for(
        state: &MagicState,
        catalog: &DefinitionCatalog,
        player: PlayerId,
        entrance: super::values::DungeonEntrance,
    ) -> Result<DungeonChoices, DungeonActionError> {
        let progress = progress(state, player)?;
        if let Some(visit) = progress.visit {
            let definition = catalog
                .dungeons
                .get(&visit.definition())
                .ok_or(DungeonActionError::Definition)?;
            if let VentureStep::ChooseRoom { exits, .. } = visit
                .venture(definition)
                .map_err(|_| DungeonActionError::Definition)?
            {
                return Ok(DungeonChoices::Rooms(exits));
            }
        }
        Ok(DungeonChoices::Dungeons(
            catalog
                .dungeons
                .keys()
                .copied()
                .filter(|card| {
                    let undercity = catalog.registries.subtypes.id_for("Undercity");
                    let is_undercity = catalog
                        .card(*card)
                        .and_then(|c| catalog.face(c.default_face))
                        .is_some_and(|face| {
                            undercity.is_some_and(|id| face.type_line.subtypes.contains(&id))
                        });
                    match entrance {
                        super::values::DungeonEntrance::Ordinary => !is_undercity,
                        super::values::DungeonEntrance::Undercity => is_undercity,
                    }
                })
                .collect(),
        ))
    }

    /// Admits a new rules-created command-zone incarnation and enters its first room.
    /// The caller stages both events before observing the room-entry trigger.
    ///
    /// # Errors
    /// Rejects an in-progress visit, an unavailable definition or exhausted identities.
    pub fn enter(
        state: &MagicState,
        catalog: &DefinitionCatalog,
        player: PlayerId,
        card: CardDefId,
    ) -> Result<Vec<MagicEventKind>, DungeonActionError> {
        let before = progress(state, player)?;
        if before.visit.is_some() {
            return Err(DungeonActionError::Choice);
        }
        let dungeon = catalog
            .dungeons
            .get(&card)
            .ok_or(DungeonActionError::Choice)?;
        let definition = catalog.card(card).ok_or(DungeonActionError::Definition)?;
        let id = state
            .objects()
            .next_ids(1)
            .map_err(|_| DungeonActionError::Arena)?[0];
        let location = state
            .flow_context(state.active_flow_address())
            .map_err(|_| DungeonActionError::Zone)?
            .location(ZoneKind::Command, None)
            .ok_or(DungeonActionError::Zone)?;
        let object = ObjectState {
            id,
            game: state.active_game_id(),
            location,
            representation: Representation::CardLike(CardLikeRepresentation {
                substrate: CardSubstrate::Virtual {
                    definition: card,
                    owner: player,
                    kind: VirtualObjectKind::RulesCreated,
                    created_by: state.next_event,
                },
                face: FaceState {
                    face: definition.default_face,
                    face_down: None,
                    orientation: FaceOrientation::Normal,
                    cast_method: None,
                    mask_payment: None,
                },
                copy: None,
            }),
            role: ObjectRole::ZoneCard,
            keyword_counter_stamps: None,
            counters: BTreeMap::new(),
            designations: crate::state::SharedDesignationSet::new(),
            provenance: ObjectProvenance::created(id, state.next_event),
            created_at: state.next_timestamp,
            entered_location_at: state.next_timestamp,
        };
        let (visit, _) = DungeonVisit::enter(id, player, dungeon);
        let mut after = before.clone();
        after.visit = Some(visit);
        Ok(vec![
            MagicEventKind::ObjectCreated {
                object: Box::new(object),
                placement: RegionPlacement::Top,
            },
            changed(state, player, before, after),
        ])
    }

    /// Moves the marker along one printed arrow; room effects remain queued triggers.
    ///
    /// # Errors
    /// Rejects an absent visit, a skip, a backwards move or advancing from the bottom.
    pub fn advance(
        state: &MagicState,
        catalog: &DefinitionCatalog,
        player: PlayerId,
        room: DungeonRoomId,
    ) -> Result<MagicEventKind, DungeonActionError> {
        let before = progress(state, player)?;
        let visit = before.visit.ok_or(DungeonActionError::Choice)?;
        let dungeon = catalog
            .dungeons
            .get(&visit.definition())
            .ok_or(DungeonActionError::Definition)?;
        let (next, _) = visit
            .advance(dungeon, room)
            .map_err(|_| DungeonActionError::Choice)?;
        let mut after = before.clone();
        after.visit = Some(next);
        Ok(changed(state, player, before, after))
    }

    /// Completes and retires a bottom-room dungeon, preserving normal last-known data.
    /// Venture may call this even when room triggers are still waiting; the SBA caller
    /// first proves that none remain.
    ///
    /// # Errors
    /// Rejects a missing visit, a non-bottom room or a failed ordinary retirement.
    pub fn complete(
        state: &MagicState,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        player: PlayerId,
    ) -> Result<Vec<MagicEventKind>, DungeonActionError> {
        let before = progress(state, player)?;
        let visit = before.visit.ok_or(DungeonActionError::Choice)?;
        let dungeon = catalog
            .dungeons
            .get(&visit.definition())
            .ok_or(DungeonActionError::Definition)?;
        if visit.room() != dungeon.bottom() {
            return Err(DungeonActionError::Choice);
        }
        let completion = completion_progress(state, catalog, player)?;
        let retirement = propose_zone_changes(
            state,
            &ZoneChangeContext {
                catalog,
                characteristic_rules: rules,
            },
            &[ZoneChangeRequest::retire(visit.source())],
        )
        .map_err(|_| DungeonActionError::Zone)?;
        Ok(vec![completion, MagicEventKind::ZoneChanged(retirement)])
    }

    fn changed(
        state: &MagicState,
        player: PlayerId,
        before: DungeonProgress,
        after: DungeonProgress,
    ) -> MagicEventKind {
        MagicEventKind::DungeonProgressChanged {
            game: state.active_game_id(),
            player,
            before,
            after,
        }
    }

    pub fn completion_progress(
        state: &MagicState,
        catalog: &DefinitionCatalog,
        player: PlayerId,
    ) -> Result<MagicEventKind, DungeonActionError> {
        let before = progress(state, player)?;
        let visit = before.visit.ok_or(DungeonActionError::Choice)?;
        let dungeon = catalog
            .dungeons
            .get(&visit.definition())
            .ok_or(DungeonActionError::Definition)?;
        if visit.room() != dungeon.bottom() {
            return Err(DungeonActionError::Choice);
        }
        let mut after = before.clone();
        after.visit = None;
        after.completed.push(visit.definition());
        Ok(changed(state, player, before, after))
    }
}

pub mod values {
    //! CR 309 / 701.49 marker transitions and room-trigger timing.
    //!
    //! These plans describe events; they do not evaluate a room's effect during
    //! the venture action. Room entry creates a trigger whose source is the
    //! dungeon incarnation, even when a venture removes that incarnation before
    //! the room ability resolves.

    /// Which dungeon may be started; an existing visit advances normally.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub enum DungeonEntrance {
        #[default]
        Ordinary,
        Undercity,
    }

    use vizier_content_magic::{
        AbilityDefId, CardDefId,
        dungeon::{DungeonDefinition, DungeonRoomId},
    };
    use vizier_core::{ObjectId, PlayerId};

    /// Public occupancy of a nonpermanent dungeon in the command zone.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct DungeonVisit {
        source: ObjectId,
        definition: CardDefId,
        owner: PlayerId,
        room: DungeonRoomId,
    }

    /// A room ability awaits ordinary APNAP trigger placement and resolution.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct DungeonRoomEntry {
        pub source: ObjectId,
        pub controller: PlayerId,
        pub room: DungeonRoomId,
        pub ability: AbilityDefId,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum VentureStep {
        /// Removal completes the previous dungeon before choosing its successor.
        ChooseDungeon { completing: Option<ObjectId> },
        ChooseRoom {
            source: ObjectId,
            exits: Vec<DungeonRoomId>,
        },
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum DungeonTransitionError {
        WrongDefinition,
        UnknownRoom,
        IllegalExit,
        AlreadyAtBottom,
    }

    impl DungeonVisit {
        /// Restore a serialized visit; the state and pinned-content boundaries validate it.
        #[must_use]
        pub const fn from_record(
            source: ObjectId,
            definition: CardDefId,
            owner: PlayerId,
            room: DungeonRoomId,
        ) -> Self {
            Self {
                source,
                definition,
                owner,
                room,
            }
        }

        /// CR 701.49a: a newly admitted dungeon starts in its entrance room.
        /// Admission must establish the command-zone object before committing this
        /// plan; the visit retains that exact incarnation as each trigger's source.
        ///
        /// # Panics
        ///
        /// Panics if the validated definition's entrance-room invariant is broken.
        #[must_use]
        pub fn enter(
            source: ObjectId,
            owner: PlayerId,
            definition: &DungeonDefinition,
        ) -> (Self, DungeonRoomEntry) {
            let room = definition.entrance();
            let visit = Self {
                source,
                definition: definition.card(),
                owner,
                room,
            };
            let ability = definition
                .room(room)
                .expect("validated dungeon entrance")
                .ability;
            (visit, visit.entry(ability))
        }

        #[must_use]
        pub const fn source(&self) -> ObjectId {
            self.source
        }

        #[must_use]
        pub const fn definition(&self) -> CardDefId {
            self.definition
        }

        #[must_use]
        pub const fn owner(&self) -> PlayerId {
            self.owner
        }

        #[must_use]
        pub const fn room(&self) -> DungeonRoomId {
            self.room
        }

        /// CR 701.49b-c. A bottom-room venture completes the dungeon regardless of
        /// outstanding room abilities; those abilities keep their old source.
        ///
        /// # Errors
        ///
        /// Rejects an unrelated definition or a visit to an unknown room.
        pub fn venture(
            &self,
            definition: &DungeonDefinition,
        ) -> Result<VentureStep, DungeonTransitionError> {
            self.validate_definition(definition)?;
            if self.room == definition.bottom() {
                return Ok(VentureStep::ChooseDungeon {
                    completing: Some(self.source),
                });
            }
            let room = definition
                .room(self.room)
                .ok_or(DungeonTransitionError::UnknownRoom)?;
            Ok(VentureStep::ChooseRoom {
                source: self.source,
                exits: room.exits.clone(),
            })
        }

        /// Describe one legal marker move and its triggered ability. The caller
        /// commits the move via the event reducer, then queues the room trigger.
        ///
        /// # Errors
        ///
        /// Rejects an unrelated definition, unknown room, missing printed arrow,
        /// or a move from the bottom room instead of completion and restart.
        pub fn advance(
            &self,
            definition: &DungeonDefinition,
            destination: DungeonRoomId,
        ) -> Result<(Self, DungeonRoomEntry), DungeonTransitionError> {
            self.validate_definition(definition)?;
            if self.room == definition.bottom() {
                return Err(DungeonTransitionError::AlreadyAtBottom);
            }
            let current = definition
                .room(self.room)
                .ok_or(DungeonTransitionError::UnknownRoom)?;
            if !current.exits.contains(&destination) {
                return Err(DungeonTransitionError::IllegalExit);
            }
            let ability = definition
                .room(destination)
                .ok_or(DungeonTransitionError::UnknownRoom)?
                .ability;
            let visit = Self {
                room: destination,
                ..*self
            };
            Ok((visit, visit.entry(ability)))
        }

        /// CR 309.6: include both waiting triggers and abilities still on the
        /// stack, including a resolving ability. Leaving the bottom room's marker
        /// in place alone never completes a dungeon while any such ability remains.
        ///
        /// # Errors
        ///
        /// Rejects an unrelated definition or a visit to an unknown room.
        pub fn state_based_completion(
            &self,
            definition: &DungeonDefinition,
            outstanding_room_abilities: usize,
        ) -> Result<bool, DungeonTransitionError> {
            self.validate_definition(definition)?;
            Ok(self.room == definition.bottom() && outstanding_room_abilities == 0)
        }

        fn validate_definition(
            &self,
            definition: &DungeonDefinition,
        ) -> Result<(), DungeonTransitionError> {
            if definition.card() != self.definition {
                return Err(DungeonTransitionError::WrongDefinition);
            }
            if definition.room(self.room).is_none() {
                return Err(DungeonTransitionError::UnknownRoom);
            }
            Ok(())
        }

        fn entry(&self, ability: AbilityDefId) -> DungeonRoomEntry {
            DungeonRoomEntry {
                source: self.source,
                controller: self.owner,
                room: self.room,
                ability,
            }
        }
    }

    impl VentureStep {
        /// CR 701.49a applies independently to each player's owned dungeon.
        #[must_use]
        pub const fn without_dungeon() -> Self {
            Self::ChooseDungeon { completing: None }
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub mod tests {
        use super::{
            AbilityDefId, CardDefId, DungeonDefinition, DungeonRoomEntry, DungeonRoomId,
            DungeonTransitionError, DungeonVisit, ObjectId, PlayerId, VentureStep,
        };
        use vizier_content_magic::dungeon::DungeonRoom;

        fn definition(card: u32) -> DungeonDefinition {
            let room = |id, exits: &[u16]| DungeonRoom {
                label: format!("Room {id}"),
                id: DungeonRoomId(id),
                ability: AbilityDefId::from_index(u32::from(id)),
                exits: exits.iter().copied().map(DungeonRoomId).collect(),
            };
            DungeonDefinition::new(
                CardDefId::from_index(card),
                DungeonRoomId(0),
                DungeonRoomId(3),
                vec![room(0, &[1, 2]), room(1, &[3]), room(2, &[3]), room(3, &[])],
            )
            .unwrap()
        }

        fn entering_and_branching_queue_owned_room_abilities_with_the_dungeon_as_source() {
            let definition = definition(0);
            let source = ObjectId::from_parts(4, 1);
            let owner = PlayerId(2);
            assert_eq!(
                VentureStep::without_dungeon(),
                VentureStep::ChooseDungeon { completing: None }
            );
            let (visit, entry) = DungeonVisit::enter(source, owner, &definition);
            assert_eq!(visit.owner(), owner);
            assert_eq!(visit.definition(), definition.card());
            assert_eq!(
                entry,
                DungeonRoomEntry {
                    source,
                    controller: owner,
                    room: DungeonRoomId(0),
                    ability: AbilityDefId::from_index(0)
                }
            );
            assert_eq!(
                visit.venture(&definition).unwrap(),
                VentureStep::ChooseRoom {
                    source,
                    exits: vec![DungeonRoomId(1), DungeonRoomId(2)],
                }
            );
            for destination in [DungeonRoomId(1), DungeonRoomId(2)] {
                let (next, entry) = visit.advance(&definition, destination).unwrap();
                assert_eq!(next.room(), destination);
                assert_eq!(entry.source, source);
                assert_eq!(entry.controller, owner);
                assert_eq!(entry.ability, definition.room(destination).unwrap().ability);
                assert_eq!(
                    next.venture(&definition).unwrap(),
                    VentureStep::ChooseRoom {
                        source,
                        exits: vec![DungeonRoomId(3)],
                    }
                );
            }
            assert_eq!(
                visit.room(),
                DungeonRoomId(0),
                "plans do not mutate authoritative state"
            );
        }

        fn illegal_skips_unknown_rooms_and_unrelated_definitions_cannot_advance_the_marker() {
            let dungeon = definition(0);
            let (visit, _) = DungeonVisit::enter(ObjectId::from_parts(4, 1), PlayerId(1), &dungeon);
            for destination in [DungeonRoomId(0), DungeonRoomId(3), DungeonRoomId(99)] {
                assert_eq!(
                    visit.advance(&dungeon, destination),
                    Err(DungeonTransitionError::IllegalExit)
                );
            }
            let other = definition(1);
            assert_eq!(
                visit.advance(&other, DungeonRoomId(1)),
                Err(DungeonTransitionError::WrongDefinition)
            );
            assert_eq!(
                visit.venture(&other),
                Err(DungeonTransitionError::WrongDefinition)
            );
            assert_eq!(
                visit.state_based_completion(&other, 0),
                Err(DungeonTransitionError::WrongDefinition)
            );
        }

        fn bottom_waits_for_all_room_abilities_to_leave_the_stack_before_state_based_completion() {
            let dungeon = definition(0);
            let (entrance, _) =
                DungeonVisit::enter(ObjectId::from_parts(4, 1), PlayerId(1), &dungeon);
            let (branch, _) = entrance.advance(&dungeon, DungeonRoomId(1)).unwrap();
            let (bottom, _) = branch.advance(&dungeon, DungeonRoomId(3)).unwrap();
            assert!(!entrance.state_based_completion(&dungeon, 0).unwrap());
            assert!(!branch.state_based_completion(&dungeon, 0).unwrap());
            for outstanding in [1, 2, 3] {
                assert!(
                    !bottom
                        .state_based_completion(&dungeon, outstanding)
                        .unwrap()
                );
            }
            assert!(bottom.state_based_completion(&dungeon, 0).unwrap());
            assert_eq!(
                bottom.advance(&dungeon, DungeonRoomId(0)),
                Err(DungeonTransitionError::AlreadyAtBottom)
            );
        }

        fn venturing_from_bottom_completes_before_restarting_even_with_an_unresolved_room_trigger()
        {
            let dungeon = definition(0);
            let old_source = ObjectId::from_parts(4, 1);
            let (entrance, _) = DungeonVisit::enter(old_source, PlayerId(1), &dungeon);
            let (branch, _) = entrance.advance(&dungeon, DungeonRoomId(2)).unwrap();
            let (bottom, old_entry) = branch.advance(&dungeon, DungeonRoomId(3)).unwrap();
            assert!(!bottom.state_based_completion(&dungeon, 1).unwrap());
            assert_eq!(
                bottom.venture(&dungeon).unwrap(),
                VentureStep::ChooseDungeon {
                    completing: Some(old_source)
                }
            );
            let new_source = ObjectId::from_parts(4, 2);
            let (restarted, new_entry) = DungeonVisit::enter(new_source, PlayerId(1), &dungeon);
            assert_eq!(old_entry.source, old_source);
            assert_eq!(new_entry.source, new_source);
            assert_eq!(restarted.room(), dungeon.entrance());
        }

        fn two_players_advance_independently_and_each_owns_their_room_trigger() {
            let dungeon = definition(0);
            let (a, _) = DungeonVisit::enter(ObjectId::from_parts(4, 1), PlayerId(1), &dungeon);
            let (b, _) = DungeonVisit::enter(ObjectId::from_parts(5, 1), PlayerId(2), &dungeon);
            let (next_a, trigger_a) = a.advance(&dungeon, DungeonRoomId(1)).unwrap();
            assert_eq!(trigger_a.controller, PlayerId(1));
            assert_eq!(b.room(), DungeonRoomId(0));
            let (_, trigger_b) = b.advance(&dungeon, DungeonRoomId(2)).unwrap();
            assert_eq!(trigger_b.controller, PlayerId(2));
            assert_ne!(trigger_a.source, trigger_b.source);
            assert_eq!(next_a.room(), DungeonRoomId(1));
        }

        pub fn assert_dungeon_contract() {
            entering_and_branching_queue_owned_room_abilities_with_the_dungeon_as_source();
            illegal_skips_unknown_rooms_and_unrelated_definitions_cannot_advance_the_marker();
            bottom_waits_for_all_room_abilities_to_leave_the_stack_before_state_based_completion();
            venturing_from_bottom_completes_before_restarting_even_with_an_unresolved_room_trigger(
            );
            two_players_advance_independently_and_each_owns_their_room_trigger();
        }
    }
}
