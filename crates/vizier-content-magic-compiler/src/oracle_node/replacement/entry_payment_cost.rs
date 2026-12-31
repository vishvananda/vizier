//! The costs of an entry offer beyond life and a revealed card: any objects
//! that the payer discards, reveals, beholds or moves out of exile, and an
//! offer that costs nothing but changes the entry (CR 614.1c, 614.12a).

use oracle_ir_grammar::model::ir;
use vizier_content_magic::EntryAct;
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, ObjectPredicate, Operation, RegionKind,
    SelectorKind, ValueType,
};

use super::super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::super::{bindings::Scope, filter, vocabulary};
use super::{CONTROLLER, INCOMING, Offer, Steps};
use crate::gather::Gather as _;

/// What an offer pays with.
struct Paid<'a> {
    act: EntryAct,
    filter: &'a ir::ObjectFilter,
    /// Zero is any number.
    count: i64,
}

fn fixed(count: &ir::Expr) -> Option<i64> {
    let ir::Expr::Constant(count) = count else {
        return None;
    };
    // Each object is one bit of the recorded number.
    (1..=4).contains(count).then_some(*count)
}

fn paid(part: &ir::CostPart) -> Option<Paid<'_>> {
    if let ir::CostPart::Discard {
        count,
        filter,
        random: false,
    } = part
    {
        return fixed(count).map(|count| Paid {
            act: EntryAct::Discard,
            filter,
            count,
        });
    }
    if let ir::CostPart::Reveal {
        count: ir::Count::AnyNumber,
        filter,
        random: false,
    } = part
    {
        return Some(Paid {
            act: EntryAct::Reveal,
            filter,
            count: 0,
        });
    }
    if let ir::CostPart::Behold { count, what } = part
        && let ir::Operand::Filter(filter) = what.as_ref()
    {
        return fixed(count).map(|count| Paid {
            act: EntryAct::Behold,
            filter,
            count,
        });
    }
    if let ir::CostPart::Move {
        destination: ir::MovementDestination::OwnersHand(..),
        selections,
    } = part
    {
        return returned(selections);
    }
    let (set, count) = if let ir::CostPart::Repeated { part, times } = part
        && let ir::CostPart::ExiledToGraveyard(set) = part.as_ref()
    {
        (set, fixed(times)?)
    } else if let ir::CostPart::ExiledToGraveyard(set) = part {
        (set, 1)
    } else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Exile),
        kind: ir::ObjectKind::Card,
        filter,
    } = set
    else {
        return None;
    };
    Some(Paid {
        act: EntryAct::ExiledToGraveyard,
        filter,
        count,
    })
}

/// "return a nonland permanent you control to its owner's hand".
fn returned(selections: &[ir::CostObjectSelection]) -> Option<Paid<'_>> {
    let [selection] = selections else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = &selection.objects
    else {
        return None;
    };
    let Some(ir::Count::Exactly(count)) = &selection.choose else {
        return None;
    };
    fixed(count).map(|count| Paid {
        act: EntryAct::ReturnToHand,
        filter,
        count,
    })
}

/// Whether the cost names objects that this module can pay with.
pub(super) fn names_objects(cost: &ir::Cost) -> bool {
    matches!(cost.parts.as_slice(), [part] if paid(part).is_some())
}

/// A mandatory, non-targeting choice from the controller's battlefield.
/// The entry act supplies control. Keep the type test as its predicate.
pub(super) fn counter_choice(
    instruction: &ir::Instruction,
) -> Option<(&ir::CounterPlacement, &ir::ObjectFilter)> {
    let ir::Instruction::Effect {
        operation: ir::Operation::PutCounters { placements },
        ..
    } = instruction
    else {
        return None;
    };
    let [placement] = placements.as_slice() else {
        return None;
    };
    let Some(ir::SelectionChoice {
        player: ir::PlayerRef::AbilityController,
        count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
    }) = &placement.selection
    else {
        return None;
    };
    let ir::Recipients::Objects(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(parts),
    }) = &placement.recipients
    else {
        return None;
    };
    let [first, second] = parts.as_slice() else {
        return None;
    };
    let controlled = |part: &ir::ObjectFilter| {
        matches!(
            part,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    };
    let kind = if controlled(first) {
        second
    } else if controlled(second) {
        first
    } else {
        return None;
    };
    (matches!(placement.amount, ir::Expr::Constant(1))
        && matches!(kind, ir::ObjectFilter::CardType(_)))
    .then_some((placement, kind))
}

impl Steps {
    pub(super) fn place_counter(
        &mut self,
        lowering: &mut Lowering,
        filter: &ir::ObjectFilter,
        counter: crate::CounterKind,
    ) -> Lowered<()> {
        self.ask_objects(
            lowering,
            &Paid {
                act: EntryAct::PutCounter(counter),
                filter,
                count: 1,
            },
            false,
        )
    }

    /// Asks for the objects of a payment, or `None` when the cost names none.
    pub(super) fn object_payment(
        &mut self,
        lowering: &mut Lowering,
        offer: &Offer<'_>,
        otherwise_graveyard: bool,
    ) -> Lowered<Option<()>> {
        let [part] = offer.cost.parts.as_slice() else {
            return Ok(None);
        };
        let Some(paid) = paid(part) else {
            return Ok(None);
        };
        self.ask_objects(lowering, &paid, otherwise_graveyard)?;
        Ok(Some(()))
    }

