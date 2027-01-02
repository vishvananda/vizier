//! The library or hand cards that one instruction looked at or revealed, held
//! in a register for the later instructions (CR 401.5, 402.3, 701.20).
//!
//! Each instruction works by itself. `LookAt` and `Reveal` write a set,
//! `ChooseObjects` writes the chosen cards, `Move` and `ReorderLibrary` read a
//! set. A card that no instruction moved stays where it was seen, so the rest
//! is the set without the registers that earlier moves read.
//!
//! Work: one scan of one hand or of one top segment for each player, then one
//! pass over those cards for each read. No read scans a whole library.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    Operation, ProposalKind, RegionKind, Register, SELECTED_OBJECTS_CAPTURE, SelectorKind,
    ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::operation::{apply, propose};
use super::{card_choice, choose_domain, library_decisions, movement, objects, players, values};

/// The card sets of one program.
#[derive(Debug, Default)]
pub(super) struct CardSets {
    /// Looked-at and revealed sets, by the result of the instruction.
    sets: BTreeMap<u32, CardSet>,
    /// The results of the choices among these cards.
    choices: BTreeSet<u32>,
    /// Registers that earlier instructions moved out of a set.
    moved: Vec<Register>,
    /// What one instruction moved or placed, by its result.
    placed: BTreeMap<u32, Register>,
    /// The set register that the current instruction read last.
    read: Option<Register>,
    /// The sets that one move took as a whole. Their cards have new
    /// identities, so the old ones name nothing (rule 400.7).
    spent: BTreeSet<u32>,
    /// The block depth of the deepest branch that moved cards of a set.
    branch: Option<usize>,
    /// The result and the bound of the found cards of an open library search.
    searched: Option<(u32, u16)>,
    /// The found cards of the searches that the controller made.
    searched_by_controller: Vec<Register>,
    /// The cards of other choices that earlier instructions moved.
    moved_choices: Vec<Register>,
    /// The block depth of the deepest branch that moved the cards of a choice.
    choice_branch: Option<usize>,
    /// The result of a search of several zones, and whether it went through
    /// the library.
    looked_in_library: Option<(u32, ThroughLibrary)>,
    /// A move did not read the set that names its cards.
    unsure: bool,
    /// Sets of before a top card left its library. A read of "that card"
    /// keeps what it was; no other read of these sets is exact.
    departed: BTreeSet<u32>,
    /// Public single library cards that a draw or mill could have moved.
    /// Their information reads keep the observed incarnation; ordinary set
    /// reads still select only cards in the original zone.
    possibly_drawn: BTreeSet<u32>,
    /// The results of the choices whose cards all players saw.
    shown: BTreeSet<u32>,
    /// The hands that an earlier instruction showed, until a draw adds cards.
    seen_hands: Vec<SeenHand>,
    /// The player who chose from their own targeted hand, by set register.
    selected_hands: BTreeMap<u16, Register>,
}

#[derive(Debug)]
struct SeenHand {
    /// The printed players, and the printed filter of a narrowed reveal. The
    /// AST types have no equality, so their data form is compared.
    players: serde_json::Value,
    /// The cards that a narrowed reveal showed; `None` is the whole hand.
    shown: Option<serde_json::Value>,
    /// All players saw it, and not the ability's controller alone.
    public: bool,
}

/// Remember that the hand of `players` was shown: to all players, or to the
/// ability's controller alone (rules 701.16a and 701.20a).
pub(super) fn saw_hand(
    scope: &mut Scope,
    players: &ir::PlayerSet,
    shown: Option<&ir::ObjectFilter>,
    public: bool,
) {
    let Ok(players) = serde_json::to_value(players) else {
        return;
    };
    let shown = match shown.map(serde_json::to_value) {
        Some(Ok(shown)) => Some(shown),
        // A filter without a data form names no shown cards.
        Some(Err(_)) => return,
        None => None,
    };
    scope.card_sets.seen_hands.push(SeenHand {
        players,
        shown,
        public,
    });
}

/// Whether the chooser saw each card of the hand of `players` that `filter`
/// describes.
pub(super) fn hand_seen(
    scope: &Scope,
    players: &ir::PlayerSet,
    filter: &ir::ObjectFilter,
    controller: bool,
) -> bool {
    if scope.card_sets.seen_hands.is_empty() {
        return false;
    }
    let (Ok(players), Ok(filter)) = (serde_json::to_value(players), serde_json::to_value(filter))
    else {
        return false;
    };
    scope.card_sets.seen_hands.iter().any(|seen| {
        seen.players == players
            && seen.shown.as_ref().is_none_or(|shown| *shown == filter)
            && (seen.public || controller)
    })
}

#[derive(Debug)]
struct CardSet {
    /// The one player whose zone holds the cards. A set from the libraries of
    /// several players has none.
    owner: Option<Register>,
    /// `Library` or `Hand`.
    zone: RegionKind,
    cards: Cards,
    /// Only the ability's controller saw the cards.
    private: bool,
    /// The instruction takes at most one card, so "that card" names it.
    single: bool,
    /// The last operation that the instruction of the set had emitted, after
    /// which its cards can be read before any later instruction moves them.
    seen_at: Option<Box<Operation>>,
    /// The cards that ended a walk of a library.
    walk: Option<Walked>,
}

#[derive(Debug)]
struct Walked {
    /// The revealed cards that the description of the walk admits.
    admitted: Register,
    /// The walk ends at the first such card, so "that card" names it.
    one: bool,
    /// The printed description. The AST types have no equality, so their
    /// data form is compared.
    filter: serde_json::Value,
}

#[derive(Debug)]
enum Cards {
    Held(Register),
    /// A look at a fixed number of cards. The read of them is added after the
    /// look only when a later instruction names them.
    Seen {
        look: Box<Operation>,
        count: Register,
        maximum: u16,
    },
    /// A look at a whole hand, read in the same way.
    Hand {
        look: Box<Operation>,
    },
}

/// What a nested block starts with.
pub(super) struct Entry {
    sets: BTreeSet<u32>,
    choices: BTreeSet<u32>,
    placed: BTreeSet<u32>,
    spent: BTreeSet<u32>,
    shown: BTreeSet<u32>,
    moved: usize,
    moved_choices: usize,
}

impl CardSets {
    pub(super) fn enter(&self) -> Entry {
        Entry {
            sets: self.sets.keys().copied().collect(),
            choices: self.choices.clone(),
            placed: self.placed.keys().copied().collect(),
            spent: self.spent.clone(),
            shown: self.shown.clone(),
            moved: self.moved.len(),
            moved_choices: self.moved_choices.len(),
        }
    }

    /// What the branches before this point left unknown.
    pub(super) fn marks(&self) -> (Option<usize>, Option<usize>) {
        (self.branch, self.choice_branch)
    }

    /// A register of a nested block is not defined after it. A move in that
    /// block leaves the rest unknown for the instructions after the block;
    /// the other branch, at the same depth, still knows it.
    pub(super) fn leave(&mut self, entry: &Entry, depth: usize) {
        self.sets.retain(|result, _| entry.sets.contains(result));
        self.possibly_drawn
            .retain(|result| entry.sets.contains(result));
        self.choices.retain(|result| entry.choices.contains(result));
        self.placed
            .retain(|result, _| entry.placed.contains(result));
        self.spent.retain(|result| entry.spent.contains(result));
        self.shown.retain(|result| entry.shown.contains(result));
        if self.moved.len() > entry.moved {
            self.moved.truncate(entry.moved);
            self.branch = self.branch.max(Some(depth));
        }
        if self.moved_choices.len() > entry.moved_choices {
            self.moved_choices.truncate(entry.moved_choices);
            self.choice_branch = self.choice_branch.max(Some(depth));
        }
    }
}

/// A move of a top card was emitted that commits before the next instruction
/// (rule 608.2c). Any set of before it can hold that card.
pub(super) fn left_by_top_move(scope: &mut Scope) {
    let libraries = scope
        .card_sets
        .sets
        .iter()
        .filter(|(_, set)| set.zone == RegionKind::Library)
        .map(|(result, _)| *result);
    scope.card_sets.departed.extend(libraries);
}

