use std::collections::BTreeSet;
use std::sync::Arc;

#[cfg(feature = "search-journal-experiment")]
#[path = "event_journal_experiment.rs"]
pub mod experiment;

use vizier_core::{JournalError, Undo, ValidateDomain};

#[path = "event_journal_storage.rs"]
mod storage;
use storage::Journal;

#[path = "event_journal_flow.rs"]
mod flow;

use super::{
    CommittedEvent, EventApplyError, MagicEventKind, MagicState, advance_event_cursor,
    apply_event_kind, chain_hash, commit_transaction_cursor, validate_event_cursor,
};
use crate::state::{
    AffectedSetPolicy, DamageRecipient, Duration, EffectKind, EffectState, MemoChange, MemoReads,
    ObjectReference, RelationEndpoint, RelationKind, RelationState, RulesSource,
    SOURCE_ATTACHMENT_SELECTOR, ZoneChangeBatch, ZoneKind,
};

/// What an event changed, for the memo, read from the state before the
/// event is applied: the objects whose own records it writes, cursors only,
/// or everything, when it can change what affects any object.
impl MagicState {
    #[inline]
    pub fn expires_rules_input(&self) -> bool {
        expires_rules_input(self)
    }

    /// These mutations exclusively move command/event cursors and cannot
    /// affect characteristics unless a timed rules input expires.
    #[inline]
    pub fn control_dependent_boundary(&self, kind: &MagicEventKind) -> bool {
        !matches!(memo_change(self, kind), MemoChange::Cursor) || expires_rules_input(self)
    }
}

fn memo_change(state: &MagicState, kind: &MagicEventKind) -> MemoChange {
    match kind {
        // A card that gains a static ability becomes a source that no
        // derivation of another object has read.
        MagicEventKind::ObjectDesignationsChanged { before, after, .. }
            if !crate::state::perpetual::granted_abilities(before)
                .eq(crate::state::perpetual::granted_abilities(after)) =>
        {
            MemoChange::Everything
        }
        MagicEventKind::ObjectCounterChanged { object, .. }
        | MagicEventKind::ObjectDesignationsChanged { object, .. }
        | MagicEventKind::RoomDoorsUnlocked { room: object, .. }
        | MagicEventKind::StackChoicesChanged { object, .. }
        | MagicEventKind::SpellControllerChanged { object, .. } => {
            MemoChange::objects_all(smallvec::smallvec![*object])
        }
        MagicEventKind::PermanentChanged {
            object,
            before,
            after,
            tapped_by: _,
        } => {
            let board = if before.base_controller == after.base_controller
                && before.controlled_since == after.controlled_since
                && before.phased_out == after.phased_out
                && before.battlefield_timestamp == after.battlefield_timestamp
            {
                if before.last_declared_attacker_turn == after.last_declared_attacker_turn {
                    MemoReads::TAP_DAMAGE
                } else {
                    MemoReads::TAP_DAMAGE
                        .union(MemoReads::COMBAT)
                        .union(MemoReads::TURN_FLOW)
                }
            } else {
                MemoReads::ALL
            };
            MemoChange::Objects {
                objects: smallvec::smallvec![*object],
                board,
            }
        }
        MagicEventKind::DamageChanged { object, .. } => MemoChange::Objects {
            objects: smallvec::smallvec![*object],
            board: MemoReads::TAP_DAMAGE,
        },
        MagicEventKind::DamageDealt(damage) => MemoChange::Objects {
            objects: damage
                .assignments
                .iter()
                .flat_map(|assignment| assignment.recipients.iter())
                .filter_map(|recipient| match recipient {
                    DamageRecipient::Object { object, .. } => Some(*object),
                    DamageRecipient::Player { .. } => None,
                })
                .collect(),
            board: MemoReads::TAP_DAMAGE
                .union(MemoReads::TURN_FLOW)
                .union(MemoReads::PLAYER_STATE),
        },
        MagicEventKind::ObjectKnowledgeGranted { grants, .. } => {
            MemoChange::objects_all(grants.iter().map(|grant| grant.object).collect())
        }
        // Priority, pending triggers, the resolving flag, draw attempts,
        // random draws and snapshots: nothing a derivation reads.
        MagicEventKind::PriorityChanged { .. }
        | MagicEventKind::PendingTriggersChanged { .. }
        | MagicEventKind::StackResolvingChanged { .. }
        | MagicEventKind::FailedDrawAttemptsChanged { .. }
        | MagicEventKind::RandomOutcome(_)
        | MagicEventKind::ObjectCoinFlip(_)
        | MagicEventKind::CalledCoinFlip(_)
        | MagicEventKind::RoomFullyUnlocked { .. }
        | MagicEventKind::EvidenceCollected { .. }
        | MagicEventKind::CardsLookedAt { .. }
        | MagicEventKind::Surveilled { .. }
        | MagicEventKind::KeywordActionPerformed { .. }
        | MagicEventKind::ObjectInformationCaptured(_) => MemoChange::Cursor,
        // Player/team state only: leaves isolated, structural, combat, and
        // turn-flow derivations intact.
        MagicEventKind::ManaChanged { .. }
        | MagicEventKind::LifeChanged { .. }
        | MagicEventKind::SpeedChanged { .. }
        | MagicEventKind::PlayerDesignationsChanged { .. }
        | MagicEventKind::ParticipationChanged { .. }
        | MagicEventKind::TeamParticipationChanged { .. }
        | MagicEventKind::PlayerCounterChanged { .. }
        | MagicEventKind::TeamCounterChanged { .. } => MemoChange::board(MemoReads::PLAYER_STATE),
        // Combat state only.
        MagicEventKind::CombatChanged { .. } => MemoChange::board(MemoReads::COMBAT),
        // Turn, step, phase, history, day/night, dungeons, and region
        // order: leaves isolated and pure structural derivations intact.
        MagicEventKind::TurnUsageChanged { .. }
        | MagicEventKind::RulesHistoryChanged { .. }
        | MagicEventKind::RulesHistoryAppended { .. }
        | MagicEventKind::DayNightChanged { .. }
        | MagicEventKind::DungeonProgressChanged { .. }
        | MagicEventKind::TurnChanged { .. }
        | MagicEventKind::FlowStatusChanged { .. }
        | MagicEventKind::ExecutionChanged { .. }
        | MagicEventKind::SchedulerChanged { .. }
        | MagicEventKind::MatchStatusChanged { .. }
        | MagicEventKind::RegionShuffled(_)
        | MagicEventKind::RegionReordered(_)
        | MagicEventKind::RegionRandomSelection(_) => MemoChange::board(MemoReads::TURN_FLOW),
        MagicEventKind::EffectCreated(effect) => effect_change(state, effect),
        MagicEventKind::EffectRemoved { before, .. }
        | MagicEventKind::RegenerationShieldUsed { before, .. } => effect_change(state, before),
        MagicEventKind::EffectChanged { before, after, .. } => {
            effect_change(state, before).join(effect_change(state, after))
        }
        MagicEventKind::RelationCreated(relation) => relation_change(relation),
        MagicEventKind::RelationRemoved { before, .. } => relation_change(before),
        MagicEventKind::ZoneChanged(batch) | MagicEventKind::CardsDrawn { cards: batch, .. } => {
            zone_change(state, batch)
        }
        // New objects, faces, copies, games and components can change what
        // affects any object.
        MagicEventKind::ObjectsMerged { .. }
        | MagicEventKind::OpeningHandChanged { .. }
        | MagicEventKind::InherentAbilityRemoved { .. }
        | MagicEventKind::ObjectCreated { .. }
        | MagicEventKind::CopyStateChanged { .. }
        | MagicEventKind::FaceStateChanged { .. }
        | MagicEventKind::CardSpecialized(_)
        | MagicEventKind::GameInstanceCreated(_)
        | MagicEventKind::GameInstanceStatusChanged { .. }
        | MagicEventKind::ComponentOwnerChanged { .. } => MemoChange::Everything,
    }
}

