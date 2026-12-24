//! A library search that waits at its own instruction, among the other
//! instructions of its body (rules 608.2c and 701.23).
//!
//! The search only finds and binds the cards. The owner of each later
//! instruction lowers the reveal, the move and the shuffle, and the engine's
//! staged choice rule decides whether it can wait at that place.

use oracle_ir_grammar::model::ir;
use vizier_content_magic::bound_library_move::Destination;
use vizier_rules::{ActionKind, Operation, ValueType};

use super::super::bindings::{InPlaceSearch, Resolution, Scope, SearchSingle, SearchStep};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::{UNRESUMABLE, quantity, reveal_shuffle_top, tail};

/// Whether the reveal, move and shuffle of the found cards end the body, or
/// keep the card for the top of the library. Exiled cards can have a later
/// reader (rule 607.2a), so their owners keep their own shapes.
pub(super) fn ends_body(result: &ir::ResultId, rest: &[ir::Instruction]) -> bool {
    tail(result, rest).map_or_else(
        || reveal_shuffle_top(result, rest).is_some(),
        |(_, destination, consumed)| consumed == rest.len() || destination == Destination::Exile,
    )
}

/// Whether the trigger's own optional decision, made for its whole body,
/// takes this search.
pub(super) fn keeps_trigger_decision(
    lowering: &Lowering,
    scope: &Scope,
    choices: &[ir::SearchChoice],
    result: &ir::ResultId,
    rest: &[ir::Instruction],
) -> bool {
    // A source-entry or chapter body that ends with its search. The decision
    // names one card. It takes several cards for the battlefield only if their
    // quality alone makes the search owner bind them (rule 701.23b).
    let several_without_owner = matches!(choices, [choice]
        if matches!(quantity(choice), Some((maximum @ 2.., false, None))
            if super::super::search_quality::instruction(&choice.filter, maximum).is_none()))
        && matches!(
            tail(result, rest),
            Some((_, Destination::Battlefield { .. }, _))
        );
    let entry = (scope.source_entry || lowering.saga == super::super::saga::Scope::Chapter)
        && ends_body(result, rest)
        && !several_without_owner;
    // It can also take a basic land for the hand.
    let basic_to_hand = !scope.bindings.announces()
        && matches!(choices, [choice]
            if matches!(super::quality(choice), Some((super::Quality::BasicLand, true))))
        && matches!(
            tail(result, rest),
            Some((true, Destination::OwnersHand, consumed)) if consumed == rest.len()
        );
    // A description that the start-of-resolution decision cannot hold for
    // this destination waits in the program instead.
    // A card for a graveyard or for exile must be bound at its count.
    let required = matches!(
        tail(result, rest),
        Some((_, Destination::OwnersGraveyard | Destination::Exile, _))
    );
    let unheld = matches!(choices, [choice]
        if super::quality(choice).is_none()
            && super::selected_predicate(&choice.filter, true).is_none()
            && (reveal_shuffle_top(result, rest).is_some()
                || super::super::search_quality::bind(&choice.filter, 1, required).is_none()));
    // That decision takes no card to exile, so such a search asks in place.
    let exiles = !scope.optional_resolution
        && matches!(tail(result, rest), Some((_, Destination::Exile, _)));
    // Only a trigger that reads its source has that decision.
    scope.source_event && !unheld && !exiles && (entry || basic_to_hand)
}

/// Whether the search waits in its place. The other shapes give a whole body
/// to one decision, at its start.
pub(super) fn waits(
    lowering: &Lowering,
    scope: &Scope,
    result: &ir::ResultId,
    rest: &[ir::Instruction],
) -> bool {
    if scope.spell_mode {
        return false;
    }
    let among_others = !scope.emitter.body_is_empty() || !ends_body(result, rest);
    match scope.resolution {
        Resolution::Spell | Resolution::Activated => among_others,
        // Only a source-entry or chapter trigger takes the decision at the
        // start of its resolution.
        Resolution::Triggered => {
            among_others
                || !scope.source_entry && lowering.saga != super::super::saga::Scope::Chapter
        }
        Resolution::Other => false,
    }
}

