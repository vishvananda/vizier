//! Bind alternate-cost decisions, top-card movement, and exact exile receipts.
use oracle_ir_grammar::model::ir::{
    self as ir, CardPlayAction, Change, Condition, Duration, EffectEvaluation, EffectSubjects,
    EventZone, ExileVisibility, Expr, Instruction, MovementDestination, ObjectFilter, ObjectKind,
    ObjectPhase, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerRule, PlayerSet, PriorOutcome,
    Program, ResultId, SequenceEnd, ZoneScope,
};

const DISCARDED_RESULT: u32 = u32::MAX;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct PaidAlternateTop {
    pub(super) ordinary_count: u16,
}

pub(super) fn freerunning_top(
    announcement: &ir::Announcement,
    body: &Program,
) -> Option<PaidAlternateTop> {
    if announcement.modes.is_some() || !announcement.targets.is_empty() {
        return None;
    }
    let [
        Instruction::If {
            condition: Condition::Outcome(PriorOutcome::FreerunningPaid),
            then,
            otherwise,
        },
        Instruction::Effect {
            operation: Operation::JoinResults { results },
            result: joined,
        },
        rest @ ..,
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (paid_result, Expr::AnnouncedX) = exile_top(then)? else {
        return None;
    };
    let (normal_result, Expr::Constant(ordinary_count)) = exile_top(otherwise)? else {
        return None;
    };
    let ordinary_count = u16::try_from(*ordinary_count).ok()?;
    if !(1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(&ordinary_count)
        || [paid_result, normal_result, joined.0].contains(&DISCARDED_RESULT)
        || paid_result == normal_result
        || joined.0 == paid_result
        || joined.0 == normal_result
        || !same_branch_receipts(results, paid_result, normal_result)
    {
        return None;
    }
    // The current grammar also emits an unused join with the discarded-result
    // sentinel. Accept it only if it names exactly the same two branches.
    let last = match rest {
        [permission] => permission,
        [
            Instruction::Effect {
                operation: Operation::JoinResults { results },
                result: ResultId(DISCARDED_RESULT),
            },
            permission,
        ] if same_branch_receipts(results, paid_result, normal_result) => permission,
        _ => return None,
    };
    play_after_receipt(last, joined.0)?;
    Some(PaidAlternateTop { ordinary_count })
}

fn same_branch_receipts(ids: &[ResultId], a: u32, b: u32) -> bool {
    matches!(ids, [left, right] if (left.0, right.0)==(a,b) || (left.0, right.0)==(b,a))
}

fn exile_top(program: &Program) -> Option<(u32, &Expr)> {
    let [
        Instruction::Effect {
            result,
            operation:
                Operation::Move {
                    objects:
                        ObjectSet::Take {
                            from: SequenceEnd::Top,
                            objects,
                            count,
                        },
                    destination:
                        MovementDestination::Exile {
                            visibility: ExileVisibility::FaceUp,
                            arrival,
                        },
                    qualifiers,
                },
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    (qualifiers.is_empty()
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && matches!(
            objects.as_ref(),
            ObjectSet::Zone {
                scope: ZoneScope::Players {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    zone: EventZone::Library,
                },
                kind: ObjectKind::Card,
                filter: ObjectFilter::Any,
            }
        ))
    .then_some((result.0, count))
}

fn play_after_receipt(instruction: &Instruction, receipt: u32) -> Option<()> {
    let Instruction::Effect {
        operation:
            Operation::CreateContinuousEffect {
                source: ObjectRef::Source,
                affected: EffectSubjects::Players(PlayerSet::One(PlayerRef::AbilityController)),
                duration: Duration::UntilEndOfNextTurn(PlayerRef::AbilityController),
                evaluation: EffectEvaluation::LiveObjects,
                changes,
            },
        ..
    } = instruction
    else {
        return None;
    };
    let [
        Change::PlayerRule(PlayerRule::PlayPermission {
            action: CardPlayAction::Either,
            cards:
                ObjectSet::Transition {
                    phase: ObjectPhase::After,
                    result,
                },
            cast_effects: None,
            counter_payment: None,
            filter: ObjectFilter::Any,
            origins,
            terms: None,
        }),
    ] = changes.as_slice()
    else {
        return None;
    };
    (result.0 == receipt && matches!(origins.0.as_slice(), [EventZone::Exile])).then_some(())
}

#[cfg(test)]
#[path = "compiler_oracle_grammar_freerunning_top_receipt_tests.rs"]
mod tests;