/// Advancing the event cursor can change characteristics and state-based inputs
/// without writing the affected record. Object designations may be read by an
/// isolated derivation, so expiration must also discard isolated memo entries.
/// This covers timed rules records, not the separate knowledge-grant deadlines
/// used by projection and observers; it is not an observer-validity predicate.
fn expires_rules_input(state: &MagicState) -> bool {
    let next = state.next_event;
    let expires =
        |duration: &Duration| matches!(duration, Duration::UntilEvent(event) if *event == next);
    if !state.effects().is_empty()
        && state
            .effects()
            .iter()
            .any(|(_, effect)| expires(&effect.duration))
    {
        return true;
    }
    if !state.relations().is_empty()
        && state
            .relations()
            .iter()
            .any(|(_, relation)| expires(&relation.duration))
    {
        return true;
    }
    for runtime in state.instances.live_runtimes() {
        let game = &runtime.state;
        if !game.designations.is_empty() && game.designations.iter().any(|d| expires(&d.duration)) {
            return true;
        }
        for player in game.players.values() {
            if !player.designations.is_empty()
                && player.designations.iter().any(|d| expires(&d.duration))
            {
                return true;
            }
        }
        if !game.teams.is_empty() {
            for team in game.teams.values() {
                if !team.designations.is_empty()
                    && team.designations.iter().any(|d| expires(&d.duration))
                {
                    return true;
                }
            }
        }
        if state.runtime_has_object_designation_expiring_at(runtime, next) {
            return true;
        }
    }
    false
}

/// An effect changes the characteristics of the objects it affects and
/// of nothing else; what read the board is stale in any case.
fn effect_change(state: &MagicState, effect: &EffectState) -> MemoChange {
    let EffectKind::Continuous(continuous) = &effect.kind else {
        return match &effect.kind {
            // A query effect can change what any rules query answers.
            EffectKind::Query(_) => MemoChange::Everything,
            EffectKind::Continuous(_) => unreachable!("matched above"),
            EffectKind::Replacement(_)
            | EffectKind::Prevention(_)
            | EffectKind::DelayedTrigger(_)
            | EffectKind::Scheduled(_) => MemoChange::board(MemoReads::ALL),
        };
    };
    // A granted ability may introduce a static source that affects objects
    // whose earlier, isolated derivations never read that source. Forget those
    // entries too when an ability-bearing continuous effect changes.
    if effect
        .captured
        .iter()
        .any(|value| matches!(value, crate::state::TypedValue::AbilityDefinition(_)))
    {
        return MemoChange::Everything;
    }
    let live = |objects: &[ObjectReference]| {
        objects
            .iter()
            .filter_map(|object| match object {
                ObjectReference::Live(object) => Some(*object),
                ObjectReference::LastKnown(_) => None,
            })
            .collect::<smallvec::SmallVec<_>>()
    };
    match &continuous.affected {
        AffectedSetPolicy::Locked(objects) | AffectedSetPolicy::LockedSpellToPermanent(objects) => {
            MemoChange::objects_all(live(objects))
        }
        AffectedSetPolicy::PerPart(parts) => {
            MemoChange::objects_all(parts.iter().flat_map(|part| live(&part.objects)).collect())
        }
        // What the source is attached to, as the effect index reads it, and
        // the source itself.
        AffectedSetPolicy::Dynamic(selector) if *selector == SOURCE_ATTACHMENT_SELECTOR => {
            let RulesSource::Object(ObjectReference::Live(source)) = effect.source else {
                return MemoChange::Everything;
            };
            let mut objects = smallvec::smallvec![source];
            objects.extend(
                state
                    .relations()
                    .in_game(effect.game)
                    .filter(|(_, relation)| {
                        relation.kind == RelationKind::Attachment
                            && relation.from == RelationEndpoint::Object(source)
                    })
                    .filter_map(|(_, relation)| match relation.to {
                        RelationEndpoint::Object(object) => Some(object),
                        _ => None,
                    }),
            );
            MemoChange::objects_all(objects)
        }
        AffectedSetPolicy::Dynamic(_) => MemoChange::Everything,
    }
}

/// A relation changes what the effects selecting by it affect: its
/// endpoints.
fn relation_change(relation: &RelationState) -> MemoChange {
    MemoChange::objects_all(
        [relation.from, relation.to]
            .into_iter()
            .filter_map(|endpoint| match endpoint {
                RelationEndpoint::Object(object) => Some(object),
                _ => None,
            })
            .collect(),
    )
}

