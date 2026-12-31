//! The entry program of a permanent that asks before it enters (CR 614.1c,
//! 614.12a). It is a list of ordinary operations in printed order: an offer of
//! a cost, a choice of a value, and the changes of the entering event, which
//! `If` can guard with an offer's answer or with a state condition.
//!
//! The entry continuation asks every question first. The changes are then
//! read once, with the answers, as the permanent enters.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use vizier_rules::{
    ActionKind, CaptureKind, ENTRY_OFFER_CAPTURE, IntegerComparison, ObjectPredicate, Operation,
    Program, ProgramKind, QueryKind, RegionKind, Register, SelectorKind, ValueType,
};

use crate::{CounterKind, EntryValueKind, StaticProgramError};

/// One question for the entering permanent's controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryQuestion {
    Offer(EntryCost),
    Choice(EntryValueKind),
}

/// What an offer asks its payer to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryCost {
    /// Pay this much life (CR 118.3, 119.4).
    Life(u32),
    /// Reveal one card with any of these subtypes from hand (CR 701.20a).
    Reveal(Vec<String>),
    /// Sacrifice this many lands, or else the card goes to its owner's
    /// graveyard instead of entering (CR 614.1a). The payer has no choice to
    /// decline. A subtype restricts the lands.
    Sacrifice {
        count: u8,
        untapped: bool,
        subtype: Option<String>,
    },
    /// An offer that costs nothing: "you may have this land enter tapped".
    Free,
    /// Choose objects and act on them as the permanent enters.
    Objects(Box<EntryObjects>),
}

/// The objects that a payment names and what happens to them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryObjects {
    pub act: EntryAct,
    /// The predicate of the objects, with its operands.
    pub predicate: ObjectPredicate,
    pub inputs: Vec<EntryInput>,
    /// How many objects the payment names. `None` is any number but none.
    pub count: Option<u8>,
    /// A payer who does not pay puts the card into its owner's graveyard
    /// instead (CR 614.1a).
    pub otherwise_graveyard: bool,
}

/// What a payment does with its objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryAct {
    /// Discard cards from hand (CR 701.9a).
    Discard,
    /// Reveal cards from hand (CR 701.20a).
    Reveal,
    /// Choose a permanent the payer controls or reveal a card from hand
    /// (CR 701.4a).
    Behold,
    /// Put exiled cards into their owners' graveyards.
    ExiledToGraveyard,
    /// Return permanents the payer controls to their owners' hands.
    ReturnToHand,
    /// Put one counter on a chosen controlled permanent, if possible.
    PutCounter(CounterKind),
}

impl EntryAct {
    /// The number that states this act in a program.
    #[must_use]
    pub const fn code(self) -> i64 {
        match self {
            Self::Discard => 0,
            Self::Reveal => 1,
            Self::Behold => 2,
            Self::ExiledToGraveyard => 3,
            Self::ReturnToHand => 4,
            Self::PutCounter(kind) => 256 + kind.runtime_tag(),
        }
    }

    fn from_code(code: i64) -> Result<Self, StaticProgramError> {
        // The high byte selects placement and the low byte is a registered
        // counter tag. Unknown tags remain invalid.
        if code >= 256 {
            return CounterKind::from_runtime_tag(code - 256)
                .map(Self::PutCounter)
                .ok_or(StaticProgramError);
        }
        [
            Self::Discard,
            Self::Reveal,
            Self::Behold,
            Self::ExiledToGraveyard,
            Self::ReturnToHand,
        ]
        .into_iter()
        .find(|act| act.code() == code)
        .ok_or(StaticProgramError)
    }
}

/// An operand of the predicate of a state condition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryInput {
    /// The controller of the entering permanent.
    Controller,
    Subtype(String),
}

/// What a guard of an entry change reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryTest {
    /// Whether the offer at this position among the offers was accepted.
    Paid(usize),
    /// Compare the number of permanents that satisfy the predicate, read
    /// before the permanent enters (CR 614.12).
    Permanents {
        predicate: ObjectPredicate,
        inputs: Vec<EntryInput>,
        comparison: IntegerComparison,
        count: i64,
    },
}

