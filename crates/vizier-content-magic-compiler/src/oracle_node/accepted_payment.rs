//! A cost paid while an ability resolves (CR 118.12).
//!
//! "You may [do something]. If you do, [effect]" offers a cost during
//! resolution. "If you do" reads whether the player chose to pay or, for a
//! mandatory cost, started to pay. It does not read what the payment then did
//! (CR 118.11). The answer is one register, so the cost and its consequence
//! are ordinary instructions of the paid branch. The offer is the conjunction
//! of one test for each cost part, and the parts are paid in their listed
//! order (CR 118.3, 608.2d). A mana part is paid first (CR 601.2h): its
//! payment is the decision to pay, and a payer who declines it pays nothing.
//!
//! Work: each test reads one bounded candidate set once. A later part that
//! names objects reads its set once more, after the earlier parts.
use super::{
    ActionKind, Capability, DecisionKind, Extent, IntegerComparison, Lowered, Lowering,
    MAXIMUM_BOUNDED_ITEMS, NodeCapability, Operation, Payment, QueryKind, Register, Scope,
    SelectorKind, ValueType, body, conditional, ir, objects,
};
use crate::gather::Gather as _;
use crate::oracle_node::{
    move_results, movement, operation, operation::sacrifice, paid, performed, player_facts,
    players, receipt, values, zone_groups,
};
use vizier_rules::{
    CaptureKind, CaptureSpec, CounterKind, DISCARDED_CARDS_CAPTURE, GATHERED_DISCARDS_CAPTURE,
    GATHERED_OBJECTS_CAPTURE, ObjectSetZoneChangeMode, PlayerFact, ProposalKind, RegionKind,
    SACRIFICED_OBJECTS_CAPTURE, SELECTED_OBJECTS_CAPTURE, SpellExitZone, choice_prefix,
};

#[path = "evidence_payment.rs"]
mod evidence_payment;
pub(super) use evidence_payment::evidence;

#[path = "paid_top.rs"]
mod paid_top;
#[path = "pair_payment.rs"]
mod pair_payment;
use pair_payment::{pair_offered, take_pair};

#[path = "payment_cost.rs"]
mod payment_cost;
pub(in crate::oracle_node) use payment_cost::fixed_mana;
#[path = "spell_exile.rs"]
mod spell_exile;
#[path = "willing_offer.rs"]
mod willing_offer;
use payment_cost::{Act, Cost, Need, Terms, Unread, instruction, payment_mana};

/// The tests of one payment and what carries it out.
struct Prepared<'c, 'a> {
    /// Whether the offer appears. `None` offers it always. Every player can
    /// compute it, so the offer says nothing about hidden cards.
    offered: Option<Register>,
    /// A test of cards that only the payer sees, read after they accept.
    hidden: Option<Register>,
    step: Step<'c, 'a>,
}

enum Step<'c, 'a> {
    /// The payment instruction paid the mana part.
    Paid,
    Act(&'c ir::Program, Option<Register>),
    Objects {
        candidates: Register,
        needed: Register,
        count: Option<u16>,
        act: Act<'a>,
    },
    /// One object of each set, and the two are different.
    Pair {
        first: Register,
        second: Register,
        act: Act<'a>,
    },
    Discard {
        candidates: Register,
        count: Register,
        /// The part takes one card, so "that card" names it.
        one: bool,
    },
    RandomDiscard {
        count: Register,
        one: bool,
    },
    AnyNumber {
        candidates: Register,
        act: Act<'a>,
    },
    DiscardHand,
    DiscardOrSacrifice {
        candidates: Register,
        count: Register,
        hand: Register,
    },
    Behold {
        candidates: Register,
        count: Register,
        hand: Register,
    },
    Life {
        amount: Register,
    },
    Energy {
        holder: Register,
        amount: Register,
    },
    Reveal {
        candidates: Register,
        count: Option<Register>,
        /// The set is already the exact objects to reveal.
        exact: bool,
    },
}

pub(super) fn guarded_top_mana(pair: &Payment<'_>) -> bool {
    paid_top::guarded(pair)
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
) -> Option<Lowered<()>> {
    // A payment can be a part of a conditional instruction (CR 608.2c). A
    // step of a sequence that another owner holds is not one.
    if scope.extent == Extent::Step {
        return None;
    }
    if let ir::PlayerRef::FirstWilling(set) = pair.player {
        let offers = willing_offer::Offers::UntilPaid;
        return Some(willing_offer::lower(lowering, scope, pair, (set, offers)));
    }
    if let Some(offer) = super::super::play_cards::lower_payment(lowering, scope, pair) {
        return Some(offer);
    }
    if let Some(exchange) = super::super::exchange_payment::lower(lowering, scope, pair) {
        return Some(exchange);
    }
    if let Some(offer) = super::super::optional_exile::lower(lowering, scope, pair) {
        return Some(offer);
    }
    // The spell is on the stack while it resolves, so it can always be
    // exiled. The rest of the payment decides whether the offer stands, and
    // the spell leaves as that branch ends.
    let without = spell_exile::split(scope, pair);
    let exiles_spell = without.is_some();
    let cost = without.as_ref().unwrap_or(pair.cost);
    let terms = Terms {
        player: pair.player,
        optional: pair.optional,
        partial: false,
    };
    if !exiles_spell && let Some(alternatives) = payment_cost::mana_alternatives(scope, terms, cost)
    {
        return Some(offer_in_turn(lowering, scope, pair, &alternatives));
    }
    match payment_cost::read(lowering, scope, terms, cost) {
        Ok(costs) => Some(offer(
            lowering,
            scope,
            pair,
            (&costs, None, Asked::Open),
            &|lowering, scope| {
                consequence(lowering, scope, "then", outcomes(pair).0)?;
                // The player view cannot show a choice of a spell that left
                // the stack, so the spell leaves after the other steps.
                if exiles_spell {
                    crate::oracle_node::spell_self::instruct(scope, SpellExitZone::Exile);
                }
                Ok(())
            },
            &|lowering, scope| consequence(lowering, scope, "otherwise", outcomes(pair).1),
        )),
        // Only the first of these paths makes the exile of the spell.
        Err(Unread::Cost) if exiles_spell => None,
        Err(Unread::Cost) => payment_cost::alternatives(lowering, scope, terms, pair.cost)
            .map(|alternatives| offer_alternatives(lowering, scope, pair, &alternatives)),
        Err(Unread::Instruction(operation)) => Some(Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine(untested(operation)),
        ))),
    }
}

/// Offer the cost to each player of a set. The consequence reads after the
/// offers whether a player paid.
pub(super) fn lower_batch(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
    (set, binding): (&ir::PlayerSet, &ir::LoopBinding),
) -> Lowered<()> {
    let offers = willing_offer::Offers::Everyone(binding);
    willing_offer::lower(lowering, scope, pair, (set, offers))
}

/// The engine part that the test of an untested instruction lacks.
fn untested(operation: &ir::Operation) -> &'static str {
    let ir::Operation::Keyword { action, .. } = operation else {
        return "payment possibility of this instruction";
    };
    // Rule 701.61a: each way to forage is a cost of its own, and two yes or
    // no offers of one instruction cannot be told apart.
    if matches!(action, ir::KeywordAction::Forage) {
        "no choice between the two ways to forage"
    } else if matches!(action, ir::KeywordAction::CollectEvidence { .. }) {
        // Rule 701.59a: evidence is collected only as a whole payment.
        "no collect evidence instruction beside another part of a payment"
    } else if matches!(action, ir::KeywordAction::ExchangeControl { .. }) {
        // Rule 701.12b: nothing is exchanged when one side cannot be.
        "no receipt of whether control was exchanged"
    } else if matches!(action, ir::KeywordAction::TurnFaceUp { .. }) {
        "no receipt of whether a permanent turned face up"
    } else {
        "payment possibility of this instruction"
    }
}

/// The sets that the payments of a loop add to, for the actions after it: the
/// capture of each set that the loop has.
#[derive(Debug, Default, Clone, Copy)]
pub(in crate::oracle_node) struct Taken {
    pub(in crate::oracle_node) sacrifices: Option<u16>,
    pub(in crate::oracle_node) discards: Option<u16>,
}

