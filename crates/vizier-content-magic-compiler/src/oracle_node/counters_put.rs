//! "A counter was put on it this turn" and "you've put a counter on it this
//! turn" (rule 122.6): the condition that the turn history of counters
//! answers, as a test of one object.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir::counter::CounterKind as OracleCounter;
use oracle_ir_grammar::model::ir;
use vizier_rules::ObjectPredicate;

use super::bindings::Scope;
use super::context::{Lowered, Lowering};
use super::filter::Inputs;

/// The counters that the condition asks for.
#[derive(Clone, Copy)]
pub(super) struct Puts<'a> {
    by: Option<&'a ir::PlayerRef>,
    kind: Option<&'a OracleCounter>,
}

impl Puts<'_> {
    /// Whether the question is for lore counters that the ability controller
    /// put.
    pub(super) fn own_lore(&self) -> bool {
        matches!(self.by, Some(ir::PlayerRef::AbilityController))
            && self.kind.and_then(super::vocabulary::resolved_counter)
                == Some(vizier_content_magic::CounterKind::Lore)
    }

    pub(super) fn predicate(
        self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        inputs: &mut Inputs,
    ) -> Lowered<ObjectPredicate> {
        let by = self
            .by
            .map(|player| inputs.player(lowering, scope, player))
            .transpose()?;
        let kind = self
            .kind
            .map(|kind| super::vocabulary::counter_kind(lowering, kind))
            .transpose()?;
        Ok(ObjectPredicate::CountersPut { by, kind })
    }
}

/// The counters put on `object` this turn, if the condition asks whether there
/// was one or more: the number of placements and the number of counters are
/// then both at least one.
pub(super) fn read(
    condition: &ir::Condition,
    object: fn(&ir::ObjectRef) -> bool,
) -> Option<Puts<'_>> {
    let ir::Condition::Compare {
        left:
            ir::Expr::EventHistory {
                event,
                measure,
                window: ir::HistoryWindow::ThisTurn,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = condition
    else {
        return None;
    };
    // A batch is counted by its total, and a plain event by how often.
    let event = if let ir::EventSpec::Batch {
        event,
        per: ir::BatchPer::Subject,
        count: None,
        including: None,
    } = event.as_ref()
        && matches!(measure, ir::HistoryMeasure::TotalAmount)
    {
        event.as_ref()
    } else if matches!(measure, ir::HistoryMeasure::Occurrences) {
        event.as_ref()
    } else {
        return None;
    };
    let ir::EventSpec::Counters {
        change: ir::CounterChange::Put,
        kind,
        objects: ir::ObjectFilter::SameObject(known),
        by,
    } = event
    else {
        return None;
    };
    let by = if let Some(players) = by {
        let ir::PlayerSet::One(player) = players else {
            return None;
        };
        Some(player)
    } else {
        None
    };
    object(known).then_some(Puts {
        by,
        kind: kind.as_ref(),
    })
}

/// The same question about the source, as a test of that object.
pub(super) fn of_source(condition: &ir::Condition) -> Option<ir::Condition> {
    read(condition, |object| matches!(object, ir::ObjectRef::Source))?;
    let ir::Condition::Compare { left, test } = condition else {
        return None;
    };
    let mut left = left.clone();
    let ir::Expr::EventHistory { event, .. } = &mut left else {
        return None;
    };
    let counted = if let ir::EventSpec::Batch { event: member, .. } = event.as_mut() {
        member.as_mut()
    } else {
        event.as_mut()
    };
    let ir::EventSpec::Counters { objects, .. } = counted else {
        return None;
    };
    *objects = ir::ObjectFilter::SameObject(ir::ObjectRef::Candidate);
    Some(ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter: ir::ObjectFilter::Condition(Box::new(ir::Condition::Compare {
            left,
            test: test.clone(),
        })),
    })
}
