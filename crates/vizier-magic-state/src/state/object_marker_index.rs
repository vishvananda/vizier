//! Representation markers indexed by game-owned storage, including inactive games.
//! Writes and undo advance the store version; forks share only immutable indexes.
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::sync::Arc;

use vizier_core::{EventSeq, ObjectId, ObjectKey};

use super::game_entity_store::GameEntityStore;
use super::{
    CardSubstrate, GameInstanceId, MagicState, ObjectRole, ObjectState, Representation, RuleTag,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "The cached queries are independent and can hold at the same time"
)]
struct ObjectMarkerFlags {
    mutation: u64,
    has_tokens: bool,
    has_designations: bool,
    has_designation_deadlines: bool,
    has_information_references: bool,
    has_face_down: bool,
    has_by_method: bool,
}

#[derive(Debug, Default)]
pub(super) struct ObjectMarkerIndexCache {
    index: RefCell<Option<(u64, Arc<ObjectMarkerIndex>)>>,
    flags_cache: Cell<Option<ObjectMarkerFlags>>,
}

impl Clone for ObjectMarkerIndexCache {
    fn clone(&self) -> Self {
        Self {
            index: RefCell::new(self.index.borrow().clone()),
            flags_cache: Cell::new(self.flags_cache.get()),
        }
    }
}

impl PartialEq for ObjectMarkerIndexCache {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for ObjectMarkerIndexCache {}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ObjectMarkerIndex {
    by_method: BTreeMap<RuleTag, Vec<ObjectId>>,
    tokens: Vec<ObjectId>,
    designations: Vec<ObjectId>,
    // Keep event deadlines separate from permanent, turn and combat history.
    designation_deadlines: Vec<(EventSeq, ObjectId)>,
    information_references: Vec<ObjectId>,
    face_down: BTreeMap<RuleTag, Vec<ObjectId>>,
    named_conjured: Vec<ObjectId>,
}

impl MagicState {
    fn with_object_markers<T>(
        &self,
        game: GameInstanceId,
        read: impl FnOnce(&ObjectMarkerIndex) -> T,
    ) -> Option<T> {
        let runtime = self.instances.runtime(game)?;
        Some(self.with_runtime_object_markers(runtime, read))
    }

    fn with_runtime_object_markers<T>(
        &self,
        runtime: &super::game_instances::GameRuntime,
        read: impl FnOnce(&ObjectMarkerIndex) -> T,
    ) -> T {
        let mut cache = runtime.indexes.object_markers.index.borrow_mut();
        let store = &runtime.objects;
        let current_mutation = store.mutation();
        if cache
            .as_ref()
            .is_none_or(|(mutation, _)| *mutation != current_mutation)
        {
            if let Some((mutation, index)) = cache.as_mut()
                && let Some(changes) = store.changes_since(*mutation)
            {
                let mut needs_update = false;
                let was_empty = index.is_empty();
                for id in changes {
                    let object = store.get(&self.object_directory, id);
                    if was_empty {
                        if object.is_some_and(ObjectMarkerIndex::has_any_markers) {
                            needs_update = true;
                            break;
                        }
                    } else if !index.matches_object(id, object) {
                        needs_update = true;
                        break;
                    }
                }
                if needs_update {
                    let index_mut = Arc::make_mut(index);
                    for id in store
                        .changes_since(*mutation)
                        .expect("bounded mutation interval")
                    {
                        index_mut.remove(id);
                        if let Some(object) = store.get(&self.object_directory, id) {
                            index_mut.insert(id, object);
                        }
                    }
                }
                *mutation = current_mutation;
            } else {
                *cache = Some((current_mutation, Arc::new(ObjectMarkerIndex::build(store))));
            }
            if let Some((mutation, index)) = cache.as_ref() {
                runtime
                    .indexes
                    .object_markers
                    .flags_cache
                    .set(Some(index.flags(*mutation)));
            }
        }
        if crate::state::verifying_memos() {
            assert_eq!(
                cache.as_ref().map(|(_, index)| index.as_ref()),
                Some(&ObjectMarkerIndex::build(&runtime.objects)),
                "incremental object markers must match the complete scan",
            );
        }
        read(&cache.as_ref().expect("initialized object marker index").1)
    }

    fn marked_objects(
        &self,
        select: impl for<'a> Fn(&'a ObjectMarkerIndex) -> &'a [ObjectId],
    ) -> Vec<ObjectId> {
        let mut objects = Vec::new();
        for runtime in self.instances.live_runtimes() {
            self.with_runtime_object_markers(runtime, |index| {
                objects.extend_from_slice(select(index));
            });
        }
        // Match the former flat arena scan even when games' IDs interleave.
        objects.sort_unstable();
        objects
    }

