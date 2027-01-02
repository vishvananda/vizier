//! The one creator object that a delayed trigger body reads (rule 603.7c).
//!
//! The body names it as the ability's source, as an announced target, as the
//! object of the creator's event, as the object that the event damaged, as
//! the object that an earlier instruction of the creator chose or moved, or as
//! the one new object that a payment of the creator put somewhere. The creator
//! captures the register that holds it where the instruction stands, and the
//! engine gives the scheduled program exactly that object. The object is found
//! only while it is the same object (rule 400.7).
//!
//! A body that reads the source and the object of the creator's event has one
//! capture, for the event's object. Each of the two has a parameter with its
//! own event role: the source is the ability's source, and the other takes
//! the captured object.
//!
//! Work: one walk of the body and one of the creator's emitted operations.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, Operation, ProposalKind, Register,
    SelectorKind, ValueType,
};

use super::bindings::{Bindings, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::{object_refs, objects, paid, result_objects};

/// An object of the creator, other than its source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Named {
    Target { slot: u16, index: u16 },
    Event,
    Captured(Captured),
}

/// An object that the payload binds by the reference that names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Captured {
    Damaged,
    /// The permanent that the source is attached to, or was as it left
    /// ("sacrifice it" after "equipped creature ...").
    Host,
    /// The creature on the other side of the creator's block, or the one
    /// that left it ("that creature" after "blocks or becomes blocked by").
    PairOther,
    Result(u32),
    /// The one new object of one part of a payment of the creator.
    Paid {
        payment: u32,
        part: u32,
    },
}

impl Captured {
    /// Whether `object` is this reference.
    pub(super) fn names(self, object: &ir::ObjectRef) -> bool {
        match self {
            Self::Damaged => matches!(object, ir::ObjectRef::Damage(ir::DamageSubject::Recipient)),
            Self::Host => is_source_host(object),
            Self::PairOther => is_pair_other(object),
            Self::Result(captured) => matches!(
                object,
                ir::ObjectRef::Result {
                    result,
                    phase: ir::ObjectPhase::After,
                    index: 0,
                } if result.0 == captured
            ),
            // The payload reads the record of the payment, which `bind`
            // fills in its scope.
            Self::Paid { .. } => false,
        }
    }

    fn reference(self) -> ir::ObjectRef {
        match self {
            Self::Damaged => ir::ObjectRef::Damage(ir::DamageSubject::Recipient),
            Self::Host => {
                ir::ObjectRef::AttachedToCurrentOrLastKnown(Box::new(ir::ObjectRef::Source))
            }
            Self::PairOther => ir::ObjectRef::BlockPair(ir::BlockRole::Other),
            Self::Result(result) => ir::ObjectRef::Result {
                result: ir::ResultId(result),
                phase: ir::ObjectPhase::After,
                index: 0,
            },
            Self::Paid { payment, part } => ir::ObjectRef::Query {
                objects: Box::new(ir::ObjectSet::CostObjects {
                    payment: ir::PaymentRef::Resolution(ir::ResultId(payment)),
                    component: vec![part],
                    view: ir::CostObjectView::Performed,
                    phase: ir::ObjectPhase::After,
                }),
                index: 0,
            },
        }
    }
}

/// "Equipped creature" or "enchanted creature" of the source.
fn is_source_host(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::AttachedToCurrentOrLastKnown(source)
        if matches!(source.as_ref(), ir::ObjectRef::Source))
}

fn is_pair_other(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::BlockPair(ir::BlockRole::Other))
}

#[derive(Default)]
struct References {
    scheduled_departure: bool,
    source: bool,
    /// The mentions of the source, and those of them that only name the
    /// source of a continuous effect. Such a field reads no object.
    source_mentions: u32,
    effect_sources: u32,
    /// A set of a payment that no capture of one object can stand for.
    paid: bool,
    others: BTreeSet<Named>,
}

impl Visitor for References {
    fn expr(&mut self, expr: &ir::Expr) -> bool {
        // A count of this source as it left reads the delayed ability's
        // own source. It consumes no object parameter (603.7e, 608.2h).
        !(self.scheduled_departure && super::values::counts_event_counters(expr))
    }

    fn operation(&mut self, operation: &ir::Operation) -> bool {
        if let ir::Operation::CreateContinuousEffect {
            source: ir::ObjectRef::Source,
            ..
        } = operation
        {
            self.effect_sources += 1;
        }
        true
    }

