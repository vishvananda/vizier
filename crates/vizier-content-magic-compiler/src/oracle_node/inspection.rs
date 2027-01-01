//! Public and private choices over a bounded library observation. A successful move
//! changes the card's identity (rule 400.7). A prevented move leaves it
//! in the observed set for the subsequent order or move (rule 608.2c).
use oracle_ir_grammar::model::ir;
use vizier_content_magic::{
    bound_inspection_filter::InspectionFilter,
    bound_library_inspection::{ComputedWindow, InspectedSelection, InspectionDomain},
    bound_library_move::Destination,
};
use vizier_rules::{
    ActionKind, Capability, Operation, RegionKind, Register, SelectorKind, ValueType,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::library_counts::{self, TopCount};
use super::{inspection_filter, objects, players, search};
#[path = "inspection_placement.rs"]
mod placement;
#[path = "inspection_receipts.rs"]
mod receipts;
#[path = "inspection_revealed.rs"]
mod revealed;

/// A private observation remains live until the next instruction. The
/// body sequencer owns its lifetime; a zone-changing or branching instruction
/// invalidates it before another consumer can use it.
#[derive(Clone, Copy, Debug)]
pub(super) struct LibraryObservation {
    result: u32,
    owner: ObservedOwner,
    region: Register,
    count: Register,
    maximum: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ObservedOwner {
    Controller,
    Target,
}

fn observed_owner(owner: &ir::PlayerRef) -> Option<ObservedOwner> {
    if matches!(owner, ir::PlayerRef::AbilityController) {
        Some(ObservedOwner::Controller)
    } else if matches!(owner, ir::PlayerRef::Target { slot, index: 0 } if slot.0 == 0) {
        Some(ObservedOwner::Target)
    } else {
        None
    }
}

/// Emit the observation once and retain the exact library, size and bound.
/// The window continuation accepts an initial observation only.
pub(super) fn observe_library(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    viewer: &ir::PlayerRef,
    objects: &ir::ObjectSet,
    result: u32,
) -> Lowered<LibraryObservation> {
    if result == u32::MAX || !matches!(viewer, ir::PlayerRef::AbilityController) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("bound private library observation"),
        ));
    }
    if !scope.emitter.reading_initial_state()
        || matches!(scope.resolution, Resolution::Other)
        || (scope.resolution == Resolution::Triggered && !scope.source_entry)
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("private library look after the initial state"),
        ));
    }
    let (owner, top) = library_counts::split(lowering, objects)?;
    let owner_kind = observed_owner(owner).ok_or_else(|| {
        lowering.refuse(
            "PlayerRef",
            owner,
            NodeCapability::Slot("observed library owner"),
        )
    })?;
    if (owner_kind == ObservedOwner::Target && !scope.bindings.single_player_target())
        || (owner_kind == ObservedOwner::Controller && scope.bindings.announces())
    {
        return Err(lowering.refuse(
            "PlayerRef",
            owner,
            NodeCapability::Binding("observed library owner"),
        ));
    }
    // Allocate the target parameter before the controller, as required by
    // the fixed-window continuation's frame and recipient representation.
    let player = players::lower_player(lowering, scope, owner)?;
    let viewer = scope.controller();
    let region = super::movement::resolve_region(scope, RegionKind::Library, Some(player));
    let count = match top {
        TopCount::Fixed(count) => scope.emitter.constant(i64::from(count)),
        TopCount::Computed(expr) => {
            let window = library_counts::window(lowering, scope, region, expr)?;
            let count = scope.emitter.register(ValueType::Int);
            scope.emitter.push(Operation::CheckedSubtract {
                out: count,
                left: window.requested,
                right: window.excess,
            });
            count
        }
    };
    let maximum = top.bound();
    super::operation::apply(
        scope,
        ActionKind::InspectLibraryTop,
        vec![viewer, player, count],
        maximum,
    );
    Ok(LibraryObservation {
        result,
        owner: owner_kind,
        region,
        count,
        maximum,
    })
}

/// Reorder only the same still-live observed window in its original library.
/// The fixed-window action makes the controller's choice private and retains
/// the window across its continuation.
pub(super) fn reorder_library(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    binding: Option<LibraryObservation>,
) -> Lowered<()> {
    let ir::Operation::ReorderLibrary {
        chooser,
        library_owner,
        objects,
        end,
        order,
    } = operation
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("library reorder"),
        ));
    };
    let binding = binding.ok_or_else(|| {
        lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Binding("live library observation"),
        )
    })?;
    if !reorder_operands(&binding, chooser, library_owner, objects, end, order) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("observed library top order"),
        ));
    }
    let chooser = scope.controller();
    super::operation::apply(
        scope,
        ActionKind::ReorderRegionTop,
        vec![chooser, binding.region, binding.count],
        binding.maximum,
    );
    scope.inspected_library = true;
    scope.reorder_observed = true;
    Ok(())
}

fn reorder_operands(
    binding: &LibraryObservation,
    chooser: &ir::PlayerRef,
    owner: &ir::PlayerRef,
    objects: &ir::ObjectSet,
    end: &ir::SequenceEnd,
    order: &ir::CardOrder,
) -> bool {
    matches!(chooser, ir::PlayerRef::AbilityController)
        && observed_owner(owner) == Some(binding.owner)
        && matches!(end, ir::SequenceEnd::Top)
        && matches!(order, ir::CardOrder::Chosen)
        && matches!(objects, ir::ObjectSet::InZone { zone: ir::EventZone::Library, objects } if matches!(objects.as_ref(), ir::ObjectSet::Observed(id) if id.0 == binding.result))
}