/// Whether the parts gather sacrifices and whether they gather discards.
/// `None` is a part that cannot wait for the other visits.
fn gathered_kinds(costs: &[Cost<'_>]) -> Option<(bool, bool)> {
    let (mut sacrifices, mut discards) = (false, false);
    for cost in costs {
        match cost {
            Cost::Mana(_) => {}
            Cost::Objects {
                count: Some(_),
                act: Act::Sacrifice,
                ..
            } => sacrifices = true,
            Cost::Discard { .. } | Cost::CountedDiscard { .. } => discards = true,
            Cost::DiscardOrSacrifice { .. } => {
                sacrifices = true;
                discards = true;
            }
            Cost::Objects { .. }
            | Cost::Act { .. }
            | Cost::Arrived { .. }
            | Cost::Pair { .. }
            | Cost::AnyNumber { .. }
            | Cost::HandCards { .. }
            | Cost::RandomDiscard { .. }
            | Cost::DiscardHand
            | Cost::Life { .. }
            | Cost::Energy { .. }
            | Cost::Behold { .. }
            | Cost::Reveal { .. } => return None,
        }
    }
    Some((sacrifices, discards))
}

/// Whether `gathering` can offer the payment. A caller asks before it opens a
/// loop, because it cannot take the loop back.
pub(in crate::oracle_node) fn gathers(
    lowering: &Lowering,
    scope: &Scope,
    pair: &Payment<'_>,
) -> bool {
    let terms = Terms {
        player: pair.player,
        optional: pair.optional,
        partial: false,
    };
    payment_cost::mana_alternatives(scope, terms, pair.cost).is_some()
        || payment_cost::read(lowering, scope, terms, pair.cost)
            .is_ok_and(|costs| gathered_kinds(&costs).is_some())
}

/// Offer the payment of one visit of a loop. Mana is paid at once. What else
/// the payer gives up joins the gathered sets, and one action after the loop
/// takes it (rule 101.4). `into` names the sets that the loop already has; a
/// payment of another kind gets its own set. `paid` records a payer and
/// `unpaid` is what a refusal does. `None` is a cost with a part that cannot
/// wait.
pub(in crate::oracle_node) fn gathering(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
    into: Taken,
    (accepted, declined): (Branch<'_>, Branch<'_>),
) -> Option<Lowered<Taken>> {
    let terms = Terms {
        player: pair.player,
        optional: pair.optional,
        partial: false,
    };
    if let Some(alternatives) = payment_cost::mana_alternatives(scope, terms, pair.cost) {
        let lowered = in_turn(lowering, scope, pair, &alternatives, (accepted, declined));
        return Some(lowered.map(|()| into));
    }
    let costs = payment_cost::read(lowering, scope, terms, pair.cost).ok()?;
    let (sacrifices, discards) = gathered_kinds(&costs)?;
    let mut own = |needed: bool, held: Option<u16>, first: u16| {
        if !needed {
            return Ok(None);
        }
        held.or_else(|| receipt::gathered_set(scope, first, ValueType::ObjectSet))
            .map(Some)
            .ok_or(())
    };
    // A payment that can be either keeps one set for both, which one action
    // takes (rule 101.4).
    let both = sacrifices && discards && into.discards.is_none();
    let sets = own(sacrifices, into.sacrifices, GATHERED_OBJECTS_CAPTURE).and_then(|sacrifices| {
        own(discards && !both, into.discards, GATHERED_DISCARDS_CAPTURE).map(|discards| Taken {
            sacrifices,
            discards: if both { sacrifices } else { discards },
        })
    });
    let Ok(taken) = sets else {
        return Some(Err(lowering.refuse(
            "PlayerRef",
            pair.player,
            NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
        )));
    };
    let outer = scope.gathered_payment.replace(taken);
    let lowered = offer(
        lowering,
        scope,
        pair,
        (&costs, None, Asked::Open),
        accepted,
        declined,
    );
    scope.gathered_payment = outer;
    Some(lowered.map(|()| taken))
}

/// Offer a payment of mana or life for one object of a loop. The payer picks
/// the object that they pay for, so the question names it. Life is paid in the
/// visit, and each later visit tests the life total again (rule 119.4).
/// `None` is any other cost.
pub(in crate::oracle_node) fn for_object(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (pair, object): (&Payment<'_>, Register),
    (accepted, declined): (Branch<'_>, Branch<'_>),
) -> Option<Lowered<()>> {
    let terms = Terms {
        player: pair.player,
        optional: pair.optional,
        partial: false,
    };
    let costs = payment_cost::read(lowering, scope, terms, pair.cost).ok()?;
    matches!(costs.as_slice(), [Cost::Mana(_) | Cost::Life { .. }]).then(|| {
        offer(
            lowering,
            scope,
            pair,
            (&costs, None, Asked::ByObject(object)),
            accepted,
            declined,
        )
    })
}

/// How the payer says that they pay.
#[derive(Clone, Copy)]
pub(super) enum Asked {
    /// The offer asks, or the mana payment is the decision.
    Open,
    /// An earlier step was the decision.
    Before,
    /// The payer picks this object or none.
    ByObject(Register),
}

/// The payer picks the object of the visit or nothing. The answer is whether
/// they picked it.
pub(in crate::oracle_node) fn picks(
    scope: &mut Scope,
    player: Register,
    object: Register,
) -> Register {
    let candidates = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::AsObjectSet {
        out: candidates,
        input: object,
    });
    let one = scope.emitter.constant(1);
    let required = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: required,
        value: false,
    });
    apply(
        scope,
        ActionKind::ObjectSelection,
        [player, candidates, one, required],
    );
    let chosen = chosen_objects(scope);
    at_least(scope, chosen, one)
}

/// A player who did not pay chooses permanents to sacrifice with the others.
/// A player with fewer gives up all of them (rule 609.3).
pub(in crate::oracle_node) fn forced_sacrifice(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    (sacrificer, filter): (&ir::PlayerRef, &ir::ObjectFilter),
    (count, tag): (u16, u16),
) -> Lowered<()> {
    let objects = payment_cost::controlled(sacrificer, filter);
    let candidates = candidates(lowering, scope, &objects)?;
    forced(lowering, scope, player, (candidates, count), tag)
}

/// A player who did not pay chooses cards to discard with the others.
pub(in crate::oracle_node) fn forced_discard(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    (count, tag): (u16, u16),
) -> Lowered<()> {
    let hand = movement::resolve_region(scope, RegionKind::Hand, Some(player));
    let cards = hand_cards(lowering, scope, hand, &ir::ObjectFilter::Any)?;
    forced(lowering, scope, player, (cards, count), tag)
}

/// Whether the player controls a permanent that they can sacrifice.
pub(in crate::oracle_node) fn can_sacrifice(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (payer, filter): (&ir::PlayerRef, &ir::ObjectFilter),
) -> Lowered<Register> {
    let objects = payment_cost::controlled(payer, filter);
    let candidates = candidates(lowering, scope, &objects)?;
    let candidates = sacrifice::sacrificeable(scope, candidates);
    let one = scope.emitter.constant(1);
    Ok(at_least(scope, candidates, one))
}

/// A player sacrifices their own number of permanents with the others.
pub(in crate::oracle_node) fn counted_sacrifice(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    (sacrificer, filter): (&ir::PlayerRef, &ir::ObjectFilter),
    (count, tag): (Register, u16),
) -> Lowered<()> {
    let objects = payment_cost::controlled(sacrificer, filter);
    let candidates = candidates(lowering, scope, &objects)?;
    let candidates = sacrifice::sacrificeable(scope, candidates);
    counted(lowering, scope, player, (candidates, count), tag)
}

/// A player discards their own number of cards with the others.
pub(in crate::oracle_node) fn counted_discard(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    (count, tag): (Register, u16),
) -> Lowered<()> {
    let hand = movement::resolve_region(scope, RegionKind::Hand, Some(player));
    let cards = hand_cards(lowering, scope, hand, &ir::ObjectFilter::Any)?;
    counted(lowering, scope, player, (cards, count), tag)
}

/// The player chooses that many candidates for the gathered set. A player
/// with fewer takes all of them (rule 609.3).
fn counted(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    (candidates, count): (Register, Register),
    tag: u16,
) -> Lowered<()> {
    let one = scope.emitter.constant(1);
    let positive = compare_at_least(scope, count, one);
    let present = at_least(scope, candidates, one);
    branch_on_all(
        lowering,
        scope,
        &[positive, present],
        &|_, scope| {
            let chosen = select(scope, player, candidates, count);
            join(scope, tag, chosen);
            Ok(())
        },
        &|_, _| Ok(()),
    )
}

fn forced(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    (candidates, count): (Register, u16),
    tag: u16,
) -> Lowered<()> {
    let one = scope.emitter.constant(1);
    let present = at_least(scope, candidates, one);
    branch_on(
        lowering,
        scope,
        present,
        |_, scope| {
            let count = scope.emitter.constant(i64::from(count));
            let chosen = select(scope, player, candidates, count);
            join(scope, tag, chosen);
            Ok(())
        },
        |_, _| Ok(()),
    )
}

/// Add the chosen objects to a set that the loop gathers.
fn join(scope: &mut Scope, capture_tag: u16, value: Register) {
    scope
        .emitter
        .push(Operation::Capture { capture_tag, value });
}

/// Take what the visits gathered: each set with one action.
pub(in crate::oracle_node) fn take_gathered(scope: &mut Scope, taken: Taken) {
    if let Some(tag) = taken.sacrifices
        && taken.discards == Some(tag)
    {
        let set = receipt::load(scope, tag, ValueType::ObjectSet);
        let mode = i64::from(ObjectSetZoneChangeMode::SacrificeAndDiscard.tag());
        let mode = scope.emitter.constant(mode);
        apply(scope, ActionKind::ObjectSetZoneChange, [set, mode]);
        return;
    }
    // Sacrifices go first, so that no discard sees a permanent that leaves
    // at the same time.
    if let Some(tag) = taken.sacrifices {
        let set = receipt::load(scope, tag, ValueType::ObjectSet);
        apply(scope, ActionKind::BatchSacrifice, [set]);
    }
    if let Some(tag) = taken.discards {
        let set = receipt::load(scope, tag, ValueType::ObjectSet);
        discard(scope, set);
    }
}

