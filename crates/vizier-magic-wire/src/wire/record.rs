use vizier_core::{DenseId, EventSeq};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

use super::{
    WireError, bounded, decode_component_id, decode_entity, decode_game_id, decode_hash,
    decode_object_id, decode_owner_binding_id, decode_player, decode_record_id,
    decode_record_schema_id, decode_region_id, decode_rule_tag, decode_team_id, decode_typed,
    encode_component_id, encode_entity, encode_game_id, encode_hash, encode_object_id,
    encode_owner_binding_id, encode_player, encode_record_id, encode_record_schema_id,
    encode_region_id, encode_rule_tag, encode_team_id, encode_typed, required,
};
use crate::state::{
    ExtensionRecord, RecordFieldKind, RecordFieldSchema, RecordMigration, RecordOwner,
    RecordOwnerKind, RecordRetention, RecordScalarType, RecordSchema, RecordStatus, RecordValue,
    RecordVisibility,
};

pub(crate) fn encode_record_schema(value: &RecordSchema) -> wire::RecordSchema {
    let RecordSchema {
        id,
        version,
        extension_hash,
        content_hash,
        allowed_owners,
        fields,
        retention,
    } = value;
    wire::RecordSchema {
        id: Some(encode_record_schema_id(*id)),
        version: *version,
        extension_hash: Some(encode_hash(*extension_hash)),
        content_hash: Some(encode_hash(*content_hash)),
        allowed_owners: allowed_owners
            .iter()
            .copied()
            .map(encode_owner_kind)
            .collect(),
        fields: fields.iter().map(encode_field_schema).collect(),
        retention: encode_retention(*retention) as i32,
    }
}

pub(crate) fn decode_record_schema(value: wire::RecordSchema) -> Result<RecordSchema, WireError> {
    bounded(value.allowed_owners.len(), "record_schema.allowed_owners")?;
    bounded(value.fields.len(), "record_schema.fields")?;
    Ok(RecordSchema {
        id: decode_record_schema_id(value.id, "record_schema.id")?,
        version: value.version,
        extension_hash: decode_hash(
            required(value.extension_hash, "record_schema.extension_hash")?,
            "record_schema.extension_hash",
        )?,
        content_hash: decode_hash(
            required(value.content_hash, "record_schema.content_hash")?,
            "record_schema.content_hash",
        )?,
        allowed_owners: value
            .allowed_owners
            .into_iter()
            .map(decode_owner_kind)
            .collect::<Result<_, _>>()?,
        fields: value
            .fields
            .into_iter()
            .map(decode_field_schema)
            .collect::<Result<_, _>>()?,
        retention: decode_retention(value.retention)?,
    })
}

fn encode_field_schema(value: &RecordFieldSchema) -> wire::RecordFieldSchema {
    let RecordFieldSchema {
        tag,
        kind,
        required,
        default,
        visibility,
        canonical,
        migration,
        read_capability,
        write_capability,
    } = value;
    wire::RecordFieldSchema {
        tag: *tag,
        kind: Some(encode_field_kind(kind)),
        required: *required,
        default: default.as_ref().map(encode_record_value),
        visibility: Some(encode_visibility(*visibility)),
        canonical: *canonical,
        migration: Some(encode_migration(*migration)),
        read_capability: Some(encode_rule_tag(*read_capability)),
        write_capability: Some(encode_rule_tag(*write_capability)),
    }
}

fn decode_field_schema(value: wire::RecordFieldSchema) -> Result<RecordFieldSchema, WireError> {
    Ok(RecordFieldSchema {
        tag: value.tag,
        kind: decode_field_kind(required(value.kind, "record_field.kind")?)?,
        required: value.required,
        default: value.default.map(decode_record_value).transpose()?,
        visibility: decode_visibility(required(value.visibility, "record_field.visibility")?)?,
        canonical: value.canonical,
        migration: decode_migration(required(value.migration, "record_field.migration")?)?,
        read_capability: decode_rule_tag(value.read_capability, "record_field.read")?,
        write_capability: decode_rule_tag(value.write_capability, "record_field.write")?,
    })
}

fn encode_field_kind(value: &RecordFieldKind) -> wire::RecordFieldKind {
    use wire::record_field_kind::Kind;
    let kind = match value {
        RecordFieldKind::Scalar(value) => Kind::Scalar(encode_scalar_type(*value)),
        RecordFieldKind::List {
            element,
            min_items,
            max_items,
            unique,
        } => Kind::List(wire::RecordListType {
            element: Some(encode_scalar_type(*element)),
            min_items: *min_items,
            max_items: *max_items,
            unique: *unique,
        }),
        RecordFieldKind::Record { schema } => Kind::RecordSchema(encode_record_schema_id(*schema)),
    };
    wire::RecordFieldKind { kind: Some(kind) }
}

