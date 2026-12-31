//! Viewer projections: the per-connection identity map between authoritative
//! objects and the handles one viewer sees.
//!
//! Handles and lineages are allocated per viewer and per projection epoch, and
//! rotate when a hidden location's identity epoch changes, so a viewer cannot
//! track an object through a shuffle. The game module decides which locations
//! carry identity epochs; this module keeps the map.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

use vizier_core::{ObjectId, PlayerId};

use crate::ids::{GameInstanceId, RegionContainerId, RegionId};

/// Fast non-cryptographic hasher for per-projection entity/slot tables.
#[derive(Clone)]
struct ProjectionHasher(u64);

impl Default for ProjectionHasher {
    fn default() -> Self {
        Self(0x9e37_79b9_7f4a_7c15)
    }
}

impl Hasher for ProjectionHasher {
    #[inline]
    fn finish(&self) -> u64 {
        let mut value = self.0;
        value ^= value >> 29;
        value = value.wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value ^ (value >> 32)
    }

    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.write_u64(u64::from_le_bytes(word));
        }
        self.write_u64(bytes.len() as u64);
    }

    #[inline]
    fn write_u32(&mut self, value: u32) {
        self.write_u64(u64::from(value));
    }

    #[inline]
    fn write_u64(&mut self, value: u64) {
        let mixed = (self.0 ^ value).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 = mixed ^ (mixed >> 32);
    }
}

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<ProjectionHasher>>;
type FastSet<T> = HashSet<T, BuildHasherDefault<ProjectionHasher>>;

/// One hidden location whose identity epoch the projection tracks: a region,
/// or one container within it, in one game instance.
pub type IdentityBoundary = (GameInstanceId, RegionId, Option<RegionContainerId>);

/// Connection-owned identity map for a single player's projection.
/// What a projection is for. A search projection carries the facts search
/// reads and skips presentation work: rules text, permanent details, target
/// and variable previews and the `AutoPay` plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectionPurpose {
    Presentation,
    /// Full client facts and offers with typed text recipes assembled at the
    /// player-view boundary, without card prose or `AutoPay` suggestions.
    PlayerView,
    Search,
    /// A search projection that will only be evaluated, never asked for its
    /// offers. Leaves are evaluated without enumerating their moves, and no
    /// evaluator reads `view.actions`, so building every legal offer for a
    /// leaf -- payment plans included -- was work thrown away at nearly every
    /// node.
    Evaluation,
}

#[derive(Debug, Clone)]
pub struct ViewerProjection {
    viewer: PlayerId,
    purpose: ProjectionPurpose,
    epoch: u64,
    next_handle: u64,
    base_handle: u64,
    next_lineage: u64,
    /// Maps each live object to `(handle, last_seen_pass)`.
    objects: FastMap<ObjectId, (u64, u64)>,
    /// Maps each visible card slot to its per-viewer lineage handle.
    lineages: FastMap<u32, u64>,
    /// Dense reverse table indexed by `handle - base_handle`.
    handles: Vec<Option<ObjectId>>,
    pass: u64,
    seen_count: usize,
    last_handled: Option<ObjectId>,
    lineages_may_be_unseen: bool,
    tracks_epochs: bool,
    identity_epochs: Option<BTreeMap<IdentityBoundary, u64>>,
}

impl PartialEq for ViewerProjection {
    fn eq(&self, other: &Self) -> bool {
        self.viewer == other.viewer
            && self.purpose == other.purpose
            && self.epoch == other.epoch
            && self.next_handle == other.next_handle
            && self.next_lineage == other.next_lineage
            && self.tracks_epochs == other.tracks_epochs
            && self.identity_epochs == other.identity_epochs
            && self.lineages == other.lineages
            && self.objects.len() == other.objects.len()
            && self.objects.iter().all(|(object, (handle, _))| {
                other
                    .objects
                    .get(object)
                    .is_some_and(|(other_handle, _)| other_handle == handle)
            })
    }
}

impl Eq for ViewerProjection {}

impl ViewerProjection {
    /// Starts a new projection epoch for one viewer.
    ///
    /// # Panics
    ///
    /// Panics when `epoch` is zero, which is reserved as an invalid cursor.
    #[must_use]
    pub fn new(viewer: PlayerId, epoch: u64) -> Self {
        Self::with_purpose(viewer, epoch, ProjectionPurpose::Presentation)
    }

