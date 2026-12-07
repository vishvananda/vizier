//! Identity families shared by every game module.
//!
//! Dense identities index arenas that never free a slot; entity identities
//! carry a generation so a stale reference is rejected after its slot is
//! reused. Scalar identities are stable tags or counters with one domain each.

use vizier_core::{DenseId, EntityId};

macro_rules! dense_id {
    ($key:ident, $id:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $key {}
        pub type $id = DenseId<$key>;
    };
}

macro_rules! entity_id {
    ($key:ident, $id:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $key {}
        pub type $id = EntityId<$key>;
    };
}

macro_rules! scalar_id {
    ($name:ident, $inner:ty) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub $inner);
    };
}

dense_id!(GameInstanceKey, GameInstanceId);
dense_id!(CardComponentKey, CardComponentId);
dense_id!(OwnerBindingKey, OwnerBindingId);
dense_id!(RegionKey, RegionId);
dense_id!(LastKnownKey, LastKnownId);
dense_id!(RecordKey, RecordId);

entity_id!(FlowKey, FlowId);
entity_id!(RegionContainerKey, RegionContainerId);
entity_id!(EffectKey, EffectId);
entity_id!(RelationKey, RelationId);

scalar_id!(AbilityInstanceId, u64);
scalar_id!(ActionOccurrenceId, u64);
scalar_id!(CostComponentId, u32);
scalar_id!(ContinuationId, u64);
scalar_id!(CounterKindId, u32);
scalar_id!(DesignationKindId, u32);
scalar_id!(DesignationOccurrenceId, u64);
scalar_id!(EffectKindId, u32);
scalar_id!(EffectDependencyId, u32);
scalar_id!(FormatRuleId, u32);
scalar_id!(KnowledgeGrantId, u64);
scalar_id!(ModeId, u32);
scalar_id!(ObjectLineageId, u64);
scalar_id!(OwnerBindingKindId, u32);
scalar_id!(PredicateId, u32);
scalar_id!(RecordSchemaId, u32);
scalar_id!(ReplacementClassId, u32);
scalar_id!(RuleTag, u32);
scalar_id!(TargetOccurrenceId, u64);
scalar_id!(TargetSpecId, u32);
scalar_id!(SeatId, u32);
scalar_id!(SelectorId, u32);
scalar_id!(TeamId, u32);
scalar_id!(Timestamp, u64);
scalar_id!(TransactionId, u64);
scalar_id!(TriggerId, u64);
scalar_id!(TurnId, u64);
scalar_id!(VariableId, u32);