/// Leave independent inspections and unrelated sequences to the ordinary
/// instruction owners. A bound inspection resumes only as a whole program.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    program: &ir::Program,
) -> Option<Lowered<()>> {
    if scope.object_choice.is_some()
        || scope.inspected_library
        || scope.instruction_library.is_some()
        || !scope.selections.is_empty()
    {
        return None;
    }
    if scope.resolution == Resolution::Spell
        && !scope.bindings.announces()
        && let Some(effect) = receipts::program(&program.instructions)
    {
        // The entry action grants hexproof to the new incarnation. Include
        // that keyword in a self-contained catalog, including dungeon rooms.
        if effect
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::RevealCreatureWithCountersAndHexproof,
            ))
        {
            scope.keywords.push(crate::GrantedKeyword::Hexproof);
        }
        scope.controller();
        return Some(if scope.emitter.emit_sole_program(effect) {
            Ok(())
        } else {
            Err(lowering.refuse("Program", program, NodeCapability::Engine("library choice")))
        });
    }
    if let Some(result) = lower_public_split(lowering, scope, program) {
        return Some(result);
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::LookAt {
                    player: ir::PlayerRef::AbilityController,
                    objects,
                },
            result,
        },
        tail @ ..,
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    if tail.is_empty()
        || !matches!(objects, ir::ObjectSet::Take { .. })
        || (scope.resolution == Resolution::Other && !scope.spell_mode)
    {
        return None;
    }
    // The fixed-window continuation owns adjacent instructions. The
    // observation cannot survive a branch, a move or another observation.
    if let [
        ir::Instruction::Effect {
            operation: reorder @ ir::Operation::ReorderLibrary { .. },
            result: consumed,
        },
    ] = tail
    {
        let ir::Instruction::Effect {
            operation: look, ..
        } = &program.instructions[0]
        else {
            unreachable!()
        };
        if result.0 == consumed.0 {
            return Some(Err(lowering.refuse(
                "Operation",
                reorder,
                NodeCapability::Binding("unique observation result"),
            )));
        }
        return Some(
            observe_library(
                lowering,
                scope,
                look,
                &ir::PlayerRef::AbilityController,
                objects,
                result.0,
            )
            .and_then(|observed| reorder_library(lowering, scope, reorder, Some(observed))),
        );
    }
    let (owner, top) = match library_counts::split(lowering, objects) {
        Ok(pair) => pair,
        Err(error) => return Some(Err(error)),
    };
    let maximum = top.bound();
    let targeted = matches!(owner, ir::PlayerRef::Target { slot, index: 0 } if slot.0 == 0)
        && scope.bindings.single_player_target();
    if !targeted
        && (!matches!(owner, ir::PlayerRef::AbilityController) || scope.bindings.announces())
    {
        return None;
    }
    if !targeted
        && maximum == 1
        && let Some(result) = placement::lower(lowering, scope, program, tail)
    {
        return Some(result);
    }
    if targeted
        && matches!(top, TopCount::Fixed(_))
        && scope.resolution == Resolution::Spell
        && let Some(order) = library_order(result, tail)
    {
        return Some(order.emit(lowering, scope, owner, maximum));
    }
    let mut plan = if let [
        ir::Instruction::Optional {
            body,
            decider: ir::PlayerRef::AbilityController,
        },
    ] = tail
    {
        let [step] = body.instructions.as_slice() else {
            return None;
        };
        let (selected, destination, _) = movement(step)?;
        if maximum != 1 || matches!(destination, Destination::Battlefield { .. }) {
            return None;
        }
        // With no intervening instruction, a repeated top expression reads
        // the same object. Bind it before the decision, never after it.
        if !observed(selected, result) {
            let (again, count) = match objects::library_prefix(lowering, selected) {
                Ok(pair) => pair,
                Err(error) => return Some(Err(error)),
            };
            let same_owner = if targeted {
                matches!(again, ir::PlayerRef::Target { slot, index: 0 } if slot.0 == 0)
            } else {
                matches!(again, ir::PlayerRef::AbilityController)
            };
            if count != 1 || !same_owner {
                return None;
            }
        }
        Plan {
            selection: InspectedSelection {
                inspected_count: 1,
                computed: None,
                maximum: 1,
                require_count: false,
                filter: InspectionFilter::default(),
                battlefield_eligibility: false,
            },
            reveal: false,
            destination,
            remainder: None,
            hand: None,
        }
    } else {
        if targeted {
            return None;
        }
        let combined = scope.spell_mode && lowering.combined_spell_modes;
        match choose(result, top, tail, combined)? {
            Choice::Move(plan) => *plan,
            Choice::Revealed(bound) => {
                if scope.resolution != Resolution::Spell {
                    return None;
                }
                return Some(bound.emit(lowering, scope, program));
            }
            // The bound of a computed window excludes this arm.
            Choice::Plot if scope.resolution == Resolution::Spell && maximum <= 32 => {
                let viewer = scope.controller();
                let count = scope.emitter.constant(i64::from(maximum));
                super::operation::apply(
                    scope,
                    ActionKind::PlotLibraryTop,
                    vec![viewer, count],
                    maximum,
                );
                return Some(Ok(()));
            }
            Choice::Plot => return None,
        }
    };
    // A spell mode owns its own program and the continuation for its
    // inspected set. Triggers restore that set only on source entry.
    // The one-card procedure chooses before the program runs, which no event
    // body can.
    if lowering.event_body {
        plan.hand = None;
    }
    if plan.hand.is_none() && scope.resolution == Resolution::Triggered && !scope.source_entry {
        return None;
    }
    let owner = match players::lower_player(lowering, scope, owner) {
        Ok(owner) => owner,
        Err(error) => return Some(Err(error)),
    };
    if targeted && !scope.emitter.library_player_target(owner) {
        return None;
    }
    if let TopCount::Computed(expr) = top {
        match computed_window(lowering, scope, owner, expr) {
            Ok(window) => plan.selection.computed = Some(window),
            Err(error) => return Some(Err(error)),
        }
    }
    // The one-card procedure owns its own ordering prompt and identity
    // epochs. Only the other inspections stage an object-list decision.
    if let Some(predicate) = plan.hand {
        use vizier_content_magic::inspected_library_hand::{self, Remainder as Rest};
        let rest = match plan.remainder? {
            Remainder::Graveyard => Rest::Graveyard(()),
            Remainder::Order {
                bottom: true,
                random,
            } => Rest::bottom(!random),
            Remainder::Exile | Remainder::Order { bottom: false, .. } => return None,
        };
        let effect =
            inspected_library_hand::program(maximum, rest, vizier_rules::ProgramKind::Resolution);
        if !scope.emitter.emit_sole_program(effect) {
            return Some(Err(lowering.refuse(
                "Program",
                program,
                NodeCapability::Engine("single inspected choice"),
            )));
        }
        scope.object_choice = Some(crate::ResolutionObjectChoiceSpec {
            predicate,
            source_player: crate::TriggerPlayer::AbilityController,
            chooser: crate::TriggerPlayer::AbilityController,
            minimum: u16::from(plan.selection.require_count),
            maximum: 1,
            reveal: plan.reveal,
        });
        return Some(Ok(()));
    }
    Some(emit(scope, owner, &plan).ok_or_else(|| {
        lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("inspected library choice"),
        )
    }))
}

