//! "This enters tapped" and "this enters with counters" under a condition
//! that has no fixed exception. The entry keeps the plain operation and the
//! ability's condition program is asked before the permanent moves (rule
//! 614.12), so the permanent does not count itself on the battlefield.

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};

use super::super::condition_frame::{self, Frame};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::{NodeAbility, group};

/// Whether each instruction of both branches only taps the entering permanent
/// or gives it counters, with a keyword beside them.
pub(super) fn only_changes(then: &ir::Program, otherwise: &ir::Program) -> bool {
    !then.instructions.is_empty()
        && [then, otherwise].into_iter().all(|branch| {
            let mut counters = false;
            branch.instructions.iter().all(|instruction| {
                let beside = counters && keyword_beside(instruction).is_some();
                counters = matches!(
                    super::modification(instruction),
                    Some(ir::EventChange::AddCounters { .. })
                );
                beside
                    || counters
                    || matches!(
                        super::modification(instruction),
                        Some(ir::EventChange::SetTapped(true))
                    )
            })
        })
}

/// The keyword of "and with [keyword]" after entry counters.
fn keyword_beside(instruction: &ir::Instruction) -> Option<&ir::Keyword> {
    if let Some(ir::EventChange::Entry(ir::BattlefieldState::Changes(changes))) =
        super::modification(instruction)
        && let [ir::Change::GrantKeyword(keyword)] = changes.as_slice()
    {
        Some(keyword)
    } else {
        None
    }
}

/// The changes of `then` apply while `condition` holds, and the changes of
/// `otherwise` apply while it does not.
pub(super) fn lower(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    then: &ir::Program,
    otherwise: &ir::Program,
) -> Lowered<NodeAbility> {
    // A counter amount under a condition has no verified read of the card
    // that is still in the zone it leaves. A tapped entry keeps the reads
    // that it had.
    let taps = then
        .instructions
        .iter()
        .chain(&otherwise.instructions)
        .all(|instruction| {
            matches!(
                super::modification(instruction),
                Some(ir::EventChange::SetTapped(true))
            )
        });
    let negated = (!otherwise.instructions.is_empty())
        .then(|| ir::Condition::Not(Box::new(condition.clone())));
    let mut parts = Vec::new();
    for (condition, branch) in [(Some(condition), then), (negated.as_ref(), otherwise)] {
        let Some(condition) = condition else {
            continue;
        };
        let program = program(lowering, condition, taps)?;
        let mut instructions = branch.instructions.iter().peekable();
        while let Some(instruction) = instructions.next() {
            let Some(change) = super::modification(instruction) else {
                return Err(lowering.refuse(
                    "Instruction",
                    instruction,
                    NodeCapability::Engine("no conditional entry change but counters or tapping"),
                ));
            };
            let mut change = lowering.field("operation", |lowering| {
                super::entry_change(lowering, change)
            })?;
            // The entry program that places the counters grants the keyword,
            // as a kicked entry does.
            if let Some(keyword) = instructions.peek().and_then(|next| keyword_beside(next)) {
                if change.counter_keyword.is_some() {
                    return Err(lowering.refuse(
                        "Instruction",
                        instruction,
                        NodeCapability::Engine("no entry keyword beside a keyword counter"),
                    ));
                }
                let rider = super::super::keyword::marker(lowering, keyword)?;
                change.counter_keyword = Some(rider);
                change.program = crate::compiler_kicked_entry::grant(change.program, rider);
                instructions.next();
            }
            parts.push(group::NodePart {
                condition: Some(program.clone()),
                ..group::part(NodeAbility::Replacement(change), group::PartRole::Printed)
            });
        }
    }
    Ok(group::printed_parts(parts))
}

/// The program of a condition that is asked before the permanent moves (rule
/// 614.12). `taps` marks a branch that only taps the permanent.
pub(super) fn program(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    taps: bool,
) -> Lowered<vizier_rules::Program> {
    let mut reads = OtherReads::default();
    condition.walk(&mut reads);
    if reads.outside {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("an entry condition cannot leave out the entering card"),
        ));
    }
    // The record of the cast is on the card that has not moved yet, so it
    // answers as the permanent would after the move (rule 400.7d).
    if reads.history_of_source || (!taps && reads.source && !reads_cast_record(condition)) {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("an entry condition cannot read the entering permanent"),
        ));
    }
    condition_frame::lower_entry(
        lowering,
        condition,
        Frame {
            slot: "entry condition",
            general: true,
            source: true,
            subject_is_source: false,
            step_player: false,
            event_object: false,
            event_object_present: false,
            live: false,
            event_spell: false,
            source_attacked: false,
        },
    )
}

