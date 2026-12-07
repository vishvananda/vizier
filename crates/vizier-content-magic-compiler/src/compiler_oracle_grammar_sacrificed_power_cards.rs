//! Card flow that reads the creature paid for this casting.

use oracle_ir_grammar::model::ir;

use crate::{EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, NumberQuery};

use super::{Lowered, casting_cost_object_property};

pub(super) fn spell(spell: &ir::Ability, cost_ordinal: usize) -> Option<Lowered> {
    let ir::Ability::Spell { announcement, body } = spell else {
        return None;
    };
    if let [
        ir::Instruction::Effect {
            operation: damage, ..
        },
        ir::Instruction::Effect {
            operation:
                ir::Operation::Draw {
                    amount: ir::Expr::Constant(cards),
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                },
            ..
        },
    ] = body.instructions.as_slice()
        && (1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(cards)
    {
        let (predicate, damage) =
            super::super::damage::sacrificed_power_effect(announcement, damage, cost_ordinal)?;
        return Some((
            crate::ability_spec::spell_effects(
                vec![crate::ability_spec::one(predicate)],
                vec![
                    damage,
                    EffectSpec::Primitive(EffectPrimitive::Draw {
                        count: NumberExpr::Constant(*cards),
                        recipient: EffectRecipient::AbilityController,
                    }),
                ],
                None,
            ),
            "spell.targeted_damage",
            "damage.targeted_numeric",
        ));
    }
    let count = NumberExpr::Extension(NumberQuery::AdditionalCostObjectPower);
    let reads_paid_power = |amount| {
        matches!(
            casting_cost_object_property(amount, cost_ordinal),
            Some(ir::Property::Power)
        )
    };
    match super::super::single_operation(body)? {
        ir::Operation::Draw {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount,
        } if super::super::unannounced(announcement) && reads_paid_power(amount) => {
            Some(crate::compiler_draw::controller_draw_with_count(count))
        }
        ir::Operation::Discard {
            players:
                ir::PlayerSet::One(ir::PlayerRef::Target {
                    slot: ir::TargetSlot(0),
                    index: 0,
                }),
            amount,
            random: false,
        } if reads_paid_power(amount) => {
            let target = super::super::single_announced_target(announcement)?;
            let predicate = super::super::activation_targets::player_target(target)?;
            Some((
                crate::ability_spec::spell_effects(
                    vec![crate::ability_spec::one(predicate)],
                    vec![EffectSpec::Primitive(EffectPrimitive::ChosenDiscard {
                        count,
                        player: EffectRecipient::Target,
                        chooser: EffectRecipient::Target,
                    })],
                    None,
                ),
                "spell.targeted_chosen_discard",
                "discard.targeted_chosen",
            ))
        }
        _ => None,
    }
}
