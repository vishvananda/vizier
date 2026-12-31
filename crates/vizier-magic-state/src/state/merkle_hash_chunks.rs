//! Chunked object-arena and sub-sectioned instance Merkle caches for
//! state-hash profile 132 and later.
//!
//! Instead of rehashing the full object arena on any single-object change or
//! rehashing entire libraries on every priority/turn/mana change, profile 132:
//! - splits `Section::Objects` into 16-slot binary Merkle chunks plus a small
//!   metadata leaf for `slot_count` and `free_stack`;
//! - splits each live `GameInstanceState` in `Section::Instances` into seven
//!   independent sub-leaves (`Meta`, `Players`, per-region `Regions` Merkle
//!   tree, `Flows`, `Knowledge`, `Execution`, `RulesHistory`).
#![forbid(clippy::wildcard_enum_match_arm)]

use smallvec::SmallVec;
use vizier_core::{ArenaSlotRef, CanonicalHasher, Hash256, ObjectId};

use super::super::hash::{
    hash_execution, hash_instance_flows, hash_instance_meta, hash_instance_players,
    hash_instance_record_with_day_night, hash_knowledge, hash_len, hash_region, hash_rules_history,
};
use super::super::hash_entity::{hash_component, hash_last_known, hash_object};
use super::super::{
    CardComponentId, DamageRecipient, GameInstanceId, GameInstanceRecord, GameInstanceState,
    MagicEventKind, MagicState, RegionId, ZoneChangeBatch,
};

pub(super) const CHUNKED_PROFILE: u32 = 132;
const OBJECT_CHUNK_SIZE: usize = 16;
const COMPONENT_CHUNK_SIZE: usize = 32;
const LAST_KNOWN_CHUNK_SIZE: usize = 16;
const INSTANCE_SUB_COUNT: usize = 7;

#[derive(Clone)]
pub(super) struct DynamicMerkleTree {
    leaves: Vec<Hash256>,
    leaf_base: usize,
    nodes: Vec<Hash256>,
}

impl DynamicMerkleTree {
    pub(super) fn from_leaves(leaves: Vec<Hash256>) -> Self {
        let leaf_count = leaves.len();
        if leaf_count == 0 {
            return Self {
                leaves,
                leaf_base: 0,
                nodes: Vec::new(),
            };
        }
        let leaf_base = leaf_count.next_power_of_two();
        let mut nodes = vec![Hash256::ZERO; leaf_base * 2];
        for (index, value) in leaves.iter().enumerate() {
            nodes[leaf_base + index] = v2_leaf(index, *value);
        }
        for index in leaf_count..leaf_base {
            nodes[leaf_base + index] = v2_leaf(index, v2_empty_leaf(index));
        }
        for node in (1..leaf_base).rev() {
            nodes[node] = v2_node(nodes[node * 2], nodes[node * 2 + 1]);
        }
        Self {
            leaves,
            leaf_base,
            nodes,
        }
    }

    pub(super) fn len(&self) -> usize {
        self.leaves.len()
    }

    pub(super) fn root(&self) -> Hash256 {
        if self.leaves.is_empty() {
            return CanonicalHasher::new(b"vizier-mtg-merkle-state-v2/empty-tree").finish();
        }
        self.nodes[1]
    }

    pub(super) fn resize_and_update(&mut self, new_len: usize, updates: &[(usize, Hash256)]) {
        if new_len == 0 {
            self.leaves.clear();
            self.leaf_base = 0;
            self.nodes.clear();
            return;
        }
        let old_len = self.leaves.len();
        let new_base = new_len.next_power_of_two();
        if new_base != self.leaf_base {
            self.leaves.resize(new_len, Hash256::ZERO);
            for &(index, value) in updates {
                if index < new_len {
                    self.leaves[index] = value;
                }
            }
            *self = Self::from_leaves(std::mem::take(&mut self.leaves));
            return;
        }
        self.leaves.resize(new_len, Hash256::ZERO);
        let mut dirty: SmallVec<[bool; 256]> = smallvec::smallvec![false; self.leaf_base];
        // If shrinking within the same power-of-two base, reset newly vacant leaves.
        if new_len < old_len {
            for index in new_len..old_len {
                let mut node = self.leaf_base + index;
                self.nodes[node] = v2_leaf(index, v2_empty_leaf(index));
                while node > 1 {
                    node /= 2;
                    dirty[node] = true;
                }
            }
        }
        for &(index, value) in updates {
            if index < new_len {
                self.leaves[index] = value;
                let mut node = self.leaf_base + index;
                self.nodes[node] = v2_leaf(index, value);
                while node > 1 {
                    node /= 2;
                    dirty[node] = true;
                }
            }
        }
        for node in (1..self.leaf_base).rev() {
            if dirty[node] {
                self.nodes[node] = v2_node(self.nodes[node * 2], self.nodes[node * 2 + 1]);
            }
        }
    }
}

