//! Owner of `ir::Operation::Search` and of the instructions that follow it.
//!
//! Rule 701.23a: to search a zone is to look at all cards in it and find
//! cards that match a quality. Rule 701.23b: a player who searches for a
//! card with a stated quality may find fewer cards, or none, even if cards
//! match, so the search is "up to". Rule 701.24a: to shuffle a library is to
//! randomize it. Rule 400.7: the card found is a new object once it moves.
//!
//! A search waits for the searcher's choice, and the engine resumes a
//! program after that choice only in some shapes. This owner emits programs
//! for a spell that searches its controller's library for one card, moves
//! it and shuffles in the shapes below:
//!
//! - any card to the hand: `SearchRegion` and `ShuffleLibrary`;
//! - a basic land card to the battlefield, tapped or not:
//!   `SearchBasicLandToBattlefield` and `ShuffleLibrary`;
//! - a revealed basic land or creature card to the hand, and a land of one
//!   subtype to the battlefield: `SearchRegion` and `ShuffleLibrary`, with
//!   the ability's resolution choice naming the cards the search may find.
//!
//! A selected set is bound once for the reveal, simultaneous move and
//! shuffle. Private choices with a dynamic bound, a required quantity or
//! ordered graveyard placement use the instruction's selection policy.

use super::bindings::SearchStep;
use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::{CardType, SubType, SuperType};
use vizier_content_magic::bound_library_move::Destination;
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, RegionKind, ValueType,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::{movement, operation};

/// The engine capability a search the engine cannot resume names.
pub(super) const UNRESUMABLE: NodeCapability = NodeCapability::Engine("decision within a sequence");

#[path = "sequence_search.rs"]
mod in_sequence;

/// What a search looks for.
enum Quality {
    /// Any card: "a card".
    Any,
    /// "A basic land card".
    BasicLand,
    /// "A creature card".
    Creature,
    /// "A Forest card": a land type, by the name the catalog registers.
    LandSubtype(&'static str),
}

/// Lower a search and bind its selected set, or lower a supported spell
/// search together with its following instructions. Returns the number of
/// consumed instructions, including the search.
pub fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: &ir::ResultId,
    operation: &ir::Operation,
    rest: &[ir::Instruction],
) -> Lowered<usize> {
    search(lowering, scope, result, operation, rest, false)
}

/// The ability is one of a permanent: it states no other zone.
fn from_battlefield(lowering: &Lowering) -> bool {
    matches!(
        lowering.zones.as_deref(),
        None | Some([crate::AbilityZone::Battlefield])
    )
}

/// "If ..., you may put that card onto the battlefield instead": a later
/// branch chooses among the found cards, which only the open search keeps.
/// Work: linear in the instructions and their branches.
fn chooses_again(rest: &[ir::Instruction]) -> bool {
    rest.iter().any(|instruction| {
        matches!(instruction, ir::Instruction::If { then, .. }
        if then.instructions.iter().any(|step| matches!(
            step,
            ir::Instruction::Effect {
                operation: ir::Operation::WithSelections { .. },
                ..
            }
        )))
    })
}

/// Bind a bounded search at its own instruction. Later operations consume
/// this result by identity; the frame checks that the procedure completed.
fn single_instruction(
    scope: &mut Scope,
    result: &ir::ResultId,
    operation: &ir::Operation,
) -> Option<Lowered<()>> {
    let ir::Operation::Search {
        searcher: ir::PlayerRef::AbilityController,
        library_owner: ir::PlayerRef::AbilityController,
        top: None,
        choices,
        also,
        either: false,
        outside: false,
    } = operation
    else {
        return None;
    };
    let [choice] = choices.as_slice() else {
        return None;
    };
    let (maximum, required, amount) = quantity(choice)?;
    if amount.is_some()
        || !also.is_empty()
        || !choice.constraints.is_empty()
        || !scope.emitter.body_is_empty()
        || scope.bindings.announces()
        || scope.object_choice.is_some()
        || scope.instruction_library.is_some()
        || !scope.selections.is_empty()
    {
        return None;
    }
    let mut filter = super::search_quality::bind(&choice.filter, maximum, true)?;
    filter.policy.require_count = required;
    let uses_x = filter
        .mana_value
        .as_ref()
        .is_some_and(vizier_content_magic::bound_library_search::ManaValueFilter::uses_chosen_x);
    if uses_x && !scope.variable_x {
        return None;
    }
    let owner = scope.controller();
    let objects = scope.emitter.register(ValueType::ObjectSet);
    scope.selected_viewers = Some(scope.emitter.register(ValueType::PlayerSet));
    scope.selections.insert(result.0, (objects, maximum));
    let chosen_x = if uses_x { scope.announced_x() } else { None };
    scope.instruction_library = Some(super::bindings::InstructionLibraryBinding {
        filter,
        chosen_x,
        count: None,
        chooser: owner,
        owner,
        objects,
    });
    scope.search_single = Some(super::bindings::SearchSingle {
        result: result.0,
        step: SearchStep::Selected,
        target_exile: None,
        restricted: !matches!(choice.filter, ir::ObjectFilter::Any),
        in_place: None,
    });
    Some(Ok(()))
}

/// Whether the targeted player decides about, and makes, the search of
/// their own library that begins `body`.
pub(super) fn searcher_decides(decider: &ir::PlayerRef, body: &ir::Program) -> bool {
    target_player(decider)
        && matches!(
            body.instructions.as_slice(),
            [ir::Instruction::Effect {
                operation: ir::Operation::Search {
                    searcher,
                    library_owner,
                    ..
                },
                ..
            }, ..] if target_player(searcher) && target_player(library_owner)
        )
}

/// Lower a complete optional source-entry or source-exit search. The
/// optional trigger decision happens before the search, so declining it
/// also skips the shuffle. A supported single-card search keeps its own
/// private decision and reveals the result before putting it into hand.
pub fn lower_optional(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    body: &ir::Program,
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering| {
        Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("optional resolution"),
        ))
    };
    // The engine asks a targeted searcher to decide. Refuse "you may have
    // target player search", where the controller decides (rule 603.5).
    if let ir::Instruction::Optional { decider, .. } = instruction
        && matches!(
            body.instructions.first(),
            Some(ir::Instruction::Effect {
                operation: ir::Operation::Search { searcher, .. },
                ..
            }) if target_player(searcher)
        )
        && !searcher_decides(decider, body)
    {
        return refuse(lowering);
    }
    // A step trigger can defer its optional library decision to the same
    // retained selection used by each following instruction.
    if scope.resolution == Resolution::Triggered
        && scope.step_event
        && scope.subject_role == super::event_subject::Role::None
    {
        // The retained choice only reveals its card and takes it to a hand.
        // Another move asks first and searches in the accepted branch.
        if let ir::Instruction::Optional { decider, .. } = instruction
            && retained_choice_cannot_move(body)
        {
            return super::flow::offered(lowering, scope, decider, body);
        }
        scope.optional_resolution = true;
        super::body::lower_program(lowering, scope, body)?;
        if !scope.single_library_search {
            return refuse(lowering);
        }
        return Ok(());
    }
    let [
        ir::Instruction::Effect {
            result,
            operation: operation @ ir::Operation::Search { .. },
        },
        rest @ ..,
    ] = body.instructions.as_slice()
    else {
        return refuse(lowering);
    };
    if scope.resolution == Resolution::Triggered
        && scope.subject_role == super::event_subject::Role::AttachedCombatDealer
        && let ir::Operation::Search {
            searcher: ir::PlayerRef::AbilityController,
            library_owner: ir::PlayerRef::AbilityController,
            top: None,
            choices,
            also,
            either: false,
            outside: false,
        } = operation
        && let [choice] = choices.as_slice()
        && also.is_empty()
        && choice.constraints.is_empty()
        && matches!(quality(choice), Some((Quality::BasicLand, true)))
        && matches!(
            tail(result, rest),
            Some((false, Destination::Battlefield { tapped: true }, 2))
        )
        && rest.len() == 2
        && !scope.bindings.announces()
    {
        scope.controller();
        if scope.emitter.emit_sole_program(
            vizier_content_magic::optional_basic_land_search::program(
                true,
                vizier_rules::ProgramKind::TriggerResolution,
            ),
        ) {
            return Ok(());
        }
        return refuse(lowering);
    }
    // Rule 608.2d. A trigger that cannot keep its own optional decision asks
    // in the program, and the search waits in the accepted branch.
    if scope.resolution == Resolution::Triggered
        && let ir::Instruction::Optional { decider, .. } = instruction
        && let ir::Operation::Search {
            searcher: ir::PlayerRef::AbilityController,
            library_owner: ir::PlayerRef::AbilityController,
            choices,
            ..
        } = operation
        && (super::open_search::only_open(operation)
            || !in_sequence::keeps_trigger_decision(lowering, scope, choices, result, rest))
    {
        return super::flow::offered(lowering, scope, decider, body);
    }
    if scope.resolution != Resolution::Triggered || !scope.source_event {
        return refuse(lowering);
    }
    let consumed = lowering.field("body", |lowering| {
        lowering.at(super::context::PathStep::Index(0), |lowering| {
            lowering.field("operation", |lowering| {
                search(lowering, scope, result, operation, rest, true)
            })
        })
    })?;
    if consumed != body.instructions.len() {
        return refuse(lowering);
    }
    // Rule 701.23b. Declining the search also skips the shuffle. The
    // trigger carries this decision separately from the library choice.
    if scope.object_choice.is_none() && scope.instruction_library.is_none() {
        return refuse(lowering);
    }
    scope.optional_resolution = true;
    Ok(())
}

