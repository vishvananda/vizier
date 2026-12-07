//! Conditional modal permission is evaluated during casting, before costs.
use super::MagicEngine;
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::PlayerId;

impl MagicEngine {
    pub(super) fn controls_commander(&self, player: PlayerId) -> bool {
        self.state.active_objects().any(|(id, object)| {
            matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
                && self
                    .state
                    .active_instance()
                    .regions
                    .get(object.location.region)
                    .is_some_and(|region| region.kind == ZoneKind::Battlefield)
                && self.controller(id) == Some(player)
                && !crate::state::commander::commanders(&self.state, id).is_empty()
        })
    }

    pub(super) fn casting_mode_maximum(
        &self,
        choice: &vizier_content_magic::ModeChoiceDefinition,
        player: PlayerId,
    ) -> u32 {
        if choice.commander_both && !self.controls_commander(player) {
            1
        } else {
            u32::from(choice.maximum)
        }
    }
}
