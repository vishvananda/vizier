//! End-step destruction that asks which permanents could have declared an attack.
use oracle_ir_grammar::model::{
    ir::{
        self, Comparison, Condition, EventSpec, EventZone, Expr, HistoryMeasure, HistoryWindow,
        NumberTest, ObjectEvent, ObjectFilter as Filter, ObjectKind, ObjectRef, ObjectSet,
        ObjectState, Operation, PlayerSet, TurnPoint, ZoneScope,
    },
    mtg_types::CardType,
};

use super::super::{Lowered, single_operation, unannounced};

pub(super) fn lower(
    event: &EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !unannounced(announcement)
        || !matches!(
            event,
            EventSpec::Turn {
                players: PlayerSet::All,
                point: TurnPoint::EndStepBegins,
            }
        )
    {
        return None;
    }
    let Operation::Destroy {
        objects:
            ObjectSet::Zone {
                kind: ObjectKind::Permanent,
                scope: ZoneScope::Shared(EventZone::Battlefield),
                filter: Filter::AllOf(filters),
            },
        regeneration: true,
    } = single_operation(body)?
    else {
        return None;
    };
    if filters.len() != 4
        || !filters.iter().any(is_creature)
        || !filters.iter().any(|filter| matches!(filter, Filter::Not(inner) if matches!(inner.as_ref(), Filter::Tapped)))
        || !filters.iter().any(|filter| matches!(filter, Filter::Condition(condition) if did_not_attack(condition)))
        || !filters.iter().any(|filter| matches!(filter, Filter::Not(inner) if excluded_as_unable(inner)))
    {
        return None;
    }
    Some(crate::compiler_triggers::end_step::destroy_eligible_untapped_nonattackers())
}

fn is_creature(filter: &Filter) -> bool {
    matches!(filter, Filter::CardType(CardType::Creature))
}

fn excluded_as_unable(filter: &Filter) -> bool {
    matches!(filter, Filter::AllOf(filters) if matches!(filters.as_slice(),
        [Filter::State(ObjectState::CouldntAttack), Filter::CardType(CardType::Creature)]
        | [Filter::CardType(CardType::Creature), Filter::State(ObjectState::CouldntAttack)]))
}

fn did_not_attack(condition: &Condition) -> bool {
    let Condition::Not(not) = condition else {
        return false;
    };
    let Condition::Compare {
        left:
            Expr::EventHistory {
                event,
                window: HistoryWindow::ThisTurn,
                measure: HistoryMeasure::Occurrences,
            },
        test:
            NumberTest::Compare {
                comparison: Comparison::GreaterOrEqual,
                value: Expr::Constant(1),
            },
    } = not.as_ref()
    else {
        return false;
    };
    matches!(
        event.as_ref(),
        EventSpec::Object {
            event: ObjectEvent::Attacks,
            objects: Filter::SameObject(ObjectRef::Candidate),
        }
    )
}