/// Read the size of the window before the observation (rule 608.2h).
fn computed_window(
    lowering: &mut Lowering,
    scope: &mut Scope,
    owner: Register,
    expr: &ir::Expr,
) -> Lowered<ComputedWindow> {
    let library = super::movement::resolve_region(scope, RegionKind::Library, Some(owner));
    let window = library_counts::window(lowering, scope, library, expr)?;
    // The inspection follows the reads that give its size.
    scope.emitter.begin_body();
    Ok(window)
}

/// The controller keeps the same inspected library through the optional
/// shuffle, including a preceding ordering decision and a later draw.
struct LibraryOrder<'a> {
    reorder: bool,
    schedule: Option<&'a ir::Operation>,
}

fn lower_public_split(
    lowering: &mut Lowering,
    scope: &mut Scope,
    program: &ir::Program,
) -> Option<Lowered<()>> {
    if let [
        ir::Instruction::Effect {
            operation: ir::Operation::Reveal { objects },
            result,
        },
        rest @ ..,
    ] = program.instructions.as_slice()
        && let Some(opponent_separates) = public_split(result, rest)
    {
        let kind = match scope.resolution {
            Resolution::Spell => vizier_rules::ProgramKind::Resolution,
            Resolution::Triggered if scope.source_entry => {
                vizier_rules::ProgramKind::TriggerResolution
            }
            Resolution::Activated | Resolution::Other | Resolution::Triggered => return None,
        };
        if scope.bindings.announces() {
            return None;
        }
        let (owner, count) = match objects::library_prefix(lowering, objects) {
            Ok(pair) => pair,
            Err(error) => return Some(Err(error)),
        };
        if !matches!(owner, ir::PlayerRef::AbilityController)
            || count > vizier_rules::library_pile_action::MAX_CARDS
        {
            return None;
        }
        scope.controller();
        let effect =
            vizier_content_magic::public_library_piles::program(kind, count, opponent_separates);
        return Some(if scope.emitter.emit_sole_program(effect) {
            Ok(())
        } else {
            Err(lowering.refuse(
                "Program",
                program,
                NodeCapability::Engine("public library piles"),
            ))
        });
    }
    None
}

fn library_order<'a>(
    observation: &ir::ResultId,
    steps: &'a [ir::Instruction],
) -> Option<LibraryOrder<'a>> {
    let target = |player: &ir::PlayerRef| matches!(player, ir::PlayerRef::Target { slot, index: 0 } if slot.0 == 0);
    let (reorder, steps) = if let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::ReorderLibrary {
                    chooser: ir::PlayerRef::AbilityController,
                    library_owner,
                    objects,
                    end: ir::SequenceEnd::Top,
                    order: ir::CardOrder::Chosen,
                },
            ..
        },
        tail @ ..,
    ] = steps
    {
        if !target(library_owner) || !observed(objects, observation) {
            return None;
        }
        (true, tail)
    } else {
        (false, steps)
    };
    let [
        ir::Instruction::Optional {
            decider: ir::PlayerRef::AbilityController,
            body,
        },
        tail @ ..,
    ] = steps
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Shuffle {
                    players: ir::PlayerSet::One(owner),
                    excluding: None,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !target(owner) {
        return None;
    }
    let schedule = match tail {
        [] => None,
        [ir::Instruction::Effect { operation, .. }]
            if super::delayed::next_upkeep_draw(operation) =>
        {
            Some(operation)
        }
        _ => return None,
    };
    Some(LibraryOrder { reorder, schedule })
}

impl LibraryOrder<'_> {
    fn emit(
        self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        owner: &ir::PlayerRef,
        maximum: u16,
    ) -> Lowered<()> {
        let player = players::lower_player(lowering, scope, owner)?;
        let viewer = scope.controller();
        let region = self.reorder.then(|| {
            super::movement::resolve_region(scope, vizier_rules::RegionKind::Library, Some(player))
        });
        let count = scope.emitter.constant(i64::from(maximum));
        super::operation::apply(
            scope,
            ActionKind::InspectLibraryTop,
            vec![viewer, player, count],
            maximum,
        );
        if let Some(region) = region {
            super::operation::apply(
                scope,
                ActionKind::ReorderRegionTop,
                vec![viewer, region, count],
                maximum,
            );
        }
        super::operation::apply(
            scope,
            ActionKind::MayShuffleLibrary,
            vec![viewer, player],
            1,
        );
        if let Some(operation @ ir::Operation::CreateDelayedTrigger { body, .. }) = self.schedule {
            super::delayed::lower(lowering, scope, operation, body)?;
        }
        scope.inspected_library = true;
        Ok(())
    }
}