/// Bind last-known reads of a publicly revealed top card at the move. The
/// selector of the move may use a different register from the reveal.
pub(super) fn mark_public_top_departure(scope: &mut Scope, owner: Register) {
    let cards: Vec<_> = scope
        .card_sets
        .sets
        .values()
        .filter_map(|set| {
            if set.owner == Some(owner)
                && set.zone == RegionKind::Library
                && set.single
                && !set.private
                && let Cards::Held(cards) = &set.cards
            {
                Some(*cards)
            } else {
                None
            }
        })
        .collect();
    for cards in cards {
        scope.emitter.mark_straight_departure(cards);
    }
}

/// Whether all players saw the cards that the choice of this result took.
pub(super) fn shown(scope: &Scope, result: u32) -> bool {
    scope.card_sets.shown.contains(&result)
}

/// A draw or a mill takes cards from libraries. A set from several libraries
/// has no one zone to test, so no later read of it is exact.
pub(super) fn left_by_draw(scope: &mut Scope) {
    scope.card_sets.seen_hands.clear();
    let public_single = scope
        .card_sets
        .sets
        .iter()
        .filter(|(_, set)| {
            set.zone == RegionKind::Library && set.owner.is_some() && !set.private && set.single
        })
        .map(|(result, _)| *result);
    scope.card_sets.possibly_drawn.extend(public_single);
    let shared = scope
        .card_sets
        .sets
        .iter()
        .filter(|(_, set)| set.owner.is_none())
        .map(|(result, _)| *result);
    scope.card_sets.departed.extend(shared);
}

/// "That card" of a looked-at or revealed set of one. After the card left its
/// library this is the card that was seen, with what it was (rule 608.2h).
pub(super) fn read_one(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Register>> {
    if let ir::ObjectSet::Observed(result) = objects
        && (scope.card_sets.departed.contains(&result.0)
            || scope.card_sets.possibly_drawn.contains(&result.0))
        && !scope.card_sets.spent.contains(&result.0)
    {
        return Some(held(lowering, scope, objects, result.0));
    }
    read(lowering, scope, objects)
}

/// Whether the instruction of `result` looked at or revealed at most one card.
pub(super) fn holds_one(scope: &Scope, result: u32) -> bool {
    scope
        .card_sets
        .sets
        .get(&result)
        .is_some_and(|set| set.single)
}

/// Whether `objects` narrows a looked-at or revealed set of at most one card.
pub(super) fn narrows_one(scope: &Scope, objects: &ir::ObjectSet) -> bool {
    stopped_at(scope, objects).is_some() && matches!(objects, ir::ObjectSet::Matching { .. })
        || root(scope, objects).is_some_and(|set| set.single)
}

/// The set that `objects` narrows, when it names looked-at or revealed cards.
fn root<'a>(scope: &'a Scope, objects: &ir::ObjectSet) -> Option<&'a CardSet> {
    if let ir::ObjectSet::Observed(result) = objects {
        return scope.card_sets.sets.get(&result.0);
    }
    // "Cards revealed this way" and "choose from it": the cards of a hand
    // that an instruction showed or looked at, or the library cards that
    // all players saw (rule 701.20b).
    if let ir::ObjectSet::Recorded(result) = objects {
        return scope
            .card_sets
            .sets
            .get(&result.0)
            .filter(|set| matches!(set.zone, RegionKind::Hand) || !set.private);
    }
    // "Cards revealed this way" after the only reveal of a hand.
    if let ir::ObjectSet::Earlier {
        what: ir::EarlierObjects::Revealed,
        by: None,
    } = objects
    {
        let mut shown = scope.card_sets.sets.values().filter(|set| !set.private);
        let only = shown.next()?;
        return (shown.next().is_none() && matches!(only.zone, RegionKind::Hand)).then_some(only);
    }
    if let ir::ObjectSet::InZone { objects, zone } = objects {
        return root(scope, objects).filter(|set| is_zone(set.zone, zone));
    }
    if let ir::ObjectSet::Matching { objects, .. } | ir::ObjectSet::Difference { objects, .. } =
        objects
    {
        return root(scope, objects);
    }
    None
}

/// The look that the cards come from.
pub(super) fn observed_result(objects: &ir::ObjectSet) -> Option<u32> {
    if let ir::ObjectSet::Observed(result) = objects {
        return Some(result.0);
    }
    if let ir::ObjectSet::InZone { objects, .. }
    | ir::ObjectSet::Matching { objects, .. }
    | ir::ObjectSet::Difference { objects, .. } = objects
    {
        return observed_result(objects);
    }
    None
}

/// Whether the printed zone is the one where the cards of a set were seen.
fn is_zone(seen: RegionKind, printed: &ir::EventZone) -> bool {
    matches!(
        (seen, printed),
        (RegionKind::Library, ir::EventZone::Library) | (RegionKind::Hand, ir::EventZone::Hand)
    )
}

/// The instruction result whose whole set `objects` names.
fn whole(objects: &ir::ObjectSet) -> Option<u32> {
    if let ir::ObjectSet::Observed(result) | ir::ObjectSet::Recorded(result) = objects {
        return Some(result.0);
    }
    if let ir::ObjectSet::InZone {
        objects,
        zone: ir::EventZone::Library | ir::EventZone::Hand,
    } = objects
    {
        return whole(objects);
    }
    None
}

/// The register of a set of looked-at or revealed cards, or of what an earlier
/// instruction moved out of one. `None` is another set.
pub(super) fn read(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Register>> {
    let placed = if let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::Before,
    } = objects
    {
        scope.card_sets.placed.get(&result.0).copied()
    } else {
        None
    };
    if let Some(placed) = placed {
        return Some(Ok(placed));
    }
    // The same cards in another zone are the business of the move's arrivals.
    if let ir::ObjectSet::InZone {
        objects: inner,
        zone,
    } = objects
        && root(scope, inner).is_some_and(|set| !is_zone(set.zone, zone))
    {
        return Some(Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("looked-at cards after a move"),
        )));
    }
    if let Some(matched) = super::library_top::matched(lowering, scope, objects) {
        return Some(matched);
    }
    root(scope, objects)?;
    let set = narrow(lowering, scope, objects);
    if let Ok(set) = set {
        scope.card_sets.read = Some(set);
    }
    Some(set)
}

fn narrow(lowering: &mut Lowering, scope: &mut Scope, set: &ir::ObjectSet) -> Lowered<Register> {
    let depth = scope.emitter.depth();
    if let Some(rest) = still_there(lowering, scope, set) {
        return rest;
    }
    if scope.card_sets.unsure || scope.card_sets.branch.is_some_and(|branch| depth < branch) {
        return Err(lowering.refuse(
            "ObjectSet",
            set,
            NodeCapability::Engine("cards that one branch moved"),
        ));
    }
    if let ir::ObjectSet::Earlier { .. } = set
        && scope.card_sets.moved.is_empty()
        && let Some(&CardSet {
            cards: Cards::Held(cards),
            ..
        }) = root(scope, set)
    {
        return Ok(cards);
    }
    if let ir::ObjectSet::Observed(result) | ir::ObjectSet::Recorded(result) = set {
        if scope.card_sets.spent.contains(&result.0) || scope.card_sets.departed.contains(&result.0)
        {
            return Err(lowering.refuse(
                "ObjectSet",
                set,
                NodeCapability::Engine("looked-at cards after a move"),
            ));
        }
        let mut cards = held(lowering, scope, set, result.0)?;
        for index in 0..scope.card_sets.moved.len() {
            let moved = scope.card_sets.moved[index];
            cards = choose_domain::without(scope, cards, moved);
        }
        // A card that left its zone names nothing here (rule 400.7).
        if let Some((Some(owner), zone)) = scope
            .card_sets
            .sets
            .get(&result.0)
            .map(|set| (set.owner, set.zone))
        {
            cards = in_zone(scope, zone, owner, cards);
        }
        return Ok(cards);
    }
    // An explicit zone intersection asks what actually stayed, including
    // a card prohibited from entering (rule 101.2). The attempted move is
    // not a receipt. Test only the observed identities, never a new window.
    if let ir::ObjectSet::InZone {
        objects,
        zone: ir::EventZone::Library,
    } = set
        && let ir::ObjectSet::Observed(result) = objects.as_ref()
        && public_libraries(scope, objects)
        && !scope.card_sets.moved.is_empty()
        && !scope.card_sets.spent.contains(&result.0)
        && !scope.card_sets.departed.contains(&result.0)
    {
        let seen = held(lowering, scope, objects, result.0)?;
        return super::each_player_choice::gather_by_player(
            lowering,
            scope,
            &ir::PlayerSet::All,
            |_, scope, owner| Ok(in_zone(scope, RegionKind::Library, owner, seen)),
        );
    }
    if let ir::ObjectSet::InZone { objects, zone } = set
        && root(scope, objects).is_some_and(|set| is_zone(set.zone, zone))
    {
        return narrow(lowering, scope, objects);
    }
    if let ir::ObjectSet::Matching { objects, filter } = set {
        if let Some(drawn) = matching_when_seen(lowering, scope, set, objects, filter) {
            return drawn;
        }
        let cards = narrow(lowering, scope, objects)?;
        let test = lowering.field("filter", |lowering| {
            card_choice::card_filter(lowering, scope, filter)
        })?;
        return objects::select_matching(lowering, scope, cards, MAXIMUM_BOUNDED_ITEMS, test);
    }
    if let ir::ObjectSet::Difference { objects, excluding } = set {
        let cards = narrow(lowering, scope, objects)?;
        return exclude(lowering, scope, cards, excluding);
    }
    Err(lowering.refuse("ObjectSet", set, NodeCapability::Slot("card set")))
}