fn v2_empty_leaf(index: usize) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-mtg-merkle-state-v2/empty-leaf");
    hash.u64(index.try_into().expect("Merkle leaf index fits u64"));
    hash.finish()
}

fn v2_leaf(index: usize, value: Hash256) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-mtg-merkle-state-v2/leaf");
    hash.u64(index.try_into().expect("Merkle leaf index fits u64"));
    hash.hash(value);
    hash.finish()
}

fn v2_node(left: Hash256, right: Hash256) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-mtg-merkle-state-v2/node");
    hash.hash(left);
    hash.hash(right);
    hash.finish()
}

#[derive(Clone)]
pub(super) struct ObjectsMerkleCache {
    meta_hash: Hash256,
    chunks: DynamicMerkleTree,
    root: Hash256,
    tracked_designations: Vec<ObjectId>,
    tracked_references: Vec<ObjectId>,
}

#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one batch can change several independent parts of the objects"
)]
pub(super) struct ObjectsDirty {
    pub(super) all: bool,
    pub(super) meta: bool,
    pub(super) zone_change: bool,
    pub(super) sync_tracked: bool,
    pub(super) chunks: SmallVec<[usize; 8]>,
}

impl ObjectsDirty {
    fn mark_slot(&mut self, slot: u32) {
        let chunk = usize::try_from(slot).expect("slot fits usize") / OBJECT_CHUNK_SIZE;
        if !self.chunks.contains(&chunk) {
            self.chunks.push(chunk);
        }
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.all || self.meta || self.zone_change || !self.chunks.is_empty()
    }
}

impl ObjectsMerkleCache {
    pub(super) fn from_state(state: &MagicState) -> Self {
        let slot_count = state.objects().slot_count();
        let chunk_count = slot_count.div_ceil(OBJECT_CHUNK_SIZE);
        let leaves = (0..chunk_count)
            .map(|chunk| hash_object_chunk(state, chunk))
            .collect();
        let chunks = DynamicMerkleTree::from_leaves(leaves);
        let meta_hash = hash_objects_meta(state);
        let root = combine_objects_root(meta_hash, chunks.root());
        Self {
            meta_hash,
            chunks,
            root,
            tracked_designations: state.objects_with_designations(),
            tracked_references: state.object_information_reference_candidates(),
        }
    }

    pub(super) fn root(&self) -> Hash256 {
        self.root
    }

    pub(super) fn refresh(&mut self, state: &MagicState, dirty: &mut ObjectsDirty) -> Hash256 {
        if dirty.all {
            *self = Self::from_state(state);
            return self.root;
        }
        let slot_count = state.objects().slot_count();
        let new_chunk_count = slot_count.div_ceil(OBJECT_CHUNK_SIZE);
        let old_chunk_count = self.chunks.len();
        if new_chunk_count != old_chunk_count {
            dirty.meta = true;
            for chunk in old_chunk_count..new_chunk_count {
                if !dirty.chunks.contains(&chunk) {
                    dirty.chunks.push(chunk);
                }
            }
        }
        if dirty.zone_change {
            for &id in &self.tracked_designations {
                dirty.mark_slot(id.slot);
            }
            for &id in &self.tracked_references {
                dirty.mark_slot(id.slot);
            }
            let current_designations = state.objects_with_designations();
            let current_references = state.object_information_reference_candidates();
            for &id in &current_designations {
                dirty.mark_slot(id.slot);
            }
            for &id in &current_references {
                dirty.mark_slot(id.slot);
            }
            self.tracked_designations = current_designations;
            self.tracked_references = current_references;
        } else if dirty.sync_tracked {
            self.tracked_designations = state.objects_with_designations();
            self.tracked_references = state.object_information_reference_candidates();
        }
        if dirty.meta {
            self.meta_hash = hash_objects_meta(state);
        }
        if !dirty.chunks.is_empty() || new_chunk_count != old_chunk_count {
            let mut updates: SmallVec<[(usize, Hash256); 8]> = SmallVec::new();
            for &chunk in &dirty.chunks {
                if chunk < new_chunk_count {
                    updates.push((chunk, hash_object_chunk(state, chunk)));
                }
            }
            self.chunks.resize_and_update(new_chunk_count, &updates);
        }
        self.root = combine_objects_root(self.meta_hash, self.chunks.root());
        self.root
    }
}

