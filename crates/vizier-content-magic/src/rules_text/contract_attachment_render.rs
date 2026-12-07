use vizier_rules::ActionKind;

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, ActivationTiming,
    DefinitionCatalog, RulesTextToken, SemanticTokenKind, TargetPredicate,
};

use super::{
    ProgramDecoder, RulesTextErrorKind, TokenBuilder, ability_activation_prefix, mana_cost_tokens,
    target_phrase,
};

pub(super) fn render_equip(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
    output: &mut TokenBuilder,
) -> Result<(), RulesTextErrorKind> {
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("Equip activation"))?;
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape("Equip target"));
    };
    let creature = catalog.registries.card_types.id_for("Creature");
    if ability.kind != AbilityKind::Activated
        || !ability.traits.contains(&AbilityTrait::Equip)
        || activation.timing != ActivationTiming::Sorcery
        || !matches!(&target.predicate,
            TargetPredicate::PermanentCharacteristics {
                required_types,
                controller: crate::TargetControllerRelation::SourceController,
                ..
            } if creature.is_some_and(|creature| required_types == &[creature]))
        || target.minimum != 1
        || target.maximum != 1
    {
        return Err(RulesTextErrorKind::InvalidProgramShape("Equip contract"));
    }
    let [action_target] = decoder.unique_action(ActionKind::AttachSourceToTarget)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape("Equip action"));
    };
    decoder.require_validated_target(*action_target)?;
    let cost = activation
        .mana_cost
        .ok_or(RulesTextErrorKind::InvalidProgramShape("Equip mana cost"))?;
    output.text("Equip ");
    output.extend(mana_cost_tokens(catalog, cost)?);
    Ok(())
}

pub(super) fn render_aura_attach_to_other_creature(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one other-creature Aura target",
        ));
    };
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::MissingSemanticToken(SemanticTokenKind::CardType),
    )?;
    if ability.kind != AbilityKind::Activated
        || ability.activation.is_none()
        || target.predicate
            != TargetPredicate::PermanentTypesOtherThanAttachedObject(vec![creature])
        || target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.chooser != crate::TargetChooser::AbilityController
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "other-creature Aura attachment contract",
        ));
    }
    let [action_target] = decoder.unique_action(ActionKind::AttachSourceToTarget)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one Aura attachment action",
        ));
    };
    decoder.require_validated_target(*action_target)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Attach this Aura to target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(".");
    Ok(output.finish())
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
    output: &mut TokenBuilder,
) -> Result<(), RulesTextErrorKind> {
    if let Some(host) = crate::aura_reattachment::host_policy(catalog, ability) {
        if ability.activation.is_some() {
            output.extend(ability_activation_prefix(catalog, face, ability)?);
        }
        output.text("Attach target ");
        output.extend(target_phrase(catalog, &ability.targets[0])?);
        output.text(if host.shares_original_type {
            " to another permanent of that type."
        } else {
            " to another creature."
        });
        return Ok(());
    }
    let [aura, target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "Aura and creature attachment targets",
        ));
    };
    let TargetPredicate::PermanentAttachedToTypes {
        required_subtypes,
        attached_to_types,
    } = &aura.predicate
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "Aura and creature attachment predicates",
        ));
    };
    let same_type = matches!(
        &target.predicate,
        TargetPredicate::PermanentTypesMatchingTarget {
            target_group: 1,
            matching_types,
        } if matching_types == attached_to_types
    );
    let ordinary_creature = matches!(&target.predicate, TargetPredicate::PermanentTypes(_));
    if required_subtypes.len() != 1
        || catalog
            .registries
            .subtypes
            .id_for("Aura")
            .is_none_or(|aura_subtype| required_subtypes[0] != aura_subtype)
        || (!same_type && !ordinary_creature)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "Aura and attachment destination predicates",
        ));
    }
    let [action_aura, action_target] = decoder.unique_action(ActionKind::AttachTargetToTarget)?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one attachment action with both targets",
        ));
    };
    decoder.require_validated_target(*action_aura)?;
    decoder.require_validated_target(*action_target)?;
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Attach target ");
    output.extend(target_phrase(catalog, aura)?);
    if same_type {
        output.text(" to another permanent of that type");
    } else {
        output.text(" to another ");
        output.extend(target_phrase(catalog, target)?);
    }
    output.text(".");
    Ok(())
}