/// A zone change writes the objects that move, and changes what affects
/// every object when a static source leaves or anything enters the
/// battlefield, which the pack alone can tell is a source.
fn zone_change(state: &MagicState, batch: &ZoneChangeBatch) -> MemoChange {
    if !batch.records.is_empty() {
        return MemoChange::Everything;
    }
    let mut objects = smallvec::SmallVec::new();
    for transition in &batch.transitions {
        if state.known_static_source(transition.old_object) != Some(false) {
            return MemoChange::Everything;
        }
        objects.push(transition.old_object);
        for successor in &transition.successors {
            let region = successor.to.location.region;
            if state.instances.region_kind(batch.game, region) != Some(ZoneKind::Battlefield) {
                objects.push(successor.object.id);
                continue;
            }
            return MemoChange::Everything;
        }
    }
    for relation in &batch.relations {
        objects.extend(relation_change(&relation.before).objects());
        if let Some(after) = &relation.new_relation {
            objects.extend(relation_change(after).objects());
        }
    }
    MemoChange::objects_all(objects)
}

struct MagicUndo(Box<dyn FnOnce(&mut MagicState)>);

impl Undo<MagicState> for MagicUndo {
    fn undo(self, state: &mut MagicState) {
        (self.0)(state);
        crate::state::forget_derived(state);
    }
}

/// Capacity admission over the transaction's staging attempts. Once an event
/// exceeds the bound, later attempts cannot erase that result; callers must
/// distinguish truncation from a rule failure after rolling the preview back.
enum JournalAdmission {
    WithinCapacity,
    CapacityExceeded,
}

pub struct EventTransaction<'a> {
    journal: Journal<'a>,
    transaction: crate::state::TransactionId,
    validate_domain: bool,
    /// Hash recording is independent of whether the journal retains inverses.
    hash_events: bool,
    /// Whether all staged events preserve the inputs of state-based actions.
    /// This is independent of characteristic-cache invalidation: a failed draw
    /// preserves characteristics but requires the empty-library loss check.
    preserves_state_based_inputs: bool,
    admission: JournalAdmission,
}

impl<'a> EventTransaction<'a> {
    #[must_use]
    #[inline]
    pub fn new(state: &'a mut MagicState, maximum_entries: usize) -> Self {
        let transaction = state.next_transaction;
        // Nothing has changed yet: what was derived from the state stands
        // until an event is staged, and every write accessor renews.
        Self {
            journal: Journal::new(state, maximum_entries),
            transaction,
            validate_domain: true,
            hash_events: true,
            preserves_state_based_inputs: true,
            admission: JournalAdmission::WithinCapacity,
        }
    }

    /// Starts a transaction on a disposable engine: production checks, no
    /// structural rescan, and no inverse kept for a rollback that never
    /// restores anything anyone reads again.
    #[must_use]
    #[inline]
    pub fn new_disposable(state: &'a mut MagicState, maximum_entries: usize) -> Self {
        #[cfg(feature = "search-journal-experiment")]
        if experiment::active(state) {
            let mut transaction = Self::new_production(state, maximum_entries);
            transaction.hash_events = false;
            return transaction;
        }
        let transaction = state.next_transaction;
        Self {
            journal: Journal::new_disposable(state, maximum_entries),
            transaction,
            validate_domain: false,
            hash_events: false,
            preserves_state_based_inputs: true,
            admission: JournalAdmission::WithinCapacity,
        }
    }

    /// Starts a production transaction. Event preconditions, arena identities,
    /// arithmetic, cursors, and journal rollback remain checked; only the
    /// whole-state structural rescan after the transaction is omitted.
    #[must_use]
    #[inline]
    pub fn new_production(state: &'a mut MagicState, maximum_entries: usize) -> Self {
        let mut transaction = Self::new(state, maximum_entries);
        transaction.validate_domain = false;
        transaction
    }

    #[must_use]
    #[inline]
    pub fn state(&self) -> &MagicState {
        self.journal.state()
    }

    #[must_use]
    #[inline]
    pub const fn validates_indexes(&self) -> bool {
        self.validate_domain
    }

    /// Whether the settled state before this transaction remains settled.
    /// Only events explicitly known to preserve state-based inputs qualify.
    #[must_use]
    #[inline]
    pub const fn preserves_state_based_inputs(&self) -> bool {
        self.preserves_state_based_inputs
    }

    /// Entries actually staged by this transaction, before they are released.
    #[must_use]
    #[inline]
    pub fn journal_entries(&self) -> usize {
        self.journal.len()
    }

    #[must_use]
    #[inline]
    pub const fn capacity_exceeded(&self) -> bool {
        matches!(self.admission, JournalAdmission::CapacityExceeded)
    }

    pub fn stage(&mut self, event: &CommittedEvent) -> Result<(), EventApplyError> {
        // The apply runs under a scratch epoch, so nothing derived from the
        // state half-applied lands in the epoch a parent still reads; then
        // the staged state inherits from the epoch before the event, less
        // what the event's kind says it changed.
        let span_memo = crate::state::profile::span("stage_memo");
        let before_derived = self.journal.state().memo_epoch.derived();
        let before_chars = self.journal.state().memo_epoch.characteristics();
        let before_shared = self.journal.state().memo_epoch.is_shared();
        let mut change = memo_change(self.journal.state(), &event.kind);
        let expires = change != MemoChange::Everything && expires_rules_input(self.journal.state());
        if expires {
            change = MemoChange::Everything;
        }
        self.preserves_state_based_inputs &= !expires
            && matches!(
                event.kind,
                MagicEventKind::PriorityChanged { .. }
                    | MagicEventKind::PendingTriggersChanged { .. }
                    | MagicEventKind::StackResolvingChanged { .. }
                    | MagicEventKind::RandomOutcome(_)
                    | MagicEventKind::ObjectCoinFlip(_)
                    | MagicEventKind::CalledCoinFlip(_)
                    | MagicEventKind::RoomFullyUnlocked { .. }
                    | MagicEventKind::EvidenceCollected { .. }
                    | MagicEventKind::CardsLookedAt { .. }
                    | MagicEventKind::Surveilled { .. }
                    | MagicEventKind::KeywordActionPerformed { .. }
                    | MagicEventKind::ObjectInformationCaptured(_)
            );
        crate::state::forget_derived(self.journal.state());
        drop(span_memo);
        let span_event = crate::state::profile::span("stage_event");
        let staged = stage_event(&mut self.journal, event, self.hash_events);
        drop(span_event);
        if matches!(staged, Err(EventApplyError::JournalCapacity)) {
            self.admission = JournalAdmission::CapacityExceeded;
        }
        if staged.is_ok() {
            let _span_inherit = crate::state::profile::span("stage_inherit");
            self.journal.state().memo_epoch.renew_after_with_sharing(
                before_derived,
                before_chars,
                before_shared,
                change,
            );
        }
        staged
    }

