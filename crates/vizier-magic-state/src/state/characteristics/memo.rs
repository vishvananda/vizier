//! Derived characteristics remembered for as long as a state's content lasts.
//!
//! A projection or a rules query derives the same object's characteristics
//! many times over while the state cannot change, and a forked engine reads
//! a state whose content its parent already derived from. Every state
//! carries an epoch: each mutation renews it, and a clone shares it, since a
//! clone's content is its parent's until either changes. What is derived
//! from a state is kept under its epoch, so nothing stale is ever read and
//! nothing enters a snapshot, clone or event.
//!
//! Cursor-only events keep the same derived epoch while advancing a separate
//! mutation epoch for full-state hashes and cursor-sensitive queries, unless
//! the event expires a timed rules record. Expiration drops every derived
//! answer, including isolated entries that read their own timed designations.
//! Other cursor changes allocate no memo layers or inherited answers.
//!
//! A renewal need not forget everything. The event journal knows what an
//! event changed, and a derivation knows what it read: one that read only
//! its own object and the card pack is *isolated*, and survives every change
//! that leaves its object alone; one that read other objects, effects or
//! the flow is *board-dependent*, and survives only a change to cursors.
//! A renewed epoch therefore inherits from the epoch it replaced, less what
//! the change dropped, and a lookup that misses walks up to the epochs it
//! inherits from. Checked execution re-derives each cached answer for the
//! current epoch before trusting it, following the same rule for its inputs.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::hash::Hash;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use vizier_content_magic::ProgramId;
use vizier_core::{ObjectId, PlayerId};

use super::static_granted::GrantedStatics;
use super::{CharacteristicError, CurrentCharacteristics, MagicState, PermanentSetCharacteristics};
use crate::state::fast_hash::FastMap;
#[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
use crate::state::profile::memo as profile;
use crate::state::{GameInstanceId, Timestamp};

static NEXT_EPOCH: AtomicU64 = AtomicU64::new(1);

fn fresh_epoch() -> u64 {
    NEXT_EPOCH.fetch_add(1, Ordering::Relaxed)
}

/// Which content a state has: renewed by every mutation, shared by a clone.
/// It is not part of the state's identity, equality or encoding.
pub struct MemoEpoch {
    mutation: AtomicU64,
    derived: AtomicU64,
    /// Characteristic-memo epoch, which may coalesce in place on exclusive
    /// object changes while `derived` still advances for full-board caches
    /// such as `payment_memo`.
    characteristics: AtomicU64,
    /// True once another `MemoEpoch` may observe `characteristics` (cloned from
    /// or into this epoch). When false, no other state or memo layer references
    /// `characteristics`, so an object/board change can update the current memo
    /// in place, under its next epoch, instead of inserting and evicting
    /// another inheritance layer.
    shared: AtomicBool,
}

impl MemoEpoch {
    #[must_use]
    #[inline]
    pub fn fresh() -> Self {
        let epoch = fresh_epoch();
        Self {
            mutation: AtomicU64::new(epoch),
            derived: AtomicU64::new(epoch),
            characteristics: AtomicU64::new(epoch),
            shared: AtomicBool::new(false),
        }
    }

    #[inline]
    pub fn get(&self) -> u64 {
        self.mutation.load(Ordering::Relaxed)
    }

    /// Rule inputs, shared across cursor-only events. Full-state caches must
    /// use `get` instead: cursors still change the state's canonical identity.
    #[inline]
    pub fn derived(&self) -> u64 {
        self.derived.load(Ordering::Relaxed)
    }

    /// Characteristic memo key, shared across cursor-only events and selectively
    /// pruned in place on exclusive object changes.
    #[inline]
    pub fn characteristics(&self) -> u64 {
        self.characteristics.load(Ordering::Relaxed)
    }

    #[inline]
    pub fn is_shared(&self) -> bool {
        self.shared.load(Ordering::Relaxed)
    }

    /// The content is about to change, or has, in a way nothing derived
    /// survives.
    #[inline]
    pub fn renew(&self) {
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        crate::state::profile::record_memo_renewal();
        let next = fresh_epoch();
        self.mutation.store(next, Ordering::Relaxed);
        self.derived.store(next, Ordering::Relaxed);
        self.characteristics.store(next, Ordering::Relaxed);
        self.shared.store(false, Ordering::Relaxed);
    }

    /// The content changed as `change` says since it was at `before`: what
    /// the change could not have touched is inherited from that epoch.
    #[cfg(any(test, feature = "test-support"))]
    #[inline]
    pub fn renew_after(&self, before: u64, change: Change) {
        self.renew_after_with_sharing(before, before, true, change);
    }

    /// Renews after an event, coalescing characteristic memos in place into
    /// `before_characteristics` when no other state shares it, while always
    /// advancing `derived` on non-cursor changes for external board caches.
    #[inline]
    pub fn renew_after_with_sharing(
        &self,
        before_derived: u64,
        before_characteristics: u64,
        before_shared: bool,
        change: Change,
    ) {
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        crate::state::profile::record_memo_renewal();
        let next = fresh_epoch();
        self.mutation.store(next, Ordering::Relaxed);
        match change {
            Change::Cursor => {
                self.derived.store(before_derived, Ordering::Relaxed);
                self.characteristics
                    .store(before_characteristics, Ordering::Relaxed);
                self.shared.store(before_shared, Ordering::Relaxed);
            }
            Change::Everything => {
                self.derived.store(next, Ordering::Relaxed);
                self.characteristics.store(next, Ordering::Relaxed);
                self.shared.store(false, Ordering::Relaxed);
            }
            Change::Objects { objects, board } => {
                self.derived.store(next, Ordering::Relaxed);
                let chars = MEMOS.with_borrow_mut(|memos| {
                    memos.inherit_or_coalesce(
                        next,
                        before_characteristics,
                        !before_shared,
                        objects,
                        board,
                    )
                });
                self.characteristics.store(chars, Ordering::Relaxed);
                self.shared.store(false, Ordering::Relaxed);
            }
        }
    }
}

