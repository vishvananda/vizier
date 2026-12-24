//! Typed resolution-time movement and ownership compositions.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register,
    SelectorKind, ValueType,
};

use crate::{
    AbilityKind, EffectPlayer, EffectRecipient, EffectSpec, NumberExpr, ObjectSetSelector,
    ResolutionObjectOwnerSpec, ZoneMoveDestination, ZoneMovePlacement,
};

pub(super) fn lower_effects(spec: &crate::AbilitySpec) -> Option<Program> {
    if let [
        EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
            object: vizier_content_text::effect::SourceMovementObject::ImmediateSuccessor { origin },
            destination,
            optional,
            followup: None,
        })),
    ] = spec.effects.as_slice()
    {
        return move_source_successor(spec, *origin, *destination, *optional);
    }
    if let [
        EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
            object: vizier_content_text::effect::SourceMovementObject::Source,
            optional: false,
            followup: None,
            destination,
        })),
    ] = spec.effects.as_slice()
    {
        let mut program = move_source(*destination)?;
        if spec.kind == AbilityKind::Triggered {
            program.kind = ProgramKind::TriggerResolution;
        }
        return Some(program);
    }
    if spec.kind != AbilityKind::Activated {
        return None;
    }
    match spec.effects.as_slice() {
        [
            EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
                object: vizier_content_text::effect::SourceMovementObject::Source,
                optional: false,
                followup: None,
                destination: source,
            })),
        ] => move_source(*source),
        [
            EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(target)),
            EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
                object: vizier_content_text::effect::SourceMovementObject::Source,
                optional: false,
                followup: None,
                destination: source,
            })),
        ] if target.granted.is_none() && !target.exile_on_departure => {
            simultaneous_target_and_source(target.destination, *source)
        }
        [
            EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
                object: vizier_content_text::effect::SourceMovementObject::Source,
                optional: false,
                destination,
                followup: Some(crate::SourceMovementFollowup::Effects(effects)),
            })),
        ] => move_source_then(*destination, effects),
        effects
            if !effects.is_empty()
                && effects.iter().all(|effect| {
                    matches!(
                        effect,
                        EffectSpec::Primitive(
                            crate::EffectPrimitive::MoveResolutionObject { .. }
                                | crate::EffectPrimitive::ChangeResolutionObjectOwner { .. }
                        )
                    )
                }) =>
        {
            resolution_object_effects(spec, effects)
        }
        _ => None,
    }
}

pub(crate) fn move_source(destination: ZoneMoveDestination) -> Option<Program> {
    let source = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let mut registers = RegisterAllocator::new(2);
    let mut capabilities = BTreeSet::from([Capability::RegionQuery, Capability::ZoneMoveProposal]);
    let mut operations = Vec::new();
    let destination = target_destination_register(
        destination,
        source,
        controller,
        &mut operations,
        &mut registers,
        &mut capabilities,
    )?;
    operations.extend([
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: vec![source, destination, controller],
        },
        Operation::Return,
    ]);
    Some(resolution_program(
        vec![source, controller],
        capabilities,
        operations,
    ))
}

pub(crate) fn simultaneous_target_and_source(
    target_destination: ZoneMoveDestination,
    source_destination: ZoneMoveDestination,
) -> Option<Program> {
    let target = Register::new(0, ValueType::Target);
    let source = Register::new(1, ValueType::Target);
    let controller = Register::new(2, ValueType::Player);
    let mut registers = RegisterAllocator::new(3);
    let mut capabilities = BTreeSet::from([
        Capability::TargetValidation,
        Capability::RegionQuery,
        Capability::ZoneMoveProposal,
    ]);
    let mut setup = vec![Operation::ValidateTarget {
        target,
        target_spec: 1,
    }];
    let target_region = target_destination_register(
        target_destination,
        target,
        controller,
        &mut setup,
        &mut registers,
        &mut capabilities,
    )?;
    let source_region = target_destination_register(
        source_destination,
        source,
        controller,
        &mut setup,
        &mut registers,
        &mut capabilities,
    )?;
    setup.extend([
        Operation::Simultaneous {
            maximum: 2,
            operations: vec![
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    inputs: vec![target, target_region, controller],
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    inputs: vec![source, source_region, controller],
                },
            ],
        },
        Operation::Return,
    ]);
    Some(resolution_program(
        vec![target, source, controller],
        capabilities,
        setup,
    ))
}

