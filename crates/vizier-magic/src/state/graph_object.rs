use super::{
    ArenaSlotRef, CardSubstrate, ComponentOwner, GameInstanceId, MagicState, ObjectRole,
    StateValidationError, ZoneKind, strictly_unique, validate_counter_bag, validate_designations,
};

pub(in crate::state) fn validate_objects(state: &MagicState) -> Result<(), StateValidationError> {
    for (_, object) in state.objects().iter() {
        let game = state
            .instances
            .get(object.game)
            .ok_or(StateValidationError::InvalidObjectZone)?;
        let region = game
            .regions
            .get(object.location.region)
            .ok_or(StateValidationError::InvalidObjectZone)?;
        if matches!(game.status, super::GameInstanceStatus::Retired { .. })
            || !role_matches_zone(&object.role, region.kind)
            || object.created_at.0 > state.next_timestamp.0
            || object.entered_location_at.0 > state.next_timestamp.0
            || object.provenance.created_by.0 > state.next_event.0
        {
            return Err(StateValidationError::InvalidObjectZone);
        }
        validate_counter_bag(&object.counters)?;
        if !crate::state::keyword_counter_stamps::valid_at(
            &object.keyword_counter_stamps,
            &object.counters,
            &object.role,
            state.next_timestamp,
        ) {
            return Err(StateValidationError::InvalidCounterBag);
        }
        validate_designations(state, object.game, &object.designations)?;
        super::super::object_information::validate_live_link(state, object)?;
        validate_representation(state, object.game, game, object)?;
        validate_role(state, object.game, game, object)?;
    }
    Ok(())
}

pub(crate) const fn role_matches_zone(role: &ObjectRole, zone: ZoneKind) -> bool {
    match role {
        ObjectRole::ZoneCard => !matches!(zone, ZoneKind::Battlefield | ZoneKind::Stack),
        ObjectRole::Permanent(_) => matches!(zone, ZoneKind::Battlefield),
        ObjectRole::Spell(_) | ObjectRole::StackAbility(_) | ObjectRole::InherentAbility(_) => {
            matches!(zone, ZoneKind::Stack)
        }
        ObjectRole::Emblem { .. } => matches!(zone, ZoneKind::Command),
    }
}

pub(in crate::state) fn validate_representation(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &super::super::GameInstanceState,
    object: &super::super::ObjectState,
) -> Result<(), StateValidationError> {
    if let super::super::Representation::CardLike(card) = &object.representation
        && let CardSubstrate::Components {
            arrangement: super::super::ComponentArrangement::Mutated { parts, .. },
            ..
        } = &card.substrate
    {
        for part in parts.iter() {
            let mut component = object.clone();
            component.representation = super::super::Representation::CardLike(part.clone());
            validate_representation(state, game_id, game, &component)?;
        }
    }
    match &object.representation {
        super::super::Representation::InherentAbility(ability) => {
            if ability.kind.requires_subject() != ability.subject.is_some()
                || ability.subject.as_ref().is_some_and(|subject| {
                    super::super::validate::validate_object_reference(state, game_id, subject)
                        .is_err()
                })
                || !game.players.contains_key(&ability.controller)
                || object.role != ObjectRole::InherentAbility(ability.clone())
            {
                return Err(StateValidationError::InvalidObjectOwner);
            }
        }
        super::super::Representation::CardLike(card_like) => {
            match &card_like.substrate {
                CardSubstrate::Opaque { owner } => {
                    if !game.players.contains_key(owner) {
                        return Err(StateValidationError::InvalidObjectOwner);
                    }
                }
                CardSubstrate::Components { components, .. } => {
                    for component_id in components.iter() {
                        let component = state
                            .components
                            .get(*component_id)
                            .ok_or(StateValidationError::InvalidObjectOwner)?;
                        if !component_owner_in_game(state, game_id, game, component) {
                            return Err(StateValidationError::InvalidObjectOwner);
                        }
                    }
                }
                CardSubstrate::Token {
                    owner, created_by, ..
                } => {
                    if !game.players.contains_key(owner)
                        || super::super::validate::validate_object_reference(
                            state, game_id, created_by,
                        )
                        .is_err()
                    {
                        return Err(StateValidationError::InvalidObjectOwner);
                    }
                }
                CardSubstrate::Virtual {
                    owner, created_by, ..
                } => {
                    if !game.players.contains_key(owner) || created_by.0 > state.next_event.0 {
                        return Err(StateValidationError::InvalidObjectOwner);
                    }
                }
            }
            if let Some(copy) = &card_like.copy
                && std::iter::once(&**copy).chain(&copy.beneath).any(|layer| {
                    layer.established_at.0 > state.next_timestamp.0
                        || super::super::validate::validate_object_reference(
                            state,
                            game_id,
                            &layer.copied_from,
                        )
                        .is_err()
                        || std::iter::once(&layer.copiable)
                            .chain(layer.other_face.as_deref())
                            .any(|values| validate_copiable_shape(values).is_err())
                })
            {
                return Err(StateValidationError::InvalidObjectOwner);
            }
        }
        super::super::Representation::Ability { source, .. } => {
            if super::super::validate::validate_object_reference(state, game_id, source).is_err() {
                return Err(StateValidationError::InvalidObjectOwner);
            }
        }
        super::super::Representation::Emblem { source, owner, .. } => {
            if !game.players.contains_key(owner)
                || source.as_ref().is_some_and(|source| {
                    super::super::validate::validate_object_reference(state, game_id, source)
                        .is_err()
                })
            {
                return Err(StateValidationError::InvalidObjectOwner);
            }
        }
    }
    Ok(())
}

