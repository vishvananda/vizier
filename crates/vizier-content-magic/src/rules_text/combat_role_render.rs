use vizier_rules::{CaptureKind, CaptureSpec, ProgramKind, ValueType};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, StaticOperation,
    TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerControllerScope,
    TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter, decode_static_operation,
};

use super::super::fragments::{TokenBuilder, append_power_toughness_modifier, source_subject};
use super::super::token::{RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "combat-role pump trigger",
        ))?;
    let attacking = match trigger.event {
        TriggerEventKind::AttackersDeclared => true,
        TriggerEventKind::BecomesBlocking => false,
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "combat-role pump event",
            ));
        }
    };
    if !trigger.additional_events.is_empty()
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
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat-role pump trigger axes",
        ));
    }
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "combat-role pump resolution",
        ))?;
    let [source, ability_parameter] = resolution.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat-role pump parameters",
        ));
    };
    if resolution.kind != ProgramKind::TriggerResolution
        || source.value_type != ValueType::Object
        || ability_parameter.value_type != ValueType::Ability
        || resolution.captures
            != [
                CaptureSpec {
                    tag: 0,
                    kind: CaptureKind::LockedTarget,
                    value_type: ValueType::Target,
                },
                CaptureSpec {
                    tag: 1,
                    kind: CaptureKind::ChosenValue,
                    value_type: ValueType::Int,
                },
                CaptureSpec {
                    tag: 2,
                    kind: CaptureKind::ChosenValue,
                    value_type: ValueType::Int,
                },
            ]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat-role pump resolution shape",
        ));
    }
    let decoder = super::super::decode::ProgramDecoder::new(resolution)?;
    let expected_role = if attacking {
        super::super::decode_numeric::CombatRoleFilter::Attacking
    } else {
        super::super::decode_numeric::CombatRoleFilter::Blocking
    };
    let (power, toughness, role, ..) = decoder.object_set_pump(0, 1, 2, true, true)?;
    if (power, toughness, role)
        != (
            crate::NumberExpr::Constant(1),
            crate::NumberExpr::Constant(1),
            expected_role,
        )
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat-role pump amount and selector",
        ));
    }
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat-role pump contribution",
        ));
    };
    let contribution =
        catalog
            .program(*contribution)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "combat-role pump contribution",
            ))?;
    if decode_static_operation(contribution)
        != Ok(StaticOperation::ModifyCapturedPowerToughness {
            target_capture: 0,
            power_capture: 1,
            toughness_capture: 2,
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat-role pump contribution",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(source_subject(catalog, face, ability, false));
    if attacking {
        output.text(" attacks, other attacking creatures get +1/+1 until end of turn for each attacking creature other than ");
    } else {
        output.text(" blocks, other blocking creatures get +1/+1 until end of turn for each blocking creature other than ");
    }
    output.extend(source_subject(catalog, face, ability, false));
    output.text(".");
    Ok(output.finish())
}

pub(super) fn render_source_subtype_count(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source combat-role subtype trigger",
        ))?;
    let attacking = match trigger.event {
        TriggerEventKind::AttackersDeclared => true,
        TriggerEventKind::BecomesBlocking => false,
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source combat-role subtype event",
            ));
        }
    };
    if !trigger.additional_events.is_empty()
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
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source combat-role subtype trigger axes",
        ));
    }
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source combat-role subtype resolution",
        ))?;
    if resolution.kind != ProgramKind::TriggerResolution {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source combat-role subtype resolution kind",
        ));
    }
    let source_capture = CaptureSpec {
        tag: 0,
        kind: CaptureKind::SourceAtCreation,
        value_type: ValueType::Object,
    };
    if resolution.captures
        != [
            source_capture,
            CaptureSpec {
                tag: 1,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
            CaptureSpec {
                tag: 2,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source combat-role subtype captures",
        ));
    }
    let decoder = super::super::decode::ProgramDecoder::new(resolution)?;
    let (power, toughness, subtype, role) = decoder.source_combat_role_pump(0, 1, 2)?;
    if (attacking && role != super::super::decode_numeric::CombatRoleFilter::Attacking)
        || (!attacking && role != super::super::decode_numeric::CombatRoleFilter::Blocking)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source combat-role subtype role",
        ));
    }
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source combat-role subtype contribution",
        ));
    };
    let contribution =
        catalog
            .program(*contribution)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "source combat-role subtype contribution",
            ))?;
    if decode_static_operation(contribution)
        != Ok(StaticOperation::ModifyCapturedPowerToughness {
            target_capture: 0,
            power_capture: 1,
            toughness_capture: 2,
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source combat-role subtype contribution shape",
        ));
    }
    let subtype = catalog.registries.subtypes.id_for(&subtype).ok_or(
        RulesTextErrorKind::MissingSemanticToken(super::super::SemanticTokenKind::Subtype),
    )?;
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(if attacking {
        " attacks, it gets "
    } else {
        " blocks, it gets "
    });
    append_power_toughness_modifier(&mut output, power, toughness);
    output.text(if attacking {
        " until end of turn for each other attacking "
    } else {
        " until end of turn for each other blocking "
    });
    output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    output.text(".");
    Ok(output.finish())
}

