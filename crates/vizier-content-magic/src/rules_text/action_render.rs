use super::decode::{DecodedDestroySelector, ProgramDecoder};
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, append_card_type_list,
    append_permanent_types_phrase, append_power_toughness_modifier, append_spell_additional_costs,
    effect_recipient, number, object_subject, target_phrase,
};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};
use super::vocabulary::color_name;
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, AbilityZone, DefinitionCatalog,
    NumberExpr, PermanentType, ResolutionNumberExpression, ResolutionObjectDefinition,
    ResolutionPaymentCost, ResolutionPaymentOutcome, StaticOperation, TargetPredicate,
    TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerControllerScope,
    TriggerEventKind, TriggerPlayer, TriggerSubject, decode_static_operation,
};
use vizier_rules::{
    ActionKind, CaptureKind, CapturedRuleKind, DurationKind, Operation, ProgramKind, ProposalKind,
    ScheduleBoundaryKind, ValueType,
};

#[path = "action_render_base_stats.rs"]
mod base_stats;
pub(super) use base_stats::render_set_base_power_toughness;
#[path = "action_render/combat_block_pump.rs"]
mod combat_block_pump;
pub use combat_block_pump::decode_bushido;
pub(super) use combat_block_pump::{
    decode_source_pump, render_blocked_pump, render_blocking_pump, render_source_pump,
};
#[path = "action_render_fem.rs"]
mod fem;
#[path = "action_render/object_set_draw.rs"]
mod object_set_draw;
#[path = "action_render_optional_destruction.rs"]
mod optional_destruction;
#[path = "action_render/targeted_pump_sequence.rs"]
mod targeted_pump_sequence;
pub(super) use fem::{render_coordinated_land_selection, render_delayed_unblocked_counter};
#[path = "action_render_pump.rs"]
mod pump;
pub(crate) use pump::{DecodedPump, decode_pump, decode_regenerate};
pub(super) use pump::{render_pump, render_regenerate, render_regeneration_rider};

#[path = "action_render_object_set.rs"]
mod object_set;
pub(crate) use object_set::decode_controlled_pump;
pub(super) use object_set::{
    render_complete_pump as render_complete_object_set_pump,
    render_keyword as render_object_set_keyword, render_program as render_object_set_pump_program,
    render_pump as render_object_set_pump,
};

type SelfCharacteristicDamageShape = (
    u16,
    Option<(NumberExpr, NumberExpr)>,
    Option<crate::GrantedKeyword>,
);
pub(super) fn render_destroy(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    regeneration_allowed: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    if let Some(rendered) = render_announced_destruction(catalog, ability, program) {
        return rendered;
    }
    if !ability.targets.is_empty()
        && ability
            .targets
            .iter()
            .all(|t| t.minimum == 0 && t.maximum == 1)
    {
        return optional_destruction::render(catalog, ability);
    }
    render_destroy_with_decoder(
        catalog,
        face,
        ability,
        regeneration_allowed,
        &ProgramDecoder::new(program)?,
    )
}

pub(super) fn render_announced_destruction(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    program: &vizier_rules::Program,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    if ability.targets.len() < 2 || ability.targets.iter().any(|target| target.maximum != 1) {
        return None;
    }
    let allows_regeneration = ProgramDecoder::new(program)
        .ok()?
        .destroy_announced_targets(ability.targets.len())
        .ok()?;
    Some(optional_destruction::render_announced(
        catalog,
        ability,
        allows_regeneration,
    ))
}

pub(super) fn render_destroy_with_decoder(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    regeneration_allowed: bool,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one destruction target group",
        ));
    };
    if decoder.destroy_target()? != regeneration_allowed {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "matching destruction regeneration policy",
        ));
    }
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Destroy target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(".");
    if !regeneration_allowed {
        output.text(" It can't be regenerated.");
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_destroy_unless_controller_pays_life(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one destruction payment target",
        ));
    };
    if !ability.additional_costs.is_empty() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "resolution life-payment destruction has no casting cost",
        ));
    }
    let creature = catalog
        .registries
        .card_types
        .id_for(PermanentType::Creature.oracle_name())
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "creature card type",
        ))?;
    if target.predicate != TargetPredicate::PermanentTypes(vec![creature]) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "creature toughness life-payment target",
        ));
    }
    ProgramDecoder::new(resolution_program(catalog, ability)?)?
        .destroy_target_unless_controller_pays_toughness_life()?;
    let mut output = TokenBuilder::default();
    output.text("Destroy target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(
        " unless its controller pays life equal to its toughness. A creature destroyed this way can't be regenerated.",
    );
    Ok(output.finish())
}