/// "You may [act]. Do this only once each turn." The action is offered while
/// the source has not taken it, and taking it is what uses the limit (rule
/// 603.2h). An impossible action cannot be chosen (rule 608.2d), so the
/// offer asks the tests of a payment with the same action. `None` is an
/// action whose possibility has no test.
pub(in crate::oracle_node) fn once_each_turn(
    lowering: &mut Lowering,
    scope: &mut Scope,
    action: &ir::Program,
) -> Option<Lowered<()>> {
    let actor = ir::PlayerRef::AbilityController;
    let cost = ir::Cost {
        parts: vec![ir::CostPart::PlayerAction {
            player: actor.clone(),
            body: action.clone(),
        }],
    };
    let nothing = ir::Program {
        instructions: Vec::new(),
    };
    // "You may pay [cost]. If you do, [effect]" is the offer of that payment,
    // and any other action is its own cost.
    let pair = tested_payment(action).unwrap_or(Payment {
        receipt: u32::MAX,
        player: &actor,
        cost: &cost,
        optional: true,
        negated: false,
        then: &nothing,
        otherwise: &nothing,
        last: false,
    });
    let terms = Terms {
        player: pair.player,
        optional: true,
        partial: false,
    };
    let costs = payment_cost::read(lowering, scope, terms, pair.cost).ok()?;
    let ability = scope.ability();
    let unused = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: unused,
        kind: QueryKind::AbilityActionUntaken,
        inputs: vec![ability],
    });
    let offered = block(lowering, scope, |lowering, scope| {
        offer(
            lowering,
            scope,
            &pair,
            (&costs, Some(ability), Asked::Open),
            &|lowering, scope| consequence(lowering, scope, "then", outcomes(&pair).0),
            &|lowering, scope| consequence(lowering, scope, "otherwise", outcomes(&pair).1),
        )
    });
    Some(offered.map(|operations| {
        scope
            .emitter
            .push(conditional(unused, false, operations, Vec::new()));
    }))
}

/// "You may copy it. Do this only once each turn": the copy asks for new
/// targets, so the decision to copy gates the whole resolution, as for any
/// optional copy (rule 603.2h). A declined resolution records no use.
pub(in crate::oracle_node) fn once_each_turn_copy(
    lowering: &mut Lowering,
    scope: &mut Scope,
    action: &ir::Program,
) -> Lowered<()> {
    let ability = scope.ability();
    let unused = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: unused,
        kind: QueryKind::AbilityActionUntaken,
        inputs: vec![ability],
    });
    let copy = block(lowering, scope, |lowering, scope| {
        apply(scope, ActionKind::TakeAbilityAction, [ability]);
        scope
            .emitter
            .require(Capability::CoreAction(ActionKind::TakeAbilityAction));
        super::super::body::lower_program(lowering, scope, action)
    })?;
    scope
        .emitter
        .push(conditional(unused, false, copy, Vec::new()));
    scope.optional_resolution = true;
    Ok(())
}

/// The controller's payment and the instruction that tests it, when they are
/// all of an action. A declined payment spends no limit, so no effect can
/// depend on a refusal.
fn tested_payment(action: &ir::Program) -> Option<Payment<'_>> {
    let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::PayCost {
                    player: player @ ir::PlayerRef::AbilityController,
                    cost,
                    ..
                },
        },
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = action.instructions.as_slice()
    else {
        return None;
    };
    let negated = super::tests_payment(condition, result)?;
    (!negated && otherwise.instructions.is_empty()).then_some(Payment {
        receipt: result.0,
        player,
        cost,
        optional: true,
        negated,
        then,
        otherwise,
        last: false,
    })
}

/// Whether `player` can carry out an option of a resolution choice now (rule
/// 608.2d). `None` is an option whose possibility has no exact test.
/// `Ok(None)` is an option that is possible whatever the game holds. A test
/// of cards that only the player sees is exact too: only that player gets the
/// offered options.
///
/// Work: one visit of the option and one bounded candidate read.
pub(in crate::oracle_node) fn possible(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (actor, player): (&ir::PlayerRef, Register),
    option: &ir::Program,
) -> Option<Lowered<Option<Register>>> {
    let terms = Terms {
        player: actor,
        optional: false,
        partial: true,
    };
    let need = payment_cost::option_need(lowering, scope, terms, option).ok()?;
    let Some(need) = need else {
        return Some(Ok(None));
    };
    let cost = Cost::Act {
        program: std::borrow::Cow::Borrowed(option),
        need: Some(need),
    };
    // An option that nobody has chosen yet counts as an instruction.
    let instructed = Payer {
        player,
        other: false,
        optional: false,
    };
    match prepare(lowering, scope, instructed, &cost) {
        // A test of the named cards includes the public test of their number.
        Ok(prepared) => Some(Ok(prepared.hidden.or(prepared.offered))),
        Err(refusal) => Some(Err(refusal)),
    }
}

/// The programs that run after a paid and after an unpaid cost.
pub(in crate::oracle_node) fn outcomes<'a>(
    pair: &Payment<'a>,
) -> (&'a ir::Program, &'a ir::Program) {
    if pair.negated {
        (pair.otherwise, pair.then)
    } else {
        (pair.then, pair.otherwise)
    }
}

