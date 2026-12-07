use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, ProgramKind, Register, ValueType,
};

use super::{
    AbilitySpec, BasePowerToughnessValue, ContributionKind, EffectRecipient, EffectSpec, Program,
    captured_keyword_contribution, captured_power_toughness_contribution,
    captured_power_toughness_contribution_for, captured_power_toughness_contribution_for_recipient,
    granted_and_relational_contributions, recipient_capture, target_controller_effect_captures,
};
use crate::compiler_continuous_effect::captured_controller_contribution;

pub(super) fn explicit_contributions(spec: &AbilitySpec) -> Vec<Program> {
    if let Some(contributions) = crate::compiler_backup::contributions(spec) {
        return contributions;
    }
    match spec.effects.as_slice() {
        [
            EffectSpec::LibraryTop(crate::LibraryTopAction::AttachedControllerLandBranch {
                ..
            }),
        ] => vec![captured_power_toughness_contribution()],
        [EffectSpec::Enlist] => vec![vizier_content_magic::enlist_contribution()],
        [
            EffectSpec::CantBeBlockedUntilEndOfTurn {
                recipient: EffectRecipient::Target,
            },
            EffectSpec::Primitive(crate::EffectPrimitive::Draw { .. }),
        ] => {
            vec![super::captured_unblockable_contribution()]
        }
        [
            EffectSpec::CombatCountPowerToughness {
                recipient: EffectRecipient::Source,
                ..
            },
        ] => vec![
            captured_power_toughness_contribution_for_recipient(
                ContributionKind::ModifyPowerToughness,
                EffectRecipient::Source,
            )
            .expect("source is a characteristic recipient"),
        ],
        [
            EffectSpec::Pump { .. }
            | EffectSpec::TargetPumpThenOptionalEquipment { .. }
            | EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { .. }),
        ]
        | [
            EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { .. }),
            EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                recipient: EffectRecipient::AbilityController,
                ..
            }),
        ]
        | [
            EffectSpec::DestroyObject {
                recipient: EffectRecipient::Target,
                ..
            },
            EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                rider: None,
                ..
            }),
        ]
        | [
            EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage { .. }),
            EffectSpec::Pump { .. },
        ] => {
            vec![captured_power_toughness_contribution()]
        }
        [
            EffectSpec::Primitive(crate::EffectPrimitive::SetBaseCharacteristics {
                value: BasePowerToughnessValue::Fixed { toughness, .. },
                recipient,
            }),
        ] => vec![
            captured_power_toughness_contribution_for_recipient(
                if toughness.is_some() {
                    ContributionKind::SetBasePowerToughness
                } else {
                    ContributionKind::SetBasePower
                },
                *recipient,
            )
            .expect("characteristic recipient"),
        ],
        [
            EffectSpec::Primitive(crate::EffectPrimitive::SetBaseCharacteristics {
                value: BasePowerToughnessValue::TargetPowerPlus(_),
                ..
            }),
        ] => vec![captured_power_toughness_contribution_for(
            ContributionKind::SetBaseToughness,
        )],
        [
            EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters { .. }),
            EffectSpec::ExploitPayoff(crate::ExploitPayoff::SourceKeywordOnExploitedDeath {
                ..
            }),
        ]
        | [EffectSpec::GrantKeyword { .. }] => vec![captured_keyword_contribution()],
        [EffectSpec::RelatedObjectsGainKeyword { .. }] => {
            vec![captured_keyword_contribution()]
        }
        [EffectSpec::AcquireControlOfRelatedObjects { .. }] => {
            vec![captured_controller_contribution(
                target_controller_effect_captures(),
            )]
        }
        [
            EffectSpec::RampageGrant {
                recipient: EffectRecipient::Target,
                granted_ability_ordinal,
                only_if_absent,
                ..
            },
        ] => vec![crate::compiler_static::targeted_grant_ability_program(
            *granted_ability_ordinal,
            *only_if_absent,
        )],
        [
            EffectSpec::GiveAbility {
                granted_ability_ordinal: ordinal,
                recipient: EffectRecipient::Target,
                ..
            },
        ]
        | [
            EffectSpec::ChangeTextWords(_),
            EffectSpec::GiveAbility {
                granted_ability_ordinal: ordinal,
                recipient: EffectRecipient::Target,
                ..
            },
        ] => vec![crate::compiler_static::targeted_grant_ability_program(
            *ordinal, false,
        )],
        effects => granted_and_relational_contributions(effects),
    }
}

pub(super) fn captured_mana_value_power_toughness_contribution(
    recipient: EffectRecipient,
) -> Option<Program> {
    let affected = Register::new(0, ValueType::Object);
    let mana_value = Register::new(1, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![affected],
        captures: vec![recipient_capture(recipient)?],
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::Query {
                out: mana_value,
                kind: vizier_rules::QueryKind::ObjectManaValue,
                inputs: vec![affected],
            },
            Operation::EmitContribution {
                kind: ContributionKind::SetBasePowerToughness,
                inputs: vec![mana_value, mana_value],
            },
            Operation::Return,
        ],
    })
}