pub(super) fn render_additional_pay_life_destruction(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [crate::AdditionalCostDefinition::PayLife(amount)] = ability.additional_costs.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one additional life cost",
        ));
    };
    let targets = ability.targets.as_slice();
    if targets.len() < 2 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "at least two destruction targets",
        ));
    }
    let program = resolution_program(catalog, ability)?;
    let mut output = TokenBuilder::default();
    output.text("As an additional cost to cast this spell, pay ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: amount.clone(),
        style: NumberStyle::Digits,
    }));
    output.text(" life.\n");
    if let Some(tokens) = render_announced_destruction(catalog, ability, program) {
        output.extend(tokens?);
        return Ok(output.finish());
    }
    let regeneration_allowed = ProgramDecoder::new(program)?.destroy_target_list(targets.len())?;
    output.text("Destroy ");
    for (index, target) in targets.iter().enumerate() {
        if index != 0 {
            output.text(" and ");
        }
        output.text("target ");
        output.extend(target_phrase(catalog, target)?);
    }
    output.text(".");
    if !regeneration_allowed {
        output.text(" They can't be regenerated.");
    }
    Ok(output.finish())
}

pub(super) fn render_attack_requirement_unless_paid(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one attack requirement target",
        ));
    };
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attack requirement activation",
        ))?;
    if ability.kind != AbilityKind::Activated
        || target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || !ability.additional_costs.is_empty()
        || activation.timing != crate::ActivationTiming::BeforeAttackers
        || activation.tracking != crate::ActivationTracking::None
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attack requirement ability shape",
        ));
    }
    require_attack_payment(ability)?;
    validate_attack_requirement_program(resolution_program(catalog, ability)?)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Choose target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(". That player may pay ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Variable));
    output.text(", where X is that creature's mana value. If they don't pay, the creature attacks this turn if able, and at the beginning of the next end step, destroy it if it didn't attack this turn.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn require_attack_payment(ability: &AbilityDefinition) -> Result<(), RulesTextErrorKind> {
    if ability.resolution_objects.as_slice() != [ResolutionObjectDefinition::TargetGroup(1)] {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "locked attack requirement target",
        ));
    }
    let Some(payment) = &ability.resolution_payment else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "dynamic attack requirement payment",
        ));
    };
    if payment.cost
        != ResolutionPaymentCost::DynamicGeneric(ResolutionNumberExpression::ObjectManaValue {
            object_index: 0,
        })
        || payment.payer != TriggerPlayer::ActivePlayer
        || payment.effect_on != ResolutionPaymentOutcome::Declined
        || payment.preparation_program.is_some()
        || payment.alternate_program.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "dynamic active-player attack payment",
        ));
    }
    Ok(())
}

fn validate_attack_requirement_program(
    program: &vizier_rules::Program,
) -> Result<(), RulesTextErrorKind> {
    let [target, ability] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attack target and ability parameters",
        ));
    };
    let [capture] = program.captures.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured attack target",
        ));
    };
    if program.kind != ProgramKind::Resolution
        || target.value_type != ValueType::Target
        || ability.value_type != ValueType::Ability
        || capture.tag != 0
        || capture.kind != CaptureKind::LockedTarget
        || capture.value_type != ValueType::Target
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "typed attack requirement parameters",
        ));
    }
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::Capture {
            capture_tag,
            value: captured,
        },
        Operation::ConstDuration {
            out: duration,
            value,
        },
        Operation::ConstCapturedRule {
            out: rule,
            value: CapturedRuleKind::AttackIfAble,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateRuleEffect,
            inputs: rule_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ConstScheduleBoundary {
            out: boundary,
            value: boundary_value,
        },
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            inputs: schedule_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attack requirement resolution program",
        ));
    };
    if validated != target
        || captured != target
        || *capture_tag != 0
        || *value != DurationKind::UntilEndOfTurn
        || rule_inputs.as_slice() != [*rule, *target, *duration]
        || schedule_inputs.as_slice() != [*ability, *boundary]
        || *boundary_value != ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attack requirement resolution operands",
        ));
    }
    Ok(())
}

