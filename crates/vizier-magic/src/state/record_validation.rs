use vizier_core::PlayerId;

use super::{
    ComponentOwner, GameInstanceId, MagicState, ObjectReference, RecordFieldKind, RecordMigration,
    RecordOwner, RecordOwnerKind, RecordRetention, RecordScalarType, RecordSchema, RecordStatus,
    RecordValue, StateValidationError, TypedValue,
};

const MAX_SCHEMA_FIELDS: usize = 256;
const MAX_RECORD_LIST_ITEMS: u32 = 4_096;
const MAX_RECORD_AGGREGATE_ITEMS: usize = 65_536;

pub(super) fn validate_records(state: &MagicState) -> Result<(), StateValidationError> {
    for (id, schema) in state.record_schemas.iter() {
        if schema.id != *id {
            return Err(StateValidationError::InvalidRecordSchema);
        }
        validate_schema(state, schema)?;
    }
    for (id, record) in state.records().iter() {
        if record.id != id {
            return Err(StateValidationError::InvalidRecordValue);
        }
        let schema = state
            .record_schemas
            .get(&record.schema)
            .ok_or(StateValidationError::InvalidRecordSchema)?;
        let owner_kind = record_owner_kind(record.owner);
        if !schema.allowed_owners.contains(&owner_kind) {
            return Err(StateValidationError::InvalidRecordOwner);
        }
        if state.instances.record(record.game).is_none() {
            return Err(StateValidationError::InvalidRecordOwner);
        }
        match record.status {
            RecordStatus::Live
                if !valid_live_owner(state, record.owner)
                    || record_owner_game(state, record.owner) != Some(record.game) =>
            {
                return Err(StateValidationError::InvalidRecordOwner);
            }
            RecordStatus::Tombstone { removed_at } if removed_at > state.next_event => {
                return Err(StateValidationError::InvalidRecordValue);
            }
            RecordStatus::Live | RecordStatus::Tombstone { .. } => {}
        }
        validate_record_fields(state, record.game, schema, &record.fields)?;
    }
    Ok(())
}

fn validate_schema(state: &MagicState, schema: &RecordSchema) -> Result<(), StateValidationError> {
    if schema.version == 0
        || schema.extension_hash.0 == [0; 32]
        || schema.content_hash.0 == [0; 32]
        || !state
            .header
            .extension_hashes
            .contains(&schema.extension_hash)
        || schema.allowed_owners.is_empty()
        || !strictly_increasing(&schema.allowed_owners)
        || schema.fields.len() > MAX_SCHEMA_FIELDS
        || (schema.retention == RecordRetention::FollowObjectZoneChange
            && !schema.allowed_owners.contains(&RecordOwnerKind::Object))
    {
        return Err(StateValidationError::InvalidRecordSchema);
    }
    let mut previous_tag = None;
    for field in &schema.fields {
        if field.tag == 0
            || previous_tag.is_some_and(|previous| previous >= field.tag)
            || !field.canonical
            || matches!(field.migration, RecordMigration::UseDefault) && field.default.is_none()
        {
            return Err(StateValidationError::InvalidRecordSchema);
        }
        previous_tag = Some(field.tag);
        validate_field_kind(state, &field.kind)?;
        if let Some(default) = &field.default {
            validate_schema_default(&field.kind, default)?;
        }
    }
    Ok(())
}

fn validate_field_kind(
    state: &MagicState,
    kind: &RecordFieldKind,
) -> Result<(), StateValidationError> {
    match kind {
        RecordFieldKind::Scalar(value) => validate_scalar_type(*value),
        RecordFieldKind::List {
            element,
            min_items,
            max_items,
            ..
        } => {
            validate_scalar_type(*element)?;
            if min_items > max_items || *max_items == 0 || *max_items > MAX_RECORD_LIST_ITEMS {
                Err(StateValidationError::InvalidRecordSchema)
            } else {
                Ok(())
            }
        }
        RecordFieldKind::Record { schema } => {
            if state.record_schemas.contains_key(schema) {
                Ok(())
            } else {
                Err(StateValidationError::InvalidRecordSchema)
            }
        }
    }
}

