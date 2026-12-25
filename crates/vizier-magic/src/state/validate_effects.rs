use super::{BTreeSet, GameInstanceId, MagicState, RelationEndpoint, StateValidationError};

pub(in crate::state) fn validate_effects_and_relations(
    state: &MagicState,
) -> Result<(), StateValidationError> {
    for (effect_id, effect) in state.effects().iter() {
        if effect.id != effect_id
            || state.instances.get(effect.game).is_none_or(|game| {
                matches!(
                    game.status,
                    crate::state::GameInstanceStatus::Retired { .. }
                )
            })
        {
            return Err(StateValidationError::InvalidEffect);
        }
        validate_effect(state, effect)?;
    }
    for (relation_id, relation) in state.relations().iter() {
        if relation.id != relation_id || state.instances.get(relation.game).is_none() {
            return Err(StateValidationError::InvalidRelation);
        }
        validate_endpoint(state, relation.game, relation.from)?;
        validate_endpoint(state, relation.game, relation.to)?;
        validate_rules_source(state, relation.game, &relation.source)?;
        validate_duration(state, relation.game, &relation.duration)?;
    }
    Ok(())
}

pub(in crate::state) fn validate_effect(
    state: &MagicState,
    effect: &super::super::EffectState,
) -> Result<(), StateValidationError> {
    if effect.flow.is_some_and(|flow| {
        state
            .instances
            .get(effect.game)
            .is_none_or(|game| game.flows.get(flow).is_none())
    }) || effect.controller.is_some_and(|controller| {
        state
            .instances
            .get(effect.game)
            .is_none_or(|game| !game.players.contains_key(&controller))
    }) {
        return Err(StateValidationError::InvalidEffect);
    }
    validate_rules_source(state, effect.game, &effect.source)?;
    validate_duration(state, effect.game, &effect.duration)?;
    validate_typed_values(state, effect.game, &effect.captured)?;
    if !super::super::interception_layout::interception_shape_valid(&effect.kind, &effect.captured)
    {
        return Err(StateValidationError::InvalidEffect);
    }
    match &effect.kind {
        super::super::EffectKind::Continuous(value) => {
            validate_continuous_effect(state, effect, value)
        }
        super::super::EffectKind::Replacement(value) => {
            if matches!(
                value.predicate,
                Some(
                    super::super::UNTAP_NEXT_CONTROLLER_PREDICATE
                        | super::super::UNTAP_NEXT_EFFECT_CONTROLLER_PREDICATE
                )
            ) {
                let target = effect
                    .next_untap_subject()
                    .and_then(|(target, _)| state.objects().get(target));
                if !target.is_some_and(|target| {
                    matches!(target.role, super::super::ObjectRole::Permanent(_))
                }) {
                    return Err(StateValidationError::InvalidEffect);
                }
            }
            if value
                .remaining
                .is_some_and(|remaining| remaining.get() <= 0)
            {
                return Err(StateValidationError::InvalidEffect);
            }
            Ok(())
        }
        super::super::EffectKind::Prevention(value) => {
            if value.proposal_kind != vizier_rules::ProposalKind::Damage || value.shield.get() <= 0
            {
                return Err(StateValidationError::InvalidEffect);
            }
            Ok(())
        }
        super::super::EffectKind::Scheduled(value) => {
            if value.armed_at >= state.next_event {
                return Err(StateValidationError::InvalidEffect);
            }
            validate_unique_references(state, effect.game, &value.tracked)
        }
        super::super::EffectKind::DelayedTrigger(value) => {
            if value.cancellation_cost.is_some_and(|cost| {
                cost.get() <= 0
                    || effect.controller.is_none()
                    || !matches!(
                        effect.captured.last(),
                        Some(super::super::TypedValue::Player(_))
                    )
            }) {
                return Err(StateValidationError::InvalidEffect);
            }
            Ok(())
        }
        super::super::EffectKind::Query(_) => Ok(()),
    }
}

