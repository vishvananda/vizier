//! Captured rules on the controller of a resolving spell.

use std::collections::BTreeSet;

use crate::{EffectDuration, EffectRecipient, EffectSpec};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CapturedRuleKind, DurationKind, DurationPlayer,
    IR_VERSION, Operation, Program, ProgramKind, Register, ValueType,
};

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::CreateRuleEffect {
        rule,
        recipient: EffectRecipient::AbilityController,
        duration,
    } = effect
    else {
        return None;
    };

    let duration_kind = match (rule, duration) {
        (CapturedRuleKind::CastSpellsAsThoughFlash, EffectDuration::UntilEndOfTurn) => {
            DurationKind::UntilEndOfTurn
        }
        (
            CapturedRuleKind::PlayerLifeTotalLocked
            | CapturedRuleKind::PlayerProtectionFromEverything,
            EffectDuration::UntilNextTurn {
                player: DurationPlayer::EffectController,
            },
        ) => DurationKind::UntilNextTurn {
            player: DurationPlayer::EffectController,
        },
        _ => return None,
    };
    let controller = Register::new(0, ValueType::Player);
    let target = Register::new(1, ValueType::Target);
    let duration = Register::new(2, ValueType::Duration);
    let rule_register = Register::new(3, ValueType::CapturedRule);
    let lowered =
        crate::compiler_rule_effect::lower(*rule, target, duration, rule_register, duration_kind)?;

    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateRuleEffect,
        )]),
        operations: std::iter::once(Operation::AsTarget {
            out: target,
            input: controller,
        })
        .chain(lowered.operations)
        .chain(std::iter::once(Operation::Return))
        .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captured_player_restrictions_expire_at_controllers_next_turn() {
        for rule in [
            CapturedRuleKind::PlayerLifeTotalLocked,
            CapturedRuleKind::PlayerProtectionFromEverything,
        ] {
            let effect = EffectSpec::CreateRuleEffect {
                rule,
                recipient: EffectRecipient::AbilityController,
                duration: EffectDuration::UntilNextTurn {
                    player: DurationPlayer::EffectController,
                },
            };
            let program = lower_effect(&effect).expect("player restriction");
            assert!(program.operations.iter().any(|op| matches!(
                op,
                Operation::ConstDuration {
                    value: DurationKind::UntilNextTurn {
                        player: DurationPlayer::EffectController
                    },
                    ..
                }
            )));
            assert!(program.operations.iter().any(|op| matches!(op,
                Operation::ConstCapturedRule { value, .. } if *value == rule
            )));
            let wrong_duration = EffectSpec::CreateRuleEffect {
                rule,
                recipient: EffectRecipient::AbilityController,
                duration: EffectDuration::UntilEndOfTurn,
            };
            assert!(lower_effect(&wrong_duration).is_none());
        }
    }
}
