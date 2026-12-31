//! The entry program of a permanent that asks before it enters (CR 614.1c,
//! 614.12a): "As this land enters, you may pay 2 life. If you don't, it
//! enters tapped."
//!
//! Each instruction is lowered by itself into ordinary operations, in printed
//! order: an offer of a cost, a choice of a value, a change of the entering
//! event, and `If` around changes. Instructions of any number compose.

use crate::gather::Gather as _;
use std::collections::BTreeSet;
use std::mem;

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, ENTRY_OFFER_CAPTURE, IntegerComparison,
    MAXIMUM_BOUNDED_ITEMS, ObjectPredicate, Operation, Program, QueryKind, RegionKind, Register,
    SelectorKind, ValueType,
};

#[path = "entry_payment_cost.rs"]
mod payment_cost;

use super::super::context::{Lowered, Lowering, NodeCapability, PathStep};
use super::super::vocabulary;
use super::{
    NodeReplacement, choice_operation, chosen_kinds, entry_choice, modification, replacement,
};

const INCOMING: Register = Register::new(0, ValueType::Target);
const CONTROLLER: Register = Register::new(1, ValueType::Player);

/// Whether the entry body needs the object or cost continuation.
pub(super) fn offers(body: &ir::Program) -> bool {
    matches!(body.instructions.as_slice(), [instruction]
        if payment_cost::counter_choice(instruction).is_some())
        || body
            .instructions
            .iter()
            .any(|instruction| payment(instruction).is_some())
}

/// Whether the filter names lands, untapped ones or any, of one subtype or of
/// every land.
fn lands(filter: &ir::ObjectFilter) -> Option<(bool, Option<&'static str>)> {
    let parts = if let ir::ObjectFilter::AllOf(parts) = filter {
        parts.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    let (mut untapped, mut subtype, mut land) = (false, None, false);
    for part in parts {
        if let ir::ObjectFilter::Not(inner) = part
            && matches!(inner.as_ref(), ir::ObjectFilter::Tapped)
        {
            untapped = true;
        } else if let ir::ObjectFilter::CardType(kind) = part
            && vocabulary::permanent_type(kind) == Some(crate::PermanentType::Land)
        {
            land = true;
        } else if let Some([name]) = subtypes(part).as_deref()
            && subtype.is_none()
        {
            subtype = Some(*name);
        } else {
            return None;
        }
    }
    (land || subtype.is_some()).then_some((untapped, subtype))
}

struct Offer<'a> {
    result: u32,
    player: &'a ir::PlayerRef,
    cost: &'a ir::Cost,
    optional: bool,
}

fn payment(instruction: &ir::Instruction) -> Option<Offer<'_>> {
    if let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::PayCost {
                player,
                cost,
                optional,
            },
    } = instruction
    {
        Some(Offer {
            result: result.0,
            player,
            cost,
            optional: *optional,
        })
    } else {
        None
    }
}

/// Whether the body says only that a payer who does not pay puts the card
/// into its owner's graveyard: "If you do, put it onto the battlefield. If you
/// don't, put it into its owner's graveyard."
fn graveyard_otherwise(body: &ir::Program, result: u32) -> bool {
    matches!(body.instructions.as_slice(), [
        _,
        ir::Instruction::If {
            condition: ir::Condition::PaymentChosen(chosen),
            then,
            otherwise,
        },
    ] if chosen.0 == result
        && then.instructions.is_empty()
        && matches!(otherwise.instructions.as_slice(), [instruction]
            if matches!(
                modification(instruction),
                Some(ir::EventChange::SetDestination(ir::Destination::OwnersGraveyard))
            )))
}

/// What one side of a guard does.
type Arm<'a> = dyn Fn(&mut Steps, &mut Lowering) -> Lowered<()> + 'a;

struct Steps {
    /// The operations of the block being written.
    operations: Vec<Operation>,
    capabilities: BTreeSet<Capability>,
    registers: u16,
    continuations: u16,
    /// The answer register of each offer, by the result of the offer.
    answers: Vec<(u32, Register)>,
    keyword: Option<crate::GrantedKeyword>,
}

