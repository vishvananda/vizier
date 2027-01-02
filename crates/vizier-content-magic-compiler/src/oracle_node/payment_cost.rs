//! What a cost paid during a resolution asks of its payer (CR 118.12).
//!
//! Each cost part is read by itself and each instruction of a player action by
//! itself. A part that is not lowered exactly has no reading, and its payment
//! keeps the refusal of the caller. An instruction whose possibility has no
//! test is named in the refusal.
//!
//! One test per part is read before the offer, so two parts that could need
//! the same thing have no reading.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::gather::Gather as _;
use crate::oracle_node::players::same_player;
use std::borrow::Cow;

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;
use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, MAXIMUM_POSSIBLE_BRANCHES, RegionKind};

use crate::oracle_node::bindings::{EventBinding, EventPlayer, Resolution, Scope};
use crate::oracle_node::card_choice;
use crate::oracle_node::context::Lowering;

#[path = "payment_mana.rs"]
pub(super) mod payment_mana;
use payment_mana::ManaPart;

#[path = "payment_possibility.rs"]
mod possibility;
use possibility::{Requirement, hand_of, requirement};

/// What the payer does to pay.
#[expect(
    clippy::large_enum_variant,
    reason = "a cost lives only while one payment is lowered"
)]
pub(super) enum Cost<'a> {
    /// Pay mana (CR 118.12). The payment itself says whether it was possible.
    Mana(ManaPart<'a>),
    /// Instructions that can be carried out whenever `need` is met.
    Act {
        program: Cow<'a, ir::Program>,
        need: Option<Need<'a>>,
    },
    /// Move the card that the event put into a graveyard or into exile.
    Arrived {
        zone: RegionKind,
        destination: &'a ir::MovementDestination,
    },
    /// Do `act` to `count` of these objects, or to the one the cost names.
    Objects {
        objects: ir::ObjectSet,
        count: Option<u16>,
        act: Act<'a>,
    },
    /// Do `act` to one object of each set, as one event. The two are
    /// different objects, also when one object is in both sets.
    Pair {
        first: &'a ir::ObjectSet,
        second: &'a ir::ObjectSet,
        act: Act<'a>,
    },
    /// Behold (CR 701.4a): choose a permanent that the payer controls, or
    /// reveal a card of the payer's hand, with the quality of the filter.
    Behold {
        filter: ir::ObjectFilter,
        permanents: ir::ObjectSet,
    },
    /// Do `act` to as many of these objects as the payer names, also none.
    AnyNumber {
        objects: ir::ObjectSet,
        act: Act<'a>,
    },
    /// Do `act` to chosen cards of the payer's hand.
    HandCards {
        filter: &'a ir::ObjectFilter,
        count: u16,
        act: Act<'a>,
    },
    /// Discard chosen cards of the payer's hand.
    Discard {
        filter: &'a ir::ObjectFilter,
        count: u16,
    },
    /// Discard as many cards as an amount says, read before the offer.
    CountedDiscard {
        filter: &'a ir::ObjectFilter,
        count: &'a ir::Expr,
    },
    /// Discard cards at random (CR 701.9b).
    RandomDiscard { count: u16 },
    /// Discard the whole hand. An empty hand can be discarded.
    DiscardHand,
    /// Discard one card or sacrifice one of `sacrifice`, as the payer likes.
    DiscardOrSacrifice {
        filter: &'a ir::ObjectFilter,
        sacrifice: ir::ObjectSet,
    },
    /// Pay life (CR 119.4).
    Life { amount: &'a ir::Expr },
    /// Pay energy counters (CR 107.14).
    Energy { amount: &'a ir::Expr },
    /// Reveal chosen cards of the payer's hand. `None` is any number,
    /// including zero, chosen after the payer accepts the offer.
    Reveal {
        filter: &'a ir::ObjectFilter,
        count: Option<u16>,
    },
}

/// Why a cost has no reading.
pub(super) enum Unread<'a> {
    Cost,
    /// Whether this instruction is possible has no test.
    Instruction(&'a ir::Operation),
}

/// What a part can use up. Two parts of one cost must not share a bit.
mod claim {
    pub(super) const LIFE: u16 = 1;
    pub(super) const ENERGY: u16 = 1 << 1;
    pub(super) const PERMANENTS: u16 = 1 << 2;
    pub(super) const HAND: u16 = 1 << 3;
    pub(super) const LIBRARY: u16 = 1 << 4;
    pub(super) const GRAVEYARD: u16 = 1 << 5;
    pub(super) const EXILE: u16 = 1 << 6;
    pub(super) const MANA: u16 = 1 << 7;
    pub(super) const ALL: u16 = (1 << 8) - 1;
}

/// What must exist before the payer can carry out some instructions.
pub(super) enum Need<'a> {
    /// At least `count` of these objects, which every player sees.
    Public {
        objects: Cow<'a, ir::ObjectSet>,
        count: u16,
    },
    /// At least `count` cards of the payer's hand that `filter` admits.
    Hand {
        filter: &'a ir::ObjectFilter,
        count: u16,
    },
    /// At least `amount` cards in the payer's library (CR 701.17b).
    Library { amount: Cow<'a, ir::Expr> },
    /// The top card of the payer's library is one of `filter`. Only the payer
    /// sees it, so it is read after they accept.
    TopCard { filter: &'a ir::ObjectFilter },
    /// At least `count` of these cards of a hand that the payer saw. Another
    /// player cannot see them, so the count is read after the payer accepts.
    Observed {
        objects: Cow<'a, ir::ObjectSet>,
        count: u16,
    },
    /// The source can transform or convert (CR 701.27, 701.28).
    Transform,
}

/// What a payment does to its objects.
#[derive(Clone, Copy)]
pub(super) enum Act<'a> {
    Sacrifice,
    Tap,
    Untap,
    Move(&'a ir::MovementDestination),
    /// Put this many -1/-1 counters on the object (CR 701.68a).
    Blight(u16),
    /// Shuffle the cards into the payer's library.
    ShuffleIn,
}

/// The player who pays and whether the player can decline.
#[derive(Clone, Copy)]
pub(super) struct Terms<'a> {
    pub(super) player: &'a ir::PlayerRef,
    pub(super) optional: bool,
    /// The instructions are an option of a choice and no cost, so doing a
    /// part of "as many as can" is possible (CR 609.3).
    pub(super) partial: bool,
}

/// The filter of a card that the cost does not restrict.
const ANY_CARD: &ir::ObjectFilter = &ir::ObjectFilter::Any;

/// The mana costs of a choice between several. A payment request names its
/// cost, so the payer can decline one and accept a later one. Another
/// alternative would ask the same question for each, so it has no reading.
///
/// Work: one visit of each alternative.
pub(super) fn mana_alternatives<'a>(
    scope: &Scope,
    terms: Terms<'a>,
    cost: &'a ir::Cost,
) -> Option<Vec<Cost<'a>>> {
    let [ir::CostPart::Choice(options)] = cost.parts.as_slice() else {
        return None;
    };
    if !terms.optional {
        return None;
    }
    options
        .iter()
        .map(|option| {
            let [ir::CostPart::Mana(mana)] = option.parts.as_slice() else {
                return None;
            };
            payment_mana::read(scope, mana, None).map(Cost::Mana)
        })
        .collect()
}