enum Choice<'a> {
    Plot,
    Revealed(Box<revealed::Bound<'a>>),
    Move(Box<Plan>),
}

struct Plan {
    selection: InspectedSelection,
    hand: Option<crate::TargetSpecPredicate>,
    reveal: bool,
    destination: Destination,
    remainder: Option<Remainder>,
}

#[derive(Clone, Copy)]
enum Remainder {
    Order { bottom: bool, random: bool },
    Graveyard,
    Exile,
}

fn observed(set: &ir::ObjectSet, id: &ir::ResultId) -> bool {
    let set = if let ir::ObjectSet::InZone {
        zone: ir::EventZone::Library,
        objects,
    } = set
    {
        objects.as_ref()
    } else {
        set
    };
    id.0 != u32::MAX && matches!(set, ir::ObjectSet::Observed(found) if found.0 == id.0)
}

fn movement(instruction: &ir::Instruction) -> Option<(&ir::ObjectSet, Destination, &ir::ResultId)> {
    let ir::Instruction::Effect {
        operation:
            ir::Operation::Move {
                objects,
                destination,
                qualifiers,
            },
        result,
    } = instruction
    else {
        return None;
    };
    qualifiers
        .is_empty()
        .then_some((objects, search::selected_destination(destination)?, result))
}

/// The separator partitions a revealed window. Only the pile selected by
/// the other player goes to hand. The remaining cards must still be in
/// the same library when the second move takes place.
fn public_split(observation: &ir::ResultId, steps: &[ir::Instruction]) -> Option<bool> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::SeparatePiles {
                    objects,
                    separator,
                    chooser,
                    visibility: None,
                },
            result: choice,
        },
        take,
        rest,
    ] = steps
    else {
        return None;
    };
    if !matches!(
        objects,
        ir::ObjectSet::InZone {
            zone: ir::EventZone::Library,
            ..
        }
    ) || !observed(objects, observation)
        || choice.0 == observation.0
        || choice.0 == u32::MAX
    {
        return None;
    }
    let (Destination::OwnersHand, Remainder::Graveyard) =
        selected_moves(observation, choice, take, rest)?
    else {
        return None;
    };
    players::controller_and_opponent(separator, chooser)
}

fn selected_moves(
    observation: &ir::ResultId,
    choice: &ir::ResultId,
    take: &ir::Instruction,
    rest: &ir::Instruction,
) -> Option<(Destination, Remainder)> {
    let (cards, destination, moved) = movement(take)?;
    if !matches!(cards, ir::ObjectSet::Selected(id) if id.0 == choice.0)
        || moved.0 == choice.0
        || moved.0 == observation.0
    {
        return None;
    }
    Some((destination, remainder(rest, observation, moved)?))
}

/// Each use names its producer. The chosen set, the actual transitions
/// and the window from which the choice was made are separate bindings.
fn choose<'a>(
    observation: &ir::ResultId,
    top: TopCount,
    steps: &'a [ir::Instruction],
    combined: bool,
) -> Option<Choice<'a>> {
    let inspected_count = top.bound();
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::ChooseObjects {
                    player: ir::PlayerRef::AbilityController,
                    objects,
                    count,
                    constraints,
                },
            result: chosen,
        },
        tail @ ..,
    ] = steps
    else {
        return None;
    };
    if chosen.0 == observation.0 || chosen.0 == u32::MAX {
        return None;
    }
    let (cards, quality) = if let ir::ObjectSet::Matching { objects, filter } = objects {
        (objects.as_ref(), filter)
    } else {
        (objects, &ir::ObjectFilter::Any)
    };
    if !observed(cards, observation) {
        return None;
    }
    let (revealed, tail) = match tail {
        [
            ir::Instruction::Effect {
                operation:
                    ir::Operation::Reveal {
                        objects: ir::ObjectSet::Selected(selected),
                    },
                result,
            },
            rest @ ..,
        ] if selected.0 == chosen.0 => (Some(result), rest),
        rest => (None, rest),
    };
    if let (TopCount::Fixed(window), Some(shown), ir::Count::UpTo(limit)) = (top, revealed, count)
        && let Some(bound) = revealed::bind(
            [observation.0, chosen.0, shown.0],
            window,
            quality,
            limit,
            constraints,
            tail,
        )
    {
        return Some(Choice::Revealed(Box::new(bound)));
    }
    let reveal = revealed.is_some();
    let (maximum, require_count) = if let ir::Count::AsManyAsCan(ir::Expr::Constant(n)) = count {
        (u16::try_from(*n).ok()?, true)
    } else if let ir::Count::UpTo(ir::Expr::Constant(n)) = count {
        (u16::try_from(*n).ok()?, false)
    } else if matches!(count, ir::Count::AnyNumber) {
        (inspected_count, false)
    } else {
        return None;
    };
    if !(1..=inspected_count).contains(&maximum) {
        return None;
    }
    if let [selected, permission, remaining] = tail {
        let [ir::SelectionConstraint::CanMoveTo { destination }] = constraints.as_slice() else {
            return None;
        };
        let ir::ObjectFilter::Not(excluded) = quality else {
            return None;
        };
        if !reveal
            && !require_count
            && maximum == 1
            && matches!(
                excluded.as_ref(),
                ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Land)
            )
            && search::selected_destination(destination)? == Destination::Exile
            && placement::plots_selected(observation, chosen, selected, permission, remaining)?
        {
            return Some(Choice::Plot);
        }
        return None;
    }
    let [selected, remaining] = tail else {
        return None;
    };
    let (destination, remainder) = selected_moves(observation, chosen, selected, remaining)?;
    if maximum > 1 && destination == Destination::OwnersGraveyard {
        return None;
    }
    let battlefield = matches!(destination, Destination::Battlefield { .. });
    let battlefield_eligibility = match constraints.as_slice() {
        [] => false,
        [
            ir::SelectionConstraint::CanMoveTo {
                destination: eligible,
            },
        ] if search::selected_destination(eligible)? == destination => battlefield,
        _ => return None,
    };
    // A combined mode must wait on its own instruction cursor. Emit the
    // complete observation, selection and order there, including its filter.
    let hand = if !combined
        && matches!(top, TopCount::Fixed(_))
        && maximum == 1
        && !constraints.is_empty()
        && destination == Destination::OwnersHand
        && matches!(
            remainder,
            Remainder::Graveyard | Remainder::Order { bottom: true, .. }
        ) {
        inspection_filter::hand_predicate(quality)
    } else {
        None
    };
    let filter = if hand.is_some() {
        InspectionFilter::default()
    } else {
        inspection_filter::selection_filter(quality)?
    };
    if battlefield && !filter.requires_permanent_type() {
        return None;
    }
    Some(Choice::Move(Box::new(Plan {
        hand,
        selection: InspectedSelection {
            inspected_count,
            computed: None,
            maximum,
            require_count,
            filter,
            battlefield_eligibility,
        },
        reveal,
        destination,
        remainder: Some(remainder),
    })))
}

