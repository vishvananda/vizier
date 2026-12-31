//! Local authoring forks. These operations are never ordinary player commands.
use std::collections::BTreeSet;

use crate::DefinitionId;
use vizier_content_magic::PermanentType;
use vizier_core::{DeterministicRng, MatchId, ObjectId, PlayerId};

use super::{MagicEngine, PriorityGrantCause, semantic_setup::SemanticSetup};
use crate::state::{
    DamageState, GameInt, MagicEventKind, ObjectLocation, ObjectRole, PermanentState,
    PriorityState, RegionOrder, RegionPlacement, RegionReorderEvent, ZoneChangeRequest, ZoneKind,
};

#[path = "editor_action.rs"]
mod action;
#[path = "editor_definitions.rs"]
mod definitions;
#[path = "editor_display.rs"]
mod display;
pub use action::{EditorActionStatus, EditorRecordedAction, PositionAction};

#[path = "editor_setup.rs"]
mod setup;
pub use setup::{EditorSetupStart, PositionSetup};

#[path = "editor_turn.rs"]
mod turn;
pub use turn::{EditorTurnBoundary, EditorTurnHistory};
#[path = "editor_attachment.rs"]
mod attachment;
#[path = "editor_object.rs"]
mod object;
#[path = "editor_spell.rs"]
mod spell;
#[path = "editor_stack.rs"]
mod stack;
#[path = "editor_stack_targets.rs"]
mod stack_targets;
pub use attachment::{EditorAttachment, EditorAttachmentTarget};
pub use spell::{
    EditorPaidMana, EditorSpell, EditorSpellChoices, EditorSpellDiscovery, EditorSpellDivision,
    EditorSpellModes, EditorSpellUnavailable,
};
pub use stack_targets::{
    EditorStackTargetGroup, EditorStackTargetOptions, EditorTargetReplacement,
};

/// Outside-game cards have physical component identity, not runtime object IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorSideboardCard {
    Keep(crate::state::CardComponentId),
    Add(DefinitionId),
}

/// A game-owned subset of edits; unsupported state is retained or refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PositionEdit {
    PlayAction(EditorRecordedAction),
    /// Replace target slots, retaining counts, divisions, costs and all other choices.
    RetargetStack {
        object: ObjectId,
        groups: Vec<EditorTargetReplacement>,
    },
    ConstructSpell(EditorSpell),
    /// Create a copy on top, retaining the spell's choices; never cast it.
    CopyStackSpell {
        object: ObjectId,
        controller: PlayerId,
    },
    /// Copy an announced ability with its original choices and event context.
    CopyStackAbility {
        object: ObjectId,
        controller: PlayerId,
    },
    /// Exact bottom-to-top order; all current stack entries must be retained.
    ReorderStack {
        objects: Vec<ObjectId>,
    },
    /// Retire an entry from the authored position, without resolving it.
    RemoveStack {
        object: ObjectId,
    },
    Sideboard {
        player: PlayerId,
        cards: Vec<EditorSideboardCard>,
    },
    Attachment {
        object: ObjectId,
        target: Option<EditorAttachmentTarget>,
    },
    ObjectCounter {
        object: ObjectId,
        counter: vizier_content_magic::CounterKind,
        value: GameInt,
    },
    PlayerCounter {
        player: PlayerId,
        counter: vizier_content_magic::CounterKind,
        value: GameInt,
    },
    MarkedDamage {
        object: ObjectId,
        value: GameInt,
    },
    Owner {
        object: ObjectId,
        player: PlayerId,
    },
    Controller {
        object: ObjectId,
        player: PlayerId,
    },
    Turn {
        player: PlayerId,
        boundary: EditorTurnBoundary,
        history: EditorTurnHistory,
    },
    Add {
        definition: DefinitionId,
        owner: PlayerId,
        destination: EditorZone,
        placement: RegionPlacement,
    },
    Remove {
        object: ObjectId,
    },
    Life {
        player: PlayerId,
        value: GameInt,
    },
    Move {
        object: ObjectId,
        destination: EditorZone,
        placement: RegionPlacement,
    },
    Reorder {
        zone: EditorZone,
        objects: Vec<ObjectId>,
    },
    /// Recorded authoring shuffle; does not consume the match RNG stream.
    Shuffle {
        zone: EditorZone,
        seed: [u8; 32],
    },
    Tapped {
        object: ObjectId,
        value: bool,
    },
}

