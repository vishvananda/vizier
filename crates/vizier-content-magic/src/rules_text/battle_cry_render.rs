//! Recover battle cry from its complete typed trigger and locked set modifier.
use super::super::decode::ProgramDecoder;
use super::super::decode_numeric::{CombatRoleFilter, ObjectSetControllerFilter};
use super::super::token::{
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
};
use super::{CanonicalAbility, RulesTextRenderer};
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityZone, NumberExpr, PermanentType,
    SourceTapCondition, StaticOperation, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter,
};
use vizier_rules::{
    ActionKind, DurationKind, Operation, Program, ProgramKind, RegionKind, SelectorKind,
};

impl RulesTextRenderer<'_> {
    pub(super) fn render_battle_cry(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let invalid =
            || RulesTextErrorKind::InvalidProgramShape("battle cry trigger and set modifier");
        let expected = TriggerDefinition {
            event: TriggerEventKind::AttackersDeclared,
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
            object_filter: None,
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Source,
            captures: Vec::new(),
            observation_condition: None,
        };
        if !crate::ability_contract::unstaged_metadata(ability)
            || ability.kind != AbilityKind::Triggered
            || ability.trigger.as_deref() != Some(&expected)
            || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
            || !ability.targets.is_empty()
            || !ability.static_contributions.is_empty()
            || ability.programs
                != (AbilityPrograms {
                    resolution: ability.programs.resolution,
                    continuous: ability.programs.continuous.clone(),
                    ..AbilityPrograms::default()
                })
        {
            return Err(invalid());
        }
        let resolution = ability
            .programs
            .resolution
            .and_then(|id| self.catalog.program(id))
            .ok_or_else(invalid)?;
        if !exact_resolution(resolution)
            || ProgramDecoder::new(resolution)?.object_set_pump(0, 1, 2, true, false)?
                != (
                    NumberExpr::Constant(1),
                    NumberExpr::Constant(0),
                    CombatRoleFilter::Attacking,
                    ObjectSetControllerFilter::Any,
                    None,
                    None,
                    None,
                    false,
                )
        {
            return Err(invalid());
        }
        let [contribution] = ability.programs.continuous.as_slice() else {
            return Err(invalid());
        };
        if self
            .catalog
            .program(*contribution)
            .map(crate::decode_static_operation)
            != Some(Ok(StaticOperation::ModifyCapturedPowerToughness {
                target_capture: 0,
                power_capture: 1,
                toughness_capture: 2,
            }))
        {
            return Err(invalid());
        }
        let mut tokens = vec![RulesTextToken::Text("Battle cry".to_owned())];
        if self.reminder_policy == ReminderPolicy::Standard {
            tokens.push(RulesTextToken::Text(" (Whenever this creature attacks, each other attacking creature gets +1/+0 until end of turn.)".to_owned()));
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens,
        })
    }
}

// Refuse extra operations, riders and selection axes rather than recognizing a
// valid pump hidden inside a larger program. The decoder checks register flow.
fn exact_resolution(program: &Program) -> bool {
    let [
        Operation::ResolveRegion {
            kind: RegionKind::Battlefield,
            owner: None,
            ..
        },
        Operation::ConstInt {
            value: creature_type,
            ..
        },
        Operation::Select {
            selector: SelectorKind::ObjectsInRegionByCardType,
            ..
        },
        Operation::Select {
            selector: SelectorKind::ObjectsInSetAttacking,
            ..
        },
        Operation::Select {
            selector: SelectorKind::ObjectsInSetOtherThanObject,
            ..
        },
        Operation::ForEach { operations, .. },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.kind == ProgramKind::TriggerResolution
        && *creature_type == i64::from(PermanentType::Creature.runtime_bit())
        && matches!(
            operations.as_slice(),
            [
                Operation::AsTarget { .. },
                Operation::ConstInt { value: 1, .. },
                Operation::ConstInt { value: 0, .. },
                Operation::Capture { capture_tag: 0, .. },
                Operation::Capture { capture_tag: 1, .. },
                Operation::Capture { capture_tag: 2, .. },
                Operation::ConstDuration {
                    value: DurationKind::UntilEndOfTurn,
                    ..
                },
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    continuation_slot: None,
                    item_bound: 1,
                    ..
                },
            ]
        )
}