fn hash_object_chunk(state: &MagicState, chunk: usize) -> Hash256 {
    let objects = state.objects();
    let start = chunk * OBJECT_CHUNK_SIZE;
    let end = (start + OBJECT_CHUNK_SIZE).min(objects.slot_count());
    let mut hash = CanonicalHasher::new(b"vizier-mtg-merkle-state-v2/object-chunk");
    hash.u64(chunk.try_into().expect("chunk index fits u64"));
    hash.u64((end - start).try_into().expect("chunk length fits u64"));
    for slot in start..end {
        match objects.slot_at(slot).expect("validated object slot") {
            ArenaSlotRef::Vacant { generation } => {
                hash.tag(0);
                hash.u32(generation);
            }
            ArenaSlotRef::Occupied { generation, value } => {
                hash.tag(1);
                hash.u32(generation);
                hash_object(&mut hash, value);
            }
        }
    }
    hash.finish()
}

fn hash_objects_meta(state: &MagicState) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-mtg-merkle-state-v2/objects-meta");
    hash.u64(
        state
            .objects()
            .slot_count()
            .try_into()
            .expect("slot count fits u64"),
    );
    let free_stack = state.object_directory.free_stack();
    hash_len(&mut hash, free_stack.len());
    for free in free_stack {
        hash.u32(*free);
    }
    hash.finish()
}

fn combine_objects_root(meta: Hash256, chunks_root: Hash256) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-mtg-merkle-state-v2/objects-root");
    hash.hash(meta);
    hash.hash(chunks_root);
    hash.finish()
}

#[derive(Clone)]
pub(super) struct ComponentsMerkleCache {
    len: usize,
    chunks: DynamicMerkleTree,
    root: Hash256,
    tracked_designations: Vec<CardComponentId>,
}

#[derive(Default)]
pub(super) struct ComponentsDirty {
    pub(super) all: bool,
    pub(super) zone_change: bool,
    pub(super) chunks: SmallVec<[usize; 8]>,
}

impl ComponentsDirty {
    fn mark_id(&mut self, id: CardComponentId) {
        let chunk =
            usize::try_from(id.index()).expect("component index fits usize") / COMPONENT_CHUNK_SIZE;
        if !self.chunks.contains(&chunk) {
            self.chunks.push(chunk);
        }
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.all || self.zone_change || !self.chunks.is_empty()
    }
}

impl ComponentsMerkleCache {
    pub(super) fn from_state(state: &MagicState) -> Self {
        let len = state.components.len();
        let chunk_count = len.div_ceil(COMPONENT_CHUNK_SIZE);
        let leaves = (0..chunk_count)
            .map(|chunk| hash_component_chunk(state, chunk))
            .collect();
        let chunks = DynamicMerkleTree::from_leaves(leaves);
        let root = combine_components_root(len, chunks.root());
        let tracked_designations = state
            .components
            .iter()
            .filter_map(|(id, component)| (!component.designations.is_empty()).then_some(id))
            .collect();
        Self {
            len,
            chunks,
            root,
            tracked_designations,
        }
    }

    pub(super) fn root(&self) -> Hash256 {
        self.root
    }

    pub(super) fn refresh(&mut self, state: &MagicState, dirty: &mut ComponentsDirty) -> Hash256 {
        let new_len = state.components.len();
        if dirty.all || new_len < self.len {
            *self = Self::from_state(state);
            return self.root;
        }
        let new_chunk_count = new_len.div_ceil(COMPONENT_CHUNK_SIZE);
        if new_len > self.len {
            let first = self.len / COMPONENT_CHUNK_SIZE;
            for chunk in first..new_chunk_count {
                if !dirty.chunks.contains(&chunk) {
                    dirty.chunks.push(chunk);
                }
            }
        }
        if dirty.zone_change && !self.tracked_designations.is_empty() {
            for &id in &self.tracked_designations {
                dirty.mark_id(id);
            }
        }
        if !dirty.chunks.is_empty() || new_len != self.len {
            let mut updates: SmallVec<[(usize, Hash256); 8]> = SmallVec::new();
            for &chunk in &dirty.chunks {
                if chunk < new_chunk_count {
                    updates.push((chunk, hash_component_chunk(state, chunk)));
                }
            }
            self.chunks.resize_and_update(new_chunk_count, &updates);
            self.len = new_len;
            self.root = combine_components_root(new_len, self.chunks.root());
        }
        self.root
    }
}