/// The symbols of a printed mana cost without an X, which a payment of any
/// amount holds beside its X.
pub(in crate::oracle_node) fn fixed_mana(
    scope: &Scope,
    symbols: &[ir::ManaSymbol],
) -> Option<Vec<vizier_rules::ManaCostSymbol>> {
    payment_mana::read(scope, symbols, None).map(|part| part.symbols)
}

/// The costs of a choice between several, each read by itself. The payer names
/// one of them, so each needs a reading.
///
/// Work: one visit of each alternative.
pub(super) fn alternatives<'a>(
    lowering: &Lowering,
    scope: &Scope,
    terms: Terms<'a>,
    cost: &'a ir::Cost,
) -> Option<Vec<Vec<Cost<'a>>>> {
    let [ir::CostPart::Choice(options)] = cost.parts.as_slice() else {
        return None;
    };
    // The number of options and the refusal to pay are one decision.
    if !(2..usize::from(MAXIMUM_POSSIBLE_BRANCHES)).contains(&options.len()) {
        return None;
    }
    options
        .iter()
        .map(|option| read(lowering, scope, terms, option).ok())
        .collect()
}

/// Read each part of a cost. The payer pays them in the listed order.
///
/// Work: one visit of each part and instruction, and of each pair of parts.
pub(super) fn read<'a>(
    lowering: &Lowering,
    scope: &Scope,
    terms: Terms<'a>,
    cost: &'a ir::Cost,
) -> Result<Vec<Cost<'a>>, Unread<'a>> {
    if cost.parts.is_empty() {
        return Err(Unread::Cost);
    }
    let parts = cost
        .parts
        .iter()
        .map(|part| read_part(lowering, scope, terms, part))
        .collect::<Result<Vec<_>, _>>()?;
    if parts.len() > 1 && !independent(&parts) {
        return Err(Unread::Cost);
    }
    // The engine refuses the decline of a required mana payment while the
    // pool covers it (CR 118.3c). A required cost of mana and more has no
    // single test for that.
    if !terms.optional && parts.len() > 1 && parts.iter().any(|part| matches!(part, Cost::Mana(_)))
    {
        return Err(Unread::Cost);
    }
    Ok(parts)
}

/// Whether the test of each part stays true while the earlier parts are paid.
fn independent(parts: &[Cost<'_>]) -> bool {
    let mut used = 0;
    let mut drawn = false;
    let mut selections = 0;
    for part in parts {
        let claimed = claims(part);
        if used & claimed != 0 || (drawn && claimed & claim::HAND != 0) || !fixed_amounts(part) {
            return false;
        }
        used |= claimed;
        drawn |= draws(part);
        selections += usize::from(part.selects());
    }
    // The chosen objects of a payment have one capture.
    selections <= 1
}

impl Cost<'_> {
    /// Whether the payer names objects while paying.
    pub(super) const fn selects(&self) -> bool {
        matches!(
            self,
            Self::Objects { count: Some(_), .. }
                | Self::Pair { .. }
                | Self::AnyNumber { .. }
                | Self::HandCards { .. }
                | Self::Discard { .. }
                | Self::CountedDiscard { .. }
                | Self::DiscardOrSacrifice { .. }
                | Self::Behold { .. }
                | Self::Reveal { .. }
        )
    }
}

/// An earlier part could change the value of a computed amount.
fn fixed_amounts(part: &Cost<'_>) -> bool {
    let amount = if let Cost::Life { amount } | Cost::Energy { amount } = part {
        Some(*amount)
    } else if let Cost::Act {
        need: Some(Need::Library { amount }),
        ..
    } = part
    {
        Some(amount.as_ref())
    } else {
        None
    };
    amount.is_none_or(|amount| matches!(amount, ir::Expr::Constant(_)))
}

fn draws(part: &Cost<'_>) -> bool {
    let Cost::Act { program, .. } = part else {
        return false;
    };
    program.instructions.iter().any(|instruction| {
        matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::Draw { .. },
                ..
            }
        )
    })
}

/// A move of cards can use up the cards of any zone.
const MOVED: u16 = claim::ALL & !(claim::LIFE | claim::ENERGY | claim::MANA);

fn claims(part: &Cost<'_>) -> u16 {
    match part {
        Cost::Mana(_) => claim::MANA,
        Cost::Act { program, .. } => program.instructions.iter().fold(0, |used, instruction| {
            let ir::Instruction::Effect { operation, .. } = instruction else {
                return claim::ALL;
            };
            used | operation_claims(operation)
        }),
        Cost::Arrived { zone, .. } => {
            if matches!(zone, RegionKind::Graveyard) {
                claim::GRAVEYARD
            } else {
                claim::EXILE
            }
        }
        Cost::Objects { act, .. } | Cost::AnyNumber { act, .. } => match act {
            Act::Sacrifice | Act::Tap | Act::Untap | Act::Blight(_) => claim::PERMANENTS,
            Act::Move(_) | Act::ShuffleIn => MOVED,
        },
        Cost::HandCards { .. } | Cost::Pair { .. } => MOVED,
        Cost::Discard { .. }
        | Cost::CountedDiscard { .. }
        | Cost::RandomDiscard { .. }
        | Cost::DiscardHand
        | Cost::Reveal { .. } => claim::HAND,
        Cost::DiscardOrSacrifice { .. } | Cost::Behold { .. } => claim::HAND | claim::PERMANENTS,
        Cost::Life { .. } => claim::LIFE,
        Cost::Energy { .. } => claim::ENERGY,
    }
}