fn decode_field_kind(value: wire::RecordFieldKind) -> Result<RecordFieldKind, WireError> {
    use wire::record_field_kind::Kind;
    match required(value.kind, "record_field_kind.kind")? {
        Kind::Scalar(value) => decode_scalar_type(value).map(RecordFieldKind::Scalar),
        Kind::List(value) => Ok(RecordFieldKind::List {
            element: decode_scalar_type(required(value.element, "record_list.element")?)?,
            min_items: value.min_items,
            max_items: value.max_items,
            unique: value.unique,
        }),
        Kind::RecordSchema(schema) => Ok(RecordFieldKind::Record {
            schema: decode_record_schema_id(Some(schema), "record_field_kind.record_schema")?,
        }),
    }
}

fn encode_scalar_type(value: RecordScalarType) -> wire::RecordScalarType {
    let (kind, semantic_upper_bound) = match value {
        RecordScalarType::Boolean => (wire::RecordScalarKind::Boolean, None),
        RecordScalarType::Integer => (wire::RecordScalarKind::Integer, None),
        RecordScalarType::Player => (wire::RecordScalarKind::Player, None),
        RecordScalarType::Object => (wire::RecordScalarKind::Object, None),
        RecordScalarType::Component => (wire::RecordScalarKind::Component, None),
        RecordScalarType::CardDefinition { upper_bound } => {
            (wire::RecordScalarKind::CardDefinition, Some(upper_bound))
        }
        RecordScalarType::CardName { upper_bound } => {
            (wire::RecordScalarKind::CardName, Some(upper_bound))
        }
        RecordScalarType::Color => (wire::RecordScalarKind::Color, None),
        RecordScalarType::Rule { upper_bound } => (wire::RecordScalarKind::Rule, Some(upper_bound)),
    };
    wire::RecordScalarType {
        kind: kind as i32,
        semantic_upper_bound,
    }
}

fn decode_scalar_type(value: wire::RecordScalarType) -> Result<RecordScalarType, WireError> {
    let kind = wire::RecordScalarKind::try_from(value.kind)
        .map_err(|_| WireError::new(super::WireErrorKind::UnknownEnum, "record_scalar.kind"))?;
    match (kind, value.semantic_upper_bound) {
        (wire::RecordScalarKind::Boolean, None) => Ok(RecordScalarType::Boolean),
        (wire::RecordScalarKind::Integer, None) => Ok(RecordScalarType::Integer),
        (wire::RecordScalarKind::Player, None) => Ok(RecordScalarType::Player),
        (wire::RecordScalarKind::Object, None) => Ok(RecordScalarType::Object),
        (wire::RecordScalarKind::Component, None) => Ok(RecordScalarType::Component),
        (wire::RecordScalarKind::CardDefinition, Some(upper_bound)) => {
            Ok(RecordScalarType::CardDefinition { upper_bound })
        }
        (wire::RecordScalarKind::CardName, Some(upper_bound)) => {
            Ok(RecordScalarType::CardName { upper_bound })
        }
        (wire::RecordScalarKind::Color, None) => Ok(RecordScalarType::Color),
        (wire::RecordScalarKind::Rule, Some(upper_bound)) => {
            Ok(RecordScalarType::Rule { upper_bound })
        }
        _ => Err(WireError::new(
            super::WireErrorKind::UnknownTag,
            "record_scalar.kind",
        )),
    }
}

pub(crate) fn encode_record(value: &ExtensionRecord) -> wire::ExtensionRecord {
    let ExtensionRecord {
        id,
        game,
        schema,
        owner,
        fields,
        status,
    } = value;
    wire::ExtensionRecord {
        id: Some(encode_record_id(*id)),
        game: Some(encode_game_id(*game)),
        schema: Some(encode_record_schema_id(*schema)),
        owner: Some(encode_record_owner(*owner)),
        fields: fields
            .iter()
            .map(|value| wire::RecordFieldValue {
                value: value.as_ref().map(encode_record_value),
            })
            .collect(),
        status: Some(encode_status(*status)),
    }
}

pub(crate) fn decode_record(value: wire::ExtensionRecord) -> Result<ExtensionRecord, WireError> {
    bounded(value.fields.len(), "record.fields")?;
    Ok(ExtensionRecord {
        id: decode_record_id(value.id, "record.id")?,
        game: decode_game_id(value.game, "game")?,
        schema: decode_record_schema_id(value.schema, "record.schema")?,
        owner: decode_record_owner(required(value.owner, "record.owner")?)?,
        fields: value
            .fields
            .into_iter()
            .map(|field| field.value.map(decode_record_value).transpose())
            .collect::<Result<_, _>>()?,
        status: decode_status(required(value.status, "record.status")?)?,
    })
}