/// Offer each alternative in its printed order until the payer accepts one.
///
/// Work: one offer for each alternative.
fn offer_in_turn(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
    alternatives: &[Cost<'_>],
) -> Lowered<()> {
    in_turn(
        lowering,
        scope,
        pair,
        alternatives,
        (
            &|lowering, scope| consequence(lowering, scope, "then", outcomes(pair).0),
            &|lowering, scope| consequence(lowering, scope, "otherwise", outcomes(pair).1),
        ),
    )
}

/// The offers of `offer_in_turn`, with what a payment and a refusal of all of
/// them do.
fn in_turn(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
    alternatives: &[Cost<'_>],
    (accepted, declined): (Branch<'_>, Branch<'_>),
) -> Lowered<()> {
    let Some((first, rest)) = alternatives.split_first() else {
        return declined(lowering, scope);
    };
    offer(
        lowering,
        scope,
        pair,
        (std::slice::from_ref(first), None, Asked::Open),
        accepted,
        &|lowering, scope| in_turn(lowering, scope, pair, rest, (accepted, declined)),
    )
}

/// "[cost A] or [cost B]": the payer names one of the costs that they can pay,
/// or declines when the cost is optional (rules 118.12 and 608.2d). Then the
/// named cost is paid as any other cost.
///
/// Work: one test and one offer for each alternative.
fn offer_alternatives(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
    alternatives: &[Vec<Cost<'_>>],
) -> Lowered<()> {
    let player = players::lower_player(lowering, scope, pair.player)?;
    let mut tests = Vec::with_capacity(alternatives.len() + 1);
    for costs in alternatives {
        let mut offered = Vec::new();
        for cost in costs {
            let payment = prepare(lowering, scope, Payer::of(player, pair), cost)?;
            offered.extend(payment.offered);
        }
        // One register answers for one alternative.
        if offered.len() > 1 {
            return Err(lowering.refuse(
                "CostPart",
                pair.cost,
                NodeCapability::Engine("an alternative cost with two tests"),
            ));
        }
        tests.push(offered.first().copied());
    }
    // Declining is the last option.
    if pair.optional {
        tests.push(None);
    }
    let named = crate::oracle_node::resolution_choice::ask_possible(scope, player, &tests);
    name_alternative(lowering, scope, pair, (named, 0), alternatives)
}

/// Pay the alternative that `named` numbers, from `number` on. Another number
/// is a refusal to pay.
fn name_alternative(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
    (named, number): (Register, i64),
    alternatives: &[Vec<Cost<'_>>],
) -> Lowered<()> {
    let Some((first, rest)) = alternatives.split_first() else {
        return consequence(lowering, scope, "otherwise", outcomes(pair).1);
    };
    let value = scope.emitter.constant(number);
    let is_named = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: is_named,
        left: named,
        right: value,
        comparison: IntegerComparison::Equal,
    });
    branch_on(
        lowering,
        scope,
        is_named,
        |lowering, scope| {
            offer(
                lowering,
                scope,
                pair,
                (first, None, Asked::Before),
                &|lowering, scope| {
                    // Only one alternative is paid, so each can create the
                    // same ability.
                    super::super::forage::one_creation(
                        lowering,
                        scope,
                        pair.cost,
                        |lowering, scope| consequence(lowering, scope, "then", outcomes(pair).0),
                    )
                },
                &|lowering, scope| consequence(lowering, scope, "otherwise", outcomes(pair).1),
            )
        },
        |lowering, scope| name_alternative(lowering, scope, pair, (named, number + 1), rest),
    )
}

/// Every test is read before the offer. The payer accepts or declines, then
/// pays each part. `performed` is what a paid cost runs after its parts and
/// `refused` is what an unpaid cost runs. An ability that
/// takes its action once each turn marks it as the payer starts to pay.
fn offer(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pair: &Payment<'_>,
    (costs, once, asked): (&[Cost<'_>], Option<Register>, Asked),
    performed: Branch<'_>,
    refused: Branch<'_>,
) -> Lowered<()> {
    let player = players::lower_player(lowering, scope, pair.player)?;
    let recorded_object = paid::recorded_by(outcomes(pair).0, pair.receipt);
    if recorded_object
        && (!pair.optional
            || !matches!(pair.cost.parts.as_slice(),
            [ir::CostPart::Move { selections, destination: ir::MovementDestination::OwnersHand(arrival) }]
                if matches!(selections.as_slice(), [ir::CostObjectSelection {
                    choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))), ..
                }]) && arrival.counters.is_empty() && arrival.states.is_empty()))
    {
        return Err(lowering.refuse(
            "Cost",
            pair.cost,
            NodeCapability::Engine("one-object recorded move payment"),
        ));
    }
    let recorded = recorded_object || paid::named_by(outcomes(pair).0, pair.receipt);
    let prepared = costs
        .iter()
        .map(|cost| prepare(lowering, scope, Payer::of(player, pair), cost))
        .collect::<Lowered<Vec<_>>>()?;
    let mut offered: Vec<_> = prepared.iter().filter_map(|part| part.offered).collect();
    // A target player who is illegal performs nothing, so "if they do" does
    // not happen (rule 608.2b).
    if matches!(pair.player, ir::PlayerRef::Target { .. }) {
        offered.push(legal_payer(scope, player));
    }
    // The payer looked at the top card of their library, so a card that the
    // cost does not admit leaves nothing to ask (rule 608.2d). Its test is
    // read before the offer. A test of the hand stays behind the offer.
    let (mut seen, mut hidden) = (Vec::new(), Vec::new());
    for (cost, part) in costs.iter().zip(&prepared) {
        let top_card = matches!(
            cost,
            Cost::Act {
                need: Some(Need::TopCard { .. }),
                ..
            }
        );
        if top_card { &mut seen } else { &mut hidden }.extend(part.hidden);
    }
    let mana = costs.iter().find_map(|cost| match cost {
        Cost::Mana(part) => Some(part),
        Cost::Act { .. }
        | Cost::Arrived { .. }
        | Cost::Objects { .. }
        | Cost::Pair { .. }
        | Cost::AnyNumber { .. }
        | Cost::HandCards { .. }
        | Cost::Discard { .. }
        | Cost::CountedDiscard { .. }
        | Cost::RandomDiscard { .. }
        | Cost::DiscardHand
        | Cost::DiscardOrSacrifice { .. }
        | Cost::Life { .. }
        | Cost::Energy { .. }
        | Cost::Behold { .. }
        | Cost::Reveal { .. } => None,
    });
    let carry =
        |lowering: &mut Lowering, scope: &mut Scope, parts: &[&Prepared<'_, '_>]| -> Lowered<()> {
            if let Some(ability) = once {
                apply(scope, ActionKind::TakeAbilityAction, [ability]);
                scope
                    .emitter
                    .require(Capability::CoreAction(ActionKind::TakeAbilityAction));
            }
            scope.paid_removal = None;
            let mut revealed_top = None;
            for (index, (cost, part)) in (0..).zip(costs.iter().zip(parts)) {
                // An earlier part changed the game, so a later part reads
                // its objects again. `after_mana` read them after the payment.
                let changed = costs[..index]
                    .iter()
                    .any(|earlier| !matches!(earlier, Cost::Mana(_)));
                let fresh = if changed && (cost.selects() || matches!(cost, Cost::Objects { .. })) {
                    Some(prepare(lowering, scope, Payer::of(player, pair), cost)?)
                } else {
                    None
                };
                let step = &fresh.as_ref().unwrap_or(*part).step;
                let ordinal = u32::try_from(index).ok().filter(|_| recorded);
                if paid_top::guarded(pair) {
                    let library =
                        movement::resolve_region(scope, RegionKind::Library, Some(player));
                    let top_count = scope.emitter.constant(1);
                    let selection = objects::top_cards(scope, library, top_count, 1);
                    let reveal = Step::Reveal {
                        candidates: selection,
                        count: None,
                        exact: true,
                    };
                    carry_out(lowering, scope, player, (pair.receipt, ordinal), &reveal)?;
                    revealed_top = Some(selection);
                } else {
                    let outer_recorded = scope.recorded_payment;
                    if recorded_object {
                        scope.recorded_payment = Some(pair.receipt);
                    }
                    let carried = carry_out(lowering, scope, player, (pair.receipt, ordinal), step);
                    scope.recorded_payment = outer_recorded;
                    carried?;
                }
            }
            let outer_removal = scope.removal;
            if let Some(delta) = scope.paid_removal.take() {
                scope.removal = Some(super::super::bindings::CounterRemoval {
                    result: pair.receipt,
                    delta,
                    receipt: None,
                });
            }
            let outer_top = std::mem::replace(&mut scope.paid_revealed_top, revealed_top);
            let outer_recorded = scope.recorded_payment;
            if recorded_object {
                scope.recorded_payment = Some(pair.receipt);
            }
            let lowered = performed(lowering, scope);
            scope.recorded_payment = outer_recorded;
            scope.paid_revealed_top = outer_top;
            scope.removal = outer_removal;
            scope
                .paid
                .retain(|(payment, _), _| *payment != pair.receipt);
            lowered
        };
    let pay = |lowering: &mut Lowering, scope: &mut Scope| {
        let settle = |lowering: &mut Lowering, scope: &mut Scope| {
            let Some(mana) = mana else {
                let parts: Vec<_> = prepared.iter().collect();
                return carry(lowering, scope, &parts);
            };
            let accepted = payment_mana::pay(lowering, scope, player, mana, !pair.optional)?;
            let rest = |lowering: &mut Lowering, scope: &mut Scope| {
                let taken_from = Payer::of(player, pair);
                after_mana(
                    lowering, scope, taken_from, costs, &prepared, &carry, refused,
                )
            };
            branch_on(lowering, scope, accepted, rest, refused)
        };
        branch_on_all(lowering, scope, &hidden, &settle, refused)
    };
    let choose = |lowering: &mut Lowering, scope: &mut Scope| {
        // The mana payment is the decision to pay. A test of the payer's
        // hand needs an earlier one, so that the offer shows nothing.
        let accepted = match asked {
            Asked::ByObject(object) => picks(scope, player, object),
            Asked::Before => return pay(lowering, scope),
            Asked::Open if !pair.optional || (mana.is_some() && hidden.is_empty()) => {
                return pay(lowering, scope);
            }
            Asked::Open => ask(scope, player),
        };
        branch_on(lowering, scope, accepted, pay, refused)
    };
    let looked = |lowering: &mut Lowering, scope: &mut Scope| {
        branch_on_all(lowering, scope, &seen, &choose, refused)
    };
    // The offer appears only if the payer can pay in full (CR 118.3, 608.2d).
    branch_on_all(lowering, scope, &offered, &looked, refused)
}

/// A test that reads the target player, so that an illegal target leaves it
/// unanswered and neither branch runs.
fn legal_payer(scope: &mut Scope, player: Register) -> Register {
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.read_property(
        player,
        Operation::Query {
            out,
            kind: vizier_rules::QueryKind::SamePlayer,
            inputs: vec![player, player],
        },
    );
    out
}

type Carry<'a> = &'a dyn Fn(&mut Lowering, &mut Scope, &[&Prepared<'_, '_>]) -> Lowered<()>;

/// Pay the parts that follow a mana payment. A mana ability can cost life or
/// a permanent (CR 605.1a), so the objects and the life that a part needs are
/// tested again.
fn after_mana(
    lowering: &mut Lowering,
    scope: &mut Scope,
    payer: Payer,
    costs: &[Cost<'_>],
    prepared: &[Prepared<'_, '_>],
    carry: Carry<'_>,
    refused: Branch<'_>,
) -> Lowered<()> {
    let fresh = costs
        .iter()
        .map(|cost| {
            (cost.selects() || matches!(cost, Cost::Objects { .. } | Cost::Life { .. }))
                .then(|| prepare(lowering, scope, payer, cost))
                .transpose()
        })
        .collect::<Lowered<Vec<_>>>()?;
    let parts: Vec<_> = fresh
        .iter()
        .zip(prepared)
        .map(|(fresh, part)| fresh.as_ref().unwrap_or(part))
        .gather();
    let tests: Vec<_> = fresh
        .iter()
        .flatten()
        .flat_map(|part| part.offered.into_iter().chain(part.hidden))
        .gather();
    let all = |lowering: &mut Lowering, scope: &mut Scope| carry(lowering, scope, &parts);
    branch_on_all(lowering, scope, &tests, &all, refused)
}

type Branch<'a> = &'a dyn Fn(&mut Lowering, &mut Scope) -> Lowered<()>;

/// Run `then` when every test passes. A failed test runs `otherwise`.
fn branch_on_all(
    lowering: &mut Lowering,
    scope: &mut Scope,
    tests: &[Register],
    then: Branch<'_>,
    otherwise: Branch<'_>,
) -> Lowered<()> {
    let Some((first, rest)) = tests.split_first() else {
        return then(lowering, scope);
    };
    branch_on(
        lowering,
        scope,
        *first,
        |lowering, scope| branch_on_all(lowering, scope, rest, then, otherwise),
        otherwise,
    )
}

pub(in crate::oracle_node) fn branch_on(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: Register,
    then: impl FnOnce(&mut Lowering, &mut Scope) -> Lowered<()>,
    otherwise: impl FnOnce(&mut Lowering, &mut Scope) -> Lowered<()>,
) -> Lowered<()> {
    let (then, otherwise) = super::super::event_successor::exclusive(
        lowering,
        scope,
        |lowering, scope| block(lowering, scope, then),
        |lowering, scope| block(lowering, scope, otherwise),
    );
    scope
        .emitter
        .push(conditional(condition, false, then?, otherwise?));
    Ok(())
}

/// Read the objects that the payer can pay with, once, and the tests of the
/// offer.
fn prepare<'c, 'a>(
    lowering: &mut Lowering,
    scope: &mut Scope,
    payer: Payer,
    cost: &'c Cost<'a>,
) -> Lowered<Prepared<'c, 'a>> {
    let Payer {
        player,
        other,
        optional,
    } = payer;
    let prepared = match cost {
        Cost::Mana(_) => Prepared {
            offered: None,
            hidden: None,
            step: Step::Paid,
        },
        Cost::Act { program, need } => {
            let (offered, hidden) = match need {
                Some(Need::Public { objects, count }) => {
                    let present = candidates(lowering, scope, objects)?;
                    let count = scope.emitter.constant(i64::from(*count));
                    (Some(at_least(scope, present, count)), None)
                }
                Some(Need::Hand { filter, count }) => {
                    let count = scope.emitter.constant(i64::from(*count));
                    let hand = hand_test(lowering, scope, player, filter, count)?;
                    (Some(hand.offered), hand.hidden)
                }
                Some(Need::Library { amount }) => {
                    let amount = amount_of(lowering, scope, amount)?;
                    let size = library_size(scope, player);
                    (Some(compare_at_least(scope, size, amount)), None)
                }
                Some(Need::TopCard { filter }) => {
                    let top = top_card(lowering, scope, player, filter)?;
                    let count = scope.emitter.constant(1);
                    (None, Some(at_least(scope, top, count)))
                }
                Some(Need::Observed { objects, count }) => {
                    let present = candidates(lowering, scope, objects)?;
                    let count = scope.emitter.constant(i64::from(*count));
                    (None, Some(at_least(scope, present, count)))
                }
                Some(Need::Transform) => (Some(can_transform(lowering, scope)?), None),
                None => (None, None),
            };
            Prepared {
                offered,
                hidden,
                step: Step::Act(program, other.then_some(player)),
            }
        }
        Cost::Arrived { zone, destination } => arrived_card(scope, *zone, destination),
        Cost::Objects {
            objects,
            count,
            act,
        } => {
            let mut candidates = candidates(lowering, scope, objects)?;
            if matches!(act, Act::Sacrifice) {
                candidates = given_up(scope, candidates, other);
            }
            // "Up to" targets can be none. A payer who may pay can still
            // choose to do it (CR 118.12). An instruction that the player
            // must follow does nothing then, so they did not do it. With a
            // required target gone, the action is impossible (CR 608.2d and
            // 118.3).
            let up_to = matches!(objects, ir::ObjectSet::Targets(slot)
                if scope.bindings.optional_groups.contains(&slot.0));
            let least = count.unwrap_or(u16::from(!(optional && up_to)));
            let needed = scope.emitter.constant(i64::from(least));
            Prepared {
                offered: Some(at_least(scope, candidates, needed)),
                hidden: None,
                step: Step::Objects {
                    candidates,
                    needed,
                    count: *count,
                    act: *act,
                },
            }
        }
        Cost::Pair { first, second, act } => {
            let first = candidates(lowering, scope, first)?;
            let second = candidates(lowering, scope, second)?;
            Prepared {
                offered: Some(pair_offered(scope, first, second)),
                hidden: None,
                step: Step::Pair {
                    first,
                    second,
                    act: *act,
                },
            }
        }
        Cost::AnyNumber { objects, act } => {
            let mut candidates = candidates(lowering, scope, objects)?;
            if matches!(act, Act::Sacrifice) {
                candidates = given_up(scope, candidates, other);
            }
            let needed = scope.emitter.constant(1);
            Prepared {
                offered: Some(at_least(scope, candidates, needed)),
                hidden: None,
                step: Step::AnyNumber {
                    candidates,
                    act: *act,
                },
            }
        }
        Cost::HandCards { filter, count, act } => {
            let needed = scope.emitter.constant(i64::from(*count));
            let mut hand = hand_test(lowering, scope, player, filter, needed)?;
            if let Act::Move(destination) = act
                && let Some(cards) =
                    movement::offered(lowering, scope, destination, hand.candidates)
            {
                hand.candidates = cards?;
                hand.hidden = Some(at_least(scope, hand.candidates, needed));
            }
            Prepared {
                offered: Some(hand.offered),
                hidden: hand.hidden,
                step: Step::Objects {
                    candidates: hand.candidates,
                    needed,
                    count: Some(*count),
                    act: *act,
                },
            }
        }
        Cost::Discard { filter, count } => {
            let one = *count == 1;
            let count = scope.emitter.constant(i64::from(*count));
            let hand = hand_test(lowering, scope, player, filter, count)?;
            let offered = if other {
                let held = hand_to_give(lowering, scope, payer)?;
                compare_at_least(scope, held, count)
            } else {
                hand.offered
            };
            Prepared {
                offered: Some(offered),
                hidden: hand.hidden,
                step: Step::Discard {
                    candidates: given_up(scope, hand.candidates, other),
                    count,
                    one,
                },
            }
        }
        Cost::CountedDiscard { filter, count } => {
            let count = values::lower_int(lowering, scope, count)?;
            let hand = hand_test(lowering, scope, player, filter, count)?;
            let offered = if other {
                let held = hand_to_give(lowering, scope, payer)?;
                compare_at_least(scope, held, count)
            } else {
                hand.offered
            };
            Prepared {
                offered: Some(offered),
                hidden: hand.hidden,
                step: Step::Discard {
                    candidates: given_up(scope, hand.candidates, other),
                    count,
                    one: false,
                },
            }
        }
        Cost::RandomDiscard { count } => {
            let one = *count == 1;
            let count = scope.emitter.constant(i64::from(*count));
            let size = hand_size(scope, player);
            Prepared {
                offered: Some(compare_at_least(scope, size, count)),
                hidden: None,
                step: Step::RandomDiscard { count, one },
            }
        }
        Cost::DiscardHand => Prepared {
            offered: None,
            hidden: None,
            step: Step::DiscardHand,
        },
        // A player can always pay 0 life, and no life while their life total
        // cannot change (CR 119.4b, 119.8).
        Cost::Life { amount } => {
            let amount = amount_of(lowering, scope, amount)?;
            let payable = player_facts::read(scope, player, PlayerFact::PayableLife);
            Prepared {
                offered: Some(compare_at_least(scope, payable, amount)),
                hidden: None,
                step: Step::Life { amount },
            }
        }
        Cost::Energy { amount } => {
            let amount = amount_of(lowering, scope, amount)?;
            let holder = objects::as_target(scope, player);
            let held = energy_of(scope, holder);
            Prepared {
                offered: Some(compare_at_least(scope, held, amount)),
                hidden: None,
                step: Step::Energy { holder, amount },
            }
        }
        Cost::Reveal { filter, count } => {
            // An any-number reveal is always possible, even for an empty
            // hand. Its candidates stay private until the reveal commits.
            let needed = scope.emitter.constant(i64::from(count.unwrap_or(0)));
            let hand = hand_test(lowering, scope, player, filter, needed)?;
            Prepared {
                offered: count.map(|_| hand.offered),
                hidden: count.and(hand.hidden),
                step: Step::Reveal {
                    candidates: hand.candidates,
                    count: count.map(|_| needed),
                    exact: false,
                },
            }
        }
        Cost::Behold { filter, permanents } => {
            let permanents = candidates(lowering, scope, permanents)?;
            let hand = movement::resolve_region(scope, RegionKind::Hand, Some(player));
            let cards = hand_cards(lowering, scope, hand, filter)?;
            let either = scope.emitter.register(ValueType::ObjectSet);
            scope.emitter.require(Capability::CandidateSelection);
            scope.emitter.push(Operation::Select {
                out: either,
                selector: SelectorKind::ObjectSetUnion,
                inputs: vec![cards, permanents],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            });
            let count = scope.emitter.constant(1);
            let held = hand_size(scope, player);
            let controlled = size_of(scope, permanents);
            let total = scope.emitter.register(ValueType::Int);
            scope.emitter.push(Operation::CheckedAdd {
                out: total,
                left: held,
                right: controlled,
            });
            Prepared {
                offered: Some(compare_at_least(scope, total, count)),
                hidden: Some(at_least(scope, either, count)),
                step: Step::Behold {
                    candidates: either,
                    count,
                    hand,
                },
            }
        }
        Cost::DiscardOrSacrifice { filter, sacrifice } => {
            let permanents = candidates(lowering, scope, sacrifice)?;
            let permanents = given_up(scope, permanents, other);
            let hand = movement::resolve_region(scope, RegionKind::Hand, Some(player));
            let cards = hand_cards(lowering, scope, hand, filter)?;
            let cards = given_up(scope, cards, other);
            let either = scope.emitter.register(ValueType::ObjectSet);
            scope.emitter.require(Capability::CandidateSelection);
            scope.emitter.push(Operation::Select {
                out: either,
                selector: SelectorKind::ObjectSetUnion,
                inputs: vec![cards, permanents],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            });
            let count = scope.emitter.constant(1);
            let held = hand_to_give(lowering, scope, payer)?;
            let controlled = size_of(scope, permanents);
            let total = scope.emitter.register(ValueType::Int);
            scope.emitter.push(Operation::CheckedAdd {
                out: total,
                left: held,
                right: controlled,
            });
            let offered = compare_at_least(scope, total, count);
            let hidden =
                (!matches!(filter, ir::ObjectFilter::Any)).then(|| at_least(scope, either, count));
            Prepared {
                offered: Some(offered),
                hidden,
                step: Step::DiscardOrSacrifice {
                    candidates: either,
                    count,
                    hand,
                },
            }
        }
    };
    Ok(prepared)
}

/// The player who pays.
#[derive(Clone, Copy)]
struct Payer {
    player: Register,
    /// It is another player than the controller of the ability.
    other: bool,
    /// They can decline the payment.
    optional: bool,
}

impl Payer {
    fn of(player: Register, pair: &Payment<'_>) -> Self {
        Self {
            player,
            other: !matches!(pair.player, ir::PlayerRef::AbilityController),
            optional: pair.optional,
        }
    }
}

/// The objects that the payer can give up now. The ability that asks another
/// player can be unable to make them sacrifice or discard (rules 101.2 and
/// 118.3).
fn given_up(scope: &mut Scope, objects: Register, other: bool) -> Register {
    if !other {
        return objects;
    }
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::ObjectsThatMayBeGivenUp,
        inputs: vec![objects],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

/// The size of the whole hand for a discard. It counts no card while the
/// ability can't make the payer discard.
fn hand_to_give(lowering: &mut Lowering, scope: &mut Scope, payer: Payer) -> Lowered<Register> {
    if !payer.other {
        return Ok(hand_size(scope, payer.player));
    }
    let hand = movement::resolve_region(scope, RegionKind::Hand, Some(payer.player));
    let cards = hand_cards(lowering, scope, hand, &ir::ObjectFilter::Any)?;
    let cards = given_up(scope, cards, payer.other);
    Ok(size_of(scope, cards))
}

/// The card that the event moved is a new object (CR 400.7). The payer can pay
/// with it only while it is still in that zone.
fn arrived_card<'c, 'a>(
    scope: &mut Scope,
    zone: RegionKind,
    destination: &'a ir::MovementDestination,
) -> Prepared<'c, 'a> {
    let card = scope.emitter.parameter(ValueType::Object);
    let owner = matches!(zone, RegionKind::Graveyard).then(|| {
        players::query_player(scope, QueryKind::ObjectOwner, Capability::OwnerQuery, card)
    });
    let region = movement::resolve_region(scope, zone, owner);
    let present = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: present,
        kind: QueryKind::ObjectInRegion,
        inputs: vec![card, region],
    });
    let cards = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::AsObjectSet {
        out: cards,
        input: card,
    });
    let needed = scope.emitter.constant(1);
    // The frame requests the capture of the card.
    scope.arrival_paid = true;
    Prepared {
        offered: Some(present),
        hidden: None,
        step: Step::Objects {
            candidates: cards,
            needed,
            count: None,
            act: Act::Move(destination),
        },
    }
}

