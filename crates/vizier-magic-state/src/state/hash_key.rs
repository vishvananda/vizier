//! One walk of the state, two readers. The canonical hash reads every
//! identity as written; the rules key of a search position reads identities
//! as labels, so that two states the rules cannot tell apart hash the same.
//!
//! The rules key drops the revision, event and command cursors and the event
//! chain, reads event sequence numbers as provenance the rules never compare,
//! ranks timestamps and the other counters the rules only compare with each
//! other, and labels components, objects,
//! effects, relations and last-known snapshots by their content, so that two
//! Forests with one tapped key the same whichever one it is. Unordered
//! regions are multisets; the mana pool is not, since a payment names
//! floating mana by its place in it. Under-merging is safe and over-merging
//! is not, so anything the rules might read stays.

use std::hash::{DefaultHasher, Hasher};

use super::fast_hash::{FastHasher as Mix64, FastMap, FastSet};
use vizier_core::{CanonicalEncode, CanonicalHasher, EventSeq, Hash256, ObjectId};

use super::hash::{
    hash_dense_arena, hash_instance_record_with_day_night, hash_len, hash_match_status,
    hash_participants, hash_records, hash_scheduler,
};
use super::hash_entity::{
    hash_component, hash_effect, hash_last_known, hash_object, hash_owner_binding,
    hash_record_schema, hash_relation,
};
use super::hash_entity::{hash_relation_kind, hash_rules_source};
use super::{
    CardComponentId, EffectId, LastKnownId, MagicState, ManaKind, ObjectReference, ObjectRole,
    RelationEndpoint, RelationId, RelationKind, RulesSource, TargetRef, Timestamp,
};

/// Counters the rules only ever compare with each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SequenceClass {
    AbilityInstance,
    Band,
    Combat,
    Command,
    Continuation,
    Decision,
    Designation,
    IdentityEpoch,
    KnowledgeGrant,
    Lineage,
    Revision,
    Ticket,
    Transaction,
    Trigger,
}

