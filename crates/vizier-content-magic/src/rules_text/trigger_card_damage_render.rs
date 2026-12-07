use vizier_rules::{DurationKind, ValueType};

use crate::{
    AbilityDefinition, DefinitionCatalog, StaticOperation, TargetPredicate, TriggerControllerScope,
    TriggerEventKind, decode_static_operation,
};

use super::super::fragments::{TokenBuilder, append_power_toughness_modifier};
use super::super::token::{RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render_combat_damage_pump(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = super::trigger(ability)?;
    if trigger.event != TriggerEventKind::CombatBlock
        || trigger.subject != crate::TriggerSubject::Any
        || trigger.object_filter != Some(TargetPredicate::CreatureDealtDamageThisTurn)
        || trigger.step.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.captures.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "damaged-creature combat pump trigger",
        ));
    }
    let [pump_id, keyword_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat pump and keyword contributions",
        ));
    };
    let pump = catalog
        .program(*pump_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "combat pump contribution",
        ))?;
    let StaticOperation::ModifyCapturedPowerToughness {
        target_capture,
        power_capture,
        toughness_capture,
    } = decode_static_operation(pump)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("combat pump contribution"))?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat pump operation",
        ));
    };
    let keyword = catalog
        .program(*keyword_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "combat keyword contribution",
        ))?;
    let StaticOperation::GrantCapturedKeyword {
        target_capture: keyword_target,
        keyword_capture,
    } = decode_static_operation(keyword)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("combat keyword contribution"))?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat keyword operation",
        ));
    };
    if target_capture != keyword_target {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat pump keyword target",
        ));
    }
    let decoder = super::decoder(catalog, ability)?;
    decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    decoder.require_capture(target_capture, ValueType::Target)?;
    let power = decoder.captured_number(power_capture)?;
    let toughness = decoder.captured_number(toughness_capture)?;
    let keyword = decoder.captured_keyword(keyword_capture)?;
    let keyword = catalog
        .registries
        .keywords
        .id_for(keyword.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            super::super::SemanticTokenKind::Keyword,
        ))?;
    let mut output = TokenBuilder::default();
    output.text("Whenever this creature blocks or becomes blocked by a creature that has been dealt damage this turn, this creature gets ");
    append_power_toughness_modifier(&mut output, power, toughness);
    output.text(" and gains ");
    output.token(RulesTextToken::Keyword(keyword, TermCase::Lowercase));
    output.text(" until end of turn.");
    Ok(output.finish())
}

pub(super) fn render_source_leaves_mass_damage_subtype(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = super::trigger(ability)?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != crate::TriggerSubject::Source
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.captures.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-leaves subtype damage trigger",
        ));
    }
    let decoder = super::decoder(catalog, ability)?;
    let (amount, subtype) = decoder.mass_creature_subtype_damage()?;
    let subtype = catalog.registries.subtypes.id_for(&subtype).ok_or(
        RulesTextErrorKind::MissingSemanticToken(super::super::SemanticTokenKind::Subtype),
    )?;
    let mut output = TokenBuilder::default();
    output.text("When this Aura leaves the battlefield, it deals ");
    output.token(super::number_expr(amount));
    output.text(" damage to each ");
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text(" creature.");
    Ok(output.finish())
}
