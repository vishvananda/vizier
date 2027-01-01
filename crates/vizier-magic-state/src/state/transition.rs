use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use vizier_content_magic::{DefinitionCatalog, FaceDefId};
use vizier_core::{EventSeq, ObjectId, PlayerId};

use super::{
    CardSubstrate, CharacteristicError, CharacteristicRules, ComponentOwner, CopyState,
    DefenderRef, GameInstanceId, LastKnownId, LastKnownState, MagicState, ObjectLocation,
    ObjectReference, ObjectRole, ObjectState, OwnerBindingId, RecordId, RecordOwner, RegionOrder,
    RegionScope, RelationEndpoint, RelationId, RelationSnapshot, Representation, RulesSource,
    StateValidationError, Timestamp, VisibilityPolicy, VisibilityScope,
};

#[path = "transition_apply.rs"]
mod apply;

#[path = "transition_graveyard_exile.rs"]
mod graveyard_exile;
pub use graveyard_exile::{DyingExiles, is_card_object};

#[path = "transition_replacement.rs"]
mod replacement;

#[path = "transition_library.rs"]
mod library;

pub use apply::*;
pub use vizier_engine::transition::{RegionPlacement, ZonePosition};

#[path = "transition_kernel.rs"]
mod kernel;

#[path = "transition_records.rs"]
mod records;

/// A rule-declared public insertion edge, independent of the storage index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryEdge {
    Top,
    Bottom,
}

/// Permission for the order within a publicly observed insertion group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryPlacementOrder {
    Public,
    ChosenBy(PlayerId),
}

/// Trusted rule evidence that the insertion edge and group size are public.
/// This does not disclose card definitions or a chooser's order to others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LibraryPlacementEvidence {
    pub edge: LibraryEdge,
    pub order: LibraryPlacementOrder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscardCause {
    Effect,
    Cost,
    /// The source card paid for a cycling activation, including typecycling.
    Cycling,
    TurnBased,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneMoveReason {
    /// A draw whose instruction refers to its resulting hand card (rule 121.6).
    RetainedDraw,
    Ordinary,
    Sacrifice,
    /// Sacrifice performed by an exploit ability of this live incarnation.
    Exploit(ObjectId),
    Discard(DiscardCause),
    /// A mill instruction or cost moved the card (rule 701.17). A replacement
    /// of the destination keeps the reason (701.17c).
    Mill,
    /// The card with madness that its owner did not cast went from exile to
    /// the graveyard (rule 702.35a).
    DeclinedMadness,
}

/// The precise static permission elected for a successful cast, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraveyardCastGrant {
    pub source: ObjectId,
    pub ability: vizier_content_magic::AbilityDefId,
}

