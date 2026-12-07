//! Viewer projections: the per-connection identity map between authoritative
//! objects and the handles one viewer sees.
//!
//! Handles and lineages are allocated per viewer and per projection epoch, and
//! rotate when a hidden location's identity epoch changes, so a viewer cannot
//! track an object through a shuffle. The game module decides which locations
//! carry identity epochs; this module keeps the map.

use std::collections::{BTreeMap, BTreeSet};

use vizier_core::{ObjectId, PlayerId};

use crate::ids::{GameInstanceId, RegionContainerId, RegionId};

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewerProjection {
    viewer: PlayerId,
    purpose: ProjectionPurpose,
    epoch: u64,
    next_handle: u64,
    next_lineage: u64,
    objects: BTreeMap<ObjectId, u64>,
    lineages: BTreeMap<u64, u64>,
    handles: BTreeMap<u64, ObjectId>,
    seen: BTreeSet<ObjectId>,
    identity_epochs: Option<BTreeMap<IdentityBoundary, u64>>,
}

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
        Self {
            viewer,
            purpose,
            epoch,
            next_handle: 1,
            objects: BTreeMap::new(),
            handles: BTreeMap::new(),
            seen: BTreeSet::new(),
            next_lineage: 1,
            lineages: BTreeMap::new(),
            identity_epochs: None,
        }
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
        self.seen.insert(object);
        if let Some(handle) = self.objects.get(&object) {
            return *handle;
        }
        let handle = self.next_handle;
        self.next_handle = self
            .next_handle
            .checked_add(1)
            .expect("viewer handle space");
        self.objects.insert(object, handle);
        self.handles.insert(handle, object);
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
        if let Some(lineage) = self.lineages.get(&u64::from(object.slot)) {
            return *lineage;
        }
        let lineage = self.next_lineage;
        self.next_lineage = self
            .next_lineage
            .checked_add(1)
            .expect("viewer lineage space");
        self.lineages.insert(u64::from(object.slot), lineage);
        lineage
    }

    #[must_use]
    pub fn resolve(&self, handle: u64) -> Option<ObjectId> {
        self.handles.get(&handle).copied()
    }

    /// Returns the handle already issued for an object in this epoch.
    #[must_use]
    pub fn issued_handle(&self, object: ObjectId) -> Option<u64> {
        self.objects.get(&object).copied()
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
            let slot = u64::from(object.slot);
            if self.lineages.get(&slot).is_some_and(|old| *old != lineage) {
                return None;
            }
            self.lineages.insert(slot, lineage);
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
        self.seen.clear();
    }

    pub fn finish_projection(&mut self) {
        let seen = &self.seen;
        self.objects.retain(|object, handle| {
            if seen.contains(object) {
                true
            } else {
                self.handles.remove(handle);
                false
            }
        });
        // Lineages are observable correlations too. Once an object disappears,
        // a later card in the same private arena slot must not recover its link.
        // Both maps are ordered by slot (ObjectId orders slot before generation).
        // Merge their keys rather than allocating a temporary set per projection.
        let mut visible = self.objects.keys().peekable();
        self.lineages.retain(|slot, _| {
            while visible
                .peek()
                .is_some_and(|object| u64::from(object.slot) < *slot)
            {
                visible.next();
            }
            visible
                .peek()
                .is_some_and(|object| u64::from(object.slot) == *slot)
        });
        self.seen.clear();
    }

    /// Invalidates all handles and starts the next connection epoch.
    ///
    /// # Panics
    ///
    /// Panics only after exhausting the positive `u64` epoch space.
    pub fn rotate(&mut self) {
        self.epoch = self.epoch.checked_add(1).expect("projection epoch space");
        self.objects.clear();
        self.handles.clear();
        self.lineages.clear();
        self.seen.clear();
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
            expected.objects.retain(|object, handle| {
                if expected.seen.contains(object) {
                    true
                } else {
                    expected.handles.remove(handle);
                    false
                }
            });
            let slots: std::collections::BTreeSet<_> = expected
                .objects
                .keys()
                .map(|object| u64::from(object.slot))
                .collect();
            expected.lineages.retain(|slot, _| slots.contains(slot));
            expected.seen.clear();
            projection.finish_projection();
            assert_eq!(projection, expected, "visibility mask {mask}");
        }
    }
}
