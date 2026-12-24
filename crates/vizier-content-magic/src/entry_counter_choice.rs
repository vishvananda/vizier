//! "Enters with your choice of a flying counter or a first strike counter"
//! (rules 122.1b and 614.1c). One entry integer names which of the listed
//! kinds the permanent has. It is asked through the stored-integer entry
//! procedure.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{ActionKind, Operation, Program, ProgramKind};

use crate::{CounterKind, StaticProgramError, StoredIntegerChoice};

/// Reserved from the other entry integer slots.
pub const CHOICE_SLOT: u16 = u16::MAX - 5;
/// The third operand of a choice between two kinds.
pub const NO_KIND: i64 = -1;

/// The kinds that are offered, and how many different ones are chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryCounterChoice {
    pub count: u8,
    pub kinds: [CounterKind; 2],
    pub third: Option<CounterKind>,
}

impl EntryCounterChoice {
    pub fn offered(self) -> impl Iterator<Item = CounterKind> {
        self.kinds.into_iter().chain(self.third)
    }

    /// One counter of one of the kinds, or two different kinds of three.
    #[must_use]
    pub fn is_valid(self) -> bool {
        let [first, second] = self.kinds;
        first != second
            && self.third != Some(first)
            && self.third != Some(second)
            && (self.count == 1 || (self.count == 2 && self.third.is_some()))
    }

    /// The number of selections. Two of three leave one kind out.
    #[must_use]
    pub fn selections(self) -> u32 {
        if self.third.is_some() { 3 } else { 2 }
    }

    /// The kinds of the selection with this index.
    pub fn chosen(self, index: u32) -> impl Iterator<Item = CounterKind> {
        let single = self.count == 1;
        self.offered()
            .enumerate()
            .filter(move |(position, _)| {
                let same = u32::try_from(*position) == Ok(index);
                if single { same } else { !same }
            })
            .map(|(_, kind)| kind)
    }

    /// The choice as one entry integer. Each printed or granted instance of
    /// riot asks in the same integer (rule 702.136b), in its low part.
    #[must_use]
    pub fn declaration(self, riot_instances: u32) -> StoredIntegerChoice {
        let values = i64::from(self.selections()) * (i64::from(riot_instances) + 1);
        StoredIntegerChoice {
            slot: CHOICE_SLOT,
            minimum: 0,
            maximum: values - 1,
            optional: false,
        }
    }
}

/// The choice that a replacement program declares. `None` is a program without
/// this action.
///
/// # Errors
///
/// Returns an error for a malformed program with the action.
pub fn decode(program: &Program) -> Result<Option<EntryCounterChoice>, StaticProgramError> {
    let uses_action = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ChooseEntryCounters,
                ..
            }
        )
    });
    if !uses_action {
        return Ok(None);
    }
    let [
        Operation::ConstInt {
            out: count_register,
            value: count,
        },
        Operation::ConstInt {
            out: first_register,
            value: first,
        },
        Operation::ConstInt {
            out: second_register,
            value: second,
        },
        Operation::ConstInt {
            out: third_register,
            value: third,
        },
        Operation::ApplyAction {
            kind: ActionKind::ChooseEntryCounters,
            inputs,
            continuation_slot: Some(0),
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticProgramError);
    };
    let kind = |tag: i64| CounterKind::from_runtime_tag(tag).ok_or(StaticProgramError);
    let choice = EntryCounterChoice {
        count: u8::try_from(*count).map_err(|_| StaticProgramError)?,
        kinds: [kind(*first)?, kind(*second)?],
        third: if *third == NO_KIND {
            None
        } else {
            Some(kind(*third)?)
        },
    };
    if program.kind != ProgramKind::Replacement
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
        || inputs.as_slice()
            != [
                *count_register,
                *first_register,
                *second_register,
                *third_register,
            ]
        || !choice.is_valid()
    {
        return Err(StaticProgramError);
    }
    Ok(Some(choice))
}
