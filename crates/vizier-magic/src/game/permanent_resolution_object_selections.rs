//! Commit the entry plan with its prior object selections through one reducer.
use super::EntryExileResolution;
use crate::game::{MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{AttackingEntry, MagicEventKind};
use vizier_core::ObjectId;
impl EntryExileResolution {
    pub(super) fn commit(
        self,
        engine: &mut MagicEngine,
        meta: MagicCommandMeta,
        object: ObjectId,
        successor: ObjectId,
        mutations: Vec<MagicEventKind>,
        attacking: Option<AttackingEntry>,
    ) -> MagicOutcome {
        crate::game::resolution_evaluation::devour::sacrifices::commit(
            engine,
            meta,
            crate::game::resolution_evaluation::devour::sacrifices::Entry {
                object,
                successor,
                mutations,
                attacking,
                sacrifices: self.sacrificed,
                reveals: self.revealed,
            },
        )
    }
}