fn hash_component_chunk(state: &MagicState, chunk: usize) -> Hash256 {
    let start = chunk * COMPONENT_CHUNK_SIZE;
    let end = (start + COMPONENT_CHUNK_SIZE).min(state.components.len());
    let mut hash = CanonicalHasher::new(b"vizier-mtg-merkle-state-v2/component-chunk");
    hash.u64(chunk.try_into().expect("chunk index fits u64"));
    hash.u64((end - start).try_into().expect("chunk length fits u64"));
    for idx in start..end {
        if let Some(component) = state.components.get_index(idx) {
            hash_component(&mut hash, component);
        }
    }
    hash.finish()
}

fn combine_components_root(len: usize, chunks_root: Hash256) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-mtg-merkle-state-v2/components-root");
    hash_len(&mut hash, len);
    hash.hash(chunks_root);
    hash.finish()
}

#[derive(Clone)]
pub(super) struct LastKnownMerkleCache {
    len: usize,
    chunks: DynamicMerkleTree,
    root: Hash256,
}

impl LastKnownMerkleCache {
    pub(super) fn from_state(state: &MagicState) -> Self {
        let len = state.last_known.len();
        let chunk_count = len.div_ceil(LAST_KNOWN_CHUNK_SIZE);
        let leaves = (0..chunk_count)
            .map(|chunk| hash_last_known_chunk(state, chunk))
            .collect();
        let chunks = DynamicMerkleTree::from_leaves(leaves);
        let root = combine_last_known_root(len, chunks.root());
        Self { len, chunks, root }
    }

    pub(super) fn root(&self) -> Hash256 {
        self.root
    }

    pub(super) fn refresh(&mut self, state: &MagicState) -> Hash256 {
        let new_len = state.last_known.len();
        if new_len < self.len {
            *self = Self::from_state(state);
            return self.root;
        }
        if new_len == self.len {
            return self.root;
        }
        let first_chunk = self.len / LAST_KNOWN_CHUNK_SIZE;
        let new_chunk_count = new_len.div_ceil(LAST_KNOWN_CHUNK_SIZE);
        let mut updates: SmallVec<[(usize, Hash256); 4]> = SmallVec::new();
        for chunk in first_chunk..new_chunk_count {
            updates.push((chunk, hash_last_known_chunk(state, chunk)));
        }
        self.chunks.resize_and_update(new_chunk_count, &updates);
        self.len = new_len;
        self.root = combine_last_known_root(new_len, self.chunks.root());
        self.root
    }
}

fn hash_last_known_chunk(state: &MagicState, chunk: usize) -> Hash256 {
    let start = chunk * LAST_KNOWN_CHUNK_SIZE;
    let end = (start + LAST_KNOWN_CHUNK_SIZE).min(state.last_known.len());
    let mut hash = CanonicalHasher::new(b"vizier-mtg-merkle-state-v2/last-known-chunk");
    hash.u64(chunk.try_into().expect("chunk index fits u64"));
    hash.u64((end - start).try_into().expect("chunk length fits u64"));
    for idx in start..end {
        if let Some(record) = state.last_known.get_index(idx) {
            hash_last_known(&mut hash, record);
        }
    }
    hash.finish()
}

fn combine_last_known_root(len: usize, chunks_root: Hash256) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-mtg-merkle-state-v2/last-known-root");
    hash_len(&mut hash, len);
    hash.hash(chunks_root);
    hash.finish()
}

#[derive(Clone, Copy)]
#[repr(usize)]
pub(super) enum InstanceSub {
    Meta = 0,
    Players = 1,
    Regions = 2,
    Flows = 3,
    Knowledge = 4,
    Execution = 5,
    RulesHistory = 6,
}

impl InstanceSub {
    const fn index(self) -> usize {
        self as usize
    }

    const fn domain(self) -> &'static [u8] {
        match self {
            Self::Meta => b"vizier-mtg-merkle-state-v2/instance-meta",
            Self::Players => b"vizier-mtg-merkle-state-v2/instance-players",
            Self::Regions => b"vizier-mtg-merkle-state-v2/instance-regions",
            Self::Flows => b"vizier-mtg-merkle-state-v2/instance-flows",
            Self::Knowledge => b"vizier-mtg-merkle-state-v2/instance-knowledge",
            Self::Execution => b"vizier-mtg-merkle-state-v2/instance-execution",
            Self::RulesHistory => b"vizier-mtg-merkle-state-v2/instance-rules-history",
        }
    }
}