/// Lower entry questions and changes in instruction order.
pub(super) fn lower(lowering: &mut Lowering, body: &ir::Program) -> Lowered<NodeReplacement> {
    let mut steps = Steps {
        operations: Vec::new(),
        capabilities: BTreeSet::new(),
        registers: 2,
        continuations: 0,
        answers: Vec::new(),
        keyword: None,
    };
    if let Some(offer) = body.instructions.first().and_then(payment).filter(|offer| {
        !offer.optional
            || (payment_cost::names_objects(offer.cost) && graveyard_otherwise(body, offer.result))
    }) {
        lowering.at(PathStep::Field("instructions"), |lowering| {
            steps.compulsory(lowering, body, &offer)
        })?;
    } else {
        for (index, instruction) in body.instructions.iter().enumerate() {
            lowering.at(PathStep::Field("instructions"), |lowering| {
                lowering.at(PathStep::Index(index), |lowering| {
                    if body.instructions.len() == 1
                        && let Some((placement, filter)) = payment_cost::counter_choice(instruction)
                    {
                        let counter = vocabulary::counter_kind(lowering, &placement.kind)?;
                        steps.keyword = crate::GrantedKeyword::from_counter(counter);
                        return steps.place_counter(lowering, filter, counter);
                    }
                    steps.step(lowering, instruction)
                })
            })?;
        }
    }
    steps.operations.push(Operation::Return);
    let capabilities = steps.capabilities.into_iter().gather::<Vec<_>>();
    let mut program: Program =
        replacement(vec![INCOMING, CONTROLLER], &capabilities, steps.operations);
    program.captures = vec![CaptureSpec {
        tag: ENTRY_OFFER_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Bool,
    }];
    Ok(NodeReplacement {
        counter_keyword: steps.keyword,
        entry_subtype: None,
        program,
        tokens: Vec::new(),
    })
}

impl Steps {
    fn register(&mut self, value_type: ValueType) -> Register {
        let register = Register::new(self.registers, value_type);
        self.registers = self.registers.saturating_add(1);
        register
    }

    /// A suspending action with the next continuation slot.
    fn question(&mut self, kind: ActionKind, inputs: Vec<Register>) {
        self.capabilities.extend([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(kind),
        ]);
        self.operations.push(Operation::ApplyAction {
            kind,
            inputs,
            continuation_slot: Some(self.continuations),
            item_bound: 1,
        });
        self.continuations = self.continuations.saturating_add(1);
    }

    fn integer(&mut self, value: i64) -> Register {
        let out = self.register(ValueType::Int);
        self.operations.push(Operation::ConstInt { out, value });
        out
    }

    fn step(&mut self, lowering: &mut Lowering, instruction: &ir::Instruction) -> Lowered<()> {
        if let Some(offer) = payment(instruction) {
            return self.offer(lowering, instruction, &offer);
        }
        if let Some(operation) = choice_operation(instruction) {
            let binding =
                lowering.field("operation", |lowering| entry_choice(lowering, operation))?;
            for value in chosen_kinds(binding) {
                let out = self.register(ValueType::EntryValueDomain);
                self.operations
                    .push(Operation::ConstEntryValueDomain { out, value });
                self.question(ActionKind::ChooseEntryValue, vec![out]);
            }
            return Ok(());
        }
        self.change(lowering, instruction)
    }

