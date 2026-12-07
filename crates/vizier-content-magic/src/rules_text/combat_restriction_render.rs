use vizier_rules::{
    ActionKind, CapturedRuleKind, DurationKind, Operation, ProgramKind, ScheduleBoundaryKind,
    ScheduleStep, ValueType,
};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, GrantedKeyword, StaticOperation,
    TargetPredicate, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerEventKind, TriggerSubject, decode_static_operation,
};

use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render_combat_block_cant_attack_next_turn(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let creature = catalog.registries.card_types.id_for("Creature").ok_or(
        RulesTextErrorKind::MissingSemanticToken(super::SemanticTokenKind::CardType),
    )?;
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "combat-block trigger",
        ))?;
    if !plain_trigger(
        trigger,
        TriggerEventKind::CombatBlock,
        TriggerSubject::CombatBlocker,
        Some(&TargetPredicate::PermanentTypes(vec![creature])),
    ) || ability.activation.is_some()
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat-block restriction trigger",
        ));
    }
    let primary = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "combat-block schedule resolution",
        ))?;
    let boundary =
        ProgramDecoder::new(primary)?.captured_subject_controller_scheduled_boundary()?;
    if boundary != ScheduleBoundaryKind::any(ScheduleStep::Upkeep) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "next-upkeep combat-block schedule",
        ));
    }
    let linked = catalog
        .linked_ability_pair(ability.id)
        .and_then(|id| catalog.ability(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "combat-block restriction companion",
        ))?;
    let linked_trigger = linked
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "combat-block restriction companion trigger",
        ))?;
    if !plain_trigger(
        linked_trigger,
        TriggerEventKind::BecomesBlocking,
        TriggerSubject::CombatBlocker,
        Some(&TargetPredicate::PermanentTypes(vec![creature])),
    ) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat-block restriction companion trigger",
        ));
    }
    let payload = linked
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "combat-block restriction payload",
        ))?;
    let decoder = ProgramDecoder::new(payload)?;
    let [rule, target, duration] = decoder.unique_action(ActionKind::CreateRuleEffect)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one combat restriction rule effect",
        ));
    };
    let rule_is_cant_attack = payload.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ConstCapturedRule {
                out,
                value: CapturedRuleKind::CantAttack,
            } if out == rule
        )
    });
    if payload.kind != ProgramKind::TriggerResolution
        || payload.parameters.as_slice() != [*target]
        || target.value_type != ValueType::Target
        || !rule_is_cant_attack
        || decoder.duration(*duration)? != DurationKind::UntilEndOfTurn
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat restriction rule effect",
        ));
    }
    Ok(vec![RulesTextToken::Text(
        "Whenever this creature blocks a creature, that creature can't attack during its controller's next turn."
            .to_owned(),
    )])
}

pub(super) fn render_source_blocks_remove_defender(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("blocking trigger"))?;
    if !plain_trigger(
        trigger,
        TriggerEventKind::BecomesBlocking,
        TriggerSubject::Source,
        None,
    ) || ability.activation.is_some()
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-block keyword-removal trigger",
        ));
    }
    let [continuous] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one keyword-removal contribution",
        ));
    };
    let contribution =
        catalog
            .program(*continuous)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "keyword-removal contribution",
            ))?;
    if !matches!(
        decode_static_operation(contribution),
        Ok(StaticOperation::RemoveCapturedKeywordFromTarget {
            target_capture: 0,
            keyword_capture: 1,
        })
    ) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "captured defender-removal contribution",
        ));
    }
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "keyword-removal resolution",
        ))?;
    let decoder = ProgramDecoder::new(resolution)?;
    decoder.require_continuous_effect(&DurationKind::Permanent)?;
    decoder.require_capture(0, ValueType::Target)?;
    if decoder.captured_keyword(1)? != GrantedKeyword::Defender {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "defender keyword capture",
        ));
    }
    let defender = catalog.registries.keywords.id_for("Defender").ok_or(
        RulesTextErrorKind::MissingSemanticToken(super::SemanticTokenKind::Keyword),
    )?;
    let mut output = TokenBuilder::default();
    output.text("When this creature blocks, it loses ");
    output.token(RulesTextToken::Keyword(defender, TermCase::Lowercase));
    output.text(".");
    Ok(output.finish())
}

fn plain_trigger(
    trigger: &crate::TriggerDefinition,
    event: TriggerEventKind,
    subject: TriggerSubject,
    object_filter: Option<&TargetPredicate>,
) -> bool {
    trigger.event == event
        && trigger.additional_events.is_empty()
        && trigger.step.is_none()
        && trigger.source_tap_condition == crate::SourceTapCondition::Any
        && trigger.activation_cost_filter == TriggerActivationCostFilter::Any
        && trigger.activation_kind_filter == TriggerActivationKindFilter::Any
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Any
        && trigger.object_filter.as_ref() == object_filter
        && trigger.controller_scope == TriggerControllerScope::Any
        && !trigger.exclude_source
        && trigger.subject == subject
        && trigger.captures.is_empty()
        && trigger.observation_condition.is_none()
}