impl Clone for MemoEpoch {
    fn clone(&self) -> Self {
        self.shared.store(true, Ordering::Relaxed);
        Self {
            mutation: AtomicU64::new(self.get()),
            derived: AtomicU64::new(self.derived()),
            characteristics: AtomicU64::new(self.characteristics()),
            shared: AtomicBool::new(true),
        }
    }
}

impl Default for MemoEpoch {
    fn default() -> Self {
        Self::fresh()
    }
}

impl std::fmt::Debug for MemoEpoch {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("MemoEpoch")
    }
}

impl PartialEq for MemoEpoch {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for MemoEpoch {}

// A single record write or zone transition usually names one or two objects.
type ChangedObjects = smallvec::SmallVec<[ObjectId; 2]>;

/// What a mutation changed, as the event journal classifies it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Cursors and flow bookkeeping only: nothing derived is stale.
    Cursor,
    /// These objects' own records and the named board read families.
    /// Isolated entries for other objects and board entries whose read
    /// bits are disjoint from `board` survive.
    Objects {
        objects: ChangedObjects,
        board: Reads,
    },
    /// Anything: nothing derived survives.
    Everything,
}

impl Change {
    /// These objects changed and every board-dependent read is stale.
    pub(crate) const fn objects_all(objects: ChangedObjects) -> Self {
        Self::Objects {
            objects,
            board: Reads::ALL,
        }
    }

    /// No individual object record changed, only the named board read families.
    pub(crate) fn board(board: Reads) -> Self {
        Self::Objects {
            objects: ChangedObjects::new(),
            board,
        }
    }

    /// What both changes together changed.
    #[inline]
    pub fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Everything, _) | (_, Self::Everything) => Self::Everything,
            (Self::Cursor, change) | (change, Self::Cursor) => change,
            (
                Self::Objects {
                    objects: mut left,
                    board: left_board,
                },
                Self::Objects {
                    objects: right,
                    board: right_board,
                },
            ) => {
                left.extend(right);
                Self::Objects {
                    objects: left,
                    board: left_board.union(right_board),
                }
            }
        }
    }

    /// The objects this change wrote; none for a cursor change, and none
    /// for everything, which no list describes.
    #[inline]
    pub fn objects(self) -> ChangedObjects {
        match self {
            Self::Objects { objects, .. } => objects,
            Self::Cursor | Self::Everything => ChangedObjects::new(),
        }
    }
}

/// Bitmask of non-self board facts a derivation read, which decides what it
/// survives. Zero (`ISOLATED`) means its own object's record and the card pack
/// alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Reads(u8);

impl Reads {
    /// Its own object's record and the card pack alone.
    pub const ISOLATED: Self = Self(0);
    /// Objects, zones, effects, relations, counters, designations, copy/face,
    /// and static-contribution source sets.
    pub const STRUCTURE: Self = Self(1 << 0);
    /// Permanent tap state or marked damage on another object.
    pub const TAP_DAMAGE: Self = Self(1 << 1);
    /// Combat state (attackers, blockers, combat phase membership).
    pub const COMBAT: Self = Self(1 << 2);
    /// Turn/step/phase, turn usage, rules history, day/night, speed, dungeons,
    /// and region order.
    pub const TURN_FLOW: Self = Self(1 << 3);
    /// Player/team life, mana, counters, designations, and participation.
    pub const PLAYER_STATE: Self = Self(1 << 4);
    /// Conservative superset of every board read family.
    pub const ALL: Self = Self(0b1_1111);

    #[inline]
    pub const fn is_isolated(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[inline]
    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }
}

/// A controller and when its uninterrupted control began.
type Controller = (Option<PlayerId>, Option<Timestamp>);

#[derive(Clone)]
struct Entry<T> {
    value: T,
    reads: Reads,
    /// A proof uses the full mutation epoch, even when a cursor event keeps
    /// the same derived epoch. This also checks that the reuse was valid.
    verified_epoch: u64,
}

/// What a renewal dropped from the epoch it inherits.
struct Dropped {
    /// Sorted, so a lookup asks by binary search.
    objects: ChangedObjects,
    board: Reads,
}

struct Inherited {
    epoch: u64,
    dropped: Dropped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct EarlyWithoutStatic(Arc<CurrentCharacteristics>);

#[derive(Clone, Debug, PartialEq, Eq)]
struct WithoutStatic(Arc<CurrentCharacteristics>);

#[derive(Clone, Debug, PartialEq, Eq)]
struct BeforeAbilities(Arc<CurrentCharacteristics>);

type VariableRange = (i64, i64, Vec<i64>);

/// A source, its count program and the register that holds the count.
type StaticValueKey = (ObjectId, ProgramId, u16);

#[derive(Default)]
struct ColdTables {
    without_static: FastMap<ObjectId, Entry<WithoutStatic>>,
    early_without_static: FastMap<ObjectId, Entry<EarlyWithoutStatic>>,
    /// What the guard program of a static ability reads of an object.
    before_abilities: FastMap<ObjectId, Entry<BeforeAbilities>>,
    /// What a permanent is before layer 7, as every permanent-set
    /// predicate, count and static-source scan reads it: derived once per
    /// object per state rather than once per pair it takes part in.
    before_power_toughness: FastMap<ObjectId, Entry<PermanentSetCharacteristics>>,
    /// The payable range of `X` for a player's announcement, by the hash
    /// of the announcement's subject. Always board-dependent.
    variable_ranges: FastMap<(PlayerId, u64), Option<VariableRange>>,
    /// What a static ability's count program counted, by its source. Always
    /// board-dependent.
    static_values: FastMap<StaticValueKey, i64>,
    /// The permanents with a granted static ability, by game. Always
    /// board-dependent.
    granted_statics: FastMap<GameInstanceId, Arc<GrantedStatics>>,
    /// The greatest or smallest number among the present objects that a
    /// static ability compares with, by game and test, and the mutation epoch
    /// that proved it. Always board-dependent.
    present_bounds: FastMap<(GameInstanceId, u64), (Option<i64>, u64)>,
}

impl ColdTables {
    fn is_empty(&self) -> bool {
        self.without_static.is_empty()
            && self.early_without_static.is_empty()
            && self.before_abilities.is_empty()
            && self.before_power_toughness.is_empty()
            && self.variable_ranges.is_empty()
            && self.static_values.is_empty()
            && self.granted_statics.is_empty()
            && self.present_bounds.is_empty()
    }