    fn object_set(&mut self, set: &ir::ObjectSet) -> bool {
        if let ir::ObjectSet::CostObjects {
            payment: ir::PaymentRef::Resolution(result),
            component,
            view,
            phase,
        } = set
        {
            match (component.as_slice(), view, phase) {
                ([part], ir::CostObjectView::Performed, ir::ObjectPhase::After) => {
                    self.others.insert(Named::Captured(Captured::Paid {
                        payment: result.0,
                        part: *part,
                    }));
                }
                // The object as it was paid is not an object any more.
                _ => self.paid = true,
            }
        }
        true
    }

    fn object_ref(&mut self, object: &ir::ObjectRef) -> bool {
        if let ir::ObjectRef::Target { slot, index } = object {
            self.others.insert(Named::Target {
                slot: slot.0,
                index: *index,
            });
        } else if matches!(object, ir::ObjectRef::EventSubject) {
            self.others.insert(Named::Event);
        } else if is_source_host(object) {
            // The source inside names the host, not a second object.
            self.others.insert(Named::Captured(Captured::Host));
            return false;
        } else if is_pair_other(object) {
            self.others.insert(Named::Captured(Captured::PairOther));
        } else if matches!(object, ir::ObjectRef::Source) {
            self.source = true;
            self.source_mentions += 1;
        } else if matches!(object, ir::ObjectRef::Damage(ir::DamageSubject::Recipient)) {
            self.others.insert(Named::Captured(Captured::Damaged));
        } else if let ir::ObjectRef::Result {
            result,
            phase: ir::ObjectPhase::After,
            index: 0,
        } = object
        {
            self.others
                .insert(Named::Captured(Captured::Result(result.0)));
        }
        true
    }
}

/// The captured object of one delayed trigger.
#[derive(Clone, Copy, Debug)]
pub(super) struct Reference {
    named: Option<Named>,
    /// The result of the earlier instruction that returned the named target
    /// to the battlefield. The trigger captures the object that it became
    /// (rule 400.7j).
    returned: Option<u32>,
    /// The parameter that takes the captured event object beside the source.
    beside_source: Option<Register>,
}

