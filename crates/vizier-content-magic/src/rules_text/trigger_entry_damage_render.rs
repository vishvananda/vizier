use vizier_rules::{ProposalKind, ValueType};

use super::super::decode::ProgramDecoder;
use super::super::fragments::{TokenBuilder, source_subject, target_phrase};
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use super::number;
use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, TargetChooser,
    TargetPredicate, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

/// Decode the fixed damage and printed recipient from the same compiled
/// program that the renderer checks. The class report uses this typed reading.
#[must_use]
pub fn decode_source_entry_damage(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<(&'static str, i64)> {
    let mechanic = catalog
        .registries
        .mechanics
        .get(ability.mechanic)?
        .external_id
        .as_str();
    let recipient = match mechanic {
        "trigger.source_entry_controller_damage" => "you",
        "trigger.source_entry_target_damage" => match ability.targets.as_slice() {
            [target] if target.predicate == TargetPredicate::Any => "any_target",
            [target] if target.predicate == TargetPredicate::PlayerOrPlaneswalker => {
                "target_player_or_planeswalker"
            }
            [target] if target.predicate == TargetPredicate::OpponentPlayer => "target_opponent",
            [target]
                if target.predicate
                    == TargetPredicate::PermanentTypes(vec![
                        catalog.registries.card_types.id_for("Creature")?,
                    ]) =>
            {
                "target_creature"
            }
            _ => return None,
        },
        _ => return None,
    };
    let decoder = ProgramDecoder::new(
        ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))?,
    )
    .ok()?;
    let [damage_recipient, amount] = decoder.proposal(ProposalKind::Damage).ok()? else {
        return None;
    };
    if recipient == "you" {
        decoder.require_player_parameter(*damage_recipient).ok()?;
    } else {
        decoder.require_validated_target(*damage_recipient).ok()?;
    }
    let crate::NumberExpr::Constant(amount) = decoder.number(*amount).ok()? else {
        return None;
    };
    (amount > 0).then_some((recipient, amount))
}

pub(crate) fn render_source_entry_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .is_some_and(|mechanic| mechanic.external_id == "trigger.source_entry_each_opponent_damage")
    {
        return super::super::each_opponent_damage_render::render_entry(catalog, face, ability);
    }
    if ability.targets.is_empty() {
        super::damage::render_source_entry_controller_damage(catalog, face, ability)
    } else if let [target] = ability.targets.as_slice()
        && super::entry_divided_damage::is_divided_damage_group(target)
    {
        super::entry_divided_damage::render(catalog, face, ability)
    } else {
        render_source_entry_target_damage(catalog, face, ability)
    }
}

pub(crate) fn render_source_entry_target_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(invalid("source damage trigger"))?;
    let (lead, event) = match (trigger.event, trigger.from_zone, trigger.to_zone) {
        (TriggerEventKind::ZoneChange, None, Some(AbilityZone::Battlefield)) => {
            ("When ", " enters")
        }
        (TriggerEventKind::ZoneChange, Some(AbilityZone::Battlefield), None) => {
            ("When ", " leaves the battlefield")
        }
        (TriggerEventKind::AttackersDeclared, None, None) => ("Whenever ", " attacks"),
        _ => return Err(invalid("source damage event")),
    };
    if trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::Any
        || !trigger.additional_events.is_empty()
    {
        return Err(invalid("exact source damage trigger"));
    }
    let [target] = ability.targets.as_slice() else {
        return Err(invalid("one entry damage target"));
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || target.maximum_source_counter.is_some()
        || target.chooser != TargetChooser::AbilityController
    {
        return Err(invalid("required entry damage target"));
    }
    let decoder = ProgramDecoder::new(
        ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .ok_or(invalid("entry damage resolution program"))?,
    )?;
    let [target_register, amount] = decoder.proposal(ProposalKind::Damage)? else {
        return Err(invalid("entry target damage proposal"));
    };
    if target_register.value_type != ValueType::Target {
        return Err(invalid("entry target parameter"));
    }
    decoder.require_validated_target(*target_register)?;
    let mut output = TokenBuilder::default();
    output.text(lead);
    if let Some(filter) = &trigger.object_filter {
        let source =
            super::entry_damage_source::source_name(&catalog.registries.card_types, Some(filter))
                .ok_or(invalid("entry damage source"))?;
        output.text("this ");
        output.text(source);
    } else {
        output.extend(source_subject(catalog, face, ability, false));
    }
    output.text(event);
    if let Some(count) = super::super::object_count_render::target_damage(catalog, decoder.program)
    {
        output.text(", it");
        count.append_damage(&mut output, catalog, target)?;
        return Ok(output.finish());
    }
    output.text(", it deals ");
    output.token(number(decoder.number(*amount)?));
    output.text(" damage to ");
    if target.predicate == TargetPredicate::Any {
        output.text("any target");
    } else {
        output.text("target ");
        output.extend(target_phrase(catalog, target)?);
    }
    output.text(".");
    Ok(output.finish())
}

fn invalid(shape: &'static str) -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(shape)
}
