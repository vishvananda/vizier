//! Incremental implementation of the current canonical state-hash profile.
//!
//! The leaves cover the same authoritative fields as [`MagicState::canonical_hash`].
//! A committed event marks the
//! top-level sections it can mutate, so unchanged sections retain their cached
//! roots and only the affected paths through the binary Merkle tree are rebuilt.

use std::sync::LazyLock;
use vizier_core::{CanonicalEncode, CanonicalHasher, Hash256};

#[path = "merkle_hash_chunks.rs"]
mod chunks;
use chunks::{
    CHUNKED_PROFILE, ComponentsDirty, ComponentsMerkleCache, InstancesDirty, InstancesMerkleCache,
    LastKnownMerkleCache, ObjectsDirty, ObjectsMerkleCache, mark_chunked_dirty,
};

use super::hash::{
    hash_dense_arena, hash_generational_slots, hash_instance_record_with_day_night, hash_len,
    hash_match_header, hash_match_status, hash_participants, hash_scheduler,
};
use super::hash_entity::{
    hash_component, hash_effect, hash_last_known, hash_object, hash_owner_binding,
    hash_record_schema, hash_relation,
};
use super::{CommittedEvent, MagicEventKind, MagicState};

const SECTION_COUNT: usize = 17;
const LEAF_BASE: usize = SECTION_COUNT.next_power_of_two();

// Padding depends only on the fixed tree shape and hash domains, never on a
// state. Keep those branches once; each root still hashes all live sections.
static PADDING_NODES: LazyLock<[Hash256; LEAF_BASE * 2]> = LazyLock::new(|| {
    let mut nodes = [Hash256::ZERO; LEAF_BASE * 2];
    for index in SECTION_COUNT..LEAF_BASE {
        nodes[LEAF_BASE + index] = hash_leaf(index, empty_leaf(index));
    }
    let mut width = SECTION_COUNT;
    let mut base = LEAF_BASE;
    while base > 1 {
        width = width.div_ceil(2);
        base /= 2;
        for node in base + width..base * 2 {
            nodes[node] = hash_node(nodes[node * 2], nodes[node * 2 + 1]);
        }
    }
    nodes
});

#[derive(Clone)]
struct ChunkedCaches {
    objects: ObjectsMerkleCache,
    instances: InstancesMerkleCache,
    components: ComponentsMerkleCache,
    last_known: LastKnownMerkleCache,
}

#[derive(Clone)]
pub struct IncrementalStateHash {
    leaves: [Hash256; SECTION_COUNT],
    tree: BinaryMerkleTree,
    chunked: Option<ChunkedCaches>,
}

impl IncrementalStateHash {
    #[must_use]
    pub fn from_state(state: &MagicState) -> Self {
        let chunked = (state.header.state_hash_profile >= CHUNKED_PROFILE).then(|| ChunkedCaches {
            objects: ObjectsMerkleCache::from_state(state),
            instances: InstancesMerkleCache::from_state(state),
            components: ComponentsMerkleCache::from_state(state),
            last_known: LastKnownMerkleCache::from_state(state),
        });
        let leaves = std::array::from_fn(|index| match (Section::from_index(index), &chunked) {
            (Section::Objects, Some(caches)) => caches.objects.root(),
            (Section::Instances, Some(caches)) => caches.instances.root(),
            (Section::Components, Some(caches)) => caches.components.root(),
            (Section::LastKnown, Some(caches)) => caches.last_known.root(),
            (section, _) => hash_section(state, section),
        });
        let tree = BinaryMerkleTree::from_leaves(&leaves);
        Self {
            leaves,
            tree,
            chunked,
        }
    }

    #[must_use]
    pub fn root(&self) -> Hash256 {
        self.tree.root()
    }

