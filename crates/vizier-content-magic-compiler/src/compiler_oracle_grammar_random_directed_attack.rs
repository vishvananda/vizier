//! Bind an unannounced random opponent to a same-combat attack requirement.

use oracle_ir_grammar::model::ir::{
    Announcement, AttackDefenders, Change, Duration, EffectEvaluation, EffectSubjects, EventSpec,
    Expr, Instruction, ObjectAction, ObjectRef, ObjectSet, Operand, Operation, PlayerRef,
    PlayerSet, Program, RequirementAmount, RuleChange, TurnPoint, ValueKind,
};

use crate::{EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerStep, ability_spec};

use super::{Lowered, unannounced};

pub(super) fn lower(
    event: &EventSpec,
    announcement: &Announcement,
    body: &Program,
) -> Option<Lowered> {
    if !unannounced(announcement)
        || !matches!(
            event,
            EventSpec::Turn {
                players: PlayerSet::One(PlayerRef::AbilityController),
                point: TurnPoint::CombatBegins,
            }
        )
    {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::ChooseAtRandom {
                    kind: ValueKind::Player,
                    options,
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
                    changes,
                    duration: Duration::EndOfCombat,
                    evaluation: EffectEvaluation::LiveObjects,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(
        options.as_slice(),
        [Operand::Players(PlayerSet::OpponentsOf(
            PlayerRef::AbilityController
        ))]
    ) || !matches!(
        changes.as_slice(),
        [Change::Rule(RuleChange::RequireCombat {
            action: ObjectAction::Attack(AttackDefenders::Players(PlayerSet::One(
                PlayerRef::Chosen
            ))),
            amount: RequirementAmount::AtLeast(Expr::Constant(1)),
        })]
    ) {
        return None;
    }
    let trigger = ability_spec::step_trigger_spec(
        TriggerStep::BeginningOfCombat,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    Some((
        ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::RequireSourceAttackAtRandomOpponent],
        ),
        "trigger.random_opponent_directed_attack",
        "combat.random_opponent_directed_attack",
    ))
}