/// "If it's still in your library": after a branch moved them or not, the
/// cards of a looked-at set that are still in the zone of one player are read
/// from the game, so what the branch did need not be known (rule 400.7).
/// `None` is another set, or no such branch.
fn still_there(
    lowering: &mut Lowering,
    scope: &mut Scope,
    node: &ir::ObjectSet,
) -> Option<Lowered<Register>> {
    let depth = scope.emitter.depth();
    if scope.card_sets.unsure || scope.card_sets.branch.is_none_or(|branch| depth >= branch) {
        return None;
    }
    let ir::ObjectSet::InZone { objects, zone } = node else {
        return None;
    };
    let result = whole(objects)?;
    if scope.card_sets.spent.contains(&result) || scope.card_sets.departed.contains(&result) {
        return None;
    }
    let set = scope.card_sets.sets.get(&result)?;
    let (Some(owner), of) = (set.owner, set.zone) else {
        return None;
    };
    if !is_zone(of, zone) {
        return None;
    }
    Some(held(lowering, scope, node, result).map(|cards| in_zone(scope, of, owner, cards)))
}

/// The revealed cards of several players that the filter takes, after a draw
/// took some of them. The filter reads what a card is, so the cards are taken
/// where they were revealed (rules 608.2c and 608.2h). `None` is another set.
fn matching_when_seen(
    lowering: &mut Lowering,
    scope: &mut Scope,
    node: &ir::ObjectSet,
    objects: &ir::ObjectSet,
    filter: &ir::ObjectFilter,
) -> Option<Lowered<Register>> {
    let result = whole(objects)?;
    if !scope.card_sets.departed.contains(&result) || scope.card_sets.spent.contains(&result) {
        return None;
    }
    filtered_when_seen(lowering, scope, node, result, filter)
}

/// The cards of a set that all saw and that the description admits, taken
/// where they were seen.
fn filtered_when_seen(
    lowering: &mut Lowering,
    scope: &mut Scope,
    node: &ir::ObjectSet,
    result: u32,
    filter: &ir::ObjectFilter,
) -> Option<Lowered<Register>> {
    let set = scope
        .card_sets
        .sets
        .get(&result)
        .filter(|set| !set.private)?;
    let (Cards::Held(cards), Some(seen_at)) = (&set.cards, &set.seen_at) else {
        return None;
    };
    let (cards, seen_at) = (*cards, seen_at.clone());
    scope.emitter.open_block();
    let chosen = lowering
        .field("filter", |lowering| {
            card_choice::card_filter(lowering, scope, filter)
        })
        .and_then(|test| {
            objects::select_matching(lowering, scope, cards, MAXIMUM_BOUNDED_ITEMS, test)
        });
    let reads = scope.emitter.close_block();
    Some(chosen.and_then(|chosen| {
        if scope.emitter.insert_after(&seen_at, reads) {
            Ok(chosen)
        } else {
            Err(lowering.refuse(
                "ObjectSet",
                node,
                NodeCapability::Binding("cards seen in another branch"),
            ))
        }
    }))
}

/// The cards of `set` that are not in `excluding`.
fn exclude(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: Register,
    excluding: &ir::ObjectSet,
) -> Lowered<Register> {
    if let ir::ObjectSet::Union(parts) = excluding {
        let mut cards = set;
        for part in parts {
            cards = exclude(lowering, scope, cards, part)?;
        }
        return Ok(cards);
    }
    // "The rest" leaves out what an earlier instruction moved or placed. Its
    // register names the cards as they were seen, and a card that left the
    // zone is not in the set any more (rule 400.7).
    let chosen = chosen_cards(scope, excluding)
        .map(|(cards, _)| cards)
        .or_else(|| {
            // The cards as they were seen name what a move took, before and
            // after it.
            let result = if let ir::ObjectSet::Transition {
                result,
                phase: ir::ObjectPhase::Before,
            } = excluding
            {
                result.0
            } else {
                super::move_results::arrival_source(excluding)?.0
            };
            scope.card_sets.placed.get(&result).copied()
        });
    let excluded = if let Some(chosen) = chosen {
        chosen
    } else if let Some(cards) = read(lowering, scope, excluding) {
        cards?
    } else if let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::Before,
    } = excluding
        && let Some(departed) = super::performed::departed(scope, result.0, None)
    {
        // The record names each moved card as it was seen.
        departed
    } else {
        return Err(lowering.refuse(
            "ObjectSet",
            excluding,
            NodeCapability::Engine("record of the cards that the rest leaves out"),
        ));
    };
    Ok(choose_domain::without(scope, set, excluded))
}

/// The one card revealed by the only public reveal in this program so far
/// (rule 608.2h). `None` if zero or several sets were revealed, or if that
/// reveal can hold more than one card.
pub(super) fn only_revealed(scope: &Scope) -> Option<Register> {
    let mut revealed = scope.card_sets.sets.values().filter(|set| !set.private);
    let only = revealed.next()?;
    if revealed.next().is_some() || !only.single {
        return None;
    }
    match only.cards {
        Cards::Held(cards) => Some(cards),
        Cards::Seen { .. } | Cards::Hand { .. } => None,
    }
}

/// "That card" of a walk that ends at its first admitted card, when the
/// walk is all that this program has revealed. `None` otherwise, where a
/// later reveal could be the nearer referent.
fn only_found(scope: &Scope) -> Option<Register> {
    let mut shown = scope.card_sets.sets.values().filter(|set| !set.private);
    let walk = shown.next()?.walk.as_ref()?;
    (shown.next().is_none() && walk.one).then_some(walk.admitted)
}

/// The set of at most one card that "the found card" or "that revealed card"
/// names after a walk or a reveal of one card (rule 608.2h).
pub(super) fn named_card(scope: &Scope, what: &ir::EarlierObjects) -> Option<Register> {
    if matches!(what, ir::EarlierObjects::Found) {
        only_found(scope)
    } else if matches!(what, ir::EarlierObjects::Revealed) {
        only_revealed(scope).or_else(|| only_found(scope))
    } else {
        None
    }
}

/// The register and the bound of a choice among looked-at or revealed cards.
fn chosen_cards(scope: &Scope, objects: &ir::ObjectSet) -> Option<(Register, u16)> {
    let ir::ObjectSet::Selected(result) = objects else {
        return None;
    };
    if !scope.card_sets.choices.contains(&result.0) {
        return None;
    }
    scope.selections.get(&result.0).copied()
}

/// The cards of several choices among looked-at or revealed cards, as in
/// "reveal a creature card and/or a land card from among them". `None` when a
/// part is no such choice.
pub(super) fn chosen_union(scope: &mut Scope, objects: &ir::ObjectSet) -> Option<Register> {
    let ir::ObjectSet::Union(parts) = objects else {
        return None;
    };
    let choices: Vec<Register> = parts
        .iter()
        .map(|part| chosen_cards(scope, part).map(|(cards, _)| cards))
        .collect::<Option<_>>()?;
    choices
        .into_iter()
        .reduce(|all, next| union(scope, all, next))
}

