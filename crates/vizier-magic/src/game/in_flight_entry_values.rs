use vizier_core::{CanonicalEncode, CanonicalHasher, ObjectId, PlayerId};

use super::{
    EngineFault, InFlightAction, InFlightStage, InFlightSubject, MagicCommandMeta, MagicState,
};
use crate::state::{CopyState, DesignationState, TypedValue};

/// Prepared entry facts and the selected prefix of its value declarations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryValueProgress {
    pub chosen: Vec<Option<TypedValue>>,
    pub copy: Option<CopyState>,
    pub designations: Vec<DesignationState>,
    /// Sources in the order their copy replacements were applied. A single
    /// copy can be reconstructed directly from its final source.
    pub copy_sources: Vec<ObjectId>,
}

impl CanonicalEncode for EntryValueProgress {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.u64(self.chosen.len().try_into().expect("entry choice count"));
        for chosen in &self.chosen {
            hash.bool(chosen.is_some());
            if let Some(chosen) = chosen {
                hash.value(chosen);
            }
        }
        hash.bool(self.copy.is_some());
        if let Some(copy) = &self.copy {
            hash.value(copy);
        }
        hash.u64(
            self.designations
                .len()
                .try_into()
                .expect("entry designation count"),
        );
        for designation in &self.designations {
            hash.value(designation);
        }
        if !self.copy_sources.is_empty() {
            hash.tag(1);
            hash.u64(self.copy_sources.len().try_into().expect("copy sources"));
            for source in &self.copy_sources {
                hash.value(source);
            }
        }
    }
}

impl InFlightAction {
    pub(crate) fn for_entry_values(
        state: &MagicState,
        meta: MagicCommandMeta,
        object: ObjectId,
        player: PlayerId,
        progress: EntryValueProgress,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            player,
            InFlightSubject::ResolutionSpell(object),
            InFlightStage::EntryValues(Box::new(progress)),
        )
    }

    pub(crate) fn for_land_entry_values(
        state: &MagicState,
        meta: MagicCommandMeta,
        player: vizier_core::PlayerId,
        object: ObjectId,
        face: Option<vizier_content_magic::FaceDefId>,
    ) -> Result<Self, EngineFault> {
        let mut cursor = Self::new(
            state,
            meta,
            player,
            InFlightSubject::PlayLand(object),
            InFlightStage::EntryValues(Box::new(EntryValueProgress {
                chosen: Vec::new(),
                copy: None,
                designations: Vec::new(),
                copy_sources: Vec::new(),
            })),
        )?;
        cursor.cast_face = face;
        cursor.refresh_hash();
        Ok(cursor)
    }

    pub(crate) fn advance_entry_values(
        &mut self,
        chosen: Vec<Option<TypedValue>>,
    ) -> Result<(), EngineFault> {
        let InFlightStage::EntryValues(progress) = &mut self.stage else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        if chosen.len() <= progress.chosen.len()
            || chosen.len() >= 16
            || !chosen.starts_with(&progress.chosen)
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        progress.chosen = chosen;
        self.decision = super::decision_id(self.base_transaction, self.stage.tag())?;
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }

    /// Take the state that a commit inside the entry choice left as the new
    /// fence of this cursor.
    pub(crate) fn rebase(&mut self, state: &MagicState) -> Result<(), EngineFault> {
        self.meta.base_revision = state.revision;
        self.base_event = state.next_event;
        self.base_transaction = state.next_transaction;
        self.base_event_chain_hash = state.event_chain_hash;
        self.base_state_hash = if super::fence_hashed() {
            super::cached_fence_hash(state).unwrap_or_else(|| state.canonical_hash())
        } else {
            vizier_core::Hash256::ZERO
        };
        self.rng_checkpoint = state.rng;
        self.decision = super::decision_id(self.base_transaction, self.stage.tag())?;
        self.decision_revision = state
            .revision
            .0
            .checked_add(1)
            .map(vizier_core::StateRevision)
            .ok_or(EngineFault::DecisionRevisionOverflow)?;
        self.refresh_hash();
        Ok(())
    }
}
