//! The cards that a resolution choice takes from a hand or a graveyard
//! (CR 608.2c, 608.2d).
//!
//! The choice and the move of the chosen cards are separate instructions.
//! This owner lowers the domain of the choice to one candidate set. `choose`
//! applies the selection, and a later `ObjectSet::Selected` reads it. The
//! rebuild of a waiting choice follows the shared staged rule.
//!
//! Work: one scan of one hand or one graveyard, or of all graveyards, and one
//! predicate test for each card. The entry check walks one object operand.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::{CardType, SubType, SuperType};
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_content_magic::{PermanentType, RegionCardType};
use vizier_rules::{
    Capability, CardProperty, MAXIMUM_BOUNDED_ITEMS, ObjectNumber, ObjectPredicate,
    ObjectStateFact, Operation, RegionKind, Register, SelectorKind, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{filter, movement, objects, players};

/// The cards that one choice reads.
#[derive(Clone, Copy)]
pub(super) struct Domain<'a> {
    pile: Pile<'a>,
    filter: &'a ir::ObjectFilter,
}

#[derive(Clone, Copy)]
enum Pile<'a> {
    Hand(&'a ir::PlayerRef),
    Graveyard(&'a ir::PlayerSet),
    AllGraveyards,
}

/// The domain of a choice among cards of a hand or a graveyard. `None` is
/// another domain.
pub(super) fn domain(objects: &ir::ObjectSet) -> Option<Domain<'_>> {
    let ir::ObjectSet::Zone {
        scope,
        kind: ir::ObjectKind::Card,
        filter,
    } = objects
    else {
        return None;
    };
    let pile = if let ir::ZoneScope::Players {
        zone: ir::EventZone::Hand,
        players: ir::PlayerSet::One(owner),
    } = scope
    {
        Pile::Hand(owner)
    } else if matches!(
        scope,
        ir::ZoneScope::Shared(ir::EventZone::Graveyard)
            | ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::All,
            }
    ) {
        Pile::AllGraveyards
    } else if let ir::ZoneScope::Players {
        zone: ir::EventZone::Graveyard,
        players,
    } = scope
    {
        Pile::Graveyard(players)
    } else {
        return None;
    };
    Some(Domain { pile, filter })
}

/// The zone and the filter of a choice among one loop player's own hand or
/// graveyard cards.
pub(super) fn own_pile(cards: Domain<'_>, player: u32) -> Option<(RegionKind, &ir::ObjectFilter)> {
    let own = |owner: &ir::PlayerRef| matches!(owner, ir::PlayerRef::Bound(id) if id.0 == player);
    let zone = match cards.pile {
        Pile::Hand(owner) => own(owner).then_some(RegionKind::Hand),
        Pile::Graveyard(owners) => matches!(owners, ir::PlayerSet::One(owner) if own(owner))
            .then_some(RegionKind::Graveyard),
        Pile::AllGraveyards => None,
    };
    zone.map(|zone| (zone, cards.filter))
}

/// The owner and the filter of a choice among the cards of one hand.
pub(super) const fn hand(cards: Domain<'_>) -> Option<(&ir::PlayerRef, &ir::ObjectFilter)> {
    if let Pile::Hand(owner) = cards.pile {
        Some((owner, cards.filter))
    } else {
        None
    }
}