/// Whether the search moves what it found somewhere else than a hand.
fn retained_choice_cannot_move(body: &ir::Program) -> bool {
    let [
        ir::Instruction::Effect {
            result,
            operation: ir::Operation::Search { .. },
        },
        rest @ ..,
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    tail(result, rest).is_some_and(|(_, destination, _)| destination != Destination::OwnersHand)
}

/// A search of the targeted player's library, by that player or by the
/// controller.
fn targeted(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: &ir::ResultId,
    operation: &ir::Operation,
    choice: &ir::SearchChoice,
    rest: &[ir::Instruction],
    optional: bool,
) -> Lowered<usize> {
    let ir::Operation::Search {
        searcher,
        library_owner,
        ..
    } = operation
    else {
        return Err(lowering.refuse("Operation", operation, UNRESUMABLE));
    };
    if matches!(searcher, ir::PlayerRef::AbilityController)
        && bind_target_search(lowering, scope, result, library_owner, choice)?
    {
        return Ok(1);
    }
    if !optional && selection_tail(result, rest, true).is_none() {
        return super::open_search::lower(lowering, scope, result, operation);
    }
    let consumed = selected(lowering, scope, result, operation, choice, rest, optional)?;
    if !optional {
        return Ok(consumed);
    }
    // The optional body holds the instructions that use the selection.
    super::body::lower_program(
        lowering,
        scope,
        &ir::Program {
            instructions: rest.to_vec(),
        },
    )?;
    Ok(1 + rest.len())
}

fn search(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: &ir::ResultId,
    operation: &ir::Operation,
    rest: &[ir::Instruction],
    optional: bool,
) -> Lowered<usize> {
    if matches!(
        scope.hand_exchange,
        Some(super::bindings::HandExchange::Moved { .. })
    ) {
        return hand_exchange_search(lowering, scope, result, operation, optional);
    }
    if !optional && super::open_search::only_open(operation) {
        return super::open_search::lower(lowering, scope, result, operation);
    }
    let (searcher, library_owner, choice) = super::open_search::one_library(operation)
        .map_err(|gap| lowering.refuse("Operation", operation, gap))?;
    // A targeted player who may search makes the decision and the search.
    // "Then shuffles and puts that card on top": the found card stays in the
    // library, which only the open search holds for the later instructions.
    if target_player(library_owner)
        && !shuffled_around(result, rest)
        && (!optional || target_player(searcher))
        && scope.bindings.single_player_target()
        && (target_player(searcher) || matches!(searcher, ir::PlayerRef::AbilityController))
    {
        return targeted(lowering, scope, result, operation, choice, rest, optional);
    }
    if !matches!(library_owner, ir::PlayerRef::AbilityController)
        || !matches!(searcher, ir::PlayerRef::AbilityController)
    {
        if !optional {
            return super::open_search::lower(lowering, scope, result, operation);
        }
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("search of this library by this player"),
        ));
    }
    // A repeated spell mode must resume at its occurrence without replaying
    // a private choice. Its basic-land action has no retained selection.
    if scope.spell_mode
        && !optional
        && !scope.bindings.announces()
        && scope.emitter.body_is_empty()
        && choice.constraints.is_empty()
        && matches!(quality(choice), Some((Quality::BasicLand, true)))
        && let Some((false, Destination::Battlefield { tapped }, consumed)) = tail(result, rest)
        && consumed == rest.len()
    {
        emit(scope, Shape::BasicLand { tapped });
        scope.single_library_search = true;
        return Ok(1 + consumed);
    }
    if scope.resolution == Resolution::Triggered && scope.optional_resolution {
        let Some((maximum, false, None)) = quantity(choice) else {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("optional triggered search for this number"),
            ));
        };
        let Some(predicate) = selected_predicate(&choice.filter, true) else {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("optional triggered search for this quality"),
            ));
        };
        if !choice.constraints.is_empty()
            || scope.object_choice.is_some()
            || scope.compound_search.is_some()
            || !scope.emitter.body_is_empty()
            || scope.bindings.announces()
            || matches!(choice.filter, ir::ObjectFilter::Any)
        {
            return Err(lowering.refuse("Operation", operation, UNRESUMABLE));
        }
        scope.object_choice = Some(crate::ResolutionObjectChoiceSpec {
            predicate,
            source_player: crate::TriggerPlayer::AbilityController,
            chooser: crate::TriggerPlayer::AbilityController,
            minimum: 0,
            maximum,
            reveal: true,
        });
        scope.compound_search = Some(super::bindings::SearchSingle {
            target_exile: None,
            result: result.0,
            step: SearchStep::Selected,
            restricted: true,
            in_place: None,
        });
        return Ok(1);
    }
    if scope.spell_mode
        && !optional
        && let Some(lowered) = single_instruction(scope, result, operation)
    {
        return lowered.map(|()| 1);
    }
    // Preserve preselected fixed-count decisions where the activation
    // already has a slot for the library choice. A post-shuffle reorder
    // needs the selected set in the program until the last instruction.
    if !optional
        && scope.resolution == Resolution::Activated
        && from_battlefield(lowering)
        && !chooses_again(rest)
        && (reveal_shuffle_top(result, rest).is_some()
            || matches!(choice.count, ir::Count::AnyNumber)
            || scope.chooses_cost_object
            || matches!(choice.filter, ir::ObjectFilter::Supertype(_))
            || matches!(
                selected_predicate(&choice.filter, false),
                Some(crate::TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype { .. })
            ))
        && let Some(lowered) = single_instruction(scope, result, operation)
    {
        return lowered.map(|()| 1);
    }
    if !optional && in_sequence::waits(lowering, scope, result, rest) {
        return in_sequence::lower(lowering, scope, result, operation, choice, rest);
    }
    if !optional
        && scope.resolution != Resolution::Spell
        && reveal_shuffle_top(result, rest).is_none()
    {
        if scope.resolution == Resolution::Activated
            && from_battlefield(lowering)
            && scope.emitter.body_is_empty()
            && !scope.bindings.announces()
            && let Some((false, Destination::Battlefield { tapped }, consumed)) = tail(result, rest)
            && consumed == rest.len()
            && let Some((predicate, reveal)) = single_battlefield_choice(choice, tapped)
        {
            single_battlefield(scope, predicate, reveal, tapped);
            return Ok(1 + consumed);
        }
        return selected(lowering, scope, result, operation, choice, rest, false);
    }
    if optional
        && scope.resolution == Resolution::Triggered
        && scope.source_entry
        && quantity(choice).is_some()
        && let Some((_, Destination::Battlefield { .. } | Destination::OwnersGraveyard, consumed)) =
            tail(result, rest)
        && consumed == rest.len()
    {
        selected(lowering, scope, result, operation, choice, rest, true)?;
        super::body::lower_program(
            lowering,
            scope,
            &ir::Program {
                instructions: rest.to_vec(),
            },
        )?;
        return Ok(1 + rest.len());
    }
    let top_quantity =
        quantity(choice).filter(|(_, required, amount)| !required && amount.is_none());
    if let Some((maximum, _, _)) = top_quantity
        && choice.constraints.is_empty()
        && let Some(predicate) = selected_predicate(&choice.filter, true)
        && let Some(exclude_selected) = reveal_shuffle_top(result, rest)
    {
        if !matches!(scope.resolution, Resolution::Spell | Resolution::Triggered)
            || (scope.resolution == Resolution::Triggered && !scope.source_entry)
            || (optional && (scope.resolution != Resolution::Triggered || maximum != 1))
            || (!optional && !exclude_selected)
            || scope.spell_mode
            || !scope.emitter.body_is_empty()
            || scope.bindings.announces()
            || scope.object_choice.is_some()
            || !scope.selections.is_empty()
        {
            return Err(lowering.refuse("Operation", operation, UNRESUMABLE));
        }
        emit_reveal_shuffle_top(scope, result, predicate, exclude_selected, maximum);
        return Ok(1 + rest.len());
    }
    if optional
        && (single_optional_choice(choice)
            || super::search_quality::instruction(&choice.filter, 1).is_some())
        && !(matches!(quality(choice), Some((Quality::BasicLand, true)))
            && matches!(tail(result, rest), Some((true, Destination::OwnersHand, _))))
    {
        if !matches!(tail(result, rest), Some((true, Destination::OwnersHand, _))) {
            return Err(lowering.refuse("Operation", operation, UNRESUMABLE));
        }
        selected(lowering, scope, result, operation, choice, rest, true)?;
        super::body::lower_program(
            lowering,
            scope,
            &ir::Program {
                instructions: rest.to_vec(),
            },
        )?;
        return Ok(1 + rest.len());
    }
    // Each fixed shape is one program of a spell without targets. Elsewhere
    // the general search gives the found cards to the later instructions.
    if !optional
        && (tail(result, rest).is_none()
            || scope.resolution != Resolution::Spell
            || scope.bindings.announces())
    {
        return super::open_search::lower(lowering, scope, result, operation);
    }
    if (scope.resolution != Resolution::Spell && !optional) || scope.bindings.announces() {
        return Err(lowering.refuse("Operation", operation, UNRESUMABLE));
    }
    let Some((revealed, destination, consumed)) = tail(result, rest) else {
        return Err(lowering.refuse("Operation", operation, UNRESUMABLE));
    };
    let (program, quality) = match quality(choice) {
        Some((quality, upto)) => (shape(&quality, upto, revealed, destination), quality),
        None if !optional => {
            return selected(lowering, scope, result, operation, choice, rest, false);
        }
        None => {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("optional search for this quality"),
            ));
        }
    };
    let Some(program) = program else {
        if !optional {
            return selected(lowering, scope, result, operation, choice, rest, false);
        }
        return Err(lowering.refuse("Operation", operation, UNRESUMABLE));
    };
    // An optional search in a trigger supports a basic land put into the hand only.
    let basic_to_hand = matches!(
        &program,
        Shape::Region {
            destination: RegionKind::Hand,
            choice: Some(_)
        }
    ) && matches!(quality, Quality::BasicLand);
    if optional && !basic_to_hand {
        return Err(lowering.refuse("Operation", operation, UNRESUMABLE));
    }
    emit(scope, program);
    Ok(1 + consumed)
}

