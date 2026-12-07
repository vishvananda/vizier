use oracle_ir_grammar::model::ir;

use super::super::super::keywords;
use super::super::{
    Lowered, attached_effects, first_target, single_announced_target, single_operation, unannounced,
};
use super::{creature_filter, first_player, plain_player};

pub(super) fn domain_player_spell(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use attached_effects::basic_land_type_coefficient;
    use ir::{Operation, PlayerRef, PlayerSet::One};
    match single_operation(body)? {
        Operation::GainLife {
            players: One(PlayerRef::AbilityController),
            amount,
        } if unannounced(announcement) => {
            let per_type = basic_land_type_coefficient(amount, |player| {
                matches!(player, PlayerRef::AbilityController)
            })?;
            (per_type > 0).then(|| crate::compiler_domain::life_gain(per_type))
        }
        Operation::Draw { players, amount }
            if first_player(players) && plain_player(single_announced_target(announcement)?) =>
        {
            let per_type = basic_land_type_coefficient(amount, |player| {
                matches!(
                    player,
                    PlayerRef::Target {
                        slot: ir::TargetSlot(0),
                        index: 0,
                    }
                )
            })?;
            (per_type == 1).then(crate::compiler_domain::target_draw)
        }
        _ => None,
    }
}

pub(super) fn domain_pump(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    use ir::{
        Change, EffectEvaluation, EffectSubjects, Expr, Instruction, ObjectRef, Operation,
        PlayerRef,
    };
    let [
        Instruction::Effect {
            result,
            operation: Operation::BindValue { value },
        },
        Instruction::Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: EffectSubjects::Objects(affected),
                    changes,
                    duration: ir::Duration::EndOfTurn,
                    evaluation: EffectEvaluation::Snapshot,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(
        attached_effects::basic_land_type_controller(value),
        Some(PlayerRef::AbilityController)
    ) || !first_target(affected)
    {
        return None;
    }
    let [
        Change::Pump {
            power: Expr::BoundValue(power),
            toughness: Expr::BoundValue(toughness),
        },
        Change::GrantKeyword(keyword),
    ] = changes.as_slice()
    else {
        return None;
    };
    if result.0 != power.0 || result.0 != toughness.0 {
        return None;
    }
    Some(crate::compiler_domain_pump::spell(
        creature_filter(single_announced_target(announcement)?)?,
        keywords::granted_flag(keyword)?,
    ))
}