pub(in crate::state) fn validate_continuous_effect(
    state: &MagicState,
    effect: &super::super::EffectState,
    continuous: &super::super::ContinuousEffect,
) -> Result<(), StateValidationError> {
    if super::super::retained_static::is_retained(effect) {
        return super::super::retained_static::valid_shape(state, effect)
            .then_some(())
            .ok_or(StateValidationError::InvalidEffect);
    }
    if continuous.parts.is_empty() {
        return Err(StateValidationError::InvalidEffect);
    }
    let conditions = &continuous.duration_conditions;
    if !conditions.is_empty() {
        if conditions.len() > vizier_rules::MAXIMUM_DURATION_CONDITIONS
            || conditions.windows(2).any(|pair| pair[0] >= pair[1])
        {
            return Err(StateValidationError::InvalidEffect);
        }
        if !matches!(
            &effect.duration,
            super::super::Duration::WhileSource(super::super::ObjectReference::Live(_))
                | super::super::Duration::WhileSourceRemainsTapped {
                    source: super::super::ObjectReference::Live(_),
                    ..
                }
        ) {
            return Err(StateValidationError::InvalidEffect);
        }
        if conditions.iter().any(|condition| {
            matches!(
                condition,
                vizier_rules::DurationCondition::ObjectControlledBy {
                    player: vizier_rules::DurationPlayer::EffectController,
                    ..
                }
            )
        }) && effect.controller.is_none()
        {
            return Err(StateValidationError::InvalidEffect);
        }
        if conditions.iter().any(|condition| {
            matches!(
                condition,
                vizier_rules::DurationCondition::ObjectIsTapped {
                    object: vizier_rules::DurationObject::Source
                }
            )
        }) != matches!(
            effect.duration,
            super::super::Duration::WhileSourceRemainsTapped { .. }
        ) {
            return Err(StateValidationError::InvalidEffect);
        }
        if conditions
            .iter()
            .copied()
            .any(duration_condition_uses_affected)
            && !matches!(
                &continuous.affected,
                super::super::AffectedSetPolicy::Locked(objects)
                    | super::super::AffectedSetPolicy::LockedSpellToPermanent(objects)
                    if !objects.is_empty()
                        && objects.iter().all(|object| matches!(object, super::super::ObjectReference::Live(_)))
            )
        {
            return Err(StateValidationError::InvalidEffect);
        }
    }
    match &continuous.affected {
        super::super::AffectedSetPolicy::Dynamic(selector)
            if *selector == super::super::SOURCE_ATTACHMENT_SELECTOR => {}
        super::super::AffectedSetPolicy::Dynamic(_) => {
            return Err(StateValidationError::InvalidEffect);
        }
        super::super::AffectedSetPolicy::Locked(objects)
        | super::super::AffectedSetPolicy::LockedSpellToPermanent(objects) => {
            validate_unique_references(state, effect.game, objects)?;
        }
        super::super::AffectedSetPolicy::PerPart(parts) => {
            let mut seen = BTreeSet::new();
            for part in parts {
                if usize::from(part.part) >= continuous.parts.len() || !seen.insert(part.part) {
                    return Err(StateValidationError::InvalidEffect);
                }
                validate_unique_references(state, effect.game, &part.objects)?;
            }
        }
    }
    for part in &continuous.parts {
        if part.captures(&effect.captured).is_none()
            || part.timestamp < effect.created_at
            || !strictly_increasing(&part.reads)
            || !strictly_increasing(&part.writes)
        {
            return Err(StateValidationError::InvalidEffect);
        }
        let mut dependencies = BTreeSet::new();
        for dependency in &part.depends_on {
            if *dependency == effect.id
                || !dependencies.insert(*dependency)
                || state
                    .effects()
                    .get(*dependency)
                    .is_none_or(|value| value.game != effect.game)
            {
                return Err(StateValidationError::InvalidEffect);
            }
        }
    }
    Ok(())
}

fn duration_condition_uses_affected(condition: vizier_rules::DurationCondition) -> bool {
    match condition {
        vizier_rules::DurationCondition::ObjectIsTapped { object }
        | vizier_rules::DurationCondition::ObjectHasCounter { object, .. }
        | vizier_rules::DurationCondition::ObjectControlledBy { object, .. }
        | vizier_rules::DurationCondition::ObjectInState { object, .. } => {
            object == vizier_rules::DurationObject::Affected
        }
        vizier_rules::DurationCondition::CompareCharacteristics {
            left_object,
            right_object,
            ..
        } => {
            left_object == vizier_rules::DurationObject::Affected
                || right_object == vizier_rules::DurationObject::Affected
        }
    }
}

pub(in crate::state) fn strictly_increasing<T: Ord>(values: &[T]) -> bool {
    values.windows(2).all(|pair| pair[0] < pair[1])
}

pub(in crate::state) fn validate_unique_references(
    state: &MagicState,
    game: GameInstanceId,
    values: &[super::super::ObjectReference],
) -> Result<(), StateValidationError> {
    let mut seen = BTreeSet::new();
    for value in values {
        if !seen.insert(value.clone()) {
            return Err(StateValidationError::InvalidEffect);
        }
        validate_object_reference(state, game, value)?;
    }
    Ok(())
}

pub(in crate::state) fn validate_endpoint(
    state: &MagicState,
    game: GameInstanceId,
    endpoint: RelationEndpoint,
) -> Result<(), StateValidationError> {
    let valid = match endpoint {
        RelationEndpoint::Object(id) => state
            .objects()
            .get(id)
            .is_some_and(|value| value.game == game),
        RelationEndpoint::Component(id) => state.components.get(id).is_some(),
        RelationEndpoint::Player(id) => state
            .instances
            .get(game)
            .is_some_and(|instance| instance.players.contains_key(&id)),
        RelationEndpoint::Team(id) => state
            .instances
            .get(game)
            .is_some_and(|instance| instance.teams.contains_key(&id)),
        RelationEndpoint::Region(id) => state
            .instances
            .get(game)
            .is_some_and(|instance| instance.regions.get(id).is_some()),
        RelationEndpoint::Effect(id) => state
            .effects()
            .get(id)
            .is_some_and(|value| value.game == game),
    };
    if valid {
        Ok(())
    } else {
        Err(StateValidationError::InvalidRelationEndpoint)
    }
}

