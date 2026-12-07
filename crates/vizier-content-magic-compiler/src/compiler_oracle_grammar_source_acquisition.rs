//! End-step source damage guarded by a controller's turn acquisition history.
use oracle_ir_grammar::model::ir;

use super::super::{Lowered, single_operation, unannounced};
use ir::{
    Announcement, Comparison, Condition, EventSpec, Expr, HistoryMeasure, HistoryWindow,
    Instruction, NumberTest, ObjectEvent, ObjectFilter, ObjectRef, Operation, PlayerEvent,
    PlayerRef, PlayerSet, Program, Recipients, TurnPoint,
};

pub(super) fn lower(
    event: &EventSpec,
    condition: &Condition,
    announcement: &Announcement,
    body: &Program,
) -> Option<Lowered> {
    if !matches!(
        event,
        EventSpec::Turn {
            point: TurnPoint::EndStepBegins,
            players: PlayerSet::One(PlayerRef::AbilityController),
        }
    ) || !unannounced(announcement)
        || !source_did_not_attack(condition)
    {
        return None;
    }
    let [
        Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() || !source_was_not_acquired(condition) {
        return None;
    }
    let Operation::DealDamage {
        source: ObjectRef::Source,
        recipients: Recipients::Players(PlayerSet::One(PlayerRef::AbilityController)),
        amount: Expr::Constant(amount),
        preventable: true,
        rider: None,
        additional: additional_damage,
    } = single_operation(then)?
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    (*amount > 0)
        .then(|| crate::compiler_triggers::end_step::damage_unless_source_acquired(*amount))
}

fn source_did_not_attack(condition: &Condition) -> bool {
    let Condition::ObjectMatches {
        object: ObjectRef::Source,
        filter: ObjectFilter::Condition(attack),
    } = condition
    else {
        return false;
    };
    matches!(
        history_absent(attack),
        Some(EventSpec::Object {
            event: ObjectEvent::Attacks,
            objects: ObjectFilter::SameObject(ObjectRef::Candidate),
        })
    )
}

fn source_was_not_acquired(condition: &Condition) -> bool {
    let Some(EventSpec::AnyOf(events)) = history_absent(condition) else {
        return false;
    };
    let [first, second] = events.as_slice() else {
        return false;
    };
    gained_control(first) && entered_under_control(second)
        || gained_control(second) && entered_under_control(first)
}

fn history_absent(condition: &Condition) -> Option<&EventSpec> {
    let Condition::Not(occurred) = condition else {
        return None;
    };
    let Condition::Compare {
        left:
            Expr::EventHistory {
                event,
                window: HistoryWindow::ThisTurn,
                measure: HistoryMeasure::Occurrences,
            },
        test: NumberTest::Compare { comparison, value },
    } = occurred.as_ref()
    else {
        return None;
    };
    matches!(
        (comparison, value),
        (Comparison::Greater, Expr::Constant(0)) | (Comparison::GreaterOrEqual, Expr::Constant(1))
    )
    .then_some(event.as_ref())
}

fn gained_control(event: &EventSpec) -> bool {
    matches!(
        event,
        EventSpec::ControlChanges {
            objects: ObjectFilter::SameObject(ObjectRef::Source),
            from: PlayerSet::All,
            to: PlayerSet::One(PlayerRef::AbilityController),
        }
    )
}

fn entered_under_control(event: &EventSpec) -> bool {
    let EventSpec::Player {
        event: PlayerEvent::EntersUnderControl,
        players: PlayerSet::All,
        objects: Some(ObjectFilter::AllOf(filters)),
    } = event
    else {
        return false;
    };
    matches!(
        filters.as_slice(),
        [
            ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
            ObjectFilter::SameObject(ObjectRef::Source)
        ] | [
            ObjectFilter::SameObject(ObjectRef::Source),
            ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
        ]
    )
}