fn remainder(
    step: &ir::Instruction,
    observed: &ir::ResultId,
    moved: &ir::ResultId,
) -> Option<Remainder> {
    let (cards, effect) = if let ir::Instruction::Effect {
        operation:
            ir::Operation::ReorderLibrary {
                chooser: ir::PlayerRef::AbilityController,
                library_owner: ir::PlayerRef::AbilityController,
                objects,
                end,
                order,
            },
        ..
    } = step
    {
        let random = match order {
            ir::CardOrder::Random => true,
            ir::CardOrder::Chosen => false,
            ir::CardOrder::Preserve => return None,
        };
        (
            objects,
            Remainder::Order {
                bottom: matches!(end, ir::SequenceEnd::Bottom),
                random,
            },
        )
    } else {
        let (objects, destination, _) = movement(step)?;
        let effect = if destination == Destination::OwnersGraveyard {
            Remainder::Graveyard
        } else if destination == Destination::Exile {
            Remainder::Exile
        } else {
            return None;
        };
        (objects, effect)
    };
    let ir::ObjectSet::InZone {
        objects,
        zone: ir::EventZone::Library,
    } = cards
    else {
        return None;
    };
    live_remainder(objects, observed, moved).then_some(effect)
}

fn live_remainder(objects: &ir::ObjectSet, observed: &ir::ResultId, moved: &ir::ResultId) -> bool {
    if let ir::ObjectSet::Difference { objects, excluding } = objects {
        let excluded = if let ir::ObjectSet::Union(parts) = excluding.as_ref()
            && let [one] = parts.as_slice()
        {
            one
        } else {
            excluding.as_ref()
        };
        matches!(excluded, ir::ObjectSet::Transition { result, phase: ir::ObjectPhase::Before } if result.0 == moved.0)
            && matches!(objects.as_ref(), ir::ObjectSet::Observed(id) if id.0 == observed.0)
    } else {
        matches!(objects, ir::ObjectSet::Observed(id) if id.0 == observed.0)
    }
}

fn emit(scope: &mut Scope, owner: Register, plan: &Plan) -> Option<()> {
    let viewer = scope.controller();
    let selected = scope.emitter.register(ValueType::ObjectSet);
    let viewers = scope.emitter.register(ValueType::PlayerSet);
    let domain = plan.remainder.as_ref().map(|_| InspectionDomain {
        region: scope.emitter.register(ValueType::Region),
        objects: scope.emitter.register(ValueType::ObjectSet),
    });
    if plan.reveal {
        search::emit_reveal(scope, selected, viewers);
    }
    search::emit_move(scope, selected, plan.selection.maximum, plan.destination);
    if let (Some(domain), Some(remainder)) = (domain, plan.remainder) {
        emit_remainder(scope, domain, plan.selection.inspected_count, remainder)?;
    }
    if scope.emitter.continuation() != 0 {
        return None;
    }
    let first = scope.emitter.register(ValueType::Region).index;
    let prefix = plan
        .selection
        .prefix(viewer, owner, selected, first, domain)?;
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::InspectLibraryTop));
    search::emit_selection(scope, prefix);
    scope.inspected_library = true;
    Some(())
}

fn emit_remainder(
    scope: &mut Scope,
    domain: InspectionDomain,
    maximum: u16,
    remainder: Remainder,
) -> Option<()> {
    let player = scope.controller();
    let mut objects = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::Select {
        out: objects,
        selector: SelectorKind::ObjectsInSetInRegion,
        inputs: vec![domain.objects, domain.region],
        maximum,
    });
    // Even one selected card can fail to move. The remainder can be as
    // large as the whole observation. Keep the ordering choice independent.
    if !matches!(
        remainder,
        Remainder::Exile | Remainder::Order { random: true, .. }
    ) {
        let ordered = scope.emitter.register(ValueType::ObjectSet);
        let first = scope.emitter.register(ValueType::Int).index;
        scope.emitter.register(ValueType::Bool);
        scope.emitter.register(ValueType::Bool);
        for op in vizier_content_magic::bound_library_remainder::order(
            player, objects, ordered, maximum, first,
        )? {
            scope.emitter.push(op);
        }
        objects = ordered;
    }
    match remainder {
        Remainder::Exile => {
            search::emit_move(scope, objects, maximum, Destination::Exile);
        }
        Remainder::Graveyard => {
            search::emit_move(scope, objects, maximum, Destination::OwnersGraveyard);
        }
        Remainder::Order { bottom, random } => {
            let edge = scope.emitter.register(ValueType::Bool);
            scope.emitter.push(Operation::ConstBool {
                out: edge,
                value: bottom,
            });
            let mut inputs = vec![player, objects, edge];
            if random {
                let mode = scope.emitter.register(ValueType::Bool);
                scope.emitter.push(Operation::ConstBool {
                    out: mode,
                    value: true,
                });
                inputs.push(mode);
            }
            super::operation::apply(scope, ActionKind::ReorderLibraryObjects, inputs, maximum);
        }
    }
    Some(())
}