    #[inline]
    pub fn objects_cast_with(&self, method: RuleTag) -> Vec<ObjectId> {
        self.marked_objects(|index| index.by_method.get(&method).map_or(&[], Vec::as_slice))
    }

    #[inline]
    pub fn has_objects_cast_with(&self, method: RuleTag) -> bool {
        self.instances.live_runtimes().any(|runtime| {
            if runtime.objects.is_empty() {
                return false;
            }
            if let Some(flags) = runtime.indexes.object_markers.flags_cache.get()
                && flags.mutation == runtime.objects.mutation()
                && !flags.has_by_method
            {
                return false;
            }
            self.with_runtime_object_markers(runtime, |index| {
                index
                    .by_method
                    .get(&method)
                    .is_some_and(|list| !list.is_empty())
            })
        })
    }

    #[inline]
    pub fn objects_with_designations(&self) -> Vec<ObjectId> {
        self.marked_objects(|index| &index.designations)
    }

    #[inline]
    pub fn has_objects_with_designations(&self) -> bool {
        self.instances.live_runtimes().any(|runtime| {
            if runtime.objects.is_empty() {
                return false;
            }
            if let Some(flags) = runtime.indexes.object_markers.flags_cache.get()
                && flags.mutation == runtime.objects.mutation()
            {
                return flags.has_designations;
            }
            self.with_runtime_object_markers(runtime, |index| !index.designations.is_empty())
        })
    }

    #[inline]
    pub fn has_tokens_in(&self, game: GameInstanceId) -> bool {
        let Some(runtime) = self.instances.runtime(game) else {
            return false;
        };
        if let Some(flags) = runtime.indexes.object_markers.flags_cache.get()
            && flags.mutation == runtime.objects.mutation()
        {
            return flags.has_tokens;
        }
        self.with_runtime_object_markers(runtime, |index| !index.tokens.is_empty())
    }

    #[inline]
    pub fn objects_with_designations_in(&self, game: GameInstanceId) -> Vec<ObjectId> {
        self.with_object_markers(game, |index| index.designations.clone())
            .unwrap_or_default()
    }

    /// Permanent designations have already been checked by the printed
    /// source index. A token, a prepared copy or a marked card in another
    /// zone still needs the full state-based check, including commander
    /// return choices. Read all three sets from the same store version.
    #[inline]
    pub fn no_other_state_based_candidates(
        &self,
        game: GameInstanceId,
        prepared_copy: RuleTag,
        rules: &super::CharacteristicRules,
    ) -> bool {
        let Some(runtime) = self.instances.runtime(game) else {
            return false;
        };
        if let Some(flags) = runtime.indexes.object_markers.flags_cache.get()
            && flags.mutation == runtime.objects.mutation()
        {
            if flags.has_tokens {
                return false;
            }
            if !flags.has_by_method && !flags.has_designations {
                return true;
            }
        }
        self.with_runtime_object_markers(runtime, |index| {
            index.tokens.is_empty()
                && !index.by_method.contains_key(&prepared_copy)
                && index.designations.iter().all(|id| {
                    self.objects().get(*id).is_some_and(|object| {
                        matches!(object.role, ObjectRole::Permanent(_))
                            || object
                                .designations
                                .iter()
                                .all(|d| rules.history_only(d.kind))
                    })
                })
        })
    }

    pub(super) fn runtime_has_object_designation_expiring_at(
        &self,
        runtime: &super::game_instances::GameRuntime,
        deadline: EventSeq,
    ) -> bool {
        if runtime.objects.is_empty() {
            return false;
        }
        if let Some(flags) = runtime.indexes.object_markers.flags_cache.get()
            && flags.mutation == runtime.objects.mutation()
            && !flags.has_designation_deadlines
        {
            return false;
        }
        self.with_runtime_object_markers(runtime, |index| {
            !index.designation_deadlines.is_empty()
                && index
                    .designation_deadlines
                    .binary_search_by_key(&deadline, |(event, _)| *event)
                    .is_ok()
        })
    }

    #[cfg(any(test, feature = "test-support"))]
    #[inline]
    pub fn has_object_designation_expiring_at(&self, deadline: EventSeq) -> bool {
        self.instances
            .live_runtimes()
            .any(|runtime| self.runtime_has_object_designation_expiring_at(runtime, deadline))
    }

    #[inline]
    pub fn object_information_reference_candidates(&self) -> Vec<ObjectId> {
        self.marked_objects(|index| &index.information_references)
    }