pub(super) fn render_self_pump_and_controller_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_self_characteristic_and_controller_damage(catalog, face, ability, true)
}

pub(super) fn render_self_keyword_and_controller_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_self_characteristic_and_controller_damage(catalog, face, ability, false)
}

fn render_self_characteristic_and_controller_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    pump: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [continuous_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one self characteristic contribution",
        ));
    };
    let continuous =
        catalog
            .program(*continuous_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered self characteristic contribution",
            ))?;
    let operation = decode_static_operation(continuous)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("self characteristic contribution"))?;
    let (target_capture, power, keyword): SelfCharacteristicDamageShape = match operation {
        StaticOperation::ModifyCapturedPowerToughness {
            target_capture,
            power_capture,
            toughness_capture,
        } if pump => {
            let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
            (
                target_capture,
                Some((
                    decoder.captured_number(power_capture)?,
                    decoder.captured_number(toughness_capture)?,
                )),
                None,
            )
        }
        StaticOperation::GrantCapturedKeyword {
            target_capture,
            keyword_capture,
        } if !pump => {
            let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
            (
                target_capture,
                None,
                Some(decoder.captured_keyword(keyword_capture)?),
            )
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "matching self characteristic contribution",
            ));
        }
    };
    let resolution = resolution_program(catalog, ability)?;
    let decoder = ProgramDecoder::new(resolution)?;
    decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    decoder.require_capture(target_capture, ValueType::Object)?;
    let [source, _ability, controller] = resolution.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "self characteristic and controller damage parameters",
        ));
    };
    if source.value_type != ValueType::Object
        || controller.value_type != ValueType::Player
        || !matches!(resolution.kind, ProgramKind::Resolution)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "self characteristic and controller damage parameter types",
        ));
    }
    let damage = resolution
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs,
            } if inputs.as_slice().first() == Some(controller) && inputs.len() == 2 => {
                Some(decoder.number(inputs[1]))
            }
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "controller damage proposal",
        ))??;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.extend(effect_recipient(catalog, face, ability, true)?);
    if let Some((power, toughness)) = power {
        output.text(" gets ");
        append_power_toughness_modifier(&mut output, power, toughness);
    } else if let Some(keyword) = keyword {
        let keyword = catalog
            .registries
            .keywords
            .id_for(keyword.oracle_name())
            .ok_or(RulesTextErrorKind::MissingSemanticToken(
                super::SemanticTokenKind::Keyword,
            ))?;
        output.text(" gains ");
        output.token(RulesTextToken::Keyword(keyword, TermCase::Lowercase));
    }
    output.text(" until end of turn and deals ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: damage,
        style: NumberStyle::Digits,
    }));
    output.text(" damage to you.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_pump_and_no_defender(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [pump_id, defender_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "pump and defender-exception contributions",
        ));
    };
    let pump = catalog
        .program(*pump_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered pump contribution",
        ))?;
    let defender = catalog
        .program(*defender_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered defender-exception contribution",
        ))?;
    let StaticOperation::ModifyCapturedPowerToughness {
        target_capture,
        power_capture,
        toughness_capture,
    } = decode_static_operation(pump)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("typed captured pump contribution"))?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured power and toughness contribution",
        ));
    };
    let StaticOperation::CanAttackAsThoughNoDefenderForTarget {
        target_capture: defender_target_capture,
    } = decode_static_operation(defender).map_err(|_| {
        RulesTextErrorKind::InvalidProgramShape("typed defender-exception contribution")
    })?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured defender-exception contribution",
        ));
    };
    if target_capture != defender_target_capture {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "shared pump and defender-exception target",
        ));
    }
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    decoder.require_capture(target_capture, ValueType::Target)?;
    let power = decoder.captured_number(power_capture)?;
    let toughness = decoder.captured_number(toughness_capture)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.extend(effect_recipient(catalog, face, ability, true)?);
    output.text(" gets ");
    append_power_toughness_modifier(&mut output, power, toughness);
    output.text(" until end of turn and can attack this turn as though it didn't have defender.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(crate) fn decode_combined_pump_keyword(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<(NumberExpr, NumberExpr, crate::GrantedKeyword), RulesTextErrorKind> {
    let [power_id, keyword_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "pump and keyword continuous contributions",
        ));
    };
    let power_program =
        catalog
            .program(*power_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered pump contribution",
            ))?;
    let keyword_program =
        catalog
            .program(*keyword_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered keyword contribution",
            ))?;
    let StaticOperation::ModifyCapturedPowerToughness {
        target_capture,
        power_capture,
        toughness_capture,
    } = decode_static_operation(power_program)
        .map_err(|_| RulesTextErrorKind::InvalidProgramShape("typed captured pump contribution"))?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured power and toughness contribution",
        ));
    };
    let keyword_capture = match decode_static_operation(keyword_program).map_err(|_| {
        RulesTextErrorKind::InvalidProgramShape("typed captured keyword contribution")
    })? {
        StaticOperation::GrantCapturedKeyword {
            target_capture: keyword_target_capture,
            keyword_capture,
        } if keyword_target_capture == target_capture => keyword_capture,
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "matching captured keyword contribution",
            ));
        }
    };
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    decoder.require_continuous_effect(&DurationKind::UntilEndOfTurn)?;
    decoder.require_capture(target_capture, ValueType::Target)?;
    let power = decoder.captured_number(power_capture)?;
    let toughness = decoder.captured_number(toughness_capture)?;
    let keyword = decoder.captured_keyword(keyword_capture)?;
    Ok((power, toughness, keyword))
}