#[test]
fn remainder_subtracts_only_before_objects_from_the_bound_move() {
    use ir::{ObjectPhase, ObjectSet, ResultId};
    let order = |window, transition, phase, zone| ir::Instruction::Effect {
        result: ResultId(3),
        operation: ir::Operation::ReorderLibrary {
            chooser: ir::PlayerRef::AbilityController,
            library_owner: ir::PlayerRef::AbilityController,
            end: ir::SequenceEnd::Bottom,
            objects: ObjectSet::InZone {
                zone,
                objects: Box::new(ObjectSet::Difference {
                    objects: Box::new(ObjectSet::Observed(ResultId(window))),
                    excluding: Box::new(ObjectSet::Union(vec![ObjectSet::Transition {
                        result: ResultId(transition),
                        phase,
                    }])),
                }),
            },
            order: ir::CardOrder::Chosen,
        },
    };
    let bound = |instruction| remainder(&instruction, &ResultId(0), &ResultId(2)).is_some();
    assert!(bound(order(
        0,
        2,
        ObjectPhase::Before,
        ir::EventZone::Library
    )));
    assert!(!bound(order(
        1,
        2,
        ObjectPhase::Before,
        ir::EventZone::Library
    )));
    assert!(!bound(order(
        0,
        1,
        ObjectPhase::Before,
        ir::EventZone::Library
    )));
    assert!(!bound(order(
        0,
        2,
        ObjectPhase::After,
        ir::EventZone::Library
    )));
    assert!(!bound(order(
        0,
        2,
        ObjectPhase::Before,
        ir::EventZone::Graveyard
    )));
}

#[cfg(test)]
mod tests {
    use crate::oracle_node::{CompilePath, tests::probe_source};

    fn check_choice(kind: &str, text: &str, index: Option<usize>) {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let mut source = probe_source(kind, text);
        if kind == "Creature" {
            source.power = Some("1".into());
            source.toughness = Some("1".into());
        }
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&source)
        );
        let node = card.unwrap();
        let catalog = |card| {
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
            catalog
        };
        let current = catalog(node);
        let ability = &current.abilities[0];
        if let Some(index) = index {
            assert!(ability.resolution_object_choice.is_none());
            assert!(ability.targets.is_empty());
            let modes = &ability.mode_choice.as_ref().unwrap().modes;
            for (i, mode) in modes.iter().enumerate() {
                assert_eq!(mode.resolution_object_choice.is_some(), i == index);
            }
        } else {
            assert!(ability.resolution_object_choice.is_some());
        }
    }

    #[test]
    fn attack_and_death_bind_the_controllers_private_choice() {
        check_choice(
            "Creature",
            "Whenever this creature attacks, look at the top six cards of your library. You may reveal a Dragon card from among them and put it into your hand. Put the rest on the bottom of your library in a random order.",
            None,
        );
        check_choice(
            "Creature",
            "When this creature dies, look at the top two cards of your library. Put one of them into your hand and the other into your graveyard.",
            None,
        );
    }

    #[test]
    fn inspection_after_damage_reads_the_controllers_library() {
        let mut source = probe_source(
            "Creature",
            "Whenever this creature deals combat damage to a player, look at the top three cards of your library. Put one of them into your hand and the rest on the bottom of your library in any order.",
        );
        source.power = Some("1".into());
        source.toughness = Some("1".into());
        let rules = crate::default_ruleset().unwrap();
        let (path, card) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node);
        let card = card.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let ability = &catalog.abilities[0];
        assert!(ability.resolution_object_choice.is_some());
        let program = catalog
            .program(ability.programs.resolution.unwrap())
            .unwrap();
        assert_eq!(
            vizier_content_magic::trigger_controller_parameter(program),
            program.parameters.first().copied()
        );
        assert_eq!(
            vizier_content_magic::inspected_library_hand::decode(program),
            Some((
                3,
                vizier_content_magic::inspected_library_hand::Remainder::ChosenBottom
            ))
        );
    }

    #[test]
    fn combined_inspection_binds_a_local_choice_and_the_live_remainder() {
        use vizier_content_magic::bound_library_remainder::{self, OrderedDestination};

        let text = "Choose one or both —\n• You gain 2 life.\n• Look at the top four cards of your library. Put one of them into your hand and the rest into your graveyard.";
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, card) = compiler.compile_with_path(&probe_source("Instant", text), &rules);
        assert_eq!(path, CompilePath::Node);
        let card = card.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let body = &catalog.abilities[0];
        let modes = body.mode_choice.as_ref().unwrap();
        assert_eq!((modes.minimum, modes.maximum), (1, 2));
        assert!(body.resolution_object_choice.is_none());
        let [life, inspection] = modes.modes.as_slice() else {
            panic!("expected two modes");
        };
        assert!(inspection.resolution_object_choice.is_none());
        let life = catalog.program(life.program).unwrap();
        let inspect = catalog.program(inspection.program).unwrap();
        assert!(bound_library_remainder::private_hand_window(life).is_none());
        let window = bound_library_remainder::private_hand_window(inspect).unwrap();
        assert_eq!(window.inspected_count, 4);
        assert!(window.require_count);
        assert_eq!(
            bound_library_remainder::decode(inspect)
                .unwrap()
                .destination,
            OrderedDestination::Graveyard
        );
    }

    #[test]
    fn combined_modes_cannot_share_two_library_observations() {
        let text = "Choose one or both —\n• Look at the top three cards of your library. Put one of them into your hand and the rest into your graveyard.\n• Look at the top four cards of your library. Put one of them into your hand and the rest into your graveyard.";
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = probe_source("Sorcery", text);
        assert!(compiler.compile(&source, &rules).is_err());
    }

    #[test]
    fn only_the_selected_mode_supplies_the_inspection_choice() {
        check_choice(
            "Instant",
            "Choose one —\n• Look at the top four cards of your library. Put one of them into your hand and the rest into your graveyard.\n• Counter target spell unless its controller pays {4}.",
            Some(0),
        );
        check_choice(
            "Instant",
            "Choose one —\n• Counter target spell unless its controller pays {3}.\n• Look at the top four cards of your library. Put one of them into your hand and the rest on the bottom of your library in any order.",
            Some(1),
        );
    }
}