impl Reference {
    /// Find the object that `body` reads and bind it in the payload scope.
    /// The source binding of `later` is set by the caller; a target or an
    /// event object takes the payload's one target parameter.
    pub(super) fn bind(
        lowering: &mut Lowering,
        scope: &Scope,
        later: &mut Scope,
        body: &ir::Program,
    ) -> Lowered<Self> {
        let mut references = References {
            scheduled_departure: later.scheduled_departure,
            ..References::default()
        };
        body.walk(&mut references);
        // The creation holds no set of a payment. One new object of one
        // part is one capture; more objects would be a set.
        if references.paid
            || references.others.iter().any(|named| {
                let Named::Captured(Captured::Paid { payment, part }) = named else {
                    return false;
                };
                // A payment that the body makes itself has no record here.
                scope.paid.contains_key(&(*payment, *part))
                    && new_object(scope, *payment, *part).is_none()
            })
        {
            return Err(lowering.refuse(
                "Program",
                body,
                NodeCapability::Engine("delayed trigger of a paid object"),
            ));
        }
        // A view of another player holds no card of a hand, so no scheduled
        // trigger can keep one (rule 400.2).
        if references.others.iter().any(|named| {
            matches!(named, Named::Captured(Captured::Result(result))
                if scope.hand_results.contains(result))
        }) {
            return Err(lowering.refuse(
                "Program",
                body,
                NodeCapability::Engine("delayed trigger of a card in a hand, which a view hides"),
            ));
        }
        // "It" is the source when the creator's event says so. The payload
        // scope holds that fact for an event with two names, such as
        // "attacks or blocks", where the creator has no single role.
        let subject = &ir::ObjectRef::EventSubject;
        if (objects::is_source(scope, subject) || objects::is_source(later, subject))
            && references.others.remove(&Named::Event)
        {
            references.source = true;
        }
        // The body's own instructions have results too. Only the creator's
        // are captured.
        references.others.retain(|named| match named {
            Named::Captured(Captured::Result(result)) => result_objects::produced(scope, *result),
            Named::Captured(Captured::Paid { payment, part }) => {
                scope.paid.contains_key(&(*payment, *part))
            }
            // A body with its own block observes its own pair.
            Named::Captured(Captured::PairOther) => scope.pair.is_some(),
            Named::Captured(Captured::Damaged | Captured::Host)
            | Named::Target { .. }
            | Named::Event => true,
        });
        // Beside another object, the source of an effect is not a second
        // one to capture: the trigger has the source of its creator.
        if references.source_mentions == references.effect_sources && !references.others.is_empty()
        {
            references.source = false;
        }
        let pair = references.source && references.others.iter().eq([&Named::Event]);
        if references.others.len() + usize::from(references.source) > 1 && !pair {
            return Err(lowering.refuse(
                "Program",
                body,
                NodeCapability::Engine("delayed trigger of two captured objects"),
            ));
        }
        let named = references.others.first().copied();
        let mut returned = None;
        let mut beside_source = None;
        match named {
            Some(Named::Event) if pair => {
                let object = later.emitter.parameter(ValueType::Object);
                let target = objects::as_target(later, object);
                later.bindings.bind_object_source(object, target);
                let subject = later.emitter.parameter(ValueType::Object);
                later.event_subject = Some(objects::as_target(later, subject));
                later.delayed_captured = true;
                beside_source = Some(subject);
            }
            Some(Named::Target { slot, index }) => {
                let Some(target) = scope.bindings.target(slot, index) else {
                    return Err(lowering.refuse(
                        "Program",
                        body,
                        NodeCapability::Engine("delayed trigger of this target"),
                    ));
                };
                later.bindings = Bindings::default();
                let captured = later.emitter.parameter(ValueType::Target);
                returned = scope
                    .battlefield_transition_producers
                    .iter()
                    .find_map(|(result, moved)| (*moved == target.register).then_some(*result));
                later.bindings.bind_target(
                    slot,
                    index,
                    captured,
                    target.permanent || returned.is_some(),
                );
                later.delayed_captured = true;
            }
            Some(Named::Event) => {
                later.event_subject = Some(later.emitter.parameter(ValueType::Target));
                later.delayed_captured = true;
            }
            Some(Named::Captured(Captured::Paid { payment, part })) => {
                let value = later.emitter.parameter(ValueType::Target);
                let set = singleton(later, value);
                if let Some(facts) = new_object(scope, payment, part) {
                    let record = paid::Paid {
                        before: Err("a paid object as it was"),
                        after: Ok(paid::Side { set, facts }),
                        one: true,
                        exiled: false,
                        entered: false,
                    };
                    later.paid.insert((payment, part), record);
                }
                later.delayed_captured = true;
            }
            Some(Named::Captured(
                captured @ (Captured::Damaged
                | Captured::Host
                | Captured::PairOther
                | Captured::Result(_)),
            )) => {
                let value = later.emitter.parameter(ValueType::Target);
                later.scheduled_object = Some((captured, value));
                later.delayed_captured = true;
            }
            None => {}
        }
        Ok(Self {
            named,
            returned,
            beside_source,
        })
    }

    /// The parameter to tag with the object role once the payload is whole.
    pub(super) const fn beside_source(self) -> Option<Register> {
        self.beside_source
    }

    /// Whether the body reads a target or the event's object.
    pub(super) const fn is_named(self) -> bool {
        self.named.is_some()
    }

    /// Whether the one captured object is the object of this result.
    pub(super) fn holds(self, result: u32) -> bool {
        self.named == Some(Named::Captured(Captured::Result(result)))
    }

