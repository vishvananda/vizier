use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};
use vizier_rules::{ActionKind, Operation, Register, ValueType};

use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_verb(catalog, face, ability, "Transform")
}

pub(super) fn render_convert(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_verb(catalog, face, ability, "Convert")
}

fn render_verb(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    verb: &str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let Some(activation) = ability.activation.as_ref() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "transform activation",
        ));
    };
    if ability.kind != AbilityKind::Activated || !ability.targets.is_empty() {
        return Err(RulesTextErrorKind::InvalidProgramShape("transform source"));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape("transform program"))?;
    if program.parameters != [Register::new(0, ValueType::Target)]
        || program.operations.as_slice()
            != [
                Operation::ApplyAction {
                    kind: ActionKind::TransformObject,
                    inputs: vec![Register::new(0, ValueType::Target)],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "transform source action",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    let subject = if matches!(face.id, crate::AbilityOwner::Token(_)) {
        "token"
    } else if verb == "Convert"
        && !catalog
            .registries
            .card_types
            .id_for("Creature")
            .is_some_and(|id| face.type_line.card_types.contains(&id))
    {
        "permanent"
    } else {
        "creature"
    };
    if verb == "Convert"
        && (ability
            .traits
            .contains(&crate::AbilityTrait::CardNameSelfReference)
            || ability
                .traits
                .contains(&crate::AbilityTrait::ShortCardNameSelfReference))
    {
        output.text(format!("{verb} "));
        output.extend(super::fragments::source_subject(
            catalog, face, ability, false,
        ));
        output.text(".");
    } else {
        output.text(format!("{verb} this {subject}."));
    }
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

pub(super) fn controlled_entry(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    use crate::{
        AbilityZone, SourceTapCondition, TargetPredicate, TriggerActivationCostFilter,
        TriggerActivationKindFilter, TriggerCapture, TriggerControllerScope, TriggerEventKind,
        TriggerSubject, ZoneChangeReasonFilter,
    };
    let invalid = || RulesTextErrorKind::InvalidProgramShape("controlled entry transform");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let Some(TargetPredicate::PermanentSubtypes(subtypes)) = &trigger.object_filter else {
        return Err(invalid());
    };
    let [subtype] = subtypes.as_slice() else {
        return Err(invalid());
    };
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id));
    if ability.kind != AbilityKind::Triggered
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || ability.activation.is_some()
        || !ability.additional_costs.is_empty()
        || ability.mode_choice.is_some()
        || ability.resolution_object_choice.is_some()
        || ability.resolution_number_choice.is_some()
        || ability.resolution_subgame.is_some()
        || !ability.resolution_objects.is_empty()
        || !ability.resolution_mana_spend_restrictions.is_empty()
        || !ability.static_contributions.is_empty()
        || !ability.token_definitions.is_empty()
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || trigger.event != TriggerEventKind::ZoneChange
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.subject != TriggerSubject::Any
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.exclude_source
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || trigger.captures != [TriggerCapture::ZoneChangeSuccessor]
        || program != Some(&crate::convert_program::optional_entered_object())
    {
        return Err(invalid());
    }
    let name = catalog
        .registries
        .subtypes
        .get(*subtype)
        .ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.text(super::fragments::indefinite_article_for_text(
        &name.external_id,
    ));
    output.token(RulesTextToken::Subtype(
        *subtype,
        super::token::TermCase::Canonical,
    ));
    output.text(" you control enters, you may transform it.");
    Ok(output.finish())
}