    #[inline]
    pub fn commit(self) -> Result<(), EventApplyError> {
        self.commit_with(|_| Ok(()))
    }

    /// Starts a pre-validated settled batch on a non-checked engine: captures
    /// the prior memo epoch once and enters a scratch epoch so intermediate
    /// events do not pay per-event memo renewal or expiration scans.
    #[inline]
    pub fn begin_settled(&mut self) -> (u64, u64, bool) {
        let before = (
            self.journal.state().memo_epoch.derived(),
            self.journal.state().memo_epoch.characteristics(),
            self.journal.state().memo_epoch.is_shared(),
        );
        crate::state::forget_derived(self.journal.state());
        before
    }

    #[must_use]
    #[inline]
    pub const fn hashes_events(&self) -> bool {
        self.hash_events
    }

    #[must_use]
    #[inline]
    pub const fn is_disposable(&self) -> bool {
        matches!(self.journal, Journal::Disposable(_))
    }

    /// Stages one event kind directly on a disposable, unhashed search
    /// transaction without constructing a `CommittedEvent`.
    #[inline]
    pub fn stage_settled_kind(
        &mut self,
        kind: &MagicEventKind,
        combined_change: &mut MemoChange,
    ) -> Result<vizier_core::EventSeq, EventApplyError> {
        debug_assert!(!self.hash_events && self.is_disposable());
        let change = memo_change(self.journal.state(), kind);
        *combined_change = std::mem::replace(combined_change, MemoChange::Cursor).join(change);
        let sequence = self.journal.state().next_event;
        let next_event = vizier_core::EventSeq(
            sequence
                .0
                .checked_add(1)
                .ok_or(EventApplyError::CursorOverflow)?,
        );
        let staged = self
            .journal
            .apply(
                |state| prepare_undo(state, kind),
                |state| {
                    apply_event_kind(state, kind, sequence)?;
                    state.next_event = next_event;
                    Ok(())
                },
            )
            .map_err(map_error);
        if matches!(staged, Err(EventApplyError::JournalCapacity)) {
            self.admission = JournalAdmission::CapacityExceeded;
        }
        staged?;
        Ok(sequence)
    }

    /// Applies `observations` directly onto `game`'s `rules_history` inside a
    /// disposable unhashed search transaction without allocating a
    /// `RulesHistoryAppended` event. Returns `Ok(Some(seq))` iff history changed.
    #[inline]
    pub fn stage_settled_history_in_place(
        &mut self,
        game: crate::state::GameInstanceId,
        observations: &[crate::state::HistoryObservation],
        combined_change: &mut MemoChange,
    ) -> Result<Option<vizier_core::EventSeq>, EventApplyError> {
        debug_assert!(!self.hash_events && self.is_disposable());
        if observations.is_empty() {
            return Ok(None);
        }
        let sequence = self.journal.state().next_event;
        let next_event = vizier_core::EventSeq(
            sequence
                .0
                .checked_add(1)
                .ok_or(EventApplyError::CursorOverflow)?,
        );
        let mut changed = false;
        let staged = self
            .journal
            .apply(
                |_| Err(EventApplyError::JournalCapacity),
                |state| {
                    let instance = state
                        .instances
                        .get_mut(game)
                        .ok_or(EventApplyError::UnknownGame)?;
                    changed = instance
                        .rules_history
                        .observe_batch_in_place(observations)
                        .map_err(|_| EventApplyError::Precondition)?;
                    if changed {
                        state.next_event = next_event;
                    }
                    Ok(())
                },
            )
            .map_err(map_error);
        if matches!(staged, Err(EventApplyError::JournalCapacity)) {
            self.admission = JournalAdmission::CapacityExceeded;
        }
        staged?;
        if changed {
            *combined_change = std::mem::replace(combined_change, MemoChange::Cursor)
                .join(MemoChange::board(MemoReads::TURN_FLOW));
            Ok(Some(sequence))
        } else {
            Ok(None)
        }
    }

    /// Stages one event inside a settled batch, folding its `MemoChange` into
    /// `combined_change` for a single renewal at commit time.
    #[inline]
    pub fn stage_settled(
        &mut self,
        event: &CommittedEvent,
        combined_change: &mut MemoChange,
    ) -> Result<(), EventApplyError> {
        let change = memo_change(self.journal.state(), &event.kind);
        *combined_change = std::mem::replace(combined_change, MemoChange::Cursor).join(change);
        let staged = stage_event(&mut self.journal, event, self.hash_events);
        if matches!(staged, Err(EventApplyError::JournalCapacity)) {
            self.admission = JournalAdmission::CapacityExceeded;
        }
        staged
    }

    /// Commits a settled batch with a single memo-epoch renewal across all
    /// staged events and the transaction cursor update.
    #[inline]
    pub fn commit_settled(
        mut self,
        before: (u64, u64, bool),
        combined_change: MemoChange,
    ) -> Result<(), EventApplyError> {
        debug_assert!(!self.validate_domain);
        let transaction = self.transaction;
        self.journal
            .apply(
                |state| Ok(cursor_undo(state)),
                |state| commit_transaction_cursor(state, transaction),
            )
            .map_err(map_error)?;
        self.journal.state().memo_epoch.renew_after_with_sharing(
            before.0,
            before.1,
            before.2,
            combined_change,
        );
        finish_journal(self.journal);
        Ok(())
    }

    /// Build a checked continuation against the committed cursors before
    /// releasing rollback ownership of the state.
    pub fn commit_with<T>(
        mut self,
        continuation: impl FnOnce(&MagicState) -> Result<T, EventApplyError>,
    ) -> Result<T, EventApplyError> {
        let transaction = self.transaction;
        let before_derived = self.journal.state().memo_epoch.derived();
        let before_chars = self.journal.state().memo_epoch.characteristics();
        let before_shared = self.journal.state().memo_epoch.is_shared();
        // Cursor undo/preparation and this reducer read no derived values or
        // cached full-state hashes. Renew once after the write, before exposing
        // the state to continuation or validation. Rollback still invalidates.
        self.journal
            .apply(
                |state| Ok(cursor_undo(state)),
                |state| commit_transaction_cursor(state, transaction),
            )
            .map_err(map_error)?;
        // The cursor commit writes bookkeeping no derivation reads.
        self.journal.state().memo_epoch.renew_after_with_sharing(
            before_derived,
            before_chars,
            before_shared,
            MemoChange::Cursor,
        );
        if self.validate_domain {
            self.journal
                .validate(|state| state.validate().map_err(EventApplyError::State))
                .map_err(map_error)?;
        }
        let result = continuation(self.journal.state())?;
        finish_journal(self.journal);
        Ok(result)
    }

