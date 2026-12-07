use vizier_rules::{
    ActionKind, DurationKind, Operation, Program, ProgramKind, SelectorKind, ValueType,
};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, GrantedKeyword, ResolutionPaymentCost,
    ResolutionPaymentOutcome, StaticOperation, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerControllerScope, TriggerEventKind, TriggerPlayer,
    TriggerSubject, ZoneChangeReasonFilter, decode_static_operation,
};

use super::decode::ProgramDecoder;
use super::fragments::{
    TokenBuilder, append_power_toughness_modifier, mana_cost_tokens, object_subject,
};
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "combat first-strike trigger",
        ))?;
    if trigger.event != TriggerEventKind::BecomesBlocking
        || trigger.additional_events != [TriggerEventKind::BecomesBlocked]
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::Source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || ability.activation.is_some()
        || !ability.targets.is_empty()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat first-strike trigger axes",
        ));
    }

    let payment =
        ability
            .resolution_payment
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "combat first-strike payment",
            ))?;
    if payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Paid
        || payment.preparation_program.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat first-strike payment axes",
        ));
    }
    let ResolutionPaymentCost::Fixed(cost) = payment.cost else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "fixed combat first-strike payment",
        ));
    };
    let alternate = payment
        .alternate_program
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "combat first-strike alternate program",
        ))?;
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "combat first-strike resolution",
        ))?;
    let keyword = validate_keyword_resolution(resolution, false)?;
    if keyword != GrantedKeyword::FirstStrike {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "first-strike resolution keyword",
        ));
    }
    if validate_keyword_resolution(alternate, true)? != keyword
        || !has_source_combat_opponent_selection(alternate)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "first-strike alternate resolution",
        ));
    }
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "first-strike continuous contribution",
        ));
    };
    if decode_static_operation(catalog.program(*contribution).ok_or(
        RulesTextErrorKind::InvalidProgramShape("first-strike continuous program"),
    )?) != Ok(StaticOperation::GrantCapturedKeyword {
        target_capture: 0,
        keyword_capture: 1,
    }) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "first-strike continuous contribution shape",
        ));
    }

    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(object_subject(catalog, face, false));
    output.text(" blocks or becomes blocked, you may pay ");
    output.extend(mana_cost_tokens(catalog, cost)?);
    output.text(". If you do, ");
    output.extend(object_subject(catalog, face, false));
    output.text(" gains ");
    output.token(RulesTextToken::Keyword(
        super::modal_render::keyword_id(catalog, keyword)?,
        TermCase::Lowercase,
    ));
    output.text(" until end of turn. Otherwise, each creature blocking or blocked by ");
    output.extend(object_subject(catalog, face, false));
    output.text(" gains ");
    output.token(RulesTextToken::Keyword(
        super::modal_render::keyword_id(catalog, keyword)?,
        TermCase::Lowercase,
    ));
    output.text(" until end of turn.");
    Ok(output.finish())
}

fn validate_keyword_resolution(
    program: &Program,
    related: bool,
) -> Result<GrantedKeyword, RulesTextErrorKind> {
    let expected_kind = if related {
        ProgramKind::TriggerResolution
    } else {
        ProgramKind::Resolution
    };
    if program.kind != expected_kind {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "trigger first-strike resolution kind",
        ));
    }
    let parameters = program.parameters.as_slice();
    if related {
        if !matches!(
            parameters,
            [source, ability]
                if source.value_type == ValueType::Object
                    && ability.value_type == ValueType::Ability
        ) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "related first-strike parameters",
            ));
        }
        return validate_related_keyword_resolution(program);
    } else if !matches!(
        parameters,
        [target, ability]
            if target.value_type == ValueType::Target
                && ability.value_type == ValueType::Ability
    ) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "first-strike parameters",
        ));
    }
    let decoder = ProgramDecoder::new(program)?;
    decoder.require_capture(0, ValueType::Target)?;
    decoder.require_capture(1, ValueType::Int)?;
    decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    decoder.captured_keyword(1)
}