/// What a state encoder writes. [`CanonicalHasher`] takes every value as
/// written and so produces the frozen canonical hash.
pub trait StateHasher {
    fn tag(&mut self, value: u8);
    fn bool(&mut self, value: bool);
    fn u32(&mut self, value: u32);
    fn u64(&mut self, value: u64);
    fn i64(&mut self, value: i64);
    fn bytes(&mut self, value: &[u8]);
    fn hash(&mut self, value: Hash256);
    /// A value with its own canonical encoding and no state identities.
    fn value<V: CanonicalEncode + ?Sized>(&mut self, value: &V);
    fn component(&mut self, id: CardComponentId);
    fn object(&mut self, id: ObjectId);
    fn effect(&mut self, id: EffectId);
    fn relation(&mut self, id: RelationId);
    fn last_known(&mut self, id: LastKnownId);
    /// A timestamp the rules order continuous effects by: a permanent's
    /// arrival on the battlefield, an effect's layer part.
    fn timestamp(&mut self, value: Timestamp);
    /// When an effect was created, which the rules compare with taps.
    fn effect_timestamp(&mut self, value: Timestamp);
    fn keyword_counter_timestamp(&mut self, value: Timestamp);
    /// When a permanent was last tapped or untapped, which the rules compare
    /// with effects' creation and with a duration's remembered epoch.
    fn tap_epoch(&mut self, value: Timestamp);
    /// The epoch a duration remembers of its source's tap state; the rules
    /// ask only whether the source still has it.
    fn remembered_tap_epoch(&mut self, source: &ObjectReference, value: Timestamp);
    /// A timestamp the rules never read back: when something was made.
    fn provenance_timestamp(&mut self, value: Timestamp);
    /// Since when a permanent has been controlled.
    fn control_timestamp(&mut self, value: Timestamp);
    /// An announcement interval or the start of a resolution that can renew it.
    fn control_window_timestamp(&mut self, value: Option<Timestamp>, announcement: bool);
    fn event(&mut self, value: EventSeq);
    fn sequence(&mut self, class: SequenceClass, value: u64);
    /// Where a card sat in its decklist: provenance the rules never read.
    fn deck_slot(&mut self, slot: u32);
    /// The object this one continues: provenance the rules never read.
    fn prior_object(&mut self, value: Option<ObjectId>);
    /// The items written until [`Self::end_set`], separated by
    /// [`Self::next_item`], form a multiset: their order carries nothing.
    fn begin_set(&mut self);
    fn next_item(&mut self);
    fn end_set(&mut self);
    /// Where the encoding is, for a trace; encodes nothing.
    fn note(&mut self, _label: &'static str) {}
}

impl StateHasher for CanonicalHasher {
    fn tag(&mut self, value: u8) {
        Self::tag(self, value);
    }
    fn bool(&mut self, value: bool) {
        Self::bool(self, value);
    }
    fn u32(&mut self, value: u32) {
        Self::u32(self, value);
    }
    fn u64(&mut self, value: u64) {
        Self::u64(self, value);
    }
    fn i64(&mut self, value: i64) {
        Self::i64(self, value);
    }
    fn bytes(&mut self, value: &[u8]) {
        Self::bytes(self, value);
    }
    fn hash(&mut self, value: Hash256) {
        Self::hash(self, value);
    }
    fn value<V: CanonicalEncode + ?Sized>(&mut self, value: &V) {
        value.encode_canonical(self);
    }
    fn component(&mut self, id: CardComponentId) {
        Self::u32(self, id.index());
    }
    fn object(&mut self, id: ObjectId) {
        Self::u32(self, id.slot);
        Self::u32(self, id.generation);
    }
    fn effect(&mut self, id: EffectId) {
        Self::u32(self, id.slot);
        Self::u32(self, id.generation);
    }
    fn relation(&mut self, id: RelationId) {
        Self::u32(self, id.slot);
        Self::u32(self, id.generation);
    }
    fn last_known(&mut self, id: LastKnownId) {
        Self::u32(self, id.index());
    }
    fn timestamp(&mut self, value: Timestamp) {
        Self::u64(self, value.0);
    }
    fn effect_timestamp(&mut self, value: Timestamp) {
        Self::u64(self, value.0);
    }
    fn keyword_counter_timestamp(&mut self, value: Timestamp) {
        Self::u64(self, value.0);
    }
    fn tap_epoch(&mut self, value: Timestamp) {
        Self::u64(self, value.0);
    }
    fn remembered_tap_epoch(&mut self, _source: &ObjectReference, value: Timestamp) {
        Self::u64(self, value.0);
    }
    fn provenance_timestamp(&mut self, value: Timestamp) {
        Self::u64(self, value.0);
    }
    fn control_timestamp(&mut self, value: Timestamp) {
        Self::u64(self, value.0);
    }
    fn control_window_timestamp(&mut self, value: Option<Timestamp>, _announcement: bool) {
        Self::bool(self, value.is_some());
        if let Some(value) = value {
            Self::u64(self, value.0);
        }
    }
    fn event(&mut self, value: EventSeq) {
        Self::u64(self, value.0);
    }
    fn sequence(&mut self, _class: SequenceClass, value: u64) {
        Self::u64(self, value);
    }
    fn deck_slot(&mut self, slot: u32) {
        Self::u32(self, slot);
    }
    fn prior_object(&mut self, value: Option<ObjectId>) {
        match value {
            Some(value) => {
                Self::tag(self, 1);
                StateHasher::object(self, value);
            }
            None => Self::tag(self, 0),
        }
    }
    fn begin_set(&mut self) {}
    fn next_item(&mut self) {}
    fn end_set(&mut self) {}
}

/// What the collect walk saw, gathered as it comes and sorted once.
#[derive(Default)]
struct Collected {
    timestamps: Vec<u64>,
    effect_times: Vec<u64>,
    control_times: Vec<u64>,
    has_control_window: bool,
    has_keyword_counters: bool,
    sequences: Vec<(SequenceClass, u64)>,
    /// Only track referenced objects when last-known snapshots exist to resolve.
    collect_objects: bool,
    /// Every object referred to, live or departed.
    objects: FastSet<ObjectId>,
    /// Every snapshot referred to by its own id.
    last_known: FastSet<u32>,
}

/// Every value of a kind the state holds, sorted: a value's rank is its
/// index, found by binary search.
#[derive(Default)]
struct Ranks {
    timestamps: Vec<u64>,
    has_control_window: bool,
    has_keyword_counters: bool,
    /// Every effect's creation time, sorted; a tap epoch reads as how many
    /// of them it follows.
    effect_times: Vec<u64>,
    sequences: Vec<(SequenceClass, u64)>,
    turn_starts: Vec<Timestamp>,
}

impl Ranks {
    fn effects_before(&self, value: Timestamp) -> u32 {
        u32::try_from(self.effect_times.partition_point(|time| *time < value.0))
            .expect("bounded state")
    }
}

/// The distinct values, sorted: a value's rank is its index.
fn rank<K: Ord + Copy>(mut values: Vec<K>) -> Vec<K> {
    values.sort_unstable();
    values.dedup();
    values
}

/// The rank of `value` among `sorted`, when it is one of them.
fn rank_of<K: Ord>(sorted: &[K], value: &K) -> Option<u32> {
    sorted
        .binary_search(value)
        .ok()
        .map(|index| u32::try_from(index).expect("bounded state"))
}

/// A table over the slots of a generational arena, by slot and generation.
struct SlotTable<T> {
    entries: Vec<Option<(u32, T)>>,
}

impl<T> SlotTable<T> {
    fn new(slots: usize) -> Self {
        let mut entries = Vec::with_capacity(slots);
        entries.resize_with(slots, || None);
        Self { entries }
    }
    fn get(&self, slot: u32, generation: u32) -> Option<&T> {
        self.entries
            .get(slot as usize)
            .and_then(Option::as_ref)
            .filter(|(held, _)| *held == generation)
            .map(|(_, value)| value)
    }
    fn insert(&mut self, slot: u32, generation: u32, value: T) {
        let slot = slot as usize;
        if slot >= self.entries.len() {
            self.entries.resize_with(slot + 1, || None);
        }
        self.entries[slot] = Some((generation, value));
    }
}

/// A table over dense ids.
struct DenseTable<T> {
    entries: Vec<Option<T>>,
}

impl<T> DenseTable<T> {
    fn new(len: usize) -> Self {
        let mut entries = Vec::with_capacity(len);
        entries.resize_with(len, || None);
        Self { entries }
    }
    fn get(&self, index: u32) -> Option<&T> {
        self.entries.get(index as usize).and_then(Option::as_ref)
    }
    fn insert(&mut self, index: u32, value: T) {
        let index = index as usize;
        if index >= self.entries.len() {
            self.entries.resize_with(index + 1, || None);
        }
        self.entries[index] = Some(value);
    }
}

struct Signatures {
    components: DenseTable<u64>,
    objects: SlotTable<u64>,
    effects: SlotTable<u64>,
    relations: SlotTable<u64>,
    last_known: DenseTable<u64>,
    departed: FastMap<ObjectId, u64>,
    /// Each lineage by the signature of the live object carrying it.
    lineages: FastMap<u64, u64>,
}

impl Signatures {
    fn new(state: &MagicState) -> Self {
        Self {
            components: DenseTable::new(state.components.len()),
            objects: SlotTable::new(state.object_directory.slots().len()),
            effects: SlotTable::new(state.effect_directory.slots().len()),
            relations: SlotTable::new(state.relation_directory.slots().len()),
            last_known: DenseTable::new(state.last_known.len()),
            departed: FastMap::default(),
            lineages: FastMap::default(),
        }
    }
}

/// The snapshots the live state can reach: those referred to by their id
/// or by the departed object they remember, from a live entity or from a
/// snapshot already reached. A snapshot nothing refers to is history the
/// rules cannot read, so two states differing only in such history key the
/// same; every reference goes through the walk, which is what collects it.
fn reachable_snapshots(state: &MagicState, collected: &mut Collected) -> FastSet<u32> {
    if state.last_known.is_empty() {
        return FastSet::default();
    }
    let mut by_object: FastMap<ObjectId, Vec<u32>> = FastMap::default();
    let mut by_index: FastMap<u32, LastKnownId> = FastMap::default();
    for (id, snapshot) in state.last_known.iter() {
        by_object
            .entry(snapshot.object.id)
            .or_default()
            .push(id.index());
        by_index.insert(id.index(), id);
    }
    let mut reachable = FastSet::default();
    let mut seen_objects = FastSet::default();
    loop {
        let departed: Vec<ObjectId> = collected
            .objects
            .iter()
            .filter(|object| {
                !seen_objects.contains(*object) && state.objects().get(**object).is_none()
            })
            .copied()
            .collect();
        for object in departed {
            seen_objects.insert(object);
            if let Some(snapshots) = by_object.get(&object) {
                collected.last_known.extend(snapshots.iter().copied());
            }
        }
        let unseen: Vec<u32> = collected
            .last_known
            .iter()
            .filter(|index| !reachable.contains(*index))
            .copied()
            .collect();
        if unseen.is_empty() {
            return reachable;
        }
        for index in unseen {
            reachable.insert(index);
            if let Some(snapshot) = by_index
                .get(&index)
                .and_then(|id| state.last_known.get(*id))
            {
                let mut hash: RulesKeyHasher<'_, NullSink> =
                    RulesKeyHasher::new(b"vizier-mtg-rules-key-v1", Mode::Collect(collected));
                hash_last_known(&mut hash, snapshot);
            }
        }
    }
}

/// Canonical labels for every entity of a state, by content.
pub struct Labels {
    ranks: Ranks,
    components: DenseTable<u32>,
    objects: SlotTable<u32>,
    effects: SlotTable<u32>,
    relations: SlotTable<u32>,
    last_known: DenseTable<u32>,
    /// Objects that have left, by the snapshot that remembers them.
    departed: FastMap<ObjectId, LastKnownId>,
    /// Each card's lineage by the label of the object that carries it.
    lineages: FastMap<u64, u32>,
    /// Every permanent's current tap epoch.
    tap_epochs: SlotTable<Timestamp>,
    component_order: Vec<CardComponentId>,
    object_order: Vec<ObjectId>,
    effect_order: Vec<EffectId>,
    relation_order: Vec<RelationId>,
    last_known_order: Vec<LastKnownId>,
}

/// Entities by signature, preserving exact lexicographic `Hash256` order of
/// `expand_u64(signature)` (whose first 8 bytes are `signature.to_le_bytes()`).
fn order<K: Copy>(mut signed: Vec<(u64, K)>) -> Vec<K> {
    signed.sort_unstable_by_key(|entry| entry.0.swap_bytes());
    signed.into_iter().map(|(_, id)| id).collect()
}

fn label(index: usize) -> u32 {
    u32::try_from(index).expect("bounded state")
}

enum Mode<'a> {
    Collect(&'a mut Collected),
    /// Identities read as the referenced entity's signature from the previous
    /// refinement round, or nothing in the first round.
    Sign {
        ranks: &'a Ranks,
        previous: Option<&'a Signatures>,
    },
    Key(&'a Labels),
}

/// Where a key's or a signature's bytes go.
pub trait Sink {
    fn new(domain: &[u8]) -> Self;
    fn reset(&mut self, domain: &[u8]);
    fn tag(&mut self, value: u8);
    fn u32(&mut self, value: u32);
    fn u64(&mut self, value: u64);
    fn i64(&mut self, value: i64);
    fn bytes(&mut self, value: &[u8]);
    fn hash(&mut self, value: Hash256);
    fn finish(&self) -> Hash256;
    fn bool(&mut self, value: bool) {
        self.tag(u8::from(value));
    }
}

/// Where a key's bytes go: gathered into one buffer and hashed once at
/// the end by a `SipHash` stream, which gives a transposition key 64 bits
/// of collision resistance, and a fast mixer beside it for 64 more. One
/// call over the buffer costs a fraction of a call per value. The key
/// names a search position and secures nothing.
struct KeySink {
    bytes: Vec<u8>,
}

impl Sink for KeySink {
    fn new(domain: &[u8]) -> Self {
        let mut bytes = Vec::with_capacity(if domain == ITEM_DOMAIN { 64 } else { 8192 });
        bytes.extend_from_slice(domain);
        Self { bytes }
    }
    fn reset(&mut self, domain: &[u8]) {
        self.bytes.clear();
        self.bytes.extend_from_slice(domain);
    }
    fn tag(&mut self, value: u8) {
        self.bytes.push(value);
    }
    fn u32(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }
    fn u64(&mut self, value: u64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }
    fn i64(&mut self, value: i64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }
    fn bytes(&mut self, value: &[u8]) {
        self.u64(value.len() as u64);
        self.bytes.extend_from_slice(value);
    }
    fn hash(&mut self, value: Hash256) {
        self.bytes.extend_from_slice(&value.0);
    }
    fn finish(&self) -> Hash256 {
        let mut sip = DefaultHasher::new();
        sip.write_u64(0x9e37_79b9_7f4a_7c15);
        sip.write(&self.bytes);
        let mut mix = Mix64::new(1);
        mix.write(&self.bytes);
        let first = sip.finish();
        let second = mix.finish();
        let mut out = [0; 32];
        out[..8].copy_from_slice(&first.to_le_bytes());
        out[8..16].copy_from_slice(&second.to_le_bytes());
        out[16..24].copy_from_slice(&(first ^ second.rotate_left(29)).to_le_bytes());
        out[24..].copy_from_slice(&(second ^ first.rotate_left(13)).to_le_bytes());
        Hash256(out)
    }
}

/// Where the collect walk's bytes go: nowhere.
///
/// That walk exists to gather the timestamps, sequences and references the
/// ranking needs, and its hash is never finished -- every mix it used to do
/// was thrown away at the end of the pass. The values still travel through
/// the sink because the walk is one piece of code for both passes; this
/// makes carrying them free.
struct NullSink;

impl Sink for NullSink {
    fn new(_domain: &[u8]) -> Self {
        Self
    }
    fn reset(&mut self, _domain: &[u8]) {}
    fn tag(&mut self, _value: u8) {}
    fn u32(&mut self, _value: u32) {}
    fn u64(&mut self, _value: u64) {}
    fn i64(&mut self, _value: i64) {}
    fn bytes(&mut self, _value: &[u8]) {}
    fn hash(&mut self, _value: Hash256) {}
    fn finish(&self) -> Hash256 {
        Hash256([0; 32])
    }
}

/// Where a signature's bytes go: the mixer alone, since a signature only
/// orders the entities of one state.
struct SignSink(Mix64);

fn expand_u64(first: u64) -> Hash256 {
    let second = first.rotate_left(32) ^ 0x9e37_79b9_7f4a_7c15;
    let mut out = [0; 32];
    out[..8].copy_from_slice(&first.to_le_bytes());
    out[8..16].copy_from_slice(&second.to_le_bytes());
    out[16..24].copy_from_slice(&(first ^ second.rotate_left(29)).to_le_bytes());
    out[24..].copy_from_slice(&(second ^ first.rotate_left(13)).to_le_bytes());
    Hash256(out)
}

impl SignSink {
    fn finish_u64(&self) -> u64 {
        self.0.finish()
    }
}

impl Sink for SignSink {
    fn new(domain: &[u8]) -> Self {
        let mut mix = Mix64::new(0);
        mix.write(domain);
        Self(mix)
    }
    fn reset(&mut self, domain: &[u8]) {
        let mut mix = Mix64::new(0);
        mix.write(domain);
        self.0 = mix;
    }
    fn tag(&mut self, value: u8) {
        self.0.write_u8(value);
    }
    fn u32(&mut self, value: u32) {
        self.0.write_u32(value);
    }
    fn u64(&mut self, value: u64) {
        self.0.write_u64(value);
    }
    fn i64(&mut self, value: i64) {
        self.0.write_i64(value);
    }
    fn bytes(&mut self, value: &[u8]) {
        self.0.write(value);
    }
    fn hash(&mut self, value: Hash256) {
        self.0.write(&value.0);
    }
    fn finish(&self) -> Hash256 {
        expand_u64(self.0.finish())
    }
}

struct SetFrame<S> {
    items: Vec<Hash256>,
    current: S,
}

const ITEM_DOMAIN: &[u8] = b"vizier-mtg-rules-key-v1/item";

/// Keys go to a [`KeySink`], signatures to a [`SignSink`].
pub struct RulesKeyHasher<'a, S> {
    hash: S,
    mode: Mode<'a>,
    sets: Vec<SetFrame<S>>,
    trace: Option<Vec<String>>,
}

impl<'a, S: Sink> RulesKeyHasher<'a, S> {
    fn new(domain: &[u8], mode: Mode<'a>) -> Self {
        Self {
            hash: S::new(domain),
            mode,
            sets: Vec::new(),
            trace: None,
        }
    }