fn encode_record_value(value: &RecordValue) -> wire::RecordValue {
    use wire::record_value::Kind;
    let kind = match value {
        RecordValue::Scalar(value) => Kind::Scalar(encode_typed(value)),
        RecordValue::List(values) => Kind::List(wire::RecordValueList {
            values: values.iter().map(encode_typed).collect(),
        }),
        RecordValue::Record(record) => Kind::Record(encode_record_id(*record)),
    };
    wire::RecordValue { kind: Some(kind) }
}

fn decode_record_value(value: wire::RecordValue) -> Result<RecordValue, WireError> {
    use wire::record_value::Kind;
    match required(value.kind, "record_value.kind")? {
        Kind::Scalar(value) => decode_typed(value).map(RecordValue::Scalar),
        Kind::List(value) => {
            bounded(value.values.len(), "record_value.list")?;
            value
                .values
                .into_iter()
                .map(decode_typed)
                .collect::<Result<_, _>>()
                .map(RecordValue::List)
        }
        Kind::Record(record) => Ok(RecordValue::Record(DenseId::from_index(record.value))),
    }
}

fn encode_record_owner(value: RecordOwner) -> wire::RecordOwner {
    use wire::record_owner::Kind;
    let kind = match value {
        RecordOwner::Game(game) => Kind::Game(encode_game_id(game)),
        RecordOwner::Flow { game, flow } => Kind::Flow(wire::FlowAddress {
            game: Some(encode_game_id(game)),
            flow: Some(encode_entity(flow)),
        }),
        RecordOwner::Player { game, player } => Kind::Player(wire::PlayerAddress {
            game: Some(encode_game_id(game)),
            player: Some(encode_player(player)),
        }),
        RecordOwner::Team { game, team } => Kind::Team(wire::TeamAddress {
            game: Some(encode_game_id(game)),
            team: Some(encode_team_id(team)),
        }),
        RecordOwner::Region { game, region } => Kind::Region(wire::RegionAddress {
            game: Some(encode_game_id(game)),
            region: Some(encode_region_id(region)),
        }),
        RecordOwner::RegionContainer {
            game,
            region,
            container,
        } => Kind::RegionContainer(wire::RegionContainerAddress {
            game: Some(encode_game_id(game)),
            region: Some(encode_region_id(region)),
            container: Some(encode_entity(container)),
        }),
        RecordOwner::Component(component) => Kind::Component(encode_component_id(component)),
        RecordOwner::OwnerBinding(binding) => Kind::OwnerBinding(encode_owner_binding_id(binding)),
        RecordOwner::Object(object) => Kind::Object(encode_object_id(object)),
        RecordOwner::Effect(effect) => Kind::Effect(encode_entity(effect)),
        RecordOwner::Relation(relation) => Kind::Relation(encode_entity(relation)),
    };
    wire::RecordOwner { kind: Some(kind) }
}

fn decode_record_owner(value: wire::RecordOwner) -> Result<RecordOwner, WireError> {
    use wire::record_owner::Kind;
    match required(value.kind, "record_owner.kind")? {
        Kind::Game(game) => Ok(RecordOwner::Game(decode_game_id(
            Some(game),
            "record_owner.game",
        )?)),
        Kind::Flow(value) => Ok(RecordOwner::Flow {
            game: decode_game_id(value.game, "game")?,
            flow: decode_entity(required(value.flow, "record_owner.flow")?)?,
        }),
        Kind::Player(value) => Ok(RecordOwner::Player {
            game: decode_game_id(value.game, "game")?,
            player: decode_player(required(value.player, "record_owner.player")?),
        }),
        Kind::Team(value) => Ok(RecordOwner::Team {
            game: decode_game_id(value.game, "game")?,
            team: decode_team_id(value.team, "record_owner.team")?,
        }),
        Kind::Region(value) => Ok(RecordOwner::Region {
            game: decode_game_id(value.game, "game")?,
            region: decode_region_id(value.region, "record_owner.region")?,
        }),
        Kind::RegionContainer(value) => Ok(RecordOwner::RegionContainer {
            game: decode_game_id(value.game, "game")?,
            region: decode_region_id(value.region, "record_owner.region")?,
            container: decode_entity(required(value.container, "record_owner.container")?)?,
        }),
        Kind::Component(value) => Ok(RecordOwner::Component(decode_component_id(
            Some(value),
            "record_owner.component",
        )?)),
        Kind::OwnerBinding(value) => Ok(RecordOwner::OwnerBinding(decode_owner_binding_id(
            Some(value),
            "record_owner.owner_binding",
        )?)),
        Kind::Object(value) => decode_object_id(value).map(RecordOwner::Object),
        Kind::Effect(value) => decode_entity(value).map(RecordOwner::Effect),
        Kind::Relation(value) => decode_entity(value).map(RecordOwner::Relation),
    }
}