/// An instruction that this list does not name can use up anything.
fn operation_claims(operation: &ir::Operation) -> u16 {
    if matches!(
        operation,
        ir::Operation::Draw { .. } | ir::Operation::Mill { .. }
    ) {
        claim::LIBRARY
    } else if matches!(
        operation,
        ir::Operation::GainLife { .. } | ir::Operation::LoseLife { .. }
    ) {
        claim::LIFE
    } else if matches!(operation, ir::Operation::DealDamage { .. }) {
        claim::LIFE | claim::PERMANENTS
    } else if matches!(
        operation,
        ir::Operation::CreateTokens { .. }
            | ir::Operation::PutCounters { .. }
            | ir::Operation::RemoveCounters { .. }
            | ir::Operation::CreateContinuousEffect { .. }
    ) {
        claim::PERMANENTS
    } else if matches!(operation, ir::Operation::Discard { .. }) {
        claim::HAND
    } else {
        claim::ALL
    }
}

fn read_part<'a>(
    lowering: &Lowering,
    scope: &Scope,
    terms: Terms<'a>,
    part: &'a ir::CostPart,
) -> Result<Cost<'a>, Unread<'a>> {
    let read = match part {
        ir::CostPart::PlayerAction { player, body } => {
            // Another actor than the payer is exact only when each
            // instruction names its own players.
            if !same_player(player, terms.player) && !body.instructions.iter().all(names_players) {
                return Err(Unread::Cost);
            }
            if let Some(cost) = same_player(player, terms.player)
                .then(|| blighted(terms, body))
                .flatten()
            {
                return Ok(cost);
            }
            return match body_need(lowering, scope, terms, body) {
                Ok(need) => Ok(Cost::Act {
                    program: Cow::Borrowed(body),
                    need,
                }),
                // A move that is no instruction with a test can still be the
                // movement of a cost.
                Err(unread) => moved_action(lowering, scope, terms, body).ok_or(unread),
            };
        }
        ir::CostPart::Sacrifice { objects, choose } => sacrifice(terms, objects, choose.as_ref()),
        ir::CostPart::ChangeTapState {
            selections,
            tapped,
            symbol: false,
        } => change_tap(terms, selections, *tapped),
        // "You may untap this land": the untap symbol beside a resolution
        // asks what the words ask. A tapped source is what can be untapped.
        ir::CostPart::ChangeTapState {
            selections,
            tapped: false,
            symbol: true,
        } if matches!(
            selections.as_slice(),
            [ir::CostObjectSelection {
                objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                choose: None,
            }]
        ) =>
        {
            change_tap(terms, selections, false)
        }
        ir::CostPart::Move {
            selections,
            destination,
        } => movement(lowering, scope, terms, selections, destination),
        ir::CostPart::Discard {
            count: ir::Expr::Constant(count),
            filter,
            random,
        } => discard(*count, filter, *random),
        ir::CostPart::Discard {
            count,
            filter,
            random: false,
        } => Some(Cost::CountedDiscard { filter, count }),
        ir::CostPart::DiscardHand => Some(Cost::DiscardHand),
        ir::CostPart::Draw { count } => Some(draw(terms, count)),
        ir::CostPart::PutCounters(placements) => put_counters(lowering, scope, terms, placements),
        ir::CostPart::RemoveCounters { removals } => {
            remove_counters(lowering, scope, terms, removals)
        }
        ir::CostPart::Choice(options) => discard_or_sacrifice(terms, options),
        ir::CostPart::Life(amount) => Some(Cost::Life { amount }),
        ir::CostPart::Energy(amount) => Some(Cost::Energy { amount }),
        ir::CostPart::Mill { count } => Some(mill(terms, count)),
        ir::CostPart::Reveal {
            count,
            filter,
            random: false,
        } => match count {
            ir::Count::AnyNumber => Some(Cost::Reveal {
                filter,
                count: None,
            }),
            ir::Count::Exactly(_)
            | ir::Count::UpTo(_)
            | ir::Count::AtLeast(_)
            | ir::Count::AsManyAsCan(_)
            | ir::Count::PerPlayer { .. }
            | ir::Count::Between { .. }
            | ir::Count::All => exactly(count).map(|count| Cost::Reveal {
                filter,
                count: Some(count),
            }),
        },
        ir::CostPart::Mana(mana) => payment_mana::read(scope, mana, None).map(Cost::Mana),
        ir::CostPart::ManaCostOf(object) => Some(Cost::Mana(payment_mana::of_object(object, 0))),
        ir::CostPart::ManaCostReduced {
            object: Some(object),
            reduction,
        } => crate::oracle_node::player_rule::reduction_amount(reduction)
            .map(|less| Cost::Mana(payment_mana::of_object(object, less))),
        ir::CostPart::ManaWithX { mana, x: Some(x) } => {
            payment_mana::read(scope, mana, Some(x)).map(Cost::Mana)
        }
        ir::CostPart::Repeated { part, times } => {
            payment_mana::repeated(part, times).map(Cost::Mana)
        }
        ir::CostPart::Keyword {
            action: ir::CostKeyword::Blight,
            amount: Some(ir::Expr::Constant(counters)),
        } => blight(terms, *counters),
        ir::CostPart::Behold {
            count: ir::Expr::Constant(1),
            what,
        } => beheld_filter(what).map(|filter| Cost::Behold {
            permanents: ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    zone: ir::EventZone::Battlefield,
                    players: ir::PlayerSet::One(terms.player.clone()),
                },
                kind: ir::ObjectKind::Permanent,
                filter: filter.clone(),
            },
            filter,
        }),
        ir::CostPart::RevealTop(filter) => Some(reveal_top(terms, filter)),
        ir::CostPart::ShuffleFromHand => Some(Cost::HandCards {
            filter: ANY_CARD,
            count: 1,
            act: Act::ShuffleIn,
        }),
        ir::CostPart::ChangeTapState { .. }
        | ir::CostPart::Discard { .. }
        | ir::CostPart::ManaCostReduced { object: None, .. }
        | ir::CostPart::TapSymbol
        | ir::CostPart::Loyalty(..)
        | ir::CostPart::Constrained { .. }
        | ir::CostPart::Primitive { .. }
        | ir::CostPart::Reveal { .. }
        | ir::CostPart::ManaWithX { x: None, .. }
        | ir::CostPart::Waterbend(..)
        | ir::CostPart::Teamwork(..)
        | ir::CostPart::Keyword { .. }
        | ir::CostPart::Exert(..)
        | ir::CostPart::Unattach(..)
        | ir::CostPart::Unspecialize(..)
        | ir::CostPart::Behold { .. }
        | ir::CostPart::ExiledToGraveyard(..)
        | ir::CostPart::BeholdAndExile(..)
        | ir::CostPart::LifeEqualToOwnManaValue
        | ir::CostPart::ManaAnyNumberOfTimes(..)
        | ir::CostPart::RevealChoice(..)
        | ir::CostPart::ManaXBounded { .. }
        | ir::CostPart::UnattachFrom { .. }
        | ir::CostPart::EnergyOneOrMore
        | ir::CostPart::EachPlayerAction { .. }
        | ir::CostPart::ManaReducedForEach { .. }
        | ir::CostPart::ObjectAction { .. }
        | ir::CostPart::ManaFromTreasure(..)
        | ir::CostPart::PlayFromTop(..)
        | ir::CostPart::SinglePlayersCards(..)
        | ir::CostPart::MoveCounters { .. }
        | ir::CostPart::WaterbendX { .. }
        | ir::CostPart::SpendPrintedResource { .. }
        | ir::CostPart::EnergyEqualToOwnManaValue => None,
    };
    read.ok_or(Unread::Cost)
}

