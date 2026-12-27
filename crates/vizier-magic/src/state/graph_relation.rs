use super::{
    BTreeSet, ComponentOwner, GameInstanceId, MAXIMUM_STATE_ITEMS, MagicState, RecordStatus,
    RelationEndpoint, RelationKind, StateValidationError, role_matches_zone, validate_counter_bag,
};

pub(in crate::state) fn validate_relation_contracts(
    state: &MagicState,
) -> Result<(), StateValidationError> {
    for (_, relation) in state.relations().iter() {
        if relation.created_at.0 > state.next_timestamp.0
            || relation.from == relation.to
            || !relation_endpoints_match(relation.kind, relation.from, relation.to)
        {
            return Err(StateValidationError::InvalidRelationKind);
        }
        if let RelationEndpoint::Component(component) = relation.from {
            validate_relation_component(state, relation.game, component)?;
        }
        if let RelationEndpoint::Component(component) = relation.to {
            validate_relation_component(state, relation.game, component)?;
        }
    }
    Ok(())
}

pub(crate) const fn relation_endpoints_match<O: Copy>(
    kind: RelationKind,
    from: RelationEndpoint<O>,
    to: RelationEndpoint<O>,
) -> bool {
    match kind {
        RelationKind::Attachment => {
            matches!(from, RelationEndpoint::Object(_))
                && matches!(
                    to,
                    RelationEndpoint::Object(_) | RelationEndpoint::Player(_)
                )
        }
        RelationKind::Paired
        | RelationKind::Creator
        | RelationKind::CombatOpponent
        | RelationKind::CombatBandmate => {
            matches!(from, RelationEndpoint::Object(_)) && matches!(to, RelationEndpoint::Object(_))
        }
        RelationKind::Protector
        | RelationKind::Goad
        | RelationKind::CombatAttacking
        | RelationKind::CombatBlocking
        | RelationKind::RingBearer
        | RelationKind::AttackingPlayer
        | RelationKind::Goaded => {
            matches!(from, RelationEndpoint::Object(_)) && matches!(to, RelationEndpoint::Player(_))
        }
    }
}

pub(in crate::state) fn validate_relation_component(
    state: &MagicState,
    game_id: GameInstanceId,
    component: super::super::CardComponentId,
) -> Result<(), StateValidationError> {
    let component = state
        .components
        .get(component)
        .ok_or(StateValidationError::InvalidRelationEndpoint)?;
    let valid = match component.current_object {
        Some(object) => state
            .objects()
            .get(object)
            .is_some_and(|object| object.game == game_id),
        None => match component.owner {
            ComponentOwner::Player(player) => state
                .instances
                .get(game_id)
                .is_some_and(|game| game.players.contains_key(&player)),
            ComponentOwner::Binding(binding) => state
                .owner_bindings
                .get(binding)
                .is_some_and(|binding| binding.game == game_id),
        },
    };
    if valid {
        Ok(())
    } else {
        Err(StateValidationError::InvalidRelationEndpoint)
    }
}

