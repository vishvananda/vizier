//! Validate the decoded catalog against its typed registries and program references.
use super::{
    ArtifactError, DefinitionCatalog, check_id, face_codec, finish, permanent_condition,
    require_id, require_ids, token_transform, validate_ability_costs, validate_additional_costs,
    validate_canonical_ids, validate_expansion_codes, validate_target_dependencies,
    validate_target_predicate,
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
        for restriction in &card.deck_restrictions {
            if let crate::CardDeckRestriction::Partner(crate::PartnerAbility::With(partner)) =
                restriction
            {
                require_id(*partner, catalog.registries.card_names.entries().len())?;
            }
        }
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
        super::display::validate(catalog, ability.display.as_deref())?;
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
        super::validate_target_counts(catalog, &ability.targets)?;
        if let Some(choice) = &ability.mode_choice {
            super::casting_form_references::validate(catalog, choice)?;
            if let Some(program) = choice
                .maximum_condition
                .and_then(|count| count.test.program())
            {
                require_id(program, &catalog.programs)?;
            }
        }
        if ability.additional_costs == [crate::AdditionalCostDefinition::DiscardHand] {
            if ability.kind != crate::AbilityKind::Activated
                || ability.active_zones.zones != [crate::AbilityZone::Battlefield]
                || ability
                    .activation
                    .as_ref()
                    // A payment holds its spell in the hand, so no mana
                    // ability that a payment includes discards it.
                    .is_none_or(|activation| {
                        activation.is_mana_ability
                            && activation.timing != crate::ActivationTiming::Instant
                    })
            {
                return Err(ArtifactError::InvalidReference);
            }
        } else {
            validate_ability_costs(catalog, ability)?;
        }
        if let Some(predicate) = ability
            .activation
            .as_ref()
            .and_then(|activation| activation.mana_colors_among.as_ref())
        {
            validate_target_predicate(
                predicate,
                catalog.registries.card_types.entries().len(),
                catalog.registries.keywords.entries().len(),
                catalog.registries.subtypes.entries().len(),
                catalog.registries.supertypes.entries().len(),
            )?;
        }
        if let Some(crate::ResolutionPaymentCost::CostList { mana, parts }) = ability
            .resolution_payment
            .as_ref()
            .map(|payment| &payment.cost)
        {
            if let Some(mana) = mana {
                require_id(*mana, &catalog.costs)?;
            }
            validate_additional_costs(catalog, parts)?;
        }
        if let Some(increase) = &ability.target_count_cost_increase {
            require_id(increase.cost, &catalog.costs)?;
        }
        for predicate in ability.trigger.iter().flat_map(|trigger| {
            let observed = if let Some(
                crate::TriggerObservationCondition::DamagedPermanent(predicate)
                | crate::TriggerObservationCondition::DamageEqualsToughness(predicate),
            ) = &trigger.observation_condition
            {
                Some(predicate.as_ref())
            } else if let Some(crate::TriggerObservationCondition::ActsOn(predicate)) =
                &trigger.observation_condition
            {
                predicate.as_deref()
            } else if let Some(crate::TriggerObservationCondition::StackCause { spell, .. }) =
                &trigger.observation_condition
            {
                spell.as_deref()
            } else {
                None
            };
            trigger.object_filter.iter().chain(observed)
        }) {
            validate_target_predicate(
                predicate,
                catalog.registries.card_types.entries().len(),
                catalog.registries.keywords.entries().len(),
                catalog.registries.subtypes.entries().len(),
                catalog.registries.supertypes.entries().len(),
            )?;
            validate_counted_inputs(catalog, predicate)?;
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
        validate_condition_program(catalog, ability)?;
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
        if !crate::ability_contract::player_link::valid(catalog, ability) {
            return Err(ArtifactError::InvalidReference);
        }
        if !crate::ability_contract::marked_land::valid(catalog, ability) {
            return Err(ArtifactError::InvalidReference);
        }
        if crate::trigger_use_limit(ability).is_some() && !valid_once_each_turn(ability) {
            return Err(ArtifactError::InvalidReference);
        }
        if let Some(trigger) = &ability.trigger {
            permanent_condition::validate_trigger(catalog, ability, trigger)?;
        }
        require_ids(&ability.token_definitions, &catalog.tokens)?;
        validate_subtype_family(catalog, ability)?;
    }
    validate_tokens(catalog)?;
    validate_components(catalog)?;
    for (index, printing) in catalog.printings.indexed() {
        check_id(printing.id, index)?;
        require_id(printing.card, &catalog.cards)?;
    }
    Ok(())
}

/// A choice indexes the same vocabulary as the creature-type entry menu.
/// A truncated or reordered family must never select another type's token.
fn validate_subtype_family(
    catalog: &DefinitionCatalog,
    ability: &crate::AbilityDefinition,
) -> Result<(), ArtifactError> {
    use vizier_rules::{ActionKind, Capability};
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return Ok(());
    };
    let action = ActionKind::CreateTokensByChosenSubtype;
    if !program
        .required_capabilities
        .contains(&Capability::CoreAction(action))
    {
        return Ok(());
    }
    let mut definitions = ability.token_definitions.iter();
    for name in crate::CREATURE_SUBTYPES.lines() {
        let token = definitions
            .next()
            .and_then(|id| catalog.token(*id))
            .ok_or(ArtifactError::InvalidReference)?;
        let subtype = catalog
            .registries
            .subtypes
            .id_for(name)
            .ok_or(ArtifactError::InvalidReference)?;
        if token.type_line.subtypes.as_slice() != [subtype]
            || catalog
                .registries
                .card_names
                .id_for(&format!("{name} Token"))
                != Some(token.name)
        {
            return Err(ArtifactError::InvalidReference);
        }
    }
    if definitions.next().is_some() {
        return Err(ArtifactError::InvalidReference);
    }
    Ok(())
}