/// The members of the first set and then those of the second.
pub(super) fn union(scope: &mut Scope, first: Register, second: Register) -> Register {
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::ObjectSetUnion,
        inputs: vec![first, second],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

/// The register that holds the whole set of one instruction.
fn held(
    lowering: &mut Lowering,
    scope: &mut Scope,
    node: &ir::ObjectSet,
    result: u32,
) -> Lowered<Register> {
    let Some(set) = scope.card_sets.sets.get(&result) else {
        return Err(lowering.refuse(
            "ObjectSet",
            node,
            NodeCapability::Engine("looked-at cards that no register holds here"),
        ));
    };
    let owner = set.owner;
    let (look, segment) = match &set.cards {
        Cards::Held(cards) => return Ok(*cards),
        Cards::Seen {
            look,
            count,
            maximum,
        } => (look.clone(), Some((*count, *maximum))),
        Cards::Hand { look } => (look.clone(), None),
    };
    let Some(owner) = owner else {
        return Err(lowering.refuse(
            "ObjectSet",
            node,
            NodeCapability::Engine("looked-at cards that no register holds here"),
        ));
    };
    scope.emitter.open_block();
    let cards = if let Some((count, maximum)) = segment {
        let library = movement::resolve_region(scope, RegionKind::Library, Some(owner));
        objects::top_cards(scope, library, count, maximum)
    } else {
        hand_cards(scope, owner)
    };
    let reads = scope.emitter.close_block();
    if !scope.emitter.insert_after(&look, reads) {
        return Err(lowering.refuse(
            "ObjectSet",
            node,
            NodeCapability::Binding("cards seen in another branch"),
        ));
    }
    if let Some(set) = scope.card_sets.sets.get_mut(&result) {
        set.cards = Cards::Held(cards);
    }
    Ok(cards)
}

/// Record a private look at a fixed number of cards, whose instruction the
/// caller has just emitted.
pub(super) fn looked(scope: &mut Scope, owner: Register, count: Register, maximum: u16) {
    let Some(result) = scope.result.filter(|result| *result != u32::MAX) else {
        return;
    };
    let Some(look) = scope.emitter.current_block().last().cloned() else {
        return;
    };
    scope.card_sets.sets.insert(
        result,
        CardSet {
            owner: Some(owner),
            zone: RegionKind::Library,
            cards: Cards::Seen {
                look: Box::new(look),
                count,
                maximum,
            },
            private: true,
            single: maximum == 1,
            seen_at: None,
            walk: None,
        },
    );
}

/// Every card of one hand. Work: one visit of each card of that hand.
pub(super) fn hand_cards(scope: &mut Scope, owner: Register) -> Register {
    let hand = movement::resolve_region(scope, RegionKind::Hand, Some(owner));
    let cards = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: cards,
        selector: SelectorKind::ObjectsInRegion,
        inputs: vec![hand],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    cards
}

/// Record a private look at one hand, whose instruction the caller has just
/// emitted.
pub(super) fn looked_at_hand(scope: &mut Scope, owner: Register) {
    let Some(result) = scope.result.filter(|result| *result != u32::MAX) else {
        return;
    };
    let Some(look) = scope.emitter.current_block().last().cloned() else {
        return;
    };
    scope.card_sets.sets.insert(
        result,
        CardSet {
            owner: Some(owner),
            zone: RegionKind::Hand,
            cards: Cards::Hand {
                look: Box::new(look),
            },
            private: true,
            single: false,
            seen_at: None,
            walk: None,
        },
    );
}

/// Record the hand that the current instruction revealed to all players.
pub(super) fn revealed_whole_hand(scope: &mut Scope, owner: Register, cards: Register) {
    record(scope, Some(owner), RegionKind::Hand, cards, false, false);
}

fn record(
    scope: &mut Scope,
    owner: Option<Register>,
    zone: RegionKind,
    cards: Register,
    private: bool,
    single: bool,
) {
    let Some(result) = scope.result.filter(|result| *result != u32::MAX) else {
        return;
    };
    let seen_at = scope.emitter.current_block().last().cloned().map(Box::new);
    scope.card_sets.sets.insert(
        result,
        CardSet {
            owner,
            zone,
            cards: Cards::Held(cards),
            private,
            single,
            seen_at,
            walk: None,
        },
    );
}

/// Record the cards that the current instruction revealed with a walk of one
/// library, and those of them that ended it.
pub(super) fn walked(
    scope: &mut Scope,
    owner: Register,
    revealed: Register,
    admitted: Register,
    one: bool,
    filter: &ir::ObjectFilter,
) {
    record(
        scope,
        Some(owner),
        RegionKind::Library,
        revealed,
        false,
        false,
    );
    let Some(result) = scope.result else {
        return;
    };
    if let Some(set) = scope.card_sets.sets.get_mut(&result)
        && let Ok(filter) = serde_json::to_value(filter)
    {
        set.walk = Some(Walked {
            admitted,
            one,
            filter,
        });
    }
}

/// The set of a walk that `objects` names whole, or narrowed to a
/// description: the set and whether that description is the walk's own.
fn walk_of<'a>(scope: &'a Scope, objects: &ir::ObjectSet) -> Option<(&'a Walked, u32, bool)> {
    let (result, filter) = if let ir::ObjectSet::Observed(result) = objects {
        (result.0, None)
    } else if let ir::ObjectSet::Matching { objects, filter } = objects
        && let ir::ObjectSet::Observed(result) = objects.as_ref()
    {
        (result.0, Some(filter))
    } else {
        return None;
    };
    let walk = scope.card_sets.sets.get(&result)?.walk.as_ref()?;
    let own = filter.is_none_or(|filter| {
        serde_json::to_value(filter).is_ok_and(|filter| filter == walk.filter)
    });
    Some((walk, result, own))
}

/// "That card" of a walk that ends at its first admitted card: the card, with
/// what it was when it was revealed (rule 608.2h).
pub(super) fn stopped_at(scope: &Scope, objects: &ir::ObjectSet) -> Option<Register> {
    let (walk, _, own) = walk_of(scope, objects)?;
    (own && walk.one).then_some(walk.admitted)
}

/// The cards "revealed this way", for a count. A later move takes no card
/// out of that number (rule 608.2h). `None` is another set.
pub(super) fn revealed_by_walk(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Register>> {
    let (walk, result, own) = walk_of(scope, objects)?;
    let admitted = walk.admitted;
    let ir::ObjectSet::Matching { filter, .. } = objects else {
        let set = scope.card_sets.sets.get(&result)?;
        let Cards::Held(revealed) = set.cards else {
            return None;
        };
        return Some(Ok(revealed));
    };
    if own {
        return Some(Ok(admitted));
    }
    filtered_when_seen(lowering, scope, objects, result, filter)
}

/// A spell's look that the fixed private continuation claimed before it saw
/// the next instruction. That instruction is not the continuation's, so the
/// look is an ordinary one and later instructions read its cards.
pub(super) fn adopt_look(scope: &mut Scope, stage: library_decisions::Stage) -> bool {
    let library_decisions::Stage::Observed { result, look } = stage else {
        return false;
    };
    scope.library_decision = None;
    let viewer = scope.controller();
    let count = scope.emitter.constant(i64::from(look));
    apply(
        scope,
        ActionKind::InspectLibraryTop,
        vec![viewer, viewer, count],
        look,
    );
    let outer = scope.result.replace(result);
    looked(scope, viewer, count, look);
    scope.result = outer;
    true
}

/// Whether the objects are top cards of the library of the controller.
pub(super) fn own_library_top(objects: &ir::ObjectSet) -> bool {
    top_segment(objects).is_some_and(|(owner, _)| matches!(owner, ir::PlayerRef::AbilityController))
}

/// The player whose top library cards the objects are.
pub(super) fn library_top_of(objects: &ir::ObjectSet) -> Option<&ir::PlayerRef> {
    top_segment(objects).map(|(owner, _)| owner)
}

/// The top segment of one player's library, with its count.
fn top_segment(objects: &ir::ObjectSet) -> Option<(&ir::PlayerRef, &ir::Expr)> {
    let ir::ObjectSet::Take {
        objects,
        count,
        from: ir::SequenceEnd::Top,
    } = objects
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(owner),
                zone: ir::EventZone::Library,
            },
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::Any,
    } = objects.as_ref()
    else {
        return None;
    };
    Some((owner, count))
}

