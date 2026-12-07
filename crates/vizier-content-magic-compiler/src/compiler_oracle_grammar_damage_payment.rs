//! Bind restrictions on paying X to a spell's damage and life gain receipts.

use oracle_ir_grammar::model::ir;

use super::super::{Lowered, damage, player_rules::mana_kind, single_target};
use crate::{DamageLifeGainLimit, ManaKindSet, TargetSpecPredicate};

pub(super) fn restriction(ability: &ir::Ability) -> Option<ManaKindSet> {
    let ir::Ability::Casting(ir::CastingRule::RestrictMana {
        portion: ir::ManaCostPortion::X,
        filter: ir::ManaPaymentFilter::Colors(colors),
    }) = ability
    else {
        return None;
    };
    let kinds = colors.iter().map(mana_kind).collect::<Option<Vec<_>>>()?;
    let set = ManaKindSet::from_kinds(kinds.iter().copied());
    (!set.is_empty() && set.kinds().len() == kinds.len()).then_some(set)
}

pub(super) fn spell(requirement: ManaKindSet, ability: &ir::Ability) -> Option<Lowered> {
    use ir::{Expr, Instruction::Effect, Operation, PlayerRef, PlayerSet};

    let ir::Ability::Spell { announcement, body } = ability else {
        return None;
    };
    let [
        Effect {
            result,
            operation:
                Operation::DealDamage {
                    source: ir::ObjectRef::Source,
                    recipients,
                    amount: Expr::AnnouncedX,
                    preventable: true,
                    rider: None,
                    additional: additional_damage,
                },
        },
        Effect {
            operation:
                Operation::GainLife {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    if damage::target(single_target(announcement)?, recipients)? != TargetSpecPredicate::Any {
        return None;
    }
    let limit = match amount {
        Expr::ClampedDamage(damage) if damage.0 == result.0 => {
            DamageLifeGainLimit::DamagedRecipientBeforeDamage
        }
        Expr::Minimum(left, right) => {
            let (
                Expr::ClampedDamage(damage),
                Expr::ManaOf {
                    mana: ir::ManaOccurrence::SpentOnX,
                    filter:
                        ir::SpentManaFilter {
                            colors: Some(colors),
                            snow: false,
                        },
                },
            ) = (left.as_ref(), right.as_ref())
            else {
                return None;
            };
            let [color] = colors.as_slice() else {
                return None;
            };
            if damage.0 != result.0 {
                return None;
            }
            DamageLifeGainLimit::DamagedRecipientAndManaSpentOnVariable(mana_kind(color)?)
        }
        _ => return None,
    };
    Some(crate::compiler_damage::variable_mana_damage_life_gain(
        requirement,
        limit,
    ))
}
