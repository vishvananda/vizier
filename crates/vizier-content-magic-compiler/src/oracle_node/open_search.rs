//! A search that no fixed shape takes (CR 701.23): the searcher chooses
//! among the cards of one library or of its top cards, or of several zones of
//! one player, that the description admits.
//!
//! The search only finds and binds the cards. The owner of each later
//! instruction lowers the reveal, the move and the shuffle. The description
//! is the one object predicate. With a stated quality the searcher can fail
//! to find in a hidden zone (rule 701.23b) and not in a public one; a number
//! alone must be found (rule 701.23d). No card of a hidden zone matches a
//! quality that is not defined (rule 701.23c).
//! Work: one scan of each searched zone, or of its top cards, for each
//! description.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk as _};
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, QueryKind, RegionKind, Register,
    SelectorKind, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow::accepted_payment;
use super::search::UNRESUMABLE;
use super::{card_choice, card_sets, choose_domain, movement, objects, paid, players, values};

/// Bind the found cards at this place. Returns the one consumed instruction.
///
/// Each description of a search finds its own cards, one question after the
/// other. No card is found for two descriptions (CR 701.23h).
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    result: &ir::ResultId,
    operation: &ir::Operation,
) -> Lowered<usize> {
    let search = parts(operation).map_err(|gap| lowering.refuse("Operation", operation, gap))?;
    let zones = Zones::of(&search).map_err(|gap| lowering.refuse("Operation", operation, gap))?;
    // A repeated spell mode cannot resume a private choice, and a fixed
    // search shape keeps the found set to itself.
    if scope.spell_mode
        || scope.instruction_library.is_some()
        || scope.compound_search.is_some()
        || scope.search_single.is_some()
    {
        return Err(lowering.refuse("Operation", operation, UNRESUMABLE));
    }
    let owner = lowering.field("library_owner", |lowering| {
        players::lower_player(lowering, scope, search.library_owner)
    })?;
    let chooser = lowering.field("searcher", |lowering| {
        players::lower_player(lowering, scope, search.searcher)
    })?;
    // "And/or": the searcher says whether to look through the library before
    // the search shows a card of it.
    let asked = zones
        .as_ref()
        .filter(|zones| zones.either)
        .map(|_| accepted_payment::ask(scope, chooser));
    let mut selections = Vec::with_capacity(search.choices.len());
    let top = search
        .top
        .map(|top| lowering.field("top", |lowering| values::nonnegative(lowering, scope, top)))
        .transpose()?;
    // The searcher looks through the hand of another player before the
    // choice shows a card of it (rule 701.23a).
    if zones.as_ref().is_some_and(|zones| zones.hand)
        && !matches!(search.library_owner, ir::PlayerRef::AbilityController)
    {
        look_through_hand(scope, chooser, owner);
    }
    for choice in search.choices {
        selections.push(selection(
            lowering,
            scope,
            operation,
            (chooser, owner, top),
            zones.as_ref().map(|zones| (zones, asked)),
            choice,
        )?);
    }
    scope
        .searched_owners
        .insert(result.0, search.library_owner.clone());
    card_sets::found(scope, result.0, &selections);
    if matches!(search.searcher, ir::PlayerRef::AbilityController) {
        card_sets::searched_by_controller(scope, result.0);
    }
    if zones.is_some() {
        card_sets::searched_library(scope, result.0, asked);
    }
    Ok(1)
}

/// Whether the search goes through the library: the searcher's answer, or a
/// new constant for each reader. A constant that a pick and a later step both
/// read is a register that the waiting pick could have written, and the
/// rebuild refuses it.
fn library_included(scope: &mut Scope, asked: Option<Register>) -> Register {
    asked.unwrap_or_else(|| card_sets::boolean(scope, true))
}

/// The zones besides the library that one search looks through.
struct Zones {
    graveyard: bool,
    hand: bool,
    either: bool,
}

impl Zones {
    /// `None` is a search of the library alone. The searcher looks through
    /// their own zones; the view of another player's hand has no root.
    fn of(search: &Parts<'_>) -> Result<Option<Self>, NodeCapability> {
        if search.also.is_empty() {
            if search.either {
                return Err(NodeCapability::Engine("search of more than one zone"));
            }
            return Ok(None);
        }
        if !matches!(search.searcher, ir::PlayerRef::AbilityController) {
            return Err(NodeCapability::Engine("search of another player's zones"));
        }
        let mut zones = Self {
            graveyard: false,
            hand: false,
            either: search.either,
        };
        for zone in search.also {
            match zone {
                ir::EventZone::Graveyard => zones.graveyard = true,
                ir::EventZone::Hand => zones.hand = true,
                ir::EventZone::Library
                | ir::EventZone::Battlefield
                | ir::EventZone::Exile
                | ir::EventZone::Stack
                | ir::EventZone::Command
                | ir::EventZone::Ante
                | ir::EventZone::Outside
                | ir::EventZone::PlanarDeck => {
                    return Err(NodeCapability::Engine("search of more than one zone"));
                }
            }
        }
        Ok(Some(zones))
    }
}