    fn record(&mut self, line: impl FnOnce() -> String) {
        if let Some(trace) = &mut self.trace {
            trace.push(line());
        }
    }

    fn finish(mut self) -> Hash256 {
        while !self.sets.is_empty() {
            self.end_set();
        }
        self.hash.finish()
    }

    fn sink(&mut self) -> &mut S {
        match self.sets.last_mut() {
            Some(frame) => &mut frame.current,
            None => &mut self.hash,
        }
    }

    const fn collecting(&self) -> bool {
        matches!(self.mode, Mode::Collect(_))
    }

    fn ranks(&self) -> Option<&Ranks> {
        match &self.mode {
            Mode::Collect(_) => None,
            Mode::Sign { ranks, .. } => Some(ranks),
            Mode::Key(labels) => Some(&labels.ranks),
        }
    }

    fn write_ranked(&mut self, table: impl FnOnce(&Ranks) -> Option<u32>, raw: u64) {
        match &self.mode {
            Mode::Collect(_) => {}
            Mode::Sign { ranks, .. } => {
                let ranked = table(ranks);
                self.write_rank(ranked, raw);
            }
            Mode::Key(labels) => {
                let ranked = table(&labels.ranks);
                self.write_rank(ranked, raw);
            }
        }
    }

    fn write_rank(&mut self, ranked: Option<u32>, raw: u64) {
        self.record(|| match ranked {
            Some(rank) => format!("rank {rank} of {raw}"),
            None => format!("unranked {raw}"),
        });
        let sink = self.sink();
        if let Some(rank) = ranked {
            sink.tag(1);
            sink.u32(rank);
        } else {
            sink.tag(0);
            sink.u64(raw);
        }
    }