/// The set of cards that a choice or a draw takes from the pile. A hand is
/// hidden: the caller makes sure that its chooser can see it.
pub(super) fn candidates(
    lowering: &mut Lowering,
    scope: &mut Scope,
    cards: Domain<'_>,
) -> Lowered<Register> {
    // The bound of a numeric test is read when the choice opens.
    let graveyard = matches!(cards.pile, Pile::Graveyard(_) | Pile::AllGraveyards);
    let test = lowering.field("filter", |lowering| {
        card_filter_reading(lowering, scope, cards.filter, graveyard)
    })?;
    match cards.pile {
        Pile::Hand(owner) => {
            let player = players::lower_player(lowering, scope, owner)?;
            let hand = movement::resolve_region(scope, RegionKind::Hand, Some(player));
            let held = scope.emitter.register(ValueType::ObjectSet);
            scope.emitter.require(Capability::CandidateSelection);
            scope.emitter.push(Operation::Select {
                out: held,
                selector: SelectorKind::ObjectsInRegion,
                inputs: vec![hand],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            });
            objects::select_matching(lowering, scope, held, MAXIMUM_BOUNDED_ITEMS, test)
        }
        // Every graveyard, less the cards of each player who is no opponent
        // (rules 102.2 and 102.3).
        Pile::Graveyard(ir::PlayerSet::OpponentsOf(player)) => {
            let player = lowering.field("scope", |lowering| {
                players::lower_player(lowering, scope, player)
            })?;
            let mut test = test;
            let input = u16::try_from(test.inputs.len()).map_err(|_| {
                lowering.refuse(
                    "ObjectFilter",
                    cards.filter,
                    NodeCapability::Slot("filter inputs"),
                )
            })?;
            test.inputs.push(filter::Input::Register(player));
            let theirs = ObjectPredicate::OwnedByOpponentOf(input);
            test.predicate = Some(match test.predicate.take() {
                Some(printed) => ObjectPredicate::All(vec![printed, theirs]),
                None => theirs,
            });
            objects::select_region(lowering, scope, objects::Region::AllGraveyards, test)
        }
        Pile::Graveyard(owner) => {
            let owner = lowering.field("scope", |lowering| {
                players::lower_single_player(lowering, scope, owner)
            })?;
            objects::select_region(lowering, scope, objects::Region::Graveyard(owner), test)
        }
        Pile::AllGraveyards => {
            objects::select_region(lowering, scope, objects::Region::AllGraveyards, test)
        }
    }
}

/// A predicate over facts that a card has outside the battlefield.
pub(super) fn card_filter(
    lowering: &mut Lowering,
    scope: &mut Scope,
    printed: &ir::ObjectFilter,
) -> Lowered<filter::Filter> {
    card_filter_reading(lowering, scope, printed, false)
}

/// `card_filter`, and with `arrivals` how each card of a graveyard arrived
/// this turn (rule 400.7).
fn card_filter_reading(
    lowering: &mut Lowering,
    scope: &mut Scope,
    printed: &ir::ObjectFilter,
    arrivals: bool,
) -> Lowered<filter::Filter> {
    let reads = filter::Reads {
        arrivals,
        source: true,
        names: true,
        card_subtypes: true,
        computed: true,
        ..filter::Reads::default()
    };
    let selected = filter::lower_reading(lowering, scope, reads, printed)?;
    let mut valid = true;
    if let Some(predicate) = &selected.predicate {
        valid = holds_on_cards(predicate, false, on_a_card);
    }
    if valid {
        Ok(selected)
    } else {
        Err(lowering.refuse(
            "ObjectFilter",
            printed,
            NodeCapability::Engine("fact that a card outside the battlefield does not hold"),
        ))
    }
}

/// Whether every atom of the description holds a fact that the card has.
/// Power and toughness are facts only of a card that the description also
/// requires to be a creature card (rule 208.1). Work is linear in the atoms.
pub(super) fn holds_on_cards(
    predicate: &ObjectPredicate,
    creature: bool,
    atom: fn(&ObjectPredicate) -> bool,
) -> bool {
    if let ObjectPredicate::All(parts) = predicate {
        let creature = creature
            || parts.iter().any(|part| {
                matches!(part, ObjectPredicate::CardTypes(types)
                    if *types == RegionCardType::Permanent(PermanentType::Creature).runtime_bit())
            });
        parts
            .iter()
            .all(|part| holds_on_cards(part, creature, atom))
    } else if let ObjectPredicate::Any(parts) = predicate {
        parts
            .iter()
            .all(|part| holds_on_cards(part, creature, atom))
    } else if let ObjectPredicate::Not(part) = predicate {
        holds_on_cards(part, creature, atom)
    } else if let ObjectPredicate::Compare {
        number: ObjectNumber::Power | ObjectNumber::Toughness | ObjectNumber::PowerPlusToughness,
        ..
    } = predicate
    {
        creature
    } else {
        atom(predicate)
    }
}