fn move_source_then(destination: ZoneMoveDestination, effects: &[EffectSpec]) -> Option<Program> {
    let source = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let mut registers = RegisterAllocator::new(2);
    let mut capabilities = BTreeSet::from([Capability::RegionQuery, Capability::ZoneMoveProposal]);
    let mut operations = Vec::new();
    let destination = target_destination_register(
        destination,
        source,
        controller,
        &mut operations,
        &mut registers,
        &mut capabilities,
    )?;
    let nested = deferred_effects(
        effects,
        source,
        controller,
        &mut registers,
        &mut capabilities,
    )?;
    operations.extend([
        Operation::ProposeZoneMoveThen {
            inputs: vec![source, destination, controller],
            operations: nested,
        },
        Operation::Return,
    ]);
    Some(resolution_program(
        vec![source, controller],
        capabilities,
        operations,
    ))
}

fn deferred_effects(
    effects: &[EffectSpec],
    source: Register,
    controller: Register,
    registers: &mut RegisterAllocator,
    capabilities: &mut BTreeSet<Capability>,
) -> Option<Vec<Operation>> {
    let mut operations = Vec::new();
    for effect in effects {
        match effect {
            EffectSpec::Primitive(crate::EffectPrimitive::MoveObjectSet {
                choice: vizier_content_text::effect::ObjectSetChoice::All,
                selection:
                    crate::MagicMovementSetSelection {
                        selector,
                        object_owner: None,
                    },
                destination,
            }) => operations.extend(deferred_object_set_move(
                selector,
                *destination,
                source,
                controller,
                registers,
                capabilities,
            )?),
            EffectSpec::Primitive(crate::EffectPrimitive::Draw {
                count: NumberExpr::Constant(count),
                recipient: EffectRecipient::AbilityController,
            }) if *count >= 0 => {
                let count_register = registers.next(ValueType::Int);
                operations.extend([
                    Operation::ConstInt {
                        out: count_register,
                        value: *count,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::Draw,
                        inputs: vec![controller, count_register],
                    },
                ]);
                capabilities.insert(Capability::DrawProposal);
            }
            _ => return None,
        }
    }
    (!operations.is_empty()).then_some(operations)
}