    /// "Sacrifice [lands] instead. If you do, put this land onto the
    /// battlefield. If you don't, put it into its owner's graveyard." The
    /// offer alone states that program: a payer who sacrifices fewer lands
    /// than it names sends the card to the graveyard. Any other instructions
    /// beside it have no operation here.
    fn compulsory(
        &mut self,
        lowering: &mut Lowering,
        body: &ir::Program,
        offer: &Offer<'_>,
    ) -> Lowered<()> {
        let refuse = |lowering: &mut Lowering| {
            lowering.refuse(
                "Instruction",
                &body.instructions[0],
                NodeCapability::Engine(
                    "compulsory entry payment but a sacrifice of lands or else the graveyard",
                ),
            )
        };
        let graveyard_otherwise = graveyard_otherwise(body, offer.result);
        if graveyard_otherwise
            && matches!(offer.player, ir::PlayerRef::AbilityController)
            && self.object_payment(lowering, offer, true)?.is_some()
        {
            self.answer(offer);
            return Ok(());
        }
        let sacrifice = if let [
            ir::CostPart::Sacrifice {
                objects:
                    ir::ObjectSet::Zone {
                        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                        filter,
                        ..
                    },
                choose: Some(ir::Count::Exactly(ir::Expr::Constant(count))),
            },
        ] = offer.cost.parts.as_slice()
        {
            u8::try_from(*count)
                .ok()
                .filter(|count| {
                    (1..=vizier_content_magic::MAXIMUM_ENTRY_SACRIFICES).contains(count)
                })
                .zip(lands(filter))
        } else {
            None
        };
        let code = sacrifice
            .filter(|_| {
                graveyard_otherwise && matches!(offer.player, ir::PlayerRef::AbilityController)
            })
            .and_then(|(count, (untapped, subtype))| {
                vizier_content_magic::entry_sacrifice_code(count, untapped, subtype)
            });
        let Some(code) = code else {
            return Err(refuse(lowering));
        };
        let inputs = vec![self.integer(code)];
        self.question(ActionKind::ElectEntryCost, inputs);
        let out = self.register(ValueType::Bool);
        self.operations.push(Operation::LoadCapture {
            out,
            capture_tag: ENTRY_OFFER_CAPTURE,
        });
        Ok(())
    }

