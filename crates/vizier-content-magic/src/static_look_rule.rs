//! Static permissions to look at face-down cards and permanents (rules 406.3
//! and 708.5). The permission of the current top card of a library has its own
//! program in `static_library_top_permission`.

#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, IR_VERSION, Operation, Program, ProgramKind, Register, RestrictionKind,
    ValueType,
};

/// The players whose face-down creatures the rule names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookControllers {
    OtherPlayers,
    Opponents,
}

/// The objects that the controller of the source may look at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticLookRule {
    /// The face-down cards on the exile record of the source.
    ExiledWithSource,
    /// The face-down creatures that these players control.
    FaceDownCreatures(LookControllers),
}

impl StaticLookRule {
    #[must_use]
    pub const fn rules_text(self) -> &'static str {
        match self {
            Self::ExiledWithSource => "You may look at cards exiled with this.",
            Self::FaceDownCreatures(LookControllers::OtherPlayers) => {
                "You may look at face-down creatures you don't control any time."
            }
            Self::FaceDownCreatures(LookControllers::Opponents) => {
                "You may look at face-down creatures your opponents control any time."
            }
        }
    }
}

const OTHER_PLAYERS: i64 = 1;
const OPPONENTS: i64 = 2;

/// The canonical continuous program of one look rule.
#[must_use]
pub fn static_look_rule_program(rule: StaticLookRule) -> Program {
    let operations = match rule {
        StaticLookRule::ExiledWithSource => vec![
            Operation::EmitRestriction {
                kind: RestrictionKind::LookAtExiledWithSource,
                inputs: Vec::new(),
            },
            Operation::Return,
        ],
        StaticLookRule::FaceDownCreatures(controllers) => {
            let out = Register::new(0, ValueType::Int);
            vec![
                Operation::ConstInt {
                    out,
                    value: match controllers {
                        LookControllers::OtherPlayers => OTHER_PLAYERS,
                        LookControllers::Opponents => OPPONENTS,
                    },
                },
                Operation::EmitRestriction {
                    kind: RestrictionKind::LookAtFaceDownCreatures,
                    inputs: vec![out],
                },
                Operation::Return,
            ]
        }
    };
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations,
    }
}

/// Decode the fixed-arity program of a look rule.
#[must_use]
pub fn decode_static_look_rule(program: &Program) -> Option<StaticLookRule> {
    let rule = match program.operations.as_slice() {
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::LookAtExiledWithSource,
                ..
            },
            Operation::Return,
        ] => StaticLookRule::ExiledWithSource,
        [
            Operation::ConstInt { value, .. },
            Operation::EmitRestriction {
                kind: RestrictionKind::LookAtFaceDownCreatures,
                ..
            },
            Operation::Return,
        ] => StaticLookRule::FaceDownCreatures(match *value {
            OTHER_PLAYERS => LookControllers::OtherPlayers,
            OPPONENTS => LookControllers::Opponents,
            _ => return None,
        }),
        [..] => return None,
    };
    (*program == static_look_rule_program(rule)).then_some(rule)
}