#[derive(Clone)]
struct LiveInstanceCache {
    subs: [Hash256; INSTANCE_SUB_COUNT],
    regions: DynamicMerkleTree,
    root: Hash256,
}

#[derive(Clone)]
enum InstanceEntry {
    Live(Box<LiveInstanceCache>),
    Retired(Hash256),
}

impl InstanceEntry {
    fn root(&self) -> Hash256 {
        match self {
            Self::Live(live) => live.root,
            Self::Retired(hash) => *hash,
        }
    }
}

#[derive(Clone)]
pub(super) struct InstancesMerkleCache {
    entries: Vec<InstanceEntry>,
    root: Hash256,
}

#[derive(Default)]
struct InstanceDirty {
    all: bool,
    subs: [bool; INSTANCE_SUB_COUNT],
    regions_all: bool,
    regions: SmallVec<[u32; 4]>,
}

impl InstanceDirty {
    fn is_dirty(&self) -> bool {
        self.all || self.regions_all || !self.regions.is_empty() || self.subs.iter().any(|&b| b)
    }

    fn mark_region(&mut self, region: RegionId) {
        let index = region.index();
        if !self.regions.contains(&index) {
            self.regions.push(index);
        }
    }
}

#[derive(Default)]
pub(super) struct InstancesDirty {
    pub(super) rebuild_all: bool,
    entries: SmallVec<[(usize, InstanceDirty); 2]>,
}

impl InstancesDirty {
    fn entry_mut(&mut self, game: GameInstanceId) -> &mut InstanceDirty {
        let idx = usize::try_from(game.index()).expect("game index fits usize");
        if let Some(pos) = self.entries.iter().position(|(id, _)| *id == idx) {
            &mut self.entries[pos].1
        } else {
            self.entries.push((idx, InstanceDirty::default()));
            let last = self.entries.len() - 1;
            &mut self.entries[last].1
        }
    }

    fn mark_sub(&mut self, game: GameInstanceId, sub: InstanceSub) {
        self.entry_mut(game).subs[sub.index()] = true;
    }

    fn mark_region(&mut self, game: GameInstanceId, region: RegionId) {
        self.entry_mut(game).mark_region(region);
    }

    fn mark_players_in_outside_scope(&mut self, state: &MagicState, game: GameInstanceId) {
        let mut current = Some(game);
        let limit = state.instances.len();
        for _ in 0..limit {
            let Some(id) = current else {
                break;
            };
            self.mark_sub(id, InstanceSub::Players);
            current = state
                .instances
                .get(id)
                .and_then(|instance| instance.parent.as_ref())
                .map(|parent| parent.game);
        }
    }

    fn mark_all_live_players(&mut self, state: &MagicState) {
        for (id, _) in state.instances.iter() {
            self.mark_sub(id, InstanceSub::Players);
        }
    }

    fn mark_zone_game(&mut self, game: GameInstanceId) {
        let entry = self.entry_mut(game);
        entry.subs[InstanceSub::Meta.index()] = true;
        entry.subs[InstanceSub::Players.index()] = true;
        entry.subs[InstanceSub::Flows.index()] = true;
        entry.subs[InstanceSub::Knowledge.index()] = true;
        entry.subs[InstanceSub::Execution.index()] = true;
        entry.subs[InstanceSub::RulesHistory.index()] = true;
    }

    pub(super) fn is_dirty(&self) -> bool {
        self.rebuild_all || self.entries.iter().any(|(_, entry)| entry.is_dirty())
    }
}

impl InstancesMerkleCache {
    pub(super) fn from_state(state: &MagicState) -> Self {
        let entries: Vec<InstanceEntry> = state
            .instances
            .records()
            .values()
            .iter()
            .map(build_instance_entry)
            .collect();
        let root = combine_instances_root(&entries);
        Self { entries, root }
    }

    pub(super) fn root(&self) -> Hash256 {
        self.root
    }

