//! Decodes the canonical captured-object return-to-owner-hand program.
use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, indefinite_article_for_text, source_subject};
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog, TargetPredicate,
    TriggerCapture, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, QueryKind, ValueType};

pub(super) fn validate_program(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "zone-change return resolution",
        ))?;
    if *program
        == crate::zone_change_return::program(crate::zone_change_return::Destination::OwnerHand)
    {
        return Ok(());
    }
    if crate::attached_source_return::is_program(program, false) {
        return Ok(());
    }
    // Previously published programs remain renderable; new captured-object
    // returns use the exact-incarnation program above.
    if program.kind != ProgramKind::TriggerResolution || !program.captures.is_empty() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "owner-hand trigger program kind",
        ));
    }
    let [subject, controller] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "zone-change return parameters",
        ));
    };
    let [
        Operation::Query {
            out: current,
            kind: QueryKind::CurrentObject,
            inputs: current_inputs,
        },
        Operation::AsTarget { out: target, input },
        Operation::Query {
            out: owner,
            kind: QueryKind::Owner,
            inputs: owner_inputs,
        },
        Operation::ResolveRegion {
            out: hand,
            kind: vizier_rules::RegionKind::Hand,
            owner: Some(region_owner),
        },
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: move_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "zone-change return operations",
        ));
    };
    if subject.value_type != ValueType::Object
        || controller.value_type != ValueType::Player
        || current.value_type != ValueType::Object
        || target.value_type != ValueType::Target
        || owner.value_type != ValueType::Player
        || hand.value_type != ValueType::Region
        || current_inputs.as_slice() != [*subject]
        || input != current
        || owner_inputs.as_slice() != [*target]
        || region_owner != owner
        || move_inputs.as_slice() != [*target, *hand, *controller]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "zone-change return operands",
        ));
    }
    Ok(())
}

fn validate_trigger(
    ability: &AbilityDefinition,
) -> Result<&crate::TriggerDefinition, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("source Aura graveyard return contract");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.captures != [TriggerCapture::ZoneChangeSuccessor]
        || !trigger.additional_events.is_empty()
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.exclude_source
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || ability.programs.condition.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(invalid());
    }
    Ok(trigger)
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = validate_trigger(ability)?;
    if trigger.subject != TriggerSubject::Source
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source return trigger",
        ));
    }
    validate_program(catalog, ability)?;
    Ok(vec![RulesTextToken::Text(
        "When this Aura is put into a graveyard from the battlefield, return it to its owner's hand.".to_owned()
    )])
}

pub(super) fn render_attached_land(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = validate_trigger(ability)?;
    let land = catalog.registries.card_types.id_for("Land").ok_or(
        RulesTextErrorKind::MissingSemanticToken(crate::SemanticTokenKind::CardType),
    )?;
    if trigger.subject != TriggerSubject::AttachedObject
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::DiesOrExiled
        || trigger.object_filter != Some(crate::TargetPredicate::PermanentTypes(vec![land]))
        || ability
            .traits
            .contains(&crate::AbilityTrait::OptionalResolution)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached land return trigger",
        ));
    }
    validate_program(catalog, ability)?;
    Ok(vec![
        RulesTextToken::Text("When enchanted ".to_owned()),
        RulesTextToken::CardType(land, super::token::TermCase::Lowercase),
        RulesTextToken::Text(" dies, return that card to its owner's hand.".to_owned()),
    ])
}

pub(super) fn render_controlled_subtype_entry(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("controlled subtype entry source return");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let Some(TargetPredicate::PermanentSubtypes(subtypes)) = &trigger.object_filter else {
        return Err(invalid());
    };
    let [subtype] = subtypes.as_slice() else {
        return Err(invalid());
    };
    let word = catalog
        .registries
        .subtypes
        .get(*subtype)
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || !ability.resolution_objects.is_empty()
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.subject != TriggerSubject::Any
        || trigger.exclude_source
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || !trigger.captures.is_empty()
        || !trigger.additional_events.is_empty()
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
    {
        return Err(invalid());
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    ProgramDecoder::new(program)?.zone_move_source_in(ProgramKind::TriggerResolution)?;
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.text(indefinite_article_for_text(&word.external_id));
    output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
    output.text(" you control enters, return ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(" to its owner's hand.");
    Ok(output.finish())
}