    /// A projection for search, which skips presentation-only work.
    ///
    /// # Panics
    ///
    /// Panics when `epoch` is zero.
    #[must_use]
    pub fn for_search(viewer: PlayerId, epoch: u64) -> Self {
        Self::with_purpose(viewer, epoch, ProjectionPurpose::Search)
    }

    /// A one-shot search projection that is never refreshed across transitions
    /// and therefore skips building hidden-identity epoch tables.
    ///
    /// # Panics
    ///
    /// Panics when `epoch` is zero.
    #[must_use]
    pub fn for_search_oneshot(viewer: PlayerId, epoch: u64) -> Self {
        let mut projection = Self::with_purpose(viewer, epoch, ProjectionPurpose::Search);
        projection.tracks_epochs = false;
        projection
    }

    /// A single client export whose text is assembled from typed recipes.
    ///
    /// # Panics
    /// Panics when `epoch` is zero.
    #[must_use]
    pub fn for_player_view(viewer: PlayerId, epoch: u64) -> Self {
        Self::with_purpose(viewer, epoch, ProjectionPurpose::PlayerView)
    }

    fn with_purpose(viewer: PlayerId, epoch: u64, purpose: ProjectionPurpose) -> Self {
        assert!(epoch > 0, "projection epoch must be positive");
        let initial_cap = match purpose {
            ProjectionPurpose::Search | ProjectionPurpose::Evaluation => 48,
            ProjectionPurpose::Presentation | ProjectionPurpose::PlayerView => 0,
        };
        Self {
            viewer,
            purpose,
            epoch,
            next_handle: 1,
            base_handle: 1,
            objects: FastMap::with_capacity_and_hasher(initial_cap, BuildHasherDefault::default()),
            handles: Vec::with_capacity(initial_cap),
            pass: 1,
            seen_count: 0,
            last_handled: None,
            lineages_may_be_unseen: false,
            tracks_epochs: purpose != ProjectionPurpose::Evaluation,
            next_lineage: 1,
            lineages: FastMap::with_capacity_and_hasher(initial_cap, BuildHasherDefault::default()),
            identity_epochs: None,
        }
    }

    #[must_use]
    pub const fn tracks_epochs(&self) -> bool {
        self.tracks_epochs
    }

    #[must_use]
    pub const fn viewer(&self) -> PlayerId {
        self.viewer
    }

    #[must_use]
    pub const fn epoch(&self) -> u64 {
        self.epoch
    }

    #[must_use]
    pub fn purpose(&self) -> ProjectionPurpose {
        self.purpose
    }

    #[must_use]
    pub fn is_search(&self) -> bool {
        matches!(
            self.purpose,
            ProjectionPurpose::Search | ProjectionPurpose::Evaluation
        )
    }

    /// Whether the view needs its legal offers, which an evaluation does not.
    #[must_use]
    pub fn needs_offers(&self) -> bool {
        self.purpose != ProjectionPurpose::Evaluation
    }

    #[must_use]
    pub fn needs_rendered_text(&self) -> bool {
        self.purpose == ProjectionPurpose::Presentation
    }

    #[must_use]
    pub fn needs_host_payment_plan(&self) -> bool {
        self.purpose == ProjectionPurpose::Presentation
    }

    /// A search projection for a position that will only be evaluated.
    #[must_use]
    pub fn for_evaluation(viewer: PlayerId, epoch: u64) -> Self {
        Self::with_purpose(viewer, epoch, ProjectionPurpose::Evaluation)
    }

    /// The handle this viewer sees for an object, issued on first sight in the
    /// current epoch and stable until the epoch rotates.
    ///
    /// # Panics
    ///
    /// Panics when the handle space of one epoch is exhausted, which no legal
    /// match reaches.
    pub fn handle(&mut self, object: ObjectId) -> u64 {
        self.last_handled = Some(object);
        let pass = self.pass;
        if let Some((handle, seen_pass)) = self.objects.get_mut(&object) {
            if *seen_pass != pass {
                *seen_pass = pass;
                self.seen_count += 1;
            }
            return *handle;
        }
        let handle = self.next_handle;
        self.next_handle = self
            .next_handle
            .checked_add(1)
            .expect("viewer handle space");
        self.objects.insert(object, (handle, pass));
        self.handles.push(Some(object));
        self.seen_count += 1;
        handle
    }