    pub(super) fn refresh(&mut self, state: &MagicState, dirty: &InstancesDirty) -> Hash256 {
        let records = state.instances.records().values();
        if dirty.rebuild_all || records.len() != self.entries.len() {
            *self = Self::from_state(state);
            return self.root;
        }
        let mut changed = false;
        for (idx, inst_dirty) in &dirty.entries {
            if !inst_dirty.is_dirty() {
                continue;
            }
            let Some(record) = records.get(*idx) else {
                *self = Self::from_state(state);
                return self.root;
            };
            changed = true;
            match (&mut self.entries[*idx], record) {
                (InstanceEntry::Live(cache), GameInstanceRecord::Live(game)) if !inst_dirty.all => {
                    refresh_live_instance(cache, game.state(), inst_dirty);
                }
                (entry, record) => {
                    *entry = build_instance_entry(record);
                }
            }
        }
        if changed {
            self.root = combine_instances_root(&self.entries);
        }
        self.root
    }
}

fn build_instance_entry(record: &GameInstanceRecord) -> InstanceEntry {
    match record {
        GameInstanceRecord::Live(game) => {
            InstanceEntry::Live(Box::new(build_live_instance(game.state())))
        }
        GameInstanceRecord::Retired(_) => {
            let mut hash = CanonicalHasher::new(b"vizier-mtg-merkle-state-v2/instance-retired");
            hash_instance_record_with_day_night(&mut hash, record, true);
            InstanceEntry::Retired(hash.finish())
        }
    }
}

fn build_live_instance(game: &GameInstanceState) -> LiveInstanceCache {
    let region_leaves = game.regions.values().iter().map(hash_region_leaf).collect();
    let regions = DynamicMerkleTree::from_leaves(region_leaves);
    let subs = [
        hash_instance_sub(game, InstanceSub::Meta),
        hash_instance_sub(game, InstanceSub::Players),
        combine_regions_root(game.regions.len(), regions.root()),
        hash_instance_sub(game, InstanceSub::Flows),
        hash_instance_sub(game, InstanceSub::Knowledge),
        hash_instance_sub(game, InstanceSub::Execution),
        hash_instance_sub(game, InstanceSub::RulesHistory),
    ];
    let root = combine_live_instance_root(&subs);
    LiveInstanceCache {
        subs,
        regions,
        root,
    }
}

fn refresh_live_instance(
    cache: &mut LiveInstanceCache,
    game: &GameInstanceState,
    dirty: &InstanceDirty,
) {
    let region_count = game.regions.len();
    if dirty.regions_all || region_count != cache.regions.len() {
        let region_leaves = game.regions.values().iter().map(hash_region_leaf).collect();
        cache.regions = DynamicMerkleTree::from_leaves(region_leaves);
        cache.subs[InstanceSub::Regions.index()] =
            combine_regions_root(region_count, cache.regions.root());
    } else if !dirty.regions.is_empty() {
        let mut updates: SmallVec<[(usize, Hash256); 4]> = SmallVec::new();
        for &region_idx in &dirty.regions {
            let index = usize::try_from(region_idx).expect("region index fits usize");
            if let Some(region) = game.regions.values().get(index) {
                updates.push((index, hash_region_leaf(region)));
            }
        }
        cache.regions.resize_and_update(region_count, &updates);
        cache.subs[InstanceSub::Regions.index()] =
            combine_regions_root(region_count, cache.regions.root());
    }
    for sub in [
        InstanceSub::Meta,
        InstanceSub::Players,
        InstanceSub::Flows,
        InstanceSub::Knowledge,
        InstanceSub::Execution,
        InstanceSub::RulesHistory,
    ] {
        if dirty.subs[sub.index()] {
            cache.subs[sub.index()] = hash_instance_sub(game, sub);
        }
    }
    cache.root = combine_live_instance_root(&cache.subs);
}

fn hash_region_leaf(region: &super::super::RegionState) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-mtg-merkle-state-v2/region");
    hash_region(&mut hash, region);
    hash.finish()
}

fn combine_regions_root(region_count: usize, tree_root: Hash256) -> Hash256 {
    let mut hash = CanonicalHasher::new(InstanceSub::Regions.domain());
    hash_len(&mut hash, region_count);
    hash.hash(tree_root);
    hash.finish()
}

fn hash_instance_sub(game: &GameInstanceState, sub: InstanceSub) -> Hash256 {
    let mut hash = CanonicalHasher::new(sub.domain());
    match sub {
        InstanceSub::Meta => hash_instance_meta(&mut hash, game),
        InstanceSub::Players => hash_instance_players(&mut hash, game),
        InstanceSub::Regions => unreachable!("regions hashed through region tree"),
        InstanceSub::Flows => hash_instance_flows(&mut hash, game),
        InstanceSub::Knowledge => hash_knowledge(&mut hash, &game.knowledge),
        InstanceSub::Execution => hash_execution(&mut hash, &game.execution),
        InstanceSub::RulesHistory => hash_rules_history(&mut hash, &game.rules_history),
    }
    hash.finish()
}