pub(in crate::state) fn validate_rules_source(
    state: &MagicState,
    game: GameInstanceId,
    source: &super::super::RulesSource,
) -> Result<(), StateValidationError> {
    if let super::super::RulesSource::Object(reference) = source {
        validate_object_reference(state, game, reference)?;
    }
    Ok(())
}

pub(in crate::state) fn validate_duration(
    state: &MagicState,
    game: GameInstanceId,
    duration: &super::super::Duration,
) -> Result<(), StateValidationError> {
    let valid = match duration {
        super::super::Duration::Permanent | super::super::Duration::UntilEvent(_) => true,
        super::super::Duration::UntilEndOfTurn(reference)
        | super::super::Duration::UntilEndOfCombat(reference)
        | super::super::Duration::UntilOccurrence {
            scope: reference, ..
        } => reference.game == game && state.instances.has_flow(game, reference.flow),
        super::super::Duration::UntilNextTurn {
            game: duration_game,
            flow,
            player,
            created_during,
        }
        | super::super::Duration::DuringNextTurn {
            game: duration_game,
            flow,
            player,
            created_during,
        }
        | super::super::Duration::UntilNextStep {
            game: duration_game,
            flow,
            player,
            created_during,
            ..
        } => {
            *duration_game == game
                && state.instances.has_player(game, *player)
                && state
                    .instances
                    .flow_turn(game, *flow)
                    .is_some_and(|turn| *created_during <= turn)
        }
        super::super::Duration::ForecastReveal { source, scope } => {
            scope.game == game
                && state.instances.has_flow(game, scope.flow)
                && validate_object_reference(state, game, source).is_ok()
        }
        super::super::Duration::MiracleReveal { source, .. } => {
            validate_object_reference(state, game, source).is_ok()
        }
        super::super::Duration::UntilControllerUntap(reference) => {
            matches!(reference, super::super::ObjectReference::Live(object)
                if state.objects().get(*object).is_some_and(|row| row.game == game
                    && matches!(row.role, super::super::ObjectRole::Permanent(_))))
        }
        super::super::Duration::WhileSource(reference)
        | super::super::Duration::WhileSourceControlled(reference) => {
            validate_object_reference(state, game, reference).is_ok()
        }
        super::super::Duration::WhileSourceRemainsTapped {
            source,
            tap_state_epoch,
        } => {
            tap_state_epoch.0 > 0
                && tap_state_epoch.0 <= state.next_timestamp.0
                && validate_object_reference(state, game, source).is_ok()
        }
        super::super::Duration::Uses(uses) => uses.get() > 0,
    };
    if valid {
        Ok(())
    } else {
        Err(StateValidationError::InvalidDuration)
    }
}

pub(in crate::state) fn validate_typed_values(
    state: &MagicState,
    game: GameInstanceId,
    values: &[super::super::TypedValue],
) -> Result<(), StateValidationError> {
    for value in values {
        let valid = match value {
            super::super::TypedValue::Player(player) => state.instances.has_player(game, *player),
            super::super::TypedValue::Object(reference) => {
                validate_object_reference(state, game, reference).is_ok()
            }
            super::super::TypedValue::Component(component) => {
                state.components.get(*component).is_some()
            }
            super::super::TypedValue::Bool(_)
            | super::super::TypedValue::Integer(_)
            | super::super::TypedValue::AbilityDefinition(_)
            | super::super::TypedValue::CardDefinition(_)
            | super::super::TypedValue::CreatureType(_)
            | super::super::TypedValue::CardType(_)
            | super::super::TypedValue::CardName(_)
            | super::super::TypedValue::Color(_)
            | super::super::TypedValue::BasicLandType(_)
            | super::super::TypedValue::KeywordAbility(_)
            | super::super::TypedValue::Rule(_) => true,
        };
        if !valid {
            return Err(StateValidationError::InvalidTypedValue);
        }
    }
    Ok(())
}

pub(in crate::state) fn validate_object_reference(
    state: &MagicState,
    game: GameInstanceId,
    reference: &super::super::ObjectReference,
) -> Result<(), StateValidationError> {
    let valid = match reference {
        super::super::ObjectReference::Live(object) => state
            .objects()
            .get(*object)
            .is_some_and(|value| value.game == game),
        super::super::ObjectReference::LastKnown(last_known) => state
            .last_known
            .get(*last_known)
            .is_some_and(|value| value.game == game),
    };
    if valid {
        Ok(())
    } else {
        Err(StateValidationError::InvalidObjectReference)
    }
}