/// Private and shared zones cannot be confused by an optional player field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorZone {
    Library(PlayerId),
    Hand(PlayerId),
    Graveyard(PlayerId),
    Battlefield,
    Exile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionEditError {
    UnsafeBoundary,
    StaleRevision,
    Bounds,
    MissingPlayer,
    MissingObject,
    MissingDefinition,
    UnsupportedObject,
    InvalidOrder,
    InvalidPosition,
    InvalidFork,
    TurnStackNotEmpty,
    TurnPendingTriggers,
    TurnScheduledEffects,
    TurnHistoryPlayer,
    TurnCombatNotEmpty,
    TurnUnsupportedContext,
    InvalidProperty,
    InvalidAttachment,
    InvalidSideboard,
    InvalidStack,
    InvalidStackTargets,
    UnsupportedStackTargets,
    UnsupportedAction,
    InvalidActionRecord,
    UnsupportedSpellConstruction,
    InvalidSpellChoices,
    InvalidSpellPayment,
    DefinitionPackRelinked,
    DefinitionShapeUnsupported,
    DefinitionPendingWork,
    SetupContinuationRequired,
    SetupHandNotEmpty,
    SetupShortLibrary,
}

impl PositionEditError {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::UnsafeBoundary => "editor_unsafe_boundary",
            Self::StaleRevision => "editor_stale_revision",
            Self::Bounds => "editor_bounds",
            Self::MissingPlayer => "editor_missing_player",
            Self::MissingObject => "editor_missing_object",
            Self::MissingDefinition => "editor_missing_definition",
            Self::UnsupportedObject => "editor_unsupported_object",
            Self::InvalidOrder => "editor_invalid_order",
            Self::InvalidPosition => "editor_invalid_position",
            Self::InvalidFork => "editor_invalid_fork",
            Self::TurnStackNotEmpty => "editor_turn_stack_not_empty",
            Self::TurnPendingTriggers => "editor_turn_pending_triggers",
            Self::TurnScheduledEffects => "editor_turn_scheduled_effects",
            Self::TurnHistoryPlayer => "editor_turn_history_player",
            Self::TurnCombatNotEmpty => "editor_turn_combat_not_empty",
            Self::TurnUnsupportedContext => "editor_turn_unsupported_context",
            Self::InvalidProperty => "editor_invalid_property",
            Self::InvalidAttachment => "editor_invalid_attachment",
            Self::InvalidSideboard => "editor_invalid_sideboard",
            Self::InvalidStack => "editor_invalid_stack",
            Self::InvalidStackTargets => "editor_invalid_stack_targets",
            Self::UnsupportedStackTargets => "editor_unsupported_stack_targets",
            Self::UnsupportedAction => "editor_unsupported_action",
            Self::InvalidActionRecord => "editor_invalid_action_record",
            Self::UnsupportedSpellConstruction => "editor_unsupported_spell_construction",
            Self::InvalidSpellChoices => "editor_invalid_spell_choices",
            Self::InvalidSpellPayment => "editor_invalid_spell_payment",
            Self::DefinitionPackRelinked => "editor_definition_pack_relinked",
            Self::DefinitionShapeUnsupported => "editor_definition_shape_unsupported",
            Self::DefinitionPendingWork => "editor_definition_pending_work",
            Self::SetupContinuationRequired => "editor_setup_continuation_required",
            Self::SetupHandNotEmpty => "editor_setup_hand_not_empty",
            Self::SetupShortLibrary => "editor_setup_short_library",
        }
    }
}
impl std::fmt::Display for PositionEditError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.code())
    }
}
impl std::error::Error for PositionEditError {}

/// Full private draft. The owner must not pass it to a fair recipient bot.
/// Clones retain the source's immutable content and rules history. Applying a
/// batch replaces this draft only after every reducer/structural check passes.
#[derive(Clone)]
pub struct PositionDraft {
    engine: MagicEngine,
    source_match: MatchId,
    revision: u64,
}

impl MagicEngine {
    /// Capture an editable priority boundary without altering the source.
    ///
    /// # Errors
    /// Refuses open commands, boundary work, terminal states, subgames, nonempty combat
    /// and pending decisions. Exact checkpoint export remains available there.
    pub fn begin_position_edit(&self) -> Result<PositionDraft, PositionEditError> {
        if self.in_flight.is_some()
            || self.boundary_work.is_some()
            || !matches!(self.state.status(), crate::state::MatchStatus::InProgress)
            || !matches!(self.active_flow().priority, PriorityState::Window { .. })
            || self.state.active_game_id() != self.state.root_game
            || turn::has_combat_participants(self)
        {
            return Err(PositionEditError::UnsafeBoundary);
        }
        let mut engine = self.clone();
        rebase(&mut engine);
        Ok(PositionDraft {
            engine,
            source_match: self.match_id(),
            revision: 0,
        })
    }
}