    #[inline]
    pub fn persist_slice(self) {
        finish_journal(self.journal);
    }
}

fn finish_journal(journal: Journal<'_>) {
    #[cfg(feature = "search-journal-experiment")]
    if experiment::active(journal.state()) {
        experiment::retain(journal.commit_retaining());
        return;
    }
    journal.commit();
}

pub(super) fn apply_batch(
    state: &mut MagicState,
    events: &[CommittedEvent],
) -> Result<(), EventApplyError> {
    apply_batch_with_validation(state, events, true, None)
}

pub(super) fn apply_batch_production(
    state: &mut MagicState,
    events: &[CommittedEvent],
) -> Result<(), EventApplyError> {
    apply_batch_with_validation(state, events, false, None)
}

pub(super) fn apply_batch_pinned(
    state: &mut MagicState,
    events: &[CommittedEvent],
    catalog: &vizier_content_magic::DefinitionCatalog,
) -> Result<(), EventApplyError> {
    apply_batch_with_validation(state, events, false, Some(catalog))
}

fn apply_batch_with_validation(
    state: &mut MagicState,
    events: &[CommittedEvent],
    validate_domain: bool,
    catalog: Option<&vizier_content_magic::DefinitionCatalog>,
) -> Result<(), EventApplyError> {
    let expected_transaction = events
        .first()
        .map(|event| event.provenance.transaction)
        .ok_or(EventApplyError::EmptyBatch)?;
    let maximum_entries = events
        .len()
        .checked_mul(3)
        .and_then(|count| count.checked_add(1))
        .ok_or(EventApplyError::JournalCapacity)?;
    let mut transaction = if validate_domain {
        EventTransaction::new(state, maximum_entries)
    } else {
        EventTransaction::new_production(state, maximum_entries)
    };
    for event in events {
        if let Some(catalog) = catalog {
            crate::state::validate_pinned_event(transaction.state(), event, catalog)?;
        }
        transaction.stage(event)?;
    }
    if transaction.transaction != expected_transaction {
        return Err(EventApplyError::StaleEvent);
    }
    transaction.commit()
}

fn stage_event(
    journal: &mut Journal<'_>,
    event: &CommittedEvent,
    hash_events: bool,
) -> Result<(), EventApplyError> {
    validate_event_cursor(journal.state(), event)?;
    if let MagicEventKind::GameInstanceStatusChanged {
        game,
        before,
        after: crate::state::GameInstanceStatus::Retired { event: retired_at },
    } = &event.kind
    {
        journal
            .apply_exchange(
                |state| {
                    super::subgame::prepare_retirement(
                        state,
                        *game,
                        before,
                        *retired_at,
                        event.sequence,
                    )
                },
                |state, prepared| {
                    let runtime = state.instances.retire(prepared);
                    MagicUndo(Box::new(move |state| state.instances.restore_live(runtime)))
                },
            )
            .map_err(map_error)?;
    } else {
        journal
            .apply(
                |state| prepare_undo(state, &event.kind),
                |state| apply_event_kind(state, &event.kind, event.sequence),
            )
            .map_err(map_error)?;
    }
    journal
        .apply(
            |state| Ok(cursor_undo(state)),
            |state| advance_event_cursor(state, event),
        )
        .map_err(map_error)?;
    if !hash_events {
        // A disposable engine's event chain is never checked or replayed.
        return Ok(());
    }
    let event_chain_hash = chain_hash(journal.state().event_chain_hash, event);
    journal
        .apply(
            |state| Ok(hash_undo(state)),
            |state| {
                state.event_chain_hash = event_chain_hash;
                Ok(())
            },
        )
        .map_err(map_error)?;
    Ok(())
}

fn map_error(error: JournalError<EventApplyError>) -> EventApplyError {
    match error {
        JournalError::Domain(error) => error,
        JournalError::Aborted | JournalError::CapacityExceeded => EventApplyError::JournalCapacity,
    }
}

