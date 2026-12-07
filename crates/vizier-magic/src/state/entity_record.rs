use super::{
    CardComponentId, EffectId, EventSeq, FlowId, GameInstanceId, Hash256, ObjectId, OwnerBindingId,
    PlayerId, RecordId, RegionId, RelationId, RuleTag, TeamId, TypedValue,
};

pub type ExtensionRecord = vizier_engine::record::ExtensionRecord<
    RecordId,
    GameInstanceId,
    super::RecordSchemaId,
    RecordOwner,
    RecordValue,
    EventSeq,
>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordOwner {
    Game(GameInstanceId),
    Flow {
        game: GameInstanceId,
        flow: FlowId,
    },
    Player {
        game: GameInstanceId,
        player: PlayerId,
    },
    Team {
        game: GameInstanceId,
        team: TeamId,
    },
    Region {
        game: GameInstanceId,
        region: RegionId,
    },
    RegionContainer {
        game: GameInstanceId,
        region: RegionId,
        container: super::RegionContainerId,
    },
    Component(CardComponentId),
    OwnerBinding(OwnerBindingId),
    Object(ObjectId),
    Effect(EffectId),
    Relation(RelationId),
}

pub type RecordStatus = vizier_engine::record::RecordStatus<EventSeq>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordSchema {
    pub id: super::RecordSchemaId,
    pub version: u32,
    pub extension_hash: Hash256,
    pub content_hash: Hash256,
    pub allowed_owners: Vec<RecordOwnerKind>,
    pub fields: Vec<RecordFieldSchema>,
    pub retention: RecordRetention,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RecordOwnerKind {
    Game,
    Flow,
    Player,
    Team,
    Region,
    RegionContainer,
    Component,
    OwnerBinding,
    Object,
    Effect,
    Relation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordFieldSchema {
    pub tag: u32,
    pub kind: RecordFieldKind,
    pub required: bool,
    pub default: Option<RecordValue>,
    pub visibility: RecordVisibility,
    pub canonical: bool,
    pub migration: RecordMigration,
    pub read_capability: RuleTag,
    pub write_capability: RuleTag,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordFieldKind {
    Scalar(RecordScalarType),
    List {
        element: RecordScalarType,
        min_items: u32,
        max_items: u32,
        unique: bool,
    },
    Record {
        schema: super::RecordSchemaId,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordScalarType {
    Boolean,
    Integer,
    Player,
    Object,
    Component,
    CardDefinition { upper_bound: u32 },
    CardName { upper_bound: u32 },
    Color,
    Rule { upper_bound: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordValue {
    Scalar(TypedValue),
    List(Vec<TypedValue>),
    Record(RecordId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordVisibility {
    Public,
    Owner,
    Controller,
    Private,
    RuleDefined(RuleTag),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordMigration {
    RejectMissing,
    UseDefault,
    Handler(RuleTag),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordRetention {
    OwnerLifetime,
    TombstoneWithOwner,
    FollowObjectZoneChange,
}
