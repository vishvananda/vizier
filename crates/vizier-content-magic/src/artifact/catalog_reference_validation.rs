//! Validate the decoded catalog against its typed registries and program references.
use super::{
    ArtifactError, DefinitionCatalog, check_id, face_codec, finish, permanent_condition,
    require_id, require_ids, token_transform, validate_additional_costs, validate_canonical_ids,
    validate_expansion_codes, validate_target_dependencies, validate_target_predicate,
};

pub(in crate::artifact) fn validate_catalog(
    catalog: &DefinitionCatalog,
) -> Result<(), ArtifactError> {
    for (index, card) in catalog.cards.indexed() {
        check_id(card.id, index)?;
        validate_expansion_codes(&card.original_set_codes)?;
        require_id(card.name, catalog.registries.card_names.entries().len())?;
        require_ids(&card.faces, &catalog.faces)?;
        require_id(card.default_face, &catalog.faces)?;
        require_ids(&card.components, &catalog.components)?;
        require_id(card.printing, &catalog.printings)?;
        require_ids(&card.keywords, catalog.registries.keywords.entries().len())?;
    }
    face_codec::validate_faces(catalog)?;
    for (index, ability) in catalog.abilities.indexed() {
        check_id(ability.id, index)?;
        match ability.owner {
            crate::AbilityOwner::Face(face) => require_id(face, &catalog.faces)?,
            crate::AbilityOwner::Token(token) => require_id(token, &catalog.tokens)?,
        }
        require_id(
            ability.mechanic,
            catalog.registries.mechanics.entries().len(),
        )?;
        if ability.activation.as_ref().is_some_and(|activation| {
            matches!(
                activation.tracking,
                crate::ActivationTracking::AtMostEachTurn(0)
            )
        }) {
            return Err(ArtifactError::InvalidReference);
        }
        for target in &ability.targets {
            validate_target_predicate(
                &target.predicate,
                catalog.registries.card_types.entries().len(),
                catalog.registries.keywords.entries().len(),
                catalog.registries.subtypes.entries().len(),
                catalog.registries.supertypes.entries().len(),
            )?;
        }
        validate_target_dependencies(&ability.targets)?;
        if let Some(choice) = &ability.mode_choice {
            super::casting_form_references::validate(catalog, choice)?;
        }
        validate_additional_costs(catalog, &ability.additional_costs)?;
        if let Some(increase) = &ability.target_count_cost_increase {
            require_id(increase.cost, &catalog.costs)?;
        }
        if let Some(predicate) = ability
            .trigger
            .as_ref()
            .and_then(|trigger| trigger.object_filter.as_ref())
        {
            validate_target_predicate(
                predicate,
                catalog.registries.card_types.entries().len(),
                catalog.registries.keywords.entries().len(),
                catalog.registries.subtypes.entries().len(),
                catalog.registries.supertypes.entries().len(),
            )?;
        }
        if let Some(sacrifice) = &ability.resolution_sacrifice {
            if sacrifice
                .unless_opponent_counters
                .is_some_and(|condition| condition.count == 0)
            {
                return Err(ArtifactError::InvalidReference);
            }
            validate_target_predicate(
                &sacrifice.predicate,
                catalog.registries.card_types.entries().len(),
                catalog.registries.keywords.entries().len(),
                catalog.registries.subtypes.entries().len(),
                catalog.registries.supertypes.entries().len(),
            )?;
        }
        if let Some(choice) = &ability.resolution_object_choice {
            validate_target_predicate(
                &choice.predicate,
                catalog.registries.card_types.entries().len(),
                catalog.registries.keywords.entries().len(),
                catalog.registries.subtypes.entries().len(),
                catalog.registries.supertypes.entries().len(),
            )?;
        }
        if let Some(crate::TriggerConditionDefinition::NoPermanents { card_types }) = ability
            .trigger
            .as_ref()
            .and_then(|trigger| trigger.intervening_condition.as_ref())
        {
            let trigger = ability.trigger.as_ref().expect("condition has trigger");
            let valid_trigger_shape = matches!(
                (trigger.event, trigger.step),
                (crate::TriggerEventKind::StateTrigger, None)
                    | (
                        crate::TriggerEventKind::StepOrPhase,
                        Some(crate::TriggerStep::End)
                    )
            );
            if !valid_trigger_shape {
                return Err(ArtifactError::InvalidReference);
            }
            validate_canonical_ids(
                card_types,
                catalog.registries.card_types.entries().len(),
                true,
            )?;
        }
        if matches!(
            ability
                .trigger
                .as_ref()
                .and_then(|trigger| trigger.intervening_condition.as_ref()),
            Some(crate::TriggerConditionDefinition::SourceAttackedOrBlockedThisCombat)
        ) {
            let trigger = ability.trigger.as_ref().expect("condition has trigger");
            if trigger.event != crate::TriggerEventKind::StepOrPhase
                || trigger.step != Some(crate::TriggerStep::EndOfCombat)
            {
                return Err(ArtifactError::InvalidReference);
            }
        }
        for contribution in &ability.static_contributions {
            permanent_condition::validate_static(catalog, ability, contribution)?;
            require_ids(
                &contribution.selector.permanent_types,
                catalog.registries.card_types.entries().len(),
            )?;
            require_ids(
                &contribution.selector.excluded_permanent_types,
                catalog.registries.card_types.entries().len(),
            )?;
            require_ids(
                &contribution.selector.subtypes,
                catalog.registries.subtypes.entries().len(),
            )?;
            if contribution.selector.supertype.is_some_and(|id| {
                id.index() as usize >= catalog.registries.supertypes.entries().len()
            }) {
                return Err(ArtifactError::InvalidReference);
            }
        }
        finish::validate_ability_programs(ability, &catalog.programs, &catalog.costs)?;
        if ability
            .traits
            .contains(&crate::AbilityTrait::TriggerOnceEachTurn)
            && !valid_once_each_turn(ability)
        {
            return Err(ArtifactError::InvalidReference);
        }
        if let Some(trigger) = &ability.trigger {
            permanent_condition::validate_trigger(catalog, ability, trigger)?;
        }
        require_ids(&ability.token_definitions, &catalog.tokens)?;
    }
    token_transform::validate(&catalog.tokens)?;
    for (index, token) in catalog.tokens.indexed() {
        check_id(token.id, index)?;
        require_id(token.name, catalog.registries.card_names.entries().len())?;
        require_id(token.mana_cost, &catalog.costs)?;
        require_ids(
            &token.type_line.card_types,
            catalog.registries.card_types.entries().len(),
        )?;
        require_ids(
            &token.type_line.subtypes,
            catalog.registries.subtypes.entries().len(),
        )?;
        require_ids(&token.abilities, &catalog.abilities)?;
        require_ids(&token.keywords, catalog.registries.keywords.entries().len())?;
    }
    validate_components(catalog)?;
    for (index, printing) in catalog.printings.indexed() {
        check_id(printing.id, index)?;
        require_id(printing.card, &catalog.cards)?;
    }
    Ok(())
}

fn validate_components(catalog: &DefinitionCatalog) -> Result<(), ArtifactError> {
    for (index, component) in catalog.components.indexed() {
        check_id(component.id, index)?;
        require_id(component.card, &catalog.cards)?;
        require_id(
            component.name,
            catalog.registries.card_names.entries().len(),
        )?;
    }
    Ok(())
}

fn valid_once_each_turn(ability: &crate::AbilityDefinition) -> bool {
    ability.kind == crate::AbilityKind::Triggered
        && ability.active_zones.zones.as_slice() == [crate::AbilityZone::Battlefield]
        && !ability.traits.contains(&crate::AbilityTrait::ManaAbility)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger
                .event
                .supports_once_each_turn(trigger.from_zone, trigger.to_zone)
                && trigger.additional_events.is_empty()
                && trigger.condition_program.is_none()
                && trigger.intervening_condition.is_none()
                && (!trigger
                    .event
                    .observes_battlefield_death(trigger.from_zone, trigger.to_zone)
                    || (matches!(
                        trigger.subject,
                        crate::TriggerSubject::Any | crate::TriggerSubject::Source
                    ) && trigger.observation_condition.is_none()
                        && trigger.captures.is_empty()))
        })
}