fn look_through_hand(scope: &mut Scope, viewer: Register, owner: Register) {
    let random = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: random,
        value: false,
    });
    super::operation::apply(
        scope,
        ActionKind::InspectHand,
        vec![viewer, owner, random],
        1,
    );
}

/// The candidates and the count of one description.
fn selection(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    (chooser, owner, top): (Register, Register, Option<Register>),
    zones: Option<(&Zones, Option<Register>)>,
    choice: &ir::SearchChoice,
) -> Lowered<card_sets::Selection> {
    let constraints = choose_domain::constraints(lowering, &choice.constraints)?;
    if constraints.at_random {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("random search"),
        ));
    }
    let (count, required) = count_of(choice, zones.map(|(zones, _)| zones))
        .map_err(|gap| lowering.refuse("Operation", operation, gap))?;
    let test = lowering.field("filter", |lowering| {
        card_choice::card_filter(lowering, scope, &choice.filter)
    })?;
    let (amount, maximum) = if let Some(count) = count {
        let maximum = if let ir::Expr::Constant(count) = count {
            u16::try_from(*count)
                .ok()
                .filter(|count| (1..=MAXIMUM_BOUNDED_ITEMS).contains(count))
                .unwrap_or(MAXIMUM_BOUNDED_ITEMS)
        } else {
            MAXIMUM_BOUNDED_ITEMS
        };
        let amount = lowering.field("count", |lowering| {
            values::nonnegative(lowering, scope, count)
        })?;
        (amount, maximum)
    } else {
        let all = scope.emitter.constant(i64::from(MAXIMUM_BOUNDED_ITEMS));
        (all, MAXIMUM_BOUNDED_ITEMS)
    };
    // The cards of hidden zones, and of the others.
    // A search of the top cards looks through those alone.
    let defined = defining_card(scope, &choice.filter);
    if defined.is_some() && (top.is_some() || zones.is_some()) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("search of this form by a number of a discarded card"),
        ));
    }
    let top = top.or_else(|| defined.map(|card| all_or_none(scope, card)));
    let mut hidden = match top {
        Some(count) => {
            let library = movement::resolve_region(scope, RegionKind::Library, Some(owner));
            objects::top_cards(scope, library, count, MAXIMUM_BOUNDED_ITEMS)
        }
        None => region_cards(scope, RegionKind::Library, owner),
    };
    let mut shown = None;
    let mut every = None;
    if let Some((zones, asked)) = zones {
        // A card of a hidden zone need not be found (rule 701.23b). With
        // "and/or" nothing need be found, so the hand is with the others.
        if zones.hand && !zones.either {
            let hand = region_cards(scope, RegionKind::Hand, owner);
            hidden = card_sets::union(scope, hidden, hand);
        }
        let others = if zones.graveyard {
            let mut cards = region_cards(scope, RegionKind::Graveyard, owner);
            if zones.hand && zones.either {
                let hand = region_cards(scope, RegionKind::Hand, owner);
                cards = card_sets::union(scope, cards, hand);
            }
            Some(cards)
        } else {
            zones
                .either
                .then(|| region_cards(scope, RegionKind::Hand, owner))
        };
        // A number alone counts the cards of every zone together, and it
        // must be found (rule 701.23d).
        if let Some(others) = others
            && matches!(choice.count, ir::Count::AsManyAsCan(_))
        {
            hidden = card_sets::union(scope, hidden, others);
        } else if let Some(others) = others
            && matches!(choice.count, ir::Count::All)
        {
            every = Some(objects::select_matching(
                lowering,
                scope,
                others,
                MAXIMUM_BOUNDED_ITEMS,
                test.clone(),
            )?);
        } else if let Some(others) = others {
            let others = objects::select_matching(
                lowering,
                scope,
                others,
                MAXIMUM_BOUNDED_ITEMS,
                test.clone(),
            )?;
            shown = Some((others, library_included(scope, asked)));
        }
    }
    let hidden = objects::select_matching(lowering, scope, hidden, MAXIMUM_BOUNDED_ITEMS, test)?;
    let hidden = choose_domain::allowed(scope, hidden, constraints);
    let shown = shown.map(|(open, include)| {
        let open = choose_domain::allowed(scope, open, constraints);
        (open, include)
    });
    let test = if let Some(test) = constraints.test {
        if every.is_some() {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("condition on cards that a search must find"),
            ));
        }
        let offered = shown.map_or(hidden, |(open, _)| card_sets::union(scope, hidden, open));
        choose_domain::test_operands(lowering, scope, offered, test)?
    } else {
        Vec::new()
    };
    Ok(card_sets::Selection {
        test,
        chooser,
        owner,
        candidates: hidden,
        amount,
        maximum,
        required,
        ordered: false,
        open: shown,
        every,
    })
}