/// Whether the owner of a waiting search takes every later use of the found
/// cards: a reveal, one move and the shuffle, or the card for the top of the
/// library.
fn owner_takes(
    scope: &Scope,
    result: &ir::ResultId,
    choice: &ir::SearchChoice,
    rest: &[ir::Instruction],
    maximum: u16,
) -> bool {
    let Some((revealed, destination, consumed)) = tail(result, rest) else {
        // The order of several cards for the top is a later decision.
        return maximum == 1 && reveal_shuffle_top(result, rest).is_some();
    };
    let depth = scope.emitter.depth();
    let place = InPlaceSearch {
        depth,
        ordered: maximum > 1 && destination == Destination::OwnersGraveyard,
        exile_ends: destination == Destination::Exile && consumed == rest.len(),
    };
    // A card with a stated quality is shown before it goes to the hand
    // (rule 701.23b).
    place.takes(depth, destination, maximum)
        && (destination != Destination::OwnersHand
            || revealed
            || matches!(choice.filter, ir::ObjectFilter::Any))
}

/// Bind the found cards at this place. The caller has checked that the
/// controller searches their own library for one choice.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: &ir::ResultId,
    operation: &ir::Operation,
    choice: &ir::SearchChoice,
    rest: &[ir::Instruction],
) -> Lowered<usize> {
    let refuse = |lowering: &mut Lowering, capability| {
        Err(lowering.refuse("Operation", operation, capability))
    };
    // One search binds the found set of a program. An earlier payment or
    // choice reads its objects at once, and the staged choice rule refuses a
    // later read of them.
    // The open search names the condition that a set of found cards lacks.
    if !choice.constraints.is_empty() {
        return super::super::open_search::lower(lowering, scope, result, operation);
    }
    if scope.object_choice.is_some()
        || scope.instruction_library.is_some()
        || scope.compound_search.is_some()
        || scope.search_single.is_some()
        || !scope.selections.is_empty()
    {
        // A choice among the found cards that moves some of them would
        // leave the others behind.
        if rest.iter().any(|next| {
            matches!(
                next,
                ir::Instruction::Effect {
                    operation: ir::Operation::ChooseObjects {
                        objects: ir::ObjectSet::Selected(found),
                        ..
                    },
                    ..
                } if found.0 == result.0
            )
        }) {
            return refuse(lowering, UNRESUMABLE);
        }
        return super::super::open_search::lower(lowering, scope, result, operation);
    }
    let Some((maximum, required, None)) = quantity(choice) else {
        return super::super::open_search::lower(lowering, scope, result, operation);
    };
    // A later use that the search owner does not take reads the found cards
    // of the open search.
    if !owner_takes(scope, result, choice, rest, maximum) {
        return super::super::open_search::lower(lowering, scope, result, operation);
    }
    let Some(mut filter) = super::super::search_quality::bind(&choice.filter, maximum, true) else {
        return super::super::open_search::lower(lowering, scope, result, operation);
    };
    filter.policy.require_count = required;
    // The owner of a graveyard orders the cards that arrive (rule 404.3).
    filter.policy.ordered = maximum > 1
        && matches!(
            tail(result, rest),
            Some((_, Destination::OwnersGraveyard, _))
        );
    let uses_x = filter
        .mana_value
        .as_ref()
        .is_some_and(vizier_content_magic::bound_library_search::ManaValueFilter::uses_chosen_x);
    if uses_x && !scope.variable_x {
        return refuse(
            lowering,
            NodeCapability::Engine("an X that this program does not hold"),
        );
    }
    let owner = scope.controller();
    let objects = scope.emitter.register(ValueType::ObjectSet);
    scope.selected_viewers = Some(scope.emitter.register(ValueType::PlayerSet));
    let chosen_x = if uses_x { scope.announced_x() } else { None };
    let first = scope.emitter.register(ValueType::Region).index;
    let Some(mut prefix) = filter.prefix(owner, owner, objects, first, chosen_x, None) else {
        return refuse(lowering, NodeCapability::Engine("library selection"));
    };
    let slot = scope.emitter.continuation();
    for operation in &mut prefix {
        if let Operation::ApplyAction {
            kind: ActionKind::BindLibrarySelection,
            continuation_slot,
            ..
        } = operation
        {
            *continuation_slot = Some(slot);
        }
    }
    super::declare_selection(scope);
    scope.emitter.push_numbered(prefix);
    scope.selections.insert(result.0, (objects, maximum));
    scope.search_single = Some(SearchSingle {
        result: result.0,
        step: SearchStep::Selected,
        target_exile: None,
        restricted: !matches!(choice.filter, ir::ObjectFilter::Any),
        in_place: Some(InPlaceSearch {
            depth: scope.emitter.depth(),
            ordered: filter.policy.ordered,
            exile_ends: matches!(
                tail(result, rest),
                Some((_, Destination::Exile, consumed)) if consumed == rest.len()
            ),
        }),
    });
    Ok(1)
}
