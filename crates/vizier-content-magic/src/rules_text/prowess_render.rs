use super::super::token::{
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
    TermCase,
};
use super::{CanonicalAbility, RulesTextRenderer};
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityTrait, AbilityZone, DefinitionCatalog,
    SourceTapCondition, TargetPredicate, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter,
};
use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, DurationKind, Operation, ProgramKind, ValueType,
};

impl RulesTextRenderer<'_> {
    pub(super) fn render_prowess(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let invalid = || RulesTextErrorKind::InvalidProgramShape("prowess trigger and pump");
        if canonical.kind != AbilityKind::Triggered || !is_prowess_keyword(self.catalog, ability) {
            return Err(invalid());
        }
        let keyword = self
            .catalog
            .registries
            .keywords
            .id_for("Prowess")
            .ok_or(RulesTextErrorKind::MissingMechanic)?;
        let mut tokens = vec![RulesTextToken::Keyword(keyword, TermCase::Canonical)];
        if self.reminder_policy == ReminderPolicy::Standard {
            tokens.push(RulesTextToken::Text(" (Whenever you cast a noncreature spell, this creature gets +1/+1 until end of turn.)".to_owned()));
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens,
        })
    }
}

/// Whether `ability` is the typed prowess trigger: on the battlefield, whenever
/// its controller casts a noncreature spell, the source gets +1/+1 until end of
/// turn. The renderer prints the keyword for it, and the class contract treats
/// it as a keyword rather than a printed unit, as it does exalted.
#[must_use]
pub fn is_prowess_keyword(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let expected = TriggerDefinition {
        event: TriggerEventKind::SpellCast,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: TriggerActivationCostFilter::Any,
        activation_kind_filter: TriggerActivationKindFilter::Any,
        condition_program: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: ZoneChangeReasonFilter::Any,
        object_filter: Some(TargetPredicate::SpellNoncreature),
        controller_scope: TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: TriggerSubject::Any,
        captures: Vec::new(),
        observation_condition: None,
    };
    ability.kind == AbilityKind::Triggered
        && ability.trigger.as_deref() == Some(&expected)
        && ability.active_zones.zones.as_slice() == [AbilityZone::Battlefield]
        && crate::ability_contract::unstaged_metadata(ability)
        && ability.targets.is_empty()
        && ability.static_contributions.is_empty()
        && ability.traits.iter().copied().collect::<Vec<_>>() == [AbilityTrait::TriggeredAbility]
        && ability.programs
            == (AbilityPrograms {
                resolution: ability.programs.resolution,
                continuous: ability.programs.continuous.clone(),
                ..AbilityPrograms::default()
            })
        && valid_pump(catalog, ability)
}

fn valid_pump(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let Some(resolution) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    let [continuous_id] = ability.programs.continuous.as_slice() else {
        return false;
    };
    let Some(continuous) = catalog.program(*continuous_id) else {
        return false;
    };
    let captures = [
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
    ];
    if ability.captures != captures
        || resolution.captures != captures
        || continuous.captures != captures
        || !continuous.parameters.is_empty()
        || !matches!(
            crate::decode_static_operation(continuous),
            Ok(crate::StaticOperation::ModifyCapturedPowerToughness {
                target_capture: 0,
                power_capture: 1,
                toughness_capture: 2,
            })
        )
    {
        return false;
    }
    let [source, ability_parameter] = resolution.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ConstInt {
            out: power,
            value: 1,
        },
        Operation::ConstInt {
            out: toughness,
            value: 1,
        },
        Operation::Capture {
            capture_tag: 0,
            value: captured_source,
        },
        Operation::Capture {
            capture_tag: 1,
            value: captured_power,
        },
        Operation::Capture {
            capture_tag: 2,
            value: captured_toughness,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = resolution.operations.as_slice()
    else {
        return false;
    };
    resolution.kind == ProgramKind::TriggerResolution
        && source.value_type == ValueType::Object
        && ability_parameter.value_type == ValueType::Ability
        && source == captured_source
        && power == captured_power
        && toughness == captured_toughness
        && inputs.as_slice() == [*ability_parameter, *duration]
}
