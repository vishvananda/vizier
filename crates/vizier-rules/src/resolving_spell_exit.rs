//! The move of a resolving instant or sorcery by one of its own instructions
//! (CR 608.2n).
//!
//! The action has no effect while the program is evaluated. The finisher of the
//! spell reads it and moves the spell there in place of the graveyard.

use crate::{
    ActionContract, ActionKind, ActionSuspension, ActionVisibility, Capability, CounterKind,
    Operation, Program, ProgramKind, Register, ValueType,
};

/// Where a resolving instant or sorcery moves itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvingSpellExit {
    Exile {
        counters: u32,
        kind: CounterKind,
    },
    LibraryBottom,
    /// The owner shuffles the library even if the card does not go there
    /// (CR 701.24c).
    LibraryShuffle,
}

/// Where a resolving spell moves itself by an instruction of a branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellExitZone {
    OwnersHand,
    Exile,
    LibraryBottom,
}

impl SpellExitZone {
    #[must_use]
    pub const fn tag(self) -> i64 {
        match self {
            Self::OwnersHand => 0,
            Self::Exile => 1,
            Self::LibraryBottom => 2,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: i64) -> Option<Self> {
        match tag {
            0 => Some(Self::OwnersHand),
            1 => Some(Self::Exile),
            2 => Some(Self::LibraryBottom),
            _ => None,
        }
    }
}

/// The program names an exit that does not have its constant operand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MalformedSpellExit;

impl ActionKind {
    #[must_use]
    pub const fn is_resolving_spell_exit(self) -> bool {
        matches!(
            self,
            Self::ExileResolvingSpell
                | Self::ExileResolvingSpellWithCounters
                | Self::PutResolvingSpellOnLibraryBottom
                | Self::ShuffleResolvingSpellIntoLibrary
        )
    }
}

/// Whether a capability only names an exit. Shape tests over a program's
/// capability set do not count it.
#[must_use]
pub const fn is_resolving_spell_exit_capability(capability: &Capability) -> bool {
    matches!(capability, Capability::CoreAction(kind) if kind.is_resolving_spell_exit())
}

/// Read the exit of a verified spell program. The compiler puts it only among
/// the top-level operations. The work is linear in those operations.
///
/// # Errors
/// Refuses an exit whose counter operand is not a direct constant.
pub fn resolving_spell_exit(
    program: &Program,
) -> Result<Option<ResolvingSpellExit>, MalformedSpellExit> {
    for operation in &program.operations {
        let Operation::ApplyAction { kind, inputs, .. } = operation else {
            continue;
        };
        if *kind == ActionKind::ExileResolvingSpell {
            let [input] = inputs.as_slice() else {
                return Err(MalformedSpellExit);
            };
            let counters = constant(&program.operations, *input)?;
            return Ok(Some(ResolvingSpellExit::Exile {
                counters,
                kind: CounterKind::Time,
            }));
        }
        if *kind == ActionKind::ExileResolvingSpellWithCounters {
            let [count, tag] = inputs.as_slice() else {
                return Err(MalformedSpellExit);
            };
            let counters = constant(&program.operations, *count)?;
            let tag = i64::from(constant(&program.operations, *tag)?);
            let kind = CounterKind::from_runtime_tag(tag).ok_or(MalformedSpellExit)?;
            return Ok(Some(ResolvingSpellExit::Exile { counters, kind }));
        }
        // Every object on the stack is exiled, this spell with them (724.1b
        // and 724.2b).
        if matches!(kind, ActionKind::EndTheTurn | ActionKind::EndCombatPhase) {
            return Ok(Some(ResolvingSpellExit::Exile {
                counters: 0,
                kind: CounterKind::Time,
            }));
        }
        if *kind == ActionKind::PutResolvingSpellOnLibraryBottom {
            return Ok(Some(ResolvingSpellExit::LibraryBottom));
        }
        if *kind == ActionKind::ShuffleResolvingSpellIntoLibrary {
            return Ok(Some(ResolvingSpellExit::LibraryShuffle));
        }
    }
    Ok(None)
}

fn constant(operations: &[Operation], input: Register) -> Result<u32, MalformedSpellExit> {
    operations
        .iter()
        .find_map(|operation| {
            if let Operation::ConstInt { out, value } = operation
                && out.index == input.index
            {
                Some(u32::try_from(*value).ok())
            } else {
                None
            }
        })
        .flatten()
        .ok_or(MalformedSpellExit)
}

pub(crate) const fn contract(kind: ActionKind) -> ActionContract {
    ActionContract {
        inputs: if matches!(kind, ActionKind::ExileResolvingSpell) {
            &[ValueType::Int]
        } else if matches!(kind, ActionKind::ExileResolvingSpellWithCounters) {
            &[ValueType::Int, ValueType::Int]
        } else {
            &[]
        },
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 1,
        per_item_work: 1,
    }
}