/// A search that no fixed shape takes. Each later instruction reads the
/// found cards. A search that the player may make keeps its fixed shapes.
fn unshaped(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: &ir::ResultId,
    operation: &ir::Operation,
    optional: bool,
) -> Lowered<usize> {
    if optional {
        return Err(lowering.refuse("Operation", operation, UNRESUMABLE));
    }
    super::open_search::lower(lowering, scope, result, operation)
}

/// A tapped basic land stays private until entry. A subtype and mana-value
/// restriction uses the revealed single-card choice, including its zero bound.
fn single_battlefield_choice(
    choice: &ir::SearchChoice,
    tapped: bool,
) -> Option<(crate::TargetSpecPredicate, bool)> {
    if !choice.constraints.is_empty()
        || !matches!(choice.count, ir::Count::UpTo(ir::Expr::Constant(1)))
    {
        return None;
    }
    if matches!(quality(choice), Some((Quality::BasicLand, true))) {
        return Some((selected_predicate(&choice.filter, false)?, false));
    }
    if tapped {
        return None;
    }
    Some((
        super::search_quality::bounded_subtype(&choice.filter)?,
        true,
    ))
}

/// A single-object choice and its checked move (rules 701.23b,
/// 400.7). Keep its program bounds and choice contract: the engine resumes a
/// single-object command, and rechecks that the chosen card remains in the
/// searched library before it moves.
fn single_battlefield(
    scope: &mut Scope,
    predicate: crate::TargetSpecPredicate,
    reveal: bool,
    tapped: bool,
) {
    use vizier_rules::{IterationAuthority, ProposalKind, QueryKind};
    let player = scope.controller();
    let objects = scope.emitter.parameter(ValueType::ObjectSet);
    let library = scope.emitter.register(ValueType::Region);
    let item = scope.emitter.register(ValueType::Object);
    let in_library = scope.emitter.register(ValueType::Bool);
    let target = scope.emitter.register(ValueType::Target);
    scope.emitter.register(ValueType::Region);
    let battlefield = scope.emitter.register(ValueType::Region);
    let mut inputs = vec![target, battlefield, player];
    let mut movement = vec![Operation::AsTarget {
        out: target,
        input: item,
    }];
    if tapped {
        let state = scope.emitter.register(ValueType::Bool);
        movement.push(Operation::ConstBool {
            out: state,
            value: true,
        });
        inputs.push(state);
    }
    movement.push(Operation::ProposeEvent {
        kind: ProposalKind::ZoneMove,
        inputs,
    });
    scope.emitter.require(Capability::RegionQuery);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope.emitter.push(Operation::ResolveRegion {
        out: library,
        kind: RegionKind::Library,
        owner: Some(player),
    });
    scope.emitter.push(Operation::ResolveRegion {
        out: battlefield,
        kind: RegionKind::Battlefield,
        owner: None,
    });
    scope.emitter.push(Operation::Simultaneous {
        maximum: MAXIMUM_BOUNDED_ITEMS,
        operations: vec![Operation::ForEach {
            collection: objects,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::Query {
                    out: in_library,
                    kind: QueryKind::ObjectInRegion,
                    inputs: vec![item, library],
                },
                Operation::If {
                    condition: in_library,
                    then_operations: movement,
                    else_operations: Vec::new(),
                },
            ],
        }],
    });
    operation::apply(scope, ActionKind::ShuffleLibrary, vec![player], 1);
    scope.object_choice = Some(crate::ResolutionObjectChoiceSpec {
        predicate,
        source_player: crate::TriggerPlayer::AbilityController,
        chooser: crate::TriggerPlayer::AbilityController,
        minimum: 0,
        maximum: 1,
        reveal,
    });
    scope.single_library_search = true;
}

/// A complete reveal, shuffle, and placement of the selected card on top.
/// The shuffle can explicitly exclude the retained card; the typed operand
/// fixes which object the following reorder reads.
fn reveal_shuffle_top(result: &ir::ResultId, rest: &[ir::Instruction]) -> Option<bool> {
    let [reveal, shuffle, reorder] = rest else {
        return None;
    };
    if !reveals_selection(reveal, result) || !reorders_selection(reorder, result) {
        return None;
    }
    shuffle_exclusion(shuffle, result)
}

fn is_selection(objects: &ir::ObjectSet, result: &ir::ResultId) -> bool {
    matches!(objects, ir::ObjectSet::Selected(found) if found.0 == result.0)
}

fn reveals_selection(instruction: &ir::Instruction, result: &ir::ResultId) -> bool {
    matches!(instruction, ir::Instruction::Effect {
        operation: ir::Operation::Reveal { objects }, ..
    } if is_selection(objects, result))
}

fn shuffle_exclusion(instruction: &ir::Instruction, result: &ir::ResultId) -> Option<bool> {
    let ir::Instruction::Effect {
        operation:
            ir::Operation::Shuffle {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                excluding,
            },
        ..
    } = instruction
    else {
        return None;
    };
    excluding
        .as_ref()
        .is_none_or(|objects| is_selection(objects, result))
        .then_some(excluding.is_some())
}

fn reorders_selection(instruction: &ir::Instruction, result: &ir::ResultId) -> bool {
    matches!(instruction, ir::Instruction::Effect {
        operation: ir::Operation::ReorderLibrary {
            chooser: ir::PlayerRef::AbilityController,
            library_owner: ir::PlayerRef::AbilityController,
            objects, end: ir::SequenceEnd::Top, order: ir::CardOrder::Chosen,
        }, ..
    } if is_selection(objects, result))
}