    #[inline]
    pub fn has_object_information_references(&self) -> bool {
        self.instances.live_runtimes().any(|runtime| {
            if runtime.objects.is_empty() {
                return false;
            }
            if let Some(flags) = runtime.indexes.object_markers.flags_cache.get()
                && flags.mutation == runtime.objects.mutation()
            {
                return flags.has_information_references;
            }
            self.with_runtime_object_markers(runtime, |index| {
                !index.information_references.is_empty()
            })
        })
    }

    #[inline]
    pub fn has_face_down_rule(&self, rule: RuleTag) -> bool {
        self.instances.live_runtimes().any(|runtime| {
            if runtime.objects.is_empty() {
                return false;
            }
            if let Some(flags) = runtime.indexes.object_markers.flags_cache.get()
                && flags.mutation == runtime.objects.mutation()
                && !flags.has_face_down
            {
                return false;
            }
            self.with_runtime_object_markers(runtime, |index| index.face_down.contains_key(&rule))
        })
    }

    #[inline]
    pub fn named_conjured_in(&self, game: GameInstanceId, limit: usize) -> Option<Vec<ObjectId>> {
        self.with_object_markers(game, |index| {
            (index.named_conjured.len() <= limit).then(|| index.named_conjured.clone())
        })?
    }

    #[inline]
    pub fn token_objects_in(&self, game: GameInstanceId) -> Vec<ObjectId> {
        self.with_object_markers(game, |index| index.tokens.clone())
            .unwrap_or_default()
    }
}

impl ObjectMarkerIndex {
    #[inline]
    fn flags(&self, mutation: u64) -> ObjectMarkerFlags {
        ObjectMarkerFlags {
            mutation,
            has_tokens: !self.tokens.is_empty(),
            has_designations: !self.designations.is_empty(),
            has_designation_deadlines: !self.designation_deadlines.is_empty(),
            has_information_references: !self.information_references.is_empty(),
            has_face_down: !self.face_down.is_empty(),
            has_by_method: !self.by_method.is_empty(),
        }
    }

    fn is_empty(&self) -> bool {
        self.tokens.is_empty()
            && self.designations.is_empty()
            && self.designation_deadlines.is_empty()
            && self.information_references.is_empty()
            && self.named_conjured.is_empty()
            && self.face_down.is_empty()
            && self.by_method.is_empty()
    }

    fn contains(&self, id: ObjectId) -> bool {
        self.tokens.binary_search(&id).is_ok()
            || self.designations.binary_search(&id).is_ok()
            || self.information_references.binary_search(&id).is_ok()
            || self.named_conjured.binary_search(&id).is_ok()
            || self
                .face_down
                .values()
                .any(|ids| ids.binary_search(&id).is_ok())
            || self
                .by_method
                .values()
                .any(|ids| ids.binary_search(&id).is_ok())
    }

    /// Returns `true` when `id`'s indexed membership already matches `object`
    /// exactly, allowing incremental refresh to skip `Arc::make_mut` on pure
    /// non-marker mutations (such as tapping a permanent that already carries
    /// a designation).
    fn matches_object(&self, id: ObjectId, object: Option<&ObjectState>) -> bool {
        let Some(object) = object else {
            return !self.contains(id);
        };
        let has_desig = !object.designations.is_empty();
        if (self.designations.binary_search(&id).is_ok()) != has_desig {
            return false;
        }
        if has_desig || !self.designation_deadlines.is_empty() {
            let expected_deadlines = object
                .designations
                .iter()
                .filter_map(|m| match m.duration {
                    super::Duration::UntilEvent(ev) => Some(ev),
                    _ => None,
                })
                .count();
            let indexed_deadlines = self
                .designation_deadlines
                .iter()
                .filter(|&&(_, oid)| oid == id)
                .count();
            if expected_deadlines != indexed_deadlines
                || (expected_deadlines > 0
                    && !object.designations.iter().all(|m| match m.duration {
                        super::Duration::UntilEvent(ev) => {
                            self.designation_deadlines.binary_search(&(ev, id)).is_ok()
                        }
                        _ => true,
                    }))
            {
                return false;
            }
        }
        if (self.information_references.binary_search(&id).is_ok())
            != may_rebind_information(object)
        {
            return false;
        }
        if (self.tokens.binary_search(&id).is_ok()) != object.is_token() {
            return false;
        }
        let card = object.representation.card_like();
        let is_conjured = card.is_some_and(|c| {
            matches!(
                c.substrate,
                CardSubstrate::Virtual {
                    kind: super::VirtualObjectKind::Conjured,
                    ..
                }
            )
        });
        if (self.named_conjured.binary_search(&id).is_ok()) != is_conjured {
            return false;
        }
        let expected_fd = card.and_then(|c| c.face.face_down);
        let expected_method = card.and_then(|c| c.face.cast_method);
        if !self.face_down.is_empty() || expected_fd.is_some() {
            let ok = match expected_fd {
                Some(rule) => {
                    self.face_down
                        .get(&rule)
                        .is_some_and(|ids| ids.binary_search(&id).is_ok())
                        && self
                            .face_down
                            .iter()
                            .all(|(k, ids)| *k == rule || ids.binary_search(&id).is_err())
                }
                None => self
                    .face_down
                    .values()
                    .all(|ids| ids.binary_search(&id).is_err()),
            };
            if !ok {
                return false;
            }
        }
        if !self.by_method.is_empty() || expected_method.is_some() {
            let ok = match expected_method {
                Some(method) => {
                    self.by_method
                        .get(&method)
                        .is_some_and(|ids| ids.binary_search(&id).is_ok())
                        && self
                            .by_method
                            .iter()
                            .all(|(k, ids)| *k == method || ids.binary_search(&id).is_err())
                }
                None => self
                    .by_method
                    .values()
                    .all(|ids| ids.binary_search(&id).is_err()),
            };
            if !ok {
                return false;
            }
        }
        true
    }

