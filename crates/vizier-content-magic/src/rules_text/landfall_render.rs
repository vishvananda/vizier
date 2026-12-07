use vizier_rules::{ActionKind, DurationKind, ProposalKind};

use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, NumberExpr,
    SourceTapCondition, TargetPredicate, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, append_power_toughness_modifier, object_subject};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};

pub(super) fn require_land_entry(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("landfall trigger"))?;
    let land_type = catalog.registries.card_types.id_for("Land").ok_or(
        RulesTextErrorKind::InvalidProgramShape("landfall land type"),
    )?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || !matches!(&trigger.object_filter, Some(TargetPredicate::PermanentTypes(types)) if types.as_slice() == [land_type])
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.exclude_source
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || !trigger.captures.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "landfall trigger axes",
        ));
    }
    Ok(())
}

pub(super) fn render_land_entry_life(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    require_land_entry(catalog, ability)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "landfall resolution",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let (optional, amount) = if program.operations.iter().any(|operation| {
        matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: ActionKind::OptionalLifeGain,
                ..
            }
        )
    }) {
        (true, decoder.optional_life_gain()?)
    } else {
        let [player, amount] = decoder.proposal(ProposalKind::LifeChange)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "landfall life proposal",
            ));
        };
        decoder.require_player_parameter(*player)?;
        let NumberExpr::Constant(value) = decoder.number(*amount)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "landfall life amount",
            ));
        };
        (false, value)
    };
    if amount <= 0 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "positive landfall life",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Landfall — Whenever a land you control enters, you ");
    if optional {
        output.text("may ");
    }
    output.text("gain ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(amount),
        style: NumberStyle::Digits,
    }));
    output.text(" life.");
    Ok(output.finish())
}

pub(super) fn render_land_entry_pump(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    require_land_entry(catalog, ability)?;
    let (power, toughness) = super::source_combat_pump_render::captured_pump_modifier(
        catalog,
        ability,
        &DurationKind::UntilEndOfTurn,
    )?;
    let mut output = TokenBuilder::default();
    if catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .is_some_and(|entry| entry.external_id == "trigger.landfall_source_pump")
    {
        output.text("Landfall — ");
    }
    output.text("Whenever a land you control enters, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" gets ");
    append_power_toughness_modifier(&mut output, power, toughness);
    output.text(" until end of turn.");
    Ok(output.finish())
}