    /// Refreshes every section that the committed event kinds can mutate.
    ///
    /// The caller applies the complete batch to `state` before calling this
    /// method. Batch cursors and the event-chain tip are always refreshed.
    pub fn refresh_after_batch(&mut self, state: &MagicState, events: &[CommittedEvent]) {
        let mut dirty = [false; SECTION_COUNT];
        dirty[Section::Cursors.index()] = true;
        dirty[Section::EventChain.index()] = true;
        if let Some(caches) = &mut self.chunked {
            let mut objects_dirty = ObjectsDirty::default();
            let mut instances_dirty = InstancesDirty::default();
            let mut components_dirty = ComponentsDirty::default();
            for event in events {
                mark_event_sections(&event.kind, &mut dirty);
                mark_chunked_dirty(
                    state,
                    &event.kind,
                    &mut objects_dirty,
                    &mut instances_dirty,
                    &mut components_dirty,
                );
            }
            let mut updates = [(0, Hash256::ZERO); SECTION_COUNT];
            let mut count = 0;
            for section in Section::ALL {
                match section {
                    Section::Objects if objects_dirty.is_dirty() => {
                        let digest = caches.objects.refresh(state, &mut objects_dirty);
                        self.leaves[section.index()] = digest;
                        updates[count] = (section.index(), digest);
                        count += 1;
                    }
                    Section::Objects => {
                        if objects_dirty.sync_tracked {
                            caches.objects.refresh(state, &mut objects_dirty);
                        }
                    }
                    Section::Instances if instances_dirty.is_dirty() => {
                        let digest = caches.instances.refresh(state, &instances_dirty);
                        self.leaves[section.index()] = digest;
                        updates[count] = (section.index(), digest);
                        count += 1;
                    }
                    Section::Components if components_dirty.is_dirty() => {
                        let digest = caches.components.refresh(state, &mut components_dirty);
                        self.leaves[section.index()] = digest;
                        updates[count] = (section.index(), digest);
                        count += 1;
                    }
                    Section::LastKnown if dirty[section.index()] => {
                        let digest = caches.last_known.refresh(state);
                        if digest != self.leaves[section.index()] {
                            self.leaves[section.index()] = digest;
                            updates[count] = (section.index(), digest);
                            count += 1;
                        }
                    }
                    Section::Instances | Section::Components | Section::LastKnown => {}
                    section if dirty[section.index()] => {
                        let digest = hash_section(state, section);
                        self.leaves[section.index()] = digest;
                        updates[count] = (section.index(), digest);
                        count += 1;
                    }
                    _ => {}
                }
            }
            self.tree.update_many(&updates[..count]);
            return;
        }
        for event in events {
            mark_event_sections(&event.kind, &mut dirty);
        }
        let mut updates = [(0, Hash256::ZERO); SECTION_COUNT];
        let mut count = 0;
        for section in Section::ALL {
            if dirty[section.index()] {
                let digest = hash_section(state, section);
                self.leaves[section.index()] = digest;
                updates[count] = (section.index(), digest);
                count += 1;
            }
        }
        self.tree.update_many(&updates[..count]);
    }
}

#[derive(Debug, Clone, Copy)]
#[repr(usize)]
enum Section {
    Header,
    Participants,
    RootGame,
    Instances,
    Components,
    OwnerBindings,
    Objects,
    Effects,
    Relations,
    LastKnown,
    RecordSchemas,
    Records,
    Scheduler,
    Cursors,
    Rng,
    EventChain,
    Status,
}

impl Section {
    const ALL: [Self; SECTION_COUNT] = [
        Self::Header,
        Self::Participants,
        Self::RootGame,
        Self::Instances,
        Self::Components,
        Self::OwnerBindings,
        Self::Objects,
        Self::Effects,
        Self::Relations,
        Self::LastKnown,
        Self::RecordSchemas,
        Self::Records,
        Self::Scheduler,
        Self::Cursors,
        Self::Rng,
        Self::EventChain,
        Self::Status,
    ];

    const fn index(self) -> usize {
        self as usize
    }

    fn from_index(index: usize) -> Self {
        Self::ALL[index]
    }
}