    fn clear_answers(&mut self) {
        clear_for_reuse(&mut self.without_static);
        clear_for_reuse(&mut self.early_without_static);
        clear_for_reuse(&mut self.before_abilities);
        clear_for_reuse(&mut self.before_power_toughness);
        clear_for_reuse(&mut self.variable_ranges);
        clear_for_reuse(&mut self.static_values);
        clear_for_reuse(&mut self.granted_statics);
        clear_for_reuse(&mut self.present_bounds);
    }

    fn has_retained_capacity(&self) -> bool {
        self.without_static.capacity() > 0
            || self.early_without_static.capacity() > 0
            || self.before_abilities.capacity() > 0
            || self.before_power_toughness.capacity() > 0
            || self.variable_ranges.capacity() > 0
            || self.static_values.capacity() > 0
            || self.granted_statics.capacity() > 0
            || self.present_bounds.capacity() > 0
    }
}

#[derive(Default)]
struct Memo {
    derived: FastMap<ObjectId, Entry<Arc<CurrentCharacteristics>>>,
    controllers: FastMap<ObjectId, Entry<Controller>>,
    /// Infrequent layer and board-query tables, boxed so each epoch entry in
    /// `Memos::by_epoch` stays compact when only `derived`/`controllers` run.
    cold: Option<Box<ColdTables>>,
    /// Where an entry this memo lacks may still be found.
    parent: Option<Inherited>,
    /// How many inheriting epochs lie between this one and one without a
    /// parent; flattened past a bound, so a miss walks a short chain.
    depth: u32,
}

/// A memo table by the type it holds.
trait Table: Clone + PartialEq + std::fmt::Debug {
    fn table(memo: &Memo) -> Option<&FastMap<ObjectId, Entry<Self>>>;
    fn table_mut(memo: &mut Memo) -> &mut FastMap<ObjectId, Entry<Self>>;
}

macro_rules! hot_table {
    ($type:ty, $field:ident) => {
        impl Table for $type {
            fn table(memo: &Memo) -> Option<&FastMap<ObjectId, Entry<Self>>> {
                Some(&memo.$field)
            }
            fn table_mut(memo: &mut Memo) -> &mut FastMap<ObjectId, Entry<Self>> {
                &mut memo.$field
            }
        }
    };
}

macro_rules! cold_table {
    ($type:ty, $field:ident) => {
        impl Table for $type {
            fn table(memo: &Memo) -> Option<&FastMap<ObjectId, Entry<Self>>> {
                memo.cold.as_deref().map(|cold| &cold.$field)
            }
            fn table_mut(memo: &mut Memo) -> &mut FastMap<ObjectId, Entry<Self>> {
                &mut memo.cold_mut().$field
            }
        }
    };
}

hot_table!(Arc<CurrentCharacteristics>, derived);
hot_table!(Controller, controllers);
cold_table!(WithoutStatic, without_static);
cold_table!(EarlyWithoutStatic, early_without_static);
cold_table!(BeforeAbilities, before_abilities);
cold_table!(PermanentSetCharacteristics, before_power_toughness);

/// Memos of the most recent epochs; older ones are forgotten.
#[derive(Default)]
struct Memos {
    /// Most queries use the newest epoch; avoid hashing that outer key.
    current: Option<(u64, Memo)>,
    by_epoch: FastMap<u64, Memo>,
    order: VecDeque<u64>,
}

const KEPT_EPOCHS: usize = 256;

// Reuse tables up to typical wide-board sizes so search epochs recycle
// allocations instead of reallocating on every transition, while still
// releasing unusually huge tables on eviction.
const MAX_RECYCLED_TABLE_CAPACITY: usize = 64;

fn clear_for_reuse<K, V>(table: &mut FastMap<K, V>) {
    if table.capacity() <= MAX_RECYCLED_TABLE_CAPACITY {
        table.clear();
    } else {
        *table = FastMap::default();
    }
}

impl Memo {
    fn cold_mut(&mut self) -> &mut ColdTables {
        self.cold.get_or_insert_with(Box::default)
    }

    fn is_empty(&self) -> bool {
        self.derived.is_empty()
            && self.controllers.is_empty()
            && self.cold.as_deref().is_none_or(ColdTables::is_empty)
    }