fn validate_related_keyword_resolution(
    program: &Program,
) -> Result<GrantedKeyword, RulesTextErrorKind> {
    let has_target_capture = program.captures.iter().any(|capture| {
        capture.tag == 0
            && capture.kind == vizier_rules::CaptureKind::LockedTarget
            && capture.value_type == ValueType::Target
    });
    let has_keyword_capture = program.captures.iter().any(|capture| {
        capture.tag == 1
            && capture.kind == vizier_rules::CaptureKind::ChosenValue
            && capture.value_type == ValueType::Int
    });
    if !has_target_capture || !has_keyword_capture || !has_create_continuous_effect(program) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "related first-strike capture and effect",
        ));
    }
    let keyword = captured_constant(program.operations.as_slice(), 1)
        .and_then(GrantedKeyword::from_runtime_tag)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "related first-strike keyword",
        ))?;
    has_duration(program.operations.as_slice(), &DurationKind::UntilEndOfTurn)
        .then_some(keyword)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "related first-strike duration",
        ))
}

pub(super) fn captured_constant(operations: &[Operation], tag: u16) -> Option<i64> {
    let register = captured_register(operations, tag)?;
    constant_for_register(operations, register)
}

fn captured_register(operations: &[Operation], tag: u16) -> Option<vizier_rules::Register> {
    operations.iter().find_map(|operation| match operation {
        Operation::Capture { capture_tag, value } if *capture_tag == tag => Some(*value),
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => captured_register(then_operations, tag)
            .or_else(|| captured_register(else_operations, tag)),
        Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
            captured_register(operations, tag)
        }
        _ => None,
    })
}

fn constant_for_register(
    operations: &[Operation],
    register: vizier_rules::Register,
) -> Option<i64> {
    operations.iter().find_map(|operation| match operation {
        Operation::ConstInt { out, value } if *out == register => Some(*value),
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => constant_for_register(then_operations, register)
            .or_else(|| constant_for_register(else_operations, register)),
        Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
            constant_for_register(operations, register)
        }
        _ => None,
    })
}

fn has_create_continuous_effect(program: &Program) -> bool {
    has_operation(program.operations.as_slice(), |operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateContinuousEffect,
                ..
            }
        )
    })
}

fn has_duration(operations: &[Operation], expected: &DurationKind) -> bool {
    has_operation(
        operations,
        |operation| matches!(operation, Operation::ConstDuration { value, .. } if value == expected),
    )
}

fn has_operation(operations: &[Operation], predicate: impl Fn(&Operation) -> bool + Copy) -> bool {
    operations.iter().any(|operation| {
        predicate(operation)
            || match operation {
                Operation::If {
                    then_operations,
                    else_operations,
                    ..
                } => {
                    has_operation(then_operations, predicate)
                        || has_operation(else_operations, predicate)
                }
                Operation::ForEach { operations, .. }
                | Operation::Simultaneous { operations, .. } => {
                    has_operation(operations, predicate)
                }
                _ => false,
            }
    })
}

fn has_source_combat_opponent_selection(program: &Program) -> bool {
    let Some(source) = program.parameters.first().copied() else {
        return false;
    };
    let relation_registers = program
        .operations
        .iter()
        .filter(|operation| {
            matches!(
                operation,
                Operation::ConstInt { value, .. }
                    if *value == vizier_rules::ObjectRelationKind::CombatOpponent.runtime_tag()
            )
        })
        .map(|operation| match operation {
            Operation::ConstInt { out, .. } => *out,
            _ => unreachable!(),
        });
    program.operations.iter().any(|operation| {
        let Operation::Select {
            selector, inputs, ..
        } = operation
        else {
            return false;
        };
        *selector == SelectorKind::RelatedObjectsOfObject
            && inputs.len() == 2
            && inputs[0] == source
            && relation_registers
                .clone()
                .any(|register| register == inputs[1])
    })
}