/// What a behold names: a subtype or a card type (CR 701.4a).
fn beheld_filter(what: &ir::Operand) -> Option<ir::ObjectFilter> {
    if let ir::Operand::Filter(
        filter @ (ir::ObjectFilter::Subtype(_) | ir::ObjectFilter::CardType(_)),
    ) = what
    {
        return Some(filter.clone());
    }
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = what
    else {
        return None;
    };
    let [
        ir::Operand::Vocabulary {
            family: vocabulary,
            form: name,
        },
    ] = operands.as_slice()
    else {
        return None;
    };
    let name = serde_json::Value::String(name.clone());
    match (family.as_str(), form.as_str(), vocabulary.as_str()) {
        ("CardsInHand", "IsCreatureType", "CreatureType") => serde_json::from_value(name)
            .ok()
            .map(ir::ObjectFilter::Subtype),
        ("CardsInHand", "IsCardtype", _) => serde_json::from_value(name)
            .ok()
            .map(ir::ObjectFilter::CardType),
        _ => None,
    }
}

/// An action that is one move, read as the movement cost it is.
fn moved_action<'a>(
    lowering: &Lowering,
    scope: &Scope,
    terms: Terms<'a>,
    body: &'a ir::Program,
) -> Option<Cost<'a>> {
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
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !qualifiers.is_empty() {
        return None;
    }
    movement_of(lowering, scope, terms, (objects, None), destination)
}

/// Whether the payer can carry out an option of a choice (CR 608.2d). `Err`
/// is an option with no exact test.
pub(super) fn option_need<'a>(
    lowering: &Lowering,
    scope: &Scope,
    terms: Terms<'a>,
    option: &'a ir::Program,
) -> Result<Option<Need<'a>>, Unread<'a>> {
    body_need(lowering, scope, terms, option)
}

/// The players of these instructions are operands, not the actor.
fn names_players(instruction: &ir::Instruction) -> bool {
    matches!(
        instruction,
        ir::Instruction::Effect {
            operation: ir::Operation::Draw { .. }
                | ir::Operation::GainLife { .. }
                | ir::Operation::LoseLife { .. }
                | ir::Operation::CreateTokens { .. }
                | ir::Operation::CreateContinuousEffect { .. },
            ..
        }
    ) || matches!(
        // A targeted card goes to its owner's hand, whoever moves it.
        instruction,
        ir::Instruction::Effect {
            operation: ir::Operation::Move {
                objects: ir::ObjectSet::One(ir::ObjectRef::Target { .. }),
                destination: ir::MovementDestination::OwnersHand { .. },
                qualifiers,
            },
            ..
        } if qualifiers.is_empty()
    )
}

/// "Reveal the top card of your library if it is [filter]": only the payer
/// knows whether it is, so the test follows their acceptance (CR 701.20a).
fn reveal_top<'a>(terms: Terms<'a>, filter: &'a ir::ObjectFilter) -> Cost<'a> {
    let library = ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Card,
        scope: ir::ZoneScope::Players {
            zone: ir::EventZone::Library,
            players: ir::PlayerSet::One(terms.player.clone()),
        },
        filter: ir::ObjectFilter::Any,
    };
    let top = ir::ObjectSet::Take {
        objects: Box::new(library),
        count: ir::Expr::Constant(1),
        from: ir::SequenceEnd::Top,
    };
    Cost::Act {
        program: Cow::Owned(ir::Program {
            instructions: vec![instruction(ir::Operation::Reveal { objects: top })],
        }),
        need: Some(Need::TopCard { filter }),
    }
}

/// A player mills only when the library holds that many cards (CR 701.17b).
fn mill<'a>(terms: Terms<'a>, count: &'a ir::Expr) -> Cost<'a> {
    Cost::Act {
        program: Cow::Owned(ir::Program {
            instructions: vec![instruction(ir::Operation::Mill {
                players: ir::PlayerSet::One(terms.player.clone()),
                amount: count.clone(),
            })],
        }),
        need: Some(Need::Library {
            amount: Cow::Borrowed(count),
        }),
    }
}

/// Whether two references name the same player.
pub(super) const fn instruction(operation: ir::Operation) -> ir::Instruction {
    ir::Instruction::Effect {
        result: ir::ResultId(u32::MAX),
        operation,
    }
}

fn act_on_nothing<'a>(operation: ir::Operation, needs: Option<ir::ObjectSet>) -> Cost<'a> {
    Cost::Act {
        program: Cow::Owned(ir::Program {
            instructions: vec![instruction(operation)],
        }),
        need: needs.map(one_of),
    }
}

/// One of these objects, which every player sees.
fn one_of<'a>(objects: ir::ObjectSet) -> Need<'a> {
    Need::Public {
        objects: Cow::Owned(objects),
        count: 1,
    }
}

/// A lone illegal target removes the whole ability from the stack
/// (CR 608.2b), so an act on it is possible when the offer is made.
fn lone_target(scope: &Scope, object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::Target { index: 0, .. })
        && scope.bindings.single_target().is_some()
}

/// The source while it is the permanent of this ability and passes `rest`.
/// An ability that works from another zone, and a spell, have no reading.
fn present_source(
    lowering: &Lowering,
    scope: &Scope,
    rest: Vec<ir::ObjectFilter>,
) -> Option<ir::ObjectSet> {
    if matches!(scope.resolution, Resolution::Spell)
        || !lowering.battlefield_only()
        || !scope.bindings.has_source()
    {
        return None;
    }
    let source = ir::ObjectFilter::SameObject(ir::ObjectRef::Source);
    let filter = if rest.is_empty() {
        source
    } else {
        ir::ObjectFilter::AllOf(std::iter::once(source).chain(rest).gather())
    };
    Some(ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter,
    })
}