/// The tests of a cost that takes cards from the payer's hand.
struct HandTest {
    offered: Register,
    candidates: Register,
    hidden: Option<Register>,
}

/// The offer reads only the size of the hand. Whether enough cards pass
/// `filter` is read after the payer accepts.
fn hand_test(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    filter: &ir::ObjectFilter,
    count: Register,
) -> Lowered<HandTest> {
    let size = hand_size(scope, player);
    let offered = compare_at_least(scope, size, count);
    let hand = movement::resolve_region(scope, RegionKind::Hand, Some(player));
    let candidates = hand_cards(lowering, scope, hand, filter)?;
    let hidden =
        (!matches!(filter, ir::ObjectFilter::Any)).then(|| at_least(scope, candidates, count));
    Ok(HandTest {
        offered,
        candidates,
        hidden,
    })
}

fn candidates(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Lowered<Register> {
    lowering.field("cost", |lowering| {
        // Cards of a graveyard. The object lowering reads permanents, not
        // cards.
        if let Some((players, filter)) = crate::oracle_node::object_domain::graveyard(objects) {
            return objects::graveyard_cards(lowering, scope, players, filter);
        }
        // The spell of the event, while it is still on the stack.
        if let ir::ObjectSet::InZone {
            objects: spell,
            zone: ir::EventZone::Stack,
        } = objects
            && let ir::ObjectSet::One(spell @ ir::ObjectRef::EventSubject) = spell.as_ref()
        {
            let spell = crate::oracle_node::objects::lower_object(lowering, scope, spell)?;
            if let Some(spell) = objects::singleton(scope, spell) {
                let stack = movement::resolve_region(scope, RegionKind::Stack, None);
                return Ok(still_in(scope, spell, stack));
            }
        }
        // Cards of the hand of a player that the effect names.
        if let ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Card,
            scope:
                ir::ZoneScope::Players {
                    zone: ir::EventZone::Hand,
                    players: ir::PlayerSet::One(owner),
                },
            filter,
        } = objects
        {
            let owner = players::lower_player(lowering, scope, owner)?;
            let hand = movement::resolve_region(scope, RegionKind::Hand, Some(owner));
            return hand_cards(lowering, scope, hand, filter);
        }
        match objects::lower_objects(lowering, scope, objects)? {
            objects::Objects::Set(candidates, _) => Ok(candidates),
            objects::Objects::One(_) => Err(lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Slot("payment candidates"),
            )),
        }
    })
}