pub(super) fn render_combined_pump_keyword(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let (power, toughness, keyword) = decode_combined_pump_keyword(catalog, ability)?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.extend(effect_recipient(catalog, face, ability, true)?);
    output.text(" gets ");
    let domain = power == NumberExpr::Extension(crate::NumberQuery::ControlledBasicLandTypeCount)
        && toughness == power;
    if domain {
        append_power_toughness_modifier(
            &mut output,
            NumberExpr::Variable(crate::NumberVariable::ChosenX),
            NumberExpr::Variable(crate::NumberVariable::ChosenX),
        );
    } else {
        append_power_toughness_modifier(&mut output, power, toughness);
    }
    output.text(" and gains ");
    output.token(RulesTextToken::Keyword(
        super::modal_render::keyword_id(catalog, keyword)?,
        TermCase::Lowercase,
    ));
    if domain {
        output.text(" until end of turn, where X is the number of basic land types among lands you control.");
    } else {
        output.text(" until end of turn.");
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_object_set_keyword_pair(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut tokens = super::enters_pump_set_render::render_keyword_pair(catalog, ability)?;
    if let Some(activation) = &ability.activation {
        let mut activated = ability_activation_prefix(catalog, face, ability)?;
        activated.append(&mut tokens);
        activated.extend(activation_suffix(catalog, face, activation));
        return Ok(activated);
    }
    Ok(tokens)
}

pub(super) fn render_object_set_pump_pair(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let Ok(tokens) = super::enters_pump_set_render::render_keyword_pair(catalog, ability) {
        return Ok(tokens);
    }
    let [contribution_id] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "object-set pump pair contributions",
        ));
    };
    let contribution =
        catalog
            .program(*contribution_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered object-set pump pair contribution",
            ))?;
    if !matches!(
        decode_static_operation(contribution),
        Ok(StaticOperation::ModifyCapturedPowerToughness {
            target_capture: 0,
            power_capture: 1,
            toughness_capture: 2,
        })
    ) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "object-set pump pair contribution",
        ));
    }
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let pumps = decoder.object_set_pumps(0, 1, 2, false, false)?;
    if pumps.len() != 2 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "two object-set pump clauses",
        ));
    }
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    for (
        index,
        (power, toughness, role, controlled, color, keyword, required_subtype, shared_type),
    ) in pumps.into_iter().enumerate()
    {
        if required_subtype.is_some() || shared_type {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "subtype object-set pump pair",
            ));
        }
        if index != 0 {
            output.text("\n");
        }
        append_object_set_pump_subject(&mut output, role, controlled, color);
        output.text(" get ");
        append_power_toughness_modifier(&mut output, power, toughness);
        if let Some(keyword) = keyword {
            output.text(" and gain ");
            output.token(RulesTextToken::Keyword(
                super::modal_render::keyword_id(catalog, keyword)?,
                TermCase::Lowercase,
            ));
        }
        output.text(" until end of turn.");
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn append_object_set_pump_subject(
    output: &mut TokenBuilder,
    role: super::decode_numeric::CombatRoleFilter,
    controlled: super::decode_numeric::ObjectSetControllerFilter,
    color: Option<(crate::ManaColor, bool)>,
) {
    let combat_role = role != super::decode_numeric::CombatRoleFilter::All;
    if combat_role {
        output.text(match role {
            super::decode_numeric::CombatRoleFilter::Attacking => "Attacking ",
            super::decode_numeric::CombatRoleFilter::Blocking => "Blocking ",
            super::decode_numeric::CombatRoleFilter::All => unreachable!(),
        });
    }
    if let Some((color, negated)) = color {
        if negated {
            output.text(if combat_role { "non" } else { "Non" });
        }
        output.token(RulesTextToken::Color(
            color,
            if negated || combat_role {
                TermCase::Lowercase
            } else {
                TermCase::Capitalized
            },
        ));
        output.text(" creatures");
        match controlled {
            super::decode_numeric::ObjectSetControllerFilter::Any => {}
            super::decode_numeric::ObjectSetControllerFilter::You => output.text(" you control"),
            super::decode_numeric::ObjectSetControllerFilter::NotYou => {
                output.text(" you don't control");
            }
            super::decode_numeric::ObjectSetControllerFilter::Opponents => {
                output.text(" your opponents control");
            }
        }
    } else if controlled != super::decode_numeric::ObjectSetControllerFilter::Any {
        let subject = match controlled {
            super::decode_numeric::ObjectSetControllerFilter::You => "creatures you control",
            super::decode_numeric::ObjectSetControllerFilter::NotYou => {
                "creatures you don't control"
            }
            super::decode_numeric::ObjectSetControllerFilter::Opponents => {
                "creatures your opponents control"
            }
            super::decode_numeric::ObjectSetControllerFilter::Any => unreachable!(),
        };
        if combat_role {
            output.text(subject);
        } else {
            let mut chars = subject.chars();
            output.text(format!(
                "{}{}",
                chars.next().unwrap().to_ascii_uppercase(),
                chars.as_str()
            ));
        }
    } else {
        output.text(if combat_role {
            "creatures"
        } else {
            "All creatures"
        });
    }
}

