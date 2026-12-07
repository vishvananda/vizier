//! Ordered Role creation and its distinct announced or reflexive targets.
use oracle_ir_grammar::model::ir::{
    self, Count, Expr::Constant, Instruction::Effect, ObjectRef, Operation,
    PlayerRef::AbilityController, PlayerSet::One, TargetSlot,
};

use super::super::Lowered;
use crate::{AbilityAst, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr};

pub(in crate::compiler::oracle_grammar::lowering) fn activated_sequence(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let [
        Effect {
            operation:
                Operation::Draw {
                    amount: Constant(1),
                    players: One(AbilityController),
                },
            ..
        },
        Effect {
            operation: creation,
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (role, target) = super::token(announcement, creation)?;
    let draw = EffectSpec::Primitive(EffectPrimitive::Draw {
        count: NumberExpr::Constant(1),
        recipient: EffectRecipient::AbilityController,
    });
    Some(super::activated_role(
        super::super::activation::fixed_activation(cost, limits)?,
        target?,
        vec![draw, role],
    ))
}

pub(in crate::compiler::oracle_grammar::lowering) fn spell_sequence(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let [
        Effect {
            operation: first,
            result,
        },
        Effect {
            operation: second, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    match (first, second) {
        (damage @ Operation::DealDamage { .. }, creation @ Operation::CreateTokens { .. }) => {
            damage_then_role(announcement, damage, creation)
        }
        (
            Operation::SetTapped {
                objects,
                tapped: true,
            },
            creation @ Operation::CreateTokens { .. },
        ) if super::super::first_target(objects) => {
            let (AbilityAst::SpellEffects(mut spell), syntax, mechanic) =
                super::spell(announcement, creation)?
            else {
                return None;
            };
            let [target] = spell.targets.as_slice() else {
                return None;
            };
            (target.minimum == 1).then_some(())?;
            spell.effects.insert(
                0,
                EffectSpec::SetTapped {
                    tapped: true,
                    recipient: EffectRecipient::Target,
                },
            );
            Some((AbilityAst::SpellEffects(spell), syntax, mechanic))
        }
        (
            creation @ Operation::CreateTokens { .. },
            Operation::ReflexiveTrigger {
                performed: Some(performed),
                condition: None,
                announcement: followup_targets,
                body: fight,
            },
        ) if performed.0 == result.0 => {
            role_then_fight(announcement, creation, followup_targets, fight)
        }
        _ => None,
    }
}

fn damage_then_role(
    announcement: &ir::Announcement,
    damage: &Operation,
    creation: &Operation,
) -> Option<Lowered> {
    let [
        first @ ir::TargetSpec {
            slot: TargetSlot(0),
            chooser: None,
            count: Count::Exactly(Constant(1)),
            distribute: None,
            constraints,
            ..
        },
        role @ ir::TargetSpec {
            slot: TargetSlot(1),
            ..
        },
    ] = announcement.targets.as_slice()
    else {
        return None;
    };
    if announcement.modes.is_some() || !constraints.is_empty() {
        return None;
    }
    let (AbilityAst::SpellEffects(damage), ..) = super::super::damage::spell(first, damage)? else {
        return None;
    };
    let (effect, target) = super::role_in_slot(creation, role)?;
    crate::compiler_role_damage::damage_then_role(damage, target, effect)
}

fn role_then_fight(
    announcement: &ir::Announcement,
    creation: &Operation,
    followup_targets: &ir::Announcement,
    fight: &ir::Program,
) -> Option<Lowered> {
    let [
        target @ ir::TargetSpec {
            slot: TargetSlot(1),
            chooser: None,
            count: Count::UpTo(Constant(1)),
            distribute: None,
            constraints,
            players: None,
            ..
        },
    ] = followup_targets.targets.as_slice()
    else {
        return None;
    };
    if followup_targets.modes.is_some()
        || !constraints.is_empty()
        || !super::super::target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
        || !matches!(
            super::super::single_operation(fight)?,
            Operation::Keyword {
                actor: One(AbilityController),
                action: ir::KeywordAction::Fight {
                    first: ObjectRef::Target {
                        slot: TargetSlot(0),
                        index: 0
                    },
                    second: ObjectRef::Target {
                        slot: TargetSlot(1),
                        index: 0
                    },
                },
            }
        )
    {
        return None;
    }
    let (AbilityAst::SpellEffects(spell), ..) = super::spell(announcement, creation)? else {
        return None;
    };
    if spell.targets.first()?.minimum != 1 {
        return None;
    }
    let mut fight_target =
        crate::ability_spec::one(super::super::fight::entry_target(&target.filter)?);
    fight_target.minimum = 0;
    crate::compiler_role_reflexive::attach_fight(spell, fight_target)
}