fn combine_live_instance_root(subs: &[Hash256; INSTANCE_SUB_COUNT]) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-mtg-merkle-state-v2/instance-live");
    for digest in subs {
        hash.hash(*digest);
    }
    hash.finish()
}

fn combine_instances_root(entries: &[InstanceEntry]) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-mtg-merkle-state-v2/instances-root");
    hash_len(&mut hash, entries.len());
    for entry in entries {
        hash.hash(entry.root());
    }
    hash.finish()
}

fn mark_zone_batch_dirty(
    state: &MagicState,
    batch: &ZoneChangeBatch,
    objects: &mut ObjectsDirty,
    instances: &mut InstancesDirty,
    components: &mut ComponentsDirty,
) {
    objects.meta = true;
    objects.zone_change = true;
    components.zone_change = true;
    instances.mark_zone_game(batch.game);
    if state.instances.records().len() > 1 {
        // Retiring a physical card component in a child game can return it to
        // an enclosing game's outside_game pool (root_game or owner binding).
        instances.mark_all_live_players(state);
    }
    for transition in &batch.transitions {
        objects.mark_slot(transition.old_object.slot);
        if let Some(card) = transition.last_known.object.representation.card_like() {
            for &component in card.components() {
                components.mark_id(component);
            }
        }
        instances.mark_zone_game(transition.last_known.game);
        instances.mark_region(transition.last_known.game, transition.from.location.region);
        for successor in &transition.successors {
            objects.mark_slot(successor.object.id.slot);
            if let Some(card) = successor.object.representation.card_like() {
                for &component in card.components() {
                    components.mark_id(component);
                }
            }
            instances.mark_zone_game(successor.object.game);
            instances.mark_region(successor.object.game, successor.to.location.region);
        }
    }
}