    /// A reference to an entity: its label in the key; its previous-round
    /// signature, or nothing at all in the first round, in a signature; and
    /// only for an entity the state no longer holds, its written identity.
    fn write_entity(&mut self, signature: Option<u64>, label: Option<u32>, raw: (u32, u32)) {
        let signing = matches!(self.mode, Mode::Sign { .. });
        self.record(|| match (label, signature, signing) {
            (Some(label), _, _) => format!("entity {label}"),
            (None, Some(_), _) => "entity signed".to_owned(),
            (None, None, true) => "entity masked".to_owned(),
            (None, None, false) => format!("entity raw {raw:?}"),
        });
        let sink = self.sink();
        if let Some(label) = label {
            sink.tag(1);
            sink.u32(label);
        } else if let Some(signature) = signature {
            sink.tag(2);
            sink.hash(expand_u64(signature));
        } else if signing {
            sink.tag(3);
        } else {
            sink.tag(0);
            sink.u32(raw.0);
            sink.u32(raw.1);
        }
    }
}

impl<S: Sink> StateHasher for RulesKeyHasher<'_, S> {
    fn tag(&mut self, value: u8) {
        if self.collecting() {
            return;
        }
        self.record(|| format!("tag {value}"));
        self.sink().tag(value);
    }
    fn bool(&mut self, value: bool) {
        if self.collecting() {
            return;
        }
        self.record(|| format!("bool {value}"));
        self.sink().bool(value);
    }
    fn u32(&mut self, value: u32) {
        if self.collecting() {
            return;
        }
        self.record(|| format!("u32 {value}"));
        self.sink().u32(value);
    }
    fn u64(&mut self, value: u64) {
        if self.collecting() {
            return;
        }
        self.record(|| format!("u64 {value}"));
        self.sink().u64(value);
    }
    fn i64(&mut self, value: i64) {
        if self.collecting() {
            return;
        }
        self.record(|| format!("i64 {value}"));
        self.sink().i64(value);
    }
    fn bytes(&mut self, value: &[u8]) {
        if self.collecting() {
            return;
        }
        self.record(|| format!("bytes {value:?}"));
        self.sink().bytes(value);
    }
    fn hash(&mut self, value: Hash256) {
        if self.collecting() {
            return;
        }
        self.record(|| format!("hash {:?}", &value.0[..4]));
        self.sink().hash(value);
    }
    fn value<V: CanonicalEncode + ?Sized>(&mut self, value: &V) {
        if self.collecting() {
            return;
        }
        let mut canonical = CanonicalHasher::new(b"vizier-mtg-rules-key-v1/value");
        value.encode_canonical(&mut canonical);
        let digest = canonical.finish();
        self.record(|| format!("value {:02x?}", &digest.0[..4]));
        self.sink().hash(digest);
    }
    fn note(&mut self, label: &'static str) {
        self.record(|| format!("# {label}"));
    }
    fn component(&mut self, id: CardComponentId) {
        let (signature, label) = match &self.mode {
            Mode::Collect(_) => return,
            Mode::Sign { previous, .. } => (
                previous.and_then(|previous| previous.components.get(id.index()).copied()),
                None,
            ),
            Mode::Key(labels) => (None, labels.components.get(id.index()).copied()),
        };
        // A component the state no longer holds keeps its written identity.
        self.write_entity(signature, label, (id.index(), 0));
    }
    fn object(&mut self, id: ObjectId) {
        let (signature, label) = match &mut self.mode {
            Mode::Collect(collected) => {
                if collected.collect_objects {
                    collected.objects.insert(id);
                }
                return;
            }
            Mode::Sign { previous, .. } => (
                previous.and_then(|previous| previous.objects.get(id.slot, id.generation).copied()),
                None,
            ),
            Mode::Key(labels) => {
                let label = labels
                    .objects
                    .get(id.slot, id.generation)
                    .copied()
                    .or_else(|| {
                        // An object that has left is known by its snapshot.
                        labels
                            .departed
                            .get(&id)
                            .and_then(|snapshot| labels.last_known.get(snapshot.index()))
                            .map(|label| label | (1 << 31))
                    });
                (None, label)
            }
        };
        self.write_entity(signature, label, (id.slot, id.generation));
    }
    fn effect(&mut self, id: EffectId) {
        let (signature, label) = match &self.mode {
            Mode::Collect(_) => return,
            Mode::Sign { previous, .. } => (
                previous.and_then(|previous| previous.effects.get(id.slot, id.generation).copied()),
                None,
            ),
            Mode::Key(labels) => (None, labels.effects.get(id.slot, id.generation).copied()),
        };
        self.write_entity(signature, label, (id.slot, id.generation));
    }
    fn relation(&mut self, id: RelationId) {
        let (signature, label) = match &self.mode {
            Mode::Collect(_) => return,
            Mode::Sign { previous, .. } => (
                previous
                    .and_then(|previous| previous.relations.get(id.slot, id.generation).copied()),
                None,
            ),
            Mode::Key(labels) => (None, labels.relations.get(id.slot, id.generation).copied()),
        };
        self.write_entity(signature, label, (id.slot, id.generation));
    }
    fn last_known(&mut self, id: LastKnownId) {
        let (signature, label) = match &mut self.mode {
            Mode::Collect(collected) => {
                collected.last_known.insert(id.index());
                return;
            }
            Mode::Sign { previous, .. } => (
                previous.and_then(|previous| previous.last_known.get(id.index()).copied()),
                None,
            ),
            Mode::Key(labels) => (None, labels.last_known.get(id.index()).copied()),
        };
        self.write_entity(signature, label, (id.index(), 0));
    }
    fn timestamp(&mut self, value: Timestamp) {
        if let Mode::Collect(collected) = &mut self.mode {
            collected.timestamps.push(value.0);
            return;
        }
        self.write_ranked(|ranks| rank_of(&ranks.timestamps, &value.0), value.0);
    }
    fn effect_timestamp(&mut self, value: Timestamp) {
        if let Mode::Collect(collected) = &mut self.mode {
            collected.effect_times.push(value.0);
            return;
        }
        // Ordered against taps only; the rank among effect times keeps that.
        let rank = self.ranks().map(|ranks| ranks.effects_before(value));
        self.record(|| format!("effect time {rank:?}"));
        if let Some(rank) = rank {
            self.sink().u32(rank);
        }
        if self
            .ranks()
            .is_some_and(|ranks| ranks.has_control_window || ranks.has_keyword_counters)
        {
            self.timestamp(value);
        }
    }
    fn keyword_counter_timestamp(&mut self, value: Timestamp) {
        if let Mode::Collect(collected) = &mut self.mode {
            collected.has_keyword_counters = true;
        }
        self.timestamp(value);
    }
    fn tap_epoch(&mut self, value: Timestamp) {
        let rank = self.ranks().map(|ranks| ranks.effects_before(value));
        self.record(|| format!("tap epoch {rank:?}"));
        if let Some(rank) = rank {
            self.sink().u32(rank);
        }
    }
    fn remembered_tap_epoch(&mut self, source: &ObjectReference, value: Timestamp) {
        let Mode::Key(labels) = &self.mode else {
            return;
        };
        let current = match source {
            ObjectReference::Live(object) => labels
                .tap_epochs
                .get(object.slot, object.generation)
                .copied(),
            ObjectReference::LastKnown(_) => None,
        };
        let holds = current == Some(value);
        self.record(|| format!("remembered tap epoch holds {holds}"));
        self.sink().bool(holds);
    }
    fn provenance_timestamp(&mut self, _value: Timestamp) {}
    fn control_timestamp(&mut self, value: Timestamp) {
        if let Mode::Collect(collected) = &mut self.mode {
            collected.control_times.push(value.0);
            return;
        }
        if self.ranks().is_some_and(|ranks| ranks.has_control_window) {
            self.timestamp(value);
        }
        let Some(count) = self.ranks().map(|ranks| ranks.turn_starts.len()) else {
            return;
        };
        for index in 0..count {
            let controlled = value <= self.ranks().expect("ranks").turn_starts[index];
            self.record(|| format!("controlled before player turn {index}: {controlled}"));
            self.sink().bool(controlled);
        }
    }
    fn control_window_timestamp(&mut self, value: Option<Timestamp>, announcement: bool) {
        if let Mode::Collect(collected) = &mut self.mode {
            if let Some(value) = value {
                collected.control_times.push(value.0);
                collected.has_control_window |= announcement;
            }
            return;
        }
        if self.ranks().is_some_and(|ranks| ranks.has_control_window) {
            self.bool(value.is_some());
            if let Some(value) = value {
                self.timestamp(value);
            }
        }
    }
    fn event(&mut self, _value: EventSeq) {
        // Which event did something is provenance: the rules read only
        // whether it happened, which the surrounding encoding keeps.
    }
    fn sequence(&mut self, class: SequenceClass, value: u64) {
        if class == SequenceClass::Lineage {
            // A lineage is the card an object continues; the rules compare
            // lineages for equality, so it reads as the label of the object
            // that carries it, and as a reference to that object in a
            // signature.
            match &self.mode {
                Mode::Collect(_) => {}
                Mode::Sign { previous, .. } => {
                    let signature =
                        previous.and_then(|previous| previous.lineages.get(&value).copied());
                    self.write_entity(signature, None, (0, 0));
                }
                Mode::Key(labels) => {
                    let label = labels.lineages.get(&value).copied();
                    self.write_rank(label, value);
                }
            }
            return;
        }
        if class == SequenceClass::AbilityInstance {
            // An ability instance is named by the identity of the ability
            // object it was: the generation in the high bits, the slot in
            // the low. The rules compare instances for equality, so it
            // reads as that object, live or remembered by a snapshot.
            let slot = u32::try_from(value & u64::from(u32::MAX)).expect("masked to 32 bits");
            let generation = u32::try_from(value >> 32).expect("shifted to 32 bits");
            match ObjectId::try_from_parts(slot, generation) {
                Ok(object) => self.object(object),
                Err(_) => self.write_entity(None, None, (slot, generation)),
            }
            return;
        }
        if let Mode::Collect(collected) = &mut self.mode {
            collected.sequences.push((class, value));
            return;
        }
        self.write_ranked(|ranks| rank_of(&ranks.sequences, &(class, value)), value);
    }
    fn deck_slot(&mut self, _slot: u32) {}
    fn prior_object(&mut self, value: Option<ObjectId>) {
        let Some(id) = value else {
            return;
        };
        match &self.mode {
            // Do not make an otherwise unreachable historical object relevant.
            Mode::Collect(_) => {}
            Mode::Sign { previous, .. } => {
                if let Some(signature) = previous
                    .and_then(|previous| previous.departed.get(&id))
                    .copied()
                {
                    self.bytes(b"reachable-direct-predecessor-v1");
                    self.sink().hash(expand_u64(signature));
                }
            }
            Mode::Key(labels) => {
                if let Some(label) = labels
                    .departed
                    .get(&id)
                    .and_then(|snapshot| labels.last_known.get(snapshot.index()))
                    .copied()
                {
                    self.bytes(b"reachable-direct-predecessor-v1");
                    self.sink().u32(label);
                }
            }
        }
    }
    fn begin_set(&mut self) {
        if self.collecting() {
            return;
        }
        self.record(|| "set {".to_owned());
        self.sets.push(SetFrame {
            items: Vec::new(),
            current: S::new(ITEM_DOMAIN),
        });
    }
    fn next_item(&mut self) {
        if self.collecting() {
            return;
        }
        self.record(|| ",".to_owned());
        if let Some(frame) = self.sets.last_mut() {
            let item = frame.current.finish();
            frame.current.reset(ITEM_DOMAIN);
            frame.items.push(item);
        }
    }
    fn end_set(&mut self) {
        if self.collecting() {
            return;
        }
        self.record(|| "}".to_owned());
        let Some(mut frame) = self.sets.pop() else {
            return;
        };
        frame.items.sort();
        let sink = self.sink();
        for item in frame.items {
            sink.hash(item);
        }
    }
}

