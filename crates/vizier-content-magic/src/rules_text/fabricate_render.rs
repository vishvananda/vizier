//! Decode the whole program and Servo definition before emitting the keyword.
use super::fragments::TokenBuilder;
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog, NumberExpr,
    TriggerEventKind, TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("fabricate entry choice and Servo");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || !ability.targets.is_empty()
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || !trigger.additional_events.is_empty()
        || trigger.intervening_condition.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.observation_condition.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.controller_scope != crate::TriggerControllerScope::Any
        || !trigger.captures.is_empty()
        || ability.activation.is_some()
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let amount = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .and_then(crate::fabricate_program::decode)
        .ok_or_else(invalid)?;
    let [token] = ability.token_definitions.as_slice() else {
        return Err(invalid());
    };
    let token = catalog.token(*token).ok_or_else(invalid)?;
    let artifact = catalog
        .registries
        .card_types
        .id_for("Artifact")
        .ok_or_else(invalid)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    let servo = catalog
        .registries
        .subtypes
        .id_for("Servo")
        .ok_or_else(invalid)?;
    if token.colors.bits() != 0
        || token.power != Some(NumberExpr::Constant(1))
        || token.toughness != Some(NumberExpr::Constant(1))
        || token.type_line.card_types != [artifact, creature]
        || token.type_line.subtypes != [servo]
        || !token.type_line.supertypes.is_empty()
        || !token.abilities.is_empty()
        || !token.keywords.is_empty()
        || token.transform_into.is_some()
        || catalog
            .registries
            .card_names
            .get(token.name)
            .is_none_or(|name| name.external_id != "Servo Token")
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("Fabricate ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(amount),
        style: NumberStyle::Digits,
    }));
    let mechanic = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .ok_or_else(invalid)?;
    if mechanic.external_id.ends_with(".reminder") {
        output.text(" (When this creature enters, put ");
        quantity(&mut output, amount, "a");
        output.text(if amount == 1 {
            " +1/+1 counter on it or create "
        } else {
            " +1/+1 counters on it or create "
        });
        quantity(&mut output, amount, "a");
        output.text(if amount == 1 {
            " 1/1 colorless Servo artifact creature token.)"
        } else {
            " 1/1 colorless Servo artifact creature tokens.)"
        });
    }
    Ok(output.finish())
}

fn quantity(output: &mut TokenBuilder, amount: i64, singular: &str) {
    if amount == 1 {
        output.text(singular);
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(amount),
            style: NumberStyle::Word,
        }));
    }
}
