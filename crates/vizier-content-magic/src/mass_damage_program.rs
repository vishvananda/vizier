//! Canonical simultaneous set-damage programs and their controller scope.
use crate::{GrantedKeyword, NumberExpr, NumberVariable, PermanentType};
use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind, Register, SelectorKind,
    ValueType,
};
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeywordConstraint {
    Required(GrantedKeyword),
    Excluded(GrantedKeyword),
}

impl KeywordConstraint {
    #[must_use]
    pub const fn keyword(self) -> GrantedKeyword {
        match self {
            Self::Required(keyword) | Self::Excluded(keyword) => keyword,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MassDamageSelector {
    pub permanent_types: Vec<PermanentType>,
    pub required_subtypes: Vec<String>,
    pub excluded_subtypes: Vec<String>,
    pub keyword: Option<KeywordConstraint>,
    pub attacking: bool,
    pub players: bool,
}

/// Numeric forms admitted by the simultaneous damage compiler.
#[must_use]
pub fn admits_amount(amount: &NumberExpr) -> bool {
    matches!(amount, NumberExpr::Constant(value) if (0..=i64::from(MAXIMUM_BOUNDED_ITEMS)).contains(value))
        || matches!(amount, NumberExpr::Variable(NumberVariable::ChosenX))
        || matches!(
            amount,
            NumberExpr::Extension(crate::NumberQuery::AdditionalCostObjectPower)
        )
        || amount == &crate::paradox_program::count_plus_one()
}

/// # Panics
/// The caller must admit the numeric expression and bound the subtype selection.
#[must_use]
pub fn program(amount_value: &NumberExpr, selector: &MassDamageSelector) -> Program {
    selected_program(amount_value, selector, false)
}

/// Build simultaneous damage with an optional exact source exclusion.
/// # Panics
/// The caller must admit the numeric expression and bound the subtype selection.
#[must_use]
pub fn selected_program(
    amount_value: &NumberExpr,
    selector: &MassDamageSelector,
    exclude_source: bool,
) -> Program {
    let amount = Register::new(0, ValueType::Int);
    let mut parameters = Vec::new();
    let mut operations = Vec::new();
    let mut damage_blocks = Vec::new();
    emit_amount(amount_value, amount, &mut parameters, &mut operations);
    let mut required_capabilities =
        BTreeSet::from([Capability::CandidateSelection, Capability::DamageProposal]);
    if amount_value == &crate::paradox_program::count_plus_one()
        || matches!(
            amount_value,
            NumberExpr::Extension(crate::NumberQuery::AdditionalCostObjectPower)
        )
    {
        required_capabilities.insert(Capability::StateQuery);
    }
    if !selector.permanent_types.is_empty() {
        required_capabilities.insert(Capability::RegionQuery);
        let battlefield = Register::new(1, ValueType::Region);
        let type_mask = Register::new(2, ValueType::Int);
        let typed_objects = Register::new(3, ValueType::ObjectSet);
        let keyword = Register::new(4, ValueType::Int);
        let filtered_objects = Register::new(5, ValueType::ObjectSet);
        let object = Register::new(6, ValueType::Object);
        operations.extend([
            Operation::ResolveRegion {
                out: battlefield,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: type_mask,
                value: i64::from(
                    selector
                        .permanent_types
                        .iter()
                        .fold(0_u8, |mask, value| mask | value.runtime_bit()),
                ),
            },
            Operation::Select {
                out: typed_objects,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![battlefield, type_mask],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
        ]);
        let mut objects = if let Some(constraint) = selector.keyword {
            let (kind, value) = match constraint {
                KeywordConstraint::Required(keyword) => {
                    (SelectorKind::ObjectsInSetWithKeyword, keyword.runtime_tag())
                }
                KeywordConstraint::Excluded(keyword) => (
                    SelectorKind::ObjectsInSetWithoutKeyword,
                    keyword.runtime_tag(),
                ),
            };
            operations.extend([
                Operation::ConstInt {
                    out: keyword,
                    value,
                },
                Operation::Select {
                    out: filtered_objects,
                    selector: kind,
                    inputs: vec![typed_objects, keyword],
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                },
            ]);
            filtered_objects
        } else {
            typed_objects
        };
        let required = selector
            .required_subtypes
            .iter()
            .map(|subtype| (SelectorKind::ObjectsInSetWithSubtype, subtype));
        let excluded = selector
            .excluded_subtypes
            .iter()
            .map(|subtype| (SelectorKind::ObjectsInSetWithoutSubtype, subtype));
        for (index, (kind, subtype_name)) in required.chain(excluded).enumerate() {
            let subtype = Register::new(
                10_u16 + u16::try_from(index).expect("bounded subtype selector"),
                ValueType::Subtype,
            );
            let subtype_objects = Register::new(
                20_u16 + u16::try_from(index).expect("bounded subtype selector"),
                ValueType::ObjectSet,
            );
            operations.extend([
                Operation::ConstSubtype {
                    out: subtype,
                    value: subtype_name.clone(),
                },
                Operation::Select {
                    out: subtype_objects,
                    selector: kind,
                    inputs: vec![objects, subtype],
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                },
            ]);
            objects = subtype_objects;
        }
        let attacking_objects = Register::new(9, ValueType::ObjectSet);
        let objects = if selector.attacking {
            operations.push(Operation::Select {
                out: attacking_objects,
                selector: SelectorKind::ObjectsInSetAttacking,
                inputs: vec![objects],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            });
            attacking_objects
        } else {
            objects
        };
        let objects = if exclude_source {
            let source = Register::new(30, ValueType::Object);
            let others = Register::new(31, ValueType::ObjectSet);
            parameters.push(source);
            operations.push(Operation::Select {
                out: others,
                selector: SelectorKind::ObjectsInSetOtherThanObject,
                inputs: vec![objects, source],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            });
            others
        } else {
            objects
        };
        damage_blocks.push(Operation::ForEach {
            collection: objects,
            item: object,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![object, amount],
            }],
        });
    }
    if selector.players {
        let players = Register::new(7, ValueType::PlayerSet);
        let player = Register::new(8, ValueType::Player);
        operations.push(Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: Vec::new(),
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        damage_blocks.push(Operation::ForEach {
            collection: players,
            item: player,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![player, amount],
            }],
        });
    }
    if !damage_blocks.is_empty() {
        // Each selector keeps its own collection bound. The one damage event
        // includes the sum of those independently bounded recipient lists.
        let collections =
            u16::try_from(damage_blocks.len()).expect("at most two recipient collections");
        operations.push(Operation::Simultaneous {
            maximum: MAXIMUM_BOUNDED_ITEMS * collections,
            operations: damage_blocks,
        });
    }
    operations.push(Operation::Return);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities,
        operations,
    }
}