/// Every part of the state the rules can read, with the entity arenas in the
/// given order, or in allocation order when no labels are given yet.
fn walk<H: StateHasher>(state: &MagicState, hash: &mut H, labels: Option<&Labels>) {
    walk_with(state, hash, labels, true);
}

/// As [`walk`], leaving the random number generator out when `with_rng` is
/// false: a proof holds for the draws a line makes, and a table that serves
/// one decision after another keys positions by the board alone.
fn walk_with<H: StateHasher>(
    state: &MagicState,
    hash: &mut H,
    labels: Option<&Labels>,
    with_rng: bool,
) {
    hash.note("participants");
    hash_participants(hash, &state.participants);
    hash.u32(state.root_game.index());
    hash.note("instances");
    hash_len(hash, state.instances.records().len());
    for record in state.instances.records().values() {
        hash_instance_record_with_day_night(hash, record, false);
    }
    hash.note("components");
    match labels {
        Some(labels) => {
            hash_len(hash, labels.component_order.len());
            for id in &labels.component_order {
                if let Some(component) = state.components.get(*id) {
                    hash.note("component");
                    hash_component(hash, component);
                }
            }
        }
        None => {
            hash_len(hash, state.components.len());
            for component in state.components.values() {
                hash_component(hash, component);
            }
        }
    }
    hash.note("owner bindings");
    hash_dense_arena(hash, &state.owner_bindings, hash_owner_binding);
    if let Some(labels) = labels {
        {
            hash.note("objects");
            hash_len(hash, labels.object_order.len());
            for id in &labels.object_order {
                if let Some(object) = state.objects().get(*id) {
                    hash.note("object");
                    hash_object(hash, object);
                }
            }
            hash.note("effects");
            hash_len(hash, labels.effect_order.len());
            for id in &labels.effect_order {
                if let Some(effect) = state.effects().get(*id) {
                    hash.note("effect");
                    hash_effect(hash, effect);
                }
            }
            hash.note("relations");
            hash_len(hash, labels.relation_order.len());
            for id in &labels.relation_order {
                if let Some(relation) = state.relations().get(*id) {
                    hash.note("relation");
                    hash_relation(hash, relation);
                }
            }
            hash.note("last known");
            hash_len(hash, labels.last_known_order.len());
            for id in &labels.last_known_order {
                if let Some(snapshot) = state.last_known.get(*id) {
                    hash.note("snapshot");
                    hash_last_known(hash, snapshot);
                }
            }
        }
    } else {
        for (_, object) in state.objects().iter() {
            hash_object(hash, object);
        }
        for (_, effect) in state.effects().iter() {
            hash_effect(hash, effect);
        }
        for (_, relation) in state.relations().iter() {
            hash_relation(hash, relation);
        }
        // Snapshots are read only through references: the ones the live
        // state reaches are collected after this walk, and the rest are
        // history the rules cannot read.
    }
    hash.note("record schemas");
    hash_len(hash, state.record_schemas.len());
    for (id, schema) in state.record_schemas.iter() {
        hash.u32(id.0);
        hash_record_schema(hash, schema);
    }
    hash.note("records");
    hash_records(hash, state.records());
    hash.note("scheduler");
    hash_scheduler(hash, &state.scheduler);
    if with_rng {
        hash.note("rng");
        hash.value(&state.rng);
    }
    hash.note("status");
    hash_match_status(hash, &state.status);
    super::hash_key_day_night::hash(state, hash);
}