/// The replacement that won this particular move. Static bodies queue
/// before the departure. A delayed return binds only committed arrivals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExileBody {
    Static(ObjectId, vizier_content_magic::AbilityDefId),
    DelayedReturn(super::EffectId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneChangeRequest {
    pub entering_designations: super::DesignationSet,
    pub object: ObjectId,
    pub destination: ZoneDestination,
    pub reason: ZoneMoveReason,
    pub library_placement: Option<LibraryPlacementEvidence>,
    /// Explicit actor when a rule can name a different destination controller.
    pub battlefield_actor: Option<PlayerId>,
    pub face: Option<vizier_content_magic::FaceDefId>,
    pub face_down: Option<Option<super::RuleTag>>,
    pub cast_method: Option<Option<super::RuleTag>>,
    pub chosen_split_face: Option<vizier_content_magic::FaceDefId>,
    /// A rules action paid and completed the casting announcement.
    pub completed_cast: bool,
    /// This move takes a resolved epic spell off the stack, wherever it goes
    /// (rule 702.50a). The commit arms the trigger.
    pub resolved_epic: bool,
    /// A native zone-move operand, never inferred from the zone or card name.
    pub graveyard_cast_grant: Option<GraveyardCastGrant>,
    /// The limited permission of a player that this cast uses. Its effect
    /// ends with the move.
    pub used_rule: Option<super::EffectId>,
    /// The object or player that an Aura enters attached to when no spell
    /// targets it (CR 303.4f). The commit attaches the arrival.
    pub entry_host: Option<super::TargetRef>,
    /// The permanents that an Aura or Equipment can enter attached to, when
    /// the effect describes them and names none. Its controller chooses as it
    /// enters (rules 301.5e and 303.4f).
    pub entry_host_among: Option<Vec<ObjectId>>,
    /// The object whose record takes the card that this exile makes, when a
    /// cost or a replacement of that object exiles (rule 607.2a). A resolving
    /// instruction needs no mark: its commit names the source.
    pub exiled_with: Option<ObjectId>,
    /// The event body of the exile that rewrote this move.
    pub exile_body: Option<ExileBody>,
    /// This move restores a card to the zone that a recorded state shows it
    /// in, so no replacement of a move to a graveyard applies to it.
    pub restoration: bool,
}

impl ZoneChangeRequest {
    #[must_use]
    pub fn move_to(
        object: ObjectId,
        game: GameInstanceId,
        location: ObjectLocation,
        placement: RegionPlacement,
        role: ObjectRole,
    ) -> Self {
        Self {
            entering_designations: Vec::new(),
            object,
            destination: ZoneDestination::Move {
                game,
                location,
                placement,
                role: Box::new(role),
                counters: BTreeMap::new(),
                copy: None,
                face: None,
            },
            reason: ZoneMoveReason::Ordinary,
            library_placement: None,
            battlefield_actor: None,
            face: None,
            face_down: None,
            cast_method: None,
            chosen_split_face: None,
            completed_cast: false,
            resolved_epic: false,
            graveyard_cast_grant: None,
            used_rule: None,
            entry_host: None,
            entry_host_among: None,
            exiled_with: None,
            exile_body: None,
            restoration: false,
        }
    }

    #[must_use]
    pub const fn with_restoration(mut self) -> Self {
        self.restoration = true;
        self
    }

    #[must_use]
    pub const fn with_completed_cast(mut self) -> Self {
        self.completed_cast = true;
        self
    }

    #[must_use]
    pub const fn with_face(mut self, face: vizier_content_magic::FaceDefId) -> Self {
        self.face = Some(face);
        self
    }

    #[must_use]
    pub const fn with_face_down(mut self, rule: Option<super::RuleTag>) -> Self {
        self.face_down = Some(rule);
        self
    }

    #[must_use]
    pub const fn with_cast_method(mut self, method: Option<super::RuleTag>) -> Self {
        self.cast_method = Some(method);
        self
    }

    #[must_use]
    pub const fn with_reason(mut self, reason: ZoneMoveReason) -> Self {
        self.reason = reason;
        self
    }

    /// Records the player instructed to put this object onto the battlefield.
    #[must_use]
    pub fn with_battlefield_actor(mut self, actor: PlayerId) -> Self {
        if matches!(&self.destination, ZoneDestination::Move { role, .. }
            if matches!(role.as_ref(), ObjectRole::Permanent(_)))
        {
            self.battlefield_actor = Some(actor);
        }
        self
    }

    /// Retains a rule's public placement instruction for recipient history.
    /// Callers must establish disclosure; a private index is not evidence.
    #[must_use]
    pub const fn with_library_placement(mut self, evidence: LibraryPlacementEvidence) -> Self {
        self.library_placement = Some(evidence);
        self
    }

    /// Selects the one half that a split card has while it is a spell.
    #[must_use]
    pub const fn with_split_face(mut self, face: vizier_content_magic::FaceDefId) -> Self {
        self.chosen_split_face = Some(face);
        self
    }

    #[must_use]
    pub fn with_counters(mut self, counters: super::CounterBag) -> Self {
        if let ZoneDestination::Move {
            counters: destination,
            ..
        } = &mut self.destination
        {
            *destination = counters;
        }
        self
    }

    /// Applies one captured copy effect to the object created by this move.
    #[must_use]
    pub fn with_copy_state(mut self, copy: CopyState) -> Self {
        if let ZoneDestination::Move {
            copy: destination, ..
        } = &mut self.destination
        {
            *destination = Some(Box::new(copy));
        }
        self
    }

    /// Selects the face of a modal double-faced card as it is played or cast.
    /// The caller must validate that this face belongs to the card.
    #[must_use]
    pub fn with_modal_face(mut self, selected: FaceDefId) -> Self {
        if let ZoneDestination::Move { face, .. } = &mut self.destination {
            *face = Some(selected);
        }
        self
    }

    /// Removes the object without a zone successor. Physical cards remain in
    /// their owner's outside-game pool; tokens and virtual objects cease to exist.
    #[must_use]
    pub const fn retire(object: ObjectId) -> Self {
        Self {
            exiled_with: None,
            exile_body: None,
            restoration: false,
            entering_designations: Vec::new(),
            object,
            destination: ZoneDestination::Retire,
            reason: ZoneMoveReason::Ordinary,
            library_placement: None,
            battlefield_actor: None,
            face: None,
            face_down: None,
            cast_method: None,
            chosen_split_face: None,
            completed_cast: false,
            resolved_epic: false,
            graveyard_cast_grant: None,
            used_rule: None,
            entry_host: None,
            entry_host_among: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZoneDestination {
    Move {
        game: GameInstanceId,
        location: ObjectLocation,
        placement: RegionPlacement,
        role: Box<ObjectRole>,
        counters: super::CounterBag,
        copy: Option<Box<CopyState>>,
        face: Option<FaceDefId>,
    },
    Retire,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationTransition {
    pub old_relation: RelationId,
    pub before: super::RelationState,
    pub new_relation: Option<super::RelationState>,
}

pub type RecordTransition =
    vizier_engine::record_lifecycle::RecordChange<RecordId, super::ExtensionRecord>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneSuccessor {
    pub component_lineage: Vec<super::CardComponentId>,
    pub object: ObjectState,
    pub to: ZonePosition,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneTransition {
    pub old_object: ObjectId,
    pub successors: Vec<ZoneSuccessor>,
    pub from: ZonePosition,
    pub last_known: LastKnownState,
    pub reason: ZoneMoveReason,
    pub library_placement: Option<LibraryPlacementEvidence>,
    /// Explicit actor when a rule can name a different destination controller.
    pub battlefield_actor: Option<PlayerId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneChangeBatch {
    pub game: GameInstanceId,
    pub simultaneous: bool,
    pub transitions: Vec<ZoneTransition>,
    pub relations: Vec<RelationTransition>,
    pub records: Vec<RecordTransition>,
    /// A new attachment belonging to the battlefield arrival in this event.
    pub entry_attachment: Option<Box<super::RelationState>>,
}

impl ZoneChangeBatch {
    /// Entity payload owners touched by a validated transfer, including destinations.
    pub fn entity_games(&self) -> BTreeSet<GameInstanceId> {
        let Self {
            game,
            simultaneous: _,
            transitions,
            relations,
            records,
            entry_attachment,
        } = self;
        let mut games = BTreeSet::from([*game]);
        for transition in transitions {
            games.extend(transition.successors.iter().map(|value| value.object.game));
        }
        for relation in relations {
            games.insert(relation.before.game);
            games.extend(relation.new_relation.as_ref().map(|value| value.game));
        }
        for record in records {
            games.extend([record.before.game, record.after.game]);
        }
        games.extend(entry_attachment.iter().map(|relation| relation.game));
        games
    }

    /// Physical retirements may update a pool outside the entity's origin game.
    pub fn outside_pool_games(&self, state: &MagicState) -> BTreeSet<GameInstanceId> {
        let mut games = BTreeSet::new();
        for transition in &self.transitions {
            let Some(card) = transition.last_known.object.representation.card_like() else {
                continue;
            };
            for component in card.components() {
                let retained = transition
                    .successors
                    .iter()
                    .any(|successor| successor.component_lineage.contains(component));
                if !retained && let Ok((game, _)) = component_retirement_pool(state, *component) {
                    games.insert(game);
                }
            }
        }
        games
    }
}

pub struct ZoneChangeContext<'a> {
    pub catalog: &'a DefinitionCatalog,
    pub characteristic_rules: &'a CharacteristicRules,
}

/// The move of each card after the graveyard replacements. A caller that
/// needs the source of a replacement reads it before the transition.
pub fn replace_graveyard_requests<'a>(
    state: &MagicState,
    context: &ZoneChangeContext<'_>,
    requests: &'a [ZoneChangeRequest],
) -> Result<std::borrow::Cow<'a, [ZoneChangeRequest]>, ZoneChangeError> {
    graveyard_exile::replace_requests(state, context, requests)
}

/// Builds a simultaneous zone-change batch from one pre-transition state.
///
/// # Errors
///
/// Returns an error for stale objects, cross-game source batches,
/// characteristic failures, exhausted identities, or a batch that would
/// violate region and arena invariants.
pub fn propose_zone_changes(
    state: &MagicState,
    context: &ZoneChangeContext<'_>,
    requests: &[ZoneChangeRequest],
) -> Result<ZoneChangeBatch, ZoneChangeError> {
    let requests = replacement::replace_source_leaving_battlefield(state, context, requests)?;
    let mut requests = graveyard_exile::replace_requests(state, context, &requests)?;
    super::attraction::keep_in_command_zone(state, context.catalog, requests.to_mut());
    record_zone_changes(state, context, &requests)
}

/// Builds the batch that moves each object exactly as asked. No replacement
/// effect applies: this is for the construction of a state that already
/// exists, not for an event of the game.
///
/// # Errors
///
/// As [`propose_zone_changes`].
pub fn record_zone_changes(
    state: &MagicState,
    context: &ZoneChangeContext<'_>,
    requests: &[ZoneChangeRequest],
) -> Result<ZoneChangeBatch, ZoneChangeError> {
    let vizier_engine::transition::ZoneChangePlan { game, transitions } =
        vizier_engine::transition::propose_zone_changes(state, context, requests)?;
    let relations = relation_transitions(state, &transitions);
    let records = record_transitions(state, &transitions)?;
    Ok(ZoneChangeBatch {
        game,
        simultaneous: true,
        transitions,
        relations,
        records,
        entry_attachment: None,
    })
}

fn build_transition(
    original: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    request: &ZoneChangeRequest,
    event: EventSeq,
    timestamp: Timestamp,
    last_known_id: LastKnownId,
) -> Result<(ZoneTransition, Vec<RegionPlacement>), ZoneChangeError> {
    let old = original
        .objects()
        .get(request.object)
        .ok_or(ZoneChangeError::UnknownObject)?;
    let last_known =
        capture_object_information(original, catalog, rules, old, event, last_known_id)?;
    let (successors, placements) = match &request.destination {
        ZoneDestination::Move {
            game,
            location,
            placement,
            role,
            counters,
            copy,
            face,
        } => {
            let mut arriving = counters.clone();
            let mut representation = old.representation.clone();
            if let Representation::CardLike(card_like) = &mut representation {
                // A spell copy's captured values are its intrinsic identity,
                // including when it resolves as a token permanent. Ordinary
                // copy effects end unless an entering replacement renews them.
                let intrinsic_spell_copy = matches!(
                    card_like.substrate,
                    CardSubstrate::Virtual {
                        kind: super::VirtualObjectKind::SpellCopy,
                        ..
                    }
                ) && card_like.copy.is_some();
                if copy.is_some() || !intrinsic_spell_copy {
                    card_like.copy.clone_from(copy);
                } else if let Some(current) = card_like.copy.as_mut() {
                    // Later copy effects end with the permanent (CR 400.7).
                    **current = current.oldest();
                }
                if let Some(selected) = face {
                    let definition =
                        card_like
                            .card_definition()
                            .ok_or(ZoneChangeError::Characteristics(
                                CharacteristicError::UnknownDefinition,
                            ))?;
                    let card = catalog
                        .card(definition)
                        .ok_or(ZoneChangeError::Characteristics(
                            CharacteristicError::UnknownDefinition,
                        ))?;
                    if card.layout != vizier_content_magic::Layout::ModalDfc
                        || !card.faces.contains(selected)
                    {
                        return Err(ZoneChangeError::Characteristics(
                            CharacteristicError::UnknownDefinition,
                        ));
                    }
                    card_like.face.face = *selected;
                    card_like.face.orientation = super::FaceOrientation::Normal;
                }
                let destination_kind = original
                    .instances
                    .get(*game)
                    .and_then(|instance| instance.regions.get(location.region))
                    .map(|region| region.kind)
                    .ok_or(ZoneChangeError::UnknownRegion)?;
                // Read the departing object's actual abilities, including copy and
                // ability loss, before the new incarnation resets them (400.7).
                // A restored row already states its complete counter bag.
                if !old.counters.is_empty()
                    && !request.restoration
                    && !matches!(
                        destination_kind,
                        super::ZoneKind::Hand | super::ZoneKind::Library
                    )
                    && keeps_counters(catalog, &last_known.characteristics)
                {
                    for (&kind, &count) in &old.counters {
                        let amount = arriving.entry(kind).or_insert(super::GameInt::ZERO);
                        *amount = amount.checked_add(count).map_err(|_| {
                            ZoneChangeError::Characteristics(CharacteristicError::NumericOverflow)
                        })?;
                    }
                }
                if let Some(face) = request.chosen_split_face {
                    let definition = card_like.card_definition().and_then(|id| catalog.card(id));
                    if destination_kind != super::ZoneKind::Stack
                        || !definition.is_some_and(|card| {
                            card.layout == vizier_content_magic::Layout::Split
                                && card.faces.contains(&face)
                        })
                    {
                        return Err(ZoneChangeError::Characteristics(
                            CharacteristicError::UnknownFace,
                        ));
                    }
                    card_like.face.face = face;
                }
                if !matches!(
                    destination_kind,
                    super::ZoneKind::Stack | super::ZoneKind::Battlefield
                ) {
                    card_like.face.face_down = None;
                    card_like.face.cast_method = None;
                    card_like.face.mask_payment = None;
                    card_like.face.orientation = super::FaceOrientation::Normal;
                    if let Some(definition) = card_like.card_definition() {
                        card_like.face.face = catalog
                            .card(definition)
                            .ok_or(ZoneChangeError::Characteristics(
                                CharacteristicError::UnknownDefinition,
                            ))?
                            .default_face;
                    }
                }
                // A card that was exiled face down is a permanent or a spell
                // with its face up, unless the move says otherwise: it is a
                // new object there (rule 400.7).
                let leaves_exile = original
                    .instances
                    .get(*game)
                    .and_then(|instance| instance.regions.get(old.location.region))
                    .is_some_and(|region| region.kind == super::ZoneKind::Exile);
                if leaves_exile {
                    card_like.face.face_down = None;
                }
                if let Some(face) = request.face {
                    super::selected_entry_face::select(catalog, card_like, face);
                }
                if let Some(face_down) = request.face_down {
                    card_like.face.face_down = face_down;
                }
                if let Some(method) = request.cast_method {
                    card_like.face.cast_method = method;
                }
                if destination_kind == super::ZoneKind::Battlefield {
                    super::day_night_entry::select_face(
                        catalog,
                        original
                            .instances
                            .get(*game)
                            .ok_or(ZoneChangeError::UnknownRegion)?
                            .day_night,
                        rules.daybound,
                        card_like,
                    );
                }
            }
            let mut object = ObjectState {
                id: successor(request.object)?,
                game: *game,
                location: *location,
                representation,
                role: role.as_ref().clone(),
                keyword_counter_stamps: super::keyword_counter_stamps::initial(
                    &arriving, timestamp,
                ),
                counters: arriving,
                designations: super::perpetual::carried(
                    &old.designations,
                    request.entering_designations.clone(),
                )
                .into(),
                provenance: super::ObjectProvenance {
                    created_by: event,
                    prior_object: Some(request.object),
                    lineage: old.provenance.lineage,
                },
                created_at: timestamp,
                entered_location_at: timestamp,
            };
            super::room_entry::initialize(old, &mut object, catalog);
            (
                vec![ZoneSuccessor {
                    component_lineage: component_lineage(old),
                    object,
                    to: ZonePosition {
                        location: *location,
                        index: 0,
                    },
                }],
                vec![*placement],
            )
        }
        ZoneDestination::Retire => (Vec::new(), Vec::new()),
    };
    Ok((
        ZoneTransition {
            old_object: request.object,
            successors,
            from: source_position(original, old)?,
            last_known,
            reason: request.reason,
            library_placement: request.library_placement,
            battlefield_actor: request.battlefield_actor,
        },
        placements,
    ))
}

fn keeps_counters(catalog: &DefinitionCatalog, current: &super::CurrentCharacteristics) -> bool {
    current
        .abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .filter(|ability| ability.active_zones.zones == [vizier_content_magic::AbilityZone::Any])
        .flat_map(|ability| ability.programs.continuous.iter())
        .filter_map(|id| catalog.program(*id))
        .any(|program| {
            matches!(
                vizier_content_magic::decode_static_restriction(program),
                Ok(vizier_content_magic::StaticRestriction::CountersFollowBetweenZones)
            )
        })
}

fn successor(object: ObjectId) -> Result<ObjectId, ZoneChangeError> {
    vizier_engine::transition::successor_id(object).map_err(Into::into)
}

fn component_lineage(object: &ObjectState) -> Vec<super::CardComponentId> {
    match &object.representation {
        Representation::CardLike(card_like) => card_like.components().to_vec(),
        Representation::Ability { .. }
        | Representation::InherentAbility(_)
        | Representation::Emblem { .. } => Vec::new(),
    }
}

pub fn capture_object_information(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: &ObjectState,
    event: EventSeq,
    id: LastKnownId,
) -> Result<LastKnownState, ZoneChangeError> {
    let effective_owner = effective_owner(state, object)?;
    Ok(LastKnownState {
        id,
        game: object.game,
        observed_at: event,
        object: object.clone(),
        effective_owner,
        characteristics: observed_characteristics(state, catalog, rules, object)?,
        relations: departing_relations(state, catalog, rules, object)?,
        visibility: capture_visibility_scope(state, object, effective_owner)?,
    })
}

fn observed_characteristics(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: &ObjectState,
) -> Result<vizier_core::Shared<super::CurrentCharacteristics>, ZoneChangeError> {
    match super::derive_characteristics_shared(state, catalog, rules, object.id) {
        Ok(characteristics) => Ok(vizier_core::Shared::from_arc(characteristics)),
        Err(CharacteristicError::NoCardCharacteristics) => {
            if let Some(metadata) = super::emblem::retained_metadata(catalog, object) {
                return Ok(vizier_core::Shared::new(metadata));
            }
            let source = match &object.representation {
                Representation::Ability { source, .. }
                | Representation::Emblem {
                    source: Some(source),
                    ..
                } => source,
                Representation::CardLike(_)
                | Representation::InherentAbility(_)
                | Representation::Emblem { source: None, .. } => {
                    return Err(ZoneChangeError::Characteristics(
                        CharacteristicError::NoCardCharacteristics,
                    ));
                }
            };
            match source {
                ObjectReference::Live(source) => {
                    super::derive_characteristics_shared(state, catalog, rules, *source)
                        .map(vizier_core::Shared::from_arc)
                        .or_else(|error| match error {
                            CharacteristicError::NoCardCharacteristics => state
                                .objects()
                                .get(*source)
                                .and_then(|source| {
                                    super::emblem::retained_metadata(catalog, source)
                                        .map(vizier_core::Shared::new)
                                })
                                .ok_or(error),
                            _ => Err(error),
                        })
                        .map_err(ZoneChangeError::Characteristics)
                }
                ObjectReference::LastKnown(source) => state
                    .last_known
                    .get(*source)
                    .map(|value| value.characteristics.clone())
                    .ok_or(ZoneChangeError::UnknownLastKnown),
            }
        }
        Err(error) => Err(ZoneChangeError::Characteristics(error)),
    }
}

fn source_position(
    state: &MagicState,
    object: &ObjectState,
) -> Result<ZonePosition, ZoneChangeError> {
    let (_, objects) = membership_values(state, object.game, object.location)?;
    let index = if objects.last() == Some(&object.id) {
        objects.len() - 1
    } else {
        objects
            .iter()
            .position(|candidate| *candidate == object.id)
            .ok_or(ZoneChangeError::MissingRegionMembership)?
    };
    Ok(ZonePosition {
        location: object.location,
        index: u32::try_from(index).map_err(|_| ZoneChangeError::InvalidPlacement)?,
    })
}

fn membership_values(
    state: &MagicState,
    game: GameInstanceId,
    location: ObjectLocation,
) -> Result<(RegionOrder, &[ObjectId]), ZoneChangeError> {
    let region = state
        .instances
        .get(game)
        .and_then(|game| game.regions.get(location.region))
        .ok_or(ZoneChangeError::UnknownRegion)?;
    match location.container {
        Some(container) => region
            .containers
            .get(container)
            .map(|container| (container.order, container.objects.as_slice()))
            .ok_or(ZoneChangeError::UnknownContainer),
        None => Ok((region.order, region.loose_objects.as_slice())),
    }
}

fn relation_transitions(
    state: &MagicState,
    transitions: &[ZoneTransition],
) -> Vec<RelationTransition> {
    if state.relations().is_empty() {
        return Vec::new();
    }
    state
        .relations()
        .iter()
        .filter(|(_, relation)| {
            transitions
                .iter()
                .any(|transition| relation_touches(relation, transition.old_object))
        })
        .map(|(old_relation, relation)| RelationTransition {
            old_relation,
            before: relation.clone(),
            new_relation: None,
        })
        .collect()
}

fn record_transitions(
    state: &MagicState,
    zone_transitions: &[ZoneTransition],
) -> Result<Vec<RecordTransition>, ZoneChangeError> {
    if state.records().is_empty() {
        return Ok(Vec::new());
    }
    vizier_engine::record_lifecycle::plan(
        &records::RecordRules(state),
        state.records().iter(),
        zone_transitions,
    )
}

pub fn relation_snapshots(state: &MagicState, object: ObjectId) -> Vec<RelationSnapshot> {
    let mut snapshots = if state.relations().is_empty() {
        Vec::new()
    } else {
        state
            .relations()
            .iter()
            .filter_map(|(_, relation)| {
                relation_touches(relation, object).then_some(RelationSnapshot {
                    kind: relation.kind,
                    from: relation.from,
                    to: relation.to,
                })
            })
            .collect::<Vec<_>>()
    };
    let Some(object_state) = state.objects().get(object) else {
        return snapshots;
    };
    let active_combats = || {
        state
            .instances
            .get(object_state.game)
            .into_iter()
            .flat_map(|game| game.flows.iter().map(|(_, flow)| flow))
            .filter_map(|flow| flow.combat.as_ref())
    };
    let combat_opponents = active_combats()
        .flat_map(|combat| combat.blockers.iter())
        .flat_map(|assignment| {
            let mut opponents = Vec::new();
            if assignment.blocker == object {
                opponents.extend(assignment.attackers.iter().copied());
            }
            if assignment.attackers.contains(&object) {
                opponents.push(assignment.blocker);
            }
            opponents
        })
        .collect::<BTreeSet<_>>();
    snapshots.extend(
        combat_opponents
            .into_iter()
            .map(|opponent| RelationSnapshot {
                kind: super::RelationKind::CombatOpponent,
                from: RelationEndpoint::Object(object),
                to: RelationEndpoint::Object(opponent),
            }),
    );
    let bandmates = active_combats()
        .flat_map(|combat| combat.bandmates(object))
        .collect::<BTreeSet<_>>();
    snapshots.extend(bandmates.into_iter().map(|bandmate| RelationSnapshot {
        kind: super::RelationKind::CombatBandmate,
        from: RelationEndpoint::Object(object),
        to: RelationEndpoint::Object(bandmate),
    }));
    snapshots
}

/// What last known information keeps of a departing object: its relations now,
/// and for a creature of a pack that can goad, the players who goad it.
fn departing_relations(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: &ObjectState,
) -> Result<Vec<RelationSnapshot>, ZoneChangeError> {
    let mut snapshots = last_known_relations(state, object.id);
    if matches!(object.role, super::ObjectRole::Permanent(_))
        && super::may_be_goaded(state, catalog, rules, object.game)
            .map_err(ZoneChangeError::Characteristics)?
    {
        let goaders = super::goaders(state, catalog, rules, object.id)
            .map_err(ZoneChangeError::Characteristics)?;
        snapshots.extend(goaders.into_iter().map(|player| RelationSnapshot {
            kind: super::RelationKind::Goaded,
            from: RelationEndpoint::Object(object.id),
            to: RelationEndpoint::Player(player),
        }));
    }
    Ok(snapshots)
}

/// The relations that last known information keeps: those of the object now,
/// the player that it was attacking and whether it was blocking.
pub(super) fn last_known_relations(state: &MagicState, object: ObjectId) -> Vec<RelationSnapshot> {
    let mut snapshots = relation_snapshots(state, object);
    snapshots.extend(attack_snapshots(state, object));
    snapshots.extend(blocking_snapshot(state, object));
    snapshots.extend(ring_bearer_snapshots(state, object));
    snapshots
}

/// The defending player of each attack of the creature, and the player that it
/// attacks when it attacks no planeswalker or battle.
fn attack_snapshots(state: &MagicState, object: ObjectId) -> Vec<RelationSnapshot> {
    let mut defending = BTreeSet::new();
    let mut attacked = BTreeSet::new();
    let assignments = state
        .objects()
        .get(object)
        .and_then(|found| state.instances.get(found.game))
        .into_iter()
        .flat_map(|game| game.flows.iter())
        .filter_map(|(_, flow)| flow.combat.as_ref())
        .flat_map(|combat| combat.attackers.iter())
        .filter(|assignment| assignment.attacker == object);
    for assignment in assignments {
        defending.insert(assignment.defending_player);
        if let Some(super::DefenderRef::Player(player)) = assignment.current_defender {
            attacked.insert(player);
        }
    }
    let snapshot = |kind, player| RelationSnapshot {
        kind,
        from: RelationEndpoint::Object(object),
        to: RelationEndpoint::Player(player),
    };
    defending
        .into_iter()
        .map(|player| snapshot(super::RelationKind::CombatAttacking, player))
        .chain(
            attacked
                .into_iter()
                .map(|player| snapshot(super::RelationKind::AttackingPlayer, player)),
        )
        .collect()
}

/// The players whose Ring-bearer the creature is (rule 701.54e). A game in
/// which the Ring tempted nobody has no such designation to read.
fn ring_bearer_snapshots(
    state: &MagicState,
    object: ObjectId,
) -> impl Iterator<Item = RelationSnapshot> + '_ {
    state
        .objects()
        .get(object)
        .and_then(|found| state.instances.get(found.game))
        .into_iter()
        .flat_map(|game| game.players.iter())
        .filter(move |(_, player)| super::ring::bearer(&player.designations) == Some(object))
        .map(move |(_, player)| RelationSnapshot {
            kind: super::RelationKind::RingBearer,
            from: RelationEndpoint::Object(object),
            to: RelationEndpoint::Player(player.id),
        })
}

fn blocking_snapshot(state: &MagicState, object: ObjectId) -> Option<RelationSnapshot> {
    let found = state.objects().get(object)?;
    let super::ObjectRole::Permanent(permanent) = &found.role else {
        return None;
    };
    let blocks = state
        .instances
        .get(found.game)?
        .flows
        .iter()
        .filter_map(|(_, flow)| flow.combat.as_ref())
        .flat_map(|combat| combat.blockers.iter())
        .any(|assignment| assignment.blocker == object);
    blocks.then_some(RelationSnapshot {
        kind: super::RelationKind::CombatBlocking,
        from: RelationEndpoint::Object(object),
        to: RelationEndpoint::Player(permanent.base_controller),
    })
}

fn relation_touches(relation: &super::RelationState, object: ObjectId) -> bool {
    relation.from == RelationEndpoint::Object(object)
        || relation.to == RelationEndpoint::Object(object)
}

pub(super) fn effective_owner(
    state: &MagicState,
    object: &ObjectState,
) -> Result<PlayerId, ZoneChangeError> {
    match &object.representation {
        Representation::CardLike(card_like)
            if matches!(&card_like.substrate, CardSubstrate::Components { .. }) =>
        {
            let components = card_like.components();
            let first = components
                .first()
                .ok_or(ZoneChangeError::MissingCardComponent)?;
            let component = state
                .components
                .get(*first)
                .ok_or(ZoneChangeError::MissingCardComponent)?;
            component_owner(state, component.owner)
        }
        Representation::CardLike(card_like) => card_like
            .intrinsic_owner()
            .ok_or(ZoneChangeError::MissingCardComponent),
        Representation::InherentAbility(ability) => Ok(ability.controller),
        Representation::Emblem { owner, .. } => Ok(*owner),
        Representation::Ability { source, .. } => reference_owner(state, source),
    }
}

fn component_owner(state: &MagicState, owner: ComponentOwner) -> Result<PlayerId, ZoneChangeError> {
    match owner {
        ComponentOwner::Player(player) => Ok(player),
        ComponentOwner::Binding(binding) => binding_owner(state, binding),
    }
}

fn binding_owner(state: &MagicState, binding: OwnerBindingId) -> Result<PlayerId, ZoneChangeError> {
    state
        .owner_bindings
        .get(binding)
        .map(|binding| binding.effective_owner)
        .ok_or(ZoneChangeError::UnknownOwnerBinding)
}

fn reference_owner(
    state: &MagicState,
    reference: &ObjectReference,
) -> Result<PlayerId, ZoneChangeError> {
    match reference {
        ObjectReference::Live(object) => state
            .objects()
            .get(*object)
            .ok_or(ZoneChangeError::UnknownObject)
            .and_then(|object| effective_owner(state, object)),
        ObjectReference::LastKnown(last_known) => state
            .last_known
            .get(*last_known)
            .map(|last_known| last_known.effective_owner)
            .ok_or(ZoneChangeError::UnknownLastKnown),
    }
}

pub fn capture_visibility_scope(
    state: &MagicState,
    object: &ObjectState,
    effective_owner: PlayerId,
) -> Result<VisibilityScope, ZoneChangeError> {
    let game = state
        .instances
        .get(object.game)
        .ok_or(ZoneChangeError::CrossGameBatch)?;
    let region = game
        .regions
        .get(object.location.region)
        .ok_or(ZoneChangeError::UnknownRegion)?;
    let (visibility, order, objects) = match object.location.container {
        Some(container) => {
            let container = region
                .containers
                .get(container)
                .ok_or(ZoneChangeError::UnknownContainer)?;
            (
                container.visibility,
                container.order,
                container.objects.as_slice(),
            )
        }
        None => (
            region.visibility,
            region.order,
            region.loose_objects.as_slice(),
        ),
    };
    let baseline = match visibility {
        VisibilityPolicy::Public => VisibilityScope::Public,
        VisibilityPolicy::OwnerOnly => VisibilityScope::Players(match region.scope {
            RegionScope::Player(player) => vec![player],
            RegionScope::Team(team) => game
                .teams
                .get(&team)
                .ok_or(ZoneChangeError::UnknownTeam)?
                .members
                .clone(),
            RegionScope::Shared | RegionScope::Flow(_) => vec![effective_owner],
        }),
        VisibilityPolicy::Hidden => VisibilityScope::Private,
        VisibilityPolicy::TopPublic => {
            if is_top(order, objects, object.id) {
                VisibilityScope::Public
            } else {
                VisibilityScope::Private
            }
        }
    };
    let mut viewers: BTreeSet<_> = match baseline {
        VisibilityScope::Players(players) => players.into_iter().collect(),
        VisibilityScope::Private => BTreeSet::new(),
        VisibilityScope::Public => return Ok(VisibilityScope::Public),
    };
    // Capture disclosure while the object and grant still exist. A zone exit
    // retires object grants; later control or knowledge cannot recreate this
    // permission. Partial grants do not authorize a complete retained record.
    viewers.extend(
        game.knowledge
            .viewers
            .iter()
            .filter_map(|(viewer, knowledge)| {
                (game.players.contains_key(viewer)
                    && knowledge.object_grants.iter().any(|grant| {
                        grant.game == object.game
                            && grant.object == object.id
                            && grant.facts.contains(super::KnowledgeMask::ALL)
                            && super::characteristics::duration_active(state, &grant.duration)
                    }))
                .then_some(*viewer)
            }),
    );
    Ok(if viewers.is_empty() {
        VisibilityScope::Private
    } else {
        VisibilityScope::Players(viewers.into_iter().collect())
    })
}

fn is_top(order: RegionOrder, objects: &[ObjectId], object: ObjectId) -> bool {
    match order {
        RegionOrder::TopAtStart => objects.first() == Some(&object),
        RegionOrder::TopAtEnd => objects.last() == Some(&object),
        RegionOrder::Cyclic | RegionOrder::Unordered => false,
    }
}