/// Only a possible option can be chosen (CR 608.2d). Each instruction is read
/// by itself, and its owner lowers it. One test can precede the offer, so a
/// cost that needs two different things has no reading.
///
/// Work: one visit of each instruction and of the choices before it.
fn body_need<'a>(
    lowering: &Lowering,
    scope: &Scope,
    terms: Terms<'a>,
    body: &'a ir::Program,
) -> Result<Option<Need<'a>>, Unread<'a>> {
    if body.instructions.is_empty() {
        return Err(Unread::Cost);
    }
    let mut need = None;
    let mut source = false;
    let mut states = Vec::new();
    let mut chosen = Vec::new();
    for instruction in &body.instructions {
        let ir::Instruction::Effect { operation, result } = instruction else {
            return Err(Unread::Cost);
        };
        match requirement(scope, terms, &chosen, operation).ok_or(Unread::Instruction(operation))? {
            Requirement::Nothing => {}
            Requirement::Source(state) => {
                source = true;
                states.extend(state);
            }
            Requirement::Exists(found) => {
                if need.replace(found).is_some() {
                    return Err(Unread::Cost);
                }
            }
        }
        if matches!(
            operation,
            ir::Operation::ChooseObjects { .. }
                | ir::Operation::Search { .. }
                | ir::Operation::CreateTokens { .. }
        ) || matches!(
            operation,
            ir::Operation::Move { objects: ir::ObjectSet::Selected(choice), .. }
                if chosen.contains(&choice.0)
        ) {
            chosen.push(result.0);
        }
    }
    if source {
        if need.is_some() {
            return Err(Unread::Cost);
        }
        // Two tests of one source are one selection only when both are about
        // the same state, so more than one has no reading.
        if states.len() > 1 {
            return Err(Unread::Cost);
        }
        let present = present_source(lowering, scope, states).ok_or(Unread::Cost)?;
        need = Some(one_of(present));
    }
    Ok(need.map(|need| seen_at_offer(body, need)))
}

/// The offer is made before the body looks at a hand, so a test of the cards
/// that the body then sees reads that whole hand. The payer looked at it
/// before the offer, or learns nothing from a test that follows their answer.
fn seen_at_offer<'a>(body: &'a ir::Program, need: Need<'a>) -> Need<'a> {
    let Need::Observed { objects, count } = &need else {
        return need;
    };
    let ir::ObjectSet::Matching {
        objects: seen,
        filter,
    } = objects.as_ref()
    else {
        return need;
    };
    let ir::ObjectSet::InZone { objects: seen, .. } = seen.as_ref() else {
        return need;
    };
    let ir::ObjectSet::Observed(seen) = seen.as_ref() else {
        return need;
    };
    let hand = body
        .instructions
        .iter()
        .find_map(|instruction| match instruction {
            ir::Instruction::Effect {
                result,
                operation: ir::Operation::LookAt { objects, .. },
            } if result.0 == seen.0 && hand_of(objects).is_some() => Some(objects),
            ir::Instruction::Effect { .. }
            | ir::Instruction::Group(..)
            | ir::Instruction::If { .. }
            | ir::Instruction::Optional { .. }
            | ir::Instruction::Repeatable(..)
            | ir::Instruction::ForEachPlayer { .. }
            | ir::Instruction::ChooseOne { .. }
            | ir::Instruction::RepeatableWithLimit { .. }
            | ir::Instruction::ForEachObject { .. }
            | ir::Instruction::ForEachPlayerInTurnOrder { .. }
            | ir::Instruction::ForEachPlayerInChosenOrder { .. } => None,
        });
    let Some(hand) = hand else {
        return need;
    };
    Need::Observed {
        objects: Cow::Owned(ir::ObjectSet::Matching {
            objects: Box::new(hand.clone()),
            filter: filter.clone(),
        }),
        count: *count,
    }
}

/// Every card of the payer's graveyard, or their whole hand. The payer can
/// move them all also when there is none.
fn whole_zone(terms: Terms<'_>, objects: &ir::ObjectSet) -> bool {
    if hand_of(objects).is_some_and(|owner| same_player(owner, terms.player)) {
        return true;
    }
    matches!(
        objects,
        ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Card,
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(owner),
            },
            ..
        } if same_player(owner, terms.player)
    )
}

/// Cards among those that an earlier mill or exile of this program moved.
/// They are in public zones (CR 701.17c).
fn moved_cards(scope: &Scope, objects: &ir::ObjectSet) -> bool {
    let ir::ObjectSet::Matching { objects, .. } = objects else {
        return false;
    };
    let ir::ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::After,
    } = objects.as_ref()
    else {
        return false;
    };
    scope.batch_moves.contains_key(&result.0)
}

/// The zone of the card that the trigger's zone change made, when the trigger
/// can capture that card and no other instruction has bound it.
pub(super) fn arrived(scope: &Scope, objects: &ir::ObjectSet) -> Option<RegionKind> {
    let ir::ObjectSet::One(ir::ObjectRef::Query { objects, index: 0 }) = objects else {
        return None;
    };
    let ir::ObjectSet::InZone { objects, zone } = objects.as_ref() else {
        return None;
    };
    if !crate::oracle_node::event_successor::names_event_card(objects)
        || scope.graveyard_successor != EventBinding::Unavailable
        || scope.arrival_paid
    {
        return None;
    }
    let captured = scope.event_successor_zone?;
    if captured == crate::AbilityZone::Graveyard && matches!(zone, ir::EventZone::Graveyard) {
        Some(RegionKind::Graveyard)
    } else if captured == crate::AbilityZone::Exile && matches!(zone, ir::EventZone::Exile) {
        Some(RegionKind::Exile)
    } else {
        None
    }
}

/// The permanents of `filter` that `payer` can sacrifice. A player can
/// sacrifice only what they control (CR 701.21a).
pub(super) fn controlled(payer: &ir::PlayerRef, filter: &ir::ObjectFilter) -> ir::ObjectSet {
    let controlled = ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(payer.clone()));
    let filter = if matches!(filter, ir::ObjectFilter::Any) {
        controlled
    } else if let ir::ObjectFilter::AllOf(filters) = filter {
        ir::ObjectFilter::AllOf(
            std::iter::once(controlled)
                .chain(filters.iter().cloned())
                .gather(),
        )
    } else {
        ir::ObjectFilter::AllOf(vec![controlled, filter.clone()])
    };
    ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter,
    }
}

/// A fixed number of objects. Costs are never paid in part (CR 118.3).
fn exactly(count: &ir::Count) -> Option<u16> {
    let ir::Count::Exactly(ir::Expr::Constant(count)) = count else {
        return None;
    };
    bounded(*count)
}