/// A tap or untap ability's typed effect: whether its resolution program taps
/// (true) or untaps its one validated recipient. Shared with class coverage.
pub(crate) fn decode_set_tapped(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<bool, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    if decoder.selects_legal_targets()
        || super::target_group_tap::set_tapped_requires_legal_target_group(
            false,
            ability.targets.first().map(|target| target.maximum),
        )
    {
        decoder.set_legal_targets_tapped()
    } else {
        decoder.set_object_tapped()
    }
}

/// A mana ability's typed effect: the kind its resolution adds, `None` for a
/// chosen kind, and the amount. Shared with class coverage.
pub(crate) fn decode_added_mana(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<(Option<crate::ManaKind>, i64), RulesTextErrorKind> {
    let mana = ProgramDecoder::new(resolution_program(catalog, ability)?)?.add_resource()?;
    Ok((mana.kind, mana.amount))
}

pub(crate) fn decode_mana_controller_damage(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<i64> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability).ok()?).ok()?;
    let crate::NumberExpr::Constant(amount) = decoder.mana_controller_damage().ok()? else {
        return None;
    };
    (amount > 0).then_some(amount)
}

#[path = "action_render/set_tapped.rs"]
mod set_tapped;
pub(super) use set_tapped::{render_set_tapped, render_set_tapped_with_decoder};

pub(super) fn render_untap_color_creatures(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Spell
        || ability.activation.is_some()
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "untap color-creature ability shape",
        ));
    }
    let color =
        ProgramDecoder::new(resolution_program(catalog, ability)?)?.untap_color_creatures()?;
    let mut output = TokenBuilder::default();
    output.text("Untap all ");
    output.text(color_name(color));
    output.text(" creatures you control.");
    Ok(output.finish())
}