fn hash_section(state: &MagicState, section: Section) -> Hash256 {
    let mut hash = CanonicalHasher::new(section.domain());
    match section {
        Section::Header => hash_match_header(&mut hash, &state.header),
        Section::Participants => hash_participants(&mut hash, &state.participants),
        Section::RootGame => hash.u32(state.root_game.index()),
        Section::Instances => {
            hash_len(&mut hash, state.instances.records().len());
            for record in state.instances.records().values() {
                hash_instance_record_with_day_night(
                    &mut hash,
                    record,
                    state.header.state_hash_profile >= 40,
                );
            }
        }
        Section::Components => {
            hash_len(&mut hash, state.components.len());
            for component in state.components.values() {
                hash_component(&mut hash, component);
            }
        }
        Section::OwnerBindings => {
            hash_dense_arena(&mut hash, &state.owner_bindings, hash_owner_binding);
        }
        Section::Objects => {
            hash_generational_slots(
                &mut hash,
                state.objects().slots(),
                state.object_directory.free_stack(),
                hash_object,
            );
        }
        Section::Effects => {
            hash_generational_slots(
                &mut hash,
                state.effects().slots(),
                state.effect_directory.free_stack(),
                hash_effect,
            );
        }
        Section::Relations => {
            hash_generational_slots(
                &mut hash,
                state.relations().slots(),
                state.relation_directory.free_stack(),
                hash_relation,
            );
        }
        Section::LastKnown => {
            hash_len(&mut hash, state.last_known.len());
            for snapshot in state.last_known.values() {
                hash_last_known(&mut hash, snapshot);
            }
        }
        Section::RecordSchemas => {
            hash_len(&mut hash, state.record_schemas.len());
            for (id, schema) in state.record_schemas.iter() {
                hash.u32(id.0);
                hash_record_schema(&mut hash, schema);
            }
        }
        Section::Records => {
            super::hash::hash_records(&mut hash, state.records());
        }
        Section::Scheduler => hash_scheduler(&mut hash, &state.scheduler),
        Section::Cursors => {
            hash.u64(state.revision.0);
            hash.u64(state.next_event.0);
            hash.u64(state.next_transaction.0);
            hash.u64(state.next_timestamp.0);
            hash.u64(state.next_trigger.0);
        }
        Section::Rng => state.rng.encode_canonical(&mut hash),
        Section::EventChain => hash.hash(state.event_chain_hash),
        Section::Status => hash_match_status(&mut hash, &state.status),
    }
    hash.finish()
}

impl Section {
    const fn domain(self) -> &'static [u8] {
        match self {
            Self::Header => b"vizier-mtg-merkle-state-v1/header",
            Self::Participants => b"vizier-mtg-merkle-state-v1/participants",
            Self::RootGame => b"vizier-mtg-merkle-state-v1/root-game",
            Self::Instances => b"vizier-mtg-merkle-state-v1/instances",
            Self::Components => b"vizier-mtg-merkle-state-v1/components",
            Self::OwnerBindings => b"vizier-mtg-merkle-state-v1/owner-bindings",
            Self::Objects => b"vizier-mtg-merkle-state-v1/objects",
            Self::Effects => b"vizier-mtg-merkle-state-v1/effects",
            Self::Relations => b"vizier-mtg-merkle-state-v1/relations",
            Self::LastKnown => b"vizier-mtg-merkle-state-v1/last-known",
            Self::RecordSchemas => b"vizier-mtg-merkle-state-v1/record-schemas",
            Self::Records => b"vizier-mtg-merkle-state-v1/records",
            Self::Scheduler => b"vizier-mtg-merkle-state-v1/scheduler",
            Self::Cursors => b"vizier-mtg-merkle-state-v1/cursors",
            Self::Rng => b"vizier-mtg-merkle-state-v1/rng",
            Self::EventChain => b"vizier-mtg-merkle-state-v1/event-chain",
            Self::Status => b"vizier-mtg-merkle-state-v1/status",
        }
    }
}