fn validate_scalar_type(value: RecordScalarType) -> Result<(), StateValidationError> {
    let valid = match value {
        RecordScalarType::CardDefinition { upper_bound }
        | RecordScalarType::CardName { upper_bound }
        | RecordScalarType::Rule { upper_bound } => upper_bound > 0,
        RecordScalarType::Boolean
        | RecordScalarType::Integer
        | RecordScalarType::Player
        | RecordScalarType::Object
        | RecordScalarType::Component
        | RecordScalarType::Color => true,
    };
    if valid {
        Ok(())
    } else {
        Err(StateValidationError::InvalidRecordSchema)
    }
}

fn validate_schema_default(
    kind: &RecordFieldKind,
    value: &RecordValue,
) -> Result<(), StateValidationError> {
    let valid = match (kind, value) {
        (RecordFieldKind::Scalar(kind), RecordValue::Scalar(value)) => {
            scalar_matches(None, *kind, value)
        }
        (
            RecordFieldKind::List {
                element,
                min_items,
                max_items,
                unique,
            },
            RecordValue::List(values),
        ) => {
            list_shape_valid(values, *min_items, *max_items, *unique)
                && values
                    .iter()
                    .all(|value| scalar_matches(None, *element, value))
        }
        _ => false,
    };
    if valid {
        Ok(())
    } else {
        Err(StateValidationError::InvalidRecordSchema)
    }
}

fn validate_record_fields(
    state: &MagicState,
    game: GameInstanceId,
    schema: &RecordSchema,
    values: &[Option<RecordValue>],
) -> Result<(), StateValidationError> {
    vizier_engine::record::validate_fields(
        &schema.fields,
        values,
        MAX_RECORD_AGGREGATE_ITEMS,
        |field| field.required,
        |field, value| match (&field.kind, value) {
            (RecordFieldKind::Scalar(kind), RecordValue::Scalar(value)) => {
                if !scalar_matches(Some((state, game)), *kind, value) {
                    return Err(StateValidationError::InvalidRecordValue);
                }
                Ok(1)
            }
            (
                RecordFieldKind::List {
                    element,
                    min_items,
                    max_items,
                    unique,
                },
                RecordValue::List(values),
            ) => {
                if !list_shape_valid(values, *min_items, *max_items, *unique)
                    || !values
                        .iter()
                        .all(|value| scalar_matches(Some((state, game)), *element, value))
                {
                    return Err(StateValidationError::InvalidRecordValue);
                }
                Ok(values.len())
            }
            (RecordFieldKind::Record { schema }, RecordValue::Record(record)) => {
                if state
                    .records()
                    .get(*record)
                    .is_none_or(|record| record.schema != *schema || record.game != game)
                {
                    return Err(StateValidationError::InvalidRecordValue);
                }
                Ok(1)
            }
            _ => Err(StateValidationError::InvalidRecordValue),
        },
    )
    .map_err(|_| StateValidationError::InvalidRecordValue)
}

fn list_shape_valid(values: &[TypedValue], min: u32, max: u32, unique: bool) -> bool {
    let Ok(length) = u32::try_from(values.len()) else {
        return false;
    };
    length >= min
        && length <= max
        && (!unique
            || values
                .iter()
                .enumerate()
                .all(|(index, value)| !values[..index].contains(value)))
}

fn scalar_matches(
    context: Option<(&MagicState, GameInstanceId)>,
    kind: RecordScalarType,
    value: &TypedValue,
) -> bool {
    match (kind, value) {
        (RecordScalarType::Boolean, TypedValue::Bool(_))
        | (RecordScalarType::Integer, TypedValue::Integer(_))
        | (RecordScalarType::Color, TypedValue::Color(_)) => true,
        (RecordScalarType::Player, TypedValue::Player(player)) => {
            context.is_some_and(|(state, game)| player_exists(state, game, *player))
        }
        (RecordScalarType::Object, TypedValue::Object(reference)) => {
            context.is_some_and(|(state, game)| object_reference_exists(state, game, reference))
        }
        (RecordScalarType::Component, TypedValue::Component(component)) => {
            context.is_some_and(|(state, _)| state.components.get(*component).is_some())
        }
        (RecordScalarType::CardDefinition { upper_bound }, TypedValue::CardDefinition(value)) => {
            value.index() < upper_bound
        }
        (RecordScalarType::CardName { upper_bound }, TypedValue::CardName(value)) => {
            value.index() < upper_bound
        }
        (RecordScalarType::Rule { upper_bound }, TypedValue::Rule(value)) => value.0 < upper_bound,
        _ => false,
    }
}