impl PositionDraft {
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// Authoritative private state, not a reconstruction from table handles.
    #[must_use]
    pub fn engine(&self) -> &MagicEngine {
        &self.engine
    }

    /// Atomically apply setup edits and verified recorded actions. Setup edits
    /// do not invent gameplay events. Their rules consequences are evaluated
    /// before a recorded action, or when validating or forking the draft.
    ///
    /// # Errors
    /// Refuses stale revisions, oversized batches and invalid references.
    pub fn apply(
        &mut self,
        revision: u64,
        edits: &[PositionEdit],
    ) -> Result<(), PositionEditError> {
        if revision != self.revision {
            return Err(PositionEditError::StaleRevision);
        }
        let next = revision.checked_add(1).ok_or(PositionEditError::Bounds)?;
        if edits.is_empty() || edits.len() > 256 {
            return Err(PositionEditError::Bounds);
        }
        let commands = edits.iter().try_fold(0_usize, |count, edit| {
            count.checked_add(match edit {
                PositionEdit::PlayAction(record) => record.commands.len(),
                _ => 0,
            })
        });
        if commands.is_none_or(|count| count > action::MAX_ACTION_COMMANDS) {
            return Err(PositionEditError::Bounds);
        }
        let mut setup = SemanticSetup::new(self.engine.clone())
            .map_err(|_| PositionEditError::UnsafeBoundary)?;
        for edit in edits {
            apply_edit(&mut setup, edit)?;
        }
        let mut candidate = setup
            .finish_at_observed_boundary()
            .map_err(|_| PositionEditError::InvalidPosition)?;
        rebase(&mut candidate);
        self.engine = candidate;
        self.revision = next;
        Ok(())
    }

    /// Preview the normal rules consequences without replacing the draft.
    /// The returned engine is private inspection data, not a new play branch.
    ///
    /// # Errors
    /// Refuses stale revisions and normalization that cannot reach a supported
    /// boundary within the trusted setup budget.
    pub fn validate(&self, revision: u64) -> Result<MagicEngine, PositionEditError> {
        if revision != self.revision {
            return Err(PositionEditError::StaleRevision);
        }
        SemanticSetup::new(self.engine.clone())
            .and_then(SemanticSetup::finish)
            .map_err(|_| PositionEditError::InvalidPosition)
    }

    /// Construct a new playable root and run normal boundary validation.
    /// The draft and original branch survive validation failures unchanged.
    ///
    /// # Errors
    /// Refuses stale drafts, reuse of the source match identity and positions
    /// whose immediate rules consequences cannot reach a supported boundary.
    pub fn fork(&self, revision: u64, match_id: MatchId) -> Result<MagicEngine, PositionEditError> {
        if revision != self.revision {
            return Err(PositionEditError::StaleRevision);
        }
        if match_id == self.source_match || match_id == MatchId([0; 16]) {
            return Err(PositionEditError::InvalidFork);
        }
        let mut engine = self.engine.clone();
        engine.state.header.match_id = match_id;
        engine.state.rng = engine.state.rng.for_match_fork(match_id);
        rebase(&mut engine);
        SemanticSetup::new(engine)
            .and_then(SemanticSetup::finish)
            .map_err(|_| PositionEditError::InvalidPosition)
    }
}

fn rebase(engine: &mut MagicEngine) {
    engine.committed_hash = None;
    engine.batches.clear();
    engine.idempotency.clear();
    engine.journal_base_state = None;
    engine.had_committed_batch = false;
    engine.last_priority_grant_cause = PriorityGrantCause::TurnBoundary;
    engine.initial_state = super::share_state(engine.state.clone());
}

fn zone_location(
    engine: &MagicEngine,
    zone: EditorZone,
) -> Result<ObjectLocation, PositionEditError> {
    let (kind, player) = match zone {
        EditorZone::Library(player) => (ZoneKind::Library, Some(player)),
        EditorZone::Hand(player) => (ZoneKind::Hand, Some(player)),
        EditorZone::Graveyard(player) => (ZoneKind::Graveyard, Some(player)),
        EditorZone::Battlefield => (ZoneKind::Battlefield, None),
        EditorZone::Exile => (ZoneKind::Exile, None),
    };
    if player.is_some_and(|player| engine.player(player).is_none()) {
        return Err(PositionEditError::MissingPlayer);
    }
    Ok(engine.location(kind, player))
}