fn mark_event_sections(kind: &MagicEventKind, dirty: &mut [bool; SECTION_COUNT]) {
    let mut mark = |section: Section| dirty[section.index()] = true;
    match kind {
        MagicEventKind::ObjectInformationCaptured(_) => mark(Section::LastKnown),
        MagicEventKind::RegionShuffled(_) => {
            mark(Section::Instances);
            mark(Section::Rng);
        }
        MagicEventKind::RegionRandomSelection(_)
        | MagicEventKind::RandomOutcome(_)
        | MagicEventKind::ObjectCoinFlip(_)
        | MagicEventKind::CalledCoinFlip(_) => {
            mark(Section::Rng);
        }
        MagicEventKind::ObjectCreated { object, .. } => {
            mark(Section::Instances);
            mark(Section::Objects);
            if object
                .representation
                .card_like()
                .is_some_and(|card| !card.components().is_empty())
            {
                mark(Section::Components);
            }
        }
        MagicEventKind::DamageDealt(_) | MagicEventKind::InherentAbilityRemoved { .. } => {
            mark(Section::Instances);
            mark(Section::Objects);
        }
        MagicEventKind::CardsDrawn { .. }
        | MagicEventKind::ZoneChanged(_)
        | MagicEventKind::ObjectsMerged { .. } => {
            mark(Section::Instances);
            mark(Section::Components);
            mark(Section::Objects);
            mark(Section::Effects);
            mark(Section::Relations);
            mark(Section::LastKnown);
            mark(Section::Records);
        }
        MagicEventKind::GameInstanceStatusChanged { after, .. } => {
            mark(Section::Instances);
            if matches!(after, super::GameInstanceStatus::Retired { .. }) {
                mark(Section::Records);
            }
        }
        MagicEventKind::RoomFullyUnlocked { .. }
        | MagicEventKind::EvidenceCollected { .. }
        | MagicEventKind::CardsLookedAt { .. }
        | MagicEventKind::Surveilled { .. }
        | MagicEventKind::KeywordActionPerformed { .. } => {}
        MagicEventKind::RegionReordered(_)
        | MagicEventKind::GameInstanceCreated(_)
        | MagicEventKind::OpeningHandChanged { .. }
        | MagicEventKind::ManaChanged { .. }
        | MagicEventKind::LifeChanged { .. }
        | MagicEventKind::SpeedChanged { .. }
        | MagicEventKind::TurnUsageChanged { .. }
        | MagicEventKind::RulesHistoryChanged { .. }
        | MagicEventKind::RulesHistoryAppended { .. }
        | MagicEventKind::FailedDrawAttemptsChanged { .. }
        | MagicEventKind::PlayerDesignationsChanged { .. }
        | MagicEventKind::ParticipationChanged { .. }
        | MagicEventKind::TeamParticipationChanged { .. }
        | MagicEventKind::PlayerCounterChanged { .. }
        | MagicEventKind::TeamCounterChanged { .. }
        | MagicEventKind::PriorityChanged { .. }
        | MagicEventKind::DayNightChanged { .. }
        | MagicEventKind::DungeonProgressChanged { .. }
        | MagicEventKind::TurnChanged { .. }
        | MagicEventKind::CombatChanged { .. }
        | MagicEventKind::PendingTriggersChanged { .. }
        | MagicEventKind::StackResolvingChanged { .. }
        | MagicEventKind::FlowStatusChanged { .. }
        | MagicEventKind::ExecutionChanged { .. }
        | MagicEventKind::ObjectKnowledgeGranted { .. } => mark(Section::Instances),
        MagicEventKind::PermanentChanged { .. }
        | MagicEventKind::ObjectDesignationsChanged { .. }
        | MagicEventKind::RoomDoorsUnlocked { .. }
        | MagicEventKind::CopyStateChanged { .. }
        | MagicEventKind::FaceStateChanged { .. }
        | MagicEventKind::StackChoicesChanged { .. }
        | MagicEventKind::SpellControllerChanged { .. }
        | MagicEventKind::DamageChanged { .. }
        | MagicEventKind::ObjectCounterChanged { .. } => mark(Section::Objects),
        MagicEventKind::ComponentOwnerChanged { .. } => mark(Section::Components),
        MagicEventKind::CardSpecialized(_) => {
            mark(Section::Objects);
            mark(Section::Components);
        }
        MagicEventKind::EffectCreated(_)
        | MagicEventKind::EffectRemoved { .. }
        | MagicEventKind::RegenerationShieldUsed { .. }
        | MagicEventKind::EffectChanged { .. } => {
            mark(Section::Effects);
        }
        MagicEventKind::RelationCreated(_) | MagicEventKind::RelationRemoved { .. } => {
            mark(Section::Relations);
        }
        MagicEventKind::SchedulerChanged { .. } => mark(Section::Scheduler),
        MagicEventKind::MatchStatusChanged { .. } => mark(Section::Status),
    }
}

#[derive(Clone)]
struct BinaryMerkleTree {
    nodes: [Hash256; LEAF_BASE * 2],
}