/// One change of the entering event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryChange {
    Tapped,
    Counters {
        counter: CounterKind,
        count: u32,
    },
    /// Counters on the controller as the permanent enters.
    PlayerCounters {
        counter: CounterKind,
        count: u32,
    },
    /// One counter for each object that the offer at this position named.
    CountersPerPaid {
        counter: CounterKind,
        offer: usize,
    },
    If {
        test: EntryTest,
        then: Vec<EntryChange>,
        otherwise: Vec<EntryChange>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryProgram {
    pub questions: Vec<EntryQuestion>,
    pub changes: Vec<EntryChange>,
}

impl EntryProgram {
    /// Every subtype name the program reads, for the catalog's registry.
    #[must_use]
    pub fn subtype_names(&self) -> Vec<&str> {
        let mut names = Vec::new();
        for question in &self.questions {
            if let EntryQuestion::Offer(EntryCost::Reveal(subtypes)) = question {
                names.extend(subtypes.iter().map(String::as_str));
            }
            if let EntryQuestion::Offer(EntryCost::Sacrifice {
                subtype: Some(subtype),
                ..
            }) = question
            {
                names.push(subtype);
            }
            if let EntryQuestion::Offer(EntryCost::Objects(objects)) = question {
                names.extend(subtype_operands(&objects.inputs));
            }
        }
        condition_names(&self.changes, &mut names);
        names
    }

    /// The value domains the program chooses, in printed order.
    #[must_use]
    pub fn value_choices(&self) -> Vec<EntryValueKind> {
        self.questions
            .iter()
            .filter_map(|question| {
                if let EntryQuestion::Choice(kind) = question {
                    Some(*kind)
                } else {
                    None
                }
            })
            .collect()
    }
}

fn condition_names<'a>(changes: &'a [EntryChange], names: &mut Vec<&'a str>) {
    for change in changes {
        let EntryChange::If {
            test,
            then,
            otherwise,
        } = change
        else {
            continue;
        };
        if let EntryTest::Permanents { inputs, .. } = test {
            names.extend(subtype_operands(inputs));
        }
        condition_names(then, names);
        condition_names(otherwise, names);
    }
}

fn subtype_operands(inputs: &[EntryInput]) -> impl Iterator<Item = &str> {
    inputs.iter().filter_map(|input| {
        if let EntryInput::Subtype(name) = input {
            Some(name.as_str())
        } else {
            None
        }
    })
}

/// Decodes an entry program that makes at least one offer.
///
/// # Errors
///
/// Returns an error when a program offers an entry cost and holds any
/// operation this reader does not take as an entry step.
pub fn decode_entry_program(program: &Program) -> Result<Option<EntryProgram>, StaticProgramError> {
    let offers = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ElectEntryCost | ActionKind::ElectEntryObjects,
                ..
            }
        )
    });
    if !offers {
        return Ok(None);
    }
    let ([incoming, controller], [capture], [steps @ .., Operation::Return]) = (
        program.parameters.as_slice(),
        program.captures.as_slice(),
        program.operations.as_slice(),
    ) else {
        return Err(StaticProgramError);
    };
    if program.kind != ProgramKind::Replacement
        || incoming.value_type != ValueType::Target
        || controller.value_type != ValueType::Player
        || capture.tag != ENTRY_OFFER_CAPTURE
        || capture.kind != CaptureKind::ChosenValue
        || capture.value_type != ValueType::Bool
    {
        return Err(StaticProgramError);
    }
    let mut reader = Reader {
        values: [
            (incoming.index, Value::Incoming),
            (controller.index, Value::Controller),
        ]
        .into_iter()
        .collect(),
        questions: Vec::new(),
        offers: 0,
        unread: None,
    };
    let changes = reader.block(steps, true)?;
    Ok(Some(EntryProgram {
        questions: reader.questions,
        changes,
    }))
}

/// What a register holds, as far as an entry step can use it.
#[derive(Clone)]
enum Value {
    Incoming,
    Controller,
    ControllerTarget,
    Int(i64),
    Bool(bool),
    Subtype(String),
    Domain(EntryValueKind),
    Battlefield,
    /// The hand of the controller or the whole exile zone.
    OtherZone,
    RegionObjects {
        battlefield: bool,
    },
    Matching(ObjectPredicate, Vec<EntryInput>, bool),
    Count(ObjectPredicate, Vec<EntryInput>),
    Test(EntryTest),
}

