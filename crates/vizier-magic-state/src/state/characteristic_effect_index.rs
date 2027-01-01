use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, LazyLock};

use vizier_core::ObjectId;

use super::{
    AffectedSetPolicy, CharacteristicError, EffectId, EffectKind, GameInstanceId, MagicState,
    ObjectReference, RelationEndpoint, RelationKind, RulesSource, SOURCE_ATTACHMENT_SELECTOR,
};

type EffectPart = (EffectId, usize);
type AttachmentsByHost = BTreeMap<ObjectId, Vec<ObjectId>>;

/// The object attachment relations of one game, read from either end.
#[derive(Debug, Default, PartialEq, Eq)]
struct Attachments {
    by_host: AttachmentsByHost,
    host_of: BTreeMap<ObjectId, ObjectId>,
    /// When each attached source became attached (rule 613.7e).
    since: BTreeMap<ObjectId, super::Timestamp>,
}

impl Attachments {
    /// Keeps the first host of a source, in relation order.
    fn insert(&mut self, relation: &super::RelationState) {
        if let (RelationKind::Attachment, RelationEndpoint::Object(source)) =
            (relation.kind, relation.from)
        {
            self.since.insert(source, relation.created_at);
        }
        if let (
            RelationKind::Attachment,
            RelationEndpoint::Object(source),
            RelationEndpoint::Object(host),
        ) = (relation.kind, relation.from, relation.to)
        {
            self.by_host.entry(host).or_default().push(source);
            self.host_of.entry(source).or_insert(host);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacteristicIndexDirtyReason {
    Effect,
    Relation,
    Zone,
    #[cfg(any(test, feature = "performance-harness", feature = "test-support"))]
    Manual,
    Rollback,
}

/// Three-state cache slot avoiding `Arc` atomic operations when a game has no
/// continuous effects (the `Empty` state is plain data).
#[derive(Debug, Default)]
enum CharacteristicIndexSlot {
    #[default]
    Unpopulated,
    Empty,
    Populated(Arc<CharacteristicEffectIndex>),
}

impl Clone for CharacteristicIndexSlot {
    #[inline]
    fn clone(&self) -> Self {
        match self {
            Self::Unpopulated => Self::Unpopulated,
            Self::Empty => Self::Empty,
            Self::Populated(arc) => Self::Populated(Arc::clone(arc)),
        }
    }
}

impl CharacteristicIndexSlot {
    #[inline]
    fn is_populated(&self) -> bool {
        !matches!(self, Self::Unpopulated)
    }

    #[inline]
    fn take(&mut self) {
        *self = Self::Unpopulated;
    }

    #[cfg(test)]
    fn as_mut(&mut self) -> Option<&mut Arc<CharacteristicEffectIndex>> {
        match self {
            Self::Populated(arc) => Some(arc),
            Self::Unpopulated | Self::Empty => None,
        }
    }
}

/// The index behind a shared pointer: a clone of the state shares its
/// parent's index until either invalidates its own, which replaces the
/// pointer and never touches the other's.
#[derive(Debug, Default)]
pub struct CharacteristicEffectIndexCache {
    index: RefCell<CharacteristicIndexSlot>,
    attachments: OnceCell<Arc<Attachments>>,
}

#[cfg(feature = "test-support")]
impl CharacteristicEffectIndexCache {
    #[inline]
    pub fn is_populated(&self) -> bool {
        self.index.borrow().is_populated()
    }
}

impl Clone for CharacteristicEffectIndexCache {
    #[inline]
    fn clone(&self) -> Self {
        Self {
            index: RefCell::new(self.index.borrow().clone()),
            attachments: self.attachments.clone(),
        }
    }
}

impl PartialEq for CharacteristicEffectIndexCache {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for CharacteristicEffectIndexCache {}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct CharacteristicEffectIndex {
    by_object: BTreeMap<ObjectId, Vec<EffectPart>>,
    operation_kinds: BTreeSet<super::EffectKindId>,
    retained_static: Vec<EffectId>,
}

static EMPTY_CHARACTERISTIC_INDEX: LazyLock<Arc<CharacteristicEffectIndex>> =
    LazyLock::new(|| Arc::new(CharacteristicEffectIndex::default()));
static EMPTY_ATTACHMENTS: LazyLock<Arc<Attachments>> =
    LazyLock::new(|| Arc::new(Attachments::default()));

impl MagicState {
    /// Only build the lookup if a selector asks for attachments.
    /// Store relation endpoints only. Phasing, control and type are live.
    #[inline]
    pub fn attachment_sources(
        &self,
        game: GameInstanceId,
        host: ObjectId,
    ) -> Result<&[ObjectId], CharacteristicError> {
        let by_host = &self.attachments(game)?.by_host;
        Ok(by_host.get(&host).map_or(&[], Vec::as_slice))
    }

    /// The sources attached to `host`, for the derivation of that host. A
    /// change of an attachment renews the answers of both its ends, so a host
    /// without one has read nothing beyond its own record.
    #[inline]
    pub fn attachment_sources_of_derived_host(
        &self,
        game: GameInstanceId,
        host: ObjectId,
    ) -> Result<&[ObjectId], CharacteristicError> {
        let sources = self.attachment_index(game)?.by_host.get(&host);
        if sources.is_some() {
            super::note_board_read();
        }
        Ok(sources.map_or(&[], Vec::as_slice))
    }

    /// The object that `source` is attached to, from the same lookup.
    #[inline]
    pub fn attachment_host(&self, game: GameInstanceId, source: ObjectId) -> Option<ObjectId> {
        self.attachments(game).ok()?.host_of.get(&source).copied()
    }

    /// When `source` became attached to what it is attached to now. A change
    /// of an attachment renews the answers of both its ends, so a source that
    /// is attached to nothing has read nothing beyond its own record.
    #[inline]
    pub fn attached_since(
        &self,
        game: GameInstanceId,
        source: ObjectId,
    ) -> Option<super::Timestamp> {
        let since = self
            .attachment_index(game)
            .ok()?
            .since
            .get(&source)
            .copied();
        if since.is_some() {
            super::note_board_read();
        }
        since
    }

    fn attachments(&self, game: GameInstanceId) -> Result<&Attachments, CharacteristicError> {
        super::note_board_read();
        self.attachment_index(game)
    }

    fn attachment_index(&self, game: GameInstanceId) -> Result<&Attachments, CharacteristicError> {
        let runtime = self
            .instances
            .runtime(game)
            .ok_or(CharacteristicError::UnknownObject)?;
        if runtime.relations.is_empty() {
            return Ok(&EMPTY_ATTACHMENTS);
        }
        Ok(runtime.indexes.characteristics.attachments.get_or_init(|| {
            let mut attachments = Attachments::default();
            for (_, relation) in self.relations().in_game(game) {
                attachments.insert(relation);
            }
            Arc::new(attachments)
        }))
    }

    #[inline]
    pub fn characteristic_effect_candidates(
        &self,
        game: GameInstanceId,
        object: ObjectId,
    ) -> Result<Vec<EffectPart>, CharacteristicError> {
        let candidates = self.with_characteristic_effect_index(game, |index| {
            index.by_object.get(&object).cloned().unwrap_or_default()
        })?;
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        super::profile::record_characteristic_candidates(candidates.len());
        if !candidates.is_empty() {
            // An effect may apply: the derivation reads beyond its object.
            super::note_board_read();
        }
        Ok(candidates)
    }

    /// Check the operation index before looking at parts on one object.
    /// No candidate vector is cloned on a negative check.
    ///
    /// # Errors
    /// Returns an error if the game or continuous index cannot be read.
    #[inline]
    pub fn has_characteristic_operation_on(
        &self,
        game: GameInstanceId,
        object: ObjectId,
        operation: super::EffectKindId,
    ) -> Result<bool, CharacteristicError> {
        self.with_characteristic_effect_index(game, |index| {
            index.operation_kinds.contains(&operation)
                && index.by_object.get(&object).is_some_and(|entries| {
                    entries.iter().any(|(effect, part)| {
                        self.effects().get(*effect).is_some_and(|value| {
                            matches!(&value.kind, EffectKind::Continuous(continuous)
                                if continuous.parts.get(*part).is_some_and(|p| p.operation == operation))
                        })
                    })
                })
        })
    }

    /// Check distinct operation kinds, not every effect or affected object.
    /// The existing effect index owns invalidation for event and relation edits.
    #[inline]
    pub fn characteristic_effects_may_grant_abilities(
        &self,
        game: GameInstanceId,
        rules: &super::CharacteristicRules,
    ) -> Result<bool, CharacteristicError> {
        self.has_continuous_operation(game, rules, |operation| {
            matches!(
                operation,
                super::CharacteristicEffectOperation::GrantAbility { .. }
                    | super::CharacteristicEffectOperation::GrantAbilityWithSpending { .. }
                    | super::CharacteristicEffectOperation::GrantAbilityInstance { .. }
            )
        })
    }

    #[inline]
    pub fn has_continuous_operation(
        &self,
        game: GameInstanceId,
        rules: &super::CharacteristicRules,
        mut selected: impl FnMut(super::CharacteristicEffectOperation) -> bool,
    ) -> Result<bool, CharacteristicError> {
        self.with_characteristic_effect_index(game, |index| {
            index
                .operation_kinds
                .iter()
                .any(|kind| rules.effect_operation(*kind).is_some_and(&mut selected))
        })
    }

    #[inline]
    pub fn has_retained_static(&self, game: GameInstanceId) -> Result<bool, CharacteristicError> {
        self.with_characteristic_effect_index(game, |index| !index.retained_static.is_empty())
    }

    #[inline]
    pub fn retained_static_effects(
        &self,
        game: GameInstanceId,
    ) -> Result<Vec<EffectId>, CharacteristicError> {
        let ids =
            self.with_characteristic_effect_index(game, |index| index.retained_static.clone())?;
        if !ids.is_empty() {
            super::note_board_read();
        }
        Ok(ids)
    }

    fn with_characteristic_effect_index<T>(
        &self,
        game: GameInstanceId,
        read: impl FnOnce(&CharacteristicEffectIndex) -> T,
    ) -> Result<T, CharacteristicError> {
        let runtime = self
            .instances
            .runtime(game)
            .ok_or(CharacteristicError::UnknownObject)?;
        let cache = &runtime.indexes.characteristics;
        if runtime.effects.is_empty() {
            if !cache.index.borrow().is_populated() {
                *cache.index.borrow_mut() = CharacteristicIndexSlot::Empty;
            }
            return Ok(read(&EMPTY_CHARACTERISTIC_INDEX));
        }
        if !matches!(
            &*cache.index.borrow(),
            CharacteristicIndexSlot::Populated(_)
        ) {
            let index = CharacteristicEffectIndex::build(self, game, false)?;
            *cache.index.borrow_mut() = CharacteristicIndexSlot::Populated(Arc::new(index));
        }
        let borrowed = cache.index.borrow();
        let CharacteristicIndexSlot::Populated(index) = &*borrowed else {
            unreachable!("initialized characteristic effect index");
        };
        Ok(read(index))
    }

    #[cfg(any(test, feature = "performance-harness", feature = "test-support"))]
    #[inline]
    pub fn invalidate_characteristic_effect_index(&mut self) {
        for game in self
            .instances
            .iter()
            .map(|(game, _)| game)
            .collect::<Vec<_>>()
        {
            self.invalidate_characteristic_effect_index_for(
                game,
                CharacteristicIndexDirtyReason::Manual,
            );
        }
    }

    #[inline]
    pub fn invalidate_characteristic_effect_index_for(
        &mut self,
        game: GameInstanceId,
        reason: CharacteristicIndexDirtyReason,
    ) {
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        super::profile::record_characteristic_index_invalidation(reason);
        #[cfg(not(any(test, feature = "runtime-profiling")))]
        let _ = reason;
        if let Some(runtime) = self.instances.runtime_mut(game) {
            runtime.indexes.characteristics.index.get_mut().take();
            runtime.indexes.characteristics.attachments.take();
        }
    }

    pub fn validate_characteristic_effect_index(&self) -> Result<bool, CharacteristicError> {
        for (game, _) in self.instances.iter() {
            if let Some(actual) = self
                .instances
                .runtime(game)
                .expect("live game")
                .indexes
                .characteristics
                .attachments
                .get()
            {
                let mut expected = Attachments::default();
                for (_, relation) in self.relations().iter() {
                    if relation.game == game {
                        expected.insert(relation);
                    }
                }
                if **actual != expected {
                    return Ok(false);
                }
            }
            let complete = CharacteristicEffectIndex::build(self, game, true)?;
            let mut cached = self
                .instances
                .runtime(game)
                .expect("live game")
                .indexes
                .characteristics
                .index
                .borrow_mut();
            match &*cached {
                CharacteristicIndexSlot::Populated(index) => {
                    if **index != complete {
                        return Ok(false);
                    }
                }
                CharacteristicIndexSlot::Empty => {
                    if complete != **EMPTY_CHARACTERISTIC_INDEX {
                        *cached = CharacteristicIndexSlot::Populated(Arc::new(complete));
                    }
                }
                CharacteristicIndexSlot::Unpopulated => {
                    *cached = if complete == **EMPTY_CHARACTERISTIC_INDEX {
                        CharacteristicIndexSlot::Empty
                    } else {
                        CharacteristicIndexSlot::Populated(Arc::new(complete))
                    };
                }
            }
        }
        Ok(true)
    }
}

impl CharacteristicEffectIndex {
    fn build(
        state: &MagicState,
        game: GameInstanceId,
        reference_scan: bool,
    ) -> Result<Self, CharacteristicError> {
        let mut index = Self::default();
        let mut attachment_parts = BTreeMap::<ObjectId, Vec<EffectPart>>::new();
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        let mut scanned = 0;
        for (effect_id, effect) in state.effects().in_game(game) {
            let EffectKind::Continuous(continuous) = &effect.kind else {
                continue;
            };
            #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
            {
                scanned += 1;
            }
            index
                .operation_kinds
                .extend(continuous.parts.iter().map(|part| part.operation));
            match &continuous.affected {
                AffectedSetPolicy::Locked(objects)
                | AffectedSetPolicy::LockedSpellToPermanent(objects) => {
                    #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
                    super::profile::record_characteristic_affected_policy_locked();
                    for (part, _) in continuous.parts.iter().enumerate() {
                        index.add_references(objects, effect_id, part);
                    }
                }
                AffectedSetPolicy::PerPart(parts) => {
                    #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
                    super::profile::record_characteristic_affected_policy_per_part();
                    for affected in parts {
                        index.add_references(
                            &affected.objects,
                            effect_id,
                            usize::from(affected.part),
                        );
                    }
                }
                AffectedSetPolicy::Dynamic(selector) if *selector == SOURCE_ATTACHMENT_SELECTOR => {
                    #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
                    super::profile::record_characteristic_affected_policy_dynamic();
                    let RulesSource::Object(ObjectReference::Live(source)) = effect.source else {
                        continue;
                    };
                    if reference_scan {
                        // Checked mode walks the relations independently for each effect.
                        for (_, relation) in state.relations().in_game(game) {
                            if relation.kind == RelationKind::Attachment
                                && relation.from == RelationEndpoint::Object(source)
                                && let RelationEndpoint::Object(target) = relation.to
                            {
                                for part in 0..continuous.parts.len() {
                                    index.add(target, effect_id, part);
                                }
                            }
                        }
                    } else if !continuous.parts.is_empty() {
                        attachment_parts
                            .entry(source)
                            .or_default()
                            .extend((0..continuous.parts.len()).map(|part| (effect_id, part)));
                    }
                }
                AffectedSetPolicy::Dynamic(super::retained_static::SELECTOR) => {
                    index.retained_static.push(effect_id);
                }
                AffectedSetPolicy::Dynamic(_) => {
                    #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
                    super::profile::record_characteristic_affected_policy_dynamic();
                    return Err(CharacteristicError::UnknownEffectSelector);
                }
            }
        }
        if !attachment_parts.is_empty() {
            // Join live sources to their targets in one pass over this game's relations.
            for (_, relation) in state.relations().in_game(game) {
                if let (
                    RelationKind::Attachment,
                    RelationEndpoint::Object(source),
                    RelationEndpoint::Object(target),
                ) = (relation.kind, relation.from, relation.to)
                    && let Some(parts) = attachment_parts.get(&source)
                {
                    index
                        .by_object
                        .entry(target)
                        .or_default()
                        .extend_from_slice(parts);
                }
            }
        }
        for candidates in index.by_object.values_mut() {
            candidates.sort_unstable();
            candidates.dedup();
        }
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        if reference_scan {
            super::profile::record_characteristic_reference_scan(scanned);
        } else {
            super::profile::record_characteristic_index_build(scanned);
        }
        Ok(index)
    }

    fn add_references(&mut self, objects: &[ObjectReference], effect: EffectId, part: usize) {
        for object in objects {
            if let ObjectReference::Live(object) = object {
                self.add(*object, effect, part);
            }
        }
    }

    fn add(&mut self, object: ObjectId, effect: EffectId, part: usize) {
        self.by_object
            .entry(object)
            .or_default()
            .push((effect, part));
    }
}

#[cfg(test)]
mod tests {
    use vizier_content_magic::ProgramId;
    use vizier_core::{DeterministicRng, MatchId, PlayerId};

    use super::*;
    use crate::state::{
        ContinuousEffect, ContinuousLayer, Duration, EffectKindId, EffectState, LayerPart, RuleTag,
        Timestamp,
    };

    #[test]
    fn returns_only_parts_indexed_for_the_requested_object() {
        let rng = DeterministicRng::new(MatchId([1; 16]), [2; 32], 0).snapshot();
        let mut state =
            MagicState::new_two_player(MatchId([1; 16]), [PlayerId(1), PlayerId(2)], rng)
                .expect("state");
        let requested = ObjectId::from_parts(1, 1);
        let unaffected = (2..=129)
            .map(|slot| ObjectId::from_parts(slot, 1))
            .collect::<Vec<_>>();
        let game = state.root_game;
        for object in std::iter::once(requested).chain(unaffected.iter().copied()) {
            state
                .effects_mut()
                .insert_with(|id| EffectState {
                    id,
                    game,
                    flow: None,
                    source: RulesSource::Rule(RuleTag(1)),
                    controller: Some(PlayerId(1)),
                    created_at: Timestamp(1),
                    duration: Duration::Permanent,
                    program: ProgramId::from_index(0),
                    kind: EffectKind::Continuous(ContinuousEffect {
                        affected: AffectedSetPolicy::Locked(vec![ObjectReference::Live(object)]),
                        duration_conditions: Vec::new(),
                        parts: vec![LayerPart {
                            layer: ContinuousLayer::Color,
                            operation: EffectKindId(1),
                            capture_range: 0..0,
                            timestamp: Timestamp(1),
                            depends_on: Vec::new(),
                            reads: Vec::new(),
                            writes: Vec::new(),
                        }],
                    }),
                    captured: Vec::new(),
                })
                .expect("effect");
        }

        let candidates = state
            .characteristic_effect_candidates(game, requested)
            .expect("index");

        assert_eq!(candidates.len(), 1);
        assert!(unaffected.iter().all(|object| {
            state
                .characteristic_effect_candidates(game, *object)
                .expect("index")
                .len()
                == 1
        }));

        Arc::make_mut(
            state
                .instances
                .runtime_mut(game)
                .unwrap()
                .indexes
                .characteristics
                .index
                .get_mut()
                .as_mut()
                .expect("built index"),
        )
        .by_object
        .remove(&requested);
        assert_eq!(
            state.validate_characteristic_effect_index(),
            Ok(false),
            "the complete scan detects an omitted object entry"
        );
    }

    #[test]
    fn attachment_sources_index_is_shared_until_a_relation_changes() {
        for size in [50_u32, 200, 800] {
            let rng = DeterministicRng::new(MatchId([1; 16]), [2; 32], 0).snapshot();
            let mut state =
                MagicState::new_two_player(MatchId([1; 16]), [PlayerId(1), PlayerId(2)], rng)
                    .unwrap();
            let game = state.root_game;
            let insert = |state: &mut MagicState, slot: u32, host: u32, kind: RelationKind| {
                let source = ObjectId::from_parts(slot, 1);
                state
                    .relations_mut()
                    .insert_with(|id| crate::state::RelationState {
                        id,
                        game,
                        kind,
                        from: RelationEndpoint::Object(source),
                        to: RelationEndpoint::Object(ObjectId::from_parts(host, 1)),
                        source: RulesSource::Object(ObjectReference::Live(source)),
                        created_at: Timestamp(1),
                        duration: Duration::Permanent,
                    })
                    .unwrap();
            };
            for slot in 0..size {
                insert(&mut state, slot, size + slot, RelationKind::Attachment);
                insert(&mut state, slot, size + slot, RelationKind::Paired);
            }
            #[cfg(feature = "scan-profiling")]
            crate::state::scan_profile::begin();
            let mut visited = 0;
            for slot in 0..size {
                let candidates = state
                    .attachment_sources(game, ObjectId::from_parts(size + slot, 1))
                    .unwrap();
                visited += candidates.len();
                assert_eq!(candidates, &[ObjectId::from_parts(slot, 1)]);
            }
            assert_eq!(visited, size as usize);
            #[cfg(feature = "scan-profiling")]
            assert_eq!(relation_row_visits(), u64::from(2 * size));
            assert!(state.validate_characteristic_effect_index().unwrap());
            let first = ObjectId::from_parts(size, 1);
            let mut branch = state.clone();
            insert(&mut branch, size * 2, size, RelationKind::Attachment);
            branch.invalidate_characteristic_effect_index_for(
                game,
                CharacteristicIndexDirtyReason::Relation,
            );
            assert_eq!(branch.attachment_sources(game, first).unwrap().len(), 2);
            assert_eq!(state.attachment_sources(game, first).unwrap().len(), 1);
            assert!(branch.validate_characteristic_effect_index().unwrap());
        }
    }

    #[test]
    fn attachment_effect_index_joins_relations_in_one_pass() {
        const SOURCES: u32 = 32;
        let rng = DeterministicRng::new(MatchId([1; 16]), [2; 32], 0).snapshot();
        let mut state =
            MagicState::new_two_player(MatchId([1; 16]), [PlayerId(1), PlayerId(2)], rng)
                .expect("state");
        let game = state.root_game;
        for slot in 0..SOURCES {
            let source = ObjectId::from_parts(slot, 1);
            let target = ObjectId::from_parts(SOURCES + slot, 1);
            let decoy = ObjectId::from_parts(2 * SOURCES + slot, 1);
            state
                .effects_mut()
                .insert_with(|id| EffectState {
                    id,
                    game,
                    flow: None,
                    source: RulesSource::Object(ObjectReference::Live(source)),
                    controller: Some(PlayerId(1)),
                    created_at: Timestamp(1),
                    duration: Duration::Permanent,
                    program: ProgramId::from_index(0),
                    kind: EffectKind::Continuous(ContinuousEffect {
                        affected: AffectedSetPolicy::Dynamic(SOURCE_ATTACHMENT_SELECTOR),
                        duration_conditions: Vec::new(),
                        parts: vec![LayerPart {
                            layer: ContinuousLayer::Color,
                            operation: EffectKindId(1),
                            capture_range: 0..0,
                            timestamp: Timestamp(1),
                            depends_on: Vec::new(),
                            reads: Vec::new(),
                            writes: Vec::new(),
                        }],
                    }),
                    captured: Vec::new(),
                })
                .expect("effect");
            for (kind, to) in [
                (RelationKind::Attachment, target),
                (RelationKind::Paired, decoy),
            ] {
                state
                    .relations_mut()
                    .insert_with(|id| crate::state::RelationState {
                        id,
                        game,
                        kind,
                        from: RelationEndpoint::Object(source),
                        to: RelationEndpoint::Object(to),
                        source: RulesSource::Object(ObjectReference::Live(source)),
                        created_at: Timestamp(1),
                        duration: Duration::Permanent,
                    })
                    .expect("relation");
            }
        }

        #[cfg(feature = "scan-profiling")]
        crate::state::scan_profile::begin();
        let index = CharacteristicEffectIndex::build(&state, game, false).expect("index");
        #[cfg(feature = "scan-profiling")]
        let optimized_visits = relation_row_visits();

        #[cfg(feature = "scan-profiling")]
        crate::state::scan_profile::begin();
        let reference = CharacteristicEffectIndex::build(&state, game, true).expect("reference");
        #[cfg(feature = "scan-profiling")]
        {
            let reference_visits = relation_row_visits();
            assert_eq!(optimized_visits, u64::from(2 * SOURCES));
            assert_eq!(reference_visits, u64::from(2 * SOURCES * SOURCES));
        }
        assert_eq!(index, reference);
        assert_eq!(index.by_object.len(), SOURCES as usize);
        assert!(index.by_object.values().all(|parts| parts.len() == 1));
    }

    #[cfg(feature = "scan-profiling")]
    fn relation_row_visits() -> u64 {
        crate::state::scan_profile::finish()
            .iter()
            .filter(|record| {
                record.site.family == std::any::type_name::<crate::state::RelationKey>()
            })
            .map(|record| record.counts.rows_visited)
            .sum()
    }
}