impl BinaryMerkleTree {
    fn from_leaves(leaves: &[Hash256; SECTION_COUNT]) -> Self {
        let mut nodes = *PADDING_NODES;
        for (index, value) in leaves.iter().enumerate() {
            nodes[LEAF_BASE + index] = hash_leaf(index, *value);
        }
        let mut width = SECTION_COUNT;
        let mut base = LEAF_BASE;
        while base > 1 {
            width = width.div_ceil(2);
            base /= 2;
            for node in base..base + width {
                nodes[node] = hash_node(nodes[node * 2], nodes[node * 2 + 1]);
            }
        }
        Self { nodes }
    }

    fn update_many(&mut self, updates: &[(usize, Hash256)]) {
        let mut dirty = [false; LEAF_BASE];
        for &(index, value) in updates {
            let mut node = LEAF_BASE + index;
            self.nodes[node] = hash_leaf(index, value);
            while node > 1 {
                node /= 2;
                dirty[node] = true;
            }
        }
        for node in (1..LEAF_BASE).rev() {
            if dirty[node] {
                self.nodes[node] = hash_node(self.nodes[node * 2], self.nodes[node * 2 + 1]);
            }
        }
    }

    fn root(&self) -> Hash256 {
        self.nodes[1]
    }
}

fn empty_leaf(index: usize) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-mtg-merkle-state-v1/empty-leaf");
    hash.u64(index.try_into().expect("Merkle leaf index fits u64"));
    hash.finish()
}

fn hash_leaf(index: usize, value: Hash256) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-mtg-merkle-state-v1/leaf");
    hash.u64(index.try_into().expect("Merkle leaf index fits u64"));
    hash.hash(value);
    hash.finish()
}

fn hash_node(left: Hash256, right: Hash256) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-mtg-merkle-state-v1/node");
    hash.hash(left);
    hash.hash(right);
    hash.finish()
}

#[cfg(test)]
mod tests {
    use vizier_core::{DeterministicRng, MatchId, PlayerId, ValidateDomain};

    use super::*;
    use crate::state::{MTG_EVENT_CODEC_VERSION, MTG_STATE_CODEC_VERSION, MTG_STATE_HASH_PROFILE};