fn apply_edit(setup: &mut SemanticSetup, edit: &PositionEdit) -> Result<(), PositionEditError> {
    let engine = setup.engine();
    let event = match edit {
        PositionEdit::PlayAction(record) => return action::apply_record(setup, record),
        PositionEdit::ConstructSpell(value) => return spell::construct(setup, value),
        PositionEdit::CopyStackSpell { object, controller } => {
            return stack::copy_spell(setup, *object, *controller);
        }
        PositionEdit::CopyStackAbility { object, controller } => {
            return stack::copy_ability(setup, *object, *controller);
        }
        PositionEdit::RetargetStack { object, groups } => {
            return stack_targets::apply(setup, *object, groups);
        }
        PositionEdit::ReorderStack { objects } => return stack::reorder(setup, objects),
        PositionEdit::RemoveStack { object } => return stack::remove(setup, *object),
        PositionEdit::Sideboard { player, cards } => {
            return setup.edit_sideboard(*player, cards);
        }
        PositionEdit::Attachment { object, target } => {
            return attachment::apply(setup, *object, *target);
        }
        PositionEdit::ObjectCounter {
            object,
            counter,
            value,
        } => object::counter_event(engine, *object, *counter, *value),
        PositionEdit::PlayerCounter {
            player,
            counter,
            value,
        } => object::player_counter_event(engine, *player, *counter, *value),
        PositionEdit::MarkedDamage { object, value } => {
            object::damage_event(engine, *object, *value)
        }
        PositionEdit::Owner { object, player } => return object::owner(setup, *object, *player),
        PositionEdit::Controller { object, player } => {
            object::controller_event(engine, *object, *player)
        }
        PositionEdit::Turn {
            player,
            boundary,
            history,
        } => {
            return turn::apply(setup, *player, *boundary, *history);
        }
        PositionEdit::Add {
            definition,
            owner,
            destination,
            placement,
        } => {
            let location = zone_location(engine, *destination)?;
            validate_owner(engine, *owner, *destination)?;
            let role = destination_role(engine, *definition, *owner, *destination)?;
            return setup
                .add_physical_card(*definition, *owner, location, role, *placement)
                .map_err(|_| PositionEditError::InvalidPosition);
        }
        PositionEdit::Remove { object } => {
            ordinary_card(engine, *object)?;
            return setup
                .remove_physical_card(*object)
                .map_err(|_| PositionEditError::InvalidPosition);
        }
        PositionEdit::Life { player, value } => Ok(MagicEventKind::LifeChanged {
            game: engine.state.active_game_id(),
            player: *player,
            before: engine
                .player(*player)
                .ok_or(PositionEditError::MissingPlayer)?
                .life,
            after: *value,
        }),
        PositionEdit::Tapped { object, value } => {
            let card = engine
                .state
                .active_object(*object)
                .ok_or(PositionEditError::MissingObject)?;
            let ObjectRole::Permanent(before) = &card.role else {
                return Err(PositionEditError::UnsupportedObject);
            };
            let mut after = before.clone();
            after.tapped = *value;
            after.tap_state_epoch = engine.state.next_timestamp;
            Ok(MagicEventKind::PermanentChanged {
                object: *object,
                before: before.clone(),
                after,
                tapped_by: None,
            })
        }
        PositionEdit::Move {
            object,
            destination,
            placement,
        } => move_event(engine, *object, *destination, *placement),
        PositionEdit::Reorder { zone, objects } => reorder_event(engine, *zone, objects),
        PositionEdit::Shuffle { zone, seed } => {
            let location = zone_location(engine, *zone)?;
            let region = engine
                .active_game()
                .regions
                .get(location.region)
                .ok_or(PositionEditError::InvalidOrder)?;
            if !matches!(
                region.order,
                RegionOrder::TopAtEnd | RegionOrder::TopAtStart
            ) {
                return Err(PositionEditError::InvalidOrder);
            }
            if region.loose_objects.is_empty() {
                return Ok(());
            }
            let mut rng = DeterministicRng::new_domain(b"vizier-editor-shuffle-v1", b"", *seed, 0);
            let (objects, _) =
                super::shuffle::shuffled_objects(&region.loose_objects, &[], &mut rng)
                    .map_err(|_| PositionEditError::Bounds)?;
            reorder_event(engine, *zone, &objects)
        }
    }?;
    setup
        .stage(vec![event])
        .map_err(|_| PositionEditError::InvalidPosition)
}