/// A token's references resolve, and only a planeswalker token states a starting loyalty.
fn validate_tokens(catalog: &DefinitionCatalog) -> Result<(), ArtifactError> {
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
        // Only a planeswalker has a starting loyalty, and the creating
        // effect states a number of counters (rule 306.5b).
        if let Some(loyalty) = &token.loyalty {
            let planeswalker = catalog.registries.card_types.id_for("Planeswalker");
            if !matches!(loyalty, crate::NumberExpr::Constant(value) if *value > 0)
                || planeswalker.is_none_or(|id| !token.type_line.card_types.contains(&id))
            {
                return Err(ArtifactError::InvalidReference);
            }
        }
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
        // A conspiracy states its limit from the command zone, where it stays
        // one object.
        && matches!(
            ability.active_zones.zones.as_slice(),
            [crate::AbilityZone::Battlefield | crate::AbilityZone::Command]
        )
        && !ability.traits.contains(&crate::AbilityTrait::ManaAbility)
        && ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event.supports_once_each_turn()
                && trigger
                    .event
                    .shares_once_each_turn(&trigger.additional_events)
                // A queued trigger passed its conditions before it takes a use,
                // and the tap observer tests an event condition first.
                && (trigger.event.queues_limit(&trigger.additional_events)
                    // The observer of an entry tests a cast fact before the
                    // trigger takes a use.
                    || matches!(
                        trigger.intervening_condition,
                        Some(crate::TriggerConditionDefinition::CastFact(_))
                    ) && trigger.condition_program.is_none()
                    || trigger.intervening_condition.is_none()
                        && (trigger.condition_program.is_none()
                            || trigger.event.tests_turn_condition_first()
                                && trigger.captures.is_empty()
                            || matches!(
                                trigger.event,
                                crate::TriggerEventKind::PermanentTapped
                                    | crate::TriggerEventKind::BecomesUntapped
                            ) && trigger.additional_events.is_empty()))
                // A grouped departure that is not a death keeps its own shape.
                && (!trigger.event.observes_battlefield_departure(trigger.from_zone)
                    || (trigger.subject == crate::TriggerSubject::SimultaneousMatching
                        && !trigger
                            .event
                            .observes_battlefield_death(trigger.from_zone, trigger.to_zone))
                    || (matches!(
                        trigger.subject,
                        crate::TriggerSubject::Any
                            | crate::TriggerSubject::SourceOrMatching
                            | crate::TriggerSubject::Source
                            | crate::TriggerSubject::SimultaneousMatching
                    ) && trigger.observation_condition.is_none()
                        && trigger.captures.is_empty()))
        })
}

/// A computed bound names a program that only reads the game.
fn validate_counted_inputs(
    catalog: &DefinitionCatalog,
    predicate: &crate::TargetPredicate,
) -> Result<(), ArtifactError> {
    let crate::TargetPredicate::ObjectMatching { inputs, .. } = predicate else {
        return Ok(());
    };
    for input in inputs {
        if let crate::TargetPredicateInput::Counted { program, .. } = input
            && !catalog
                .program(*program)
                .is_some_and(crate::guards_declared_rule)
        {
            return Err(ArtifactError::InvalidReference);
        }
    }
    Ok(())
}

fn validate_condition_program(
    catalog: &DefinitionCatalog,
    ability: &crate::AbilityDefinition,
) -> Result<(), ArtifactError> {
    let condition = ability
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.intervening_condition.as_ref());
    validate_trigger_cast_fact(condition)?;
    if let Some(crate::TriggerConditionDefinition::Program(id)) = condition
        && catalog
            .program(*id)
            .is_none_or(|program| program.kind != vizier_rules::ProgramKind::TriggerCondition)
    {
        return Err(ArtifactError::InvalidReference);
    }
    Ok(())
}

// Trigger conditions observe an entering object; query-only facts must not
// become admissible through an in-memory catalog.
fn validate_trigger_cast_fact(
    condition: Option<&crate::TriggerConditionDefinition>,
) -> Result<(), ArtifactError> {
    if let Some(crate::TriggerConditionDefinition::CastFact(test)) = condition
        && !test.fact.supports_trigger_condition()
    {
        return Err(ArtifactError::InvalidReference);
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn trigger_cast_fact_admission_rejects_query_only_fact() {
    for code in 0..74 {
        let test = crate::CastTest::from_code(code).unwrap();
        let condition = crate::TriggerConditionDefinition::CastFact(test);
        assert_eq!(
            validate_trigger_cast_fact(Some(&condition)).is_ok(),
            code < 72
        );
    }
    assert!(validate_trigger_cast_fact(None).is_ok());
}