pub(in crate::state) fn component_owner_in_game(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &super::super::GameInstanceState,
    component: &super::super::CardComponentState,
) -> bool {
    match component.owner {
        ComponentOwner::Player(player) => game.players.contains_key(&player),
        ComponentOwner::Binding(binding) => state
            .owner_bindings
            .get(binding)
            .is_some_and(|binding| binding.game == game_id && binding.retired_at.is_none()),
    }
}

pub(in crate::state) fn validate_role(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &super::super::GameInstanceState,
    object: &super::super::ObjectState,
) -> Result<(), StateValidationError> {
    match &object.role {
        ObjectRole::ZoneCard => {}
        ObjectRole::Permanent(permanent) => {
            if !game.players.contains_key(&permanent.base_controller)
                || permanent.controlled_since.0 > state.next_timestamp.0
                || permanent.tap_state_epoch.0 > state.next_timestamp.0
                || permanent.battlefield_timestamp.0 > state.next_timestamp.0
                || permanent.last_declared_attacker_turn.is_some_and(|turn| {
                    turn.0 == 0 || !game.flows.iter().any(|(_, flow)| flow.turn.turn >= turn)
                })
                || permanent.damage.marked.get() < 0
                || permanent
                    .damage
                    .last_marked_at
                    .is_some_and(|event| event.0 > state.next_event.0)
            {
                return Err(StateValidationError::InvalidObjectOwner);
            }
            for source in &permanent.damage.deathtouch_sources {
                super::super::validate::validate_object_reference(state, game_id, source)
                    .map_err(|_| StateValidationError::InvalidObjectOwner)?;
            }
        }
        ObjectRole::Spell(spell) => {
            if (spell.cast_via
                == super::super::CastMethod::Alternative(super::super::WEB_SLINGING_CAST))
                != spell.choices.web_slinging
            {
                return Err(StateValidationError::InvalidCost);
            }
            if (spell.cast_via == super::super::CastMethod::Alternative(super::super::SNEAK_CAST))
                != spell.choices.sneak.is_some()
                || (spell.choices.sneak.is_some() && spell.choices.sneak_defender().is_none())
            {
                return Err(StateValidationError::InvalidCost);
            }
            if !game.players.contains_key(&spell.controller)
                || game.regions.get(spell.cast_from.region).is_none()
                || spell.cast_event.0 > state.next_event.0
            {
                return Err(StateValidationError::InvalidObjectOwner);
            }
            validate_choice_targets(state, game_id, game, &spell.choices)?;
            validate_payment(state, game_id, &spell.payment)?;
        }
        ObjectRole::InherentAbility(ability) => {
            if !game.players.contains_key(&ability.controller)
                || ability.created_by.0 > state.next_event.0
                || ability.trigger.0 == 0
                || ability.trigger.0 >= state.next_trigger.0
                || object.representation
                    != super::super::Representation::InherentAbility(ability.clone())
            {
                return Err(StateValidationError::InvalidObjectOwner);
            }
        }
        ObjectRole::StackAbility(ability) => {
            if !game.players.contains_key(&ability.owner)
                || !game.players.contains_key(&ability.controller)
                || ability.created_by.0 > state.next_event.0
                || ability
                    .source_control_epoch
                    .is_some_and(|epoch| epoch > object.created_at)
                || ability.source_tap_epoch.is_some_and(|epoch| {
                    ability.kind != super::super::StackAbilityKind::Activated
                        || epoch > object.created_at
                })
                || super::super::validate::validate_object_reference(
                    state,
                    game_id,
                    &ability.source,
                )
                .is_err()
            {
                return Err(StateValidationError::InvalidObjectOwner);
            }
            if let super::super::Representation::Ability {
                instance,
                definition,
                source,
            } = &object.representation
                && (*instance != ability.instance
                    || *definition != ability.definition
                    || *source != ability.source)
            {
                return Err(StateValidationError::InvalidObjectOwner);
            }
            validate_choice_targets(state, game_id, game, &ability.choices)?;
            super::super::validate::validate_typed_values(state, game_id, &ability.captured)?;
            validate_payment(state, game_id, &ability.payment)?;
        }
        ObjectRole::Emblem { controller } => {
            if !game.players.contains_key(controller) {
                return Err(StateValidationError::InvalidObjectOwner);
            }
        }
    }
    Ok(())
}