fn deferred_object_set_move(
    selector: &ObjectSetSelector,
    destination: ZoneMoveDestination,
    source: Register,
    controller: Register,
    registers: &mut RegisterAllocator,
    capabilities: &mut BTreeSet<Capability>,
) -> Option<Vec<Operation>> {
    if selector.controller.is_some()
        || !selector.required_subtypes.is_empty()
        || !selector.excluded_subtypes.is_empty()
        || selector.exclude_source
    {
        return None;
    }
    capabilities.insert(Capability::CandidateSelection);
    capabilities.insert(Capability::RegionQuery);
    capabilities.insert(Capability::ZoneMoveProposal);
    let mut selection = Vec::new();
    let region_owner = match selector.region_owner {
        None => None,
        Some(_) => Some(effect_player_register(
            selector.region_owner,
            source,
            controller,
            &mut selection,
            registers,
            capabilities,
        )?),
    };
    let region = registers.next(ValueType::Region);
    selection.push(Operation::ResolveRegion {
        out: region,
        kind: selector.region,
        owner: region_owner,
    });
    let mut objects = registers.next(ValueType::ObjectSet);
    if selector.permanent_types.is_empty() {
        selection.push(Operation::Select {
            out: objects,
            selector: SelectorKind::ObjectsInRegion,
            inputs: vec![region],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
    } else {
        let card_types = registers.next(ValueType::Int);
        selection.extend([
            Operation::ConstInt {
                out: card_types,
                value: i64::from(
                    selector
                        .permanent_types
                        .iter()
                        .fold(0_u8, |mask, permanent_type| {
                            mask | permanent_type.runtime_bit()
                        }),
                ),
            },
            Operation::Select {
                out: objects,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![region, card_types],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
        ]);
    }
    if let Some(owner) = selector.owner {
        let owner = effect_player_register(
            Some(owner),
            source,
            controller,
            &mut selection,
            registers,
            capabilities,
        )?;
        objects = filter(
            &mut selection,
            registers,
            SelectorKind::ObjectsInSetOwnedByPlayer,
            vec![objects, owner],
        );
    }
    if selector.nontoken {
        objects = filter(
            &mut selection,
            registers,
            SelectorKind::ObjectsInSetWithoutTokens,
            vec![objects],
        );
    }
    if let Some(expansion) = selector.original_expansion {
        let expansion_register = registers.next(ValueType::Int);
        selection.push(Operation::ConstInt {
            out: expansion_register,
            value: i64::try_from(expansion.raw()).ok()?,
        });
        objects = filter(
            &mut selection,
            registers,
            SelectorKind::ObjectsInSetWithOriginalExpansion,
            vec![objects, expansion_register],
        );
    }
    let object = registers.next(ValueType::Object);
    let target = registers.next(ValueType::Target);
    let mut move_operations = Vec::new();
    let destination = object_destination_register(
        destination,
        object,
        controller,
        &mut move_operations,
        registers,
        capabilities,
    )?;
    move_operations.extend([
        Operation::AsTarget {
            out: target,
            input: object,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: vec![target, destination, controller],
        },
    ]);
    selection.push(Operation::Simultaneous {
        maximum: MAXIMUM_BOUNDED_ITEMS,
        operations: vec![Operation::ForEach {
            collection: objects,
            item: object,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: move_operations,
        }],
    });
    Some(selection)
}

fn resolution_object_effects(spec: &crate::AbilitySpec, effects: &[EffectSpec]) -> Option<Program> {
    let mut stage = ObjectStage::new(spec.resolution_objects.len())?;
    for effect in effects {
        match effect {
            EffectSpec::Primitive(crate::EffectPrimitive::MoveResolutionObject {
                object: object_index,
                destination,
                entry: None,
            }) => {
                stage.move_to(*object_index, *destination)?;
            }
            EffectSpec::Primitive(crate::EffectPrimitive::ChangeResolutionObjectOwner {
                object: object_index,
                owner,
                required_region,
            }) => {
                stage.assign_owner(*object_index, *owner, *required_region)?;
            }
            _ => return None,
        }
    }
    Some(stage.finish())
}

/// Build one resolution stage from the originally captured objects and controller.
pub(crate) struct ObjectStage {
    parameters: Vec<Register>,
    arrival_region: Option<Register>,
    controller: Register,
    registers: RegisterAllocator,
    capabilities: BTreeSet<Capability>,
    operations: Vec<Operation>,
}

impl ObjectStage {
    pub(crate) fn new(count: usize) -> Option<Self> {
        if count == 0 {
            return None;
        }
        let controller = Register::new(u16::try_from(count).ok()?, ValueType::Player);
        let parameters = (0..controller.index)
            .map(|i| Register::new(i, ValueType::Object))
            .collect();
        Some(Self {
            parameters,
            arrival_region: None,
            controller,
            registers: RegisterAllocator::new(controller.index.checked_add(1)?),
            capabilities: BTreeSet::from([Capability::StateQuery]),
            operations: Vec::new(),
        })
    }

    /// Each operand denotes the immediate arrival of a particular departure.
    /// If the move fails or is replaced the dependent operation is skipped.
    pub(crate) fn from_exile(count: usize) -> Option<Self> {
        let mut stage = Self::new(count)?;
        let region = stage.registers.next(ValueType::Region);
        stage.capabilities.insert(Capability::RegionQuery);
        stage.operations.push(Operation::ResolveRegion {
            out: region,
            kind: vizier_rules::RegionKind::Exile,
            owner: None,
        });
        stage.arrival_region = Some(region);
        Some(stage)
    }

    pub(crate) fn move_to(
        &mut self,
        object_index: u16,
        destination: ZoneMoveDestination,
    ) -> Option<()> {
        let Self {
            parameters: object_parameters,
            arrival_region,
            controller,
            operations,
            registers,
            capabilities,
        } = self;
        let controller = *controller;
        let original = *object_parameters.get(usize::from(object_index))?;
        let current = stage_object(original, *arrival_region, operations, registers);
        let target = registers.next(ValueType::Target);
        let destination = object_destination_register(
            destination,
            current,
            controller,
            operations,
            registers,
            capabilities,
        )?;
        operations.extend([
            Operation::AsTarget {
                out: target,
                input: current,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: vec![target, destination, controller],
            },
        ]);
        capabilities.insert(Capability::ZoneMoveProposal);
        Some(())
    }

    pub(crate) fn assign_owner(
        &mut self,
        object_index: u16,
        owner: ResolutionObjectOwnerSpec,
        required_region: Option<vizier_rules::RegionKind>,
    ) -> Option<()> {
        let Self {
            parameters: object_parameters,
            arrival_region,
            controller,
            operations,
            registers,
            capabilities,
        } = self;
        let controller = *controller;
        let original = *object_parameters.get(usize::from(object_index))?;
        let current = stage_object(original, *arrival_region, operations, registers);
        let target = registers.next(ValueType::Target);
        operations.push(Operation::AsTarget {
            out: target,
            input: current,
        });
        let owner = match owner {
            ResolutionObjectOwnerSpec::AbilityController => controller,
            ResolutionObjectOwnerSpec::ResolutionObjectOwner(index) => {
                let owner_object = *object_parameters.get(usize::from(index))?;
                let current_owner_object =
                    stage_object(owner_object, *arrival_region, operations, registers);
                let owner = registers.next(ValueType::Player);
                operations.push(Operation::Query {
                    out: owner,
                    kind: QueryKind::ObjectOwner,
                    inputs: vec![current_owner_object],
                });
                capabilities.insert(Capability::OwnerQuery);
                owner
            }
        };
        let action = Operation::ApplyAction {
            kind: ActionKind::ChangeObjectOwner,
            inputs: vec![target, owner],
            continuation_slot: None,
            item_bound: 1,
        };
        if let Some(region) = required_region {
            capabilities.insert(Capability::RegionQuery);
            let required = registers.next(ValueType::Region);
            let condition = registers.next(ValueType::Bool);
            operations.extend([
                Operation::ResolveRegion {
                    out: required,
                    kind: region,
                    owner: None,
                },
                Operation::Query {
                    out: condition,
                    kind: QueryKind::ObjectInRegion,
                    inputs: vec![current, required],
                },
                Operation::If {
                    condition,
                    then_operations: vec![action],
                    else_operations: Vec::new(),
                },
            ]);
        } else {
            operations.push(action);
        }
        capabilities.insert(Capability::CoreAction(ActionKind::ChangeObjectOwner));
        Some(())
    }

    pub(crate) fn finish(mut self) -> Program {
        self.parameters.push(self.controller);
        self.operations.push(Operation::Return);
        resolution_program(self.parameters, self.capabilities, self.operations)
    }
}

fn stage_object(
    original: Register,
    arrival: Option<Register>,
    operations: &mut Vec<Operation>,
    registers: &mut RegisterAllocator,
) -> Register {
    let current = registers.next(ValueType::Object);
    let (kind, inputs) = if let Some(region) = arrival {
        (
            QueryKind::ImmediateSuccessorInRegion,
            vec![original, region],
        )
    } else {
        (QueryKind::CurrentObject, vec![original])
    };
    operations.push(Operation::Query {
        out: current,
        kind,
        inputs,
    });
    current
}

fn target_destination_register(
    destination: ZoneMoveDestination,
    target: Register,
    controller: Register,
    operations: &mut Vec<Operation>,
    registers: &mut RegisterAllocator,
    capabilities: &mut BTreeSet<Capability>,
) -> Option<Register> {
    destination_register(
        destination,
        controller,
        operations,
        registers,
        capabilities,
        |operations, registers, capabilities| {
            let owner = registers.next(ValueType::Player);
            operations.push(Operation::Query {
                out: owner,
                kind: QueryKind::Owner,
                inputs: vec![target],
            });
            capabilities.insert(Capability::OwnerQuery);
            owner
        },
    )
}

fn object_destination_register(
    destination: ZoneMoveDestination,
    object: Register,
    controller: Register,
    operations: &mut Vec<Operation>,
    registers: &mut RegisterAllocator,
    capabilities: &mut BTreeSet<Capability>,
) -> Option<Register> {
    destination_register(
        destination,
        controller,
        operations,
        registers,
        capabilities,
        |operations, registers, capabilities| {
            let owner = registers.next(ValueType::Player);
            operations.push(Operation::Query {
                out: owner,
                kind: QueryKind::ObjectOwner,
                inputs: vec![object],
            });
            capabilities.insert(Capability::OwnerQuery);
            owner
        },
    )
}

fn destination_register(
    destination: ZoneMoveDestination,
    controller: Register,
    operations: &mut Vec<Operation>,
    registers: &mut RegisterAllocator,
    capabilities: &mut BTreeSet<Capability>,
    owner: impl FnOnce(
        &mut Vec<Operation>,
        &mut RegisterAllocator,
        &mut BTreeSet<Capability>,
    ) -> Register,
) -> Option<Register> {
    let (kind, owner) = match destination {
        ZoneMoveDestination::OwnerHand => (
            vizier_rules::RegionKind::Hand,
            Some(owner(operations, registers, capabilities)),
        ),
        ZoneMoveDestination::OwnerRegion {
            region,
            placement: ZoneMovePlacement::Top,
        } => (region, Some(owner(operations, registers, capabilities))),
        ZoneMoveDestination::SharedRegion {
            region,
            placement: ZoneMovePlacement::Top,
        } => (region, None),
        ZoneMoveDestination::SourceControllerBattlefield => {
            (vizier_rules::RegionKind::Battlefield, None)
        }
        ZoneMoveDestination::PlayerRegion {
            region,
            player: EffectPlayer::AbilityController,
            placement: ZoneMovePlacement::Top,
        } => (region, Some(controller)),
        ZoneMoveDestination::SourceControllerBattlefieldTapped
        | ZoneMoveDestination::OwnerBattlefieldTapped
        | ZoneMoveDestination::OwnerRegion { .. }
        | ZoneMoveDestination::SharedRegion { .. }
        | ZoneMoveDestination::PlayerRegion { .. } => return None,
    };
    let region = registers.next(ValueType::Region);
    operations.push(Operation::ResolveRegion {
        out: region,
        kind,
        owner,
    });
    capabilities.insert(Capability::RegionQuery);
    Some(region)
}

fn effect_player_register(
    player: Option<EffectPlayer>,
    source: Register,
    controller: Register,
    operations: &mut Vec<Operation>,
    registers: &mut RegisterAllocator,
    capabilities: &mut BTreeSet<Capability>,
) -> Option<Register> {
    match player? {
        EffectPlayer::AbilityController => Some(controller),
        EffectPlayer::SourceOwner => {
            let owner = registers.next(ValueType::Player);
            operations.push(Operation::Query {
                out: owner,
                kind: QueryKind::Owner,
                inputs: vec![source],
            });
            capabilities.insert(Capability::OwnerQuery);
            Some(owner)
        }
        EffectPlayer::Target
        | EffectPlayer::OpponentOfAbilityController
        | EffectPlayer::TriggerEventPlayer => None,
    }
}

fn filter(
    operations: &mut Vec<Operation>,
    registers: &mut RegisterAllocator,
    selector: SelectorKind,
    inputs: Vec<Register>,
) -> Register {
    let out = registers.next(ValueType::ObjectSet);
    operations.push(Operation::Select {
        out,
        selector,
        inputs,
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

fn resolution_program(
    parameters: Vec<Register>,
    required_capabilities: BTreeSet<Capability>,
    operations: Vec<Operation>,
) -> Program {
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

struct RegisterAllocator(u16);

impl RegisterAllocator {
    const fn new(next: u16) -> Self {
        Self(next)
    }

    fn next(&mut self, value_type: ValueType) -> Register {
        let register = Register::new(self.0, value_type);
        self.0 = self
            .0
            .checked_add(1)
            .expect("bounded resolution-movement registers");
        register
    }
}

fn move_source_successor(
    spec: &crate::AbilitySpec,
    origin: vizier_rules::RegionKind,
    destination: ZoneMoveDestination,
    optional: bool,
) -> Option<Program> {
    if !optional || spec.kind != AbilityKind::Triggered {
        return None;
    }
    let ZoneMoveDestination::PlayerRegion {
        region,
        player: EffectPlayer::AbilityController,
        placement: ZoneMovePlacement::Top,
    } = destination
    else {
        return None;
    };
    Some(vizier_content_magic::source_successor_program::program(
        origin, region,
    ))
}