fn emit_reveal_shuffle_top(
    scope: &mut Scope,
    result: &ir::ResultId,
    predicate: crate::TargetSpecPredicate,
    exclude_selected: bool,
    maximum: u16,
) {
    let player = scope.controller();
    let objects = scope.emitter.parameter(ValueType::ObjectSet);
    let viewers = scope.emitter.register(ValueType::PlayerSet);
    scope.emitter.register(ValueType::Bool);
    scope.emitter.register(ValueType::Bool);
    let edge = scope.emitter.register(ValueType::Bool);
    scope.selections.insert(result.0, (objects, maximum));
    scope.object_choice = Some(crate::ResolutionObjectChoiceSpec {
        predicate,
        source_player: crate::TriggerPlayer::AbilityController,
        chooser: crate::TriggerPlayer::AbilityController,
        minimum: 0,
        maximum,
        reveal: false,
    });
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::RevealProposal);
    scope.emitter.push(Operation::Select {
        out: viewers,
        selector: vizier_rules::SelectorKind::PlayersInTurnOrder,
        inputs: Vec::new(),
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    scope.emitter.push(Operation::ProposeEvent {
        kind: vizier_rules::ProposalKind::Reveal,
        inputs: vec![objects, viewers],
    });
    let mut inputs = vec![player];
    if exclude_selected {
        inputs.push(objects);
    }
    operation::apply(scope, ActionKind::ShuffleLibrary, inputs, maximum);
    scope.emitter.push(Operation::ConstBool {
        out: edge,
        value: false,
    });
    operation::apply(
        scope,
        ActionKind::ReorderLibraryObjects,
        vec![player, objects, edge],
        maximum,
    );
}

/// Bind the searcher's bounded choice before resolving the rest of the
/// ability. The engine retains the chosen cards as one object-set parameter
/// across the decision (rules 608.2d and 701.23b). This path admits only a
/// complete search followed by its move and shuffle.
fn selected(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: &ir::ResultId,
    operation: &ir::Operation,
    choice: &ir::SearchChoice,
    rest: &[ir::Instruction],
    optional: bool,
) -> Lowered<usize> {
    let ir::Operation::Search {
        library_owner,
        searcher,
        ..
    } = operation
    else {
        return Err(lowering.refuse("Operation", operation, UNRESUMABLE));
    };
    let targeted = target_player(library_owner);
    if (scope.resolution == Resolution::Other && !scope.spell_mode)
        || !scope.emitter.body_is_empty()
        || (scope.bindings.announces() && !targeted)
        || scope.object_choice.is_some()
        || !scope.selections.is_empty()
        || !choice.constraints.is_empty()
        || (scope.resolution == Resolution::Triggered
            && !scope.source_entry
            && lowering.saga != super::saga::Scope::Chapter)
    {
        return unshaped(lowering, scope, result, operation, optional);
    }
    let Some((revealed, destination, consumed)) = selection_tail(result, rest, targeted) else {
        return unshaped(lowering, scope, result, operation, optional);
    };
    let Some((maximum, require_count, amount)) = quantity(choice) else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("search for this number of cards"),
        ));
    };
    let count_x = matches!(amount, Some(ir::Expr::AnnouncedX));
    let scheduled = !targeted
        && scope.resolution == Resolution::Spell
        && !revealed
        && require_count
        && amount.is_none()
        && destination == Destination::Exile
        && matches!(&rest[consumed..], [ir::Instruction::Effect {operation,..}] if super::delayed::next_upkeep_draw(operation));
    if consumed != rest.len() && !scheduled {
        return unshaped(lowering, scope, result, operation, optional);
    }
    let hand = destination == Destination::OwnersHand;
    let graveyard = destination == Destination::OwnersGraveyard;
    // A search with a quality needs to prove its selection before the
    // cards disappear into a private hand (rule 701.23b).
    if (hand && !revealed && !matches!(choice.filter, ir::ObjectFilter::Any))
        || (optional && count_x)
    {
        return Err(lowering.refuse("Operation", operation, UNRESUMABLE));
    }
    scope.revealed_hand_library = revealed;
    // A mode owns its search decision. Bind the filter in its program so
    // the choice is made only if that mode resolves.
    let required = scope.spell_mode
        || targeted
        || require_count
        || amount.is_some()
        || graveyard
        || destination == Destination::Exile
        // The permanent mask includes battles. Land-only searches still
        // need the preselected card binding for a sacrificed source.
        || (scope.resolution == Resolution::Activated
            && matches!(destination, Destination::Battlefield { .. })
            && maximum == 1
            && super::search_quality::all_permanent_types(&choice.filter));
    if let Some(mut filter) = super::search_quality::bind(&choice.filter, maximum, required) {
        filter.policy.require_count = require_count;
        filter.policy.ordered = graveyard && maximum > 1;
        let uses_x = count_x
            || filter.mana_value.as_ref().is_some_and(
                vizier_content_magic::bound_library_search::ManaValueFilter::uses_chosen_x,
            );
        if uses_x && !scope.variable_x {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("an X that this program does not hold"),
            ));
        }
        let controller = scope.controller();
        let owner = if targeted {
            let target = super::players::lower_player(lowering, scope, library_owner)?;
            if !scope.emitter.library_player_target(target) {
                return Err(lowering.refuse("Operation", operation, UNRESUMABLE));
            }
            target
        } else {
            controller
        };
        let chooser = if target_player(searcher) {
            owner
        } else {
            controller
        };
        // A fixed, unfiltered exile owns the move and resumes at the
        // shuffle. Only after that can the spell schedule the next draw.
        if (scheduled || (scope.resolution == Resolution::Activated && targeted))
            && chooser == controller
            && require_count
            && amount.is_none()
            && !revealed
            && destination == Destination::Exile
        {
            let library = movement::resolve_region(scope, RegionKind::Library, Some(owner));
            let exile = movement::resolve_region(scope, RegionKind::Exile, None);
            let count = scope.emitter.register(ValueType::Int);
            scope.emitter.push(Operation::ConstInt {
                out: count,
                value: i64::from(maximum),
            });
            operation::apply(
                scope,
                ActionKind::SearchRegion,
                vec![owner, controller, library, exile, count],
                MAXIMUM_BOUNDED_ITEMS,
            );
            operation::apply(
                scope,
                ActionKind::ShuffleLibrary,
                vec![owner],
                MAXIMUM_BOUNDED_ITEMS,
            );
            scope.single_library_search = true;
            return Ok(1 + consumed);
        }
        let objects = scope.emitter.register(ValueType::ObjectSet);
        scope.selected_viewers = Some(scope.emitter.register(ValueType::PlayerSet));
        scope.selections.insert(result.0, (objects, maximum));
        let chosen_x = if uses_x { scope.announced_x() } else { None };
        let count = match amount {
            Some(ir::Expr::AnnouncedX) => chosen_x,
            Some(amount) => Some(initial_count(lowering, scope, amount)?),
            None => None,
        };
        scope.instruction_library = Some(super::bindings::InstructionLibraryBinding {
            filter,
            chosen_x,
            count,
            chooser,
            owner,
            objects,
        });
        return Ok(1);
    }
    if optional && maximum != 1 {
        return Err(lowering.refuse("Operation", operation, UNRESUMABLE));
    }
    let Some(predicate) = selected_predicate(&choice.filter, hand).filter(|_| !required) else {
        // The open search finds cards of any description, also in the library
        // of a targeted player.
        if !optional {
            scope.revealed_hand_library = false;
            return super::open_search::lower(lowering, scope, result, operation);
        }
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("optional search for this quality"),
        ));
    };
    // Hand-zone search abilities such as typecycling use the established
    // single-object SearchRegion continuation, including its reveal policy.
    if scope.resolution == Resolution::Activated
        && lowering.zones.as_deref() == Some(&[crate::AbilityZone::Hand])
        && revealed
        && matches!(destination, Destination::OwnersHand)
        && maximum == 1
    {
        let choice = crate::ResolutionObjectChoiceSpec {
            predicate,
            source_player: crate::TriggerPlayer::AbilityController,
            chooser: crate::TriggerPlayer::AbilityController,
            minimum: 0,
            maximum: 1,
            reveal: true,
        };
        emit(
            scope,
            Shape::Region {
                destination: RegionKind::Hand,
                choice: Some(Box::new(choice)),
            },
        );
        scope.single_library_search = true;
        return Ok(1 + consumed);
    }
    scope.controller();
    let objects = scope.emitter.parameter(ValueType::ObjectSet);
    // Keep the shared selection program's reserved viewers register.
    scope.selected_viewers = Some(scope.emitter.register(ValueType::PlayerSet));
    scope.selections.insert(result.0, (objects, maximum));
    scope.object_choice = Some(crate::ResolutionObjectChoiceSpec {
        predicate,
        source_player: crate::TriggerPlayer::AbilityController,
        chooser: crate::TriggerPlayer::AbilityController,
        minimum: 0,
        maximum,
        reveal: false,
    });
    Ok(1)
}

/// Read the search's number before the first effect, while the original
/// state is still available. The continuation retains this limit even
/// when the selected cards will enter the battlefield. A search that
/// follows another effect can read only the shared battlefield count.
fn initial_count(
    lowering: &mut Lowering,
    scope: &mut Scope,
    amount: &ir::Expr,
) -> Lowered<vizier_rules::Register> {
    let battlefield = matches!(amount, ir::Expr::CountObjects(set)
    if matches!(set.as_ref(), ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent, ..
    }));
    if !battlefield && !scope.emitter.body_is_empty() {
        return Err(lowering.refuse(
            "Expr",
            amount,
            NodeCapability::Engine("search limit read after an earlier effect"),
        ));
    }
    scope.emitter.open_block();
    let result = super::values::nonnegative(lowering, scope, amount);
    let prefix = scope.emitter.close_block();
    let count = result?;
    // The pending search replays only reads and loops of reads.
    if !prefix.iter().all(|operation| {
        vizier_rules::choice_prefix::read_only(operation)
            || vizier_rules::choice_prefix::reading_loop(operation)
    }) {
        return Err(lowering.refuse(
            "Expr",
            amount,
            NodeCapability::Engine("search limit the pending search cannot replay"),
        ));
    }
    for operation in prefix {
        scope.emitter.push_prelude(operation);
    }
    Ok(count)
}