/// The cards of one top segment. A count that is read when the instruction
/// runs gives at most the cards that are there (rule 609.3).
fn select_segment(
    lowering: &mut Lowering,
    scope: &mut Scope,
    owner: &ir::PlayerRef,
    count: &ir::Expr,
) -> Lowered<(Register, Register)> {
    let player = players::lower_player(lowering, scope, owner)?;
    let maximum = if let ir::Expr::Constant(count) = count {
        let Some(count) = u16::try_from(*count)
            .ok()
            .filter(|count| (1..=MAXIMUM_BOUNDED_ITEMS).contains(count))
        else {
            return Err(lowering.refuse(
                "Expr",
                &ir::Expr::Constant(*count),
                NodeCapability::Engine("literal top count outside the bounded range"),
            ));
        };
        count
    } else {
        MAXIMUM_BOUNDED_ITEMS
    };
    let amount = values::nonnegative(lowering, scope, count)?;
    let library = movement::resolve_region(scope, RegionKind::Library, Some(player));
    Ok((player, objects::top_cards(scope, library, amount, maximum)))
}

/// The controller looks at a computed number of cards. A fixed number keeps
/// the look by count, which `looked` records.
pub(super) fn look(
    lowering: &mut Lowering,
    scope: &mut Scope,
    viewer: Register,
    objects: &ir::ObjectSet,
) -> Option<Lowered<()>> {
    // A selection grants sight of its members only. In particular this must
    // not mark the entire hand as seen for a later choice (402.3, 701.16a).
    if let Some((holder, cards, maximum)) = selected_hand(scope, objects) {
        apply(
            scope,
            ActionKind::InspectHand,
            vec![viewer, holder, cards],
            maximum,
        );
        return Some(Ok(()));
    }
    if let ir::ObjectSet::LibraryTops(ir::PlayerSet::All) = objects {
        look_at_tops(scope, viewer);
        return Some(Ok(()));
    }
    if face_down_permanents(objects) {
        return Some(look_at_face_down(lowering, scope, viewer, objects));
    }
    let (owner, count) = top_segment(objects)?;
    if matches!(count, ir::Expr::Constant(_)) {
        return None;
    }
    Some(
        select_segment(lowering, scope, owner, count).map(|(player, cards)| {
            apply(
                scope,
                ActionKind::InspectLibraryTop,
                vec![viewer, player, cards],
                MAXIMUM_BOUNDED_ITEMS,
            );
            record(
                scope,
                Some(player),
                RegionKind::Library,
                cards,
                true,
                matches!(count, ir::Expr::Constant(1)),
            );
        }),
    )
}

/// "Face-down creatures": permanents whose faces are hidden (rule 708.5).
fn face_down_permanents(objects: &ir::ObjectSet) -> bool {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(parts),
    } = objects
    else {
        return false;
    };
    parts
        .iter()
        .any(|part| matches!(part, ir::ObjectFilter::State(ir::ObjectState::FaceDown)))
}

/// The viewer learns the face of each permanent of the set. Work: the
/// permanents of the set.
fn look_at_face_down(
    lowering: &mut Lowering,
    scope: &mut Scope,
    viewer: Register,
    objects: &ir::ObjectSet,
) -> Lowered<()> {
    let lowered = lowering.field("objects", |lowering| {
        super::zone_groups::lower_objects(lowering, scope, objects)
    })?;
    let super::objects::Objects::Set(set, _) = lowered else {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("private look at these objects"),
        ));
    };
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    let target = super::objects::as_target(scope, item);
    apply(scope, ActionKind::InspectObject, vec![viewer, target], 1);
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: set,
        item,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
    Ok(())
}

/// Look at the top card of each player's library. Work: one card for each
/// player.
fn look_at_tops(scope: &mut Scope, viewer: Register) {
    let recipients = players::turn_order(scope);
    let tops = top_of_each(scope, recipients, 1);
    let player = scope.emitter.register(ValueType::Player);
    let count = scope.emitter.constant(1);
    scope.emitter.open_block();
    apply(
        scope,
        ActionKind::InspectLibraryTop,
        vec![viewer, player, count],
        1,
    );
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: recipients,
        item: player,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
    record(scope, None, RegionKind::Library, tops, true, false);
}

/// The top `count` cards of the library of each of these players.
fn top_of_each(scope: &mut Scope, recipients: Register, count: u16) -> Register {
    let count = scope.emitter.constant(i64::from(count));
    let cards = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: cards,
        selector: SelectorKind::TopLibraryCardsOfPlayers,
        inputs: vec![recipients, count],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    cards
}

/// The number of top cards of every player's library that `objects` names.
fn shared_segment(objects: &ir::ObjectSet) -> Option<u16> {
    if let ir::ObjectSet::LibraryTops(ir::PlayerSet::All) = objects {
        return Some(1);
    }
    let ir::ObjectSet::Take {
        objects,
        count: ir::Expr::Constant(count),
        from: ir::SequenceEnd::Top,
    } = objects
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::All,
                zone: ir::EventZone::Library,
            },
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::Any,
    } = objects.as_ref()
    else {
        return None;
    };
    u16::try_from(*count)
        .ok()
        .filter(|count| (1..=MAXIMUM_BOUNDED_ITEMS).contains(count))
}

