//! Typed resolution branches that test the battlefield permanent count.

use oracle_ir_grammar::model::{
    ir::{self, ManaColor},
    mtg_types::{CardType, SubType},
};

use super::super::{Lowered, single_announced_target, single_operation, unannounced};

pub(super) fn upkeep_source_control(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        EffectSubjects, EventSpec, Instruction::If, ObjectFilter, ObjectRef, ObjectSet, Operation,
        PlayerRef, PlayerRef::AbilityController, PlayerSet, TurnPoint,
    };
    let target = single_announced_target(announcement)?;
    if !matches!(
        event,
        EventSpec::Turn {
            players: PlayerSet::One(AbilityController),
            point: TurnPoint::UpkeepBegins,
        }
    ) || target.kind != ir::TargetKind::Player
        || !matches!(target.filter, ObjectFilter::Any)
        || !matches!(
            target.players,
            Some(PlayerSet::OpponentsOf(AbilityController))
        )
    {
        return None;
    }
    let [
        If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
        changes,
        duration: ir::Duration::Indefinite,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = single_operation(then)?
    else {
        return None;
    };
    let [ir::Change::SetController(PlayerRef::Target { slot, index: 0 })] = changes.as_slice()
    else {
        return None;
    };
    if slot.0 != target.slot.0 || !otherwise.instructions.is_empty() {
        return None;
    }
    Some(
        crate::compiler_triggers::ice::upkeep_parity_controller_change(permanent_count_is_even(
            condition,
        )?),
    )
}

pub(super) fn mountain_mana(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{EventSpec, Instruction::If, PlayerSet, TurnPoint};
    if !matches!(
        event,
        EventSpec::Turn {
            players: PlayerSet::All,
            point: TurnPoint::UpkeepBegins,
        }
    ) || !unannounced(announcement)
    {
        return None;
    }
    let [
        If {
            condition: odd,
            then: odd_effects,
            otherwise: odd_else,
        },
        If {
            condition: even,
            then: even_effects,
            otherwise: even_else,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if permanent_count_is_even(odd) != Some(false)
        || permanent_count_is_even(even) != Some(true)
        || !odd_else.instructions.is_empty()
        || !even_else.instructions.is_empty()
        || !mountain_branch(odd_effects, false)
        || !mountain_branch(even_effects, true)
    {
        return None;
    }
    Some(crate::compiler_triggers::ice::permanent_count_parity_mountain_mana())
}

fn permanent_count_is_even(condition: &ir::Condition) -> Option<bool> {
    use ir::{Condition, Expr, NumberTest, ObjectFilter};
    let Condition::Compare {
        left: Expr::CountObjects(objects),
        test:
            NumberTest::Compare {
                comparison: ir::Comparison::SameParity,
                value: Expr::Constant(parity @ (0 | 1)),
            },
    } = condition
    else {
        return None;
    };
    matches!(objects.battlefield_filter()?, ObjectFilter::Any).then_some(*parity == 0)
}

fn mountain_branch(body: &ir::Program, even: bool) -> bool {
    use ir::{
        Duration::EndOfTurn, EffectSubjects, Expr::Constant, Instruction::Effect,
        ObjectFilter as Filter, ObjectRef::Source, Operation,
    };
    let [
        Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: Source,
                    affected: EffectSubjects::Objects(creatures),
                    changes,
                    duration: EndOfTurn,
                    evaluation: ir::EffectEvaluation::Snapshot,
                },
            ..
        },
        Effect { operation, .. },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    let Some(Filter::AllOf(filters)) = creatures.battlefield_filter() else {
        return false;
    };
    let delta = if even { -1 } else { 1 };
    matches!(
        filters.as_slice(),
        [
            Filter::CardType(CardType::Creature),
            Filter::Color(ManaColor::Red)
        ] | [
            Filter::Color(ManaColor::Red),
            Filter::CardType(CardType::Creature)
        ]
    ) && matches!(
        changes.as_slice(),
        [ir::Change::Pump { power: Constant(power), toughness: Constant(toughness) }]
            if *power == delta && *toughness == delta
    ) && if even {
        mountains_produce_colorless(operation)
    } else {
        mountains_add_red(operation)
    }
}

fn mountains_add_red(operation: &ir::Operation) -> bool {
    use ir::{EventSpec, ObjectFilter, PlayerEvent, PlayerRef, PlayerSet};
    let ir::Operation::CreateTrigger {
        event,
        duration: ir::Duration::EndOfTurn,
        announcement,
        body,
        once: false,
        intervening_if: None,
    } = operation
    else {
        return false;
    };
    unannounced(announcement)
        && matches!(
            event.as_ref(),
            EventSpec::Player {
                event: PlayerEvent::TapsForMana,
                objects: Some(ObjectFilter::Subtype(SubType::Mountain)),
                players: PlayerSet::All,
            }
        )
        && matches!(
            single_operation(body),
            Some(ir::Operation::AddMana {
                players: PlayerSet::One(PlayerRef::EventSubject),
                mana: ir::ManaProduction::Amount {
                    color: ManaColor::Red,
                    amount: ir::Expr::Constant(1)
                },
                restriction: None,
            })
        )
}

fn mountains_produce_colorless(operation: &ir::Operation) -> bool {
    use ir::{ObjectFilter, Operand, PlayerSet};
    let ir::Operation::GameEffect {
        until: ir::Duration::EndOfTurn,
        effect,
    } = operation
    else {
        return false;
    };
    let Operand::Term {
        family,
        form,
        operands,
    } = effect.as_ref()
    else {
        return false;
    };
    family == "GameEffect"
        && form == "PermanentsTappedByPlayerForManaProduceColorlessInstead"
        && matches!(operands.as_slice(), [Operand::Objects(mountains), Operand::Players(PlayerSet::All)]
            if matches!(mountains.battlefield_filter(), Some(ObjectFilter::Subtype(SubType::Mountain))))
}