fn bounded(count: i64) -> Option<u16> {
    u16::try_from(count)
        .ok()
        .filter(|count| (1..=MAXIMUM_BOUNDED_ITEMS).contains(count))
}

/// The count of a choice. Both optional and mandatory fixed-count costs test
/// that at least `count` candidates exist before selecting all of them.
#[expect(
    clippy::option_option,
    reason = "the outer option refuses the count and the inner one asks for no choice"
)]
fn chosen_count(_terms: Terms<'_>, choose: Option<&ir::Count>) -> Option<Option<u16>> {
    let Some(count) = choose else {
        return Some(None);
    };
    exactly(count).map(Some)
}

/// To blight N is to put N -1/-1 counters on one creature that the payer
/// controls. A player without a creature cannot choose it (CR 701.68a-b).
fn blight(terms: Terms<'_>, counters: i64) -> Option<Cost<'_>> {
    let counters = u16::try_from(counters).ok().filter(|count| *count > 0)?;
    let creature = ir::ObjectFilter::CardType(CardType::Creature);
    Some(Cost::Objects {
        objects: controlled(terms.player, &creature),
        count: Some(1),
        act: Act::Blight(counters),
    })
}

/// An action that is only to blight. It pays as the blight cost does, so a
/// later instruction can name the creature.
fn blighted<'a>(terms: Terms<'a>, body: &ir::Program) -> Option<Cost<'a>> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Keyword {
                    action:
                        ir::KeywordAction::Blight {
                            amount: ir::Expr::Constant(counters),
                        },
                    ..
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    blight(terms, *counters)
}

/// A choice of any number of objects. A payer can name none, so only an
/// optional cost has this reading.
fn any_number(terms: Terms<'_>, choose: Option<&ir::Count>) -> bool {
    terms.optional && matches!(choose, Some(ir::Count::AnyNumber))
}

fn sacrifice<'a>(
    terms: Terms<'a>,
    objects: &ir::ObjectSet,
    choose: Option<&ir::Count>,
) -> Option<Cost<'a>> {
    if any_number(terms, choose) {
        let ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter,
        } = objects
        else {
            return None;
        };
        return Some(Cost::AnyNumber {
            objects: controlled(terms.player, filter),
            act: Act::Sacrifice,
        });
    }
    let count = chosen_count(terms, choose)?;
    let objects = if count.is_some() {
        if let ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter,
        } = objects
        {
            controlled(terms.player, filter)
        } else if matches!(
            objects,
            ir::ObjectSet::Damage(_) | ir::ObjectSet::Targets(_)
        ) {
            // "Sacrifice one of them", "sacrifice it": a choice among the
            // objects of the event or the targets.
            let among = ir::ObjectFilter::InSet(Box::new(objects.clone()));
            controlled(terms.player, &among)
        } else {
            return None;
        }
    } else {
        let ir::ObjectSet::One(object) = objects else {
            return None;
        };
        controlled(terms.player, &ir::ObjectFilter::SameObject(object.clone()))
    };
    Some(Cost::Objects {
        objects,
        count,
        act: Act::Sacrifice,
    })
}

/// Whether every object that `filter` admits can still change to `tapped`.
fn admits_only_opposite(filter: &ir::ObjectFilter, tapped: bool) -> bool {
    if let ir::ObjectFilter::AllOf(filters) = filter {
        filters
            .iter()
            .any(|filter| admits_only_opposite(filter, tapped))
    } else if !tapped {
        matches!(filter, ir::ObjectFilter::Tapped)
    } else if let ir::ObjectFilter::Not(inner) = filter {
        matches!(inner.as_ref(), ir::ObjectFilter::Tapped)
    } else {
        false
    }
}

/// Each player sees every object of these zones, so the choice is public. A
/// test or a zone condition keeps a public set public.
fn public_domain(objects: &ir::ObjectSet) -> bool {
    if let ir::ObjectSet::Matching { objects, .. } = objects {
        return public_domain(objects);
    }
    matches!(
        objects,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield | ir::EventZone::Exile)
                | ir::ZoneScope::Players {
                    zone: ir::EventZone::Graveyard,
                    ..
                },
            ..
        } | ir::ObjectSet::InZone {
            zone: ir::EventZone::Battlefield | ir::EventZone::Exile | ir::EventZone::Graveyard,
            ..
        }
    )
}

fn change_tap<'a>(
    terms: Terms<'a>,
    selections: &[ir::CostObjectSelection],
    tapped: bool,
) -> Option<Cost<'a>> {
    let [ir::CostObjectSelection { objects, choose }] = selections else {
        return None;
    };
    // "Untap all lands you control": every member takes the state, also when
    // there is none.
    if choose.is_none() && matches!(objects, ir::ObjectSet::Zone { .. }) {
        return Some(act_on_nothing(
            ir::Operation::SetTapped {
                objects: objects.clone(),
                tapped,
            },
            None,
        ));
    }
    let act = if tapped { Act::Tap } else { Act::Untap };
    if any_number(terms, choose.as_ref()) {
        let ir::ObjectSet::Zone { filter, .. } = objects else {
            return None;
        };
        return (public_domain(objects) && admits_only_opposite(filter, tapped)).then(|| {
            Cost::AnyNumber {
                objects: objects.clone(),
                act,
            }
        });
    }
    let count = chosen_count(terms, choose.as_ref())?;
    let objects = if count.is_some() {
        let ir::ObjectSet::Zone { filter, .. } = objects else {
            return None;
        };
        if !public_domain(objects) || !admits_only_opposite(filter, tapped) {
            return None;
        }
        objects.clone()
    } else {
        // An object that has the new state already cannot pay (CR 118.3).
        let ir::ObjectSet::One(object) = objects else {
            return None;
        };
        let state = ir::ObjectFilter::Tapped;
        let state = if tapped {
            ir::ObjectFilter::Not(Box::new(state))
        } else {
            state
        };
        ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter: ir::ObjectFilter::AllOf(vec![
                ir::ObjectFilter::SameObject(object.clone()),
                state,
            ]),
        }
    };
    Some(Cost::Objects {
        objects,
        count,
        act,
    })
}

fn movement<'a>(
    lowering: &Lowering,
    scope: &Scope,
    terms: Terms<'a>,
    selections: &'a [ir::CostObjectSelection],
    destination: &'a ir::MovementDestination,
) -> Option<Cost<'a>> {
    if let [first, second] = selections {
        return both_moved(first, second, destination);
    }
    let [ir::CostObjectSelection { objects, choose }] = selections else {
        return None;
    };
    movement_of(
        lowering,
        scope,
        terms,
        (objects, choose.as_ref()),
        destination,
    )
}