/// Whether the source can transform or convert now.
fn can_transform(lowering: &mut Lowering, scope: &mut Scope) -> Lowered<Register> {
    let Some(source) = scope.source_information_target() else {
        return Err(lowering.refuse(
            "CostPart",
            &ir::ObjectRef::Source,
            // The engine supplies the source as the only target of the
            // program, so an ability with targets cannot name it.
            NodeCapability::Engine("transformation of the source in an ability with targets"),
        ));
    };
    let possible = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: possible,
        kind: QueryKind::SourceCanTransform,
        inputs: vec![source],
    });
    Ok(possible)
}

/// The cards of the payer's hand that `filter` admits. Only the
/// characteristics that a card has outside the battlefield are admitted.
fn hand_cards(
    lowering: &mut Lowering,
    scope: &mut Scope,
    hand: Register,
    filter: &ir::ObjectFilter,
) -> Lowered<Register> {
    let test = lowering.field("cost", |lowering| {
        objects::graveyard_filter(lowering, scope, filter)
    })?;
    let cards = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: cards,
        selector: SelectorKind::ObjectsInRegion,
        inputs: vec![hand],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    objects::select_matching(lowering, scope, cards, MAXIMUM_BOUNDED_ITEMS, test)
}

fn amount_of(lowering: &mut Lowering, scope: &mut Scope, amount: &ir::Expr) -> Lowered<Register> {
    lowering.field("cost", |lowering| {
        values::nonnegative(lowering, scope, amount)
    })
}

/// Whether the player's library holds that many cards. A player can't choose
/// to mill more cards than are in their library (rule 701.17b).
pub(in crate::oracle_node) fn library_holds(
    scope: &mut Scope,
    player: Register,
    count: i64,
) -> Register {
    let size = library_size(scope, player);
    let count = scope.emitter.constant(count);
    compare_at_least(scope, size, count)
}

/// The number of cards in a library is public.
fn library_size(scope: &mut Scope, player: Register) -> Register {
    let library = movement::resolve_region(scope, RegionKind::Library, Some(player));
    let size = scope.emitter.register(ValueType::Int);
    // The region owner above declares what this count reads.
    scope.emitter.push(Operation::Query {
        out: size,
        kind: QueryKind::RegionObjectCount,
        inputs: vec![library],
    });
    size
}

/// Whether the whole action of an offer is that the ability's controller
/// planeswalks.
pub(super) fn planeswalks(body: &ir::Program) -> bool {
    matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation: ir::Operation::Keyword {
                actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                action: ir::KeywordAction::Planeswalk,
            },
            ..
        }]
    )
}

/// Only the planar controller of a Planechase game can planeswalk, so no
/// other player is asked (rules 608.2d and 701.31a).
pub(super) fn planeswalk_offer_test(
    scope: &mut Scope,
    player: Register,
    body: &ir::Program,
) -> Option<Register> {
    planeswalks(body).then(|| {
        let tag = scope
            .emitter
            .constant(i64::from(PlayerFact::MayPlaneswalk.tag()));
        let can = scope.emitter.register(ValueType::Int);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out: can,
            kind: QueryKind::PlayerFact,
            inputs: vec![player, tag],
        });
        let one = scope.emitter.constant(1);
        compare_at_least(scope, can, one)
    })
}

/// The test of an offer whose whole action is to move the top card of the
/// decider's library if it matches: the decider looked at that card, so one
/// that does not match leaves nothing to ask (rule 608.2d).
pub(super) fn top_card_offer_test(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    decider: &ir::PlayerRef,
    body: &ir::Program,
) -> Lowered<Option<Register>> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::MoveTopCard {
                    actor: ir::PlayerSet::One(actor),
                    cards,
                    ..
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return Ok(None);
    };
    // The payer looked only at their own library.
    if !matches!(
        (actor, decider),
        (
            ir::PlayerRef::AbilityController,
            ir::PlayerRef::AbilityController
        )
    ) {
        return Ok(None);
    }
    let top = top_card(lowering, scope, player, cards)?;
    let count = scope.emitter.constant(1);
    Ok(Some(at_least(scope, top, count)))
}

/// The top card of the payer's library, if `filter` admits it.
fn top_card(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    filter: &ir::ObjectFilter,
) -> Lowered<Register> {
    let test = lowering.field("cost", |lowering| {
        objects::graveyard_filter(lowering, scope, filter)
    })?;
    let library = movement::resolve_region(scope, RegionKind::Library, Some(player));
    let one = scope.emitter.constant(1);
    let top = objects::top_cards(scope, library, one, 1);
    objects::select_matching(lowering, scope, top, 1, test)
}

pub(in crate::oracle_node) fn energy_of(scope: &mut Scope, holder: Register) -> Register {
    let kind = scope.emitter.constant(CounterKind::Energy.runtime_tag());
    let held = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: held,
        kind: QueryKind::ObjectCounterCount,
        inputs: vec![holder, kind],
    });
    held
}

/// Remove that many energy counters from their holder (rule 107.14).
pub(in crate::oracle_node) fn pay_energy(scope: &mut Scope, holder: Register, amount: Register) {
    let kind = scope.emitter.constant(CounterKind::Energy.runtime_tag());
    let paid = negated(scope, amount);
    operation::propose(
        scope,
        ProposalKind::CounterChange,
        Capability::CounterChangeProposal,
        &[holder, kind, paid],
    );
}

fn negated(scope: &mut Scope, amount: Register) -> Register {
    let out = scope.emitter.register(ValueType::Int);
    scope
        .emitter
        .push(Operation::CheckedNegate { out, input: amount });
    out
}

/// The number of cards in a hand is public.
fn hand_size(scope: &mut Scope, player: Register) -> Register {
    let size = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: size,
        kind: QueryKind::PlayerHandSize,
        inputs: vec![player],
    });
    size
}