/// Ordinary searches require as many cards as possible. A quality permits
/// finding fewer. An announced X sets the actual bound at resolution.
pub(super) fn quantity(choice: &ir::SearchChoice) -> Option<(u16, bool, Option<&ir::Expr>)> {
    // A card of a stated quality in a hidden zone need not be found, also
    // when the text gives its number (rule 701.23b). A constraint on the
    // whole group is another matter: it is found whole or not at all.
    let qualified =
        !matches!(choice.filter, ir::ObjectFilter::Any) && choice.constraints.is_empty();
    let (amount, required) = match &choice.count {
        ir::Count::UpTo(amount) => (amount, false),
        ir::Count::Exactly(amount) | ir::Count::AsManyAsCan(amount) if qualified => (amount, false),
        ir::Count::AsManyAsCan(amount) if matches!(choice.filter, ir::ObjectFilter::Any) => {
            (amount, true)
        }
        // "All cards" of a hidden zone need not be found (rule 701.23b).
        ir::Count::AnyNumber | ir::Count::All => {
            return Some((MAXIMUM_BOUNDED_ITEMS, false, None));
        }
        ir::Count::AsManyAsCan(_)
        | ir::Count::Exactly(_)
        | ir::Count::AtLeast(_)
        | ir::Count::Between { .. }
        | ir::Count::PerPlayer { .. } => return None,
    };
    if let ir::Expr::Constant(n) = amount {
        let maximum = u16::try_from(*n).ok()?;
        (1..=MAXIMUM_BOUNDED_ITEMS)
            .contains(&maximum)
            .then_some((maximum, required, None))
    } else {
        Some((MAXIMUM_BOUNDED_ITEMS, required, Some(amount)))
    }
}

/// Finish a typed in-program search after its move and shuffle have reserved
/// their registers. The prefix retains its private continuation and capture.
pub(super) fn finish_instruction_library(
    lowering: &mut Lowering,
    scope: &mut Scope,
    program: &ir::Program,
    binding: &super::bindings::InstructionLibraryBinding,
) -> Lowered<()> {
    if scope.emitter.continuation() != 0 {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("nested library decision"),
        ));
    }
    let first = scope.emitter.register(ValueType::Region).index;
    let Some(prefix) = binding.filter.prefix(
        binding.chooser,
        binding.owner,
        binding.objects,
        first,
        binding.chosen_x,
        binding.count,
    ) else {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("library selection"),
        ));
    };
    emit_selection(scope, prefix);
    Ok(())
}

pub(super) fn emit_selection(scope: &mut Scope, prefix: Vec<Operation>) {
    declare_selection(scope);
    for operation in prefix {
        scope.emitter.push_prelude(operation);
    }
}