pub(super) fn render_beginning_combat_delayed_related_keyword(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "beginning-combat delayed trigger",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || !trigger.additional_events.is_empty()
        || trigger.step != Some(crate::TriggerStep::BeginningOfCombat)
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::Source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || ability.activation.is_some()
        || !ability.targets.is_empty()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || ability.programs.continuous.len() != 1
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "beginning-combat delayed trigger axes",
        ));
    }
    let payment =
        ability
            .resolution_payment
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "beginning-combat delayed payment",
            ))?;
    let ResolutionPaymentCost::Fixed(cost) = payment.cost else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "fixed beginning-combat delayed payment",
        ));
    };
    if payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Declined
        || payment.preparation_program.is_some()
        || payment.alternate_program.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "beginning-combat delayed payment axes",
        ));
    }
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "beginning-combat delayed resolution",
        ))?;
    ProgramDecoder::new(resolution)?.require_action(ActionKind::CreateDelayedTriggeredAbility)?;
    let companion = catalog
        .linked_ability_pair(ability.id)
        .and_then(|id| catalog.ability(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "beginning-combat delayed companion",
        ))?;
    let companion_resolution = companion
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "beginning-combat delayed companion resolution",
        ))?;
    let keyword = validate_keyword_resolution(companion_resolution, true)?;
    if !has_source_combat_opponent_selection(companion_resolution) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "beginning-combat delayed related-object selection",
        ));
    }
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "beginning-combat delayed keyword contribution",
        ));
    };
    if decode_static_operation(catalog.program(*contribution).ok_or(
        RulesTextErrorKind::InvalidProgramShape("beginning-combat delayed keyword contribution"),
    )?) != Ok(StaticOperation::GrantCapturedKeyword {
        target_capture: 0,
        keyword_capture: 1,
    }) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "beginning-combat delayed keyword contribution shape",
        ));
    }

    let mut output = TokenBuilder::default();
    output.text("At the beginning of each combat, unless you pay ");
    output.extend(mana_cost_tokens(catalog, cost)?);
    output.text(", whenever ");
    output.extend(object_subject(catalog, face, false));
    output.text(" blocks or becomes blocked by a creature this combat, that creature gains ");
    output.token(RulesTextToken::Keyword(
        super::modal_render::keyword_id(catalog, keyword)?,
        TermCase::Lowercase,
    ));
    output.text(" until end of turn.");
    Ok(output.finish())
}

pub(super) fn render_combat_filtered_source_pump(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "combat subtype source-pump trigger",
        ))?;
    let (filter_tokens, suffix) = match &trigger.object_filter {
        Some(crate::TargetPredicate::PermanentSubtypes(subtypes)) if subtypes.len() == 1 => (
            vec![RulesTextToken::Subtype(subtypes[0], TermCase::Canonical)],
            "s",
        ),
        Some(crate::TargetPredicate::PermanentColors(colors)) => {
            let tokens = match colors.as_slice() {
                [color] => vec![RulesTextToken::Color(*color, TermCase::Lowercase)],
                [first, second] if first != second => vec![
                    RulesTextToken::Color(*first, TermCase::Lowercase),
                    RulesTextToken::Text(" and/or ".to_owned()),
                    RulesTextToken::Color(*second, TermCase::Lowercase),
                ],
                _ => {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "one or two distinct combat source-pump colors",
                    ));
                }
            };
            (tokens, " creatures")
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one combat source-pump filter",
            ));
        }
    };
    if trigger.event != TriggerEventKind::BecomesBlocking
        || trigger.additional_events != [TriggerEventKind::BecomesBlocked]
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::Source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || ability.activation.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat subtype source-pump trigger axes",
        ));
    }
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one combat subtype source-pump contribution",
        ));
    };
    let StaticOperation::ModifyCapturedPowerToughness {
        target_capture: 0,
        power_capture: 1,
        toughness_capture: 2,
    } = decode_static_operation(catalog.program(*contribution).ok_or(
        RulesTextErrorKind::InvalidProgramShape("combat subtype source-pump contribution"),
    )?)
    .map_err(|_| RulesTextErrorKind::InvalidProgramShape("combat subtype source-pump operation"))?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat subtype source-pump operation",
        ));
    };
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "combat subtype source-pump resolution",
        ))?;
    ProgramDecoder::new(resolution)?.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    let power = captured_constant(resolution.operations.as_slice(), 1).ok_or(
        RulesTextErrorKind::InvalidProgramShape("combat subtype source-pump power capture"),
    )?;
    let toughness = captured_constant(resolution.operations.as_slice(), 2).ok_or(
        RulesTextErrorKind::InvalidProgramShape("combat subtype source-pump toughness capture"),
    )?;
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(object_subject(catalog, face, false));
    output.text(" blocks or becomes blocked by one or more ");
    output.extend(filter_tokens);
    output.text(suffix);
    output.text(", ");
    output.extend(object_subject(catalog, face, false));
    output.text(" gets ");
    append_power_toughness_modifier(
        &mut output,
        crate::NumberExpr::Constant(power),
        crate::NumberExpr::Constant(toughness),
    );
    output.text(" until end of turn.");
    Ok(output.finish())
}