    /// A per-viewer identity that survives an observed zone change.
    ///
    /// An object that changes zones becomes a new object with a new handle, so
    /// a viewer cannot tell that the card on the battlefield is the one that
    /// was on the stack. Its slot is preserved across the move, and this maps
    /// that slot through a table of its own so the engine's identifier never
    /// leaves the server and cannot be compared across viewers. Disappearance
    /// from the projection or identity-epoch rotation revokes this correlation;
    /// optional historical knowledge belongs in the recipient accumulator.
    ///
    /// # Panics
    ///
    /// Panics when the lineage space of one epoch is exhausted, which no legal
    /// match reaches.
    pub fn lineage(&mut self, object: ObjectId) -> u64 {
        if self.last_handled != Some(object) {
            self.lineages_may_be_unseen = true;
        }
        if let Some(lineage) = self.lineages.get(&object.slot) {
            return *lineage;
        }
        let lineage = self.next_lineage;
        self.next_lineage = self
            .next_lineage
            .checked_add(1)
            .expect("viewer lineage space");
        self.lineages.insert(object.slot, lineage);
        lineage
    }

    #[must_use]
    pub fn resolve(&self, handle: u64) -> Option<ObjectId> {
        let index = usize::try_from(handle.checked_sub(self.base_handle)?).ok()?;
        self.handles.get(index).copied().flatten()
    }

    /// Returns the handle already issued for an object in this epoch.
    #[must_use]
    pub fn issued_handle(&self, object: ObjectId) -> Option<u64> {
        self.objects.get(&object).map(|(handle, _)| *handle)
    }

    /// Seed only recipient-permitted root correlations in an independent UI
    /// quote. Normal projection pruning and identity rotation revoke them.
    pub fn seed_lineages(
        &mut self,
        entries: impl IntoIterator<Item = (ObjectId, u64)>,
    ) -> Option<()> {
        for (object, lineage) in entries {
            if lineage == 0 {
                continue;
            }
            let slot = object.slot;
            if self.lineages.get(&slot).is_some_and(|old| *old != lineage) {
                return None;
            }
            self.lineages.insert(slot, lineage);
            self.lineages_may_be_unseen = true;
            self.next_lineage = self.next_lineage.max(lineage.checked_add(1)?);
        }
        Some(())
    }

    pub fn begin_projection(&mut self, identity_epochs: BTreeMap<IdentityBoundary, u64>) {
        if self
            .identity_epochs
            .as_ref()
            .is_some_and(|previous| previous != &identity_epochs)
        {
            self.rotate();
        }
        self.identity_epochs = Some(identity_epochs);
        self.pass = self.pass.wrapping_add(1);
        if self.pass == 0 {
            self.pass = 1;
            for (_, seen_pass) in self.objects.values_mut() {
                *seen_pass = 0;
            }
        }
        self.seen_count = 0;
        self.last_handled = None;
    }

    pub fn finish_projection(&mut self) {
        let removed_any = self.seen_count < self.objects.len();
        if removed_any {
            let pass = self.pass;
            let base = self.base_handle;
            let handles = &mut self.handles;
            self.objects.retain(|_, (handle, seen_pass)| {
                if *seen_pass == pass {
                    true
                } else {
                    if let Some(index) = handle
                        .checked_sub(base)
                        .and_then(|offset| usize::try_from(offset).ok())
                        && let Some(slot) = handles.get_mut(index)
                    {
                        *slot = None;
                    }
                    false
                }
            });
        }
        // Lineages are observable correlations too. Once an object disappears,
        // a later card in the same private arena slot must not recover its link.
        if !self.lineages.is_empty() && (removed_any || self.lineages_may_be_unseen) {
            let mut visible_slots = FastSet::with_capacity_and_hasher(
                self.objects.len(),
                BuildHasherDefault::default(),
            );
            for object in self.objects.keys() {
                visible_slots.insert(object.slot);
            }
            self.lineages.retain(|slot, _| visible_slots.contains(slot));
            self.lineages_may_be_unseen = false;
        }
        self.pass = self.pass.wrapping_add(1);
        if self.pass == 0 {
            self.pass = 1;
            for (_, seen_pass) in self.objects.values_mut() {
                *seen_pass = 0;
            }
        }
        self.seen_count = 0;
        self.last_handled = None;
    }