/// The capture and capabilities of a private library selection.
fn declare_selection(scope: &mut Scope) {
    scope.emitter.capture(vizier_rules::CaptureSpec {
        tag: vizier_rules::SELECTED_OBJECTS_CAPTURE,
        kind: vizier_rules::CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    for capability in [
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::RegionQuery,
        Capability::CoreAction(ActionKind::BindLibrarySelection),
    ] {
        scope.emitter.require(capability);
    }
}

/// Preserve the distinctions between a required supertype, a disjunction
/// of land subtypes, and a disjunction of card types (rule 109.2).
fn selected_predicate(
    filter: &ir::ObjectFilter,
    to_hand: bool,
) -> Option<crate::TargetSpecPredicate> {
    let single = |kind: &ir::ObjectFilter, required_supertypes| {
        let (card_types, required_subtypes) = if let ir::ObjectFilter::CardType(kind) = kind {
            (vec![super::vocabulary::permanent_type(kind)?], Vec::new())
        } else if let ir::ObjectFilter::Subtype(kind) = kind {
            (
                Vec::new(),
                vec![super::vocabulary::permanent_subtype_name(kind)?.to_owned()],
            )
        } else {
            return None;
        };
        Some(crate::TargetSpecPredicate::ZoneCards {
            zone: crate::AbilityZone::Library,
            card_types,
            required_supertypes,
            required_subtypes,
        })
    };
    if let ir::ObjectFilter::AllOf(members) = filter
        && let [ir::ObjectFilter::Supertype(supertype), kind]
        | [kind, ir::ObjectFilter::Supertype(supertype)] = members.as_slice()
    {
        return single(
            kind,
            vec![
                super::search_quality::supertype(supertype)
                    .oracle_name()
                    .to_owned(),
            ],
        );
    }
    if let Some(predicate) = single(filter, Vec::new()) {
        return Some(predicate);
    }
    if let ir::ObjectFilter::AnyOf(members) = filter
        && members.len() > 1
    {
        let subtypes = members
            .iter()
            .map(|member| {
                let ir::ObjectFilter::Subtype(subtype) = member else {
                    return None;
                };
                // A creature subtype can also belong to a kindred spell.
                // A hand search does not require battlefield eligibility.
                if to_hand {
                    super::vocabulary::permanent_subtype_name(subtype)
                } else {
                    super::vocabulary::land_subtype_name(subtype)
                }
                .map(str::to_owned)
            })
            .collect::<Option<Vec<_>>>();
        if let Some(subtypes) = subtypes {
            return Some(
                crate::TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype {
                    zone: crate::AbilityZone::Library,
                    subtypes,
                },
            );
        }
    }
    let names = if let ir::ObjectFilter::CardType(kind) = filter {
        vec![super::vocabulary::zone_card_type_name(kind)?]
    } else if let ir::ObjectFilter::AnyOf(members) = filter
        && members.len() > 1
    {
        members
            .iter()
            .map(|member| {
                let ir::ObjectFilter::CardType(kind) = member else {
                    return None;
                };
                super::vocabulary::zone_card_type_name(kind)
            })
            .collect::<Option<Vec<_>>>()?
    } else {
        return None;
    };
    Some(crate::TargetSpecPredicate::SourceControllerZoneCardTypes {
        zone: crate::AbilityZone::Library,
        card_types: names,
    })
}

/// Reveal the selected library card to every player (rule 701.20a).
pub(super) fn reveal_selection(scope: &mut Scope, objects: &ir::ObjectSet) -> bool {
    let ir::ObjectSet::Selected(result) = objects else {
        return false;
    };
    if let Some(binding) = scope.compound_search.as_mut() {
        if binding.result != result.0 || binding.step != SearchStep::Selected {
            return false;
        }
        binding.step = SearchStep::Revealed;
        return true;
    }
    let Some(&(objects, _)) = scope.selections.get(&result.0) else {
        return false;
    };
    let Some(viewers) = scope.selected_viewers else {
        return false;
    };
    let depth = scope.emitter.depth();
    if let Some(binding) = scope.search_single.as_mut() {
        if binding.result != result.0
            || binding.step != SearchStep::Selected
            || binding.in_place.is_some_and(|place| place.depth != depth)
        {
            return false;
        }
        binding.step = SearchStep::Revealed;
    } else if !scope.revealed_hand_library {
        return false;
    }
    emit_reveal(scope, objects, viewers);
    true
}

pub(super) fn emit_reveal(
    scope: &mut Scope,
    objects: vizier_rules::Register,
    viewers: vizier_rules::Register,
) {
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::RevealProposal);
    scope.emitter.push(Operation::Select {
        out: viewers,
        selector: vizier_rules::SelectorKind::PlayersInTurnOrder,
        inputs: Vec::new(),
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    scope.emitter.push(Operation::ProposeEvent {
        kind: vizier_rules::ProposalKind::Reveal,
        inputs: vec![objects, viewers],
    });
}

/// Move the retained selection as one simultaneous event (rule 608.2h).
pub(super) fn move_selection(
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> bool {
    let ir::ObjectSet::Selected(result) = objects else {
        return false;
    };
    if let Some(binding) = scope.compound_search.as_mut() {
        let (step, to) = if binding.target_exile.is_some() {
            (SearchStep::Selected, Destination::Exile)
        } else {
            (SearchStep::Revealed, Destination::OwnersHand)
        };
        if binding.result != result.0
            || binding.step != step
            || selected_destination(destination) != Some(to)
        {
            return false;
        }
        binding.step = SearchStep::Moved;
        return true;
    }
    let Some(&(objects, maximum)) = scope.selections.get(&result.0) else {
        return false;
    };
    if let ir::MovementDestination::Battlefield {
        controller: ir::EntryController::Player(player),
        ..
    } = destination
        && target_player(player)
        && let Some(binding) = scope.instruction_library.as_ref()
        && let Some(to) = move_destination(destination, true)
    {
        emit_move_for(scope, objects, maximum, to, binding.owner);
        return true;
    }
    let Some(destination) = selected_destination(destination) else {
        return false;
    };
    let depth = scope.emitter.depth();
    if let Some(binding) = scope.search_single.as_mut() {
        if binding.result != result.0
            || binding
                .in_place
                .is_some_and(|place| !place.takes(depth, destination, maximum))
            || !matches!(binding.step, SearchStep::Selected | SearchStep::Revealed)
            || (destination == Destination::OwnersHand
                && binding.restricted
                && binding.step != SearchStep::Revealed)
        {
            return false;
        }
        binding.step = SearchStep::Moved;
    }
    emit_move(scope, objects, maximum, destination);
    true
}

pub(super) fn emit_move(
    scope: &mut Scope,
    objects: vizier_rules::Register,
    maximum: u16,
    destination: Destination,
) {
    let controller = scope.controller();
    emit_move_for(scope, objects, maximum, destination, controller);
}

fn emit_move_for(
    scope: &mut Scope,
    objects: vizier_rules::Register,
    maximum: u16,
    destination: Destination,
    controller: vizier_rules::Register,
) {
    if destination.owned_region().is_some() {
        scope.emitter.require(Capability::OwnerQuery);
    }
    scope.emitter.require(Capability::RegionQuery);
    scope.emitter.require(Capability::ZoneMoveProposal);
    let move_op = vizier_content_magic::bound_library_move::encode(
        destination,
        controller,
        objects,
        maximum,
        |kind| scope.emitter.register(kind),
    );
    scope.emitter.push(move_op);
}

/// A single private choice with no additional constraints.
fn single_optional_choice(choice: &ir::SearchChoice) -> bool {
    choice.constraints.is_empty() && matches!(choice.count, ir::Count::UpTo(ir::Expr::Constant(1)))
}

/// The quality of a search for one card: what it looks for, and whether a
/// player may decline to find one (rule 701.23b).
fn quality(choice: &ir::SearchChoice) -> Option<(Quality, bool)> {
    if !choice.constraints.is_empty() {
        return None;
    }
    let one = |count: &ir::Expr| matches!(count, ir::Expr::Constant(1));
    match &choice.count {
        ir::Count::AsManyAsCan(count) if one(count) => {
            matches!(choice.filter, ir::ObjectFilter::Any).then_some((Quality::Any, false))
        }
        ir::Count::UpTo(count) if one(count) => filter_quality(&choice.filter).map(|q| (q, true)),
        ir::Count::Exactly(..)
        | ir::Count::UpTo(..)
        | ir::Count::AnyNumber
        | ir::Count::All
        | ir::Count::AtLeast(..)
        | ir::Count::AsManyAsCan(..)
        | ir::Count::PerPlayer { .. }
        | ir::Count::Between { .. } => None,
    }
}

fn filter_quality(filter: &ir::ObjectFilter) -> Option<Quality> {
    let basic =
        |filter: &ir::ObjectFilter| matches!(filter, ir::ObjectFilter::Supertype(SuperType::Basic));
    let land =
        |filter: &ir::ObjectFilter| matches!(filter, ir::ObjectFilter::CardType(CardType::Land));
    if matches!(filter, ir::ObjectFilter::CardType(CardType::Creature)) {
        return Some(Quality::Creature);
    }
    if let ir::ObjectFilter::Subtype(subtype) = filter {
        return land_label(subtype).map(Quality::LandSubtype);
    }
    if let ir::ObjectFilter::AllOf(members) = filter
        && let [first, second] = members.as_slice()
        && ((basic(first) && land(second)) || (land(first) && basic(second)))
    {
        return Some(Quality::BasicLand);
    }
    None
}

/// The registered name of a land type that a search names, by the Oracle
/// identifier of the subtype.
pub(super) fn land_label(subtype: &SubType) -> Option<&'static str> {
    let identifier = serde_json::to_value(subtype).ok()?;
    Some(match identifier.as_str()? {
        "Plains" => "Plains",
        "Island" => "Island",
        "Swamp" => "Swamp",
        "Mountain" => "Mountain",
        "Forest" => "Forest",
        "Cave" => "Cave",
        "Desert" => "Desert",
        "Gate" => "Gate",
        "Lair" => "Lair",
        "Locus" => "Locus",
        "Mine" => "Mine",
        "PowerPlant" => "Power-Plant",
        "Sphere" => "Sphere",
        "Tower" => "Tower",
        "Town" => "Town",
        "Urzas" => "Urza's",
        _ => return None,
    })
}

/// The Lander ability searches its controller's library for up to one
/// basic land. Require the selected result to move tapped before shuffling.
pub(super) fn is_lander_search(instructions: &[ir::Instruction]) -> bool {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Search {
                    searcher: ir::PlayerRef::AbilityController,
                    library_owner: ir::PlayerRef::AbilityController,
                    top: None,
                    choices,
                    also,
                    either: false,
                    outside: false,
                },
            result,
        },
        rest @ ..,
    ] = instructions
    else {
        return false;
    };
    let [choice] = choices.as_slice() else {
        return false;
    };
    also.is_empty()
        && choice.constraints.is_empty()
        && matches!(choice.count, ir::Count::UpTo(ir::Expr::Constant(1)))
        && matches!(quality(choice), Some((Quality::BasicLand, true)))
        && matches!(tail(result,rest),Some((false,Destination::Battlefield {tapped:true},count)) if count==rest.len())
}

/// The instructions after the search: an optional reveal of the found
/// card, its move, and the shuffle of the library. Returns whether it is
/// revealed, where it goes and how many instructions these are.
fn tail(result: &ir::ResultId, rest: &[ir::Instruction]) -> Option<(bool, Destination, usize)> {
    selection_tail(result, rest, false)
}

/// Whether the next instruction shuffles and leaves the found cards out.
fn shuffled_around(result: &ir::ResultId, rest: &[ir::Instruction]) -> bool {
    matches!(
        rest.first(),
        Some(ir::Instruction::Effect {
            operation: ir::Operation::Shuffle {
                excluding: Some(ir::ObjectSet::Selected(found)),
                ..
            },
            ..
        }) if found.0 == result.0
    )
}

fn target_player(player: &ir::PlayerRef) -> bool {
    matches!(player, ir::PlayerRef::Target { slot, index: 0 } if slot.0 == 0)
}

fn selection_tail(
    result: &ir::ResultId,
    rest: &[ir::Instruction],
    targeted: bool,
) -> Option<(bool, Destination, usize)> {
    let operations = rest
        .iter()
        .map(|instruction| match instruction {
            ir::Instruction::Effect { operation, .. } => Some(operation),
            ir::Instruction::Group(..)
            | ir::Instruction::If { .. }
            | ir::Instruction::Optional { .. }
            | ir::Instruction::Repeatable(..)
            | ir::Instruction::ForEachPlayer { .. }
            | ir::Instruction::ChooseOne { .. }
            | ir::Instruction::RepeatableWithLimit { .. }
            | ir::Instruction::ForEachObject { .. }
            | ir::Instruction::ForEachPlayerInTurnOrder { .. }
            | ir::Instruction::ForEachPlayerInChosenOrder { .. } => None,
        })
        .take(3)
        .collect::<Vec<_>>();
    let selected = |objects: &ir::ObjectSet| matches!(objects, ir::ObjectSet::Selected(found) if found.0 == result.0);
    let (revealed, rest) = match operations.as_slice() {
        [Some(ir::Operation::Reveal { objects }), rest @ ..] if selected(objects) => (true, rest),
        rest => (false, rest),
    };
    let [
        Some(ir::Operation::Move {
            objects,
            destination,
            qualifiers,
        }),
        Some(ir::Operation::Shuffle {
            players: ir::PlayerSet::One(shuffler),
            excluding: None,
        }),
        ..,
    ] = rest
    else {
        return None;
    };
    let owner_shuffles = if targeted {
        target_player(shuffler)
    } else {
        matches!(shuffler, ir::PlayerRef::AbilityController)
    };
    if !owner_shuffles || !selected(objects) || !qualifiers.is_empty() {
        return None;
    }
    Some((
        revealed,
        move_destination(destination, targeted)?,
        usize::from(revealed) + 2,
    ))
}

pub(super) fn selected_destination(destination: &ir::MovementDestination) -> Option<Destination> {
    move_destination(destination, false)
}

fn move_destination(destination: &ir::MovementDestination, targeted: bool) -> Option<Destination> {
    Some(match destination {
        ir::MovementDestination::OwnersGraveyard(arrival)
            if arrival.counters.is_empty() && arrival.states.is_empty() =>
        {
            Destination::OwnersGraveyard
        }
        ir::MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp,
            arrival,
        } if arrival.counters.is_empty() && arrival.states.is_empty() => Destination::Exile,
        ir::MovementDestination::OwnersHand(arrival)
            if arrival.counters.is_empty() && arrival.states.is_empty() =>
        {
            Destination::OwnersHand
        }
        ir::MovementDestination::Battlefield {
            controller: ir::EntryController::Player(player),
            arrival,
        } if (matches!(player, ir::PlayerRef::AbilityController)
            || targeted && target_player(player))
            && arrival.controller.is_none()
            && arrival.counters.is_empty()
            && arrival.states.is_empty() =>
        {
            Destination::Battlefield {
                tapped: arrival.tapped,
            }
        }
        ir::MovementDestination::OwnersHand(..)
        | ir::MovementDestination::Hand { .. }
        | ir::MovementDestination::OwnersGraveyard(..)
        | ir::MovementDestination::Library { .. }
        | ir::MovementDestination::Exile { .. }
        | ir::MovementDestination::Battlefield { .. }
        | ir::MovementDestination::CommandZone(..)
        | ir::MovementDestination::Ante(..)
        | ir::MovementDestination::OwnersPlanarDeck { .. } => return None,
    })
}