#[cfg(test)]
mod decisions {
    use crate::oracle_node::{CompilePath, tests::probe_source};

    fn compile(kind: &str, text: &str) -> crate::CompiledCard {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = probe_source(kind, text);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&source).unwrap()
        );
        let card = result.unwrap();
        let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card.clone()], &rules).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
        card
    }

    #[test]
    fn fixed_observation_reorders_across_frames() {
        use crate::{AbilityZone, TriggerEventKind, TriggerSubject};
        for (kind, text, count, targeted, trigger) in [
            (
                "Sorcery",
                "Look at the top five cards of your library, then put them back in any order.",
                5,
                false,
                false,
            ),
            (
                "Creature",
                "When this creature enters, look at the top four cards of your library, then put them back in any order.",
                4,
                false,
                true,
            ),
            (
                "Artifact",
                "{G}, {T}: Look at the top two cards of your library, then put them back in any order.",
                2,
                false,
                false,
            ),
            (
                "Artifact",
                "{3}: Look at the top three cards of target player's library, then put them back in any order.",
                3,
                true,
                false,
            ),
            (
                "Creature",
                "When this creature enters, look at the top three cards of target player's library, then put them back in any order.",
                3,
                true,
                true,
            ),
        ] {
            let compiler = crate::OracleGrammarCompiler::shared().unwrap();
            let rules = crate::default_ruleset().unwrap();
            let mut source = probe_source(kind, text);
            if kind == "Creature" {
                source.power = Some("1".into());
                source.toughness = Some("1".into());
            }
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(
                path,
                CompilePath::Node,
                "{text}: {:?}",
                compiler.audit_nodes(&source).unwrap()
            );
            let card = result.unwrap();
            let ability = &card.abilities[0];
            assert_eq!(
                vizier_content_magic::inspected_top_reorder::decode(&ability.program),
                Some((Some(count), targeted)),
                "{text}"
            );
            assert_eq!(ability.spec.targets.len(), usize::from(targeted));
            if trigger {
                let event = ability.spec.trigger.as_ref().unwrap();
                assert_eq!(event.event, TriggerEventKind::ZoneChange);
                assert_eq!(event.subject, TriggerSubject::Source);
                assert_eq!(event.to_zone, Some(AbilityZone::Battlefield));
            }
            let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &rules).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
        }
    }

    #[test]
    fn fixed_observation_rejects_different_binding_owner_or_order() {
        use super::{LibraryObservation, ObservedOwner, reorder_operands};
        use oracle_ir_grammar::model::ir;
        use vizier_rules::{Register, ValueType};
        let binding = LibraryObservation {
            result: 7,
            owner: ObservedOwner::Controller,
            region: Register::new(0, ValueType::Region),
            count: Register::new(1, ValueType::Int),
            maximum: 3,
        };
        let set = |id, zone| ir::ObjectSet::InZone {
            zone,
            objects: Box::new(ir::ObjectSet::Observed(ir::ResultId(id))),
        };
        let accepts = |owner: &ir::PlayerRef,
                       cards: &ir::ObjectSet,
                       end: &ir::SequenceEnd,
                       order: &ir::CardOrder| {
            reorder_operands(
                &binding,
                &ir::PlayerRef::AbilityController,
                owner,
                cards,
                end,
                order,
            )
        };
        let owner = ir::PlayerRef::AbilityController;
        let cards = set(7, ir::EventZone::Library);
        assert!(accepts(
            &owner,
            &cards,
            &ir::SequenceEnd::Top,
            &ir::CardOrder::Chosen
        ));
        assert!(!accepts(
            &owner,
            &set(8, ir::EventZone::Library),
            &ir::SequenceEnd::Top,
            &ir::CardOrder::Chosen
        ));
        assert!(!accepts(
            &owner,
            &set(7, ir::EventZone::Graveyard),
            &ir::SequenceEnd::Top,
            &ir::CardOrder::Chosen
        ));
        assert!(!accepts(
            &owner,
            &cards,
            &ir::SequenceEnd::Bottom,
            &ir::CardOrder::Chosen
        ));
        assert!(!accepts(
            &owner,
            &cards,
            &ir::SequenceEnd::Top,
            &ir::CardOrder::Random
        ));
        assert!(!accepts(
            &ir::PlayerRef::Active,
            &cards,
            &ir::SequenceEnd::Top,
            &ir::CardOrder::Chosen
        ));
        assert!(!reorder_operands(
            &binding,
            &ir::PlayerRef::Active,
            &owner,
            &cards,
            &ir::SequenceEnd::Top,
            &ir::CardOrder::Chosen
        ));
    }

    #[test]
    fn fixed_observation_requires_a_live_result_binding() {
        use oracle_ir_grammar::model::ir;
        let operation = ir::Operation::ReorderLibrary {
            chooser: ir::PlayerRef::AbilityController,
            library_owner: ir::PlayerRef::AbilityController,
            objects: ir::ObjectSet::InZone {
                zone: ir::EventZone::Library,
                objects: Box::new(ir::ObjectSet::Observed(ir::ResultId(7))),
            },
            end: ir::SequenceEnd::Top,
            order: ir::CardOrder::Chosen,
        };
        let mut lowering = super::Lowering::default();
        let mut scope = super::Scope::default();
        assert!(super::reorder_library(&mut lowering, &mut scope, &operation, None).is_err());
    }

    #[test]
    fn revealed_windows_keep_selection_and_placement_operands() {
        use vizier_rules::{
            ActionKind, IntegerFunction, ObjectPredicate, Operation, ProposalKind, QueryKind,
        };
        for (text, conditional, movements) in [
            (
                "Infusion — Look at the top four cards of your library. You may reveal a creature or land card from among them and put it into your hand. If you gained life this turn, you may instead reveal two creature and/or land cards from among them and put them into your hand. Put the rest on the bottom of your library in a random order.",
                true,
                1,
            ),
            (
                "Look at the top five cards of your library. You may reveal up to two creature and/or land cards from among them, then put the rest on the bottom of your library in a random order. Put all land cards revealed this way onto the battlefield tapped and put all creature cards revealed this way into your hand.",
                false,
                2,
            ),
        ] {
            let card = compile("Sorcery", text);
            let operations = &card.abilities[0].program.operations;
            let cap = operations
                .iter()
                .find_map(|op| {
                    if let Operation::ApplyAction {
                        kind: ActionKind::BindLibrarySelection,
                        inputs,
                        item_bound: 2,
                        ..
                    } = op
                    {
                        Some(inputs[2])
                    } else {
                        None
                    }
                })
                .unwrap();
            assert_eq!(
                operations.iter().any(|op| matches!(
                    op,
                    Operation::Query {
                        kind: QueryKind::PlayerGainedLifeThisTurn,
                        ..
                    }
                )),
                conditional
            );
            assert_eq!(operations.iter().any(|op| matches!(op,
                Operation::IntegerFunction { function: IntegerFunction::Choose, out, .. } if *out == cap
            )), conditional);
            let revealed = operations
                .iter()
                .find_map(|op| {
                    if let Operation::ProposeEvent {
                        kind: ProposalKind::Reveal,
                        inputs,
                    } = op
                    {
                        Some(inputs[0])
                    } else {
                        None
                    }
                })
                .unwrap();
            assert!(operations.iter().any(|op| matches!(op, Operation::SelectMatching {
                predicate: ObjectPredicate::Not(exclude), inputs, ..
            } if inputs.as_slice() == [revealed] && matches!(exclude.as_ref(), ObjectPredicate::InSet { input: 0 }))));
            let position = |op: &Operation| matches!(op, Operation::Simultaneous { .. });
            assert_eq!(
                operations.iter().filter(|op| position(op)).count(),
                movements
            );
            let movement = operations.iter().position(position).unwrap();
            let placement = operations
                .iter()
                .position(|op| {
                    matches!(
                        op,
                        Operation::ApplyAction {
                            kind: ActionKind::ReorderLibraryObjects,
                            ..
                        }
                    )
                })
                .unwrap();
            assert_eq!(movement < placement, conditional);
        }
    }

    #[test]
    fn public_piles_bind_both_roles() {
        for (text, opponent_first) in [
            (
                "Reveal the top five cards of your library. An opponent separates those cards into two piles. Put one pile into your hand and the other into your graveyard.",
                true,
            ),
            (
                "Reveal the top five cards of your library and separate them into two piles. An opponent chooses one of those piles. Put that pile into your hand and the other into your graveyard.",
                false,
            ),
        ] {
            let card = compile("Instant", text);
            assert_eq!(
                vizier_content_magic::public_library_piles::decode(&card.abilities[0].program),
                Some((5, opponent_first))
            );
        }
    }

    #[test]
    fn top_order_precedes_the_decision_to_shuffle() {
        use vizier_rules::{
            ActionKind::{InspectLibraryTop, MayShuffleLibrary, ReorderRegionTop},
            Operation,
        };
        for (text, expected) in [
            (
                "Look at the top five cards of target player's library. You may then have that player shuffle that library.",
                vec![InspectLibraryTop, MayShuffleLibrary],
            ),
            (
                "Look at the top three cards of target player's library, then put them back in any order. You may have that player shuffle.",
                vec![InspectLibraryTop, ReorderRegionTop, MayShuffleLibrary],
            ),
        ] {
            let card = compile("Sorcery", text);
            let operations = &card.abilities[0].program.operations;
            let actions = operations
                .iter()
                .filter_map(|op| {
                    if let Operation::ApplyAction { kind, .. } = op {
                        Some(*kind)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            assert_eq!(actions, expected);
        }
    }

    #[test]
    fn optional_opponent_targets_read_each_occurrence() {
        let card = compile(
            "Instant",
            "For any number of opponents, destroy target nonland permanent that player controls.",
        );
        let spell = &card.abilities[0];
        assert_eq!(spell.spec.targets.len(), 1);
        let group = &spell.spec.targets[0];
        assert_eq!(
            group.chooser,
            crate::TargetChooser::AbilityControllerForEachOpponent
        );
        assert_eq!((group.minimum, group.maximum), (0, 1));
        assert!(spell.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::Select {
                selector: vizier_rules::SelectorKind::LegalTargets,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                ..
            }
        )));
    }
}