/// Whether the condition asks only about the cast of the entering card: if
/// and from where it was cast, what was paid and the value of X.
pub(in crate::oracle_node) fn reads_cast_record(condition: &ir::Condition) -> bool {
    if let ir::Condition::Not(inner) = condition {
        return reads_cast_record(inner);
    }
    if let ir::Condition::AllOf(parts) | ir::Condition::AnyOf(parts) = condition {
        return parts.iter().all(reads_cast_record);
    }
    if let ir::Condition::Compare {
        left: ir::Expr::ManaSpent { object, .. },
        test:
            ir::NumberTest::Compare {
                value: ir::Expr::Constant(_),
                ..
            },
    } = condition
    {
        return matches!(object, ir::ObjectRef::Source);
    }
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter,
    } = condition
    else {
        return false;
    };
    cast_fact(filter)
}

/// A test that the record of the cast of a card answers. The candidate of a
/// nested condition is that card.
fn cast_fact(filter: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::Not(inner) = filter {
        return cast_fact(inner);
    }
    if let ir::ObjectFilter::AllOf(parts) | ir::ObjectFilter::AnyOf(parts) = filter {
        return parts.iter().all(cast_fact);
    }
    if let ir::ObjectFilter::Condition(condition) = filter {
        if matches!(condition.as_ref(), ir::Condition::AsCast { .. }) {
            return true;
        }
        return matches!(
            condition.as_ref(),
            ir::Condition::Compare {
                left: ir::Expr::ManaSpent {
                    object: ir::ObjectRef::Candidate,
                    ..
                },
                test: ir::NumberTest::Compare {
                    value: ir::Expr::Constant(_),
                    ..
                },
            }
        );
    }
    matches!(
        filter,
        ir::ObjectFilter::Cast { .. }
            | ir::ObjectFilter::KickedWith(_)
            | ir::ObjectFilter::State(ir::ObjectState::Escaped | ir::ObjectState::Kicked)
            | ir::ObjectFilter::Property {
                property: ir::Property::SpellX,
                test: ir::NumberTest::Compare {
                    value: ir::Expr::Constant(_),
                    ..
                },
            }
    )
}

/// What a condition reads that an entry cannot supply before the move.
#[derive(Default)]
struct OtherReads {
    /// A count that could hold the entering card where it still is.
    outside: bool,
    /// Any read of the entering permanent.
    source: bool,
    /// A history read that names the entering permanent.
    history_of_source: bool,
}

/// "another ..." leaves the entering card out of what is counted. The card
/// that has not moved yet is left out as the permanent would be, so this is no
/// read of it (rule 614.12).
fn leaves_the_source_out(filter: &ir::ObjectFilter) -> bool {
    matches!(filter, ir::ObjectFilter::Not(inner)
        if matches!(inner.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::Source)))
}

impl Visitor for OtherReads {
    fn object_filter(&mut self, filter: &ir::ObjectFilter) -> bool {
        !leaves_the_source_out(filter)
    }

    fn object_set(&mut self, set: &ir::ObjectSet) -> bool {
        if let ir::ObjectSet::Zone { scope, .. } = set {
            let zone = match scope {
                ir::ZoneScope::Shared(zone) | ir::ZoneScope::Players { zone, .. } => zone,
            };
            self.outside |= !matches!(zone, ir::EventZone::Battlefield);
        }
        true
    }

    fn object_ref(&mut self, object: &ir::ObjectRef) -> bool {
        self.source |= matches!(object, ir::ObjectRef::Source);
        true
    }

    fn expr(&mut self, expr: &ir::Expr) -> bool {
        self.outside |= matches!(
            expr,
            ir::Expr::PlayerNumber {
                number: ir::PlayerNumber::CardsInHand,
                ..
            }
        );
        if matches!(expr, ir::Expr::EventHistory { .. }) {
            let mut history = SourceRead(false);
            expr.walk(&mut history);
            self.history_of_source |= history.0;
        }
        true
    }

    fn condition(&mut self, condition: &ir::Condition) -> bool {
        self.outside |= matches!(condition, ir::Condition::PlayerDid { .. });
        true
    }
}

struct SourceRead(bool);

impl Visitor for SourceRead {
    fn object_filter(&mut self, filter: &ir::ObjectFilter) -> bool {
        !leaves_the_source_out(filter)
    }

    fn object_ref(&mut self, object: &ir::ObjectRef) -> bool {
        self.0 |= matches!(object, ir::ObjectRef::Source);
        true
    }
}