/// Carry out one part of the payment `receipt`. `part` is its place in the
/// cost, when the consequence names what it took.
fn carry_out(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    (receipt, part): (u32, Option<u32>),
    step: &Step<'_, '_>,
) -> Lowered<()> {
    match step {
        Step::Paid => {}
        Step::Act(program, actor) => {
            let previous_actor = std::mem::replace(&mut scope.other_payer, *actor);
            let start = scope.emitter.current_block().len();
            let paying = std::mem::replace(&mut scope.paying_cost, true);
            let lowered = lowering.field("cost", |lowering| {
                body::lower_program(lowering, scope, program)
            });
            scope.paying_cost = paying;
            scope.other_payer = previous_actor;
            lowered?;
            if part.is_some() {
                let taken = moved_without_choice(scope, start, program);
                record(scope, receipt, part, taken);
            }
        }
        Step::Objects {
            candidates,
            needed,
            count: Some(_),
            act: Act::Sacrifice,
        } if scope
            .gathered_payment
            .and_then(|sets| sets.sacrifices)
            .is_some() =>
        {
            let chosen = select(scope, player, *candidates, *needed);
            if let Some(tag) = scope.gathered_payment.and_then(|sets| sets.sacrifices) {
                join(scope, tag, chosen);
            }
        }
        Step::Discard {
            candidates, count, ..
        } if scope
            .gathered_payment
            .and_then(|sets| sets.discards)
            .is_some() =>
        {
            let chosen = select(scope, player, *candidates, *count);
            if let Some(tag) = scope.gathered_payment.and_then(|sets| sets.discards) {
                join(scope, tag, chosen);
            }
        }
        Step::Objects {
            candidates,
            needed,
            count,
            act,
        } => {
            let chosen = if count.is_some() {
                select(scope, player, *candidates, *needed)
            } else {
                *candidates
            };
            let taken = act_on(
                lowering,
                scope,
                player,
                (receipt, part),
                *act,
                chosen,
                *count,
            )?;
            record(scope, receipt, part, taken);
        }
        Step::Pair { first, second, act } => {
            take_pair(lowering, scope, player, receipt, (*first, *second), *act)?;
        }
        Step::AnyNumber { candidates, act } => {
            let chosen = select_up_to(scope, player, *candidates);
            let maximum = Some(MAXIMUM_BOUNDED_ITEMS);
            let taken = act_on(
                lowering,
                scope,
                player,
                (receipt, part),
                *act,
                chosen,
                maximum,
            )?;
            record(scope, receipt, part, taken);
        }
        Step::Discard {
            candidates,
            count,
            one,
        } => {
            let chosen = select(scope, player, *candidates, *count);
            discarding(scope, receipt, (part, *one), |scope| discard(scope, chosen));
        }
        Step::RandomDiscard { count, one } => discarding(scope, receipt, (part, *one), |scope| {
            apply(scope, ActionKind::DiscardRandom, [player, *count]);
        }),
        Step::DiscardHand => {
            let mark = scope.emitter.mark();
            discarding(scope, receipt, (part, false), |scope| {
                apply(scope, ActionKind::DiscardHand, [player]);
            });
            crate::oracle_node::performed::note_paid_discard(scope, receipt, mark);
        }
        // Paying life is losing that much life (CR 119.4).
        Step::Life { amount } => {
            let lost = negated(scope, *amount);
            operation::propose(
                scope,
                ProposalKind::LifeChange,
                Capability::LifeChangeProposal,
                &[player, lost],
            );
        }
        Step::Energy { holder, amount } => pay_energy(scope, *holder, *amount),
        Step::Reveal {
            candidates,
            count,
            exact,
        } => {
            let chosen = if *exact {
                *candidates
            } else {
                match count {
                    Some(count) => select(scope, player, *candidates, *count),
                    None => select_up_to(scope, player, *candidates),
                }
            };
            let viewers = players::turn_order(scope);
            operation::propose(
                scope,
                ProposalKind::Reveal,
                Capability::RevealProposal,
                &[chosen, viewers],
            );
            // A reveal does not move its inputs. Preserve the selected set
            // for counts in this payment's accepted branch only.
            let side = Ok(paid::Side {
                set: chosen,
                facts: paid::Facts::Number,
            });
            record(
                scope,
                receipt,
                part,
                Some(paid::Paid {
                    before: side,
                    after: side,
                    one: false,
                    exiled: false,
                    entered: false,
                }),
            );
        }
        Step::Behold {
            candidates,
            count,
            hand,
        } => {
            let chosen = select(scope, player, *candidates, *count);
            // Only a chosen card of the hand is revealed.
            let revealed = still_in(scope, chosen, *hand);
            let viewers = players::turn_order(scope);
            operation::propose(
                scope,
                ProposalKind::Reveal,
                Capability::RevealProposal,
                &[revealed, viewers],
            );
        }
        Step::DiscardOrSacrifice {
            candidates,
            count,
            hand,
        } => {
            let chosen = select(scope, player, *candidates, *count);
            // Split the choice before either action changes a zone.
            let battlefield = movement::resolve_region(scope, RegionKind::Battlefield, None);
            let sacrificed = still_in(scope, chosen, battlefield);
            let discarded = still_in(scope, chosen, *hand);
            let sets = scope.gathered_payment.unwrap_or_default();
            if let (Some(sacrifices), Some(discards)) = (sets.sacrifices, sets.discards) {
                join(scope, sacrifices, sacrificed);
                join(scope, discards, discarded);
            } else {
                apply(scope, ActionKind::BatchSacrifice, [sacrificed]);
                discard(scope, discarded);
            }
        }
    }
    Ok(())
}

/// The object that the one member of `set` became.
fn successor(scope: &mut Scope, set: Register) -> Register {
    let before = scope.emitter.register(ValueType::Object);
    let after = scope.emitter.register(ValueType::Object);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: before,
        kind: QueryKind::SoleObject,
        inputs: vec![set],
    });
    scope.emitter.push(Operation::Query {
        out: after,
        kind: QueryKind::ImmediateSuccessor,
        inputs: vec![before],
    });
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope
        .emitter
        .push(Operation::AsObjectSet { out, input: after });
    out
}

fn record(scope: &mut Scope, receipt: u32, part: Option<u32>, taken: Option<paid::Paid>) {
    if let (Some(part), Some(taken)) = (part, taken) {
        scope.paid.insert((receipt, part), taken);
    }
}

/// Discard, and record the cards. The engine collects the cards of each
/// discard of the resolution, so they are this part's own only when nothing
/// before it can discard. The one cost of a resolution that the engine pays
/// as a whole is mana.
fn discarding(
    scope: &mut Scope,
    receipt: u32,
    (part, one): (Option<u32>, bool),
    discard: impl FnOnce(&mut Scope),
) {
    let alone = scope.emitter.open_operations().all(|operation| {
        matches!(operation, Operation::PayCost { .. }) || receipt::cannot_discard(operation)
    });
    discard(scope);
    if part.is_none() {
        return;
    }
    let cards = if alone {
        Ok(paid::Side {
            set: receipt::load(scope, DISCARDED_CARDS_CAPTURE, ValueType::ObjectSet),
            facts: paid::Facts::Cards,
        })
    } else {
        Err("cards of one of two discards")
    };
    let taken = paid::Paid {
        before: cards,
        after: cards,
        one,
        exiled: false,
        entered: false,
    };
    record(scope, receipt, part, Some(taken));
}

fn apply<const N: usize>(scope: &mut Scope, kind: ActionKind, inputs: [Register; N]) {
    crate::oracle_node::operation::apply(scope, kind, inputs.to_vec(), MAXIMUM_BOUNDED_ITEMS);
}

fn discard(scope: &mut Scope, cards: Register) {
    let mode = scope
        .emitter
        .constant(i64::from(ObjectSetZoneChangeMode::Discard.tag()));
    apply(scope, ActionKind::ObjectSetZoneChange, [cards, mode]);
}

fn still_in(scope: &mut Scope, objects: Register, region: Register) -> Register {
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::ObjectsInSetInRegion,
        inputs: vec![objects, region],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

/// Offer the payment and return the register of the answer.
pub(in crate::oracle_node) fn ask(scope: &mut Scope, player: Register) -> Register {
    let options = scope.emitter.register(ValueType::DecisionOptionSet);
    let accepted = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.push(Operation::Select {
        out: options,
        selector: SelectorKind::BooleanOptions,
        inputs: Vec::new(),
        maximum: 2,
    });
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.push(Operation::Choose {
        out: accepted,
        player,
        options,
        kind: DecisionKind::Boolean,
        continuation_slot,
        maximum: 1,
    });
    accepted
}

fn size_of(scope: &mut Scope, objects: Register) -> Register {
    let size = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out: size,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![objects],
    });
    size
}

pub(in crate::oracle_node) fn at_least(
    scope: &mut Scope,
    objects: Register,
    count: Register,
) -> Register {
    let size = size_of(scope, objects);
    compare_at_least(scope, size, count)
}

fn compare_at_least(scope: &mut Scope, size: Register, count: Register) -> Register {
    let payable = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: payable,
        comparison: IntegerComparison::GreaterThanOrEqual,
        left: size,
        right: count,
    });
    payable
}

