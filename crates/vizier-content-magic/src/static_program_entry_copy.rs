//! The program of an optional entry copy (CR 614.12a, 707.5): the objects
//! that can be copied, selected with the shared object predicate, then the
//! choice. The exceptions to the copied values are the changes of the token
//! definition that the ability links (707.9).
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CounterKind, IR_VERSION, MAXIMUM_BOUNDED_ITEMS,
    ObjectPredicate, Operation, Program, ProgramKind, RegionKind, Register, SelectorKind,
    ValueType,
};

use super::{EntryInput, StaticOperation, StaticProgramError};

/// Where the objects that can be copied are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryCopyZone {
    Battlefield,
    /// The cards of every graveyard (CR 404.1).
    Graveyards,
    /// The cards of the entering permanent's controller's graveyard.
    ControllerGraveyard,
}

/// The objects that an entry copy offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryCopyPool {
    pub zone: EntryCopyZone,
    pub predicate: Option<ObjectPredicate>,
    /// The values the predicate reads, by their input positions.
    pub inputs: Vec<EntryInput>,
}

/// What the entry does besides the copy, only if the copy is made.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each field is one printed change"
)]
pub struct EntryCopyChanges {
    /// It enters tapped (CR 614.1c).
    pub tapped: bool,
    /// The copy ends at the next cleanup step (CR 514.2, 611.2a).
    pub until_end_of_turn: bool,
    /// The permanent gains haste until end of turn.
    pub haste_until_end_of_turn: bool,
    /// It enters with the counters that the copied permanent has.
    pub copied_counters: bool,
    pub counters: Vec<EntryCopyCounter>,
}

/// Counters that the permanent enters with, over its copied values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryCopyCounter {
    pub kind: CounterKind,
    /// Without a number, the X that was chosen for the spell (CR 107.3m).
    pub amount: Option<u32>,
    pub when: EntryCopyCondition,
}

/// The fact of the copied object that admits the counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryCopyCondition {
    Always,
    /// The entering permanent's controller controls the copied object.
    ControlledCopied,
    /// The copy is a creature.
    Creature,
    /// The copy is a planeswalker.
    Planeswalker,
}

impl EntryCopyCondition {
    const fn operand(self) -> i64 {
        match self {
            Self::Always => 0,
            Self::ControlledCopied => 1,
            Self::Creature => 2,
            Self::Planeswalker => 3,
        }
    }

    const fn from_operand(operand: i64) -> Option<Self> {
        match operand {
            0 => Some(Self::Always),
            1 => Some(Self::ControlledCopied),
            2 => Some(Self::Creature),
            3 => Some(Self::Planeswalker),
            _ => None,
        }
    }
}

/// The amount operand that reads the chosen X.
const CHOSEN_X: i64 = -1;

impl EntryCopyChanges {
    /// The integer operands after the three of the plain copy. A plain copy
    /// has none, so its program does not change.
    fn operands(&self) -> Vec<i64> {
        if *self == Self::default() {
            return Vec::new();
        }
        let flags = i64::from(self.tapped)
            | i64::from(self.until_end_of_turn) << 1
            | i64::from(self.haste_until_end_of_turn) << 2
            | i64::from(self.copied_counters) << 3;
        let mut operands = vec![flags];
        for counter in &self.counters {
            operands.extend([
                counter.kind.runtime_tag(),
                counter.amount.map_or(CHOSEN_X, i64::from),
                counter.when.operand(),
            ]);
        }
        operands
    }