/// What refers to each object, as identity-free content: the mana it has
/// floating, the payments it made for spells and abilities on the stack and
/// for remembered spells, the spells targeting it, its relations
/// and its part in combat. An object's signature carries these, since two
/// otherwise identical objects differ by which of them was tapped for a
/// spell or is being targeted, and a signature sees only what the entity
/// itself refers to.
fn referrers(state: &MagicState, reachable: &FastSet<u32>) -> SlotTable<Vec<u64>> {
    let mut features: SlotTable<Vec<u64>> = SlotTable::new(state.object_directory.slots().len());
    let mut add = |object: ObjectId, encode: &dyn Fn(&mut SignSink)| {
        let mut hash = SignSink::new(b"vizier-mtg-rules-key-v1/referrer");
        encode(&mut hash);
        let feature = hash.finish_u64();
        match features.entries.get_mut(object.slot as usize) {
            Some(Some((generation, list))) if *generation == object.generation => {
                list.push(feature);
            }
            _ => features.insert(object.slot, object.generation, vec![feature]),
        }
    };
    let source_object = |source: &RulesSource| match source {
        RulesSource::Object(ObjectReference::Live(object)) => Some(*object),
        _ => None,
    };
    for instance in state.instances.values() {
        for player in instance.players.values() {
            // Where in the pool a source's mana sits, since the pool is keyed
            // in order: two identical sources floating mana in either order
            // are one position, and only the place in the pool tells their
            // labels apart.
            for (index, mana) in player.mana.iter().enumerate() {
                if let ObjectReference::Live(object) = mana.source {
                    add(object, &|hash| {
                        hash.tag(1);
                        hash.tag(mana_kind_tag(mana.kind));
                        hash.i64(mana.amount.get());
                        hash.u32(player.id.0);
                        hash.u64(index as u64);
                    });
                }
                if let Some(ObjectReference::Live(spell)) = mana
                    .cast_only
                    .as_ref()
                    .and_then(|restriction| restriction.spell.as_ref())
                {
                    add(*spell, &|hash| {
                        hash.tag(7);
                        hash.u32(player.id.0);
                        hash.u64(index as u64);
                    });
                }
            }
        }
        for (_, flow) in instance.flows.iter() {
            if let Some(combat) = &flow.combat {
                for attacker in &combat.attackers {
                    add(attacker.attacker, &|hash| hash.tag(2));
                }
                for blocker in &combat.blockers {
                    add(blocker.blocker, &|hash| hash.tag(3));
                }
            }
        }
    }
    for (id, object) in state.objects().iter() {
        let (payments, choices) = match &object.role {
            ObjectRole::Spell(spell) => (&spell.payment.payments, &spell.choices),
            ObjectRole::StackAbility(ability) => (&ability.payment.payments, &ability.choices),
            _ => continue,
        };
        for payment in payments {
            if let Some(source) = source_object(&payment.source) {
                add(source, &|hash| {
                    hash.tag(4);
                    hash.u32(payment.requirement.0);
                    hash.tag(mana_kind_tag(payment.kind));
                    hash.i64(payment.amount.get());
                    hash.u32(id.slot);
                });
            }
        }
        for (index, group) in choices.target_groups.iter().enumerate() {
            for target in &group.targets {
                if let TargetRef::Object(target) = target {
                    add(*target, &|hash| {
                        hash.tag(5);
                        hash.u64(index as u64);
                        hash.u32(id.slot);
                    });
                }
            }
        }
    }
    // A spell that has left the stack keeps its payments in its snapshot, so
    // the sources that paid for it still differ by what each one paid.
    for (id, snapshot) in state.last_known.iter() {
        let ObjectRole::Spell(spell) = &snapshot.object.role else {
            continue;
        };
        if !reachable.contains(&id.index()) {
            continue;
        }
        for payment in &spell.payment.payments {
            if let Some(source) = source_object(&payment.source) {
                add(source, &|hash| {
                    hash.tag(8);
                    hash.u32(payment.requirement.0);
                    hash.tag(mana_kind_tag(payment.kind));
                    hash.i64(payment.amount.get());
                });
            }
        }
    }
    for (_, relation) in state.relations().iter() {
        for (end, other) in [(relation.from, relation.to), (relation.to, relation.from)] {
            if let RelationEndpoint::Object(object) = end {
                add(object, &|hash| {
                    hash.tag(6);
                    hash.tag(relation_kind_tag(relation.kind));
                    hash.bool(end == relation.from);
                    hash.tag(match other {
                        RelationEndpoint::Object(_) => 1,
                        RelationEndpoint::Component(_) => 2,
                        RelationEndpoint::Player(_) => 3,
                        RelationEndpoint::Team(_) => 4,
                        RelationEndpoint::Region(_) => 5,
                        RelationEndpoint::Effect(_) => 6,
                    });
                    let mut source = CanonicalHasher::new(b"vizier-mtg-rules-key-v1/source");
                    hash_rules_source(&mut source, &relation.source);
                    hash.hash(source.finish());
                });
            }
        }
    }
    for entry in features.entries.iter_mut().flatten() {
        entry.1.sort_unstable_by_key(|sig| sig.swap_bytes());
    }
    features
}