/// Do `act` to the chosen objects as one event. The result is what it took,
/// when the consequence names it.
fn act_on(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    (receipt, part): (u32, Option<u32>),
    act: Act<'_>,
    chosen: Register,
    count: Option<u16>,
) -> Lowered<Option<paid::Paid>> {
    let one = count.is_none_or(|count| count == 1);
    let read = part.is_some();
    let same = |facts| {
        let side = Ok(paid::Side { set: chosen, facts });
        read.then_some(paid::Paid {
            before: side,
            after: side,
            one,
            exiled: false,
            entered: false,
        })
    };
    let selected = || ir::ObjectSet::Selected(ir::ResultId(receipt));
    let operation = match act {
        Act::Sacrifice => {
            apply(scope, ActionKind::BatchSacrifice, [chosen]);
            return Ok(read.then(|| {
                let set = receipt::load(scope, SACRIFICED_OBJECTS_CAPTURE, ValueType::ObjectSet);
                // "That card" of one sacrificed permanent (rule 400.7j). The
                // new objects of several are not paired with their old ones.
                let after = if count == Some(1) {
                    Ok(paid::Side {
                        set: successor(scope, set),
                        facts: paid::Facts::Cards,
                    })
                } else {
                    Err("new cards of a paid sacrifice")
                };
                paid::Paid {
                    before: Ok(paid::Side {
                        set,
                        facts: paid::Facts::LastKnown,
                    }),
                    after,
                    one,
                    exiled: false,
                    entered: false,
                }
            }));
        }
        Act::Blight(counters) => {
            blight(lowering, scope, chosen, counters)?;
            return Ok(same(paid::Facts::LastKnown));
        }
        Act::ShuffleIn => {
            let maximum = count.unwrap_or(1);
            // The cards go to a library, so only their number stays known.
            zone_groups::shuffle_chosen(lowering, scope, chosen, maximum, player)?;
            return Ok(same(paid::Facts::Number));
        }
        Act::Tap => ir::Operation::SetTapped {
            objects: selected(),
            tapped: true,
        },
        Act::Untap => ir::Operation::SetTapped {
            objects: selected(),
            tapped: false,
        },
        Act::Move(destination) => ir::Operation::Move {
            objects: selected(),
            destination: destination.clone(),
            qualifiers: Vec::new(),
        },
    };
    let earlier = scope
        .selections
        .insert(receipt, (chosen, count.unwrap_or(1)));
    let start = scope.emitter.current_block().len();
    let mark = scope.emitter.mark();
    let lowered = lowering.field("cost", |lowering| {
        body::lower_program(
            lowering,
            scope,
            &ir::Program {
                instructions: vec![instruction(operation.clone())],
            },
        )
    });
    match earlier {
        Some(earlier) => scope.selections.insert(receipt, earlier),
        None => scope.selections.remove(&receipt),
    };
    lowered?;
    let Act::Move(destination) = act else {
        return Ok(same(paid::Facts::LastKnown));
    };
    if scope.recorded_payment == Some(receipt) && part == Some(0) {
        // Read the actual departures across the whole move, including its
        // per-owner loop. The total is scoped to this instruction.
        let departed = performed::of_one_move(scope, receipt, &operation, mark, |scope| {
            performed::departed(scope, receipt, None)
        });
        let departed = departed.ok_or_else(|| {
            lowering.refuse(
                "Cost",
                &operation,
                NodeCapability::Engine("departure receipt of the recorded payment"),
            )
        })?;
        return Ok(Some(paid::Paid {
            before: Ok(paid::Side {
                set: departed,
                facts: paid::Facts::LastKnown,
            }),
            after: Err("new cards of a paid move to hand"),
            one,
            exiled: false,
            entered: false,
        }));
    }
    if !read {
        return Ok(None);
    }
    let mut taken = moved(scope, chosen, start, destination, one);
    // An entry that asks a question has no result of its own. Its permanents
    // are those that this instruction put onto the battlefield.
    if taken.after.is_err()
        && matches!(destination, ir::MovementDestination::Battlefield { .. })
        && let Some(set) = performed::of_one_move(scope, receipt, &operation, mark, |scope| {
            performed::entries(scope, receipt)
        })
    {
        taken.after = Ok(paid::Side {
            set,
            facts: paid::Facts::LastKnown,
        });
        taken.entered = true;
    }
    Ok(Some(taken))
}

/// A move without a selection can take one announced target or the whole
/// hand. Record the committed successors even when the set is empty. The
/// decision to pay is independent of its size (rules 118.12 and 400.7).
fn moved_without_choice(
    scope: &mut Scope,
    start: usize,
    program: &ir::Program,
) -> Option<paid::Paid> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Move {
                    objects,
                    destination,
                    qualifiers,
                },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    if matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Target { .. })) {
        return arrivals(scope, start, destination, true);
    }
    if !qualifiers.is_empty()
        || !matches!(
            objects::controller_hand_filter(objects),
            Some(ir::ObjectFilter::Any)
        )
        || !movement::face_down::destination(destination)
    {
        return None;
    }
    let mut taken = arrivals(scope, start, destination, false)?;
    // Neither the earlier hand nor the face-down cards grant a look. The
    // successor set supports membership and size without revealing a face.
    taken.before = Err("prior characteristics of a hidden payment");
    taken.after = taken.after.map(|side| paid::Side {
        facts: paid::Facts::Number,
        ..side
    });
    taken.exiled = false;
    Some(taken)
}

/// The departed objects and the arrivals of the one move that a payment made
/// after `start` (rules 400.7 and 608.2h). A move without a result leaves
/// only the number of the chosen objects.
fn moved(
    scope: &mut Scope,
    chosen: Register,
    start: usize,
    destination: &ir::MovementDestination,
    one: bool,
) -> paid::Paid {
    arrivals(scope, start, destination, one).unwrap_or(paid::Paid {
        before: Ok(paid::Side {
            set: chosen,
            facts: paid::Facts::Number,
        }),
        after: Err("result of a paid move of this form"),
        one,
        exiled: false,
        entered: false,
    })
}

/// `None` is a move without a result.
fn arrivals(
    scope: &mut Scope,
    start: usize,
    destination: &ir::MovementDestination,
    one: bool,
) -> Option<paid::Paid> {
    let mut moves = scope.emitter.current_block()[start..]
        .iter()
        .filter(|made| movement_of(made));
    let made = moves.next().filter(|_| moves.next().is_none()).cloned()?;
    let Some((Operation::ProposeEventWithResult { out, .. }, arrived)) =
        scope.emitter.made_move(&made)
    else {
        return None;
    };
    let entered = matches!(destination, ir::MovementDestination::Battlefield { .. });
    let facts = if entered {
        paid::Facts::LastKnown
    } else {
        paid::Facts::Cards
    };
    Some(paid::Paid {
        before: Ok(paid::Side {
            set: out,
            facts: paid::Facts::LastKnown,
        }),
        after: Ok(paid::Side {
            set: arrived,
            facts,
        }),
        one,
        exiled: matches!(
            destination,
            ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                ..
            }
        ),
        entered,
    })
}

fn movement_of(made: &Operation) -> bool {
    move_results::batch_move(made).is_some()
        || matches!(
            made,
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                ..
            } | Operation::ProposeEventWithResult {
                kind: ProposalKind::ZoneMove,
                ..
            }
        )
}

/// Put the counters of a blight on the chosen creature.
fn blight(
    lowering: &mut Lowering,
    scope: &mut Scope,
    chosen: Register,
    counters: u16,
) -> Lowered<()> {
    let kind = scope
        .emitter
        .constant(CounterKind::MinusOneMinusOne.runtime_tag());
    let amount = scope.emitter.constant(i64::from(counters));
    objects::Objects::Set(chosen, 1).each(lowering, scope, |_, scope, creature| {
        operation::propose(
            scope,
            ProposalKind::CounterChange,
            Capability::CounterChangeProposal,
            &[creature, kind, amount],
        );
        Ok(())
    })
}

/// The payer names any number of the candidates, also none.
fn select_up_to(scope: &mut Scope, player: Register, candidates: Register) -> Register {
    let count = size_of(scope, candidates);
    let required = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: required,
        value: false,
    });
    apply(
        scope,
        ActionKind::ObjectSelection,
        [player, candidates, count, required],
    );
    chosen_objects(scope)
}

/// The payer names the objects to pay with.
fn select(scope: &mut Scope, player: Register, candidates: Register, count: Register) -> Register {
    apply(
        scope,
        ActionKind::ObjectSelection,
        [player, candidates, count],
    );
    chosen_objects(scope)
}

/// Read the objects of the selection that was just made.
fn chosen_objects(scope: &mut Scope) -> Register {
    scope.emitter.capture(CaptureSpec {
        tag: SELECTED_OBJECTS_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    let chosen = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::LoadCapture {
        out: chosen,
        capture_tag: SELECTED_OBJECTS_CAPTURE,
    });
    chosen
}

/// Lower what depends on the payment. The frame checks its decisions.
pub(in crate::oracle_node) fn consequence(
    lowering: &mut Lowering,
    scope: &mut Scope,
    name: &'static str,
    program: &ir::Program,
) -> Lowered<()> {
    if program.instructions.is_empty() {
        return Ok(());
    }
    let operations = block(lowering, scope, |lowering, scope| {
        // A consequence can join the receipt of a paid exile to a second
        // exile. The second receipt belongs only to this successful branch.
        let local = scope.paid.values().any(|paid| paid.exiled);
        let previous = scope.branch_blocks;
        let held = local.then(|| scope.batch_moves.clone());
        if local {
            scope.branch_blocks = scope.emitter.depth();
        }
        let lowered = lowering.field(name, |lowering| {
            body::lower_program(lowering, scope, program)
        });
        scope.branch_blocks = previous;
        if let Some(held) = held {
            scope.batch_moves = held;
        }
        lowered
    })?;
    scope.branch_decision |= !operations.iter().all(choice_prefix::completes);
    for operation in operations {
        scope.emitter.push(operation);
    }
    Ok(())
}

/// Emit one block, so that its instructions can share registers.
fn block(
    lowering: &mut Lowering,
    scope: &mut Scope,
    emit: impl FnOnce(&mut Lowering, &mut Scope) -> Lowered<()>,
) -> Lowered<Vec<Operation>> {
    let extent = std::mem::replace(&mut scope.extent, Extent::Branch);
    scope.emitter.open_block();
    let lowered = emit(lowering, scope);
    let operations = scope.emitter.close_block();
    scope.extent = extent;
    lowered?;
    Ok(operations)
}

#[cfg(test)]
#[path = "accepted_payment_tests.rs"]
mod tests;