/// Restrict both domains of the ordinary simultaneous batch to opponents.
#[must_use]
pub fn opponents(mut program: Program, scoped: bool) -> Program {
    if !scoped {
        return program;
    }
    let controller = program
        .parameters
        .iter()
        .copied()
        .find(|register| register.value_type == ValueType::Player)
        .unwrap_or(Register::new(50, ValueType::Player));
    let recipient_controller = Register::new(51, ValueType::Player);
    let opposing = Register::new(52, ValueType::Bool);
    if !program.parameters.contains(&controller) {
        program.parameters.push(controller);
    }
    program
        .required_capabilities
        .extend([Capability::StateQuery, Capability::ControllerQuery]);
    for op in &mut program.operations {
        if let Operation::Simultaneous { operations, .. } = op {
            for block in operations {
                if let Operation::ForEach {
                    item, operations, ..
                } = block
                {
                    let mut guarded = Vec::new();
                    let player = if item.value_type == ValueType::Object {
                        guarded.push(Operation::Query {
                            out: recipient_controller,
                            kind: QueryKind::Controller,
                            inputs: vec![*item],
                        });
                        recipient_controller
                    } else {
                        *item
                    };
                    guarded.extend([
                        Operation::Query {
                            out: opposing,
                            kind: QueryKind::PlayersAreOpponents,
                            inputs: vec![controller, player],
                        },
                        Operation::If {
                            condition: opposing,
                            then_operations: std::mem::take(operations),
                            else_operations: Vec::new(),
                        },
                    ]);
                    *operations = guarded;
                }
            }
        }
    }
    program
}

fn emit_amount(
    amount_value: &NumberExpr,
    amount: Register,
    parameters: &mut Vec<Register>,
    operations: &mut Vec<Operation>,
) {
    if let NumberExpr::Constant(value) = amount_value {
        operations.push(Operation::ConstInt {
            out: amount,
            value: *value,
        });
    } else if matches!(amount_value, NumberExpr::Variable(NumberVariable::ChosenX)) {
        parameters.push(amount);
    } else if matches!(
        amount_value,
        NumberExpr::Extension(crate::NumberQuery::AdditionalCostObjectPower)
    ) {
        let object = Register::new(100, ValueType::Object);
        let power = Register::new(101, ValueType::Int);
        let zero = Register::new(102, ValueType::Int);
        parameters.push(object);
        operations.extend([
            Operation::Query {
                out: power,
                kind: QueryKind::ObjectPower,
                inputs: vec![object],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CheckedSubtractFloorZero {
                out: amount,
                left: power,
                right: zero,
            },
        ]);
    } else if amount_value == &crate::paradox_program::count_plus_one() {
        let controller = Register::new(40, ValueType::Player);
        let count = Register::new(41, ValueType::Int);
        let one = Register::new(42, ValueType::Int);
        parameters.push(controller);
        operations.extend([
            Operation::Query {
                out: count,
                kind: QueryKind::PlayerNonhandSpellsCastThisTurn,
                inputs: vec![controller],
            },
            Operation::ConstInt { out: one, value: 1 },
            Operation::CheckedAdd {
                out: amount,
                left: count,
                right: one,
            },
        ]);
    } else {
        unreachable!("unsupported mass-damage expressions are rejected before lowering");
    }
}