/// The program of one supported search.
enum Shape {
    /// `SearchBasicLandToBattlefield`.
    BasicLand { tapped: bool },
    /// `SearchRegion` into the hand or onto the battlefield, with the cards
    /// the search may find when the ability names them.
    Region {
        destination: RegionKind,
        choice: Option<Box<crate::ResolutionObjectChoiceSpec>>,
    },
}

/// The supported shape for a search, or `None` when no shape applies.
fn shape(quality: &Quality, upto: bool, revealed: bool, destination: Destination) -> Option<Shape> {
    let choice = |card_types: Vec<crate::PermanentType>,
                  required_supertypes: Vec<String>,
                  required_subtypes: Vec<String>| {
        Box::new(crate::ResolutionObjectChoiceSpec {
            predicate: crate::TargetSpecPredicate::ZoneCards {
                zone: crate::AbilityZone::Library,
                card_types,
                required_supertypes,
                required_subtypes,
            },
            source_player: crate::TriggerPlayer::AbilityController,
            chooser: crate::TriggerPlayer::AbilityController,
            minimum: 0,
            maximum: 1,
            reveal: true,
        })
    };
    match (quality, destination) {
        (Quality::Any, Destination::OwnersHand) if !upto && !revealed => Some(Shape::Region {
            destination: RegionKind::Hand,
            choice: None,
        }),
        (Quality::BasicLand, Destination::OwnersHand) if upto && revealed => Some(Shape::Region {
            destination: RegionKind::Hand,
            choice: Some(choice(
                vec![crate::PermanentType::Land],
                vec!["Basic".to_owned()],
                Vec::new(),
            )),
        }),
        (Quality::Creature, Destination::OwnersHand) if upto && revealed => Some(Shape::Region {
            destination: RegionKind::Hand,
            choice: Some(choice(
                vec![crate::PermanentType::Creature],
                Vec::new(),
                Vec::new(),
            )),
        }),
        (Quality::BasicLand, Destination::Battlefield { tapped }) if upto && !revealed => {
            Some(Shape::BasicLand { tapped })
        }
        (Quality::LandSubtype(subtype), Destination::Battlefield { tapped: false })
            if upto && !revealed =>
        {
            Some(Shape::Region {
                destination: RegionKind::Battlefield,
                choice: Some(choice(Vec::new(), Vec::new(), vec![(*subtype).to_owned()])),
            })
        }
        (
            Quality::Any | Quality::BasicLand | Quality::Creature | Quality::LandSubtype(_),
            Destination::OwnersHand
            | Destination::Battlefield { .. }
            | Destination::Exile
            | Destination::OwnersGraveyard,
        ) => None,
    }
}

/// Search the controller's library using a typed eligibility predicate.
pub(super) fn to_hand(choice: crate::ResolutionObjectChoiceSpec) -> super::NodeBody {
    one_search(RegionKind::Hand, choice)
}

pub(super) fn to_battlefield(choice: crate::ResolutionObjectChoiceSpec) -> super::NodeBody {
    one_search(RegionKind::Battlefield, choice)
}

fn one_search(
    destination: RegionKind,
    choice: crate::ResolutionObjectChoiceSpec,
) -> super::NodeBody {
    let mut scope = Scope::default();
    emit(
        &mut scope,
        Shape::Region {
            destination,
            choice: Some(Box::new(choice)),
        },
    );
    let mut body =
        super::NodeBody::from_program(scope.emitter.finish(vizier_rules::ProgramKind::Resolution));
    body.object_choice = scope.object_choice.map(Box::new);
    body.single_library_search = true;
    body
}

/// The search, then the shuffle of the searched library.
fn emit(scope: &mut Scope, shape: Shape) {
    let player = scope.controller();
    match shape {
        Shape::BasicLand { tapped } => {
            let state = scope.emitter.register(ValueType::Bool);
            scope.emitter.push(Operation::ConstBool {
                out: state,
                value: tapped,
            });
            scope.emitter.require(Capability::RegionQuery);
            scope.emitter.require(Capability::ZoneMoveProposal);
            operation::apply(
                scope,
                ActionKind::SearchBasicLandToBattlefield,
                vec![player, state],
                MAXIMUM_BOUNDED_ITEMS,
            );
        }
        Shape::Region {
            destination,
            choice,
        } => {
            let library = movement::resolve_region(scope, RegionKind::Library, Some(player));
            let owner = (destination != RegionKind::Battlefield).then_some(player);
            let destination = movement::resolve_region(scope, destination, owner);
            let count = scope.emitter.constant(i64::from(
                choice.as_ref().map_or(1, |choice| choice.maximum),
            ));
            operation::apply(
                scope,
                ActionKind::SearchRegion,
                vec![player, player, library, destination, count],
                MAXIMUM_BOUNDED_ITEMS,
            );
            scope.object_choice = choice.map(|choice| *choice);
        }
    }
    operation::apply(
        scope,
        ActionKind::ShuffleLibrary,
        vec![player],
        MAXIMUM_BOUNDED_ITEMS,
    );
}

/// Finish the deployed search action only after its independently bound
/// reveal, hand move and shuffle operands have all been checked.
pub(super) fn finish_compound(
    scope: &mut Scope,
    players: &ir::PlayerSet,
    excluding: Option<&ir::ObjectSet>,
) -> bool {
    let Some(binding) = scope.compound_search.as_ref() else {
        return false;
    };
    if binding.step != SearchStep::Moved || !scope.emitter.body_is_empty() || excluding.is_some() {
        return false;
    }
    if let Some((owner, maximum)) = binding.target_exile {
        if !matches!(players, ir::PlayerSet::One(player) if target_player(player))
            || !scope.final_step
        {
            return false;
        }
        // This search uses the target's private library. The controller
        // selects one card per decision until the fixed count is reached.
        let controller = scope.controller();
        let library = movement::resolve_region(scope, RegionKind::Library, Some(owner));
        let exile = movement::resolve_region(scope, RegionKind::Exile, None);
        let count = scope.emitter.constant(i64::from(maximum));
        operation::apply(
            scope,
            ActionKind::SearchRegion,
            vec![owner, controller, library, exile, count],
            MAXIMUM_BOUNDED_ITEMS,
        );
        operation::apply(
            scope,
            ActionKind::ShuffleLibrary,
            vec![owner],
            MAXIMUM_BOUNDED_ITEMS,
        );
        scope
            .compound_search
            .as_mut()
            .expect("checked binding")
            .step = SearchStep::Complete;
        scope.single_library_search = true;
        return true;
    }
    if !matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) {
        return false;
    }
    let Some(choice) = scope.object_choice.take() else {
        return false;
    };
    scope
        .compound_search
        .as_mut()
        .expect("checked binding")
        .step = SearchStep::Complete;
    emit(
        scope,
        Shape::Region {
            destination: RegionKind::Hand,
            choice: Some(Box::new(choice)),
        },
    );
    scope.single_library_search = true;
    true
}

/// The shuffle of the library that a bound search looked through, after the
/// move of the found cards or before they go on top.
pub(super) fn shuffle_single(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
    excluding: Option<&ir::ObjectSet>,
) -> Lowered<()> {
    let depth = scope.emitter.depth();
    let Some(binding) = scope.search_single.as_mut() else {
        return Err(lowering.refuse("Operation", operation, UNRESUMABLE));
    };
    let selection =
        matches!(excluding, Some(ir::ObjectSet::Selected(result)) if result.0 == binding.result);
    let moved = binding.step == SearchStep::Moved;
    let remaining = selection
        && (binding.step == SearchStep::Revealed
            || (!binding.restricted && binding.step == SearchStep::Selected));
    if !matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) || !(remaining || (moved && excluding.is_none()))
        || binding.in_place.is_some_and(|place| place.depth != depth)
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("shuffle after a search step that is not modeled"),
        ));
    }
    binding.step = if remaining {
        SearchStep::ShuffledRemainder
    } else {
        SearchStep::Complete
    };
    let result = binding.result;
    // The moved cards are new objects (rule 400.7).
    let forget = !remaining && binding.in_place.is_some();
    let (objects, maximum) = scope.selections[&result];
    if forget {
        scope.selections.remove(&result);
    }
    let owner = scope.controller();
    let mut inputs = vec![owner];
    if selection {
        inputs.push(objects);
    }
    operation::apply(scope, ActionKind::ShuffleLibrary, inputs, maximum);
    Ok(())
}

/// The searches of the program before a block.
pub(super) struct BlockSearch {
    nested: bool,
    bound: bool,
    found: Option<u32>,
}

