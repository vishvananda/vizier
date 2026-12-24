pub(super) fn attached_aura_target<'a>(
    catalog: &'a DefinitionCatalog,
    face: AbilitySource<'_>,
) -> Result<&'a TargetGroupDefinition, RulesTextErrorKind> {
    let aura = face
        .abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .chain(
            face.abilities
                .iter()
                .filter_map(|id| catalog.ability(*id))
                .filter_map(|ability| crate::licid::enchant_ability(catalog, ability)),
        )
        .find(|ability| {
            catalog
                .registries
                .mechanics
                .get(ability.mechanic)
                .is_some_and(|mechanic| {
                    matches!(
                        mechanic.external_id.as_str(),
                        "attachment.aura" | "attachment.aura_graveyard_card"
                    ) || (mechanic.external_id == "oracle.enchant"
                        && ability.kind == crate::AbilityKind::Spell
                        && ability.traits.contains(&crate::AbilityTrait::AuraSpell))
                })
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached-object Aura definition",
        ))?;
    aura.targets
        .first()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("Aura target"))
}

pub(super) fn attached_target_card_type(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
) -> Result<crate::CardTypeId, RulesTextErrorKind> {
    let predicate = &attached_aura_target(catalog, face)?.predicate;
    if matches!(predicate, TargetPredicate::CreaturePowerAtMost(_)) {
        return catalog.registries.card_types.id_for("Creature").ok_or(
            RulesTextErrorKind::MissingSemanticToken(super::SemanticTokenKind::CardType),
        );
    }
    let Some(types) = (match predicate {
        TargetPredicate::PermanentTypes(types)
        | TargetPredicate::SourceControllerPermanentTypes(types) => Some(types),
        TargetPredicate::PermanentCharacteristics {
            required_types,
            required_subtypes,
            required_keywords,
            required_colors,
            excluded_types,
            excluded_colors,
            excluded_supertypes,
            excluded_subtypes,
            excluded_keywords,
            owner,
            nontoken,
            attacking,
            exclude_source,
            comparisons,
            ..
        } if !required_types.is_empty()
            && required_subtypes.is_empty()
            && required_keywords.is_empty()
            && required_colors.is_empty()
            && excluded_types.is_empty()
            && excluded_colors.is_empty()
            && excluded_supertypes.is_empty()
            && excluded_subtypes.is_empty()
            && excluded_keywords.is_empty()
            && *owner == crate::TargetOwnerRelation::Any
            && !*nontoken
            && attacking.is_none()
            && !exclude_source
            && comparisons.is_empty() =>
        {
            Some(required_types)
        }
        _ => None,
    }) else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "Aura permanent-type target",
        ));
    };
    let [card_type] = types.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one Aura permanent type",
        ));
    };
    Ok(*card_type)
}

pub(super) fn append_attached_tap_limit(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    tokens: &mut Vec<RulesTextToken>,
) -> Result<(), RulesTextErrorKind> {
    if ability.activation.as_ref().is_some_and(|activation| {
        activation.conditions.iter().any(|condition| {
            condition.value == crate::ActivationConditionValue::AttachedObjectIsWhite
        })
    }) {
        return Ok(());
    }
    let mut output = TokenBuilder::default();
    output.text(" Activate only if ");
    output.extend(attached_subject(catalog, face, false)?);
    output.text(" is untapped.");
    tokens.extend(output.finish());
    Ok(())
}