fn prepare_undo(
    state: &MagicState,
    mutation: &MagicEventKind,
) -> Result<MagicUndo, EventApplyError> {
    match mutation {
        MagicEventKind::InherentAbilityRemoved { .. } => {
            let before = state.clone();
            Ok(MagicUndo(Box::new(move |state| *state = before)))
        }
        MagicEventKind::ObjectInformationCaptured(snapshot) => {
            let id = snapshot.id;
            let length = state.last_known.len();
            Ok(MagicUndo(Box::new(move |state| {
                if state.last_known.len() > length {
                    Arc::make_mut(&mut state.last_known)
                        .rollback_append(id)
                        .expect("undo latest snapshot append");
                }
            })))
        }
        MagicEventKind::GameInstanceCreated(instance) => {
            let id = instance.id;
            if usize::try_from(id.index()).ok() != Some(state.instances.len()) {
                return Err(EventApplyError::IdentityMismatch);
            }
            Ok(MagicUndo(Box::new(move |state| {
                let _ = state.instances.rollback_insert(id);
            })))
        }
        MagicEventKind::RoomFullyUnlocked { .. }
        | MagicEventKind::EvidenceCollected { .. }
        | MagicEventKind::CardsLookedAt { .. }
        | MagicEventKind::Surveilled { .. }
        | MagicEventKind::KeywordActionPerformed { .. } => Ok(MagicUndo(Box::new(|_| {}))),
        MagicEventKind::RulesHistoryChanged { game, .. } => {
            let id = *game;
            let history = state
                .instances
                .get(id)
                .ok_or(EventApplyError::UnknownGame)?
                .rules_history
                .clone();
            Ok(MagicUndo(Box::new(move |state| {
                state
                    .instances
                    .get_mut(id)
                    .expect("undo game")
                    .rules_history = history;
            })))
        }
        MagicEventKind::RulesHistoryAppended { game, .. } => {
            let id = *game;
            let previous_len = state
                .instances
                .get(id)
                .ok_or(EventApplyError::UnknownGame)?
                .rules_history
                .facts
                .len();
            Ok(MagicUndo(Box::new(move |state| {
                let history = &mut state
                    .instances
                    .get_mut(id)
                    .expect("undo game")
                    .rules_history;
                history.facts.truncate(previous_len);
            })))
        }
        MagicEventKind::DungeonProgressChanged { game, .. } => {
            let id = *game;
            let before = state
                .instances
                .get(id)
                .ok_or(EventApplyError::UnknownGame)?
                .dungeons
                .clone();
            Ok(MagicUndo(Box::new(move |state| {
                state.instances.get_mut(id).expect("undo game").dungeons = before;
            })))
        }
        MagicEventKind::DayNightChanged { game, .. } => {
            let id = *game;
            let before = state
                .instances
                .get(id)
                .ok_or(EventApplyError::UnknownGame)?
                .day_night;
            Ok(MagicUndo(Box::new(move |state| {
                state.instances.get_mut(id).expect("undo game").day_night = before;
            })))
        }
        MagicEventKind::GameInstanceStatusChanged { game, .. } => {
            let id = *game;
            let status = state
                .instances
                .get(id)
                .ok_or(EventApplyError::UnknownGame)?
                .status
                .clone();
            Ok(MagicUndo(Box::new(move |state| {
                state.instances.get_mut(id).expect("undo game").status = status;
            })))
        }
        MagicEventKind::RegionShuffled(event) => {
            shuffle_undo(state, event.game).map_err(|_| EventApplyError::InvalidShuffle)
        }
        MagicEventKind::RegionReordered(event) => {
            game_state_undo(state, event.game).map_err(|_| EventApplyError::InvalidReorder)
        }
        MagicEventKind::RegionRandomSelection(_)
        | MagicEventKind::RandomOutcome(_)
        | MagicEventKind::ObjectCoinFlip(_)
        | MagicEventKind::CalledCoinFlip(_) => Ok(rng_undo(state)),
        MagicEventKind::DamageDealt(damage) => damage_undo(state, damage),
        MagicEventKind::CardsDrawn { cards, .. }
        | MagicEventKind::ZoneChanged(cards)
        | MagicEventKind::ObjectsMerged { spell: cards, .. } => Ok(zone_undo(state, cards)),
        MagicEventKind::ObjectCreated { object, .. } => object_creation_undo(state, object),
        MagicEventKind::ManaChanged { game, player, .. }
        | MagicEventKind::OpeningHandChanged { game, player, .. }
        | MagicEventKind::LifeChanged { game, player, .. }
        | MagicEventKind::SpeedChanged { game, player, .. }
        | MagicEventKind::TurnUsageChanged { game, player, .. }
        | MagicEventKind::FailedDrawAttemptsChanged { game, player, .. }
        | MagicEventKind::PlayerDesignationsChanged { game, player, .. }
        | MagicEventKind::ParticipationChanged { game, player, .. }
        | MagicEventKind::PlayerCounterChanged { game, player, .. } => {
            player_undo(state, *game, *player)
        }
        MagicEventKind::PermanentChanged { object, .. }
        | MagicEventKind::ObjectDesignationsChanged { object, .. }
        | MagicEventKind::RoomDoorsUnlocked { room: object, .. }
        | MagicEventKind::StackChoicesChanged { object, .. }
        | MagicEventKind::SpellControllerChanged { object, .. }
        | MagicEventKind::DamageChanged { object, .. }
        | MagicEventKind::ObjectCounterChanged { object, .. } => object_undo(state, *object, false),
        MagicEventKind::CopyStateChanged { object, .. }
        | MagicEventKind::FaceStateChanged { object, .. } => object_undo(state, *object, true),
        MagicEventKind::CardSpecialized(change) => {
            let object = object_undo(state, change.object, true)?;
            let component = component_undo(state, change.component)?;
            Ok(MagicUndo(Box::new(move |state| {
                (component.0)(state);
                (object.0)(state);
            })))
        }
        MagicEventKind::ComponentOwnerChanged { component, .. } => {
            component_undo(state, *component)
        }
        MagicEventKind::ObjectKnowledgeGranted { game, .. } => knowledge_undo(state, *game),
        MagicEventKind::TeamParticipationChanged { game, team, .. }
        | MagicEventKind::TeamCounterChanged { game, team, .. } => team_undo(state, *game, *team),
        MagicEventKind::EffectCreated(effect) => effect_creation_undo(state, effect),
        MagicEventKind::EffectRemoved { effect, .. }
        | MagicEventKind::RegenerationShieldUsed { effect, .. } => {
            effect_removal_undo(state, *effect)
        }
        MagicEventKind::EffectChanged { effect, .. } => effect_change_undo(state, *effect),
        MagicEventKind::RelationCreated(value) => {
            let id = state
                .relations()
                .next_ids(1)
                .map_err(|_| EventApplyError::Arena)?[0];
            if id != value.id {
                return Err(EventApplyError::IdentityMismatch);
            }
            let game = value.game;
            Ok(MagicUndo(Box::new(move |state| {
                if state.relations().get(id).is_some() {
                    state
                        .relations_mut()
                        .rollback_insert(id)
                        .expect("undo relation insertion");
                }
                state.invalidate_characteristic_effect_index_for(
                    game,
                    crate::state::CharacteristicIndexDirtyReason::Rollback,
                );
            })))
        }
        MagicEventKind::RelationRemoved { relation, .. } => {
            let id = *relation;
            let before = state
                .relations()
                .get(id)
                .ok_or(EventApplyError::Arena)?
                .clone();
            let game = before.game;
            Ok(MagicUndo(Box::new(move |state| {
                if state.relations().get(id).is_none() {
                    state
                        .relations_mut()
                        .rollback_remove(id, before)
                        .expect("undo relation removal");
                }
                state.invalidate_characteristic_effect_index_for(
                    game,
                    crate::state::CharacteristicIndexDirtyReason::Rollback,
                );
            })))
        }
        MagicEventKind::PriorityChanged { game, flow, .. } => {
            flow::priority_undo(state, *game, *flow)
        }
        MagicEventKind::CombatChanged { game, flow, .. } => flow::combat_undo(state, *game, *flow),
        MagicEventKind::StackResolvingChanged { game, flow, .. } => {
            flow::resolving_undo(state, *game, *flow)
        }
        MagicEventKind::FlowStatusChanged { game, flow, .. } => {
            flow::status_undo(state, *game, *flow)
        }
        MagicEventKind::TurnChanged { game, flow, .. } => flow::turn_undo(state, *game, *flow),
        MagicEventKind::PendingTriggersChanged { game, flow, .. } => {
            flow::pending_triggers_undo(state, *game, *flow)
        }
        MagicEventKind::ExecutionChanged { game, .. } => execution_undo(state, *game),
        MagicEventKind::SchedulerChanged { .. } => {
            let scheduler = state.scheduler.clone();
            Ok(MagicUndo(Box::new(move |state| {
                state.scheduler = scheduler;
            })))
        }
        MagicEventKind::MatchStatusChanged { .. } => {
            let status = state.status.clone();
            Ok(MagicUndo(Box::new(move |state| state.status = status)))
        }
    }
}