    /// Invalidates all handles and starts the next connection epoch.
    ///
    /// # Panics
    ///
    /// Panics only after exhausting the positive `u64` epoch space.
    pub fn rotate(&mut self) {
        self.epoch = self.epoch.checked_add(1).expect("projection epoch space");
        self.base_handle = self.next_handle;
        self.objects.clear();
        self.handles.clear();
        self.lineages.clear();
        self.seen_count = 0;
        self.last_handled = None;
        self.lineages_may_be_unseen = false;
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use vizier_core::{ObjectId, PlayerId};

    use super::ViewerProjection;
    use crate::ids::{GameInstanceId, RegionId};

    /// A card that changes zones becomes a new object with a new handle, so a
    /// client cannot otherwise tell that the permanent on the battlefield is
    /// the spell that was on the stack.
    #[test]
    fn a_lineage_survives_a_zone_change_but_a_handle_does_not() {
        let before = ObjectId::from_parts(97, 12);
        let after = ObjectId::from_parts(97, 13);
        let mut projection = ViewerProjection::new(PlayerId(1), 1);

        assert_ne!(
            projection.handle(before),
            projection.handle(after),
            "a zone change makes a new object"
        );
        assert_eq!(
            projection.lineage(before),
            projection.lineage(after),
            "the same card is still the same card"
        );
    }

    #[test]
    fn preview_root_lineages_expire_on_concealment_and_hidden_epoch_rotation() {
        let before = ObjectId::from_parts(5, 1);
        let after = ObjectId::from_parts(5, 2);
        let boundary = (GameInstanceId::from_index(0), RegionId::from_index(2), None);
        let epochs = BTreeMap::from([(boundary, 1)]);
        let mut projection = ViewerProjection::for_player_view(PlayerId(1), 1);
        projection.seed_lineages([(before, 17)]).unwrap();
        projection.begin_projection(epochs.clone());
        projection.handle(before);
        assert_eq!(projection.lineage(before), 17);
        projection.finish_projection();
        projection.begin_projection(epochs.clone());
        projection.finish_projection(); // The card left this recipient's view.
        projection.begin_projection(epochs);
        projection.handle(after);
        assert_ne!(projection.lineage(after), 17);
        projection.finish_projection();

        let mut shuffled = ViewerProjection::for_player_view(PlayerId(1), 1);
        shuffled.seed_lineages([(before, 17)]).unwrap();
        shuffled.begin_projection(BTreeMap::from([(boundary, 1)]));
        shuffled.handle(before);
        shuffled.finish_projection();
        shuffled.begin_projection(BTreeMap::from([(boundary, 2)]));
        shuffled.handle(after);
        assert_ne!(shuffled.lineage(after), 17);
    }

    /// Lineage is per viewer, exactly as a handle is, so nothing derived from
    /// it can be compared between two players.
    #[test]
    fn lineages_are_scoped_to_one_viewer() {
        let object = ObjectId::from_parts(5, 1);
        let other = ObjectId::from_parts(9, 1);
        let mut first = ViewerProjection::new(PlayerId(1), 1);
        let mut second = ViewerProjection::new(PlayerId(2), 1);

        // The second viewer meets the objects in the other order, so the same
        // card carries a different lineage for each of them.
        let _ = first.lineage(object);
        let _ = second.lineage(other);
        assert_ne!(first.lineage(other), second.lineage(other));
    }

    #[test]
    fn handles_are_scoped_stable_and_rotated() {
        let object = ObjectId::from_parts(97, 12);
        let mut first = ViewerProjection::new(PlayerId(1), 1);
        let mut second = ViewerProjection::new(PlayerId(2), 1);

        assert_eq!(first.handle(object), first.handle(object));
        assert_eq!(first.resolve(1), Some(object));
        second.handle(ObjectId::from_parts(4, 1));
        assert_ne!(first.handle(object), second.handle(object));

        first.rotate();
        assert_eq!(first.epoch(), 2);
        assert_eq!(first.resolve(1), None);
    }

    #[test]
    fn hidden_epoch_changes_rotate_and_never_reuse_handles() {
        let object = ObjectId::from_parts(97, 12);
        let boundary = (GameInstanceId::from_index(0), RegionId::from_index(2), None);
        let mut projection = ViewerProjection::new(PlayerId(1), 4);

        projection.begin_projection(BTreeMap::from([(boundary, 1)]));
        let first = projection.handle(object);
        projection.finish_projection();
        projection.begin_projection(BTreeMap::from([(boundary, 2)]));
        let second = projection.handle(object);
        projection.finish_projection();

        assert_eq!(projection.epoch(), 5);
        assert_ne!(first, second);
        assert_eq!(projection.resolve(first), None);
        assert_eq!(projection.resolve(second), Some(object));
    }

    #[test]
    fn identities_absent_from_a_projection_are_revoked() {
        let object = ObjectId::from_parts(97, 12);
        let boundary = (GameInstanceId::from_index(0), RegionId::from_index(2), None);
        let epochs = BTreeMap::from([(boundary, 1)]);
        let mut projection = ViewerProjection::new(PlayerId(1), 4);

        projection.begin_projection(epochs.clone());
        let visible = projection.handle(object);
        projection.finish_projection();
        projection.begin_projection(epochs.clone());
        projection.finish_projection();
        assert_eq!(projection.resolve(visible), None);

        projection.begin_projection(epochs);
        let revealed_again = projection.handle(object);
        projection.finish_projection();
        assert_ne!(visible, revealed_again);
    }

    #[test]
    fn hidden_epoch_rotation_revokes_lineage_without_reusing_it() {
        let object = ObjectId::from_parts(97, 12);
        let boundary = (GameInstanceId::from_index(0), RegionId::from_index(2), None);
        let mut projection = ViewerProjection::new(PlayerId(1), 1);
        projection.begin_projection(BTreeMap::from([(boundary, 1)]));
        projection.handle(object);
        let original = projection.lineage(object);
        projection.finish_projection();

        projection.begin_projection(BTreeMap::from([(boundary, 2)]));
        projection.handle(object);
        let revealed = projection.lineage(object);
        assert_ne!(original, revealed);
        assert_eq!(projection.lineage(object), revealed);
        projection.finish_projection();
    }

    #[test]
    fn disappearing_card_cannot_recover_lineage_through_a_private_slot() {
        let before = ObjectId::from_parts(97, 12);
        let later = ObjectId::from_parts(97, 15);
        let mut projection = ViewerProjection::new(PlayerId(1), 1);
        projection.begin_projection(BTreeMap::new());
        projection.handle(before);
        let original = projection.lineage(before);
        projection.finish_projection();
        projection.begin_projection(BTreeMap::new());
        projection.finish_projection();

        projection.begin_projection(BTreeMap::new());
        projection.handle(later);
        assert_ne!(projection.lineage(later), original);
        projection.finish_projection();
    }

    #[test]
    fn visible_zone_change_retains_lineage_across_complete_projections() {
        let before = ObjectId::from_parts(97, 12);
        let after = ObjectId::from_parts(97, 13);
        let mut projection = ViewerProjection::new(PlayerId(1), 1);
        projection.begin_projection(BTreeMap::new());
        let handle = projection.handle(before);
        let lineage = projection.lineage(before);
        projection.finish_projection();

        projection.begin_projection(BTreeMap::new());
        assert_ne!(projection.handle(after), handle);
        assert_eq!(projection.lineage(after), lineage);
        projection.finish_projection();
        assert_eq!(projection.resolve(handle), None);
        assert_eq!(projection.lineage(after), lineage);
    }

    #[test]
    fn lineage_merge_matches_set_reference_for_sparse_generations() {
        for mask in 0_u16..256 {
            let mut projection = ViewerProjection::new(PlayerId(1), 1);
            for slot in [0, 2, 9, 17, 51, 100, 900, u32::MAX] {
                let object = ObjectId::from_parts(slot, 1);
                projection.handle(object);
                projection.lineage(object);
            }
            projection.finish_projection();
            projection.begin_projection(BTreeMap::new());
            for (bit, slot) in [0, 2, 9, 17, 51, 100, 900, u32::MAX]
                .into_iter()
                .enumerate()
            {
                if mask & (1 << bit) != 0 {
                    projection.handle(ObjectId::from_parts(slot, 2));
                    projection.handle(ObjectId::from_parts(slot, u32::MAX));
                }
            }
            let mut expected = projection.clone();
            let pass = expected.pass;
            let base = expected.base_handle;
            let handles = &mut expected.handles;
            expected.objects.retain(|_, (handle, seen_pass)| {
                if *seen_pass == pass {
                    true
                } else {
                    if let Some(index) = handle
                        .checked_sub(base)
                        .and_then(|offset| usize::try_from(offset).ok())
                        && let Some(slot) = handles.get_mut(index)
                    {
                        *slot = None;
                    }
                    false
                }
            });
            let slots: std::collections::BTreeSet<_> =
                expected.objects.keys().map(|object| object.slot).collect();
            expected.lineages.retain(|slot, _| slots.contains(slot));
            projection.finish_projection();
            assert_eq!(projection, expected, "visibility mask {mask}");
        }
    }
}
