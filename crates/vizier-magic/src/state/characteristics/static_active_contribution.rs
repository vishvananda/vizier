fn apply_active_contribution(
    query: &mut CharacteristicQuery<'_>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    phase: Phase,
    contribution: &MatchingStaticContribution<'_>,
) -> Result<bool, CharacteristicError> {
    if phase == Phase::Control {
        return Ok(super::static_monarch_control::apply_contribution(
            query.state,
            object,
            current,
            contribution,
        ));
    }
    let (state, catalog, rules) = (query.state, query.catalog, query.rules);
    if noops::is_captured_or_entry(&contribution.operation) {
        return Err(CharacteristicError::UnknownEffectOperation);
    }
    match &contribution.operation {
        StaticOperation::SetCardName(hash) if phase == Phase::Name => {
            return selected_characteristics::set_card_name(catalog, current, *hash);
        }
        StaticOperation::SetColorSet(mask) | StaticOperation::AddColorSet(mask)
            if phase == Phase::Color =>
        {
            return color::apply(
                current,
                *mask,
                matches!(&contribution.operation, StaticOperation::AddColorSet(_)),
            );
        }
        StaticOperation::SetToSourceChosenColor if phase == Phase::Color => {
            let Some(chosen) = crate::state::chosen_color(state, contribution.source, 0) else {
                return Ok(false);
            };
            return color::apply(current, chosen.runtime_bit(), false);
        }
        StaticOperation::AddSourceChosenColor if phase == Phase::Color => {
            return Ok(color::add_source_chosen_color(
                state,
                contribution.source,
                current,
            ));
        }
        StaticOperation::GrantActivatedAbilitiesFromSet {
            lent, except_mana, ..
        } if phase == Phase::Ability && !query.lending => {
            return super::static_borrowed::apply(
                query,
                object,
                current,
                contribution.source,
                contribution.value,
                (*except_mana, *lent),
            );
        }
        StaticOperation::SetCreatureTypesFromSet { add } if phase == Phase::LandType => {
            return super::static_borrowed_types::apply(
                query,
                object,
                current,
                contribution.source,
                contribution.value,
                *add,
            );
        }
        StaticOperation::GrantKeywordsFromSet { families }
            if phase == Phase::Ability && !query.lending =>
        {
            return super::static_borrowed_keywords::apply(
                query,
                object,
                current,
                contribution.source,
                contribution.value,
                *families,
            );
        }
        StaticOperation::GrantActivatedAbilitiesFromLandCardsInGraveyards
            if phase == Phase::Ability =>
        {
            return graveyard_abilities::apply_land(
                state,
                catalog,
                rules,
                contribution.source,
                current,
            );
        }
        StaticOperation::SetBasicLandType(land_type) if phase == Phase::LandType => {
            return apply_land_type(catalog, rules, current, *land_type);
        }
        StaticOperation::SetNonbasicLandType(land_type) if phase == Phase::LandType => {
            return apply_nonbasic_land_type(catalog, rules, current, *land_type);
        }
        StaticOperation::ChangeSelectedCardTypes {
            card_types: selected_types,
            subtype,
            type_change,
        } if phase == Phase::LandType => {
            return super::effect_card_types::apply_selected_card_types(
                catalog,
                rules,
                current,
                *selected_types,
                *subtype,
                *type_change,
            );
        }
        StaticOperation::ChangeToSourceChosenSubtype { land, type_change }
            if phase == Phase::LandType =>
        {
            return super::effect_card_types::apply_source_chosen_subtype(
                state,
                catalog,
                contribution.source,
                current,
                *land,
                *type_change,
            );
        }
        StaticOperation::GrantSelectedSupertype(supertype) if phase == Phase::LandType => {
            return apply_selected_supertype(catalog, current, *supertype, true);
        }
        StaticOperation::RemoveSelectedSupertype(supertype) if phase == Phase::LandType => {
            return apply_selected_supertype(catalog, current, *supertype, false);
        }
        StaticOperation::DefinePowerToughness { power, toughness } if phase == Phase::Modifier => {
            return apply_defined_power_toughness(
                query,
                current,
                contribution,
                power.as_ref(),
                toughness.as_ref(),
            );
        }
        StaticOperation::SetAttachedChosenBasicLandType if phase == Phase::LandType => {
            return apply_chosen_basic_land_type(
                state,
                catalog,
                rules,
                contribution.source,
                current,
            );
        }
        StaticOperation::AnimateBasicLand { .. } if phase == Phase::Animation => {
            return apply_basic_land_animation(catalog, current);
        }
        StaticOperation::AnimateBasicLand {
            color: Some(color), ..
        } if phase == Phase::Color => {
            return color::apply(current, color.runtime_bit(), false);
        }
        StaticOperation::AnimateNoncreatureArtifactManaValue {
            continues_until_end_of_turn_after_source_leaves,
        } if phase == Phase::Animation => {
            return apply_noncreature_artifact_animation(
                state,
                catalog,
                object,
                current,
                *continues_until_end_of_turn_after_source_leaves,
            );
        }
        StaticOperation::RemoveAllAbilities { .. } if phase == Phase::Ability => {
            return remove_all_abilities(state, catalog, rules, object, current, contribution);
        }
        StaticOperation::ModifyPowerToughness {
            power, toughness, ..
        } if phase == Phase::Modifier => {
            return apply_power_toughness_modifier(catalog, current, *power, *toughness, None);
        }
        StaticOperation::ModifyPowerToughness {
            keyword: Some(_), ..
        }
        | StaticOperation::GrantSelectedKeyword(_)
            if phase == Phase::Ability =>
        {
            return apply_selected_keyword(current, contribution.selected_keyword, true);
        }
        StaticOperation::ModifyPowerToughnessBySourceCounters { .. }
            if phase == Phase::Modifier =>
        {
            return apply_source_counter_power_toughness(
                state,
                current,
                contribution.source,
                &contribution.operation,
            );
        }
        // Only the object's own counters are read.
        StaticOperation::ModifyPowerToughnessByOwnCounters {
            counter,
            power,
            toughness,
        } if phase == Phase::Modifier => {
            return apply_object_counter_modifier(
                state, current, object, *counter, *power, *toughness,
            );
        }
        StaticOperation::ModifyPowerToughnessByOpponentCounters {
            counter,
            power,
            toughness,
        } if phase == Phase::Modifier => {
            return opponent_counter::apply(
                state,
                current,
                contribution.source,
                *counter,
                *power,
                *toughness,
            );
        }
        StaticOperation::ReplaceBasicLandMana { from, to } if phase == Phase::Modifier => {
            return apply_basic_land_mana_replacement(catalog, current, *from, *to);
        }
        StaticOperation::RemoveSelectedKeyword(_) if phase == Phase::Ability => {
            return apply_selected_keyword(current, contribution.selected_keyword, false);
        }
        StaticOperation::GrantAbility {
            independent: false,
            ordinal,
            only_if_no_rampage: false,
        } if phase == Phase::Ability => {
            return grant_ability(catalog, current, contribution, *ordinal);
        }
        StaticOperation::GrantActivatedAbilitiesFromCraftedExile
        | StaticOperation::GrantActivatedAbilitiesFromLinkedExile
        | StaticOperation::GrantActivatedAbilitiesFromAllGraveyards
            if phase == Phase::Ability =>
        {
            return material_abilities::apply(query, object, current, contribution);
        }
        StaticOperation::GrantActivatedAbilitiesFromAllGraveyards
        | StaticOperation::GrantActivatedAbilitiesFromSet { .. }
        | StaticOperation::GrantKeywordsFromSet { .. }
        | StaticOperation::SetCreatureTypesFromSet { .. }
        | StaticOperation::GrantActivatedAbilitiesFromLinkedExile
        | StaticOperation::GrantActivatedAbilitiesFromCraftedExile => {}
        StaticOperation::ModifyAttachedPowerToughnessHalfControllerBasicLands(land_type)
            if phase == Phase::Modifier =>
        {
            return apply_attached_basic_land_power_toughness(
                query,
                current,
                contribution,
                *land_type,
            );
        }
        StaticOperation::ModifyAttachedPowerToughnessSnowLands if phase == Phase::Modifier => {
            return apply_attached_snow_land_power_toughness(query, object, current);
        }
        operation @ StaticOperation::ModifyPowerToughnessByOtherControlledSubtype { .. }
            if phase == Phase::Modifier =>
        {
            return super::selected_count::apply(query, current, contribution.source, operation);
        }
        StaticOperation::ModifyPowerToughnessByValue {
            power,
            toughness,
            fixed_power,
            fixed_toughness,
        } if phase == Phase::Modifier => {
            let delta = PowerToughnessDelta {
                power: CheckedI64::new(*power),
                toughness: CheckedI64::new(*toughness),
            };
            let fixed = PowerToughnessDelta {
                power: CheckedI64::new(*fixed_power),
                toughness: CheckedI64::new(*fixed_toughness),
            };
            return value_scaled::apply(query, current, contribution, delta, fixed);
        }
        operation @ StaticOperation::ModifyPowerToughnessByCount { .. }
            if phase == Phase::Modifier =>
        {
            return super::count_scaled::apply_scaled(
                query,
                current,
                contribution.source,
                object,
                operation,
            );
        }
        operation if noops::is_non_characteristic(operation) => {}
        _ => unreachable!("unclassified characteristic operation"),
    }
    Ok(false)
}
