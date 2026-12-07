use super::CardPack;

impl CardPack {
    pub(crate) fn has_limited_death_observers(&self) -> bool {
        self.core_types.limited_death_observers
    }
    pub(crate) fn tracks_attack_eligibility(&self) -> bool {
        self.core_types.tracks_attack_eligibility
    }

    pub(crate) fn tracks_control_acquisition(&self) -> bool {
        self.core_types.tracks_control_acquisition
    }
}
