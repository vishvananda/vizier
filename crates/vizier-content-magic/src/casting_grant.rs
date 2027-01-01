//! A casting ability that a rule or an effect gives to a card (rules 113.6
//! and 702.1). A price can be the card's mana cost or a fixed cost that
//! the grant states independently of the recipient.

#![forbid(clippy::wildcard_enum_match_arm)]

use crate::{CostExprId, DefinitionCatalog, ManaCostExpr, ManaKind, ManaSymbol};
use vizier_rules::{Operation, Program, ProgramKind, Register, RestrictionKind, ValueType};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GrantedCasting {
    /// Rule 702.34.
    Flashback,
    /// Rule 702.34 with an explicit generic amount and optional pair of mana symbols.
    FixedFlashback {
        generic: u32,
        colors: Option<[ManaKind; 2]>,
    },
    /// Rule 702.81.
    Retrace,
    /// Rule 702.133.
    JumpStart,
    /// Rule 702.187.
    Mayhem,
    /// Rule 702.180.
    Harmonize,
    /// Rule 702.138, with this count of other cards to exile.
    Escape { exile_count: u16 },
    /// An explicit generic amount and one mana of a fixed kind.
    FixedEscape {
        generic: u32,
        kind: ManaKind,
        exile_count: u16,
    },
}

impl GrantedCasting {
    /// The name of the keyword that the ability is.
    #[must_use]
    pub const fn keyword_name(self) -> &'static str {
        match self {
            Self::Flashback | Self::FixedFlashback { .. } => "Flashback",
            Self::Retrace => "Retrace",
            Self::JumpStart => "Jump-start",
            Self::Mayhem => "Mayhem",
            Self::Harmonize => "Harmonize",
            Self::Escape { .. } | Self::FixedEscape { .. } => "Escape",
        }
    }

    /// The mana paid independently of the recipient's face.
    #[must_use]
    pub fn fixed_cost(self) -> Option<ManaCostExpr> {
        match self {
            Self::FixedFlashback { generic, colors } => {
                let mut symbols = vec![ManaSymbol::Generic(generic)];
                symbols.extend(colors.into_iter().flatten().map(ManaSymbol::Kind));
                Some(ManaCostExpr { symbols })
            }
            Self::FixedEscape { generic, kind, .. } => Some(ManaCostExpr {
                symbols: vec![ManaSymbol::Generic(generic), ManaSymbol::Kind(kind)],
            }),
            Self::Flashback
            | Self::Retrace
            | Self::JumpStart
            | Self::Mayhem
            | Self::Harmonize
            | Self::Escape { .. } => None,
        }
    }

    /// The definition closure keeps this row with the granting program.
    #[must_use]
    pub fn fixed_cost_id(self, catalog: &DefinitionCatalog) -> Option<CostExprId> {
        let mana = self.fixed_cost()?;
        let (index, _) = catalog.costs.indexed().find(|(_, cost)| **cost == mana)?;
        Some(CostExprId::from_index(u32::try_from(index).ok()?))
    }

    /// For fixed escape the low sixteen bits hold the exile count,
    /// the next thirty-two hold the generic amount and the high bits
    /// identify the mana kind.
    #[must_use]
    pub const fn operands(self) -> [i64; 2] {
        match self {
            Self::Flashback => [1, 0],
            Self::FixedFlashback { generic, colors } => {
                // A length above the generic amount distinguishes a stated
                // {0} from an absent operand. Each symbol occupies one byte.
                let suffix = match colors {
                    None => 1,
                    Some([first, second]) => {
                        3 | (crate::mana_kind_program_tag(first) << 8)
                            | (crate::mana_kind_program_tag(second) << 16)
                    }
                };
                [8, (suffix << 32) | generic as i64]
            }
            Self::Retrace => [2, 0],
            Self::JumpStart => [3, 0],
            Self::Mayhem => [4, 0],
            Self::Harmonize => [5, 0],
            Self::Escape { exile_count } => [6, exile_count as i64],
            Self::FixedEscape {
                generic,
                kind,
                exile_count,
            } => {
                let symbol = crate::mana_kind_program_tag(kind);
                [
                    7,
                    (symbol << 48) | ((generic as i64) << 16) | exile_count as i64,
                ]
            }
        }
    }

    #[must_use]
    pub fn from_operands([form, count]: [i64; 2]) -> Option<Self> {
        Some(match (form, count) {
            (1, 0) => Self::Flashback,
            (8, value) => Self::FixedFlashback {
                generic: u32::try_from(value & i64::from(u32::MAX)).ok()?,
                colors: match value >> 32 {
                    1 => None,
                    suffix if suffix & 255 == 3 => Some([
                        crate::mana_kind_from_program_tag((suffix >> 8) & 255)?,
                        crate::mana_kind_from_program_tag(suffix >> 16)?,
                    ]),
                    _ => return None,
                },
            },
            (2, 0) => Self::Retrace,
            (3, 0) => Self::JumpStart,
            (4, 0) => Self::Mayhem,
            (5, 0) => Self::Harmonize,
            (6, count) => Self::Escape {
                exile_count: u16::try_from(count).ok().filter(|count| *count > 0)?,
            },
            (7, value) => Self::FixedEscape {
                generic: u32::try_from((value >> 16) & i64::from(u32::MAX)).ok()?,
                kind: crate::mana_kind_from_program_tag(value >> 48)?,
                exile_count: u16::try_from(value & i64::from(u16::MAX))
                    .ok()
                    .filter(|count| *count > 0)?,
            },
            _ => return None,
        })
    }

    /// The program of a static ability that is this casting ability.
    #[must_use]
    pub fn program(self) -> Program {
        let [form, count] = self.operands();
        let registers = [0, 1].map(|index| Register::new(index, ValueType::Int));
        Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::ContinuousContribution,
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: std::collections::BTreeSet::new(),
            operations: vec![
                Operation::ConstInt {
                    out: registers[0],
                    value: form,
                },
                Operation::ConstInt {
                    out: registers[1],
                    value: count,
                },
                Operation::EmitRestriction {
                    kind: RestrictionKind::CastingAbility,
                    inputs: registers.to_vec(),
                },
                Operation::Return,
            ],
        }
    }
}