pub(super) fn enter_block(scope: &Scope) -> BlockSearch {
    BlockSearch {
        nested: scope.emitter.depth() > 0,
        bound: scope.search_single.is_some(),
        found: super::card_sets::searched_result(scope),
    }
}

/// The cards that a search of a block found are not defined after it, and the
/// search is complete there. So the other branch can search too. A search
/// that is not complete at the end of its block stays.
pub(super) fn leave_block(scope: &mut Scope, before: &BlockSearch) {
    if !before.nested {
        return;
    }
    if !before.bound
        && let Some(binding) = scope.search_single.as_ref()
        && binding.step == SearchStep::Complete
    {
        scope.searched_in_place |= binding.in_place.is_some();
        scope.selections.remove(&binding.result);
        scope.search_single = None;
    }
    let found = super::card_sets::searched_result(scope);
    if found != before.found
        && let Some(result) = found
    {
        scope.selections.remove(&result);
    }
}

/// The engine takes a search that waits in place from the program alone. It
/// cannot then take another decision made for the whole resolution.
pub(super) fn check_in_place(
    lowering: &mut Lowering,
    scope: &Scope,
    program: &ir::Program,
) -> Lowered<()> {
    let in_place = scope.searched_in_place
        || scope
            .search_single
            .as_ref()
            .is_some_and(|binding| binding.in_place.is_some());
    if in_place
        && (scope.object_choice.is_some()
            || scope.number_choice.is_some()
            || scope.controller_sacrifice.is_some()
            || scope.payment.is_some())
    {
        return Err(lowering.refuse("Program", program, UNRESUMABLE));
    }
    Ok(())
}

/// Whether these are the cards of a search that waits in place. They leave the
/// library only as `move_selection` allows, so no other mover can take them.
pub(super) fn found_in_place(scope: &Scope, objects: &ir::ObjectSet) -> bool {
    let ir::ObjectSet::Selected(result) = objects else {
        return false;
    };
    scope
        .search_single
        .as_ref()
        .is_some_and(|binding| binding.result == result.0 && binding.in_place.is_some())
}

/// Whether a search of this program found the cards of `result`.
pub(super) fn searched_selection(scope: &Scope, result: u32) -> bool {
    super::card_sets::searched_result(scope) == Some(result)
        || scope
            .search_single
            .as_ref()
            .is_some_and(|binding| binding.result == result)
}

/// Whether these are the found cards of a search that are still in the
/// library.
pub(super) fn found_in_library(scope: &Scope, objects: &ir::ObjectSet) -> bool {
    let ir::ObjectSet::Selected(result) = objects else {
        return false;
    };
    searched_selection(scope, result.0) && !found_cards_moved(scope, result.0)
}

/// Whether the move of a search that waits in place already took these cards
/// out of the library. They are new objects there (rule 400.7).
pub(super) fn found_cards_moved(scope: &Scope, result: u32) -> bool {
    scope.search_single.as_ref().is_some_and(|binding| {
        binding.result == result && binding.in_place.is_some() && binding.step == SearchStep::Moved
    })
}

/// Reorder the retained search result after shuffling the remaining library.
pub(super) fn reorder_single(scope: &mut Scope, operation: &ir::Operation) -> bool {
    let ir::Operation::ReorderLibrary {
        chooser: ir::PlayerRef::AbilityController,
        library_owner: ir::PlayerRef::AbilityController,
        objects: ir::ObjectSet::Selected(result),
        end: ir::SequenceEnd::Top,
        order: ir::CardOrder::Chosen,
    } = operation
    else {
        return false;
    };
    let depth = scope.emitter.depth();
    let Some(binding) = scope.search_single.as_mut() else {
        return false;
    };
    if binding.result != result.0
        || binding.step != SearchStep::ShuffledRemainder
        || binding.in_place.is_some_and(|place| place.depth != depth)
    {
        return false;
    }
    let Some(&(objects, maximum)) = scope.selections.get(&result.0) else {
        return false;
    };
    // The in-program choice does not collect a placement order. A second
    // decision is needed before more than one card can be put on top.
    if maximum != 1 {
        return false;
    }
    binding.step = SearchStep::Complete;
    // The card on top is a new object (rule 400.7).
    if binding.in_place.is_some() {
        scope.selections.remove(&result.0);
    }
    let owner = scope.controller();
    let edge = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: edge,
        value: false,
    });
    operation::apply(
        scope,
        ActionKind::ReorderLibraryObjects,
        vec![owner, objects, edge],
        maximum,
    );
    true
}

fn bind_target_search(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: &ir::ResultId,
    library_owner: &ir::PlayerRef,
    choice: &ir::SearchChoice,
) -> Lowered<bool> {
    if scope.resolution == Resolution::Triggered
        && scope.source_entry
        && let Some((maximum, true, None)) = quantity(choice)
        && choice.constraints.is_empty()
        && scope.emitter.body_is_empty()
        && scope.compound_search.is_none()
        && scope.instruction_library.is_none()
        && scope.object_choice.is_none()
    {
        scope.controller();
        let owner = super::players::lower_player(lowering, scope, library_owner)?;
        if !scope.emitter.library_player_target(owner) {
            return Err(lowering.refuse(
                "PlayerRef",
                library_owner,
                NodeCapability::Binding("library target"),
            ));
        }
        scope.compound_search = Some(super::bindings::SearchSingle {
            result: result.0,
            step: SearchStep::Selected,
            restricted: false,
            target_exile: Some((owner, maximum)),
            in_place: None,
        });
        return Ok(true);
    }
    Ok(false)
}

fn hand_exchange_search(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: &ir::ResultId,
    operation: &ir::Operation,
    optional: bool,
) -> Lowered<usize> {
    let Some(super::bindings::HandExchange::Moved {
        result: moved,
        player,
    }) = scope.hand_exchange
    else {
        unreachable!()
    };
    let ir::Operation::Search {
        searcher: ir::PlayerRef::AbilityController,
        library_owner,
        top: None,
        choices,
        also,
        either: false,
        outside: false,
    } = operation
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("hand exchange search"),
        ));
    };
    let [choice] = choices.as_slice() else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("hand exchange search choice"),
        ));
    };
    let owner = lowering.field("library_owner", |lowering| {
        super::players::lower_player(lowering, scope, library_owner)
    })?;
    if optional
        || owner != player
        || !also.is_empty()
        || !choice.constraints.is_empty()
        || !matches!(choice.filter, ir::ObjectFilter::Any)
        || !matches!(&choice.count, ir::Count::AsManyAsCan(ir::Expr::CountObjects(objects))
                if matches!(objects.as_ref(), ir::ObjectSet::TransitionWhere {
                    result, phase: ir::ObjectPhase::After, from: Some(ir::EventZone::Hand), to: Some(ir::EventZone::Library)
                } if result.0 == moved))
        || result.0 == u32::MAX
        || result.0 == moved
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("hand exchange search operands"),
        ));
    }
    scope.hand_exchange = Some(super::bindings::HandExchange::Searched {
        result: result.0,
        player,
    });
    Ok(1)
}

#[test]
fn target_hand_exchange_binds_move_receipt_to_private_search() {
    use super::CompilePath;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let text = "This artifact enters tapped.\n{1}, {T}, Sacrifice this artifact: Target opponent puts the cards from their hand on top of their library. Search that player's library for that many cards. That player puts those cards into their hand, then shuffles.";
    let source = super::tests::probe_source("Artifact", text);
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::SearchRegion,
                        ..
                    }
                )
            })
        })
        .unwrap();
    assert_eq!(ability.spec.targets.len(), 1);
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::SearchRegion, inputs, continuation_slot: Some(_), .. }
        if inputs.len() == 5 && inputs[0] != inputs[1])));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn target_hand_exchange_refuses_different_library_owner() {
    let mut scope = Scope::default();
    let opponent = scope.emitter.parameter(ValueType::Player);
    scope.bindings.bind_target(0, 0, opponent, false);
    let mut op: ir::Operation = serde_json::from_value(serde_json::json!({"kind":"Search","args":{
        "searcher":{"kind":"AbilityController"},"library_owner":{"kind":"Target","args":{"slot":0,"index":0}},
        "also":[],"either":false,"outside":false,"top":null,
        "choices":[{"constraints":[],"count":{"AsManyAsCan":{"kind":"CountObjects","args":{"kind":"TransitionWhere","args":{
            "result":0,"phase":"After","from":"Hand","to":"Library"}}}},"filter":{"kind":"Any"}}]
    }})).unwrap();
    let mut accepts = |operation: &ir::Operation| {
        scope.hand_exchange = Some(super::bindings::HandExchange::Moved {
            result: 0,
            player: opponent,
        });
        hand_exchange_search(
            &mut Lowering::default(),
            &mut scope,
            &ir::ResultId(1),
            operation,
            false,
        )
        .is_ok()
    };
    assert!(accepts(&op));
    let ir::Operation::Search { library_owner, .. } = &mut op else {
        unreachable!()
    };
    *library_owner = ir::PlayerRef::AbilityController;
    assert!(!accepts(&op));
}