    fn offer(
        &mut self,
        lowering: &mut Lowering,
        instruction: &ir::Instruction,
        offer: &Offer<'_>,
    ) -> Lowered<()> {
        if !offer.optional {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine("no compulsory payment as a permanent enters"),
            ));
        }
        if !matches!(offer.player, ir::PlayerRef::AbilityController) {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine("no entry offer to a player but the controller"),
            ));
        }
        if self.free_offer(lowering, offer)? {
            return Ok(());
        }
        if self.object_payment(lowering, offer, false)?.is_some() {
            self.answer(offer);
            return Ok(());
        }
        let inputs = match offer.cost.parts.as_slice() {
            [ir::CostPart::Life(ir::Expr::Constant(amount))]
                if u32::try_from(*amount).is_ok_and(|amount| amount > 0) =>
            {
                vec![self.integer(*amount)]
            }
            [
                ir::CostPart::Reveal {
                    count: ir::Count::Exactly(ir::Expr::Constant(1)),
                    filter,
                    random: false,
                },
            ] => {
                let Some(names) = subtypes(filter).filter(|names| names.len() <= 2) else {
                    return Err(lowering.refuse(
                        "Instruction",
                        instruction,
                        NodeCapability::Engine("no entry reveal but of one or two subtypes"),
                    ));
                };
                names.into_iter().map(|name| self.subtype(name)).gather()
            }
            parts => {
                // The copy and the counters of such an offer read the cards
                // that it moved, which no entry program keeps.
                let gap = if parts
                    .iter()
                    .any(|part| matches!(part, ir::CostPart::Move { .. }))
                {
                    "no entry offer that moves cards and reads them as the permanent enters"
                } else {
                    "no entry offer cost but a life payment or a revealed card"
                };
                return Err(lowering.refuse(
                    "Instruction",
                    instruction,
                    NodeCapability::Engine(gap),
                ));
            }
        };
        self.question(ActionKind::ElectEntryCost, inputs);
        self.answer(offer);
        Ok(())
    }

    /// The register of the answer to the question that was just asked.
    fn answer(&mut self, offer: &Offer<'_>) -> Register {
        let out = self.register(ValueType::Bool);
        self.operations.push(Operation::LoadCapture {
            out,
            capture_tag: ENTRY_OFFER_CAPTURE,
        });
        self.answers.push((offer.result, out));
        out
    }

    fn subtype(&mut self, name: &str) -> Register {
        let out = self.register(ValueType::Subtype);
        self.operations.push(Operation::ConstSubtype {
            out,
            value: name.to_owned(),
        });
        out
    }

    /// One change of the entering event, or a guard around changes.
    fn change(&mut self, lowering: &mut Lowering, instruction: &ir::Instruction) -> Lowered<()> {
        if let Some(change) = modification(instruction) {
            if matches!(change, ir::EventChange::SetTapped(true)) {
                let tapped = self.register(ValueType::Bool);
                self.operations.push(Operation::ConstBool {
                    out: tapped,
                    value: true,
                });
                self.apply(ActionKind::SetObjectTapped, vec![INCOMING, tapped]);
                return Ok(());
            }
            if let ir::EventChange::AddCounters {
                kind,
                amount: ir::Expr::Constant(count),
            } = change
                && u32::try_from(*count).is_ok_and(|count| count > 0)
            {
                let counter = vocabulary::counter_kind(lowering, kind)?;
                if let Some(keyword) = crate::GrantedKeyword::from_counter(counter) {
                    if self.keyword.is_some_and(|other| other != keyword) {
                        return Err(lowering.refuse(
                            "Instruction",
                            instruction,
                            NodeCapability::Engine("no entry with two kinds of keyword counter"),
                        ));
                    }
                    self.keyword = Some(keyword);
                }
                let kind = self.integer(counter.runtime_tag());
                let count = self.integer(*count);
                self.apply(ActionKind::PutEntryCounters, vec![INCOMING, kind, count]);
                return Ok(());
            }
        }
        if let ir::Instruction::If {
            condition,
            then,
            otherwise,
        } = instruction
        {
            return self.guard(
                lowering,
                condition,
                &|steps, lowering| steps.arm(lowering, "then", then),
                &|steps, lowering| steps.arm(lowering, "otherwise", otherwise),
            );
        }
        if self.other_counters(lowering, instruction)? {
            return Ok(());
        }
        Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("no other step beside an entry offer"),
        ))
    }

    fn apply(&mut self, kind: ActionKind, inputs: Vec<Register>) {
        self.capabilities.insert(Capability::CoreAction(kind));
        self.operations.push(Operation::ApplyAction {
            kind,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        });
    }

    fn arm(
        &mut self,
        lowering: &mut Lowering,
        field: &'static str,
        program: &ir::Program,
    ) -> Lowered<()> {
        for (index, instruction) in program.instructions.iter().enumerate() {
            lowering.field(field, |lowering| {
                lowering.at(PathStep::Index(index), |lowering| {
                    self.change(lowering, instruction)
                })
            })?;
        }
        Ok(())
    }

    /// Writes the operations that run `yes` when the condition holds and `no`
    /// when it does not. A negation swaps the arms; "or" and "and" nest.
    fn guard(
        &mut self,
        lowering: &mut Lowering,
        condition: &ir::Condition,
        yes: &Arm<'_>,
        no: &Arm<'_>,
    ) -> Lowered<()> {
        if let ir::Condition::Not(inner) = condition {
            return self.guard(lowering, inner, no, yes);
        }
        if let ir::Condition::AnyOf(members) = condition {
            return self.guard_any(lowering, members, yes, no);
        }
        if let ir::Condition::AllOf(members) = condition {
            return self.guard_all(lowering, members, yes, no);
        }
        let test = if let ir::Condition::PaymentChosen(result) = condition {
            self.answers
                .iter()
                .find(|(offer, _)| *offer == result.0)
                .map(|(_, register)| *register)
        } else {
            self.permanent_count(lowering, condition)?
        };
        let Some(test) = test else {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Engine("no entry condition of this form"),
            ));
        };
        let outer = mem::take(&mut self.operations);
        yes(self, lowering)?;
        let then_operations = mem::take(&mut self.operations);
        no(self, lowering)?;
        let else_operations = mem::replace(&mut self.operations, outer);
        self.operations.push(Operation::If {
            condition: test,
            then_operations,
            else_operations,
        });
        Ok(())
    }

    fn guard_any(
        &mut self,
        lowering: &mut Lowering,
        members: &[ir::Condition],
        yes: &Arm<'_>,
        no: &Arm<'_>,
    ) -> Lowered<()> {
        let [first, rest @ ..] = members else {
            return no(self, lowering);
        };
        self.guard(lowering, first, yes, &|steps, lowering| {
            steps.guard_any(lowering, rest, yes, no)
        })
    }

    fn guard_all(
        &mut self,
        lowering: &mut Lowering,
        members: &[ir::Condition],
        yes: &Arm<'_>,
        no: &Arm<'_>,
    ) -> Lowered<()> {
        let [first, rest @ ..] = members else {
            return yes(self, lowering);
        };
        self.guard(
            lowering,
            first,
            &|steps, lowering| steps.guard_all(lowering, rest, yes, no),
            no,
        )
    }

    /// "You control N or more (or fewer) Xs", read with the shared object
    /// predicate over the battlefield. One visit of each permanent.
    fn permanent_count(
        &mut self,
        lowering: &mut Lowering,
        condition: &ir::Condition,
    ) -> Lowered<Option<Register>> {
        let ir::Condition::Compare {
            left: ir::Expr::CountObjects(objects),
            test:
                ir::NumberTest::Compare {
                    comparison,
                    value: ir::Expr::Constant(count),
                },
        } = condition
        else {
            return Ok(None);
        };
        let comparison = if matches!(comparison, ir::Comparison::GreaterOrEqual) {
            IntegerComparison::GreaterThanOrEqual
        } else if matches!(comparison, ir::Comparison::LessOrEqual) {
            IntegerComparison::LessThanOrEqual
        } else {
            return Ok(None);
        };
        let Some(names) = controlled_subtypes(objects) else {
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Engine("no entry condition on these objects"),
            ));
        };
        // Input 0 is the controller; the subtypes follow it.
        let mut inputs = vec![CONTROLLER];
        let mut members = Vec::new();
        for (position, name) in (1_u16..).zip(names) {
            inputs.push(self.subtype(name));
            members.push(ObjectPredicate::Subtype(position));
        }
        let subtype = if members.len() == 1 {
            members.remove(0)
        } else {
            ObjectPredicate::Any(members)
        };
        let region = self.register(ValueType::Region);
        let all = self.register(ValueType::ObjectSet);
        let matching = self.register(ValueType::ObjectSet);
        let number = self.register(ValueType::Int);
        self.operations.extend([
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Battlefield,
                owner: None,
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
                predicate: ObjectPredicate::All(vec![ObjectPredicate::ControlledBy(0), subtype]),
                inputs,
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: number,
                kind: QueryKind::ObjectSetSize,
                inputs: vec![matching],
            },
        ]);
        let bound = self.integer(*count);
        let out = self.register(ValueType::Bool);
        self.operations.push(Operation::CompareInt {
            out,
            left: number,
            right: bound,
            comparison,
        });
        self.capabilities
            .extend([Capability::RegionQuery, Capability::CandidateSelection]);
        Ok(Some(out))
    }
}