/// Two selections of one move: one permanent of each of two sets ("exile a
/// Human you control and an artifact you control"), or two objects that
/// earlier instructions chose.
fn both_moved<'a>(
    first: &'a ir::CostObjectSelection,
    second: &'a ir::CostObjectSelection,
    destination: &'a ir::MovementDestination,
) -> Option<Cost<'a>> {
    let act = Act::Move(destination);
    let one = |selection: &ir::CostObjectSelection| {
        selection.choose.as_ref().and_then(exactly) == Some(1) && public_domain(&selection.objects)
    };
    if one(first) && one(second) {
        return Some(Cost::Pair {
            first: &first.objects,
            second: &second.objects,
            act,
        });
    }
    let named = |selection: &ir::CostObjectSelection| {
        selection.choose.is_none()
            && matches!(
                selection.objects,
                ir::ObjectSet::One(ir::ObjectRef::Result { .. })
            )
    };
    (named(first) && named(second)).then(|| Cost::Objects {
        objects: ir::ObjectSet::Union(vec![first.objects.clone(), second.objects.clone()]),
        count: None,
        act,
    })
}

fn movement_of<'a>(
    lowering: &Lowering,
    scope: &Scope,
    terms: Terms<'a>,
    (objects, choose): (&'a ir::ObjectSet, Option<&ir::Count>),
    destination: &'a ir::MovementDestination,
) -> Option<Cost<'a>> {
    // The revealed top cards of the libraries are public, and each that is
    // there is moved (rule 608.2d).
    if choose.is_none()
        && (matches!(objects, ir::ObjectSet::One(object) if lone_target(scope, object))
            || matches!(objects, ir::ObjectSet::LibraryTops(..))
            || matches!(
                objects,
                ir::ObjectSet::Zone {
                    kind: ir::ObjectKind::Permanent,
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    ..
                }
            )
            || whole_zone(terms, objects))
    {
        return Some(act_on_nothing(
            ir::Operation::Move {
                objects: objects.clone(),
                destination: destination.clone(),
                qualifiers: Vec::new(),
            },
            None,
        ));
    }
    let count = chosen_count(terms, choose)?;
    // Nothing is chosen between the members of a group of at most one target.
    if count.is_none() || (count == Some(1) && matches!(objects, ir::ObjectSet::Targets(_))) {
        return named_movement(lowering, scope, objects, destination);
    }
    if let Some(count) = count
        && let Some(filter) = own_hand(terms, objects, destination)
    {
        return Some(Cost::HandCards {
            filter,
            count,
            act: Act::Move(destination),
        });
    }
    if !public_domain(objects) && !moved_cards(scope, objects) {
        return None;
    }
    Some(Cost::Objects {
        objects: objects.clone(),
        count,
        act: Act::Move(destination),
    })
}

/// The filter of a choice among the payer's own hand cards. An Aura that a
/// move puts onto the battlefield needs a host (CR 303.4f), and the move asks
/// for none.
fn own_hand<'a>(
    terms: Terms<'_>,
    objects: &'a ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<&'a ir::ObjectFilter> {
    let cards = card_choice::domain(objects)?;
    if matches!(destination, ir::MovementDestination::Battlefield { .. })
        && card_choice::can_choose_aura(cards)
        && !crate::oracle_node::movement::attaches(destination)
    {
        return None;
    }
    let (owner, filter) = card_choice::hand(cards)?;
    same_player(owner, terms.player).then_some(filter)
}

/// A move of the objects that the cost names, which the payer does not choose:
/// the source, the card that the event moved, one target, or the top card of
/// a public pile (CR 400.7, 608.2b).
fn named_movement<'a>(
    lowering: &Lowering,
    scope: &Scope,
    objects: &ir::ObjectSet,
    destination: &'a ir::MovementDestination,
) -> Option<Cost<'a>> {
    if let Some(zone) = arrived(scope, objects) {
        return Some(Cost::Arrived { zone, destination });
    }
    let objects = if matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source)) {
        present_source(lowering, scope, Vec::new())
            .or_else(|| source_in_graveyard(lowering, scope))?
    } else if matches!(objects, ir::ObjectSet::One(ir::ObjectRef::EventSubject))
        && matches!(scope.event_player, EventPlayer::SpellCaster(_))
    {
        // "That player exiles it": the spell of the event, while it is
        // still on the stack (rule 608.2d).
        ir::ObjectSet::InZone {
            objects: Box::new(objects.clone()),
            zone: ir::EventZone::Stack,
        }
    } else if let ir::ObjectSet::Targets(slot) = objects
        && scope.bindings.group(slot.0).is_some()
    {
        // The targets of a group that are still legal move together (rule
        // 608.2b).
        objects.clone()
    } else if let ir::ObjectSet::Targets(slot) = objects
        && scope.bindings.group(slot.0).is_none()
        && scope
            .bindings
            .sole_target(slot.0)
            .is_some_and(|target| target.permanent)
    {
        present_target(slot.clone())
    } else if let ir::ObjectSet::One(ir::ObjectRef::Target { slot, index: 0 }) = objects
        && scope.bindings.group(slot.0).is_none()
        && scope
            .bindings
            .target(slot.0, 0)
            .is_some_and(|target| target.permanent)
    {
        present_target(slot.clone())
    } else if let ir::ObjectSet::One(object) = objects
        && crate::oracle_node::event_subject::names_permanent(scope, object)
    {
        // The event keeps this incarnation. If it left the battlefield,
        // the cost has no eligible object and cannot be paid.
        ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter: ir::ObjectFilter::SameObject(object.clone()),
        }
    } else if let ir::ObjectSet::Take {
        objects: pile,
        count: ir::Expr::Constant(1),
        from: ir::SequenceEnd::Top,
    } = objects
        && public_domain(pile)
    {
        // "The top creature card of your graveyard" names one card or none.
        objects.clone()
    } else {
        return None;
    };
    Some(Cost::Objects {
        objects,
        count: None,
        act: Act::Move(destination),
    })
}

/// The one permanent of a slot while it is still that object. A delayed
/// ability does not fizzle when it left, and it can then not be moved (rules
/// 400.7 and 608.2d).
fn present_target(slot: ir::TargetSlot) -> ir::ObjectSet {
    ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: ir::ObjectFilter::SameObject(ir::ObjectRef::Target { slot, index: 0 }),
    }
}