fn mana_kind_tag(kind: ManaKind) -> u8 {
    match kind {
        ManaKind::White => 1,
        ManaKind::Blue => 2,
        ManaKind::Black => 3,
        ManaKind::Red => 4,
        ManaKind::Green => 5,
        ManaKind::Colorless => 6,
    }
}

fn relation_kind_tag(kind: RelationKind) -> u8 {
    let ranks = Ranks::default();
    let mut scratch: RulesKeyHasher<'_, SignSink> = RulesKeyHasher::new(
        b"vizier-mtg-rules-key-v1/relation",
        Mode::Sign {
            ranks: &ranks,
            previous: None,
        },
    );
    hash_relation_kind(&mut scratch, kind);
    (scratch.hash.finish_u64() & 0xff) as u8
}

fn sign<'a>(
    ranks: &'a Ranks,
    previous: Option<&'a Signatures>,
    encode: impl FnOnce(&mut RulesKeyHasher<'a, SignSink>),
) -> u64 {
    let mut hash: RulesKeyHasher<'a, SignSink> = RulesKeyHasher::new(
        b"vizier-mtg-rules-key-v1/signature",
        Mode::Sign { ranks, previous },
    );
    encode(&mut hash);
    while !hash.sets.is_empty() {
        hash.end_set();
    }
    hash.hash.finish_u64()
}