fn ordinary_card(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<&crate::state::ObjectState, PositionEditError> {
    let card = engine
        .state
        .active_object(object)
        .ok_or(PositionEditError::MissingObject)?;
    if !matches!(card.role, ObjectRole::ZoneCard | ObjectRole::Permanent(_))
        || card
            .representation
            .card_like()
            .is_none_or(|card| card.components().len() != 1 || card.copy.is_some())
    {
        return Err(PositionEditError::UnsupportedObject);
    }
    Ok(card)
}

fn move_event(
    engine: &MagicEngine,
    object: ObjectId,
    destination: EditorZone,
    placement: RegionPlacement,
) -> Result<MagicEventKind, PositionEditError> {
    let card = ordinary_card(engine, object)?;
    let location = zone_location(engine, destination)?;
    if location == card.location {
        return Err(PositionEditError::InvalidOrder);
    }
    let owner = engine
        .owner(object)
        .ok_or(PositionEditError::UnsupportedObject)?;
    validate_owner(engine, owner, destination)?;
    let definition = card
        .representation
        .card_like()
        .and_then(crate::state::CardLikeRepresentation::card_definition)
        .ok_or(PositionEditError::UnsupportedObject)?;
    let role = destination_role(engine, definition, owner, destination)?;
    let request = ZoneChangeRequest::move_to(
        object,
        engine.state.active_game_id(),
        location,
        placement,
        role,
    );
    engine
        .zone_batch(&[request])
        .map(MagicEventKind::ZoneChanged)
        .map_err(|_| PositionEditError::InvalidPosition)
}

fn validate_owner(
    engine: &MagicEngine,
    owner: PlayerId,
    destination: EditorZone,
) -> Result<(), PositionEditError> {
    if engine.player(owner).is_none() {
        return Err(PositionEditError::MissingPlayer);
    }
    if matches!(destination, EditorZone::Library(player) | EditorZone::Hand(player) | EditorZone::Graveyard(player) if player != owner)
    {
        return Err(PositionEditError::InvalidPosition);
    }
    Ok(())
}

fn destination_role(
    engine: &MagicEngine,
    definition: DefinitionId,
    owner: PlayerId,
    destination: EditorZone,
) -> Result<ObjectRole, PositionEditError> {
    let card = engine
        .pack
        .get(definition)
        .ok_or(PositionEditError::MissingDefinition)?;
    let role = if destination == EditorZone::Battlefield {
        let face = engine
            .pack
            .catalog()
            .face(card.default_face)
            .ok_or(PositionEditError::MissingDefinition)?;
        let types = &engine.pack.catalog().registries.card_types;
        if !PermanentType::ALL
            .iter()
            .filter_map(|kind| types.id_for(kind.oracle_name()))
            .any(|kind| face.type_line.card_types.contains(&kind))
        {
            return Err(PositionEditError::UnsupportedObject);
        }
        ObjectRole::Permanent(PermanentState {
            base_controller: owner,
            controlled_since: engine.state.next_timestamp,
            tapped: false,
            tap_state_epoch: engine.state.next_timestamp,
            phased_out: false,
            damage: DamageState {
                marked: 0_i64.into(),
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: engine.state.next_timestamp,
            last_declared_attacker_turn: None,
        })
    } else {
        ObjectRole::ZoneCard
    };
    Ok(role)
}

fn reorder_event(
    engine: &MagicEngine,
    zone: EditorZone,
    objects: &[ObjectId],
) -> Result<MagicEventKind, PositionEditError> {
    let location = zone_location(engine, zone)?;
    let region = engine
        .active_game()
        .regions
        .get(location.region)
        .ok_or(PositionEditError::InvalidOrder)?;
    if !matches!(
        region.order,
        RegionOrder::TopAtEnd | RegionOrder::TopAtStart
    ) || objects.len() != region.loose_objects.len()
        || objects.iter().copied().collect::<BTreeSet<_>>()
            != region
                .loose_objects
                .iter()
                .copied()
                .collect::<BTreeSet<_>>()
    {
        return Err(PositionEditError::InvalidOrder);
    }
    let epoch = region
        .identity_epoch
        .checked_add(1)
        .ok_or(PositionEditError::Bounds)?;
    Ok(MagicEventKind::RegionReordered(RegionReorderEvent {
        game: engine.state.active_game_id(),
        region: location.region,
        before: region.loose_objects.to_vec(),
        after: objects.to_vec(),
        affected: objects.to_vec(),
        before_identity_epoch: region.identity_epoch,
        after_identity_epoch: epoch,
    }))
}

#[cfg(test)]
#[path = "editor_tests.rs"]
mod tests;
