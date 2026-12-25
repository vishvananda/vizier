fn render_post_entry_operation(
    renderer: &super::render::RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    contribution: Option<&StaticContribution>,
    operation: StaticOperation,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    match operation {
        StaticOperation::AnimateBasicLand {
            power,
            toughness,
            color,
        } => render_animate_basic_land(
            catalog,
            contribution.map(|value| &value.selector),
            power,
            toughness,
            color,
        ),
        StaticOperation::AnimateNoncreatureArtifactManaValue { .. } => {
            render_noncreature_artifact_animation(
                catalog,
                contribution.map(|value| &value.selector),
            )
        }
        StaticOperation::RemoveAllAbilities { .. } => {
            render_remove_all_abilities(catalog, contribution)
        }
        StaticOperation::ModifyAttachedPowerToughnessHalfControllerBasicLands(land_type) => {
            render_attached_half_land_count(
                catalog,
                contribution.map(|value| &value.selector),
                land_type,
            )
        }
        StaticOperation::ModifyAttachedPowerToughnessSnowLands => {
            Ok(render_attached_snow_land_power_toughness())
        }
        operation @ (StaticOperation::ModifyPowerToughnessByOtherControlledSubtype { .. }
        | StaticOperation::ModifyPowerToughnessByCount { .. }) => count_scaled::render(
            catalog,
            operation,
            contribution.map(|value| &value.selector),
        ),
        StaticOperation::CounterBackedSelfPrevention { counter } => {
            Ok(render_counter_prevention(catalog, face, counter))
        }
        StaticOperation::ModifyPowerToughness {
            keyword: Some(GrantedKeyword::BandsWithOther),
            ..
        } => Ok(banding::render_bands_with_other(face)),
        StaticOperation::ModifyPowerToughness {
            keyword: Some(GrantedKeyword::BandsWithOtherLegendary),
            ..
        } => banding::render_legendary_bands_with_other(
            catalog,
            contribution.map(|value| &value.selector),
        ),
        StaticOperation::ModifyPowerToughness {
            power,
            toughness,
            keyword,
        } => render_modifier(
            renderer,
            catalog,
            (face, ability),
            contribution.map(|value| &value.selector),
            (power, toughness, keyword),
            contribution.and_then(|value| value.condition.as_ref()),
            ModifierWording::from_mechanic(
                catalog
                    .registries
                    .mechanics
                    .get(ability.mechanic)
                    .map(|mechanic| mechanic.external_id.as_str()),
            ),
        ),
        operation @ StaticOperation::ModifyPowerToughnessBySourceCounters { .. } => {
            render_source_counter_modifier(catalog, contribution, &operation)
        }
        StaticOperation::ModifyPowerToughnessByOpponentCounters {
            counter,
            power,
            toughness,
        } => opponent_counter::render(catalog, contribution, counter, power, toughness),
        StaticOperation::DefinePowerToughness { power, toughness } => {
            render_characteristic_operation(
                face,
                ability,
                contribution,
                power.as_ref(),
                toughness.as_ref(),
            )
        }
        StaticOperation::SetControllerToSourceController => {
            control::render(catalog, contribution.map(|value| &value.selector))
        }
        operation @ (StaticOperation::ProtectionFromColor { .. }
        | StaticOperation::ProtectionFromChosenColor { .. }) => {
            control::render_protection_operation(
                catalog,
                contribution.map(|value| &value.selector),
                &operation,
            )
        }
        operation @ (StaticOperation::ProtectionFromMulticolored { .. }
        | StaticOperation::ProtectionFromObjects { .. }
        | StaticOperation::ProtectionFromSharedColors { .. }) => {
            protection_multicolored::render_operation(catalog, contribution, &operation)
        }
        StaticOperation::ProtectionKeepsAttachments(kept) => render_attached_rule(
            catalog,
            contribution.map(|value| &value.selector),
            match kept {
                crate::KeptAttachments::GrantingAura => "'s protection doesn't remove this Aura.",
                crate::KeptAttachments::Auras => "'s protection doesn't remove Auras.",
                crate::KeptAttachments::ControllersAurasAndEquipment => {
                    "'s protection doesn't remove Auras and Equipment you control that are \
                     already attached."
                }
            },
        ),
        StaticOperation::BlockableOnlyByWalls => {
            render_blockable_only_by_walls(catalog, contribution.map(|value| &value.selector))
        }
        StaticOperation::CantAttackUnlessControllerSacrificesLand => {
            render_attack_land_sacrifice(catalog, contribution.map(|value| &value.selector))
        }
        StaticOperation::CanAttackAsThoughNoDefender => render_attached_rule(
            catalog,
            contribution.map(|value| &value.selector),
            " can attack as though it didn't have defender.",
        ),
        StaticOperation::CanAttackAsThoughHaste => render_attached_rule(
            catalog,
            contribution.map(|value| &value.selector),
            " can attack as though it had haste.",
        ),
        StaticOperation::CanAttackAsThoughHasteUnlessEnteredThisTurn => {
            Ok(render_haste_unless_entered(catalog, face))
        }
        StaticOperation::MustBeBlockedIfAble => Ok(vec![RulesTextToken::Text(
            "This creature must be blocked if able.".to_owned(),
        )]),
        StaticOperation::MustBeBlockedByAllAble => render_attached_rule(
            catalog,
            contribution.map(|value| &value.selector),
            " must be blocked by all creatures able to do so.",
        ),
        StaticOperation::MustBeBlockedByAllFlying => {
            Ok(super::static_flying_blocking_render::render())
        }
        StaticOperation::OpponentsMustChooseFlagbearer => flagbearer_rule::render(catalog),
        StaticOperation::CantBeBlockedByPermanentTypes { permanent_types } => {
            render_selected_cant_be_blocked_by_types(
                catalog,
                contribution.map(|value| &value.selector),
                &permanent_types,
            )
        }
        StaticOperation::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent => {
            owner_bound_evasion::render(catalog, contribution.map(|value| &value.selector))
        }
        StaticOperation::CantBeBlockedByColors(colors) => {
            color_evasion::render_selected(catalog, contribution, &colors)
        }
        StaticOperation::CantBeTargetedByPermanentTypes {
            origin,
            permanent_types,
        } => render_targeting_restriction(
            catalog,
            contribution.map(|value| &value.selector),
            origin,
            &permanent_types,
        ),
        StaticOperation::CantBeTargetedByColor { origin, color } => {
            render_color_targeting_restriction(catalog, contribution, origin, color)
        }
        StaticOperation::SetBasicLandType(land_type) => basic_land::render_basic_land_type(
            catalog,
            contribution.map(|value| &value.selector),
            land_type,
        ),
        StaticOperation::SetNonbasicLandType(land_type) => render_nonbasic(catalog, land_type),
        StaticOperation::SetAttachedChosenBasicLandType => {
            ice::render_attached_chosen_basic_land_type(
                catalog,
                contribution.map(|value| &value.selector),
            )
        }
        StaticOperation::SetToSourceChosenColor => {
            attached_chosen_color::render(catalog, contribution.map(|value| &value.selector))
        }
        StaticOperation::GrantCapturedLandTypeLandwalk { .. } => Ok(vec![RulesTextToken::Text(
            "landwalk of the chosen land type".to_owned(),
        )]),
        StaticOperation::GrantAbility { .. } => renderer.render_granted_ability_tokens(ability),
        StaticOperation::GrantActivatedAbilitiesFromAllGraveyards => {
            Ok(graveyard_ability::render())
        }
        StaticOperation::GrantActivatedAbilitiesFromSet { .. } => Ok(vec![RulesTextToken::Text(
            "all activated abilities of the described objects".to_owned(),
        )]),
        StaticOperation::GrantKeywordsFromSet { .. } => Ok(vec![RulesTextToken::Text(
            "the listed keywords of the described objects".to_owned(),
        )]),
        StaticOperation::SetCreatureTypesFromSet { .. } => Ok(vec![RulesTextToken::Text(
            "the creature types of the described card".to_owned(),
        )]),
        _ => Err(RulesTextErrorKind::InvalidProgramShape(
            "supported canonical static wording",
        )),
    }
}
