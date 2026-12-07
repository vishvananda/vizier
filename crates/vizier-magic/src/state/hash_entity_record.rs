use super::{
    DesignationState, ExtensionRecord, RecordFieldKind, RecordMigration, RecordOwner,
    RecordOwnerKind, RecordRetention, RecordScalarType, RecordSchema, RecordStatus, RecordValue,
    RecordVisibility, hash_duration, hash_entity_id, hash_object_id, hash_rules_source,
    hash_typed_value, hash_typed_values,
};
use crate::state::hash_key::{SequenceClass, StateHasher};

pub(in crate::state) fn hash_record<H: StateHasher>(hash: &mut H, value: &ExtensionRecord) {
    hash.u32(value.id.index());
    hash.u32(value.game.index());
    hash.u32(value.schema.0);
    match value.owner {
        RecordOwner::Game(game) => {
            hash.tag(1);
            hash.u32(game.index());
        }
        RecordOwner::Flow { game, flow } => {
            hash.tag(2);
            hash.u32(game.index());
            hash_entity_id(hash, flow.slot, flow.generation);
        }
        RecordOwner::Player { game, player } => {
            hash.tag(3);
            hash.u32(game.index());
            hash.u32(player.0);
        }
        RecordOwner::Team { game, team } => {
            hash.tag(4);
            hash.u32(game.index());
            hash.u32(team.0);
        }
        RecordOwner::Region { game, region } => {
            hash.tag(5);
            hash.u32(game.index());
            hash.u32(region.index());
        }
        RecordOwner::RegionContainer {
            game,
            region,
            container,
        } => {
            hash.tag(6);
            hash.u32(game.index());
            hash.u32(region.index());
            hash_entity_id(hash, container.slot, container.generation);
        }
        RecordOwner::Component(component) => {
            hash.tag(7);
            hash.component(component);
        }
        RecordOwner::OwnerBinding(binding) => {
            hash.tag(8);
            hash.u32(binding.index());
        }
        RecordOwner::Object(object) => {
            hash.tag(9);
            hash_object_id(hash, object);
        }
        RecordOwner::Effect(effect) => {
            hash.tag(10);
            hash.effect(effect);
        }
        RecordOwner::Relation(relation) => {
            hash.tag(11);
            hash.relation(relation);
        }
    }
    hash.u64(value.fields.len().try_into().expect("record field count"));
    for field in &value.fields {
        match field {
            Some(value) => {
                hash.tag(1);
                hash_record_value(hash, value);
            }
            None => hash.tag(0),
        }
    }
    match value.status {
        RecordStatus::Live => hash.tag(1),
        RecordStatus::Tombstone { removed_at } => {
            hash.tag(2);
            hash.event(removed_at);
        }
    }
}

pub(in crate::state) fn hash_record_schema<H: StateHasher>(hash: &mut H, value: &RecordSchema) {
    hash.u32(value.id.0);
    hash.u32(value.version);
    hash.hash(value.extension_hash);
    hash.hash(value.content_hash);
    hash.u64(
        value
            .allowed_owners
            .len()
            .try_into()
            .expect("owner kind count"),
    );
    for owner in &value.allowed_owners {
        hash.tag(record_owner_kind_tag(*owner));
    }
    hash.u64(value.fields.len().try_into().expect("schema field count"));
    for field in &value.fields {
        hash.u32(field.tag);
        hash_record_field_kind(hash, &field.kind);
        hash.bool(field.required);
        match &field.default {
            Some(value) => {
                hash.tag(1);
                hash_record_value(hash, value);
            }
            None => hash.tag(0),
        }
        match field.visibility {
            RecordVisibility::Public => hash.tag(1),
            RecordVisibility::Owner => hash.tag(2),
            RecordVisibility::Controller => hash.tag(3),
            RecordVisibility::Private => hash.tag(4),
            RecordVisibility::RuleDefined(rule) => {
                hash.tag(5);
                hash.u32(rule.0);
            }
        }
        hash.bool(field.canonical);
        match field.migration {
            RecordMigration::RejectMissing => hash.tag(1),
            RecordMigration::UseDefault => hash.tag(2),
            RecordMigration::Handler(rule) => {
                hash.tag(3);
                hash.u32(rule.0);
            }
        }
        hash.u32(field.read_capability.0);
        hash.u32(field.write_capability.0);
    }
    hash.tag(match value.retention {
        RecordRetention::OwnerLifetime => 1,
        RecordRetention::TombstoneWithOwner => 2,
        RecordRetention::FollowObjectZoneChange => 3,
    });
}