    fn state() -> MagicState {
        let match_id = MatchId([31; 16]);
        let rng = DeterministicRng::new(match_id, [47; 32], 0).snapshot();
        MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng)
            .expect("known-answer state")
    }

    #[test]
    fn fixed_padding_preserves_roots_for_every_section_update() {
        fn full_root(leaves: &[Hash256; SECTION_COUNT]) -> Hash256 {
            let mut nodes = vec![Hash256::ZERO; LEAF_BASE * 2];
            for index in 0..LEAF_BASE {
                let value = leaves
                    .get(index)
                    .copied()
                    .unwrap_or_else(|| empty_leaf(index));
                nodes[LEAF_BASE + index] = hash_leaf(index, value);
            }
            for index in (1..LEAF_BASE).rev() {
                nodes[index] = hash_node(nodes[index * 2], nodes[index * 2 + 1]);
            }
            nodes[1]
        }
        for seed in 0..5 {
            let mut leaves = std::array::from_fn(|index| {
                let mut hash = CanonicalHasher::new(b"padding-test");
                hash.u64(seed);
                hash.u64(index.try_into().unwrap());
                hash.finish()
            });
            let mut tree = BinaryMerkleTree::from_leaves(&leaves);
            assert_eq!(tree.root(), full_root(&leaves));
            for index in 0..SECTION_COUNT {
                leaves[index] = hash_leaf(index, leaves[index]);
                tree.update_many(&[(index, leaves[index])]);
                assert_eq!(tree.root(), full_root(&leaves), "section {index}");
            }
            let updates = [
                (16, leaves[0]),
                (0, leaves[1]),
                (16, leaves[2]),
                (8, leaves[3]),
            ];
            for (index, value) in updates {
                leaves[index] = value;
            }
            tree.update_many(&updates);
            assert_eq!(tree.root(), full_root(&leaves));
            assert_eq!(tree.root(), BinaryMerkleTree::from_leaves(&leaves).root());
        }
    }

    #[test]
    fn dynamic_merkle_tree_matches_full_rebuild_across_resizes_and_updates() {
        let leaf_hash = |seed: u64, index: usize| {
            let mut hash = CanonicalHasher::new(b"dynamic-tree-test");
            hash.u64(seed);
            hash.u64(index as u64);
            hash.finish()
        };
        let mut leaves: Vec<Hash256> = Vec::new();
        let mut tree = chunks::DynamicMerkleTree::from_leaves(Vec::new());
        assert_eq!(
            tree.root(),
            chunks::DynamicMerkleTree::from_leaves(Vec::new()).root()
        );
        for new_len in [1, 2, 3, 4, 5, 15, 16, 17, 32, 33, 40, 20, 16, 8, 1, 0] {
            let mut updates = Vec::new();
            let old_len = leaves.len();
            leaves.resize(new_len, Hash256::ZERO);
            for (index, leaf) in leaves.iter_mut().enumerate().skip(old_len) {
                *leaf = leaf_hash(1, index);
                updates.push((index, *leaf));
            }
            if new_len > 0 {
                let target = (new_len * 3) % new_len;
                let value = leaf_hash(new_len as u64 + 7, target);
                leaves[target] = value;
                updates.push((target, value));
            }
            tree.resize_and_update(new_len, &updates);
            assert_eq!(
                tree.root(),
                chunks::DynamicMerkleTree::from_leaves(leaves.clone()).root(),
                "new_len {new_len}"
            );
        }
    }

    #[test]
    fn current_hash_profile_has_a_known_answer() {
        let live = state();
        assert!(live.validate().is_ok());
        assert_eq!(live.header.state_hash_profile, MTG_STATE_HASH_PROFILE);
        assert_eq!(live.header.state_codec_version, MTG_STATE_CODEC_VERSION);
        assert_eq!(live.header.event_codec_version, MTG_EVENT_CODEC_VERSION);
        // State 173, event 128, profile 138.
        let expected = Hash256([
            207, 105, 140, 97, 148, 204, 242, 105, 129, 48, 192, 203, 58, 57, 180, 143, 24, 180,
            116, 197, 72, 132, 155, 183, 30, 12, 186, 118, 184, 83, 97, 116,
        ]);
        assert_eq!(live.canonical_hash(), expected);
        assert_eq!(IncrementalStateHash::from_state(&live).root(), expected);

        // Keep prior answers frozen even though these profiles are rejected.
        for (codec, event, profile, frozen) in [
            (
                172,
                127,
                137,
                Hash256([
                    100, 253, 112, 251, 235, 31, 80, 136, 145, 184, 202, 147, 194, 25, 138, 6, 194,
                    52, 157, 218, 208, 229, 145, 48, 54, 96, 168, 27, 227, 109, 222, 137,
                ]),
            ),
            (
                171,
                126,
                136,
                Hash256([
                    55, 106, 231, 187, 135, 218, 178, 60, 134, 124, 110, 207, 120, 179, 206, 246,
                    34, 60, 48, 35, 234, 181, 194, 107, 164, 200, 237, 105, 182, 20, 152, 74,
                ]),
            ),
            (
                170,
                125,
                135,
                Hash256([
                    4, 251, 174, 111, 243, 27, 115, 64, 224, 15, 5, 219, 217, 215, 253, 122, 204,
                    172, 85, 203, 196, 3, 235, 4, 18, 17, 163, 102, 209, 166, 254, 233,
                ]),
            ),
            (
                169,
                125,
                134,
                Hash256([
                    154, 7, 208, 52, 23, 213, 89, 232, 176, 40, 159, 182, 48, 168, 206, 99, 165,
                    213, 157, 58, 26, 92, 3, 104, 116, 114, 74, 108, 5, 102, 205, 0,
                ]),
            ),
            (
                168,
                125,
                133,
                Hash256([
                    236, 205, 102, 222, 47, 210, 101, 227, 7, 95, 199, 44, 90, 202, 34, 94, 70,
                    156, 170, 163, 170, 15, 178, 182, 65, 34, 153, 168, 165, 158, 42, 195,
                ]),
            ),
            (
                167,
                125,
                132,
                Hash256([
                    253, 146, 26, 56, 174, 57, 102, 184, 23, 164, 137, 32, 128, 94, 86, 228, 119,
                    15, 94, 172, 52, 18, 183, 168, 110, 191, 81, 36, 232, 239, 121, 30,
                ]),
            ),
        ] {
            let mut record = live.serialization_record();
            record.header.state_codec_version = crate::state::CodecVersion(codec);
            record.header.event_codec_version = crate::state::CodecVersion(event);
            record.header.state_hash_profile = profile;
            let old = MagicState::from_serialization_record(record);
            assert_eq!(old.canonical_hash(), frozen);
            assert!(old.validate().is_err());
        }
    }

    #[test]
    fn immediately_previous_hash_profile_131_keeps_its_frozen_answer_and_is_rejected() {
        let mut record = state().serialization_record();
        record.header.state_codec_version = crate::state::CodecVersion(167);
        record.header.event_codec_version = crate::state::CodecVersion(124);
        record.header.state_hash_profile = 131;
        let old = MagicState::from_serialization_record(record);
        let frozen = Hash256([
            92, 165, 187, 167, 189, 249, 27, 130, 131, 238, 133, 41, 166, 187, 190, 13, 13, 109,
            248, 2, 107, 181, 166, 135, 210, 194, 94, 94, 246, 234, 160, 247,
        ]);
        assert_eq!(old.canonical_hash(), frozen);
        assert!(old.validate().is_err());
    }

    #[test]
    fn immediately_previous_hash_profile_keeps_its_frozen_answer_and_is_rejected() {
        let mut record = state().serialization_record();
        record.header.state_codec_version = crate::state::CodecVersion(166);
        record.header.event_codec_version = crate::state::CodecVersion(123);
        record.header.state_hash_profile = 130;
        let old = MagicState::from_serialization_record(record);
        let frozen = Hash256([
            13, 96, 68, 212, 21, 51, 26, 164, 92, 161, 21, 191, 194, 118, 131, 135, 72, 232, 156,
            36, 38, 151, 161, 46, 104, 76, 200, 26, 205, 126, 246, 29,
        ]);
        assert_eq!(old.canonical_hash(), frozen);
        assert!(old.validate().is_err());
    }

    #[test]
    fn earlier_hash_profile_129_keeps_its_frozen_answer_and_is_rejected() {
        let mut record = state().serialization_record();
        record.header.state_codec_version = crate::state::CodecVersion(165);
        record.header.event_codec_version = crate::state::CodecVersion(123);
        record.header.state_hash_profile = 129;
        let old = MagicState::from_serialization_record(record);
        let frozen = Hash256([
            173, 171, 0, 170, 57, 184, 209, 214, 51, 116, 36, 184, 139, 119, 205, 49, 48, 110, 55,
            136, 12, 149, 125, 21, 181, 150, 60, 218, 142, 98, 29, 207,
        ]);
        assert_eq!(old.canonical_hash(), frozen);
        assert!(old.validate().is_err());
    }

    #[test]
    fn earlier_hash_profile_128_keeps_its_frozen_answer_and_is_rejected() {
        let mut record = state().serialization_record();
        record.header.state_codec_version = crate::state::CodecVersion(164);
        record.header.event_codec_version = crate::state::CodecVersion(123);
        record.header.state_hash_profile = 128;
        let old = MagicState::from_serialization_record(record);
        let frozen = Hash256([
            191, 80, 203, 127, 227, 63, 92, 91, 28, 115, 221, 171, 63, 175, 245, 38, 254, 176, 231,
            142, 129, 14, 30, 152, 186, 186, 8, 96, 26, 228, 235, 83,
        ]);
        assert_eq!(old.canonical_hash(), frozen);
        assert!(old.validate().is_err());
    }

    #[test]
    fn previous_hash_profile_is_rejected() {
        let mut record = state().serialization_record();
        record.header.state_codec_version = crate::state::CodecVersion(156);
        record.header.event_codec_version = crate::state::CodecVersion(120);
        record.header.state_hash_profile = 122;
        let old = MagicState::from_serialization_record(record);
        let frozen = Hash256([
            163, 70, 57, 48, 212, 0, 1, 241, 16, 165, 30, 197, 60, 195, 107, 13, 193, 245, 44, 114,
            87, 163, 49, 225, 98, 194, 119, 62, 250, 153, 106, 108,
        ]);
        assert_eq!(old.canonical_hash(), frozen);
        assert!(old.validate().is_err());
    }
}