fn knowledge_undo(
    state: &MagicState,
    game: super::GameInstanceId,
) -> Result<MagicUndo, EventApplyError> {
    let before = state
        .instances
        .get(game)
        .ok_or(EventApplyError::UnknownGame)?
        .knowledge
        .clone();
    Ok(MagicUndo(Box::new(move |state| {
        state.instances.get_mut(game).expect("undo game").knowledge = before;
    })))
}

fn component_undo(
    state: &MagicState,
    component: super::CardComponentId,
) -> Result<MagicUndo, EventApplyError> {
    let before = state
        .components
        .get(component)
        .cloned()
        .ok_or(EventApplyError::UnknownComponent)?;
    Ok(MagicUndo(Box::new(move |state| {
        *Arc::make_mut(&mut state.components)
            .get_mut(component)
            .expect("undo component") = before;
    })))
}

fn damage_undo(
    state: &MagicState,
    damage: &super::DamageEvent,
) -> Result<MagicUndo, EventApplyError> {
    let mut player_keys = BTreeSet::new();
    let mut object_ids = BTreeSet::new();
    let mut commander_games = BTreeSet::new();
    for assignment in &damage.assignments {
        let commander = super::super::commander::damage_components(state, assignment)
            .next()
            .is_some();
        for recipient in &assignment.recipients {
            match recipient {
                super::DamageRecipient::Player { game, player, .. } => {
                    player_keys.insert((*game, *player));
                    if commander {
                        commander_games.insert(*game);
                    }
                }
                super::DamageRecipient::Object { object, .. } => {
                    object_ids.insert(*object);
                }
            }
        }
    }
    let players = player_keys
        .into_iter()
        .map(|(game, player)| {
            state
                .instances
                .get(game)
                .and_then(|instance| instance.players.get(&player))
                .cloned()
                .map(|value| (game, player, value))
                .ok_or(EventApplyError::UnknownPlayer)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let objects = object_ids
        .into_iter()
        .map(|object| {
            state
                .objects()
                .get(object)
                .cloned()
                .map(|value| (object, value))
                .ok_or(EventApplyError::UnknownObject)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let commander_history = commander_history_undo(state, commander_games);
    Ok(MagicUndo(Box::new(move |state| {
        commander_history.undo(state);
        for (game, player, value) in players {
            *state
                .instances
                .get_mut(game)
                .and_then(|instance| instance.players.get_mut(&player))
                .expect("journaled player remains present") = value;
        }
        for (object, value) in objects {
            *state
                .objects_mut()
                .get_mut(object)
                .expect("journaled object remains present") = value;
        }
    })))
}

fn player_undo(
    state: &MagicState,
    game: crate::state::GameInstanceId,
    player: vizier_core::PlayerId,
) -> Result<MagicUndo, EventApplyError> {
    let before = state
        .instances
        .get(game)
        .and_then(|instance| instance.players.get(&player))
        .cloned()
        .ok_or(EventApplyError::UnknownPlayer)?;
    Ok(MagicUndo(Box::new(move |state| {
        *state
            .instances
            .get_mut(game)
            .and_then(|instance| instance.players.get_mut(&player))
            .expect("journaled player remains present") = before;
    })))
}

fn object_undo(
    state: &MagicState,
    object: vizier_core::ObjectId,
    representation_changed: bool,
) -> Result<MagicUndo, EventApplyError> {
    let before = state
        .objects()
        .get(object)
        .cloned()
        .ok_or(EventApplyError::UnknownObject)?;
    let game = before.game;
    Ok(MagicUndo(Box::new(move |state| {
        *state
            .objects_mut()
            .get_mut(object)
            .expect("journaled object remains present") = before;
        if representation_changed {
            state.invalidate_static_contribution_source_index_in(game);
        }
    })))
}

fn team_undo(
    state: &MagicState,
    game: crate::state::GameInstanceId,
    team: crate::state::TeamId,
) -> Result<MagicUndo, EventApplyError> {
    let before = state
        .instances
        .get(game)
        .and_then(|instance| instance.teams.get(&team))
        .cloned()
        .ok_or(EventApplyError::UnknownTeam)?;
    Ok(MagicUndo(Box::new(move |state| {
        *state
            .instances
            .get_mut(game)
            .and_then(|instance| instance.teams.get_mut(&team))
            .expect("journaled team remains present") = before;
    })))
}

fn execution_undo(
    state: &MagicState,
    game: crate::state::GameInstanceId,
) -> Result<MagicUndo, EventApplyError> {
    let before = state
        .instances
        .get(game)
        .map(|instance| instance.execution.clone())
        .ok_or(EventApplyError::UnknownGame)?;
    Ok(MagicUndo(Box::new(move |state| {
        state
            .instances
            .get_mut(game)
            .expect("journaled game remains present")
            .execution = before;
    })))
}

fn zone_undo(state: &MagicState, batch: &super::ZoneChangeBatch) -> MagicUndo {
    let games = batch.entity_games();
    let commander_history = commander_history_undo(
        state,
        batch
            .transitions
            .iter()
            .filter(|transition| super::super::commander::is_command_origin(state, transition))
            .map(|transition| transition.last_known.game)
            .collect(),
    );
    // Outside-pool membership changes no entity payload or candidate index.
    // Retain the owning game state without cloning its runtime stores/caches.
    let pools = batch
        .outside_pool_games(state)
        .difference(&games)
        .filter_map(|game| {
            state
                .instances
                .get(*game)
                .cloned()
                .map(|value| (*game, value))
        })
        .collect::<Vec<_>>();
    let runtimes = games
        .into_iter()
        .filter_map(|game| {
            state
                .instances
                .runtime(game)
                .cloned()
                .map(|value| (game, value))
        })
        .collect::<Vec<_>>();
    let components = state.components.clone();
    let object_directory = state.object_directory.clone();
    let effect_directory = state.effect_directory.clone();
    let relation_directory = state.relation_directory.clone();
    let last_known = state.last_known.clone();
    let record_directory = state.record_directory.clone();
    MagicUndo(Box::new(move |state| {
        commander_history.undo(state);
        for (game, runtime) in runtimes {
            *state.instances.runtime_mut(game).expect("journaled game") = runtime;
        }
        for (game, before) in pools {
            *state
                .instances
                .get_mut(game)
                .expect("journaled outside pool") = before;
        }
        state.components = components;
        state.object_directory = object_directory;
        state.effect_directory = effect_directory;
        state.relation_directory = relation_directory;
        state.last_known = last_known;
        state.record_directory = record_directory;
    }))
}

fn commander_history_undo(
    state: &MagicState,
    games: BTreeSet<crate::state::GameInstanceId>,
) -> MagicUndo {
    let previous = games
        .into_iter()
        .filter_map(|game| {
            state
                .instances
                .get(game)
                .map(|value| (game, value.commander_history.clone()))
        })
        .collect::<Vec<_>>();
    MagicUndo(Box::new(move |state| {
        for (game, history) in previous {
            state
                .instances
                .get_mut(game)
                .expect("journaled game")
                .commander_history = history;
        }
    }))
}

fn shuffle_undo(
    state: &MagicState,
    game: super::GameInstanceId,
) -> Result<MagicUndo, EventApplyError> {
    let game = game_state_undo(state, game)?;
    let rng = state.rng;
    Ok(MagicUndo(Box::new(move |state| {
        game.undo(state);
        state.rng = rng;
    })))
}

fn game_state_undo(
    state: &MagicState,
    game: super::GameInstanceId,
) -> Result<MagicUndo, EventApplyError> {
    let before = state
        .instances
        .get(game)
        .cloned()
        .ok_or(EventApplyError::UnknownGame)?;
    Ok(MagicUndo(Box::new(move |state| {
        *state.instances.get_mut(game).expect("journaled game") = before;
    })))
}

fn rng_undo(state: &MagicState) -> MagicUndo {
    let rng = state.rng;
    MagicUndo(Box::new(move |state| state.rng = rng))
}

fn object_creation_undo(
    state: &MagicState,
    object: &super::ObjectState,
) -> Result<MagicUndo, EventApplyError> {
    let inserted = state
        .objects()
        .next_ids(1)
        .map_err(|_| EventApplyError::Arena)?
        .into_iter()
        .next()
        .ok_or(EventApplyError::Arena)?;
    let expected = object.id;
    let next_trigger = state.next_trigger;
    let mut components = Vec::new();
    let mut pools = std::collections::BTreeMap::new();
    if let Some(card) = object.representation.card_like() {
        for id in card.components() {
            if let Some(component) = state.components.get(*id) {
                components.push((*id, component.current_object));
            }
            if let Some((game, player)) = state.outside_component_pool(object.game, *id) {
                pools.entry((game, player)).or_insert_with(|| {
                    state.instances.get(game).expect("resolved pool").players[&player]
                        .outside_game
                        .clone()
                });
            }
        }
    }
    Ok(MagicUndo(Box::new(move |state| {
        state.next_trigger = next_trigger;
        for (id, object) in components {
            Arc::make_mut(&mut state.components)
                .get_mut(id)
                .expect("journaled component")
                .current_object = object;
        }
        for ((game, player), pool) in pools {
            state
                .instances
                .get_mut(game)
                .expect("journaled pool")
                .players
                .get_mut(&player)
                .expect("journaled player")
                .outside_game = pool;
        }
        let Some(created) = state.objects().get(inserted).cloned() else {
            return;
        };
        if inserted == expected {
            let _ = super::super::remove_membership(state, &created);
        }
        state
            .objects_mut()
            .rollback_insert(inserted)
            .expect("journaled object insertion is the allocator frontier");
        state.invalidate_static_contribution_source_index_in(created.game);
    })))
}

fn effect_creation_undo(
    state: &MagicState,
    effect: &super::EffectState,
) -> Result<MagicUndo, EventApplyError> {
    let game = effect.game;
    let inserted = state
        .effects()
        .next_ids(1)
        .map_err(|_| EventApplyError::Arena)?
        .into_iter()
        .next()
        .ok_or(EventApplyError::Arena)?;
    Ok(MagicUndo(Box::new(move |state| {
        if state.effects().get(inserted).is_none() {
            return;
        }
        state
            .effects_mut()
            .rollback_insert(inserted)
            .expect("journaled effect insertion is the allocator frontier");
        invalidate_effect_indexes(state, game);
    })))
}

fn effect_removal_undo(
    state: &MagicState,
    effect: super::EffectId,
) -> Result<MagicUndo, EventApplyError> {
    let before = state
        .effects()
        .get(effect)
        .cloned()
        .ok_or(EventApplyError::Precondition)?;
    let game = before.game;
    Ok(MagicUndo(Box::new(move |state| {
        if state.effects().get(effect).is_some() {
            return;
        }
        state
            .effects_mut()
            .rollback_remove(effect, before)
            .expect("journaled effect removal is the allocator frontier");
        invalidate_effect_indexes(state, game);
    })))
}

fn effect_change_undo(
    state: &MagicState,
    effect: super::EffectId,
) -> Result<MagicUndo, EventApplyError> {
    let before = state
        .effects()
        .get(effect)
        .cloned()
        .ok_or(EventApplyError::Arena)?;
    let game = before.game;
    Ok(MagicUndo(Box::new(move |state| {
        if let Some(current) = state.effects_mut().get_mut(effect) {
            *current = before;
        }
        invalidate_effect_indexes(state, game);
    })))
}

fn invalidate_effect_indexes(state: &mut MagicState, game: super::GameInstanceId) {
    super::indexes::invalidate_effects(
        state,
        game,
        crate::state::CharacteristicIndexDirtyReason::Rollback,
    );
}

fn cursor_undo(state: &MagicState) -> MagicUndo {
    let revision = state.revision;
    let next_event = state.next_event;
    let next_transaction = state.next_transaction;
    let next_timestamp = state.next_timestamp;
    MagicUndo(Box::new(move |state| {
        state.revision = revision;
        state.next_event = next_event;
        state.next_transaction = next_transaction;
        state.next_timestamp = next_timestamp;
    }))
}

fn hash_undo(state: &MagicState) -> MagicUndo {
    let event_chain_hash = state.event_chain_hash;
    MagicUndo(Box::new(move |state| {
        state.event_chain_hash = event_chain_hash;
    }))
}