pub(in crate::state) fn hash_record_field_kind<H: StateHasher>(
    hash: &mut H,
    value: &RecordFieldKind,
) {
    match value {
        RecordFieldKind::Scalar(value) => {
            hash.tag(1);
            hash_record_scalar_type(hash, *value);
        }
        RecordFieldKind::List {
            element,
            min_items,
            max_items,
            unique,
        } => {
            hash.tag(2);
            hash_record_scalar_type(hash, *element);
            hash.u32(*min_items);
            hash.u32(*max_items);
            hash.bool(*unique);
        }
        RecordFieldKind::Record { schema } => {
            hash.tag(3);
            hash.u32(schema.0);
        }
    }
}

pub(in crate::state) fn hash_record_scalar_type<H: StateHasher>(
    hash: &mut H,
    value: RecordScalarType,
) {
    match value {
        RecordScalarType::Boolean => hash.tag(1),
        RecordScalarType::Integer => hash.tag(2),
        RecordScalarType::Player => hash.tag(3),
        RecordScalarType::Object => hash.tag(4),
        RecordScalarType::Component => hash.tag(5),
        RecordScalarType::CardDefinition { upper_bound } => {
            hash.tag(6);
            hash.u32(upper_bound);
        }
        RecordScalarType::CardName { upper_bound } => {
            hash.tag(7);
            hash.u32(upper_bound);
        }
        RecordScalarType::Color => hash.tag(8),
        RecordScalarType::Rule { upper_bound } => {
            hash.tag(9);
            hash.u32(upper_bound);
        }
    }
}

pub(in crate::state) fn hash_record_value<H: StateHasher>(hash: &mut H, value: &RecordValue) {
    match value {
        RecordValue::Scalar(value) => {
            hash.tag(1);
            hash_typed_value(hash, value);
        }
        RecordValue::List(values) => {
            hash.tag(2);
            hash_typed_values(hash, values);
        }
        RecordValue::Record(record) => {
            hash.tag(3);
            hash.u32(record.index());
        }
    }
}

pub(in crate::state) const fn record_owner_kind_tag(value: RecordOwnerKind) -> u8 {
    match value {
        RecordOwnerKind::Game => 1,
        RecordOwnerKind::Flow => 2,
        RecordOwnerKind::Player => 3,
        RecordOwnerKind::Team => 4,
        RecordOwnerKind::Region => 5,
        RecordOwnerKind::RegionContainer => 6,
        RecordOwnerKind::Component => 7,
        RecordOwnerKind::OwnerBinding => 8,
        RecordOwnerKind::Object => 9,
        RecordOwnerKind::Effect => 10,
        RecordOwnerKind::Relation => 11,
    }
}

pub(in crate::state) fn hash_designations<H: StateHasher>(
    hash: &mut H,
    values: &[DesignationState],
) {
    hash.u64(values.len().try_into().expect("designation count"));
    for value in values {
        hash_designation(hash, value);
    }
}

pub(in crate::state) fn hash_designation<H: StateHasher>(hash: &mut H, value: &DesignationState) {
    hash.sequence(SequenceClass::Designation, value.id.0);
    hash.u32(value.kind.0);
    hash.u32(u32::from(value.slot));
    hash_typed_value(hash, &value.value);
    hash_rules_source(hash, &value.source);
    hash.provenance_timestamp(value.created_at);
    hash_duration(hash, &value.duration);
}