    #[cold]
    #[inline(never)]
    fn clear_answers(&mut self) {
        clear_for_reuse(&mut self.derived);
        clear_for_reuse(&mut self.controllers);
        if let Some(cold) = self.cold.as_deref_mut() {
            cold.clear_answers();
            if !cold.has_retained_capacity() {
                self.cold = None;
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn prune_cold(cold: &mut ColdTables, dropped_objects: &[ObjectId], board: Reads) {
        prune_table(&mut cold.without_static, dropped_objects, board);
        prune_table(&mut cold.early_without_static, dropped_objects, board);
        prune_table(&mut cold.before_abilities, dropped_objects, board);
        prune_table(&mut cold.before_power_toughness, dropped_objects, board);
        cold.variable_ranges.clear();
        cold.static_values.clear();
        cold.granted_statics.clear();
        cold.present_bounds.clear();
    }

    /// Drops answers invalidated by `board` and entries for `dropped_objects`
    /// in place when this memo has an exclusive owner and no inheriting child
    /// epochs.
    fn prune_in_place(&mut self, dropped_objects: &[ObjectId], board: Reads) {
        if !self.is_empty() {
            prune_table(&mut self.derived, dropped_objects, board);
            prune_table(&mut self.controllers, dropped_objects, board);
            if let Some(cold) = self.cold.as_deref_mut() {
                Self::prune_cold(cold, dropped_objects, board);
            }
        }
        if let Some(parent) = &mut self.parent {
            parent.dropped.board = parent.dropped.board.union(board);
            if !dropped_objects.is_empty() {
                parent.dropped.objects.extend_from_slice(dropped_objects);
                parent.dropped.objects.sort_unstable();
                parent.dropped.objects.dedup();
            }
        }
    }
}

fn prune_table<T>(
    table: &mut FastMap<ObjectId, Entry<T>>,
    dropped_objects: &[ObjectId],
    board: Reads,
) {
    if table.is_empty() {
        return;
    }
    if dropped_objects.is_empty() {
        table.retain(|_, entry| !entry.reads.intersects(board));
    } else {
        table.retain(|object, entry| {
            !entry.reads.intersects(board) && dropped_objects.binary_search(object).is_err()
        });
    }
}

/// The longest chain of inheriting epochs a miss walks before the chain is
/// flattened into one memo.
const MAX_DEPTH: u32 = 12;

impl Memos {
    fn get(&self, epoch: u64) -> Option<&Memo> {
        match &self.current {
            Some((current, memo)) if *current == epoch => Some(memo),
            _ => self.by_epoch.get(&epoch),
        }
    }

    fn get_mut(&mut self, epoch: u64) -> Option<&mut Memo> {
        match &mut self.current {
            Some((current, memo)) if *current == epoch => Some(memo),
            _ => self.by_epoch.get_mut(&epoch),
        }
    }

    #[cold]
    #[inline(never)]
    fn evict_for_reuse(&mut self) -> Memo {
        let mut memo = Memo::default();
        while self.order.len() >= KEPT_EPOCHS {
            if let Some(oldest) = self.order.pop_front()
                && let Some(mut evicted) = self.by_epoch.remove(&oldest)
            {
                evicted.clear_answers();
                memo = evicted;
            }
        }
        memo
    }

    fn insert(&mut self, epoch: u64, parent: Option<Inherited>, depth: u32) {
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        profile::insert();
        let mut memo = if self.order.len() >= KEPT_EPOCHS {
            self.evict_for_reuse()
        } else {
            Memo::default()
        };
        memo.parent = parent;
        memo.depth = depth;
        self.order.push_back(epoch);
        if let Some((before, memo)) = self.current.replace((epoch, memo)) {
            self.by_epoch.insert(before, memo);
        }
    }

    fn ensure(&mut self, epoch: u64) -> &mut Memo {
        if self.get(epoch).is_none() {
            self.insert(epoch, None, 0);
        }
        self.get_mut(epoch).expect("memo just inserted")
    }

    fn inherit_or_coalesce(
        &mut self,
        next: u64,
        before: u64,
        exclusive: bool,
        mut objects: ChangedObjects,
        board: Reads,
    ) -> u64 {
        if !exclusive {
            self.inherit(next, before, Change::Objects { objects, board });
        } else if let Some(memo) = self.get_mut(before) {
            if !objects.is_empty() {
                objects.sort_unstable();
                objects.dedup();
            }
            memo.prune_in_place(&objects, board);
            self.rekey(before, next);
        }
        next
    }

    /// Gives the memo of `before` the epoch `next`. The tables belong to one
    /// thread and a state can move between threads, so a table that another
    /// thread keeps under `before` must not answer for the changed state.
    fn rekey(&mut self, before: u64, next: u64) {
        match &mut self.current {
            Some((current, _)) if *current == before => *current = next,
            _ => {
                if let Some(memo) = self.by_epoch.remove(&before) {
                    self.by_epoch.insert(next, memo);
                }
            }
        }
        if let Some(epoch) = self.order.iter_mut().rev().find(|epoch| **epoch == before) {
            *epoch = next;
        }
    }

    fn inherit(&mut self, next: u64, before: u64, change: Change) {
        const MAX_FOLDED_DROPPED_OBJECTS: usize = 8;
        let dropped = match change {
            Change::Everything => return,
            Change::Cursor => Dropped {
                objects: ChangedObjects::new(),
                board: Reads::ISOLATED,
            },
            Change::Objects { mut objects, board } => {
                objects.sort_unstable();
                objects.dedup();
                Dropped { objects, board }
            }
        };
        // An epoch nothing was derived under, or one already forgotten, has
        // nothing to inherit.
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        profile::inherit(self.get(before).is_some());
        let Some(previous) = self.get(before) else {
            return;
        };
        // Consecutive events in one transition rarely query intermediate states.
        // An empty layer whose combined dropped object list stays small can be
        // folded directly onto its parent while leaving `previous` intact for
        // any fork that still points at it.
        let (epoch, depth, dropped) = if let Some(parent) = &previous.parent
            && previous.is_empty()
            && parent.dropped.objects.len() + dropped.objects.len() <= MAX_FOLDED_DROPPED_OBJECTS
        {
            let mut objects = parent.dropped.objects.clone();
            if !dropped.objects.is_empty() {
                objects.extend_from_slice(&dropped.objects);
                objects.sort_unstable();
                objects.dedup();
            }
            (
                parent.epoch,
                previous.depth,
                Dropped {
                    objects,
                    board: dropped.board.union(parent.dropped.board),
                },
            )
        } else {
            (before, previous.depth + 1, dropped)
        };
        self.insert(next, Some(Inherited { epoch, dropped }), depth);
        if depth > MAX_DEPTH {
            self.flatten(next);
        }
    }

    /// The entry for `object`, from this epoch or one it inherits from,
    /// copied up on the way.
    fn find_entry<T: Table>(&mut self, epoch: u64, object: ObjectId) -> Option<Entry<T>> {
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        let mut lookup = profile::Lookup::default();
        let mut current = epoch;
        let mut board_dropped = Reads::ISOLATED;
        let (at, entry) = loop {
            #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
            lookup.probe();
            let memo = self.get(current)?;
            if let Some(entry) = T::table(memo).and_then(|table| table.get(&object)) {
                if entry.reads.intersects(board_dropped) {
                    #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
                    {
                        lookup.outcome = profile::Outcome::Board;
                    }
                    return None;
                }
                break (current, entry.clone());
            }
            let parent = memo.parent.as_ref()?;
            board_dropped = board_dropped.union(parent.dropped.board);
            let dropped_object = if parent.dropped.objects.len() <= 4 {
                parent.dropped.objects.contains(&object)
            } else {
                parent.dropped.objects.binary_search(&object).is_ok()
            };
            if dropped_object {
                #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
                {
                    lookup.outcome = profile::Outcome::Object;
                }
                return None;
            }
            current = parent.epoch;
        };
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        {
            lookup.outcome = if at == epoch {
                profile::Outcome::Direct
            } else {
                profile::Outcome::Inherited
            };
        }
        if at != epoch {
            let destination = self.get_mut(epoch).expect("lookup began at this epoch");
            T::table_mut(destination).insert(object, entry.clone());
        }
        Some(entry)
    }

    #[cfg(test)]
    fn find<T: Table>(&mut self, epoch: u64, object: ObjectId) -> Option<T> {
        self.find_entry::<T>(epoch, object).map(|entry| entry.value)
    }

    #[cfg(test)]
    fn keep<T: Table>(&mut self, epoch: u64, object: ObjectId, value: T, reads: Reads) {
        self.store(
            epoch,
            object,
            Entry {
                value,
                reads,
                verified_epoch: 0,
            },
        );
    }

    fn store<T: Table>(&mut self, epoch: u64, object: ObjectId, entry: Entry<T>) {
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        profile::keep(entry.reads.is_isolated());
        T::table_mut(self.ensure(epoch)).insert(object, entry);
    }

    fn find_variable_range(
        &mut self,
        epoch: u64,
        key: (PlayerId, u64),
    ) -> Remembered<Option<VariableRange>> {
        self.find_cold_board_answer(
            epoch,
            key,
            |cold| &cold.variable_ranges,
            |cold| &mut cold.variable_ranges,
        )
        .map_or(Remembered::Unknown, Remembered::Known)
    }

    /// An answer in a table of board-dependent answers, from this epoch or
    /// one it inherits from with no board change between, copied up on the
    /// way.
    fn find_cold_board_answer<K: Copy + Eq + Hash, V: Clone>(
        &mut self,
        epoch: u64,
        key: K,
        table: fn(&ColdTables) -> &FastMap<K, V>,
        table_mut: fn(&mut ColdTables) -> &mut FastMap<K, V>,
    ) -> Option<V> {
        let mut current = epoch;
        loop {
            let memo = self.get(current)?;
            if let Some(value) = memo
                .cold
                .as_deref()
                .and_then(|cold| table(cold).get(&key))
                .cloned()
            {
                if current != epoch {
                    table_mut(self.ensure(epoch).cold_mut()).insert(key, value.clone());
                }
                return Some(value);
            }
            let parent = memo.parent.as_ref()?;
            if !parent.dropped.board.is_isolated() {
                return None;
            }
            current = parent.epoch;
        }
    }

    /// Copies everything `epoch` can see from the epochs it inherits from
    /// into its own memo, and cuts the chain.
    #[cold]
    #[inline(never)]
    fn flatten(&mut self, epoch: u64) {
        // Walk once, nearest first. Only the exclusions up to the current
        // ancestor matter, so no ancestor needs its own copy of the union.
        let mut flat = std::mem::take(self.get_mut(epoch).expect("memo to flatten"));
        let first = flat.parent.take();
        let mut link = first.as_ref();
        let mut board_dropped = Reads::ISOLATED;
        let mut dropped = ChangedObjects::new();
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        let mut ancestors = 0;
        while let Some(parent) = link {
            #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
            {
                ancestors += 1;
            }
            let Some(memo) = self.get(parent.epoch) else {
                break;
            };
            link = memo.parent.as_ref();
            board_dropped = board_dropped.union(parent.dropped.board);
            if !parent.dropped.objects.is_empty() {
                dropped.extend_from_slice(&parent.dropped.objects);
                dropped.sort_unstable();
                dropped.dedup();
            }
            copy_missing(&memo.derived, &mut flat.derived, board_dropped, &dropped);
            copy_missing(
                &memo.controllers,
                &mut flat.controllers,
                board_dropped,
                &dropped,
            );
            if let Some(cold) = memo.cold.as_deref()
                && !cold.is_empty()
            {
                let flat_cold = flat.cold_mut();
                copy_missing(
                    &cold.without_static,
                    &mut flat_cold.without_static,
                    board_dropped,
                    &dropped,
                );
                copy_missing(
                    &cold.early_without_static,
                    &mut flat_cold.early_without_static,
                    board_dropped,
                    &dropped,
                );
                copy_missing(
                    &cold.before_abilities,
                    &mut flat_cold.before_abilities,
                    board_dropped,
                    &dropped,
                );
                copy_missing(
                    &cold.before_power_toughness,
                    &mut flat_cold.before_power_toughness,
                    board_dropped,
                    &dropped,
                );
                if board_dropped.is_isolated() {
                    for (key, range) in &cold.variable_ranges {
                        flat_cold
                            .variable_ranges
                            .entry(*key)
                            .or_insert_with(|| range.clone());
                    }
                    for (key, value) in &cold.static_values {
                        flat_cold.static_values.entry(*key).or_insert(*value);
                    }
                    for (key, value) in &cold.granted_statics {
                        flat_cold
                            .granted_statics
                            .entry(*key)
                            .or_insert_with(|| Arc::clone(value));
                    }
                    for (key, value) in &cold.present_bounds {
                        flat_cold.present_bounds.entry(*key).or_insert(*value);
                    }
                }
            }
        }
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        profile::flatten(ancestors);
        flat.depth = 0;
        *self.get_mut(epoch).expect("memo to flatten") = flat;
    }
}

fn copy_missing<T: Clone>(
    from: &FastMap<ObjectId, Entry<T>>,
    into: &mut FastMap<ObjectId, Entry<T>>,
    board_dropped: Reads,
    dropped: &[ObjectId],
) {
    for (object, entry) in from {
        if entry.reads.intersects(board_dropped) || dropped.binary_search(object).is_ok() {
            continue;
        }
        into.entry(*object).or_insert_with(|| entry.clone());
    }
}

thread_local! {
    static MEMOS: RefCell<Memos> = RefCell::new(Memos::default());
    static VERIFY: Cell<bool> = const { Cell::new(false) };
    /// Bitmask of board read families observed within the innermost active
    /// derivation on this thread. Nested derivations save/restore and union
    /// their observed reads back into their caller on completion or drop.
    static ACTIVE_READS: Cell<u8> = const { Cell::new(0) };
}

struct ReadScope {
    outer: u8,
}

impl ReadScope {
    fn enter() -> Self {
        let outer = ACTIVE_READS.with(|reads| reads.replace(0));
        Self { outer }
    }

    fn finish(self) -> Reads {
        let inner = ACTIVE_READS.with(|reads| {
            let inner = reads.get();
            reads.set(self.outer | inner);
            inner
        });
        std::mem::forget(self);
        Reads(inner)
    }
}

impl Drop for ReadScope {
    fn drop(&mut self) {
        ACTIVE_READS.with(|reads| reads.set(self.outer | reads.get()));
    }
}

/// Whether memo reads require a reference derivation. On by a
/// [`MemoVerification`] guard, which a checked engine holds while it
/// executes or projects, and by the node bench under `VIZIER_VERIFY_MEMOS`.
#[inline]
pub fn verifying() -> bool {
    VERIFY.with(Cell::get)
}

/// Requires reference derivations on this thread and panics on a difference.
pub struct MemoVerification {
    previous: bool,
}

impl MemoVerification {
    #[must_use]
    #[inline]
    pub fn enter() -> Self {
        let previous = VERIFY.with(|verify| verify.replace(true));
        Self { previous }
    }
}

impl Drop for MemoVerification {
    fn drop(&mut self) {
        VERIFY.with(|verify| verify.set(self.previous));
    }
}

/// Compares a memo hit with the value derived again, and panics if the
/// memo was stale.
#[inline]
pub fn check<T: PartialEq + std::fmt::Debug>(what: &str, remembered: &T, fresh: &T) {
    assert!(
        remembered == fresh,
        "stale {what} memo: remembered {remembered:?}, derived {fresh:?}"
    );
}

/// A derivation read the specified board read families.
#[inline]
pub fn note_read(reads: Reads) {
    ACTIVE_READS.with(|active| active.set(active.get() | reads.0));
}

/// A derivation read beyond its own object in an unclassified way: another
/// object, an effect, a relation, a count or the flow. Conservatively marks
/// all board read families.
#[inline]
pub fn note_board_read() {
    note_read(Reads::ALL);
}

/// Forgets everything derived from `state`: it is about to change, or has,
/// in a way nothing derived survives. The event transaction calls this as
/// it undoes, the write accessors as they hand out a mutable state, and
/// the engine as it swaps a state it did not derive from.
#[inline]
pub fn invalidate(state: &MagicState) {
    state.memo_epoch.renew();
}

/// Each characteristic answer and its dependency closure need one reference
/// derivation per state. Rechecking an input at every use recursively repeats
/// the same layer scans, even when no rule input has changed.
fn derive<T: Table>(
    state: &MagicState,
    object: ObjectId,
    what: &str,
    fresh: impl FnOnce() -> Result<T, CharacteristicError>,
) -> Result<T, CharacteristicError> {
    if super::early_conditions::searching() {
        return fresh();
    }
    let epoch = state.memo_epoch.characteristics();
    let hit = MEMOS.with_borrow_mut(|memos| memos.find_entry::<T>(epoch, object));
    let verification_epoch = if verifying() {
        state.memo_epoch.get()
    } else {
        0
    };
    if let Some(mut entry) = hit {
        if verification_epoch != 0 && entry.verified_epoch != verification_epoch {
            let scope = ReadScope::enter();
            check(what, &entry.value, &fresh()?);
            let fresh_reads = scope.finish();
            entry.reads = entry.reads.union(fresh_reads);
            entry.verified_epoch = verification_epoch;
            MEMOS.with_borrow_mut(|memos| memos.store(epoch, object, entry.clone()));
        }
        // A memo hit has the same dependencies as the derivation it replaces.
        if !entry.reads.is_isolated() {
            note_read(entry.reads);
        }
        return Ok(entry.value);
    }
    let scope = ReadScope::enter();
    let value = fresh()?;
    let entry = Entry {
        value: value.clone(),
        reads: scope.finish(),
        verified_epoch: verification_epoch,
    };
    MEMOS.with_borrow_mut(|memos| memos.store(epoch, object, entry));
    Ok(value)
}

pub(super) fn derived(
    state: &MagicState,
    object: ObjectId,
    fresh: impl FnOnce() -> Result<CurrentCharacteristics, CharacteristicError>,
) -> Result<Arc<CurrentCharacteristics>, CharacteristicError> {
    #[cfg(feature = "runtime-profiling")]
    crate::state::profile::record_memo_lookup();
    derive(state, object, "characteristics", || fresh().map(Arc::new))
}

pub(super) fn derived_without_static(
    state: &MagicState,
    object: ObjectId,
    fresh: impl FnOnce() -> Result<CurrentCharacteristics, CharacteristicError>,
) -> Result<Arc<CurrentCharacteristics>, CharacteristicError> {
    derive(state, object, "characteristics without static", || {
        fresh().map(|value| WithoutStatic(Arc::new(value)))
    })
    .map(|entry| entry.0)
}

pub(super) fn early_without_static(
    state: &MagicState,
    object: ObjectId,
    fresh: impl FnOnce() -> Result<CurrentCharacteristics, CharacteristicError>,
) -> Result<Arc<CurrentCharacteristics>, CharacteristicError> {
    derive(
        state,
        object,
        "early characteristics without static",
        || fresh().map(|value| EarlyWithoutStatic(Arc::new(value))),
    )
    .map(|entry| entry.0)
}

pub(super) fn before_abilities(
    state: &MagicState,
    object: ObjectId,
    fresh: impl FnOnce() -> Result<CurrentCharacteristics, CharacteristicError>,
) -> Result<Arc<CurrentCharacteristics>, CharacteristicError> {
    derive(state, object, "characteristics before abilities", || {
        fresh().map(|value| BeforeAbilities(Arc::new(value)))
    })
    .map(|entry| entry.0)
}

pub(super) fn derived_before_power_toughness(
    state: &MagicState,
    object: ObjectId,
    fresh: impl FnOnce() -> Result<PermanentSetCharacteristics, CharacteristicError>,
) -> Result<PermanentSetCharacteristics, CharacteristicError> {
    derive(
        state,
        object,
        "characteristics before power and toughness",
        fresh,
    )
}

/// Whether a question was asked before, and its answer if so.
pub enum Remembered<T> {
    Unknown,
    Known(T),
}

/// The remembered payable range of `X` for `subject`, once asked.
#[inline]
pub fn variable_range(
    state: &MagicState,
    player: PlayerId,
    subject: u64,
) -> Remembered<Option<VariableRange>> {
    MEMOS.with_borrow_mut(|memos| {
        memos.find_variable_range(state.memo_epoch.characteristics(), (player, subject))
    })
}

/// The granted static abilities of `game`.
pub(super) fn granted_statics(
    state: &MagicState,
    game: GameInstanceId,
    fresh: impl FnOnce() -> Result<GrantedStatics, CharacteristicError>,
) -> Result<Arc<GrantedStatics>, CharacteristicError> {
    if super::early_conditions::searching() {
        return fresh().map(Arc::new);
    }
    let epoch = state.memo_epoch.characteristics();
    let hit = MEMOS.with_borrow_mut(|memos| {
        memos.find_cold_board_answer(
            epoch,
            game,
            |cold| &cold.granted_statics,
            |cold| &mut cold.granted_statics,
        )
    });
    if let Some(value) = hit {
        if verifying() {
            check("granted static abilities", &*value, &fresh()?);
        }
        return Ok(value);
    }
    let value = Arc::new(fresh()?);
    MEMOS.with_borrow_mut(|memos| {
        memos
            .ensure(epoch)
            .cold_mut()
            .granted_statics
            .insert(game, Arc::clone(&value));
    });
    Ok(value)
}

/// The bound of the test `ask` over the present objects of `game`: one walk
/// of the set for each state, however many objects the test is asked of.
/// `ask` names the test alone: a set whose members read an input is not
/// kept here, and each ask walks it.
pub fn present_bound<E>(
    state: &MagicState,
    game: GameInstanceId,
    ask: u64,
    fresh: impl Fn() -> Result<Option<i64>, E>,
) -> Result<Option<i64>, E> {
    if super::early_conditions::searching() {
        return fresh();
    }
    let epoch = state.memo_epoch.characteristics();
    let verification_epoch = if verifying() {
        state.memo_epoch.get()
    } else {
        0
    };
    let hit = MEMOS.with_borrow_mut(|memos| {
        memos.find_cold_board_answer(
            epoch,
            (game, ask),
            |cold| &cold.present_bounds,
            |cold| &mut cold.present_bounds,
        )
    });
    let value = match hit {
        Some((value, verified)) if verification_epoch == 0 || verified == verification_epoch => {
            note_board_read();
            return Ok(value);
        }
        Some((value, _)) => {
            let again = fresh()?;
            check("bound among present objects", &value, &again);
            again
        }
        None => fresh()?,
    };
    note_board_read();
    MEMOS.with_borrow_mut(|memos| {
        memos
            .ensure(epoch)
            .cold_mut()
            .present_bounds
            .insert((game, ask), (value, verification_epoch));
    });
    Ok(value)
}

/// The remembered count of `source`'s static count program.
pub(super) fn static_value(
    state: &MagicState,
    source: ObjectId,
    program: ProgramId,
    register: u16,
) -> Option<i64> {
    if super::early_conditions::searching() {
        return None;
    }
    MEMOS.with_borrow_mut(|memos| {
        memos.find_cold_board_answer(
            state.memo_epoch.characteristics(),
            (source, program, register),
            |cold| &cold.static_values,
            |cold| &mut cold.static_values,
        )
    })
}

pub(super) fn remember_static_value(
    state: &MagicState,
    source: ObjectId,
    program: ProgramId,
    register: u16,
    value: i64,
) {
    if super::early_conditions::searching() {
        return;
    }
    MEMOS.with_borrow_mut(|memos| {
        memos
            .ensure(state.memo_epoch.characteristics())
            .cold_mut()
            .static_values
            .insert((source, program, register), value);
    });
}

#[inline]
pub fn remember_variable_range(
    state: &MagicState,
    player: PlayerId,
    subject: u64,
    range: Option<VariableRange>,
) {
    MEMOS.with_borrow_mut(|memos| {
        memos
            .ensure(state.memo_epoch.characteristics())
            .cold_mut()
            .variable_ranges
            .insert((player, subject), range);
    });
}

pub(super) fn controller(
    state: &MagicState,
    object: ObjectId,
    fresh: impl FnOnce() -> Result<Controller, CharacteristicError>,
) -> Result<Controller, CharacteristicError> {
    derive(state, object, "controller", fresh)
}

/// Every object with an entry visible from `state`'s epoch, by table:
/// derived, without static, before power and toughness, controllers, early without static. The
/// chain is flattened first, so the visible entries are the epoch's own.
#[cfg(any(test, feature = "test-support"))]
pub fn remembered_objects(state: &MagicState) -> [Vec<ObjectId>; 5] {
    let epoch = state.memo_epoch.characteristics();
    MEMOS.with_borrow_mut(|memos| {
        if memos.get(epoch).is_none() {
            return std::array::from_fn(|_| Vec::new());
        }
        memos.flatten(epoch);
        let memo = memos.get(epoch).expect("flattened memo");
        let cold = memo.cold.as_deref();
        [
            memo.derived.keys().copied().collect(),
            cold.map_or_else(Vec::new, |cold| {
                cold.without_static.keys().copied().collect()
            }),
            cold.map_or_else(Vec::new, |cold| {
                cold.before_power_toughness.keys().copied().collect()
            }),
            memo.controllers.keys().copied().collect(),
            cold.map_or_else(Vec::new, |cold| {
                cold.early_without_static.keys().copied().collect()
            }),
        ]
    })
}

/// How many epochs a lookup from `state` may walk: zero for an epoch with
/// no parent or no memo.
#[cfg(feature = "test-support")]
pub fn inheritance_depth(state: &MagicState) -> u32 {
    let epoch = state.memo_epoch.characteristics();
    MEMOS.with_borrow(|memos| memos.get(epoch).map_or(0, |memo| memo.depth))
}

#[cfg(test)]
#[path = "memo_storage_tests.rs"]
mod storage_tests;

#[cfg(test)]
mod lazy_tests {
    use super::*;

    #[test]
    fn newest_epoch_and_older_forks_keep_distinct_answers_through_eviction() {
        let mut memos = Memos::default();
        let object = ObjectId::from_parts(0, 1);
        for epoch in 1..=300 {
            let player = PlayerId(u32::try_from(epoch).unwrap());
            memos.keep(epoch, object, (Some(player), None), Reads::ISOLATED);
            assert_eq!(memos.by_epoch.len(), memos.order.len() - 1);
            assert_eq!(
                memos.find::<Controller>(epoch, object),
                Some((Some(player), None))
            );
        }
        assert_eq!(memos.order.len(), KEPT_EPOCHS);
        assert!(memos.find::<Controller>(44, object).is_none());
        assert_eq!(
            memos.find::<Controller>(45, object),
            Some((Some(PlayerId(45)), None))
        );
        memos.keep(45, object, (None, None), Reads::ISOLATED);
        assert_eq!(memos.find::<Controller>(45, object), Some((None, None)));
        assert_eq!(
            memos.find::<Controller>(300, object),
            Some((Some(PlayerId(300)), None))
        );
        memos.inherit(301, 45, Change::Cursor);
        // Inserting this epoch evicts its oldest ancestor; a miss is valid.
        assert!(memos.find::<Controller>(301, object).is_none());
        memos.inherit(302, 300, Change::Cursor);
        assert_eq!(
            memos.find::<Controller>(302, object),
            Some((Some(PlayerId(300)), None))
        );
    }

    #[test]
    fn inheritance_without_entries_stays_unallocated() {
        let mut memos = Memos::default();
        for next in 1..1000 {
            memos.inherit(next, next - 1, Change::Cursor);
        }
        assert!(memos.by_epoch.is_empty());
        assert!(memos.current.is_none());
        assert!(memos.order.is_empty());
        memos.keep(
            1000,
            ObjectId::from_parts(0, 1),
            (None, None),
            Reads::ISOLATED,
        );
        memos.inherit(1001, 1000, Change::Everything);
        assert!(memos.get(1001).is_none());
        memos.inherit(1002, 1000, Change::Cursor);
        assert_eq!(
            memos.find::<Controller>(1002, ObjectId::from_parts(0, 1)),
            Some((None, None))
        );
    }
}
