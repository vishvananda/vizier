//! Decode the retained casting-payment condition independently of Oracle text.
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerCapture};
use vizier_rules::{IntegerComparison, Operation, ProgramKind, ValueType};
#[path = "opus_render_effect.rs"]
mod effect;

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("observed spell payment trigger")
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let Some(crate::TargetPredicate::SpellTypes(types)) = &trigger.object_filter else {
        return Err(invalid());
    };
    let mut names = types
        .iter()
        .map(|id| {
            catalog
                .registries
                .card_types
                .get(*id)
                .map(|e| e.external_id.as_str())
        })
        .collect::<Vec<_>>();
    names.sort();
    let expected = crate::TriggerDefinition {
        event: crate::TriggerEventKind::SpellCast,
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
        object_filter: trigger.object_filter.clone(),
        controller_scope: crate::TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: crate::TriggerSubject::Any,
        captures: vec![TriggerCapture::SpellManaSpent],
        observation_condition: None,
    };
    if names != [Some("Instant"), Some("Sorcery")]
        || **trigger != expected
        || ability.active_zones.zones != [crate::AbilityZone::Battlefield]
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.mode_choice.is_some()
        || ability.resolution_object_choice.is_some()
        || ability.resolution_number_choice.is_some()
        || !ability.programs.continuous.is_empty()
    {
        return Err(invalid());
    }
    if !ability.targets.is_empty()
        && ability.targets
            != [crate::TargetGroupDefinition {
                maximum_source_counter: None,
                minimum: 1,
                maximum: 1,
                predicate: crate::TargetPredicate::Player,
                distinct: true,
                chooser: crate::TargetChooser::AbilityController,
            }]
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if program.kind != ProgramKind::TriggerResolution || !program.captures.is_empty() {
        return Err(invalid());
    }
    let split = program
        .operations
        .len()
        .checked_sub(4)
        .ok_or_else(invalid)?;
    let [
        Operation::ConstInt {
            out: threshold,
            value,
        },
        Operation::CompareInt {
            out: holds,
            left: paid,
            right,
            comparison: IntegerComparison::GreaterThanOrEqual,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = &program.operations[split..]
    else {
        return Err(invalid());
    };
    if threshold != right
        || holds != condition
        || *value <= 0
        || program.parameters.first() != Some(paid)
        || paid.value_type != ValueType::Int
    {
        return Err(invalid());
    }
    let minimum = effect::cardinal(*value);
    let guard = format!("{minimum} or more mana was spent to cast that spell");
    let body = if split == 0 {
        let first = effect::render(
            else_operations,
            &program.parameters,
            !ability.targets.is_empty(),
        )?;
        let second = effect::render(
            then_operations,
            &program.parameters,
            !ability.targets.is_empty(),
        )?;
        format!(
            "{first} If {guard}, {} instead.",
            second
                .trim_end_matches('.')
                .replacen("target player", "that player", 1)
        )
    } else {
        let first = effect::render(
            &program.operations[..split],
            &program.parameters,
            !ability.targets.is_empty(),
        )?;
        if then_operations.is_empty() {
            let second = effect::render(else_operations, &program.parameters, false)?;
            format!(
                "{first} Then {} unless {guard}.",
                second.trim_end_matches('.')
            )
        } else if else_operations.is_empty() {
            let second = effect::render(then_operations, &program.parameters, false)?;
            format!("{first} If {guard}, {second}")
        } else {
            return Err(invalid());
        }
    };
    let labelled = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .is_some_and(|entry| entry.external_id == "trigger.opus");
    Ok(vec![RulesTextToken::Text(format!(
        "{}Whenever you cast an instant or sorcery spell, {body}",
        if labelled { "Opus — " } else { "" }
    ))])
}