pub(super) fn on_a_card(atom: &ObjectPredicate) -> bool {
    match atom {
        ObjectPredicate::All(_)
        | ObjectPredicate::Any(_)
        | ObjectPredicate::Not(_)
        | ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Supertype(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::CardName(_) | ObjectPredicate::CountsAsNamed(_)
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::HasBasicLandType
        // Every card has an owner (rule 108.3).
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        // The engine tests for a creature before it reads power here.
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        // A card has its printed keywords in each zone, and an exiled card
        // can hold counters (rules 113.6 and 122.1).
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        // Membership compares identities: "a land card" beside the card
        // that an earlier choice took.
        | ObjectPredicate::InSet { .. } => true,
        // A card that is not a creature card has no power to read.
        ObjectPredicate::Compare { number, .. } => match number {
            ObjectNumber::ManaValue
            | ObjectNumber::ColorCount
            | ObjectNumber::CommandZoneCasts | ObjectNumber::ToxicValue => true,
            ObjectNumber::Power
            | ObjectNumber::Toughness
            | ObjectNumber::PowerPlusToughness
            | ObjectNumber::BasePower
            | ObjectNumber::BaseToughness
            // A card outside the battlefield need not have a controller.
            | ObjectNumber::CastPositionThisTurn
            | ObjectNumber::ControllerGraveyardCardCount => false,
        },
        // A card shows its Adventure in every zone (rule 715.2), a commander
        // stays one (rule 903.3), and an exiled card can be face down,
        // foretold or suspended (rules 406.3, 702.143c and 702.62b).
        ObjectPredicate::State(fact) => matches!(
            fact,
            ObjectStateFact::HasAdventure
                | ObjectStateFact::Commander
                | ObjectStateFact::PutIntoGraveyardThisTurn
                | ObjectStateFact::PutIntoGraveyardFromBattlefieldThisTurn
                | ObjectStateFact::PutIntoGraveyardFromLibraryThisTurn
                | ObjectStateFact::FaceDown
                | ObjectStateFact::Foretold
                | ObjectStateFact::Suspended
        ),
        // A card shows its faces and its printed cost in every zone. Only a
        // permanent is transformed, and only a spell was kicked.
        ObjectPredicate::CardProperty(property) => match property {
            CardProperty::DoubleFaced
            | CardProperty::ManaCostContainsX
            | CardProperty::ManaCostContainsHybrid
            | CardProperty::ManaCostContainsPhyrexian => true,
            CardProperty::WasKicked | CardProperty::Transformed => false,
        },
        ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_) | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::Modified
        | ObjectPredicate::Token
        | ObjectPredicate::Tapped
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::HasAttached(_)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::SharesWithExiled { .. }
        | ObjectPredicate::SharesWithPresent { .. }
        | ObjectPredicate::ExtremeAmongPresent { .. }
        | ObjectPredicate::PairedWith(_)
        | ObjectPredicate::ManaSpentFrom { .. }
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_) | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        // A card that is not on the battlefield is attached to nothing.
        | ObjectPredicate::AttachedTo(_) => false,
    }
}

/// Whether an Aura card can be among the chosen cards.
pub(super) fn can_choose_aura(cards: Domain<'_>) -> bool {
    !excludes_aura(cards.filter)
}

/// Whether no Aura card passes the filter. An Aura is an enchantment, so a
/// land, creature, artifact or planeswalker test excludes it unless the test
/// is one alternative of several.
fn excludes_aura(printed: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::AllOf(parts) = printed {
        parts.iter().any(excludes_aura)
    } else if let ir::ObjectFilter::AnyOf(parts) = printed {
        !parts.is_empty() && parts.iter().all(excludes_aura)
    } else if let ir::ObjectFilter::Not(inner) = printed {
        matches!(
            inner.as_ref(),
            ir::ObjectFilter::CardType(CardType::Enchantment)
        )
    } else {
        matches!(
            printed,
            ir::ObjectFilter::CardType(
                CardType::Artifact | CardType::Creature | CardType::Land | CardType::Planeswalker
            ) | ir::ObjectFilter::Supertype(SuperType::Basic)
                | ir::ObjectFilter::Subtype(SubType::Equipment | SubType::Vehicle)
        )
    }
}

/// Whether the program asks its controller for a card of a hand or a
/// graveyard. The engine's whole optional resolution offers no body that
/// waits, so such a body asks its own yes-or-no question.
pub(super) fn asked_by(program: &ir::Program) -> bool {
    let mut asks = Asks(false);
    program.walk(&mut asks);
    asks.0
}

struct Asks(bool);

impl Visitor for Asks {
    fn operation(&mut self, operation: &ir::Operation) -> bool {
        if let ir::Operation::ChooseObjects { objects, .. } = operation {
            self.0 |= domain(objects).is_some();
        }
        !self.0
    }

    // A granted ability is another program.
    fn ability(&mut self, _: &ir::Ability) -> bool {
        false
    }
}
