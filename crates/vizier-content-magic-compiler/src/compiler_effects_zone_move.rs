pub(crate) fn zone_move_program(movement: &crate::TargetMoveSpec) -> Option<Program> {
    if movement.optional {
        if movement.granted.is_some() || movement.exile_on_departure {
            return None;
        }
        return optional_target_move::lower(movement.destination);
    }
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let region = Register::new(2, ValueType::Region);
    let owner = Register::new(3, ValueType::Player);
    let ability = Register::new(4, ValueType::Ability);
    let ordinal = Register::new(5, ValueType::Int);
    let grant = Register::new(6, ValueType::Bool);
    let exile = Register::new(7, ValueType::Bool);
    let counter = Register::new(8, ValueType::Int);
    let counter_amount = Register::new(9, ValueType::Int);
    let counter_enabled = Register::new(10, ValueType::Bool);
    let library_bottom = matches!(
        movement.destination,
        ZoneMoveDestination::OwnerRegion {
            region: RegionKind::Library,
            placement: ZoneMovePlacement::Bottom,
        }
    );
    if library_bottom && (movement.granted.is_some() || movement.exile_on_departure) {
        return None;
    }
    let countered_relocation =
        movement.destination == ZoneMoveDestination::SourceControllerBattlefield;
    let relocation_kind = if library_bottom {
        ActionKind::PlaceTargetAtLibraryBottom
    } else if countered_relocation {
        ActionKind::CounteredObjectRelocation
    } else {
        ActionKind::RelocateObject
    };
    let mut required_capabilities = BTreeSet::from([
        Capability::TargetValidation,
        Capability::ZoneMoveProposal,
        Capability::RegionQuery,
        Capability::CoreAction(relocation_kind),
    ]);
    if countered_relocation {
        required_capabilities.insert(Capability::CounterChangeProposal);
    }
    let mut operations = vec![Operation::ValidateTarget {
        target,
        target_spec: 1,
    }];
    match movement.destination {
        ZoneMoveDestination::OwnerHand
        | ZoneMoveDestination::OwnerRegion {
            region: RegionKind::Library,
            placement: ZoneMovePlacement::Top | ZoneMovePlacement::Bottom,
        } => {
            required_capabilities.insert(Capability::OwnerQuery);
            operations.extend([
                Operation::Query {
                    out: owner,
                    kind: QueryKind::Owner,
                    inputs: vec![target],
                },
                Operation::ResolveRegion {
                    out: region,
                    kind: if movement.destination == ZoneMoveDestination::OwnerHand {
                        RegionKind::Hand
                    } else {
                        RegionKind::Library
                    },
                    owner: Some(owner),
                },
            ]);
        }
        ZoneMoveDestination::SharedRegion {
            region: kind,
            placement: ZoneMovePlacement::Top,
        } => {
            operations.push(Operation::ResolveRegion {
                out: region,
                kind,
                owner: None,
            });
        }
        ZoneMoveDestination::SharedRegion { .. } => return None,
        ZoneMoveDestination::SourceControllerBattlefield => {
            operations.push(Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Battlefield,
                owner: None,
            });
        }
        ZoneMoveDestination::SourceControllerBattlefieldTapped
        | ZoneMoveDestination::OwnerBattlefieldTapped
        | ZoneMoveDestination::OwnerRegion { .. }
        | ZoneMoveDestination::PlayerRegion { .. } => {
            return None;
        }
    }
    let mut relocation_inputs = vec![target, region, controller];
    if !library_bottom {
        operations.extend([
            Operation::ConstInt {
                out: ordinal,
                value: movement
                    .granted
                    .as_ref()
                    .map_or(0, |granted| i64::from(granted.ordinal)),
            },
            Operation::ConstBool {
                out: grant,
                value: movement.granted.is_some(),
            },
            Operation::ConstBool {
                out: exile,
                value: movement.exile_on_departure,
            },
        ]);
        relocation_inputs.extend([ability, ordinal, grant, exile]);
    }
    if countered_relocation {
        operations.extend([
            Operation::ConstInt {
                out: counter,
                value: 0,
            },
            Operation::ConstInt {
                out: counter_amount,
                value: 0,
            },
            Operation::ConstBool {
                out: counter_enabled,
                value: false,
            },
        ]);
        relocation_inputs.extend([counter, counter_amount, counter_enabled]);
    }
    operations.extend([
        Operation::ApplyAction {
            kind: relocation_kind,
            inputs: relocation_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, controller, ability],
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}