pub(super) fn render_source_blocks_keyword_pump(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source keyword-block trigger",
        ))?;
    if trigger.event != TriggerEventKind::CombatBlock
        || trigger.subject != TriggerSubject::CombatBlocker
        || !trigger.additional_events.is_empty()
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
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source keyword-block trigger axes",
        ));
    }
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::MissingSemanticToken(super::super::SemanticTokenKind::CardType),
    )?;
    let Some(crate::TargetPredicate::PermanentCharacteristics {
        required_types,
        required_supertypes: _,
        required_subtypes,
        required_keywords,
        required_colors,
        excluded_types,
        excluded_colors,
        excluded_supertypes,
        excluded_subtypes,
        excluded_keywords,
        controller,
        owner,
        nontoken,
        attacking,
        exclude_source,
        comparisons,
        ..
    }) = trigger.object_filter.as_ref()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source keyword-block predicate",
        ));
    };
    let [keyword] = required_keywords.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source keyword-block keyword",
        ));
    };
    if required_types.as_slice() != [creature]
        || !required_subtypes.is_empty()
        || !required_colors.is_empty()
        || !excluded_types.is_empty()
        || !excluded_colors.is_empty()
        || !excluded_supertypes.is_empty()
        || !excluded_subtypes.is_empty()
        || !excluded_keywords.is_empty()
        || *controller != crate::TargetControllerRelation::Any
        || *owner != crate::TargetOwnerRelation::Any
        || *nontoken
        || attacking.is_some()
        || *exclude_source
        || !comparisons.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source keyword-block predicate axes",
        ));
    }
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source keyword-block resolution",
        ))?;
    if resolution.kind != ProgramKind::TriggerResolution
        || resolution.parameters.as_slice()
            != [
                vizier_rules::Register::new(0, ValueType::Object),
                vizier_rules::Register::new(1, ValueType::Ability),
            ]
        || resolution.captures
            != [
                CaptureSpec {
                    tag: 0,
                    kind: CaptureKind::SourceAtCreation,
                    value_type: ValueType::Object,
                },
                CaptureSpec {
                    tag: 1,
                    kind: CaptureKind::ChosenValue,
                    value_type: ValueType::Int,
                },
                CaptureSpec {
                    tag: 2,
                    kind: CaptureKind::ChosenValue,
                    value_type: ValueType::Int,
                },
            ]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source keyword-block resolution shape",
        ));
    }
    let decoder = super::super::decode::ProgramDecoder::new(resolution)?;
    decoder.require_continuous_effect(&vizier_rules::DurationKind::UntilEndOfTurn)?;
    if decoder.captured_register(0)? != resolution.parameters[0] {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source keyword-block pump",
        ));
    }
    let power = decoder.captured_number(1)?;
    let toughness = decoder.captured_number(2)?;
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source keyword-block contribution",
        ));
    };
    let contribution =
        catalog
            .program(*contribution)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "source keyword-block contribution",
            ))?;
    if decode_static_operation(contribution)
        != Ok(StaticOperation::ModifyCapturedPowerToughness {
            target_capture: 0,
            power_capture: 1,
            toughness_capture: 2,
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source keyword-block contribution shape",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(" blocks a creature with ");
    output.token(RulesTextToken::Keyword(*keyword, TermCase::Lowercase));
    output.text(", this creature gets ");
    append_power_toughness_modifier(&mut output, power, toughness);
    output.text(" until end of turn.");
    Ok(output.finish())
}
