//! Source-blind decoding of the cast's composed continuous effect.
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, DefinitionCatalog, StaticOperation, TargetChooser,
    TriggerEventKind, TriggerSubject, decode_static_operation,
};
use vizier_rules::{Operation, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("cast temporary control and abilities");
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let each = target.chooser == TargetChooser::AbilityControllerForEachOpponent;
    let trigger = crate::TriggerDefinition {
        event: TriggerEventKind::SpellCast,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: crate::SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        condition_program: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: crate::TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: TriggerSubject::Source,
        captures: Vec::new(),
        observation_condition: None,
    };
    if !crate::ability_contract::unstaged_metadata(ability)
        || ability.kind != AbilityKind::Triggered
        || ability.active_zones.zones.as_slice() != [AbilityZone::Stack]
        || ability.trigger.as_deref() != Some(&trigger)
        || ability.traits
            != std::collections::BTreeSet::from([crate::AbilityTrait::TriggeredAbility])
        || ability.programs
            != (crate::AbilityPrograms {
                resolution: ability.programs.resolution,
                continuous: ability.programs.continuous.clone(),
                ..crate::AbilityPrograms::default()
            })
        || !ability.static_contributions.is_empty()
        || (!each && target.chooser != TargetChooser::AbilityController)
        || !target.distinct
        || target.minimum != u16::from(!each)
        || target.maximum != 1
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let mut base = None;
    let mut words = Vec::new();
    let mut control = false;
    for id in &ability.programs.continuous {
        match decode_static_operation(catalog.program(*id).ok_or_else(invalid)?)
            .map_err(|_| invalid())?
        {
            StaticOperation::SetCapturedController {
                target_capture: 0,
                controller_capture: 1,
            } if !control => control = true,
            StaticOperation::SetCapturedBasePowerToughness {
                target_capture: 0,
                power_capture: 2,
                toughness_capture: Some(3),
            } if base.is_none() => {
                let value = |index| {
                    program
                        .operations
                        .iter()
                        .find_map(|operation| match operation {
                            Operation::ConstInt { out, value }
                                if out.index == index && out.value_type == ValueType::Int =>
                            {
                                Some(*value)
                            }
                            _ => None,
                        })
                };
                base = Some((value(6).ok_or_else(invalid)?, value(7).ok_or_else(invalid)?));
            }
            StaticOperation::GrantKeyword {
                target_capture: 0,
                keyword,
            } => words.push(keyword.oracle_name().to_lowercase()),
            StaticOperation::GrantAbility {
                ordinal,
                only_if_no_rampage: false,
                independent: true,
            } => {
                let granted = catalog
                    .ability_on_owner(ability.owner, ordinal)
                    .and_then(|id| catalog.ability(id))
                    .ok_or_else(invalid)?;
                let amount = crate::annihilator_amount(catalog, granted).ok_or_else(invalid)?;
                words.push(format!("annihilator {amount}"));
            }
            _ => return Err(invalid()),
        }
    }
    if !control
        || *program != crate::annihilator_control_program::program(each, base)
        || words.is_empty()
    {
        return Err(invalid());
    }
    let mut output = super::fragments::TokenBuilder::default();
    if each {
        if base.is_some() {
            return Err(invalid());
        }
        output
            .text("When you cast this spell, for each opponent, gain control of up to one target ");
    } else {
        output.text("When you cast this spell, gain control of target ");
    }
    output.extend(super::fragments::target_phrase(catalog, target)?);
    if each {
        output.text(" that player controls until end of turn. Untap those creatures. They gain ");
    } else {
        let (power, toughness) = base.ok_or_else(invalid)?;
        output.text(format!(" until end of turn. Untap that creature. Until end of turn, it has base power and toughness {power}/{toughness} and gains "));
    }
    let last = words.pop().ok_or_else(invalid)?;
    if !words.is_empty() {
        output.text(words.join(", "));
        output.text(if words.len() > 1 { ", and " } else { " and " });
    }
    output.text(last);
    output.text(if each { " until end of turn." } else { "." });
    Ok(output.finish())
}