/// The stated count, and whether a card must be found. In a search of several
/// zones that answer is for the cards of the public zone alone.
fn count_of<'a>(
    choice: &'a ir::SearchChoice,
    zones: Option<&Zones>,
) -> Result<(Option<&'a ir::Expr>, bool), NodeCapability> {
    // A condition on the set is a stated quality too.
    let any = matches!(choice.filter, ir::ObjectFilter::Any) && choice.constraints.is_empty();
    match &choice.count {
        // "A card" must be found where all can see it; "up to" a greater
        // number is a free choice.
        ir::Count::UpTo(count) => Ok((
            Some(count),
            zones.is_some_and(|zones| {
                zones.graveyard && !zones.either && matches!(count, ir::Expr::Constant(1))
            }),
        )),
        ir::Count::AsManyAsCan(count) if any && zones.is_none_or(|zones| !zones.either) => {
            Ok((Some(count), true))
        }
        // In the library alone a card of a stated quality need not be found
        // (rule 701.23b).
        ir::Count::Exactly(count) | ir::Count::AsManyAsCan(count) if !any && zones.is_none() => {
            Ok((Some(count), false))
        }
        // Among hidden cards "all" is a free choice too (rule 701.23b). The
        // matching cards of a public zone are found without one.
        ir::Count::All if zones.is_none_or(|zones| !zones.either) => Ok((None, false)),
        ir::Count::AnyNumber => Ok((None, false)),
        ir::Count::All
        | ir::Count::AsManyAsCan(_)
        | ir::Count::Exactly(_)
        | ir::Count::AtLeast(_)
        | ir::Count::Between { .. }
        | ir::Count::PerPlayer { .. } => {
            Err(NodeCapability::Engine("search for this number of cards"))
        }
    }
}

/// The discarded card whose numbers the description reads, as a set. The set is
/// empty if the card went unseen to a hidden zone, and then its values are not
/// defined (rule 701.9c).
fn defining_card(scope: &Scope, filter: &ir::ObjectFilter) -> Option<Register> {
    struct Discarded<'a> {
        scope: &'a Scope,
        found: Option<Register>,
    }
    impl Visitor for Discarded<'_> {
        fn expr(&mut self, value: &ir::Expr) -> bool {
            if let ir::Expr::ObjectProperty { object, .. } = value {
                self.found = self
                    .found
                    .or_else(|| paid::discarded_card(self.scope, object));
            }
            self.found.is_none()
        }
    }
    let mut card = Discarded { scope, found: None };
    filter.walk(&mut card);
    card.found
}

/// The number of library cards that the search can match: none if the card
/// that defines the quality is not in the set, and otherwise all of them.
fn all_or_none(scope: &mut Scope, card: Register) -> Register {
    let known = values::query_int(scope, QueryKind::ObjectSetSize, card);
    let all = scope.emitter.constant(i64::from(MAXIMUM_BOUNDED_ITEMS));
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedMultiply {
        out,
        left: known,
        right: all,
    });
    out
}

/// Every card of one zone of a player.
fn region_cards(scope: &mut Scope, kind: RegionKind, owner: Register) -> Register {
    let region = movement::resolve_region(scope, kind, Some(owner));
    let cards = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: cards,
        selector: SelectorKind::ObjectsInRegion,
        inputs: vec![region],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    cards
}

/// The parts of one search node.
struct Parts<'a> {
    searcher: &'a ir::PlayerRef,
    library_owner: &'a ir::PlayerRef,
    /// The number of top cards of the library that the search is limited to.
    top: Option<&'a ir::Expr>,
    choices: &'a [ir::SearchChoice],
    also: &'a [ir::EventZone],
    either: bool,
}

/// The parts of a search of a whole library and the zones with it.
fn parts(operation: &ir::Operation) -> Result<Parts<'_>, NodeCapability> {
    let ir::Operation::Search {
        searcher,
        library_owner,
        top,
        choices,
        also,
        either,
        outside,
    } = operation
    else {
        return Err(UNRESUMABLE);
    };
    if *outside {
        Err(NodeCapability::Engine("search outside the game"))
    } else if top.is_some() && !also.is_empty() {
        Err(NodeCapability::Engine("search of this part of a library"))
    } else {
        Ok(Parts {
            searcher,
            library_owner,
            top: top.as_ref(),
            choices,
            also,
            either: *either,
        })
    }
}

/// A search of one whole library for one description.
pub(super) fn one_library(
    operation: &ir::Operation,
) -> Result<(&ir::PlayerRef, &ir::PlayerRef, &ir::SearchChoice), NodeCapability> {
    let search = parts(operation)?;
    if search.top.is_some() {
        Err(NodeCapability::Engine("search of this part of a library"))
    } else if search.either || !search.also.is_empty() {
        Err(NodeCapability::Engine("search of more than one zone"))
    } else if let [choice] = search.choices {
        Ok((search.searcher, search.library_owner, choice))
    } else {
        Err(NodeCapability::Engine(
            "one found card for each description",
        ))
    }
}

/// Whether the search states more than one description or more than one zone,
/// so that no fixed search shape takes it.
pub(super) fn only_open(operation: &ir::Operation) -> bool {
    matches!(
        operation,
        ir::Operation::Search { choices, also, top, .. }
            if choices.len() > 1
                || !also.is_empty()
                || top.is_some()
                || choices.iter().any(|choice| !choice.constraints.is_empty())
    )
}