    fn from_operands(operands: &[i64]) -> Option<Self> {
        let [flags, counters @ ..] = operands else {
            return Some(Self::default());
        };
        if !(0..16).contains(flags) || counters.len() % 3 != 0 {
            return None;
        }
        let counters = counters
            .as_chunks::<3>()
            .0
            .iter()
            .map(|[kind, amount, when]| {
                Some(EntryCopyCounter {
                    kind: CounterKind::from_runtime_tag(*kind)?,
                    amount: if *amount == CHOSEN_X {
                        None
                    } else {
                        Some(u32::try_from(*amount).ok()?)
                    },
                    when: EntryCopyCondition::from_operand(*when)?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            tapped: flags & 1 != 0,
            until_end_of_turn: flags & 2 != 0,
            haste_until_end_of_turn: flags & 4 != 0,
            copied_counters: flags & 8 != 0,
            counters,
        })
    }
}

impl EntryCopyPool {
    /// Every subtype name the predicate reads, for the catalog's registry.
    #[must_use]
    pub fn subtype_names(&self) -> Vec<&str> {
        self.inputs
            .iter()
            .filter_map(|input| {
                if let EntryInput::Subtype(name) = input {
                    Some(name.as_str())
                } else {
                    None
                }
            })
            .collect()
    }

    /// The canonical program that offers one object of this pool.
    #[must_use]
    pub fn program(
        &self,
        copy_colors: bool,
        retain_companion_ability: bool,
        changes: &EntryCopyChanges,
    ) -> Program {
        // The controller is a parameter only if the pool reads it.
        let reads_controller = self.zone == EntryCopyZone::ControllerGraveyard
            || self.inputs.contains(&EntryInput::Controller);
        let controller = Register::new(0, ValueType::Player);
        let mut registers = Registers(u16::from(reads_controller));
        let mut operations = Vec::new();
        let source = match self.zone {
            EntryCopyZone::Battlefield | EntryCopyZone::ControllerGraveyard => {
                let out = registers.next(ValueType::Region);
                let (kind, owner) = if self.zone == EntryCopyZone::Battlefield {
                    (RegionKind::Battlefield, None)
                } else {
                    (RegionKind::Graveyard, Some(controller))
                };
                operations.push(Operation::ResolveRegion { out, kind, owner });
                out
            }
            EntryCopyZone::Graveyards => {
                let out = registers.next(ValueType::PlayerSet);
                operations.push(Operation::Select {
                    out,
                    selector: SelectorKind::PlayersInTurnOrder,
                    inputs: Vec::new(),
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                });
                out
            }
        };
        let mut candidates = registers.next(ValueType::ObjectSet);
        operations.push(Operation::Select {
            out: candidates,
            selector: if self.zone == EntryCopyZone::Graveyards {
                SelectorKind::ObjectsInGraveyardsOfPlayers
            } else {
                SelectorKind::ObjectsInRegion
            },
            inputs: vec![source],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        if let Some(predicate) = &self.predicate {
            let inputs = self
                .inputs
                .iter()
                .map(|input| match input {
                    EntryInput::Controller => controller,
                    EntryInput::Subtype(name) => {
                        let out = registers.next(ValueType::Subtype);
                        operations.push(Operation::ConstSubtype {
                            out,
                            value: name.clone(),
                        });
                        out
                    }
                })
                .collect();
            let out = registers.next(ValueType::ObjectSet);
            operations.push(Operation::SelectMatching {
                out,
                objects: candidates,
                predicate: predicate.clone(),
                inputs,
                maximum: MAXIMUM_BOUNDED_ITEMS,
            });
            candidates = out;
        }
        let colors = registers.next(ValueType::Bool);
        let retain = registers.next(ValueType::Bool);
        operations.extend([
            Operation::ConstBool {
                out: colors,
                value: copy_colors,
            },
            Operation::ConstBool {
                out: retain,
                value: retain_companion_ability,
            },
        ]);
        let mut inputs = vec![candidates, colors, retain];
        for value in changes.operands() {
            let out = registers.next(ValueType::Int);
            operations.push(Operation::ConstInt { out, value });
            inputs.push(out);
        }
        operations.extend([
            Operation::ApplyAction {
                kind: ActionKind::ChooseEntryCopy,
                inputs,
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ]);
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Replacement,
            parameters: reads_controller.then_some(controller).into_iter().collect(),
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::RegionQuery,
                Capability::CoreAction(ActionKind::ChooseEntryCopy),
            ]),
            operations,
        }
    }
}

struct Registers(u16);

impl Registers {
    fn next(&mut self, value_type: ValueType) -> Register {
        let register = Register::new(self.0, value_type);
        self.0 = self.0.saturating_add(1);
        register
    }
}

/// Read a canonical entry copy program. Another program that offers an entry
/// copy is an error.
pub(super) fn decode(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    let offers = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ChooseEntryCopy,
                ..
            }
        )
    });
    if !offers {
        return Ok(None);
    }
    let [head @ .., Operation::ApplyAction { .. }, Operation::Return] =
        program.operations.as_slice()
    else {
        return Err(StaticProgramError);
    };
    let mut operands = head
        .iter()
        .rev()
        .map_while(|operation| {
            if let Operation::ConstInt { value, .. } = operation {
                Some(*value)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    operands.reverse();
    let [
        ..,
        Operation::ConstBool {
            value: copy_colors, ..
        },
        Operation::ConstBool { value: retain, .. },
    ] = &head[..head.len() - operands.len()]
    else {
        return Err(StaticProgramError);
    };
    let changes = EntryCopyChanges::from_operands(&operands).ok_or(StaticProgramError)?;
    let mut zone = EntryCopyZone::Battlefield;
    let mut subtypes = Vec::new();
    let mut predicate = None;
    let mut registers = &[][..];
    for operation in &program.operations {
        if let Operation::ResolveRegion {
            kind: RegionKind::Graveyard,
            ..
        } = operation
        {
            zone = EntryCopyZone::ControllerGraveyard;
        } else if let Operation::Select {
            selector: SelectorKind::ObjectsInGraveyardsOfPlayers,
            ..
        } = operation
        {
            zone = EntryCopyZone::Graveyards;
        } else if let Operation::ConstSubtype { out, value } = operation {
            subtypes.push((*out, value));
        } else if let Operation::SelectMatching {
            predicate: matched,
            inputs,
            ..
        } = operation
        {
            predicate = Some(matched.clone());
            registers = inputs.as_slice();
        }
    }
    let inputs = registers
        .iter()
        .map(|register| {
            if register.value_type == ValueType::Player {
                return Ok(EntryInput::Controller);
            }
            subtypes
                .iter()
                .find(|(out, _)| out == register)
                .map(|(_, name)| EntryInput::Subtype((*name).clone()))
                .ok_or(StaticProgramError)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let pool = EntryCopyPool {
        zone,
        predicate,
        inputs,
    };
    if pool.program(*copy_colors, *retain, &changes) != *program {
        return Err(StaticProgramError);
    }
    Ok(Some(StaticOperation::EntersAsCopy {
        pool,
        copy_colors: *copy_colors,
        retain_companion_ability: *retain,
        changes,
    }))
}