fn encode_status(value: RecordStatus) -> wire::RecordStatus {
    use wire::record_status::Kind;
    let kind = match value {
        RecordStatus::Live => Kind::Live(wire::Empty {}),
        RecordStatus::Tombstone { removed_at } => Kind::Tombstone(core::EventSeq {
            value: removed_at.0,
        }),
    };
    wire::RecordStatus { kind: Some(kind) }
}

fn decode_status(value: wire::RecordStatus) -> Result<RecordStatus, WireError> {
    use wire::record_status::Kind;
    match required(value.kind, "record_status.kind")? {
        Kind::Live(_) => Ok(RecordStatus::Live),
        Kind::Tombstone(event) => Ok(RecordStatus::Tombstone {
            removed_at: EventSeq(event.value),
        }),
    }
}

fn encode_visibility(value: RecordVisibility) -> wire::RecordVisibility {
    use wire::record_visibility::Kind;
    let kind = match value {
        RecordVisibility::Public => Kind::Public(wire::Empty {}),
        RecordVisibility::Owner => Kind::Owner(wire::Empty {}),
        RecordVisibility::Controller => Kind::Controller(wire::Empty {}),
        RecordVisibility::Private => Kind::Private(wire::Empty {}),
        RecordVisibility::RuleDefined(rule) => Kind::RuleDefined(encode_rule_tag(rule)),
    };
    wire::RecordVisibility { kind: Some(kind) }
}

fn decode_visibility(value: wire::RecordVisibility) -> Result<RecordVisibility, WireError> {
    use wire::record_visibility::Kind;
    match required(value.kind, "record_visibility.kind")? {
        Kind::Public(_) => Ok(RecordVisibility::Public),
        Kind::Owner(_) => Ok(RecordVisibility::Owner),
        Kind::Controller(_) => Ok(RecordVisibility::Controller),
        Kind::Private(_) => Ok(RecordVisibility::Private),
        Kind::RuleDefined(rule) => Ok(RecordVisibility::RuleDefined(decode_rule_tag(
            Some(rule),
            "record_visibility.rule_defined",
        )?)),
    }
}

fn encode_migration(value: RecordMigration) -> wire::RecordMigration {
    use wire::record_migration::Kind;
    let kind = match value {
        RecordMigration::RejectMissing => Kind::RejectMissing(wire::Empty {}),
        RecordMigration::UseDefault => Kind::UseDefault(wire::Empty {}),
        RecordMigration::Handler(rule) => Kind::Handler(encode_rule_tag(rule)),
    };
    wire::RecordMigration { kind: Some(kind) }
}

fn decode_migration(value: wire::RecordMigration) -> Result<RecordMigration, WireError> {
    use wire::record_migration::Kind;
    match required(value.kind, "record_migration.kind")? {
        Kind::RejectMissing(_) => Ok(RecordMigration::RejectMissing),
        Kind::UseDefault(_) => Ok(RecordMigration::UseDefault),
        Kind::Handler(rule) => Ok(RecordMigration::Handler(decode_rule_tag(
            Some(rule),
            "record_migration.handler",
        )?)),
    }
}

fn encode_retention(value: RecordRetention) -> wire::RecordRetention {
    match value {
        RecordRetention::OwnerLifetime => wire::RecordRetention::OwnerLifetime,
        RecordRetention::TombstoneWithOwner => wire::RecordRetention::TombstoneWithOwner,
        RecordRetention::FollowObjectZoneChange => wire::RecordRetention::FollowObjectZoneChange,
    }
}

fn decode_retention(value: i32) -> Result<RecordRetention, WireError> {
    match wire::RecordRetention::try_from(value)
        .map_err(|_| WireError::new(super::WireErrorKind::UnknownEnum, "record_schema.retention"))?
    {
        wire::RecordRetention::OwnerLifetime => Ok(RecordRetention::OwnerLifetime),
        wire::RecordRetention::TombstoneWithOwner => Ok(RecordRetention::TombstoneWithOwner),
        wire::RecordRetention::FollowObjectZoneChange => {
            Ok(RecordRetention::FollowObjectZoneChange)
        }
        wire::RecordRetention::Unspecified => Err(WireError::new(
            super::WireErrorKind::UnknownEnum,
            "record_schema.retention",
        )),
    }
}