/// Each library contributes a segment to the same public observation. Read
/// every amount with its loop player bound before proposing any effect (rules
/// 608.2e and 608.2h). Only the gathered register escapes the loop.
pub(super) fn reveal_each(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let [
        ir::Instruction::Effect {
            operation: ir::Operation::Reveal { objects },
            result,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (owner, count) = top_segment(objects)?;
    if !matches!(owner, ir::PlayerRef::Bound(id) if id.0 == binding)
        || !matches!(domain, ir::PlayerSet::All)
        || scope.paying_cost
        || scope.loop_player.is_some()
        || !super::scan::orders_known(scope)
    {
        return None;
    }
    let cards = if let ir::Expr::Constant(amount) = count {
        let count = u16::try_from(*amount)
            .ok()
            .filter(|count| (1..=MAXIMUM_BOUNDED_ITEMS).contains(count))?;
        let players = players::turn_order(scope);
        Ok(top_of_each(scope, players, count))
    } else {
        super::each_player_choice::gather_by_player(lowering, scope, domain, |l, scope, item| {
            scope.loop_player = Some((binding, item));
            let segment = select_segment(l, scope, owner, count);
            scope.loop_player = None;
            segment.map(|(_, cards)| cards)
        })
    };
    Some(cards.map(|cards| revealed_in_libraries(scope, result.0, cards)))
}

/// Show the cards that all players revealed from their libraries by the
/// instruction `result`, as one public set.
pub(super) fn revealed_in_libraries(scope: &mut Scope, result: u32, cards: Register) {
    show(scope, cards);
    let outer = scope.result.replace(result);
    record(scope, None, RegionKind::Library, cards, false, false);
    scope.result = outer;
}

/// A public observation across libraries has no single zone owner. Each
/// member is still an actual card in the observation's original library.
pub(super) fn public_libraries(scope: &Scope, objects: &ir::ObjectSet) -> bool {
    root(scope, objects)
        .is_some_and(|set| !set.private && set.owner.is_none() && set.zone == RegionKind::Library)
}

/// Show cards to all players. The cards stay where they are (rule 701.20b).
pub(super) fn show(scope: &mut Scope, cards: Register) {
    let viewers = players::turn_order(scope);
    propose(
        scope,
        ProposalKind::Reveal,
        Capability::RevealProposal,
        &[cards, viewers],
    );
}

/// Reveal cards that a register holds, or the top cards of a library. `None`
/// is another set.
pub(super) fn reveal(
    lowering: &mut Lowering,
    scope: &mut Scope,
    revealed: &ir::ObjectSet,
) -> Option<Lowered<()>> {
    if let Some(result) = super::objects::chosen_result(revealed)
        && scope.card_sets.choices.contains(&result)
    {
        let (cards, _) = scope.selections.get(&result).copied()?;
        show(scope, cards);
        scope.card_sets.shown.insert(result);
        return Some(Ok(()));
    }
    if root(scope, revealed).is_some() {
        let cards = read(lowering, scope, revealed)?;
        return Some(cards.map(|cards| {
            show(scope, cards);
            if matches!(revealed, ir::ObjectSet::LibraryTops(_)) {
                scope.revealed_tops = Some(cards);
            }
            if let ir::ObjectSet::Observed(result) = revealed
                && let Some(set) = scope.card_sets.sets.get_mut(&result.0)
            {
                set.private = false;
            }
        }));
    }
    if let ir::ObjectSet::LibraryTops(of) = revealed
        && !matches!(of, ir::PlayerSet::All)
    {
        let tops = super::library_tops::lower(lowering, scope, revealed, of);
        return Some(tops.map(|tops| {
            if let objects::Objects::Set(cards, _) = tops {
                show(scope, cards);
                record(scope, None, RegionKind::Library, cards, false, false);
            }
        }));
    }
    if let Some(count) = shared_segment(revealed) {
        let recipients = players::turn_order(scope);
        let cards = top_of_each(scope, recipients, count);
        show(scope, cards);
        record(scope, None, RegionKind::Library, cards, false, false);
        scope.revealed_tops = Some(cards);
        return Some(Ok(()));
    }
    let (owner, count) = top_segment(revealed)?;
    Some(
        select_segment(lowering, scope, owner, count).map(|(player, cards)| {
            show(scope, cards);
            record(
                scope,
                Some(player),
                RegionKind::Library,
                cards,
                false,
                matches!(count, ir::Expr::Constant(1)),
            );
        }),
    )
}

/// "That player reveals three cards from their hand": the named cards of one
/// hand are shown and held as a revealed set (rules 701.20a and 608.2d).
pub(super) fn reveal_from_hand(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::RevealFromHand {
        actor,
        cards: printed,
        count,
        at_random,
    } = operation
    else {
        unreachable!("the caller selects RevealFromHand");
    };
    reveal_hand_part(lowering, scope, actor, printed, count.as_ref(), *at_random)
}

/// Show the cards of one hand that `printed` describes. The owner chooses
/// them when a count leaves a choice, and chance draws them when the
/// instruction says "at random". Work: one test for each card of the hand.
pub(super) fn reveal_hand_part(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    printed: &ir::ObjectFilter,
    count: Option<&ir::Expr>,
    at_random: bool,
) -> Lowered<()> {
    let ir::PlayerSet::One(actor) = players else {
        return Err(lowering.refuse(
            "PlayerSet",
            players,
            NodeCapability::Engine("each of several players reveals cards of their hand"),
        ));
    };
    let owner = lowering.field("actor", |lowering| {
        players::lower_player(lowering, scope, actor)
    })?;
    let hand = hand_cards(scope, owner);
    let test = lowering.field("cards", |lowering| {
        card_choice::card_filter(lowering, scope, printed)
    })?;
    let matching = objects::select_matching(lowering, scope, hand, MAXIMUM_BOUNDED_ITEMS, test)?;
    let shown = if let Some(count) = count {
        let count = ir::Count::AsManyAsCan(count.clone());
        let amount = lowering.field("count", |lowering| {
            choose_domain::amount(lowering, scope, &count)
        })?;
        if at_random {
            choose_domain::draw(lowering, scope, &count, matching, amount)?
        } else {
            super::choose::select_counted(scope, owner, matching, amount.register, amount.required)
        }
    } else {
        saw_hand(scope, players, Some(printed), true);
        matching
    };
    show(scope, shown);
    let single = matches!(count, Some(ir::Expr::Constant(1)));
    record(scope, Some(owner), RegionKind::Hand, shown, false, single);
    Ok(())
}

/// A choice among looked-at or revealed cards (rules 608.2c, 608.2d). Only
/// the chooser gets the candidates, and no card gives no request. `None` is
/// another domain.
pub(super) fn choose(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    choice: &super::choose::Choice<'_>,
) -> Option<Lowered<()>> {
    let (owner, zone, private) = {
        let set = root(scope, choice.objects)?;
        (set.owner, set.zone, set.private)
    };
    // A choice among library cards of one owner is the library selection. The
    // other cards are objects that the chooser sees.
    let library = owner.filter(|_| matches!(zone, RegionKind::Library));
    let from_hand = matches!(zone, RegionKind::Hand);
    Some(choose_cards(
        lowering, scope, operation, choice, library, private, from_hand,
    ))
}

fn choose_cards(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    choice: &super::choose::Choice<'_>,
    owner: Option<Register>,
    private: bool,
    from_hand: bool,
) -> Lowered<()> {
    // Only "the chosen cards" can name a choice without a result number, and
    // only while the program has one such choice.
    let Some(result) = scope
        .result
        .filter(|result| *result != u32::MAX || !scope.selections.contains_key(result))
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("choice result"),
        ));
    };
    let own_look = observed_result(choice.objects)
        .is_some_and(|result| scope.visitor_sees(choice.player, result));
    if private
        && !own_look
        && (!matches!(choice.player, ir::PlayerRef::AbilityController)
            || scope.piles.another_looked())
    {
        return Err(lowering.refuse(
            "PlayerRef",
            choice.player,
            NodeCapability::Engine("choice among cards another player looked at"),
        ));
    }
    let mut constraints = lowering.field("constraints", |lowering| {
        choose_domain::constraints(lowering, choice.constraints)
    })?;
    let chooser = lowering.field("player", |lowering| {
        choose_domain::chooser(lowering, scope, choice.player)
    })?;
    let chooser = chooser.register;
    let candidates = lowering.field("objects", |lowering| {
        read(lowering, scope, choice.objects).unwrap_or_else(|| {
            Err(lowering.refuse(
                "ObjectSet",
                choice.objects,
                NodeCapability::Engine("looked-at cards that no register holds here"),
            ))
        })
    })?;
    let candidates = if let Some(owner) = owner {
        in_zone(scope, RegionKind::Library, owner, candidates)
    } else {
        candidates
    };
    let amount = lowering.field("count", |lowering| {
        choose_domain::counted(
            lowering,
            scope,
            choice.count,
            choice.objects,
            &mut constraints,
        )
    })?;
    let candidates = choose_domain::allowed(scope, candidates, constraints);
    let chosen = if constraints.at_random {
        choose_domain::draw(lowering, scope, choice.count, candidates, amount)?
    } else if let Some(owner) = owner.filter(|_| private || constraints.test.is_none()) {
        // A choice among the cards of a library is private to the chooser.
        let test = match constraints.test {
            Some(test) => choose_domain::test_operands(lowering, scope, candidates, test)?,
            None => Vec::new(),
        };
        select(
            scope,
            &Selection {
                test,
                chooser,
                owner,
                candidates,
                amount: amount.register,
                maximum: amount.maximum,
                required: amount.required,
                ordered: false,
                open: None,
                every: None,
            },
        )
    } else if let Some(test) = constraints.test {
        choose_domain::select_tested(lowering, scope, chooser, candidates, amount, test)?
    } else {
        super::choose::select_counted(scope, chooser, candidates, amount.register, amount.required)
    };
    scope.selections.insert(result, (chosen, amount.maximum));
    scope.offered.insert(result, candidates);
    scope.card_sets.choices.insert(result);
    if from_hand {
        scope
            .selection_origins
            .insert(result, super::return_after::Origin::Hand);
    }
    if !private {
        scope.card_sets.shown.insert(result);
    }
    Ok(())
}

#[derive(Clone)]
pub(super) struct Selection {
    pub(super) chooser: Register,
    pub(super) owner: Register,
    pub(super) candidates: Register,
    pub(super) amount: Register,
    pub(super) maximum: u16,
    pub(super) required: bool,
    pub(super) ordered: bool,
    /// The cards of other zones that the same search offers, and whether the
    /// searcher also looks through the library. `candidates` are then the
    /// cards of hidden zones, and `required` holds only for these others.
    pub(super) open: Option<(Register, Register)>,
    /// The cards of a public zone that the search finds without a choice.
    pub(super) every: Option<Register>,
    /// The operands of the test that the whole answer meets, or none.
    pub(super) test: Vec<Register>,
}

/// The choice of a library search, bound as its instruction's result.
pub(super) fn found(scope: &mut Scope, result: u32, selections: &[Selection]) {
    let mut maximum = 0_u16;
    let mut taken = None;
    for selection in selections {
        let candidates = match taken {
            Some(taken) => choose_domain::without(scope, selection.candidates, taken),
            None => selection.candidates,
        };
        let open = selection.open.map(|(open, include)| {
            let open = match taken {
                Some(taken) => choose_domain::without(scope, open, taken),
                None => open,
            };
            (open, include)
        });
        let chosen = select(
            scope,
            &Selection {
                candidates,
                open,
                ..selection.clone()
            },
        );
        let chosen = match selection.every {
            Some(every) => union(scope, chosen, every),
            None => chosen,
        };
        taken = Some(match taken {
            Some(taken) => union(scope, taken, chosen),
            None => chosen,
        });
        maximum = maximum
            .saturating_add(selection.maximum)
            .min(MAXIMUM_BOUNDED_ITEMS);
    }
    let Some(chosen) = taken else {
        return;
    };
    let domain = selections
        .iter()
        .flat_map(|selection| {
            std::iter::once(selection.candidates)
                .chain(selection.open.map(|(open, _)| open))
                .chain(selection.every)
        })
        .collect();
    scope.searched_domains.insert(result, domain);
    scope.selections.insert(result, (chosen, maximum));
    scope.card_sets.choices.insert(result);
    scope.card_sets.searched = Some((result, maximum));
}