/// The subtypes of "permanents you control that are an X or a Y".
fn controlled_subtypes(objects: &ir::ObjectSet) -> Option<Vec<&'static str>> {
    use ir::{EventZone::Battlefield, ObjectFilter, PlayerRef, PlayerSet, ZoneScope};

    let ir::ObjectSet::Zone {
        scope,
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    else {
        return None;
    };
    let mut controlled = match scope {
        ZoneScope::Shared(Battlefield) => false,
        ZoneScope::Players {
            zone: Battlefield,
            players: PlayerSet::One(PlayerRef::AbilityController),
        } => true,
        ZoneScope::Shared(..) | ZoneScope::Players { .. } => return None,
    };
    let filters = if let ObjectFilter::AllOf(filters) = filter {
        filters.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    let mut names = None;
    for filter in filters {
        if matches!(
            filter,
            ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
        ) {
            controlled = true;
        } else if names.is_none() {
            names = Some(subtypes(filter)?);
        } else {
            return None;
        }
    }
    names.filter(|_| controlled)
}

/// The named subtypes of a subtype filter or of an "or" of subtype filters.
fn subtypes(filter: &ir::ObjectFilter) -> Option<Vec<&'static str>> {
    let name = |filter: &ir::ObjectFilter| {
        if let ir::ObjectFilter::Subtype(subtype) = filter {
            vocabulary::permanent_subtype_name(subtype)
        } else {
            None
        }
    };
    if let ir::ObjectFilter::AnyOf(members) = filter {
        return members.iter().map(name).collect();
    }
    name(filter).map(|name| vec![name])
}