fn encode_owner_kind(value: RecordOwnerKind) -> i32 {
    match value {
        RecordOwnerKind::Game => wire::RecordOwnerKind::Game as i32,
        RecordOwnerKind::Flow => wire::RecordOwnerKind::Flow as i32,
        RecordOwnerKind::Player => wire::RecordOwnerKind::Player as i32,
        RecordOwnerKind::Team => wire::RecordOwnerKind::Team as i32,
        RecordOwnerKind::Region => wire::RecordOwnerKind::Region as i32,
        RecordOwnerKind::RegionContainer => wire::RecordOwnerKind::RegionContainer as i32,
        RecordOwnerKind::Component => wire::RecordOwnerKind::Component as i32,
        RecordOwnerKind::OwnerBinding => wire::RecordOwnerKind::OwnerBinding as i32,
        RecordOwnerKind::Object => wire::RecordOwnerKind::Object as i32,
        RecordOwnerKind::Effect => wire::RecordOwnerKind::Effect as i32,
        RecordOwnerKind::Relation => wire::RecordOwnerKind::Relation as i32,
    }
}

fn decode_owner_kind(value: i32) -> Result<RecordOwnerKind, WireError> {
    match wire::RecordOwnerKind::try_from(value).map_err(|_| {
        WireError::new(
            super::WireErrorKind::UnknownEnum,
            "record_schema.owner_kind",
        )
    })? {
        wire::RecordOwnerKind::Game => Ok(RecordOwnerKind::Game),
        wire::RecordOwnerKind::Flow => Ok(RecordOwnerKind::Flow),
        wire::RecordOwnerKind::Player => Ok(RecordOwnerKind::Player),
        wire::RecordOwnerKind::Team => Ok(RecordOwnerKind::Team),
        wire::RecordOwnerKind::Region => Ok(RecordOwnerKind::Region),
        wire::RecordOwnerKind::RegionContainer => Ok(RecordOwnerKind::RegionContainer),
        wire::RecordOwnerKind::Component => Ok(RecordOwnerKind::Component),
        wire::RecordOwnerKind::OwnerBinding => Ok(RecordOwnerKind::OwnerBinding),
        wire::RecordOwnerKind::Object => Ok(RecordOwnerKind::Object),
        wire::RecordOwnerKind::Effect => Ok(RecordOwnerKind::Effect),
        wire::RecordOwnerKind::Relation => Ok(RecordOwnerKind::Relation),
        wire::RecordOwnerKind::Unspecified => Err(WireError::new(
            super::WireErrorKind::UnknownEnum,
            "record_schema.owner_kind",
        )),
    }
}

#[cfg(test)]
mod tests {
    use vizier_core::{DenseId, EntityId, EventSeq, ObjectId, PlayerId};

    use super::{decode_record, encode_record};
    use crate::state::{
        EffectId, ExtensionRecord, GameInstanceId, RecordId, RecordOwner, RecordSchemaId,
        RecordStatus, RegionContainerId, RelationId, TeamId,
    };

    #[test]
    fn every_record_owner_round_trips() {
        let game = GameInstanceId::from_index(1);
        let owners = [
            RecordOwner::Game(game),
            RecordOwner::Flow {
                game,
                flow: EntityId::from_parts(1, 2),
            },
            RecordOwner::Player {
                game,
                player: PlayerId(3),
            },
            RecordOwner::Team {
                game,
                team: TeamId(4),
            },
            RecordOwner::Region {
                game,
                region: DenseId::from_index(5),
            },
            RecordOwner::RegionContainer {
                game,
                region: DenseId::from_index(5),
                container: RegionContainerId::from_parts(6, 7),
            },
            RecordOwner::Component(DenseId::from_index(8)),
            RecordOwner::OwnerBinding(DenseId::from_index(9)),
            RecordOwner::Object(ObjectId::try_from_parts(10, 11).expect("object")),
            RecordOwner::Effect(EffectId::from_parts(12, 13)),
            RecordOwner::Relation(RelationId::from_parts(14, 15)),
        ];
        for (index, owner) in owners.into_iter().enumerate() {
            let record = ExtensionRecord {
                id: RecordId::from_index(u32::try_from(index).expect("record index")),
                game,
                schema: RecordSchemaId(1),
                owner,
                fields: Vec::new(),
                status: RecordStatus::Tombstone {
                    removed_at: EventSeq(1),
                },
            };
            assert_eq!(
                decode_record(encode_record(&record)).expect("record"),
                record
            );
        }
    }
}