fn object_reference_exists(
    state: &MagicState,
    game: GameInstanceId,
    reference: &ObjectReference,
) -> bool {
    match reference {
        ObjectReference::Live(object) => state
            .objects()
            .get(*object)
            .is_some_and(|object| object.game == game),
        ObjectReference::LastKnown(last_known) => state
            .last_known
            .get(*last_known)
            .is_some_and(|value| value.game == game),
    }
}

fn player_exists(state: &MagicState, game: GameInstanceId, player: PlayerId) -> bool {
    state.instances.has_player(game, player)
}

fn valid_live_owner(state: &MagicState, owner: RecordOwner) -> bool {
    match owner {
        RecordOwner::Game(game) => state.instances.get(game).is_some(),
        RecordOwner::Flow { game, flow } => state
            .instances
            .get(game)
            .is_some_and(|instance| instance.flows.get(flow).is_some()),
        RecordOwner::Player { game, player } => state
            .instances
            .get(game)
            .is_some_and(|instance| instance.players.contains_key(&player)),
        RecordOwner::Team { game, team } => state
            .instances
            .get(game)
            .is_some_and(|instance| instance.teams.contains_key(&team)),
        RecordOwner::Region { game, region } => state
            .instances
            .get(game)
            .is_some_and(|instance| instance.regions.get(region).is_some()),
        RecordOwner::RegionContainer {
            game,
            region,
            container,
        } => state
            .instances
            .get(game)
            .and_then(|instance| instance.regions.get(region))
            .is_some_and(|region| region.containers.get(container).is_some()),
        RecordOwner::Component(component) => state.components.get(component).is_some(),
        RecordOwner::OwnerBinding(binding) => state.owner_bindings.get(binding).is_some(),
        RecordOwner::Object(object) => state.objects().get(object).is_some(),
        RecordOwner::Effect(effect) => state.effects().get(effect).is_some(),
        RecordOwner::Relation(relation) => state.relations().get(relation).is_some(),
    }
}

fn record_owner_game(state: &MagicState, owner: RecordOwner) -> Option<GameInstanceId> {
    match owner {
        RecordOwner::Game(game)
        | RecordOwner::Flow { game, .. }
        | RecordOwner::Player { game, .. }
        | RecordOwner::Team { game, .. }
        | RecordOwner::Region { game, .. }
        | RecordOwner::RegionContainer { game, .. } => Some(game),
        RecordOwner::Component(component) => component_game(state, component),
        RecordOwner::OwnerBinding(binding) => state
            .owner_bindings
            .get(binding)
            .map(|binding| binding.game),
        RecordOwner::Object(object) => state.objects().get(object).map(|object| object.game),
        RecordOwner::Effect(effect) => state.effects().get(effect).map(|effect| effect.game),
        RecordOwner::Relation(relation) => state
            .relations()
            .get(relation)
            .map(|relation| relation.game),
    }
}

fn component_game(state: &MagicState, component: super::CardComponentId) -> Option<GameInstanceId> {
    let component = state.components.get(component)?;
    if let Some(object) = component.current_object {
        return state.objects().get(object).map(|object| object.game);
    }
    match component.owner {
        ComponentOwner::Player(player) => state
            .instances
            .iter()
            .find_map(|(game, instance)| instance.players.contains_key(&player).then_some(game)),
        ComponentOwner::Binding(binding) => state
            .owner_bindings
            .get(binding)
            .map(|binding| binding.game),
    }
}

const fn record_owner_kind(owner: RecordOwner) -> RecordOwnerKind {
    match owner {
        RecordOwner::Game(_) => RecordOwnerKind::Game,
        RecordOwner::Flow { .. } => RecordOwnerKind::Flow,
        RecordOwner::Player { .. } => RecordOwnerKind::Player,
        RecordOwner::Team { .. } => RecordOwnerKind::Team,
        RecordOwner::Region { .. } => RecordOwnerKind::Region,
        RecordOwner::RegionContainer { .. } => RecordOwnerKind::RegionContainer,
        RecordOwner::Component(_) => RecordOwnerKind::Component,
        RecordOwner::OwnerBinding(_) => RecordOwnerKind::OwnerBinding,
        RecordOwner::Object(_) => RecordOwnerKind::Object,
        RecordOwner::Effect(_) => RecordOwnerKind::Effect,
        RecordOwner::Relation(_) => RecordOwnerKind::Relation,
    }
}

fn strictly_increasing<T: Ord>(values: &[T]) -> bool {
    values.windows(2).all(|pair| pair[0] < pair[1])
}