pub(super) fn mark_chunked_dirty(
    state: &MagicState,
    kind: &MagicEventKind,
    objects: &mut ObjectsDirty,
    instances: &mut InstancesDirty,
    components: &mut ComponentsDirty,
) {
    match kind {
        MagicEventKind::RegionShuffled(shuffle) => {
            instances.mark_region(shuffle.game, shuffle.region);
            instances.mark_sub(shuffle.game, InstanceSub::Knowledge);
        }
        MagicEventKind::RegionReordered(reorder) => {
            instances.mark_region(reorder.game, reorder.region);
            instances.mark_sub(reorder.game, InstanceSub::Knowledge);
        }
        MagicEventKind::ObjectCreated { object, .. } => {
            objects.meta = true;
            objects.sync_tracked = true;
            objects.mark_slot(object.id.slot);
            instances.mark_region(object.game, object.location.region);
            if let Some(card) = object.representation.card_like()
                && !card.components().is_empty()
            {
                for &component in card.components() {
                    components.mark_id(component);
                }
                instances.mark_players_in_outside_scope(state, object.game);
            }
        }
        MagicEventKind::InherentAbilityRemoved { object } => {
            objects.meta = true;
            objects.sync_tracked = true;
            objects.mark_slot(object.id.slot);
            instances.mark_region(object.game, object.location.region);
        }
        MagicEventKind::DamageDealt(damage) => {
            for assignment in &damage.assignments {
                for recipient in &assignment.recipients {
                    match recipient {
                        DamageRecipient::Object { object, .. } => objects.mark_slot(object.slot),
                        DamageRecipient::Player { game, .. } => {
                            instances.mark_sub(*game, InstanceSub::Players);
                            if assignment.combat {
                                instances.mark_sub(*game, InstanceSub::Meta);
                            }
                        }
                    }
                }
            }
            for life_loss in &damage.results {
                instances.mark_sub(life_loss.game, InstanceSub::Players);
            }
        }
        MagicEventKind::CardsDrawn { cards, .. } | MagicEventKind::ZoneChanged(cards) => {
            mark_zone_batch_dirty(state, cards, objects, instances, components);
        }
        MagicEventKind::ObjectsMerged { target, spell, .. } => {
            objects.all = true;
            objects.mark_slot(target.slot);
            mark_zone_batch_dirty(state, spell, objects, instances, components);
            components.all = true;
            instances.rebuild_all = true;
        }
        MagicEventKind::ComponentOwnerChanged { component, .. } => {
            components.mark_id(*component);
        }
        MagicEventKind::CardSpecialized(change) => {
            objects.mark_slot(change.object.slot);
            components.mark_id(change.component);
        }
        MagicEventKind::GameInstanceCreated(_)
        | MagicEventKind::GameInstanceStatusChanged { .. } => {
            instances.rebuild_all = true;
        }
        MagicEventKind::OpeningHandChanged { game, .. }
        | MagicEventKind::ManaChanged { game, .. }
        | MagicEventKind::LifeChanged { game, .. }
        | MagicEventKind::SpeedChanged { game, .. }
        | MagicEventKind::TurnUsageChanged { game, .. }
        | MagicEventKind::FailedDrawAttemptsChanged { game, .. }
        | MagicEventKind::PlayerDesignationsChanged { game, .. }
        | MagicEventKind::ParticipationChanged { game, .. }
        | MagicEventKind::PlayerCounterChanged { game, .. } => {
            instances.mark_sub(*game, InstanceSub::Players);
        }
        MagicEventKind::TeamParticipationChanged { game, .. }
        | MagicEventKind::TeamCounterChanged { game, .. }
        | MagicEventKind::DayNightChanged { game, .. }
        | MagicEventKind::DungeonProgressChanged { game, .. } => {
            instances.mark_sub(*game, InstanceSub::Meta);
        }
        MagicEventKind::TurnChanged { game, .. } => {
            instances.mark_sub(*game, InstanceSub::Flows);
            // Control of a player sets the decision authority.
            instances.mark_sub(*game, InstanceSub::Meta);
            // Expiring forecast reveals on upkeep change mutates viewer knowledge.
            instances.mark_sub(*game, InstanceSub::Knowledge);
        }
        MagicEventKind::PriorityChanged { game, .. }
        | MagicEventKind::CombatChanged { game, .. }
        | MagicEventKind::PendingTriggersChanged { game, .. }
        | MagicEventKind::StackResolvingChanged { game, .. }
        | MagicEventKind::FlowStatusChanged { game, .. } => {
            instances.mark_sub(*game, InstanceSub::Flows);
        }
        MagicEventKind::ExecutionChanged { game, .. } => {
            instances.mark_sub(*game, InstanceSub::Execution);
        }
        MagicEventKind::RulesHistoryChanged { game, .. }
        | MagicEventKind::RulesHistoryAppended { game, .. } => {
            instances.mark_sub(*game, InstanceSub::RulesHistory);
        }
        MagicEventKind::ObjectKnowledgeGranted { game, .. } => {
            instances.mark_sub(*game, InstanceSub::Knowledge);
        }
        MagicEventKind::PermanentChanged { object, .. }
        | MagicEventKind::FaceStateChanged { object, .. }
        | MagicEventKind::StackChoicesChanged { object, .. }
        | MagicEventKind::SpellControllerChanged { object, .. }
        | MagicEventKind::DamageChanged { object, .. }
        | MagicEventKind::ObjectCounterChanged { object, .. } => {
            objects.mark_slot(object.slot);
        }
        MagicEventKind::ObjectDesignationsChanged { object, .. }
        | MagicEventKind::RoomDoorsUnlocked { room: object, .. }
        | MagicEventKind::CopyStateChanged { object, .. } => {
            objects.mark_slot(object.slot);
            objects.sync_tracked = true;
        }
        MagicEventKind::ObjectInformationCaptured(_)
        | MagicEventKind::RegionRandomSelection(_)
        | MagicEventKind::RandomOutcome(_)
        | MagicEventKind::ObjectCoinFlip(_)
        | MagicEventKind::CalledCoinFlip(_)
        | MagicEventKind::RoomFullyUnlocked { .. }
        | MagicEventKind::EvidenceCollected { .. }
        | MagicEventKind::CardsLookedAt { .. }
        | MagicEventKind::Surveilled { .. }
        | MagicEventKind::KeywordActionPerformed { .. }
        | MagicEventKind::EffectCreated(_)
        | MagicEventKind::EffectRemoved { .. }
        | MagicEventKind::RegenerationShieldUsed { .. }
        | MagicEventKind::EffectChanged { .. }
        | MagicEventKind::RelationCreated(_)
        | MagicEventKind::RelationRemoved { .. }
        | MagicEventKind::SchedulerChanged { .. }
        | MagicEventKind::MatchStatusChanged { .. } => {}
    }
}
