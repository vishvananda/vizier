//! Derived caches share the owning runtime's lifetime, outside committed state.

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct GameIndexes {
    pub(super) object_markers: super::object_marker_index::ObjectMarkerIndexCache,
    pub(super) characteristics: super::CharacteristicEffectIndexCache,
    pub(super) conditional_durations: super::ConditionalDurationEffectIndexCache,
    pub(super) proposals: super::ProposalEffectIndexCache,
    pub(super) static_sources: super::StaticContributionSourceIndexCache,
}

#[cfg(test)]
impl GameIndexes {
    pub(super) fn populated(&self) -> [bool; 4] {
        [
            self.characteristics.is_populated(),
            self.conditional_durations.is_populated(),
            self.proposals.is_populated(),
            self.static_sources.is_populated(),
        ]
    }
}