impl Labels {
    /// Two refinement rounds: an entity's signature is its own content, then
    /// its content with the signatures of everything it refers to, which
    /// tells apart two otherwise identical cards by what has happened to
    /// them. Ties keep allocation order, which only ever under-merges.
    fn build(state: &MagicState) -> Self {
        let mut collected = Collected {
            collect_objects: !state.last_known.is_empty(),
            ..Collected::default()
        };
        {
            let _span = crate::state::profile::span("key_collect");
            let mut hash: RulesKeyHasher<'_, NullSink> =
                RulesKeyHasher::new(b"vizier-mtg-rules-key-v1", Mode::Collect(&mut collected));
            walk(state, &mut hash, None);
        }
        let span_ranks = crate::state::profile::span("key_ranks");
        let span_reach = crate::state::profile::span("key_reachable");
        let reachable = reachable_snapshots(state, &mut collected);
        drop(span_reach);
        if collected.has_control_window {
            collected.timestamps.append(&mut collected.control_times);
        }
        if collected.has_control_window || collected.has_keyword_counters {
            collected
                .timestamps
                .extend_from_slice(&collected.effect_times);
        }
        let ranks = Ranks {
            timestamps: rank(std::mem::take(&mut collected.timestamps)),
            has_control_window: collected.has_control_window,
            has_keyword_counters: collected.has_keyword_counters,
            effect_times: rank(std::mem::take(&mut collected.effect_times)),
            sequences: rank(std::mem::take(&mut collected.sequences)),
            turn_starts: state
                .instances
                .iter()
                .flat_map(|(_, game)| game.flows.iter())
                .flat_map(|(_, flow)| {
                    flow.turn
                        .player_turn_starts
                        .values()
                        .chain(flow.turn.player_upkeep_starts.values())
                        .chain(flow.turn.previous_player_upkeep_starts.values())
                        .copied()
                })
                .collect(),
        };
        drop(span_ranks);
        let span_referrers = crate::state::profile::span("key_referrers");
        let referrers = referrers(state, &reachable);
        drop(span_referrers);
        let span_sign = crate::state::profile::span("key_sign");
        let mut previous: Option<Signatures> = None;
        for _ in 0..2 {
            let mut next = Signatures::new(state);
            for (id, component) in state.components.iter() {
                let signature = sign(&ranks, previous.as_ref(), |hash| {
                    hash_component(hash, component);
                });
                next.components.insert(id.index(), signature);
            }
            for (id, object) in state.objects().iter() {
                let signature = sign(&ranks, previous.as_ref(), |hash| {
                    hash_object(hash, object);
                    if let Some(features) = referrers.get(id.slot, id.generation) {
                        for feature in features {
                            hash.hash(expand_u64(*feature));
                        }
                    }
                });
                next.objects.insert(id.slot, id.generation, signature);
                next.lineages
                    .entry(object.provenance.lineage.0)
                    .or_insert(signature);
            }
            for (id, effect) in state.effects().iter() {
                let signature = sign(&ranks, previous.as_ref(), |hash| hash_effect(hash, effect));
                next.effects.insert(id.slot, id.generation, signature);
            }
            for (id, relation) in state.relations().iter() {
                let signature = sign(&ranks, previous.as_ref(), |hash| {
                    hash_relation(hash, relation);
                });
                next.relations.insert(id.slot, id.generation, signature);
            }
            for (id, snapshot) in state.last_known.iter() {
                if !reachable.contains(&id.index()) {
                    continue;
                }
                let signature = sign(&ranks, previous.as_ref(), |hash| {
                    hash_last_known(hash, snapshot);
                });
                next.last_known.insert(id.index(), signature);
                next.departed
                    .entry(snapshot.object.id)
                    .and_modify(|existing| {
                        if signature.swap_bytes() > existing.swap_bytes() {
                            *existing = signature;
                        }
                    })
                    .or_insert(signature);
            }
            previous = Some(next);
        }
        drop(span_sign);
        let _span_order = crate::state::profile::span("key_order");
        let signatures = previous.unwrap_or_else(|| Signatures::new(state));
        let component_order = order(
            state
                .components
                .iter()
                .filter_map(|(id, _)| Some((*signatures.components.get(id.index())?, id)))
                .collect(),
        );
        let object_order = order(
            state
                .objects()
                .iter()
                .filter_map(|(id, _)| Some((*signatures.objects.get(id.slot, id.generation)?, id)))
                .collect(),
        );
        let effect_order = order(
            state
                .effects()
                .iter()
                .filter_map(|(id, _)| Some((*signatures.effects.get(id.slot, id.generation)?, id)))
                .collect(),
        );
        let relation_order = order(
            state
                .relations()
                .iter()
                .filter_map(|(id, _)| {
                    Some((*signatures.relations.get(id.slot, id.generation)?, id))
                })
                .collect(),
        );
        let last_known_order = order(
            state
                .last_known
                .iter()
                .filter_map(|(id, _)| Some((*signatures.last_known.get(id.index())?, id)))
                .collect(),
        );
        let mut labels = Self {
            ranks,
            components: DenseTable::new(state.components.len()),
            objects: SlotTable::new(state.object_directory.slots().len()),
            effects: SlotTable::new(state.effect_directory.slots().len()),
            relations: SlotTable::new(state.relation_directory.slots().len()),
            last_known: DenseTable::new(state.last_known.len()),
            departed: FastMap::default(),
            lineages: FastMap::default(),
            tap_epochs: SlotTable::new(state.object_directory.slots().len()),
            component_order,
            object_order,
            effect_order,
            relation_order,
            last_known_order,
        };
        for (index, id) in labels.component_order.iter().enumerate() {
            labels.components.insert(id.index(), label(index));
        }
        for (index, id) in labels.object_order.iter().enumerate() {
            labels.objects.insert(id.slot, id.generation, label(index));
            if let Some(object) = state.objects().get(*id) {
                labels
                    .lineages
                    .entry(object.provenance.lineage.0)
                    .or_insert(label(index));
                if let ObjectRole::Permanent(permanent) = &object.role {
                    labels
                        .tap_epochs
                        .insert(id.slot, id.generation, permanent.tap_state_epoch);
                }
            }
        }
        for (index, id) in labels.effect_order.iter().enumerate() {
            labels.effects.insert(id.slot, id.generation, label(index));
        }
        for (index, id) in labels.relation_order.iter().enumerate() {
            labels
                .relations
                .insert(id.slot, id.generation, label(index));
        }
        for (index, id) in labels.last_known_order.iter().enumerate() {
            labels.last_known.insert(id.index(), label(index));
            if let Some(snapshot) = state.last_known.get(*id) {
                labels.departed.insert(snapshot.object.id, *id);
                labels
                    .lineages
                    .entry(snapshot.object.provenance.lineage.0)
                    .or_insert(label(index) | (1 << 31));
            }
        }
        labels
    }
}

impl MagicState {
    /// A key of everything the rules can read from this state and nothing
    /// else, under which two states the rules cannot tell apart are equal.
    /// It is never a substitute for the canonical hash.
    #[must_use]
    pub fn rules_key(&self) -> Hash256 {
        let labels = Labels::build(self);
        let _span = crate::state::profile::span("key_walk");
        let mut hash: RulesKeyHasher<'_, KeySink> =
            RulesKeyHasher::new(b"vizier-mtg-rules-key-v1", Mode::Key(&labels));
        walk(self, &mut hash, Some(&labels));
        hash.finish()
    }

    /// The rules key, with the label each of `objects` has in it: `None` for
    /// an object the state no longer holds. A position that names objects by
    /// label rather than identity names one object whatever identity it was
    /// given.
    #[must_use]
    pub fn rules_key_labelling(&self, objects: &[ObjectId]) -> (Hash256, Vec<Option<u32>>) {
        let labels = Labels::build(self);
        let named = objects
            .iter()
            .map(|id| labels.objects.get(id.slot, id.generation).copied())
            .collect();
        let _span = crate::state::profile::span("key_walk");
        let mut hash: RulesKeyHasher<'_, KeySink> =
            RulesKeyHasher::new(b"vizier-mtg-rules-key-v1", Mode::Key(&labels));
        walk(self, &mut hash, Some(&labels));
        (hash.finish(), named)
    }

    /// The rules key without the random number generator: what a proof
    /// found holds for the draws its line made, so a position keeps its
    /// proof under any generator state.
    #[must_use]
    pub fn rules_key_without_rng(&self) -> Hash256 {
        let labels = Labels::build(self);
        let mut hash: RulesKeyHasher<'_, KeySink> =
            RulesKeyHasher::new(b"vizier-mtg-rules-key-v1", Mode::Key(&labels));
        walk_with(self, &mut hash, Some(&labels), false);
        hash.finish()
    }

    /// What the rules key encodes, one line per value, for telling two
    /// states apart in a test.
    #[doc(hidden)]
    #[must_use]
    pub fn rules_key_trace(&self) -> Vec<String> {
        let labels = Labels::build(self);
        let mut hash: RulesKeyHasher<'_, KeySink> =
            RulesKeyHasher::new(b"vizier-mtg-rules-key-v1", Mode::Key(&labels));
        hash.trace = Some(Vec::new());
        walk(self, &mut hash, Some(&labels));
        hash.trace.take().unwrap_or_default()
    }
}