/// The number that states a sacrifice beside the life amounts of an offer. It
/// is negative: eight times twice the count, one more eight for untapped lands,
/// and the place of the basic land type among [`BASIC_LAND_TYPES`], counted
/// from one, with zero for every land. `None` is another subtype.
#[must_use]
pub fn entry_sacrifice_code(count: u8, untapped: bool, subtype: Option<&str>) -> Option<i64> {
    let place = match subtype {
        Some(name) => BASIC_LAND_TYPES.iter().position(|land| *land == name)? + 1,
        None => 0,
    };
    let tens = 2 * i64::from(count) + i64::from(untapped);
    Some(-(SACRIFICE_PLACES * tens + i64::try_from(place).ok()?))
}

const BASIC_LAND_TYPES: [&str; 5] = ["Plains", "Island", "Swamp", "Mountain", "Forest"];
const SACRIFICE_PLACES: i64 = 8;

fn sacrifice(code: i64) -> Result<EntryCost, StaticProgramError> {
    let magnitude = code.checked_neg().ok_or(StaticProgramError)?;
    let (tens, place) = (magnitude / SACRIFICE_PLACES, magnitude % SACRIFICE_PLACES);
    let count = u8::try_from(tens / 2)
        .ok()
        .filter(|count| (1..=MAXIMUM_ENTRY_SACRIFICES).contains(count))
        .ok_or(StaticProgramError)?;
    let subtype = match usize::try_from(place)
        .map_err(|_| StaticProgramError)?
        .checked_sub(1)
    {
        Some(index) => Some((*BASIC_LAND_TYPES.get(index).ok_or(StaticProgramError)?).to_owned()),
        None => None,
    };
    Ok(EntryCost::Sacrifice {
        count,
        untapped: tens % 2 == 1,
        subtype,
    })
}

/// The most permanents one entry sacrifice names, which one recorded number
/// holds.
pub const MAXIMUM_ENTRY_SACRIFICES: u8 = 4;

struct Reader {
    values: BTreeMap<u16, Value>,
    questions: Vec<EntryQuestion>,
    offers: usize,
    /// The offer whose answer the next capture load reads.
    unread: Option<usize>,
}

impl Reader {
    fn value(&self, register: Register) -> Result<&Value, StaticProgramError> {
        self.values.get(&register.index).ok_or(StaticProgramError)
    }

    /// Reads one block. Questions stand only in the outer block: a guard can
    /// change the event, but it cannot decide whether to ask.
    fn block(
        &mut self,
        operations: &[Operation],
        outer: bool,
    ) -> Result<Vec<EntryChange>, StaticProgramError> {
        let mut changes = Vec::new();
        for operation in operations {
            if let Operation::ApplyAction {
                kind,
                inputs,
                continuation_slot,
                item_bound: 1,
            } = operation
            {
                if let Some(change) =
                    self.action(*kind, inputs, continuation_slot.is_some(), outer)?
                {
                    changes.push(change);
                }
                continue;
            }
            if let Operation::If {
                condition,
                then_operations,
                else_operations,
            } = operation
            {
                let test = match self.value(*condition)? {
                    Value::Test(test) => test.clone(),
                    Value::Incoming
                    | Value::Controller
                    | Value::Int(_)
                    | Value::Bool(_)
                    | Value::Subtype(_)
                    | Value::Domain(_)
                    | Value::ControllerTarget
                    | Value::Battlefield
                    | Value::OtherZone
                    | Value::RegionObjects { .. }
                    | Value::Matching(..)
                    | Value::Count(..) => return Err(StaticProgramError),
                };
                changes.push(EntryChange::If {
                    test,
                    then: self.block(then_operations, false)?,
                    otherwise: self.block(else_operations, false)?,
                });
                continue;
            }
            self.define(operation)?;
        }
        Ok(changes)
    }