    fn has_any_markers(object: &ObjectState) -> bool {
        !object.designations.is_empty()
            || may_rebind_information(object)
            || object.is_token()
            || object.representation.card_like().is_some_and(|card| {
                matches!(
                    card.substrate,
                    CardSubstrate::Virtual {
                        kind: super::VirtualObjectKind::Conjured,
                        ..
                    }
                ) || card.face.face_down.is_some()
                    || card.face.cast_method.is_some()
            })
    }

    fn build(store: &GameEntityStore<ObjectKey, ObjectState>) -> Self {
        let mut index = Self {
            by_method: BTreeMap::new(),
            tokens: Vec::new(),
            designations: Vec::new(),
            designation_deadlines: Vec::new(),
            information_references: Vec::new(),
            face_down: BTreeMap::new(),
            named_conjured: Vec::new(),
        };
        for (id, object) in store.iter_unordered() {
            if Self::has_any_markers(object) {
                index.insert(id, object);
            }
        }
        index
    }

    fn insert(&mut self, id: ObjectId, object: &ObjectState) {
        let add = |ids: &mut Vec<ObjectId>| {
            if let Err(position) = ids.binary_search(&id) {
                ids.insert(position, id);
            }
        };
        if !object.designations.is_empty() {
            add(&mut self.designations);
            for mark in &object.designations {
                if let super::Duration::UntilEvent(event) = mark.duration
                    && let Err(position) = self.designation_deadlines.binary_search(&(event, id))
                {
                    self.designation_deadlines.insert(position, (event, id));
                }
            }
        }
        if may_rebind_information(object) {
            add(&mut self.information_references);
        }
        if object.is_token() {
            add(&mut self.tokens);
        }
        if let Some(card) = object.representation.card_like() {
            if matches!(
                card.substrate,
                CardSubstrate::Virtual {
                    kind: super::VirtualObjectKind::Conjured,
                    ..
                }
            ) {
                add(&mut self.named_conjured);
            }
            if let Some(rule) = card.face.face_down {
                add(self.face_down.entry(rule).or_default());
            }
            if let Some(method) = card.face.cast_method {
                add(self.by_method.entry(method).or_default());
            }
        }
    }

    fn remove(&mut self, id: ObjectId) {
        let remove = |ids: &mut Vec<ObjectId>| {
            if let Ok(position) = ids.binary_search(&id) {
                ids.remove(position);
            }
            !ids.is_empty()
        };
        remove(&mut self.tokens);
        remove(&mut self.named_conjured);
        remove(&mut self.designations);
        self.designation_deadlines
            .retain(|&(_, object)| object != id);
        remove(&mut self.information_references);
        self.face_down.retain(|_, ids| remove(ids));
        self.by_method.retain(|_, ids| remove(ids));
    }
}

// Conservative candidates for transition::apply::rebind_object_information.
// Checked execution also applies that reducer to each excluded row and verifies
// that it stays unchanged, independently of this classification.
fn may_rebind_information(object: &ObjectState) -> bool {
    let representation = match &object.representation {
        Representation::CardLike(card) => {
            card.copy.is_some() || matches!(card.substrate, CardSubstrate::Token { .. })
        }
        Representation::Ability { .. }
        | Representation::InherentAbility(_)
        | Representation::Emblem { .. } => true,
    };
    representation
        || match &object.role {
            ObjectRole::Spell(_) | ObjectRole::StackAbility(_) | ObjectRole::InherentAbility(_) => {
                true
            }
            ObjectRole::ZoneCard | ObjectRole::Permanent(_) | ObjectRole::Emblem { .. } => false,
        }
}
