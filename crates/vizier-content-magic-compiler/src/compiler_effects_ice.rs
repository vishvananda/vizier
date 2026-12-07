pub(super) use vizier_content_magic::damage_regeneration_program::program as targeted_damage_with_regeneration_prohibition;

fn destroy_all_program(selector: &PermanentSelector, regeneration_allowed: bool) -> Program {
    let battlefield = Register::new(0, ValueType::Region);
    let mask = Register::new(1, ValueType::Int);
    let objects = Register::new(2, ValueType::ObjectSet);
    let (selector_kind, mask_value, excluded_color) =
        if let PermanentSelector::CardTypesWithoutColor(types, color) = selector {
            (
                SelectorKind::ObjectsInRegionByCardTypeWithoutColor,
                i64::from(types.iter().fold(0_u8, |mask, permanent_type| {
                    mask | permanent_type.runtime_bit()
                })),
                Some(*color),
            )
        } else {
            let (kind, mask) = permanent_selector_ir(selector);
            (kind, mask, None)
        };
    let regeneration = Register::new(
        if excluded_color.is_some() { 4 } else { 3 },
        ValueType::Bool,
    );
    let mut operations = vec![
        Operation::ResolveRegion {
            out: battlefield,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstInt {
            out: mask,
            value: mask_value,
        },
    ];
    let mut selector_inputs = vec![battlefield, mask];
    if let Some(color) = excluded_color {
        let color_register = Register::new(3, ValueType::Int);
        operations.push(Operation::ConstInt {
            out: color_register,
            value: i64::from(color.runtime_bit()),
        });
        selector_inputs.push(color_register);
    }
    operations.push(Operation::Select {
        out: objects,
        selector: selector_kind,
        inputs: selector_inputs,
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    let selected = if let PermanentSelector::CardTypesAtMostManaValue(_, maximum) = selector {
        let any = Register::new(4, ValueType::Bool);
        let comparison = Register::new(5, ValueType::Int);
        let bound = Register::new(6, ValueType::Int);
        let filtered = Register::new(7, ValueType::ObjectSet);
        operations.extend([
            Operation::ConstBool {
                out: any,
                value: false,
            },
            Operation::ConstInt {
                out: comparison,
                value: i64::from(vizier_rules::IntegerComparison::LessThanOrEqual.tag()),
            },
            Operation::ConstInt {
                out: bound,
                value: i64::from(*maximum),
            },
            Operation::Select {
                out: filtered,
                selector: SelectorKind::ObjectsInSetByManaValue,
                inputs: vec![objects, any, comparison, bound],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
        ]);
        filtered
    } else {
        objects
    };
    operations.extend([
        Operation::ConstBool {
            out: regeneration,
            value: regeneration_allowed,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObjects,
            inputs: vec![selected, regeneration],
            continuation_slot: None,
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::CoreAction(ActionKind::DestroyObjects),
        ]),
        operations,
    }
}

pub(super) fn announced_target_destruction(maximum: u16, regeneration_allowed: bool) -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let targets = Register::new(1, ValueType::TargetSet);
    let objects = Register::new(2, ValueType::ObjectSet);
    let regeneration = Register::new(3, ValueType::Bool);
    let mut operations = Vec::with_capacity(5);
    operations.push(Operation::Select {
        out: targets,
        selector: SelectorKind::LegalTargets,
        inputs: vec![ability],
        maximum,
    });
    operations.extend(target_action::object_set_flag_action(
        ActionKind::DestroyObjects,
        regeneration_allowed,
        maximum,
        [targets, objects, regeneration],
    ));
    operations.push(Operation::Return);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::DestroyObjects),
        ]),
        operations,
    }
}

pub(super) fn multi_targeted_destruction(
    target_count: u32,
    regeneration_allowed_value: bool,
) -> Program {
    let target_count = u16::try_from(target_count).expect("target count");
    let parameters = (0..target_count)
        .map(|index| Register::new(index, ValueType::Target))
        .collect::<Vec<_>>();
    let regeneration_allowed = Register::new(target_count, ValueType::Bool);
    let mut operations = parameters
        .iter()
        .copied()
        .enumerate()
        .map(|(index, target)| Operation::ValidateTarget {
            target,
            target_spec: u32::try_from(index + 1).expect("target specification"),
        })
        .collect::<Vec<_>>();
    operations.push(Operation::ConstBool {
        out: regeneration_allowed,
        value: regeneration_allowed_value,
    });
    operations.extend(
        parameters
            .iter()
            .copied()
            .map(|target| Operation::ApplyAction {
                kind: ActionKind::DestroyObject,
                inputs: vec![target, regeneration_allowed],
                continuation_slot: None,
                item_bound: 1,
            }),
    );
    operations.push(Operation::Return);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::DestroyObject),
        ]),
        operations,
    }
}

pub(super) fn each_player_damage_unless_paid_trigger(
    amount_value: i64,
    cost: &crate::ManaCostExpr,
    alternate_cost: &crate::ManaCostExpr,
) -> Option<Program> {
    let [crate::ManaSymbol::Kind(colored_kind)] = cost.symbols.as_slice() else {
        return None;
    };
    let [crate::ManaSymbol::Generic(generic_amount)] = alternate_cost.symbols.as_slice() else {
        return None;
    };
    if amount_value <= 0 || *generic_amount == 0 || *colored_kind == crate::ManaKind::Colorless {
        return None;
    }
    let action = ActionKind::DamageEachPlayerUnlessPlayerPays;
    let players = Register::new(0, ValueType::PlayerSet);
    let amount = Register::new(1, ValueType::Int);
    let color = Register::new(2, ValueType::Int);
    let generic = Register::new(3, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CostCalculation,
            Capability::CostPayment,
            Capability::DamageProposal,
            Capability::PlayerDecision,
            Capability::CoreAction(action),
        ]),
        operations: vec![
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: amount,
                value: amount_value,
            },
            Operation::ConstInt {
                out: color,
                value: crate::compiler_mana::mana_kind_tag(*colored_kind),
            },
            Operation::ConstInt {
                out: generic,
                value: i64::from(*generic_amount),
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![players, amount, color, generic],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    })
}

pub(super) fn conditional_counter_or_destroy_program(colors: &[crate::ManaColor]) -> Program {
    let target = Register::new(0, ValueType::Target);
    let mask = Register::new(1, ValueType::Int);
    let matches = Register::new(2, ValueType::Bool);
    let regeneration_allowed = Register::new(3, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::CounterStackObject),
            Capability::CoreAction(ActionKind::DestroyObject),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: mask,
                value: i64::from(
                    colors
                        .iter()
                        .fold(0_u8, |bits, color| bits | color.runtime_bit()),
                ),
            },
            Operation::Query {
                out: matches,
                kind: vizier_rules::QueryKind::TargetHasColors,
                inputs: vec![target, mask],
            },
            Operation::If {
                condition: matches,
                then_operations: vec![
                    Operation::ApplyAction {
                        kind: ActionKind::CounterStackObject,
                        inputs: vec![target],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                    Operation::ConstBool {
                        out: regeneration_allowed,
                        value: true,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::DestroyObject,
                        inputs: vec![target, regeneration_allowed],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}