pub(super) fn render_counter(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one counterspell target group",
        ));
    };
    ProgramDecoder::new(resolution_program(catalog, ability)?)?.counter_target()?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Counter target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_extra_turn(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    ProgramDecoder::new(resolution_program(catalog, ability)?)?.grant_extra_turn()?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Take an extra turn after this one.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_random_discard(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let amount = ProgramDecoder::new(resolution_program(catalog, ability)?)?.discard_random()?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Target player discards ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: amount,
        style: NumberStyle::Word,
    }));
    output.text(" cards at random.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_chosen_discard(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let count = if decoder.discard_chosen().is_ok() {
        NumberExpr::Constant(1)
    } else {
        let [player, chooser, count] =
            decoder.unique_action(ActionKind::TargetHandDiscardByChooser)?
        else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "counted chosen discard",
            ));
        };
        if player != chooser {
            return Err(RulesTextErrorKind::InvalidProgramShape("discard chooser"));
        }
        decoder.require_validated_target(*player)?;
        super::numeric_render::paid_creature_power(catalog, ability, &decoder, *player, *count)
            .map_or_else(|| decoder.integer(*count).map(NumberExpr::Constant), Ok)?
    };
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "discard player target",
        ));
    };
    if !matches!(
        target.predicate,
        TargetPredicate::Player | TargetPredicate::OpponentPlayer
    ) || matches!(count, NumberExpr::Constant(count)
        if !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(&count))
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "discard count and recipient",
        ));
    }
    let mut output = TokenBuilder::default();
    if count == NumberExpr::Extension(crate::NumberQuery::AdditionalCostObjectPower) {
        append_spell_additional_costs(catalog, &mut output, ability)?;
    }
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    if let Some(trigger) = &ability.trigger {
        super::trigger_render::append_simple_trigger_prefix(
            &mut output,
            catalog,
            face,
            ability,
            trigger,
        )?;
        output.text(", target ");
    } else {
        output.text("Target ");
    }
    output.extend(target_phrase(catalog, target)?);
    match count {
        NumberExpr::Constant(1) => output.text(" discards a card."),
        NumberExpr::Constant(count) => {
            output.text(" discards ");
            output.token(number(count, NumberStyle::Word));
            output.text(" cards.");
        }
        power => {
            output.text(" discards a number of cards equal to ");
            output.token(RulesTextToken::Number(NumberToken {
                expression: power,
                style: NumberStyle::Digits,
            }));
            output.text(".");
        }
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_random_creature_discard(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one random-creature discard target group",
        ));
    };
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let [player, mode] = decoder.unique_action(ActionKind::RandomHandProcedure)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random-creature discard player",
        ));
    };
    if vizier_rules::RandomHandProcedureKind::from_operand(decoder.integer(*mode)?)
        != Some(vizier_rules::RandomHandProcedureKind::RevealAndDiscardRandomCreature)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random-creature discard mode",
        ));
    }
    decoder.require_player_parameter(*player)?;
    decoder.require_validated_target(*player)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" reveals their hand and discards a creature card at random.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_random_hand_conditional_life(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one random-hand conditional-life target group",
        ));
    };
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    let [player, mode] = decoder.unique_action(ActionKind::RandomHandProcedure)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random-hand conditional-life player",
        ));
    };
    if vizier_rules::RandomHandProcedureKind::from_operand(decoder.integer(*mode)?)
        != Some(vizier_rules::RandomHandProcedureKind::RevealRandomCardForConditionalLife)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "random-hand conditional-life mode",
        ));
    }
    decoder.require_player_parameter(*player)?;
    decoder.require_validated_target(*player)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Target ");
    output.extend(target_phrase(catalog, target)?);
    output.text(" reveals a card at random from their hand. If it's a land card, that player discards it unless they pay 1 life. If it isn't a land card, the player discards it unless they pay life equal to its mana value.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_conditional_additional_cost_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let (permanent_type, amount) = ProgramDecoder::new(resolution_program(catalog, ability)?)?
        .conditional_additional_cost_damage()?;
    let (article, permanent_name) = match permanent_type {
        PermanentType::Artifact => ("an ", "artifact"),
        PermanentType::Creature => ("a ", "creature"),
        PermanentType::Enchantment => ("an ", "enchantment"),
        PermanentType::Land => ("a ", "land"),
        PermanentType::Planeswalker => ("a ", "planeswalker"),
    };
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("If the discarded card was ");
    output.text(article);
    output.text(permanent_name);
    output.text(" card, this enchantment deals ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(amount),
        style: NumberStyle::Digits,
    }));
    output.text(" damage to target player or planeswalker.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_inspect_random_hand(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    ProgramDecoder::new(resolution_program(catalog, ability)?)?.inspect_hand(true)?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Look at a card at random in target player's hand.");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_destroy_all(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let destruction =
        ProgramDecoder::new(resolution_program(catalog, ability)?)?.destroy_objects()?;
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    output.text("Destroy all ");
    match destruction.selector {
        DecodedDestroySelector::PermanentTypes(permanent_types) => {
            output.extend(destroyed_card_types(catalog, &permanent_types, None)?);
        }
        DecodedDestroySelector::PermanentTypesAtMostManaValue(permanent_types, maximum) => {
            output.extend(destroyed_card_types(catalog, &permanent_types, None)?);
            output.text(format!(" with mana value {maximum} or less"));
        }
        DecodedDestroySelector::PermanentTypesWithSubtypes(permanent_types, subtypes) => {
            output.extend(destroyed_card_types(catalog, &permanent_types, None)?);
            output.text(" with subtype ");
            output.extend(destroyed_subtypes(catalog, &subtypes)?);
        }
        DecodedDestroySelector::PermanentSubtypes(subtypes) => {
            output.extend(destroyed_subtypes(catalog, &subtypes)?);
        }
        DecodedDestroySelector::PermanentSubtypesTappedForAbilityThisTurn(subtypes) => {
            output.extend(destroyed_subtypes(catalog, &subtypes)?);
            output.text(" tapped this turn to pay for its abilities");
        }
        DecodedDestroySelector::PermanentTypesWithoutColor(permanent_types, color) => {
            output.extend(destroyed_card_types(
                catalog,
                &permanent_types,
                Some(color),
            )?);
        }
        DecodedDestroySelector::BasicLandTypes(land_types) => {
            for (index, land_type) in land_types.iter().enumerate() {
                if index != 0 {
                    output.text(if land_types.len() == 2 {
                        " and "
                    } else {
                        ", and "
                    });
                }
                let subtype = catalog
                    .registries
                    .subtypes
                    .id_for(land_type.oracle_name())
                    .ok_or(RulesTextErrorKind::MissingSemanticToken(
                        super::SemanticTokenKind::Subtype,
                    ))?;
                output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
                if !land_type.oracle_name().ends_with('s') {
                    output.text("s");
                }
            }
        }
        DecodedDestroySelector::PermanentColor(color) => {
            output.token(RulesTextToken::Color(color, TermCase::Lowercase));
            output.text(" permanents");
        }
    }
    output.text(".");
    if !destruction.regeneration_allowed {
        output.text(" They can't be regenerated.");
    }
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(super) fn render_zone_move(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = ProgramDecoder::new(resolution_program(catalog, ability)?)?;
    render_zone_move_with_decoder(catalog, face, ability, &decoder)
}

pub(super) fn render_zone_move_with_decoder(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.targets.is_empty() {
        decoder.zone_move_source()?;
        let mut output = TokenBuilder::default();
        output.extend(ability_activation_prefix(catalog, face, ability)?);
        output.text("Return ");
        output.extend(object_subject(catalog, face, false));
        output.text(" to its owner's hand.");
        if let Some(activation) = &ability.activation {
            output.extend(activation_suffix(catalog, face, activation));
        }
        return Ok(output.finish());
    }
    if ability.targets.len() == 1 && decoder.zone_move_target_and_source().is_ok() {
        let mut output = TokenBuilder::default();
        output.extend(ability_activation_prefix(catalog, face, ability)?);
        output.text("Return ");
        output.extend(object_subject(catalog, face, false));
        output.text(" and target ");
        output.extend(target_phrase(catalog, &ability.targets[0])?);
        output.text(" to their owner's hand.");
        if let Some(activation) = &ability.activation {
            output.extend(activation_suffix(catalog, face, activation));
        }
        return Ok(output.finish());
    }
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one zone-move target group",
        ));
    };
    let destination = decoder.zone_move_target()?;
    if destination == AbilityZone::Library {
        return super::contract_render::render_registered_contract(
            catalog,
            face,
            ability,
            "zone.move_target_owner_library_top",
            false,
        );
    }
    if destination == AbilityZone::Battlefield
        && matches!(
            &target.predicate,
            TargetPredicate::ZoneCards {
                zone: AbilityZone::Graveyard,
                ..
            }
        )
    {
        let TargetPredicate::ZoneCards { card_types, .. } = &target.predicate else {
            unreachable!("matched graveyard cards")
        };
        let mut output = TokenBuilder::default();
        output.text("Put target ");
        append_card_type_list(&mut output, card_types, "or");
        output.text(if card_types.is_empty() {
            "card from a graveyard onto the battlefield under your control."
        } else {
            " card from a graveyard onto the battlefield under your control."
        });
        return Ok(output.finish());
    }
    let from_controller_zone = matches!(
        &target.predicate,
        TargetPredicate::SourceControllerGraveyardCreatureWithMutate
            | TargetPredicate::SourceControllerZoneCards { .. }
            | TargetPredicate::SourceControllerZoneCardsWithColors { .. }
            | TargetPredicate::SourceControllerZoneCardsWithAnySubtype { .. }
            | TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue { .. }
    );
    let owned_by_controller = matches!(
        &target.predicate,
        TargetPredicate::PermanentCharacteristics {
            owner: crate::TargetOwnerRelation::SourceController,
            ..
        }
    );
    let mut output = TokenBuilder::default();
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    let kicker_condition = Some(crate::TriggerConditionDefinition::SourceWasKicked);
    if let Some(trigger) = ability.trigger.as_deref().filter(|trigger| {
        destination == AbilityZone::Hand
            && trigger.event == crate::TriggerEventKind::SpellCast
            && trigger.controller_scope == crate::TriggerControllerScope::SourceController
            && trigger.object_filter == Some(TargetPredicate::Spell)
    }) {
        super::trigger_render::append_spell_cast_prefix(&mut output, catalog, trigger)?;
        output.text(", return target ");
    } else if let Some(trigger) = ability.trigger.as_deref().filter(|trigger| {
        destination == AbilityZone::Hand
            && (crate::card_shape::is_source_entry_trigger(trigger)
                || crate::card_shape::is_source_entry_trigger_with_condition(
                    trigger,
                    kicker_condition.clone(),
                )
                || from_controller_zone && is_own_step_or_death(trigger))
    }) {
        super::trigger_render::append_simple_trigger_prefix(
            &mut output,
            catalog,
            face,
            ability,
            trigger,
        )?;
        if trigger.intervening_condition == kicker_condition {
            output.text(", if it was kicked");
        }
        output.text(", return target ");
    } else {
        output.text("Return target ");
    }
    match &target.predicate {
        TargetPredicate::SourceControllerGraveyardCreatureWithMutate => {
            output.text("creature card with mutate from your graveyard");
        }
        TargetPredicate::SourceControllerZoneCards { zone, card_types } => {
            append_permanent_types_phrase(catalog, &mut output, card_types);
            if card_types.is_empty() {
                output.text("card");
            } else {
                output.text(" card");
            }
            output.text(" from your ");
            output.token(RulesTextToken::Zone(*zone));
        }
        TargetPredicate::SourceControllerZoneCardsWithColors {
            zone,
            card_types,
            colors,
        } => {
            for (index, color) in colors.iter().enumerate() {
                if index != 0 {
                    output.text(" or ");
                }
                output.token(RulesTextToken::Color(*color, TermCase::Lowercase));
            }
            output.text(" ");
            append_card_type_list(&mut output, card_types, "or");
            if card_types.is_empty() {
                output.text("card");
            } else {
                output.text(" card");
            }
            output.text(" from your ");
            output.token(RulesTextToken::Zone(*zone));
        }
        TargetPredicate::SourceControllerZoneCardsWithAnySubtype { zone, subtypes } => {
            super::fragments::append_alternative_subtypes(&mut output, subtypes);
            output.text(" card from your ");
            output.token(RulesTextToken::Zone(*zone));
        }
        TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue {
            zone,
            card_types,
            maximum_mana_value,
        } => {
            append_bounded_zone_return(
                catalog,
                &mut output,
                card_types,
                *zone,
                *maximum_mana_value,
            );
        }
        TargetPredicate::ZoneCards {
            zone: AbilityZone::Graveyard,
            ..
        } => {
            output.extend(super::fragments::target_zone_card_phrase(
                catalog, target, "from",
            )?);
        }
        _ => output.extend(target_phrase(catalog, target)?),
    }
    output.text(
        if (from_controller_zone || owned_by_controller) && destination == AbilityZone::Hand {
            " to your hand"
        } else {
            destination_phrase(destination)
        },
    );
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

include!("action_render_destroy_helpers.rs");
include!("action_render_zone_helpers.rs");