pub(in crate::state) fn validate_choice_targets(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &super::super::GameInstanceState,
    choices: &super::super::StackChoices,
) -> Result<(), StateValidationError> {
    for target in choices.targets() {
        let valid = match target {
            super::super::TargetRef::Object(object) => state.objects().get(*object).map_or_else(
                || {
                    *object == super::super::DEPARTED_ABILITY_TARGET
                        || object_generation_was_allocated(state, *object)
                },
                |object| object.game == game_id,
            ),
            super::super::TargetRef::Player(player) => game.players.contains_key(player),
            super::super::TargetRef::Team(team) => game.teams.contains_key(team),
        };
        if !valid {
            return Err(StateValidationError::InvalidTargets);
        }
    }
    super::super::validate::validate_stack_choices(choices)?;
    super::super::sneak_choices::validate_defender(state, game_id, game, choices)?;
    for reference in &choices.ordered_objects {
        super::super::validate::validate_object_reference(state, game_id, reference)?;
    }
    Ok(())
}

pub(in crate::state) fn object_generation_was_allocated(
    state: &MagicState,
    object: vizier_core::ObjectId,
) -> bool {
    let Ok(slot_index) = usize::try_from(object.slot) else {
        return false;
    };
    let Some(slot) = state.objects().slots().nth(slot_index) else {
        return false;
    };
    match slot {
        ArenaSlotRef::Occupied { generation, .. } => object.generation <= generation,
        ArenaSlotRef::Vacant { generation } => object.generation < generation,
    }
}

pub(in crate::state) fn validate_payment(
    state: &MagicState,
    game_id: GameInstanceId,
    payment: &super::super::PaymentRecord,
) -> Result<(), StateValidationError> {
    for entry in &payment.payments {
        if entry.amount.get() <= 0
            || entry.produced_by.0 > state.next_event.0
            || super::super::validate::validate_rules_source(state, game_id, &entry.source).is_err()
        {
            return Err(StateValidationError::InvalidCost);
        }
    }
    Ok(())
}

/// Structural restrictions shared by live representations and native rebinding.
pub(crate) fn validate_copiable_shape(
    value: &super::super::CopiableValues,
) -> Result<(), StateValidationError> {
    // Ability definitions form a multiset, including when a copy effect
    // retains an ability already present on the copied object.
    if !strictly_unique(&value.keywords) {
        return Err(StateValidationError::InvalidObjectOwner);
    }
    Ok(())
}
