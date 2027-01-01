use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, IR_VERSION, Operation, Program, ProgramKind, Register, RestrictionKind,
    ValueType,
};

use crate::{
    EffectSpec, StaticDamageCardType, StaticDamageCondition, StaticDamageOutcome,
    StaticDamageRecipient, StaticDamageSource,
};

const CHOSEN_COLOR_DAMAGE_SOURCE_RUNTIME_VALUE: i64 = -1;
const LAST_CHOSEN_COLOR_DAMAGE_SOURCE_RUNTIME_VALUE: i64 = -2;
const ATTACHED_OBJECT_DAMAGE_SOURCE_RUNTIME_VALUE: i64 = -3;

#[cfg(test)]
#[path = "compiler_static_damage_attached.rs"]
mod attached;
#[path = "compiler_static_damage_attached_redirect.rs"]
mod attached_redirect;

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::StaticDamageInterception {
        source,
        recipient,
        condition,
        outcome,
    } = effect
    else {
        return None;
    };
    if let StaticDamageOutcome::ColorlessSourceForColors { mask } = outcome {
        return Some(color_override_program(*mask));
    }
    program(source, *recipient, *condition, *outcome)
}

fn color_override_program(mask: u8) -> Program {
    let colors_register = Register::new(0, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstInt {
                out: colors_register,
                value: i64::from(mask),
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::DamageSourceColorOverride,
                inputs: vec![colors_register],
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
pub(crate) fn assert_prismatic_ward_compiles_to_chosen_color_restriction() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let chosen_color = crate::compile_json_line(
        r#"{"oracle_id":"ad5e2cb0-00d7-4dad-b20e-23bd41ada398","name":"Prismatic Ward","layout":"normal","mana_cost":"{1}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nAs this Aura enters, choose a color.\nPrevent all damage that would be dealt to enchanted creature by sources of the chosen color.","colors":["W"],"keywords":["Enchant"]}"#,
        &ruleset,
    )
    .expect("chosen-color static damage restriction");
    assert_eq!(chosen_color.abilities.len(), 3);
    assert_eq!(
        crate::decode_static_restriction(&chosen_color.abilities[2].program),
        Ok(crate::StaticRestriction::DamageInterception {
            source: crate::StaticDamageSource::ChosenColor,
            recipient: crate::StaticDamageRecipient::AttachedObject,
            condition: crate::StaticDamageCondition::Always,
            outcome: crate::StaticDamageOutcome::Prevent,
        })
    );
}

pub(crate) fn program(
    source: &StaticDamageSource,
    recipient: StaticDamageRecipient,
    condition: StaticDamageCondition,
    outcome: StaticDamageOutcome,
) -> Option<Program> {
    let outcome_register = Register::new(0, ValueType::Int);
    let permanent_types_register = Register::new(1, ValueType::Int);
    let subtype_register = Register::new(1, ValueType::Subtype);
    let recipient_register = Register::new(2, ValueType::Int);
    let condition_register = Register::new(3, ValueType::Int);
    let value_register = Register::new(4, ValueType::Int);
    let (outcome, value) = match outcome {
        StaticDamageOutcome::Prevent => (1, 0),
        StaticDamageOutcome::AsInfect => (7, 0),
        StaticDamageOutcome::RedirectToSource => (2, 0),
        StaticDamageOutcome::ControllerLifeFloor { minimum } => (3, minimum),
        StaticDamageOutcome::RedirectToAttachedObject => (4, 0),
        StaticDamageOutcome::RedirectToAttachedObjectController => (5, 0),
        StaticDamageOutcome::RedirectToSourceController => (6, 0),
        // Its own restriction kind carries the colors; `lower_effect` emits it.
        StaticDamageOutcome::ColorlessSourceForColors { .. } => return None,
    };
    let recipient = match recipient {
        StaticDamageRecipient::Source => 1,
        StaticDamageRecipient::SourceAndCreaturesBandedWithSource => 2,
        StaticDamageRecipient::Controller => 3,
        StaticDamageRecipient::AttachedObject => 4,
        StaticDamageRecipient::All => 5,
        StaticDamageRecipient::AttachedObjectAndSource => 6,
        StaticDamageRecipient::ControllerCreatures => 7,
        StaticDamageRecipient::ControllerAndOtherPermanents => 8,
    };
    let mut condition = match condition {
        StaticDamageCondition::Always => 1,
        StaticDamageCondition::SourceAttacking => 2,
        StaticDamageCondition::SourceUntapped => 3,
        StaticDamageCondition::CombatOnly => 4,
        StaticDamageCondition::AttachedObjectNotEnchantment => 5,
        StaticDamageCondition::SourceUntappedCombat => 6,
    };
    if matches!(
        source,
        StaticDamageSource::BattlefieldTypes(_) | StaticDamageSource::BattlefieldSubtype(_)
    ) {
        condition |= vizier_content_magic::PERMANENT_DAMAGE_SOURCE_BIT;
    }
    let mut operations = vec![Operation::ConstInt {
        out: outcome_register,
        value: outcome,
    }];
    let (kind, source_register) = match source {
        StaticDamageSource::ChosenColor => {
            operations.push(Operation::ConstInt {
                out: permanent_types_register,
                value: CHOSEN_COLOR_DAMAGE_SOURCE_RUNTIME_VALUE,
            });
            (
                RestrictionKind::DamageInterception,
                permanent_types_register,
            )
        }
        StaticDamageSource::LastChosenColor => {
            operations.push(Operation::ConstInt {
                out: permanent_types_register,
                value: LAST_CHOSEN_COLOR_DAMAGE_SOURCE_RUNTIME_VALUE,
            });
            (
                RestrictionKind::DamageInterception,
                permanent_types_register,
            )
        }
        StaticDamageSource::AttachedObject => {
            operations.push(Operation::ConstInt {
                out: permanent_types_register,
                value: ATTACHED_OBJECT_DAMAGE_SOURCE_RUNTIME_VALUE,
            });
            (
                RestrictionKind::DamageInterception,
                permanent_types_register,
            )
        }
        StaticDamageSource::Any => {
            operations.push(Operation::ConstInt {
                out: permanent_types_register,
                value: 0,
            });
            (
                RestrictionKind::DamageInterception,
                permanent_types_register,
            )
        }
        StaticDamageSource::UnblockedCreature => {
            operations.push(Operation::ConstInt {
                out: permanent_types_register,
                value: vizier_content_magic::UNBLOCKED_CREATURE_DAMAGE_SOURCE,
            });
            (
                RestrictionKind::DamageInterception,
                permanent_types_register,
            )
        }
        StaticDamageSource::PermanentTypes(permanent_types)
        | StaticDamageSource::BattlefieldTypes(permanent_types) => {
            operations.push(Operation::ConstInt {
                out: permanent_types_register,
                value: i64::from(
                    permanent_types
                        .iter()
                        .fold(0_u8, |mask, value| mask | value.runtime_bit()),
                ),
            });
            (
                RestrictionKind::DamageInterception,
                permanent_types_register,
            )
        }
        StaticDamageSource::CardTypes(card_types)
        | StaticDamageSource::ChosenColorSpells(card_types) => {
            let chosen = if matches!(source, StaticDamageSource::ChosenColorSpells(_)) {
                vizier_content_magic::CHOSEN_COLOR_SPELL_BIT
            } else {
                0
            };
            operations.push(Operation::ConstInt {
                out: permanent_types_register,
                value: i64::from(card_types.iter().fold(chosen, |mask, card_type| {
                    mask | match card_type {
                        StaticDamageCardType::Instant => 1,
                        StaticDamageCardType::Sorcery => 2,
                    }
                })),
            });
            (
                RestrictionKind::CardTypeDamageInterception,
                permanent_types_register,
            )
        }
        StaticDamageSource::Subtype(subtype) | StaticDamageSource::BattlefieldSubtype(subtype) => {
            operations.push(Operation::ConstSubtype {
                out: subtype_register,
                value: subtype.clone(),
            });
            (RestrictionKind::SubtypeDamageInterception, subtype_register)
        }
    };
    operations.extend([
        Operation::ConstInt {
            out: recipient_register,
            value: recipient,
        },
        Operation::ConstInt {
            out: condition_register,
            value: condition,
        },
        Operation::ConstInt {
            out: value_register,
            value,
        },
        Operation::EmitRestriction {
            kind,
            inputs: vec![
                outcome_register,
                source_register,
                recipient_register,
                condition_register,
                value_register,
            ],
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations,
    })
}

#[cfg(test)]
pub(crate) fn assert_packet_contracts() {
    attached::assert_packet_contracts();
}

#[cfg(test)]
pub(crate) fn assert_attached_support() {
    attached_redirect::assert_support();
}