    fn ask_objects(
        &mut self,
        lowering: &mut Lowering,
        paid: &Paid<'_>,
        otherwise_graveyard: bool,
    ) -> Lowered<()> {
        let mut scope = Scope::default();
        let lowered =
            filter::lower_reading(lowering, &mut scope, filter::Reads::default(), paid.filter)?;
        if lowered.zone.is_some() {
            return Err(lowering.refuse(
                "ObjectFilter",
                paid.filter,
                NodeCapability::Engine("no entry payment with a filter that names a zone"),
            ));
        }
        let inputs = lowered
            .inputs
            .into_iter()
            .map(|input| {
                if matches!(input, filter::Input::Controller) {
                    Ok(CONTROLLER)
                } else if let filter::Input::Subtype(name) = input {
                    Ok(self.subtype(&name))
                } else {
                    Err(lowering.refuse(
                        "ObjectFilter",
                        paid.filter,
                        NodeCapability::Engine("no entry payment filter that reads this value"),
                    ))
                }
            })
            .gather::<Lowered<Vec<_>>>()?;
        let region = self.register(ValueType::Region);
        let (kind, owner) = match paid.act {
            EntryAct::ExiledToGraveyard => (RegionKind::Exile, None),
            EntryAct::ReturnToHand | EntryAct::PutCounter(_) => (RegionKind::Battlefield, None),
            EntryAct::Discard | EntryAct::Reveal | EntryAct::Behold => {
                (RegionKind::Hand, Some(CONTROLLER))
            }
        };
        let all = self.register(ValueType::ObjectSet);
        let matching = self.register(ValueType::ObjectSet);
        self.operations.extend([
            Operation::ResolveRegion {
                out: region,
                kind,
                owner,
            },
            Operation::Select {
                out: all,
                selector: SelectorKind::ObjectsInRegion,
                inputs: vec![region],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::SelectMatching {
                out: matching,
                objects: all,
                predicate: lowered
                    .predicate
                    .unwrap_or_else(|| ObjectPredicate::All(Vec::new())),
                inputs,
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
        ]);
        self.capabilities.insert(Capability::RegionQuery);
        let act = self.integer(paid.act.code());
        let count = self.integer(paid.count);
        let otherwise = self.register(ValueType::Bool);
        self.operations.push(Operation::ConstBool {
            out: otherwise,
            value: otherwise_graveyard,
        });
        self.question(
            ActionKind::ElectEntryObjects,
            vec![matching, act, count, otherwise],
        );
        Ok(())
    }

    /// "You may have this land enter tapped. If you do, ...": an offer that
    /// costs nothing, and the changes that accepting it makes.
    pub(super) fn free_offer(
        &mut self,
        lowering: &mut Lowering,
        offer: &Offer<'_>,
    ) -> Lowered<bool> {
        let [ir::CostPart::PlayerAction { player, body }] = offer.cost.parts.as_slice() else {
            return Ok(false);
        };
        if !matches!(player, ir::PlayerRef::AbilityController) {
            return Ok(false);
        }
        let inputs = vec![self.integer(0)];
        self.question(ActionKind::ElectEntryCost, inputs);
        let answer = self.answer(offer);
        let outer = std::mem::take(&mut self.operations);
        self.arm(lowering, "body", body)?;
        let then_operations = std::mem::replace(&mut self.operations, outer);
        self.operations.push(Operation::If {
            condition: answer,
            then_operations,
            else_operations: Vec::new(),
        });
        Ok(true)
    }

    /// The counters of an entry step that no constant amount states: on the
    /// controller, or one for each object of an earlier payment.
    pub(super) fn other_counters(
        &mut self,
        lowering: &mut Lowering,
        instruction: &ir::Instruction,
    ) -> Lowered<bool> {
        if let ir::Instruction::Effect {
            operation: ir::Operation::PutCounters { placements },
            ..
        } = instruction
            && let [placement] = placements.as_slice()
            && placement.selection.is_none()
            && matches!(
                placement.recipients,
                ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
            )
            && let ir::Expr::Constant(count) = placement.amount
            && count > 0
        {
            let counter = vocabulary::counter_kind(lowering, &placement.kind)?;
            let target = self.register(ValueType::Target);
            self.operations.push(Operation::AsTarget {
                out: target,
                input: CONTROLLER,
            });
            let kind = self.integer(counter.runtime_tag());
            let count = self.integer(count);
            self.apply(ActionKind::PutEntryCounters, vec![target, kind, count]);
            return Ok(true);
        }
        let Some(ir::EventChange::AddCounters {
            kind,
            amount: ir::Expr::CountObjects(objects),
        }) = super::modification(instruction)
        else {
            return Ok(false);
        };
        let ir::ObjectSet::CostObjects {
            payment: ir::PaymentRef::Resolution(result),
            component,
            view: ir::CostObjectView::Inputs,
            phase: ir::ObjectPhase::Before,
        } = objects.as_ref()
        else {
            return Ok(false);
        };
        let Some(offer) = self
            .answers
            .iter()
            .position(|(offer, _)| *offer == result.0)
            .filter(|_| component.as_slice() == [0])
        else {
            return Ok(false);
        };
        let Ok(place) = i64::try_from(offer) else {
            return Ok(false);
        };
        let counter = vocabulary::counter_kind(lowering, kind)?;
        let kind = self.integer(counter.runtime_tag());
        let count = self.integer(-(place + 1));
        self.apply(ActionKind::PutEntryCounters, vec![INCOMING, kind, count]);
        Ok(true)
    }
}