    /// An operation that only computes an operand of a later step. Every
    /// other operation is not an entry step.
    fn define(&mut self, operation: &Operation) -> Result<(), StaticProgramError> {
        let (out, value) = if let Operation::ConstInt { out, value } = operation {
            (*out, Value::Int(*value))
        } else if let Operation::ConstBool { out, value } = operation {
            (*out, Value::Bool(*value))
        } else if let Operation::ConstSubtype { out, value } = operation {
            (*out, Value::Subtype(value.clone()))
        } else if let Operation::ConstEntryValueDomain { out, value } = operation {
            (*out, Value::Domain(*value))
        } else if let Operation::AsTarget { out, input } = operation
            && matches!(self.value(*input)?, Value::Controller)
        {
            (*out, Value::ControllerTarget)
        } else if let Operation::LoadCapture {
            out,
            capture_tag: ENTRY_OFFER_CAPTURE,
        } = operation
        {
            let offer = self.unread.take().ok_or(StaticProgramError)?;
            (*out, Value::Test(EntryTest::Paid(offer)))
        } else {
            self.state_operand(operation)?
        };
        self.values.insert(out.index, value);
        Ok(())
    }

    /// The operations of a state condition: select the battlefield, keep the
    /// permanents of the predicate, count them and compare.
    fn state_operand(
        &self,
        operation: &Operation,
    ) -> Result<(Register, Value), StaticProgramError> {
        if let Operation::ResolveRegion {
            out,
            kind: RegionKind::Battlefield,
            owner: None,
        } = operation
        {
            return Ok((*out, Value::Battlefield));
        }
        if let Operation::ResolveRegion {
            out,
            kind: RegionKind::Exile,
            owner: None,
        } = operation
        {
            return Ok((*out, Value::OtherZone));
        }
        if let Operation::ResolveRegion {
            out,
            kind: RegionKind::Hand,
            owner: Some(owner),
        } = operation
            && matches!(self.value(*owner)?, Value::Controller)
        {
            return Ok((*out, Value::OtherZone));
        }
        if let Operation::Select {
            out,
            selector: SelectorKind::ObjectsInRegion,
            inputs,
            ..
        } = operation
            && let [region] = inputs.as_slice()
            && matches!(self.value(*region)?, Value::Battlefield | Value::OtherZone)
        {
            let battlefield = matches!(self.value(*region)?, Value::Battlefield);
            return Ok((*out, Value::RegionObjects { battlefield }));
        }
        if let Operation::SelectMatching {
            out,
            objects,
            predicate,
            inputs,
            ..
        } = operation
            && let Value::RegionObjects { battlefield } = self.value(*objects)?
        {
            let inputs = inputs
                .iter()
                .map(|input| self.input(*input))
                .collect::<Result<Vec<_>, _>>()?;
            return Ok((
                *out,
                Value::Matching(predicate.clone(), inputs, *battlefield),
            ));
        }
        if let Operation::Query {
            out,
            kind: QueryKind::ObjectSetSize,
            inputs,
        } = operation
            && let [set] = inputs.as_slice()
            && let Value::Matching(predicate, inputs, true) = self.value(*set)?
        {
            return Ok((*out, Value::Count(predicate.clone(), inputs.clone())));
        }
        if let Operation::CompareInt {
            out,
            left,
            right,
            comparison,
        } = operation
            && let Value::Count(predicate, inputs) = self.value(*left)?
            && let Value::Int(count) = self.value(*right)?
        {
            let test = EntryTest::Permanents {
                predicate: predicate.clone(),
                inputs: inputs.clone(),
                comparison: *comparison,
                count: *count,
            };
            return Ok((*out, Value::Test(test)));
        }
        Err(StaticProgramError)
    }

    fn input(&self, register: Register) -> Result<EntryInput, StaticProgramError> {
        match self.value(register)? {
            Value::Controller => Ok(EntryInput::Controller),
            Value::Subtype(name) => Ok(EntryInput::Subtype(name.clone())),
            Value::Incoming
            | Value::ControllerTarget
            | Value::Int(_)
            | Value::Bool(_)
            | Value::Domain(_)
            | Value::Battlefield
            | Value::OtherZone
            | Value::RegionObjects { .. }
            | Value::Matching(..)
            | Value::Count(..)
            | Value::Test(_) => Err(StaticProgramError),
        }
    }