pub(in crate::state) fn validate_last_known_details(
    state: &MagicState,
) -> Result<(), StateValidationError> {
    for (_, last_known) in state.last_known.iter() {
        let zone = state
            .instances
            .region_kind(last_known.game, last_known.object.location.region)
            .ok_or(StateValidationError::InvalidLastKnown)?;
        if last_known.observed_at.0 > state.next_event.0
            || last_known.object.game != last_known.game
            || !role_matches_zone(&last_known.object.role, zone)
            || last_known
                .object
                .location
                .container
                .is_some_and(|container| {
                    !state.instances.has_container(
                        last_known.game,
                        last_known.object.location.region,
                        container,
                    )
                })
            || last_known.object.created_at.0 > last_known.object.entered_location_at.0
            || last_known.object.entered_location_at.0 > state.next_timestamp.0
            || !state
                .instances
                .has_player(last_known.game, last_known.effective_owner)
            || last_known.relations.len() > MAXIMUM_STATE_ITEMS
        {
            return Err(StateValidationError::InvalidLastKnown);
        }
        super::super::validate_snapshot_characteristics(&last_known.characteristics, |player| {
            state.instances.has_player(last_known.game, player)
        })?;
        validate_counter_bag(&last_known.object.counters)?;
        if !crate::state::keyword_counter_stamps::valid_at(
            &last_known.object.keyword_counter_stamps,
            &last_known.object.counters,
            &last_known.object.role,
            state.next_timestamp,
        ) {
            return Err(StateValidationError::InvalidCounterBag);
        }
        super::validate_snapshot_designations(state, last_known)?;
        if let super::super::VisibilityScope::Players(players) = &last_known.visibility
            && (players.is_empty()
                || !strictly_unique(players)
                || players
                    .iter()
                    .any(|player| !state.instances.has_player(last_known.game, *player)))
        {
            return Err(StateValidationError::InvalidLastKnown);
        }
        for relation in &last_known.relations {
            if relation.from == relation.to
                || !relation_endpoints_match(relation.kind, relation.from, relation.to)
                || !valid_lki_endpoint(state, last_known.game, relation.from)
                || !valid_lki_endpoint(state, last_known.game, relation.to)
            {
                return Err(StateValidationError::InvalidLastKnown);
            }
        }
    }
    for record in state.records().values() {
        if matches!(record.status, RecordStatus::Live) && record.game != owner_game(state, record)?
        {
            return Err(StateValidationError::InvalidRecordOwner);
        }
    }
    Ok(())
}

pub(in crate::state) fn valid_lki_endpoint(
    state: &MagicState,
    game: GameInstanceId,
    endpoint: RelationEndpoint,
) -> bool {
    match endpoint {
        RelationEndpoint::Object(_) => true,
        RelationEndpoint::Player(player) => state.instances.has_player(game, player),
        RelationEndpoint::Team(team) => state.instances.has_team(game, team),
        RelationEndpoint::Region(region) => state.instances.region_kind(game, region).is_some(),
        RelationEndpoint::Component(_) | RelationEndpoint::Effect(_) => {
            super::super::validate::validate_endpoint(state, game, endpoint).is_ok()
        }
    }
}

pub(in crate::state) fn owner_game(
    state: &MagicState,
    record: &super::super::ExtensionRecord,
) -> Result<GameInstanceId, StateValidationError> {
    use super::super::RecordOwner;
    match record.owner {
        RecordOwner::Game(game)
        | RecordOwner::Flow { game, .. }
        | RecordOwner::Player { game, .. }
        | RecordOwner::Team { game, .. }
        | RecordOwner::Region { game, .. }
        | RecordOwner::RegionContainer { game, .. } => Ok(game),
        RecordOwner::Object(object) => state
            .objects()
            .get(object)
            .map(|value| value.game)
            .ok_or(StateValidationError::InvalidRecordOwner),
        RecordOwner::Effect(effect) => state
            .effects()
            .get(effect)
            .map(|value| value.game)
            .ok_or(StateValidationError::InvalidRecordOwner),
        RecordOwner::Relation(relation) => state
            .relations()
            .get(relation)
            .map(|value| value.game)
            .ok_or(StateValidationError::InvalidRecordOwner),
        RecordOwner::OwnerBinding(binding) => state
            .owner_bindings
            .get(binding)
            .map(|value| value.game)
            .ok_or(StateValidationError::InvalidRecordOwner),
        RecordOwner::Component(component) => {
            let component = state
                .components
                .get(component)
                .ok_or(StateValidationError::InvalidRecordOwner)?;
            if let Some(object) = component.current_object {
                return state
                    .objects()
                    .get(object)
                    .map(|value| value.game)
                    .ok_or(StateValidationError::InvalidRecordOwner);
            }
            match component.owner {
                ComponentOwner::Binding(binding) => state
                    .owner_bindings
                    .get(binding)
                    .map(|value| value.game)
                    .ok_or(StateValidationError::InvalidRecordOwner),
                ComponentOwner::Player(player) => state
                    .instances
                    .iter()
                    .find_map(|(id, game)| game.players.contains_key(&player).then_some(id))
                    .ok_or(StateValidationError::InvalidRecordOwner),
            }
        }
    }
}

pub(in crate::state) fn strictly_unique<T: Ord + Clone>(values: &[T]) -> bool {
    values.iter().cloned().collect::<BTreeSet<_>>().len() == values.len()
}