    /// Capture the object in the creator, where the instruction stands.
    pub(super) fn capture(
        self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        operation: &ir::Operation,
        payload_has_contributions: bool,
    ) -> Lowered<()> {
        // A move that the program has proposed would leave the capture with
        // the object that no longer exists when the trigger is created.
        // The arrival of an earlier move is the object after that move. The
        // source is the one that had the ability, which a move of its own
        // leaves without an object to find (rule 400.7).
        if !matches!(self.named, None | Some(Named::Captured(_)))
            && self.returned.is_none()
            && moves_objects(scope.emitter.effects())
        {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("delayed trigger of an object after a move"),
            ));
        }
        let (value, kind) = match self.named {
            Some(Named::Target { .. }) if let Some(result) = self.returned => {
                let arrival = ir::ObjectRef::Result {
                    result: ir::ResultId(result),
                    phase: ir::ObjectPhase::After,
                    index: 0,
                };
                (
                    object_refs::known(lowering, scope, &arrival)?,
                    CaptureKind::ChosenValue,
                )
            }
            Some(Named::Target { slot, index }) => {
                let target = scope.bindings.target(slot, index).ok_or_else(|| {
                    lowering.refuse(
                        "Operation",
                        operation,
                        NodeCapability::Engine("delayed trigger of this target"),
                    )
                })?;
                (target.register, CaptureKind::LockedTarget)
            }
            Some(Named::Event) => (
                object_refs::known(lowering, scope, &ir::ObjectRef::EventSubject)?,
                CaptureKind::ChosenValue,
            ),
            Some(Named::Captured(captured @ (Captured::Host | Captured::PairOther))) => (
                object_refs::lower_object(lowering, scope, &captured.reference())?,
                CaptureKind::ChosenValue,
            ),
            Some(Named::Captured(captured)) => (
                object_refs::known(lowering, scope, &captured.reference())?,
                CaptureKind::ChosenValue,
            ),
            // A source that left is still the incarnation that made
            // the tokens which the payload reads (rule 607.2a).
            None => (
                scope
                    .source_object()
                    .or_else(|| scope.bindings.departed_subject(&mut scope.emitter))
                    .ok_or_else(|| {
                        lowering.refuse(
                            "ObjectRef",
                            &ir::ObjectRef::Source,
                            NodeCapability::Engine("delayed trigger of this source"),
                        )
                    })?,
                CaptureKind::SourceAtCreation,
            ),
        };
        // The first tag keeps the program of a creation that ends an ability
        // without other captures. Otherwise the engine must tell this object
        // apart from the values of the continuous effects.
        // A watched hit adds the capture of its own object, so the damaged
        // creature takes the tag that only the schedule receives.
        // The payload writes its own recipient at zero. Its contribution
        // shares the creator's capture schema, even before it resolves.
        let tag = if !payload_has_contributions
            && scope.emitter.has_no_captures()
            && scope.final_step
            && self.named != Some(Named::Captured(Captured::Damaged))
        {
            crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE
        } else {
            vizier_rules::SCHEDULED_REFERENCE_CAPTURE
        };
        if !scope.emitter.capture_available(tag) {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("second delayed capture"),
            ));
        }
        scope.emitter.capture(CaptureSpec {
            tag,
            kind,
            value_type: value.value_type,
        });
        scope.emitter.push(Operation::Capture {
            capture_tag: tag,
            value,
        });
        Ok(())
    }
}

/// What the payload can read on the new object of one part, when the part
/// put exactly one object somewhere that the record can name.
fn new_object(scope: &Scope, payment: u32, part: u32) -> Option<paid::Facts> {
    let record = scope
        .paid
        .get(&(payment, part))
        .filter(|record| record.one)?;
    let facts = record.after.ok()?.facts;
    match facts {
        paid::Facts::LastKnown | paid::Facts::Cards => Some(facts),
        paid::Facts::Number => None,
    }
}

/// The set that holds the captured object and nothing else.
fn singleton(later: &mut Scope, value: Register) -> Register {
    let object = object_refs::object_of(later, value);
    let set = later.emitter.register(ValueType::ObjectSet);
    later.emitter.require(Capability::CandidateSelection);
    later.emitter.push(Operation::Select {
        out: set,
        selector: SelectorKind::ObjectsFromPair,
        inputs: vec![object, object],
        maximum: 2,
    });
    // The object is gone when it left after the capture (rules 400.7, 603.7c).
    let present = later.emitter.register(ValueType::ObjectSet);
    later.emitter.push(Operation::Select {
        out: present,
        selector: SelectorKind::PresentObjects,
        inputs: vec![set],
        maximum: 2,
    });
    present
}

/// Whether any operation proposes to move or to sacrifice a permanent.
pub(super) fn moves_objects<'a>(operations: impl IntoIterator<Item = &'a Operation>) -> bool {
    operations.into_iter().any(|operation| {
        let moves = if let Operation::ProposeEvent { kind, .. }
        | Operation::ProposeEventWithResult { kind, .. } = operation
        {
            matches!(kind, ProposalKind::ZoneMove | ProposalKind::DestroyObjects)
        } else if let Operation::ApplyAction { kind, .. } = operation {
            matches!(
                kind,
                ActionKind::SacrificeObject
                    | ActionKind::BatchSacrifice
                    | ActionKind::ManageLinkedExile
                    | ActionKind::ManageLinkedExileSet
                    | ActionKind::ManageMonarchExile
            )
        } else {
            matches!(operation, Operation::ProposeZoneMoveThen { .. })
        };
        moves
            || vizier_rules::register_flow::blocks(operation)
                .into_iter()
                .any(moves_objects)
    })
}
