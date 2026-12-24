//! Magic's vocabulary for the kernel's atomic creation batch planner.
use super::{
    CopyEntry, CounterBag, EngineFault, MagicEngine, MagicEventKind, ObjectReference, PlayerId,
    TokenDefId, create_token,
};
pub(super) struct Hooks<'a> {
    pub engine: &'a MagicEngine,
    pub source: &'a ObjectReference,
    pub controller: PlayerId,
    pub definition: TokenDefId,
    pub(super) entry: Option<&'a CopyEntry>,
    pub(super) own_counters: &'a CounterBag,
}
impl vizier_engine::creation_batch::CreationBatchHooks for Hooks<'_> {
    type Identity = vizier_core::ObjectId;
    type Event = MagicEventKind;
    type Error = EngineFault;
    fn identities(&self, total: usize) -> Result<Vec<Self::Identity>, EngineFault> {
        self.engine
            .state
            .objects()
            .next_ids_with_limit(total, super::super::MAXIMUM_LIVE_ARENA_ENTRIES)
            .map_err(|_| EngineFault::Arena)
    }
    fn create(&self, identity: Self::Identity) -> Result<MagicEventKind, EngineFault> {
        Ok(create_token(
            self.engine,
            identity,
            self.source,
            self.controller,
            self.definition,
            self.entry,
            self.own_counters,
        ))
    }
    fn capacity_error(&self) -> EngineFault {
        EngineFault::Arena
    }
}
