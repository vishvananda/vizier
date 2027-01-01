//! Keyword actions beside other instructions, as ordinary staged instructions.
//!
//! An amass beside a read of a running total, or after a chosen set, has the
//! same need: only the cursor keeps the totals and asks a second choice. The
//! player chooses the Army as an ordinary object selection and the amass
//! action takes it (rule 701.47a).
//!
//! The bolster and manifest dread actions choose after the whole program was
//! evaluated, so the instruction cursor cannot pause on them. Each is also a
//! short run of ordinary instructions with one choice that the cursor
//! rebuilds: bolster is the creatures with the least toughness among the
//! controller's creatures, one public object choice and one counter change
//! (rule 701.39a); manifest dread is a private look at two cards, one private
//! library selection, the manifest and the move of the other card (rule
//! 701.62a). A program that is only the action, or that the engine resumes by
//! a procedure of its own, keeps it. So does a bolster beside another chosen
//! set.
//!
//! Work: one pass over the program, then at run time one scan of the
//! battlefield for each bolster and two cards for each manifest dread.

use std::cell::Cell;

use vizier_rules::{
    ActionKind, ActionSuspension, Capability, CaptureKind, CaptureSpec, IntegerComparison,
    IterationAuthority, MAXIMUM_BOUNDED_ITEMS, ObjectMeasure, ObjectNumber, ObjectPredicate,
    ObjectReduction, Operation, Program, ProgramAction, ProposalKind, RegionKind, Register,
    SELECTED_OBJECTS_CAPTURE, SelectorKind, ValueType, choice_prefix,
};

/// Give the program its staged form. `true` means that the program changed
/// and no longer chooses with a resolution object choice.
pub(super) fn stage(program: &mut Program) -> bool {
    // Some steps, as a discard of a chosen card, take their slot late.
    let free_slot = crate::compiler_program_sequence::continuation_slots(&program.operations)
        .last()
        .map_or(0, |slot| slot + 1);
    let chosen = program
        .captures
        .iter()
        .any(|capture| capture.tag == SELECTED_OBJECTS_CAPTURE);
    // Only the instruction cursor keeps the running totals and asks a second
    // choice after a chosen set.
    let cursor = chosen
        || program
            .captures
            .iter()
            .any(|capture| vizier_rules::performed_total_capture(capture.tag));
    let actions = program
        .operations
        .iter()
        .filter_map(|operation| action(operation, cursor, free_slot))
        .collect::<Vec<_>>();
    // Each manifest dread looks and chooses for itself (rule 701.62a), so
    // several of them and another chosen set fit one program.
    let dreads = actions
        .iter()
        .all(|action| matches!(action, Action::ManifestDread { .. }));
    if actions.is_empty()
        || actions.len() != 1 && !dreads
        || vizier_rules::inspect_invocations(program).actions_are_isolated
        || choice_prefix::one_effect(program)
        || vizier_content_magic::sequence_staging::bolster_after_life_gain(program).is_some()
        // An Army is chosen after the earlier set was used. A bolster keeps a
        // program with one chosen set.
        || chosen && !dreads && !matches!(actions.as_slice(), [Action::Amass { .. }])
    {
        return false;
    }
    let mut staged = program.clone();
    let mut next = Registers(next_register(program));
    let mut operations = Vec::with_capacity(staged.operations.len() + 24);
    for operation in staged.operations.drain(..) {
        match action(&operation, cursor, free_slot) {
            Some(Action::Bolster {
                player,
                amount,
                slot,
            }) => {
                operations.extend(bolster(&mut next, player, amount, slot));
                replace(
                    &mut staged.required_capabilities,
                    ActionKind::Bolster,
                    &[ActionKind::ObjectSelection],
                );
                // The least toughness is a read of the state.
                staged
                    .required_capabilities
                    .extend([Capability::CounterChangeProposal, Capability::StateQuery]);
            }
            Some(Action::ManifestDread { player, slot }) => {
                operations.extend(manifest_dread(&mut next, player, slot));
                replace(
                    &mut staged.required_capabilities,
                    ActionKind::ManifestFromInspectedLibraryTop,
                    &[
                        ActionKind::InspectLibraryTop,
                        ActionKind::BindLibrarySelection,
                        ActionKind::ManifestCards,
                    ],
                );
                staged
                    .required_capabilities
                    .insert(Capability::ZoneMoveProposal);
            }
            Some(Action::Amass {
                player,
                amount,
                subtype,
                slot,
            }) => {
                let mut register = |value_type| next.new_register(value_type);
                operations.extend(amass_parts(&mut register, player, (amount, subtype), slot).0);
                replace(
                    &mut staged.required_capabilities,
                    ActionKind::Amass,
                    &[ActionKind::Amass, ActionKind::ObjectSelection],
                );
            }
            None => operations.push(operation),
        }
    }
    staged.operations = operations;
    if !chosen {
        staged.captures.push(CaptureSpec {
            tag: SELECTED_OBJECTS_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::ObjectSet,
        });
    }
    staged.required_capabilities.extend([
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::RegionQuery,
    ]);
    // Keep the action, and its precise refusal, where this is not enough.
    if !choice_prefix::staged_sequence(&staged) {
        return false;
    }
    *program = staged;
    true
}