    /// A question, or one change of the entering event.
    fn action(
        &mut self,
        kind: ActionKind,
        inputs: &[Register],
        suspends: bool,
        outer: bool,
    ) -> Result<Option<EntryChange>, StaticProgramError> {
        let values = inputs
            .iter()
            .map(|input| self.value(*input).cloned())
            .collect::<Result<Vec<_>, _>>()?;
        if kind == ActionKind::ElectEntryCost && suspends && outer {
            let cost = match values.as_slice() {
                [Value::Int(code)] if *code < 0 => sacrifice(*code)?,
                [Value::Int(0)] => EntryCost::Free,
                [Value::Int(amount)] => EntryCost::Life(
                    u32::try_from(*amount)
                        .ok()
                        .filter(|amount| *amount > 0)
                        .ok_or(StaticProgramError)?,
                ),
                [Value::Subtype(name)] => EntryCost::Reveal(vec![name.clone()]),
                [Value::Subtype(first), Value::Subtype(second)] => {
                    EntryCost::Reveal(vec![first.clone(), second.clone()])
                }
                [..] => return Err(StaticProgramError),
            };
            self.offer(cost);
            return Ok(None);
        }
        if kind == ActionKind::ElectEntryObjects && suspends && outer {
            let [
                Value::Matching(predicate, inputs, battlefield),
                Value::Int(act),
                Value::Int(count),
                Value::Bool(otherwise_graveyard),
            ] = values.as_slice()
            else {
                return Err(StaticProgramError);
            };
            // Zero states any number.
            let count = u8::try_from(*count).map_err(|_| StaticProgramError)?;
            let act = EntryAct::from_code(*act)?;
            if matches!(act, EntryAct::PutCounter(_))
                && (!*battlefield || count != 1 || *otherwise_graveyard)
            {
                return Err(StaticProgramError);
            }
            self.offer(EntryCost::Objects(Box::new(EntryObjects {
                act,
                predicate: predicate.clone(),
                inputs: inputs.clone(),
                count: (count > 0).then_some(count),
                otherwise_graveyard: *otherwise_graveyard,
            })));
            return Ok(None);
        }
        if kind == ActionKind::ChooseEntryValue && suspends && outer {
            let [Value::Domain(domain)] = values.as_slice() else {
                return Err(StaticProgramError);
            };
            self.questions.push(EntryQuestion::Choice(*domain));
            return Ok(None);
        }
        if kind == ActionKind::SetObjectTapped
            && !suspends
            && matches!(values.as_slice(), [Value::Incoming, Value::Bool(true)])
        {
            return Ok(Some(EntryChange::Tapped));
        }
        if kind == ActionKind::PutEntryCounters
            && !suspends
            && let [target, Value::Int(counter), Value::Int(count)] = values.as_slice()
        {
            let counter = CounterKind::from_runtime_tag(*counter).ok_or(StaticProgramError)?;
            return self.counters(target, counter, *count).map(Some);
        }
        Err(StaticProgramError)
    }

    fn offer(&mut self, cost: EntryCost) {
        self.questions.push(EntryQuestion::Offer(cost));
        self.unread = Some(self.offers);
        self.offers += 1;
    }

    /// Counters on the entrant or on its controller. A negative count states
    /// one counter for each object of the offer at that place, counted from
    /// one.
    fn counters(
        &self,
        target: &Value,
        counter: CounterKind,
        count: i64,
    ) -> Result<EntryChange, StaticProgramError> {
        if let Value::Incoming = target
            && count < 0
        {
            let offer = usize::try_from(-(count + 1)).map_err(|_| StaticProgramError)?;
            let offered = self
                .questions
                .iter()
                .filter(|question| matches!(question, EntryQuestion::Offer(_)))
                .nth(offer);
            if !matches!(offered, Some(EntryQuestion::Offer(EntryCost::Objects(_)))) {
                return Err(StaticProgramError);
            }
            return Ok(EntryChange::CountersPerPaid { counter, offer });
        }
        let count = u32::try_from(count)
            .ok()
            .filter(|count| *count > 0)
            .ok_or(StaticProgramError)?;
        if let Value::Incoming = target {
            return Ok(EntryChange::Counters { counter, count });
        }
        if let Value::ControllerTarget = target {
            return Ok(EntryChange::PlayerCounters { counter, count });
        }
        Err(StaticProgramError)
    }
}

#[cfg(test)]
mod placement_tests {
    use super::{CounterKind, EntryAct};

    #[test]
    fn placement_operand_round_trips_registered_counters_only() {
        for counter in CounterKind::ALL {
            let act = EntryAct::PutCounter(*counter);
            assert_eq!(EntryAct::from_code(act.code()).unwrap(), act);
        }
        assert!(EntryAct::from_code(256 + 255).is_err());
        assert!(EntryAct::from_code(512).is_err());
    }
}