/// Record that the controller made the search of `result`, and so looked at
/// the found cards (rule 701.23a).
pub(super) fn searched_by_controller(scope: &mut Scope, result: u32) {
    if let Some((found, _)) = scope.selections.get(&result).copied() {
        scope.card_sets.searched_by_controller.push(found);
    }
}

/// Whether `set` holds cards that the controller found in a search.
pub(super) fn found_by_controller(scope: &Scope, set: Register) -> bool {
    scope.card_sets.searched_by_controller.contains(&set)
}

/// Whether this program searched one library and no other zone.
pub(super) fn searched_one_library(scope: &Scope) -> bool {
    scope.card_sets.searched.is_some() && scope.card_sets.looked_in_library.is_none()
}

/// Record whether the search of several zones went through the library.
pub(super) fn searched_library(scope: &mut Scope, result: u32, asked: Option<Register>) {
    let through = asked.map_or(ThroughLibrary::Unasked, ThroughLibrary::Asked);
    scope.card_sets.looked_in_library = Some((result, through));
}

/// How a search of several zones goes through the library.
#[derive(Debug, Clone, Copy)]
pub(super) enum ThroughLibrary {
    /// The search does so without a question.
    Unasked,
    /// The searcher's answer to whether it does.
    Asked(Register),
}

/// How the search of several zones with this result goes through the library.
pub(super) fn library_receipt(scope: &Scope, result: u32) -> Option<ThroughLibrary> {
    scope
        .card_sets
        .looked_in_library
        .filter(|(found, _)| *found == result)
        .map(|(_, through)| through)
}

/// The result of the open search of this program that was bound last.
pub(super) fn searched_result(scope: &Scope) -> Option<u32> {
    scope.card_sets.searched.map(|(result, _)| result)
}

/// The most cards that the search of this program found, when it has one
/// that no fixed shape took.
pub(super) fn searched(scope: &Scope) -> Option<u16> {
    scope.card_sets.searched.map(|(_, maximum)| maximum)
}

/// The register and the bound of the cards that an open search found.
fn found_cards(scope: &Scope, objects: &ir::ObjectSet) -> Option<(Register, u16)> {
    let ir::ObjectSet::Selected(result) = objects else {
        return None;
    };
    let (found, _) = scope.card_sets.searched?;
    if found != result.0 {
        return None;
    }
    scope.selections.get(&result.0).copied()
}

/// Whether `objects` are the cards of the search. A search in a row of a die
/// table has no view of its choice yet.
pub(super) fn among_found(scope: &Scope, objects: &ir::ObjectSet) -> bool {
    !scope.die_rolls.rolled() && found_cards(scope, objects).is_some()
}

/// "Put one onto the battlefield and the other into your hand": the found
/// cards without those that an earlier instruction moved. They are new
/// objects (rule 400.7), and a move of them finds no owner. A count of the
/// found cards does not read this set. `None` is another set, or no such move.
pub(super) fn found_rest(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<(Register, u16)>> {
    let (mut found, maximum) = found_cards(scope, objects)?;
    let depth = scope.emitter.depth();
    if scope
        .card_sets
        .choice_branch
        .is_some_and(|branch| depth < branch)
    {
        return Some(Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("cards that one branch moved"),
        )));
    }
    if scope.card_sets.moved_choices.is_empty() {
        return None;
    }
    for index in 0..scope.card_sets.moved_choices.len() {
        let moved = scope.card_sets.moved_choices[index];
        found = choose_domain::without(scope, found, moved);
    }
    Some(Ok((found, maximum)))
}

/// The shuffle that leaves the found cards of the controller's own search out,
/// so that a later instruction can put them on top (rule 701.24c).
pub(super) fn shuffle_around(
    scope: &mut Scope,
    players: &ir::PlayerSet,
    excluding: Option<&ir::ObjectSet>,
) -> bool {
    let Some((cards, maximum)) = excluding.and_then(|objects| found_cards(scope, objects)) else {
        return false;
    };
    if !matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) {
        return false;
    }
    let owner = scope.controller();
    apply(
        scope,
        ActionKind::ShuffleLibrary,
        vec![owner, cards],
        maximum,
    );
    true
}

/// One private choice among library cards, and the read of the answer.
pub(super) fn select(scope: &mut Scope, selection: &Selection) -> Register {
    let required = boolean(scope, selection.required);
    let ordered = boolean(scope, selection.ordered);
    scope.emitter.capture(CaptureSpec {
        tag: SELECTED_OBJECTS_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    for capability in [
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::RegionQuery,
    ] {
        scope.emitter.require(capability);
    }
    let mut inputs = if let Some((open, include)) = selection.open {
        vec![
            selection.chooser,
            open,
            selection.amount,
            required,
            ordered,
            selection.owner,
            selection.candidates,
            include,
        ]
    } else {
        vec![
            selection.chooser,
            selection.candidates,
            selection.amount,
            required,
            ordered,
            selection.owner,
        ]
    };
    inputs.extend_from_slice(&selection.test);
    apply(
        scope,
        ActionKind::BindLibrarySelection,
        inputs,
        selection.maximum,
    );
    let chosen = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::LoadCapture {
        out: chosen,
        capture_tag: SELECTED_OBJECTS_CAPTURE,
    });
    chosen
}

pub(super) fn boolean(scope: &mut Scope, value: bool) -> Register {
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool { out, value });
    out
}

/// The cards of a set that are still in that zone of their owner (rule 400.7).
pub(super) fn in_zone(
    scope: &mut Scope,
    zone: RegionKind,
    owner: Register,
    cards: Register,
) -> Register {
    let region = movement::resolve_region(scope, zone, Some(owner));
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::ObjectsInSetInRegion,
        inputs: vec![cards, region],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

/// The fields of `Operation::ReorderLibrary`.
struct Reorder<'a> {
    chooser: &'a ir::PlayerRef,
    library_owner: &'a ir::PlayerRef,
    objects: &'a ir::ObjectSet,
    end: &'a ir::SequenceEnd,
    order: &'a ir::CardOrder,
}

/// Put cards of a held or found set on one end of their library (rule 401.4).
pub(super) fn reorder(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    if let ir::Operation::ReorderLibrary {
        chooser,
        library_owner,
        objects,
        end,
        order,
    } = operation
        && (found_cards(scope, objects).is_some()
            // "Put one of those cards back on top": the reorder keeps only
            // the chosen cards that are still in that library.
            || chosen_cards(scope, objects).is_some()
            || root(scope, objects).is_some_and(|set| set.zone == RegionKind::Library))
    {
        let reorder = Reorder {
            chooser,
            library_owner,
            objects,
            end,
            order,
        };
        return place(lowering, scope, operation, &reorder);
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Engine("reorder of cards that no register holds"),
    ))
}

fn place(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    reorder: &Reorder<'_>,
) -> Lowered<()> {
    let owner = lowering.field("library_owner", |lowering| {
        players::lower_player(lowering, scope, reorder.library_owner)
    })?;
    let found =
        found_cards(scope, reorder.objects).or_else(|| chosen_cards(scope, reorder.objects));
    let cards = lowering.field("objects", |lowering| {
        if let Some((cards, _)) = found {
            return Ok(cards);
        }
        read(lowering, scope, reorder.objects).unwrap_or_else(|| {
            Err(lowering.refuse(
                "ObjectSet",
                reorder.objects,
                NodeCapability::Engine("looked-at cards that no register holds here"),
            ))
        })
    })?;
    let cards = in_zone(scope, RegionKind::Library, owner, cards);
    // One card has only one order.
    let single = found.is_some_and(|(_, maximum)| maximum == 1);
    let (cards, random) = match reorder.order {
        ir::CardOrder::Chosen if single => (cards, false),
        ir::CardOrder::Random => (cards, true),
        ir::CardOrder::Preserve => (cards, false),
        ir::CardOrder::Chosen => {
            let chooser = lowering.field("chooser", |lowering| {
                players::lower_player(lowering, scope, reorder.chooser)
            })?;
            // Only the controller saw another player's cards.
            if !players::same_player(reorder.chooser, reorder.library_owner)
                && !matches!(reorder.chooser, ir::PlayerRef::AbilityController)
            {
                return Err(lowering.refuse(
                    "Operation",
                    operation,
                    NodeCapability::Engine("library order chosen by another player"),
                ));
            }
            let amount = scope.emitter.constant(i64::from(MAXIMUM_BOUNDED_ITEMS));
            let ordered = select(
                scope,
                &Selection {
                    test: Vec::new(),
                    chooser,
                    owner,
                    candidates: cards,
                    amount,
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                    required: true,
                    ordered: true,
                    open: None,
                    every: None,
                },
            );
            (ordered, false)
        }
    };
    let bottom = boolean(scope, matches!(reorder.end, ir::SequenceEnd::Bottom));
    let random = boolean(scope, random);
    apply(
        scope,
        ActionKind::ReorderLibraryObjects,
        vec![owner, cards, bottom, random],
        MAXIMUM_BOUNDED_ITEMS,
    );
    if let Some(result) = scope.result.filter(|result| *result != u32::MAX) {
        scope.card_sets.placed.insert(result, cards);
    }
    Ok(())
}