#[derive(Clone, Copy)]
enum Action {
    Bolster {
        player: Register,
        amount: Register,
        slot: u16,
    },
    ManifestDread {
        player: Register,
        slot: u16,
    },
    Amass {
        player: Register,
        amount: Register,
        subtype: Register,
        slot: u16,
    },
}

/// An action of the top block that has a staged form. An action without a
/// continuation slot takes a free one.
fn action(operation: &Operation, cursor: bool, free_slot: u16) -> Option<Action> {
    let Operation::ApplyAction {
        kind,
        inputs,
        continuation_slot,
        ..
    } = operation
    else {
        return None;
    };
    let slot = continuation_slot.unwrap_or(free_slot);
    if *kind == ActionKind::Bolster
        && let [player, amount] = inputs.as_slice()
    {
        return Some(Action::Bolster {
            player: *player,
            amount: *amount,
            slot,
        });
    }
    if *kind == ActionKind::Amass
        && cursor
        && let [player, amount, subtype] = inputs.as_slice()
    {
        return Some(Action::Amass {
            player: *player,
            amount: *amount,
            subtype: *subtype,
            slot,
        });
    }
    if *kind == ActionKind::ManifestFromInspectedLibraryTop
        && let [player] = inputs.as_slice()
    {
        return Some(Action::ManifestDread {
            player: *player,
            slot,
        });
    }
    None
}

fn replace(
    capabilities: &mut std::collections::BTreeSet<Capability>,
    old: ActionKind,
    new: &[ActionKind],
) {
    capabilities.remove(&Capability::CoreAction(old));
    for kind in new {
        capabilities.insert(Capability::CoreAction(*kind));
        capabilities.extend(kind.contract().required_capabilities.iter().copied());
    }
}

/// The first register index that no operation or parameter uses.
pub(super) fn next_register(program: &Program) -> u16 {
    let highest = Cell::new(0_u16);
    let see = |register: Register| {
        highest.set(highest.get().max(register.index));
        register
    };
    let mut operations = program.operations.clone();
    crate::compiler_program_remap::operations(&mut operations, &see, 0);
    for parameter in &program.parameters {
        see(*parameter);
    }
    highest.get().saturating_add(1)
}

struct Registers(u16);

impl Registers {
    fn new_register(&mut self, value_type: ValueType) -> Register {
        let register = Register::new(self.0, value_type);
        self.0 = self.0.saturating_add(1);
        register
    }
}

fn apply(kind: ActionKind, inputs: Vec<Register>, slot: u16, item_bound: u16) -> Operation {
    let waits = matches!(
        kind.invocation_suspension(inputs.len()),
        ActionSuspension::TypedContinuation | ActionSuspension::TypedContinuationWithCaptures(_)
    );
    Operation::ApplyAction {
        kind,
        inputs,
        continuation_slot: waits.then_some(slot),
        item_bound,
    }
}