/// The casting ability that a program states.
pub(crate) fn restriction(operations: &[Operation]) -> Option<GrantedCasting> {
    let [
        Operation::ConstInt {
            out: form_register,
            value: form,
        },
        Operation::ConstInt {
            out: count_register,
            value: count,
        },
        Operation::EmitRestriction {
            kind: RestrictionKind::CastingAbility,
            inputs,
        },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    (inputs.as_slice() == [*form_register, *count_register])
        .then(|| GrantedCasting::from_operands([*form, *count]))
        .flatten()
}

#[test]
fn fixed_flashback_round_trips_and_refuses_noncanonical_prices() {
    let zero = GrantedCasting::FixedFlashback {
        generic: 0,
        colors: None,
    };
    let colored = GrantedCasting::FixedFlashback {
        generic: 2,
        colors: Some([ManaKind::Red, ManaKind::Green]),
    };
    for grant in [zero, colored, GrantedCasting::Flashback] {
        assert_eq!(GrantedCasting::from_operands(grant.operands()), Some(grant));
        assert_eq!(restriction(&grant.program().operations), Some(grant));
    }
    assert_eq!(
        zero.fixed_cost().unwrap().symbols,
        vec![ManaSymbol::Generic(0)]
    );
    assert_eq!(
        colored.fixed_cost().unwrap().symbols,
        vec![
            ManaSymbol::Generic(2),
            ManaSymbol::Kind(ManaKind::Red),
            ManaSymbol::Kind(ManaKind::Green),
        ]
    );
    assert_eq!(GrantedCasting::Flashback.fixed_cost(), None);
    for invalid in [
        [8, 0],
        [8, -1],
        [8, 2 << 32],
        [8, (3 | (6 << 8)) << 32],
        [8, (3 | (6 << 16)) << 32],
        [8, (1 | (1 << 8)) << 32],
        [i64::MAX, 1 << 32],
    ] {
        assert_eq!(GrantedCasting::from_operands(invalid), None);
    }
}

#[test]
fn fixed_escape_operands_are_canonical_and_distinguish_face_costs() {
    for kind in [
        ManaKind::White,
        ManaKind::Blue,
        ManaKind::Black,
        ManaKind::Red,
        ManaKind::Green,
        ManaKind::Colorless,
    ] {
        for (generic, exile_count) in [(0, 1), (3, 4), (u32::MAX, u16::MAX)] {
            let grant = GrantedCasting::FixedEscape {
                generic,
                kind,
                exile_count,
            };
            assert_eq!(restriction(&grant.program().operations), Some(grant));
            assert_eq!(
                grant.fixed_cost().unwrap().symbols,
                [ManaSymbol::Generic(generic), ManaSymbol::Kind(kind)]
            );
        }
    }
    let own = GrantedCasting::Escape { exile_count: 4 };
    assert_eq!(own.operands(), [6, 4]);
    assert_eq!(own.fixed_cost(), None);
    for invalid in [[7, 0], [7, 1 << 48], [7, (6 << 48) | 4], [7, -1], [8, 4]] {
        assert_eq!(GrantedCasting::from_operands(invalid), None);
    }
}