/// The source card of an ability that works only in a graveyard, while it is
/// there (CR 113.6b). Its controller owns that graveyard.
fn source_in_graveyard(lowering: &Lowering, scope: &Scope) -> Option<ir::ObjectSet> {
    if matches!(scope.resolution, Resolution::Spell)
        || !lowering.graveyard_only()
        || !scope.bindings.has_source()
    {
        return None;
    }
    Some(ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Card,
        scope: ir::ZoneScope::Players {
            zone: ir::EventZone::Graveyard,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        },
        filter: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
    })
}

/// The payer's own hand is the pool of a discard (CR 701.9a).
fn discard(count: i64, filter: &ir::ObjectFilter, random: bool) -> Option<Cost<'_>> {
    let count = bounded(count)?;
    if !random {
        return Some(Cost::Discard { filter, count });
    }
    matches!(filter, ir::ObjectFilter::Any).then_some(Cost::RandomDiscard { count })
}

fn draw<'a>(terms: Terms<'a>, count: &ir::Expr) -> Cost<'a> {
    act_on_nothing(
        ir::Operation::Draw {
            players: ir::PlayerSet::One(terms.player.clone()),
            amount: count.clone(),
        },
        None,
    )
}

/// The controller may pay on the source or its lone target. An observed
/// player may put counters on the source if that incarnation is still present
/// (rules 118.3 and 122.6). The accepted instruction retains the payer.
fn put_counters<'a>(
    lowering: &Lowering,
    scope: &Scope,
    terms: Terms<'a>,
    placements: &'a [ir::CounterPlacement],
) -> Option<Cost<'a>> {
    let [placement] = placements else {
        return None;
    };
    let ir::Recipients::Objects(ir::ObjectSet::One(object)) = &placement.recipients else {
        return None;
    };
    let observed = matches!(terms.player, ir::PlayerRef::EventSubject)
        && matches!(object, ir::ObjectRef::Source)
        && scope.resolution == Resolution::Triggered;
    if placement.selection.is_some()
        || !(observed || matches!(terms.player, ir::PlayerRef::AbilityController))
    {
        return None;
    }
    let needs = if matches!(object, ir::ObjectRef::Source) {
        Some(present_source(lowering, scope, Vec::new())?)
    } else if lone_target(scope, object) {
        None
    } else {
        return None;
    };
    Some(act_on_nothing(
        ir::Operation::PutCounters {
            placements: placements.to_vec(),
        },
        needs,
    ))
}

/// Counters that the ability's controller removes (CR 118.3).
/// "Remove a counter from a permanent you control", or "from each of two
/// creatures": the payer chooses the objects as they pay (rule 118.12), so
/// that many with such a counter must exist when the offer is made. The
/// objects are permanents, or cards in a zone that every player sees.
fn counter_from_chosen(
    terms: Terms<'_>,
    removals: &[ir::CounterRemoval],
) -> Option<(ir::ObjectSet, u16)> {
    let [
        ir::CounterRemoval {
            player,
            recipients:
                ir::Recipients::Objects(ir::ObjectSet::Zone {
                    kind,
                    scope,
                    filter,
                }),
            kind: counter,
            amount: ir::CounterAmount::Count(ir::Count::Exactly(ir::Expr::Constant(1))),
            selection: Some(selection),
        },
    ] = removals
    else {
        return None;
    };
    let ir::Count::Exactly(ir::Expr::Constant(count)) = &selection.count else {
        return None;
    };
    let seen = matches!(
        scope,
        ir::ZoneScope::Shared(ir::EventZone::Battlefield | ir::EventZone::Exile)
    );
    if !seen || !same_player(player, terms.player) || !same_player(&selection.player, terms.player)
    {
        return None;
    }
    let held = ir::ObjectFilter::Counters {
        kind: counter.clone(),
        comparison: ir::Comparison::GreaterOrEqual,
        value: ir::Expr::Constant(1),
    };
    let objects = ir::ObjectSet::Zone {
        kind: kind.clone(),
        scope: scope.clone(),
        filter: ir::ObjectFilter::AllOf(vec![filter.clone(), held]),
    };
    Some((objects, bounded(*count)?))
}

fn remove_counters<'a>(
    lowering: &Lowering,
    scope: &Scope,
    terms: Terms<'a>,
    removals: &'a [ir::CounterRemoval],
) -> Option<Cost<'a>> {
    if !matches!(terms.player, ir::PlayerRef::AbilityController) {
        return None;
    }
    if let Some((objects, count)) = counter_from_chosen(terms, removals) {
        let mut cost = act_on_nothing(
            ir::Operation::RemoveCounters {
                removals: removals.to_vec(),
            },
            None,
        );
        if let Cost::Act { need, .. } = &mut cost {
            *need = Some(Need::Public {
                objects: Cow::Owned(objects),
                count,
            });
        }
        return Some(cost);
    }
    let needs = match possibility::counters_removed(scope, terms, removals)? {
        Requirement::Source(state) => present_source(lowering, scope, state.into_iter().gather())?,
        Requirement::Exists(Need::Public { objects, .. }) => objects.into_owned(),
        Requirement::Nothing
        | Requirement::Exists(
            Need::Hand { .. }
            | Need::Library { .. }
            | Need::TopCard { .. }
            | Need::Observed { .. }
            | Need::Transform,
        ) => return None,
    };
    Some(act_on_nothing(
        ir::Operation::RemoveCounters {
            removals: removals.to_vec(),
        },
        Some(needs),
    ))
}

/// "Discard a card or sacrifice a permanent": the payer pays one of the two
/// costs, and names the object of that cost (CR 118.12).
fn discard_or_sacrifice<'a>(terms: Terms<'a>, options: &'a [ir::Cost]) -> Option<Cost<'a>> {
    let [first, second] = options else {
        return None;
    };
    let ([first], [second]) = (first.parts.as_slice(), second.parts.as_slice()) else {
        return None;
    };
    let (discarded, sacrificed) = if matches!(first, ir::CostPart::Discard { .. }) {
        (first, second)
    } else {
        (second, first)
    };
    let ir::CostPart::Discard {
        count: ir::Expr::Constant(1),
        filter,
        random: false,
    } = discarded
    else {
        return None;
    };
    let ir::CostPart::Sacrifice {
        objects:
            ir::ObjectSet::Zone {
                kind: ir::ObjectKind::Permanent,
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                filter: sacrificed,
            },
        choose: Some(choose),
    } = sacrificed
    else {
        return None;
    };
    (exactly(choose) == Some(1)).then(|| Cost::DiscardOrSacrifice {
        filter,
        sacrifice: controlled(terms.player, sacrificed),
    })
}