fn bolster(
    registers: &mut Registers,
    player: Register,
    amount: Register,
    slot: u16,
) -> Vec<Operation> {
    let battlefield = registers.new_register(ValueType::Region);
    let permanents = registers.new_register(ValueType::ObjectSet);
    let creatures = registers.new_register(ValueType::ObjectSet);
    let least = registers.new_register(ValueType::Int);
    let tied = registers.new_register(ValueType::ObjectSet);
    let one = registers.new_register(ValueType::Int);
    let chosen = registers.new_register(ValueType::ObjectSet);
    let creature = registers.new_register(ValueType::Object);
    let target = registers.new_register(ValueType::Target);
    let counter = registers.new_register(ValueType::Int);
    vec![
        Operation::ResolveRegion {
            out: battlefield,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::Select {
            out: permanents,
            selector: SelectorKind::ObjectsInRegion,
            inputs: vec![battlefield],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::SelectMatching {
            out: creatures,
            objects: permanents,
            predicate: ObjectPredicate::All(vec![
                ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit()),
                ObjectPredicate::ControlledBy(0),
            ]),
            inputs: vec![player],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::AggregateObjects {
            out: least,
            objects: creatures,
            measure: ObjectMeasure::Number(ObjectNumber::Toughness),
            reduction: ObjectReduction::Minimum,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::SelectMatching {
            out: tied,
            objects: creatures,
            predicate: ObjectPredicate::CompareInput {
                number: ObjectNumber::Toughness,
                comparison: IntegerComparison::Equal,
                input: 0,
            },
            inputs: vec![least],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstInt { out: one, value: 1 },
        apply(
            ActionKind::ObjectSelection,
            vec![player, tied, one],
            slot,
            MAXIMUM_BOUNDED_ITEMS,
        ),
        Operation::LoadCapture {
            out: chosen,
            capture_tag: SELECTED_OBJECTS_CAPTURE,
        },
        Operation::ConstInt {
            out: counter,
            value: vizier_rules::CounterKind::PlusOnePlusOne.runtime_tag(),
        },
        Operation::ForEach {
            collection: chosen,
            item: creature,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::AsTarget {
                    out: target,
                    input: creature,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    inputs: vec![target, counter, amount],
                },
            ],
        },
    ]
}

/// The Army is chosen among the Army creatures that the player controls now.
/// With none, the action makes one and takes it.
fn amass_parts(
    registers: &mut dyn FnMut(ValueType) -> Register,
    player: Register,
    (amount, subtype): (Register, Register),
    slot: u16,
) -> (Vec<Operation>, Register, Register) {
    let battlefield = registers(ValueType::Region);
    let permanents = registers(ValueType::ObjectSet);
    let army = registers(ValueType::Subtype);
    let armies = registers(ValueType::ObjectSet);
    let one = registers(ValueType::Int);
    let chosen = registers(ValueType::ObjectSet);
    let operations = vec![
        Operation::ResolveRegion {
            out: battlefield,
            kind: RegionKind::Battlefield,
            owner: None,
        },
        Operation::Select {
            out: permanents,
            selector: SelectorKind::ObjectsInRegion,
            inputs: vec![battlefield],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstSubtype {
            out: army,
            value: "Army".to_owned(),
        },
        Operation::SelectMatching {
            out: armies,
            objects: permanents,
            predicate: controlled_army(),
            inputs: vec![player, army],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ConstInt { out: one, value: 1 },
        apply(
            ActionKind::ObjectSelection,
            vec![player, armies, one],
            slot,
            MAXIMUM_BOUNDED_ITEMS,
        ),
        Operation::LoadCapture {
            out: chosen,
            capture_tag: SELECTED_OBJECTS_CAPTURE,
        },
        apply(
            ActionKind::Amass,
            vec![player, amount, subtype, chosen],
            slot,
            1,
        ),
    ];
    (operations, armies, chosen)
}

/// An Army creature that the player in input 0 controls, for the Army subtype
/// in input 1.
pub(super) fn controlled_army() -> ObjectPredicate {
    ObjectPredicate::All(vec![
        ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit()),
        ObjectPredicate::Subtype(1),
        ObjectPredicate::ControlledBy(0),
    ])
}

/// The selection of the Army and the amass, with the registers of the Armies
/// before it and of the chosen one.
pub(super) fn amass(
    emitter: &mut super::emit::Emitter,
    player: Register,
    values: (Register, Register),
    slot: u16,
) -> (Vec<Operation>, Register, Register) {
    amass_parts(
        &mut |value_type| emitter.register(value_type),
        player,
        values,
        slot,
    )
}

/// A private selection belongs to one visit of the player loop. Use the
/// same cursor instructions as consecutive manifest dread actions so each
/// visit supplies its own actor, inspection and selected-card capture.
pub(super) fn manifest_visit(
    scope: &mut super::bindings::Scope,
    player: Register,
    participants: u16,
    selections: u16,
) {
    let emitter = &mut scope.emitter;
    let slot = emitter.continuation();
    emitter.capture(CaptureSpec {
        tag: SELECTED_OBJECTS_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    for capability in [
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::RegionQuery,
        Capability::ZoneMoveProposal,
    ] {
        emitter.require(capability);
    }
    let (operations, _, chosen) = manifest_choice(&mut |kind| emitter.register(kind), player, slot);
    for operation in operations {
        if let Operation::ApplyAction { kind, .. } = &operation {
            emitter.require(Capability::CoreAction(*kind));
            for capability in kind.contract().required_capabilities {
                emitter.require(*capability);
            }
        }
        emitter.push(operation);
    }
    for (capture_tag, value) in [(participants, player), (selections, chosen)] {
        emitter.push(Operation::Capture { capture_tag, value });
    }
}

fn manifest_choice(
    register: &mut impl FnMut(ValueType) -> Register,
    player: Register,
    slot: u16,
) -> (Vec<Operation>, Register, Register) {
    let two = register(ValueType::Int);
    let library = register(ValueType::Region);
    let looked = register(ValueType::ObjectSet);
    let one = register(ValueType::Int);
    let required = register(ValueType::Bool);
    let ordered = register(ValueType::Bool);
    let chosen = register(ValueType::ObjectSet);
    let operations = vec![
        Operation::ConstInt { out: two, value: 2 },
        apply(
            ActionKind::InspectLibraryTop,
            vec![player, player, two],
            slot,
            2,
        ),
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(player),
        },
        Operation::Select {
            out: looked,
            selector: SelectorKind::TopObjectsInRegion,
            inputs: vec![library, two],
            maximum: 2,
        },
        Operation::ConstInt { out: one, value: 1 },
        Operation::ConstBool {
            out: required,
            value: true,
        },
        Operation::ConstBool {
            out: ordered,
            value: false,
        },
        apply(
            ActionKind::BindLibrarySelection,
            vec![player, looked, one, required, ordered, player],
            slot,
            1,
        ),
        Operation::LoadCapture {
            out: chosen,
            capture_tag: SELECTED_OBJECTS_CAPTURE,
        },
    ];
    (operations, looked, chosen)
}

fn manifest_dread(registers: &mut Registers, player: Register, slot: u16) -> Vec<Operation> {
    let (mut operations, looked, chosen) =
        manifest_choice(&mut |kind| registers.new_register(kind), player, slot);
    let rest = registers.new_register(ValueType::ObjectSet);
    let graveyard = registers.new_register(ValueType::Region);
    let card = registers.new_register(ValueType::Object);
    let target = registers.new_register(ValueType::Target);
    operations.extend([
        // The other card is known before the chosen one leaves the library.
        Operation::SelectMatching {
            out: rest,
            objects: looked,
            predicate: ObjectPredicate::Not(Box::new(ObjectPredicate::InSet { input: 0 })),
            inputs: vec![chosen],
            maximum: 2,
        },
        apply(ActionKind::ManifestCards, vec![chosen, player], slot, 2),
        Operation::ResolveRegion {
            out: graveyard,
            kind: RegionKind::Graveyard,
            owner: Some(player),
        },
        Operation::ForEach {
            collection: rest,
            item: card,
            maximum: 2,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::AsTarget {
                    out: target,
                    input: card,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    inputs: vec![target, graveyard, player],
                },
            ],
        },
    ]);
    operations
}