/// The owner of the library that `objects` narrows, when it names looked-at or
/// revealed library cards.
pub(super) fn library_owner(scope: &Scope, objects: &ir::ObjectSet) -> Option<Register> {
    let set = root(scope, objects)?;
    set.owner
        .filter(|_| matches!(set.zone, RegionKind::Library))
}

/// The result of a choice among library cards, so that a later move records
/// what it took.
pub(super) fn chose(scope: &mut Scope, result: u32) {
    scope.card_sets.choices.insert(result);
}

/// A choice from a targeted player's own hand has a stable holder throughout
/// the resolution. The same selected register feeds inspection and play.
pub(super) fn selected_hand(
    scope: &Scope,
    objects: &ir::ObjectSet,
) -> Option<(Register, Register, u16)> {
    let result = objects::selected_result(objects)?;
    let &(cards, maximum) = scope.selections.get(&result)?;
    let holder = *scope.card_sets.selected_hands.get(&cards.index)?;
    Some((holder, cards, maximum))
}

/// "One of the chosen cards": a choice of one from a choice among looked-at or
/// revealed cards names such a card too, so a later move records what it took.
pub(super) fn chose_from(scope: &mut Scope, choice: &super::choose::Choice<'_>) {
    let objects = choice.objects;
    let count = choice.count;
    if let Some((owner @ ir::PlayerRef::Target { slot, index }, _)) =
        card_choice::domain(objects).and_then(card_choice::hand)
        && players::same_player(owner, choice.player)
        && choice.constraints.is_empty()
        && let Some(target) = scope.bindings.target(slot.0, *index)
        && let Some((chosen, _)) = scope.result.and_then(|id| scope.selections.get(&id))
    {
        scope
            .card_sets
            .selected_hands
            .insert(chosen.index, target.register);
    }
    if matches!(
        count,
        ir::Count::Exactly(ir::Expr::Constant(1)) | ir::Count::AsManyAsCan(ir::Expr::Constant(1))
    ) && chosen_cards(scope, objects).is_some()
        && let Some(result) = scope.result.filter(|result| *result != u32::MAX)
        && scope.selections.contains_key(&result)
    {
        chose(scope, result);
    }
}

/// Forget the set that an earlier instruction read, before a move reads one.
pub(super) fn begin_move(scope: &mut Scope) {
    scope.card_sets.read = None;
}

/// Every branch of one choice moved `objects`, so the cards have left
/// whichever branch ran: record the move after the choice, in place of the
/// doubt that each branch left since `before`.
pub(super) fn moved_by_each_branch(
    scope: &mut Scope,
    before: (Option<usize>, Option<usize>),
    objects: &ir::ObjectSet,
) {
    (scope.card_sets.branch, scope.card_sets.choice_branch) = before;
    moved(scope, objects);
}

/// Record what a lowered move took from a set.
pub(super) fn moved(scope: &mut Scope, objects: &ir::ObjectSet) {
    if let ir::ObjectSet::Selected(result) = objects
        && searched_result(scope).is_some_and(|found| found != result.0)
        && let Some(&(cards, _)) = scope.selections.get(&result.0)
    {
        scope.card_sets.moved_choices.push(cards);
    }
    let chosen = if let ir::ObjectSet::Selected(result) = objects
        && scope.card_sets.choices.contains(&result.0)
    {
        scope.selections.get(&result.0).map(|(cards, _)| *cards)
    } else if let ir::ObjectSet::Unselected(result) = objects {
        scope.piles.other(result.0)
    } else if let ir::ObjectSet::Difference {
        objects: of,
        excluding,
    } = objects
        && let Some((of, _)) = chosen_cards(scope, of)
        && let Some((excluding, _)) = chosen_cards(scope, excluding)
    {
        // "The other chosen cards": both choices name the cards as seen.
        Some(choose_domain::without(scope, of, excluding))
    } else if let ir::ObjectSet::Unpaid(payment) = objects
        && let Some(&tag) = scope.unpaid_sets.get(&payment.0)
    {
        Some(super::receipt::load(scope, tag, ValueType::ObjectSet))
    } else {
        chosen_union(scope, objects)
    };
    let narrowed = root(scope, objects).is_some();
    let taken = chosen.or_else(|| scope.card_sets.read.take().filter(|_| narrowed));
    let Some(taken) = taken else {
        // A move that did not read the set leaves its rest unknown.
        scope.card_sets.unsure |= narrowed;
        return;
    };
    scope.card_sets.moved.push(taken);
    if let Some(result) = whole(objects) {
        scope.card_sets.spent.insert(result);
    }
    if let Some(result) = scope.result.filter(|result| *result != u32::MAX) {
        scope.card_sets.placed.insert(result, taken);
    }
}

#[cfg(test)]
mod revealed_draw_tests {
    use super::*;

    fn observed(scope: &mut Scope, zone: RegionKind, private: bool, single: bool) -> Register {
        let owner = scope.emitter.parameter(ValueType::Player);
        let cards = scope.emitter.parameter(ValueType::ObjectSet);
        scope.card_sets.sets.insert(
            7,
            CardSet {
                owner: Some(owner),
                zone,
                cards: Cards::Held(cards),
                private,
                single,
                seen_at: None,
                walk: None,
            },
        );
        cards
    }

    #[test]
    fn single_public_library_card_keeps_its_information_after_draw() {
        let mut scope = Scope::default();
        let cards = observed(&mut scope, RegionKind::Library, false, true);
        let set = ir::ObjectSet::Observed(ir::ResultId(7));
        let mut lowering = Lowering::default();
        let before = read_one(&mut lowering, &mut scope, &set).unwrap().unwrap();
        assert_ne!(
            before, cards,
            "before the draw the card must still be in its zone"
        );

        left_by_draw(&mut scope);
        let after = read_one(&mut lowering, &mut scope, &set).unwrap().unwrap();
        assert_eq!(
            after, cards,
            "the information read retains the observed card"
        );
        let in_library = read(&mut lowering, &mut scope, &set).unwrap().unwrap();
        assert_ne!(
            in_library, cards,
            "ordinary selections still filter by zone"
        );
        scope.card_sets.spent.insert(7);
        assert!(read_one(&mut lowering, &mut scope, &set).unwrap().is_err());
    }

    #[test]
    fn draw_does_not_promote_private_multi_card_or_hand_observations() {
        for (zone, private, single) in [
            (RegionKind::Library, true, true),
            (RegionKind::Library, false, false),
            (RegionKind::Hand, false, true),
        ] {
            let mut scope = Scope::default();
            let cards = observed(&mut scope, zone, private, single);
            left_by_draw(&mut scope);
            let set = ir::ObjectSet::Observed(ir::ResultId(7));
            let value = read_one(&mut Lowering::default(), &mut scope, &set)
                .unwrap()
                .unwrap();
            assert_ne!(value, cards);
        }
    }

    #[test]
    fn draw_marks_of_branch_local_observations_do_not_escape() {
        let mut scope = Scope::default();
        let entry = scope.card_sets.enter();
        observed(&mut scope, RegionKind::Library, false, true);
        left_by_draw(&mut scope);
        assert!(scope.card_sets.possibly_drawn.contains(&7));
        scope.card_sets.leave(&entry, 1);
        assert!(!scope.card_sets.possibly_drawn.contains(&7));
    }
}
