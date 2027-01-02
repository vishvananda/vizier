//! Whether one instruction of a cost can be carried out at all.
//!
//! Only a possible option can be chosen (CR 608.2d), and a cost must be paid
//! in full (CR 118.3). This module reads the test of each operation from its
//! operands. An operation or operand without a test is refused by the caller.
//! The instruction itself is lowered by its own owner.

use std::borrow::Cow;

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::{CardType, SubType};

use super::{Need, Terms, moved_cards, public_domain, same_player};
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::event_subject::Role;

/// What one instruction of a cost asks before it can be carried out.
pub(super) enum Requirement<'a> {
    Nothing,
    /// The source is still the permanent of this ability, and passes the
    /// test when there is one.
    Source(Option<ir::ObjectFilter>),
    Exists(Need<'a>),
}

/// What must exist for one instruction to be possible. `chosen` holds the
/// results of the choices, searches and token creations that the cost made
/// before. `None` is an instruction whose possibility has no test.
///
/// Work: one visit of the operands of one instruction.
pub(super) fn requirement<'a>(
    scope: &Scope,
    terms: Terms<'a>,
    chosen: &[u32],
    operation: &'a ir::Operation,
) -> Option<Requirement<'a>> {
    // A player can draw from an empty library (CR 121.3a). A library of any
    // size, and also an empty one, can be searched, shuffled or looked at. A
    // value can always be named, a coin can always be flipped (rule 705.1),
    // and zero is an amount that can be paid. A
    // permanent that left can still connive (CR 701.50f).
    if matches!(
        operation,
        ir::Operation::DealDamage { .. }
            | ir::Operation::GainLife { .. }
            | ir::Operation::CreateTokens { .. }
            | ir::Operation::Draw { .. }
            | ir::Operation::LoseLife { .. }
            | ir::Operation::Shuffle { .. }
            | ir::Operation::Scry { .. }
            | ir::Operation::Surveil { .. }
            | ir::Operation::Search { .. }
            | ir::Operation::LookAt { .. }
            | ir::Operation::ChooseValue { .. }
            | ir::Operation::PayAnyAmount { .. }
            | ir::Operation::AddMana { .. }
            | ir::Operation::FlipCoin { .. }
            | ir::Operation::Keyword {
                action: ir::KeywordAction::GainEnergy { .. }
                    | ir::KeywordAction::Proliferate { .. }
                    | ir::KeywordAction::Discover { .. }
                    | ir::KeywordAction::Connive { .. },
                ..
            }
    ) {
        return Some(Requirement::Nothing);
    }
    // A spell or ability that triggered the ability can be copied also after it
    // left the stack (CR 608.2h).
    if let ir::Operation::CopyOnStack {
        object: ir::ObjectRef::EventSubject | ir::ObjectRef::EventStackObject,
        card: None,
        ..
    } = operation
    {
        return Some(Requirement::Nothing);
    }
    // "When you do" asks nothing of the player: the ability that it creates
    // is put on the stack later (rule 603.12).
    // So does a delayed trigger (rule 603.7).
    if matches!(
        operation,
        ir::Operation::ReflexiveTrigger { .. } | ir::Operation::CreateDelayedTrigger { .. }
    ) {
        return Some(Requirement::Nothing);
    }
    // An indestructible permanent cannot be destroyed (CR 702.12b), so the
    // one named permanent has to be one that can.
    if let ir::Operation::Destroy {
        objects: ir::ObjectSet::One(object),
        ..
    } = operation
    {
        let destructible = ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::HasKeyword(
            ir::Keyword::Indestructible,
        )));
        return one_permanent(scope, object, destructible);
    }
    // An Equipment attaches to a targeted creature while it is on the
    // battlefield and is no creature itself (CR 301.5c). A creature with
    // protection from it is no legal target.
    if let ir::Operation::Attach {
        attachments: ir::ObjectSet::One(ir::ObjectRef::Source),
        host: ir::ObjectRef::Target { .. },
    } = operation
    {
        return Some(Requirement::Source(Some(ir::ObjectFilter::AllOf(vec![
            ir::ObjectFilter::Subtype(SubType::Equipment),
            ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::CardType(CardType::Creature))),
        ]))));
    }
    // All members of a set can be destroyed, also when there is none.
    if let ir::Operation::Destroy {
        objects: ir::ObjectSet::Zone { .. },
        ..
    } = operation
    {
        return Some(Requirement::Nothing);
    }
    if let ir::Operation::SetTapped { objects, tapped } = operation {
        return tap_state(scope, objects, *tapped);
    }
    if let ir::Operation::Sacrifice {
        players: ir::PlayerSet::One(owner),
        objects,
        choose,
    } = operation
    {
        return sacrificed(terms, owner, objects, choose.as_ref());
    }
    if let ir::Operation::RemoveCounters { removals } = operation {
        return counters_removed(scope, terms, removals);
    }
    if let ir::Operation::Discard {
        players: ir::PlayerSet::One(owner),
        amount,
        random: false,
    } = operation
    {
        return discarded(terms, owner, amount);
    }
    if let ir::Operation::DiscardObjects { objects } = operation {
        return chosen_before(chosen, objects);
    }
    if let ir::Operation::Reveal { objects } = operation {
        // The cards that the cost found or chose before (CR 701.19b lets a
        // search find none, and then none is revealed).
        if let Some(found) = chosen_before(chosen, objects) {
            return Some(found);
        }
        if hand_of(objects).is_some_and(|hand| same_player(hand, terms.player)) {
            return Some(Requirement::Nothing);
        }
        return own_top_card(terms, objects).then_some(Requirement::Exists(Need::Library {
            amount: Cow::Owned(ir::Expr::Constant(1)),
        }));
    }
    if let ir::Operation::MoveTopCard {
        actor: ir::PlayerSet::One(actor),
        cards,
        ..
    } = operation
    {
        return same_player(actor, terms.player)
            .then_some(Requirement::Exists(Need::TopCard { filter: cards }));
    }
    if let ir::Operation::CopyCards { objects, .. } = operation {
        return public_domain(objects).then(|| one_of(objects.clone()));
    }
    if let ir::Operation::PutCounters { placements } = operation {
        return counters_placed(scope, chosen, placements);
    }
    if let ir::Operation::CreateContinuousEffect { affected, .. } = operation {
        return affected_by_effect(scope, affected);
    }
    if let ir::Operation::Keyword {
        action: ir::KeywordAction::TurnFaceUp { object },
        ..
    } = operation
    {
        let face_down = ir::ObjectFilter::State(ir::ObjectState::FaceDown);
        return one_permanent(scope, object, face_down);
    }
    if let ir::Operation::Keyword { action, .. } = operation {
        return matches!(
            action,
            ir::KeywordAction::Transform {
                object: ir::ObjectRef::Source
            } | ir::KeywordAction::Convert {
                object: ir::ObjectRef::Source
            }
        )
        .then_some(Requirement::Exists(Need::Transform));
    }
    if let ir::Operation::Move {
        objects,
        qualifiers,
        ..
    } = operation
    {
        return qualifiers
            .is_empty()
            .then(|| moved(scope, chosen, objects))
            .flatten();
    }
    if let ir::Operation::ChooseObjects {
        player,
        objects,
        count,
        constraints,
    } = operation
    {
        // The number of cards in a hand is public.
        let own_hand = hand_of(objects).is_some_and(|hand| same_player(hand, terms.player));
        if !constraints.is_empty()
            || !same_player(player, terms.player)
            || !matches!(terms.player, ir::PlayerRef::AbilityController)
                && !own_hand
                && !matches!(
                    objects,
                    ir::ObjectSet::Zone {
                        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                        ..
                    }
                )
        {
            return None;
        }
        return choice(scope, terms, objects, count);
    }
    // "When you do, ..." follows an action of an option and asks for nothing.
    if terms.partial && matches!(operation, ir::Operation::ReflexiveTrigger { .. }) {
        return Some(Requirement::Nothing);
    }
    None
}

/// A player can discard their whole hand when it is empty. A number of cards
/// needs that many cards in the hand (CR 701.9a).
fn discarded<'a>(
    terms: Terms<'a>,
    owner: &ir::PlayerRef,
    amount: &ir::Expr,
) -> Option<Requirement<'a>> {
    if !same_player(owner, terms.player) {
        return None;
    }
    if let ir::Expr::Constant(count) = amount {
        let count = u16::try_from(*count).ok().filter(|count| *count > 0)?;
        return Some(Requirement::Exists(Need::Hand {
            filter: super::ANY_CARD,
            count,
        }));
    }
    let ir::Expr::CountObjects(cards) = amount else {
        return None;
    };
    let whole = matches!(
        owner,
        ir::PlayerRef::AbilityController
            | ir::PlayerRef::EventSubject
            | ir::PlayerRef::Target { .. }
            | ir::PlayerRef::ControllerOf(..)
    ) && hand_of(cards).is_some_and(|hand| same_player(hand, owner));
    whole.then_some(Requirement::Nothing)
}

/// The cards that an earlier choice or search of this cost named. That
/// instruction has the test.
fn chosen_before<'a>(chosen: &[u32], objects: &ir::ObjectSet) -> Option<Requirement<'a>> {
    let ir::ObjectSet::Selected(result) = objects else {
        return None;
    };
    chosen.contains(&result.0).then_some(Requirement::Nothing)
}

fn one_of<'a>(objects: ir::ObjectSet) -> Requirement<'a> {
    Requirement::Exists(Need::Public {
        objects: Cow::Owned(objects),
        count: 1,
    })
}

/// The permanent that `object` names, while it is on the battlefield. The
/// register of an illegal target holds no object (CR 608.2b).
fn permanent(object: &ir::ObjectRef) -> ir::ObjectSet {
    ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: ir::ObjectFilter::SameObject(object.clone()),
    }
}

/// Counters on each member of a set, or on players, can be put also when
/// there is no member. Counters on one object need that object.
fn counters_placed<'a>(
    scope: &Scope,
    chosen: &[u32],
    placements: &[ir::CounterPlacement],
) -> Option<Requirement<'a>> {
    let [placement] = placements else {
        return None;
    };
    // Counters that go on one chosen permanent need a permanent to choose.
    if let Some(selection) = &placement.selection {
        let ir::Recipients::Objects(objects @ ir::ObjectSet::Zone { .. }) = &placement.recipients
        else {
            return None;
        };
        let one = matches!(
            selection.count,
            ir::Count::Exactly(ir::Expr::Constant(1))
                | ir::Count::AsManyAsCan(ir::Expr::Constant(1))
        );
        return (one && public_domain(objects)).then(|| one_of(objects.clone()));
    }
    if let ir::Recipients::Players(..) = &placement.recipients {
        return Some(Requirement::Nothing);
    }
    let ir::Recipients::Objects(objects) = &placement.recipients else {
        return None;
    };
    // The card that the option chose takes its counters with it.
    if let ir::ObjectSet::One(ir::ObjectRef::Result { result, .. }) = objects
        && chosen.contains(&result.0)
    {
        return Some(Requirement::Nothing);
    }
    if let ir::ObjectSet::Zone { .. } = objects {
        return Some(Requirement::Nothing);
    }
    // Tokens that the same action creates first are there to take them.
    if let ir::ObjectSet::Created(result) = objects {
        return chosen.contains(&result.0).then_some(Requirement::Nothing);
    }
    let ir::ObjectSet::One(object) = objects else {
        return None;
    };
    if matches!(object, ir::ObjectRef::Source) {
        return Some(Requirement::Source(None));
    }
    if matches!(object, ir::ObjectRef::EventSubject) {
        return Some(one_of(permanent(object)));
    }
    super::lone_target(scope, object).then_some(Requirement::Nothing)
}

/// A player sacrifices only permanents that they control (CR 701.21a): the
/// source, or a number of those that they choose.
fn sacrificed<'a>(
    terms: Terms<'a>,
    owner: &ir::PlayerRef,
    objects: &ir::ObjectSet,
    choose: Option<&ir::Count>,
) -> Option<Requirement<'a>> {
    if !same_player(owner, terms.player) {
        return None;
    }
    if choose.is_none() {
        let controlled = ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(terms.player.clone()));
        return matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source))
            .then_some(Requirement::Source(Some(controlled)));
    }
    // "Sacrifice a Food": as many as can be of one is one.
    let count = if matches!(choose, Some(ir::Count::AsManyAsCan(ir::Expr::Constant(1)))) {
        1
    } else {
        super::chosen_count(terms, choose)??
    };
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter,
    } = objects
    else {
        return None;
    };
    Some(Requirement::Exists(Need::Public {
        objects: Cow::Owned(super::controlled(terms.player, filter)),
        count,
    }))
}

/// A permanent that is tapped cannot be tapped, and one that is untapped
/// cannot be untapped (CR 701.26a, 701.26b). All members of a set can take a
/// state, also when there is none.
fn tap_state<'a>(scope: &Scope, objects: &ir::ObjectSet, tapped: bool) -> Option<Requirement<'a>> {
    if let ir::ObjectSet::Zone { .. } = objects {
        return Some(Requirement::Nothing);
    }
    let ir::ObjectSet::One(object) = objects else {
        return None;
    };
    let state = if tapped {
        ir::ObjectFilter::Not(Box::new(ir::ObjectFilter::Tapped))
    } else {
        ir::ObjectFilter::Tapped
    };
    one_permanent(scope, object, state)
}

/// One named permanent that passes `state`.
fn one_permanent<'a>(
    scope: &Scope,
    object: &ir::ObjectRef,
    state: ir::ObjectFilter,
) -> Option<Requirement<'a>> {
    if matches!(object, ir::ObjectRef::Source) {
        return Some(Requirement::Source(Some(state)));
    }
    if matches!(object, ir::ObjectRef::EventSubject) {
        return Some(one_of(ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter: ir::ObjectFilter::AllOf(vec![
                ir::ObjectFilter::SameObject(object.clone()),
                state,
            ]),
        }));
    }
    let ir::ObjectRef::Target { slot, index } = object else {
        return None;
    };
    let target = scope.bindings.target(slot.0, *index)?;
    target.permanent.then(|| {
        one_of(ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter: ir::ObjectFilter::AllOf(vec![
                ir::ObjectFilter::SameObject(object.clone()),
                state,
            ]),
        })
    })
}

/// Counters that the acting player removes from the source or from a named
/// permanent: all of them, or a fixed number of one kind (CR 122.1, 608.2d).
///
/// Work: one visit of the removals, which is one.
pub(super) fn counters_removed<'a>(
    scope: &Scope,
    terms: Terms<'a>,
    removals: &[ir::CounterRemoval],
) -> Option<Requirement<'a>> {
    let [
        ir::CounterRemoval {
            player,
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(object)),
            kind,
            amount,
            selection: None,
        },
    ] = removals
    else {
        return None;
    };
    if !same_player(player, terms.player) {
        return None;
    }
    if let ir::CounterAmount::All = amount {
        return matches!(object, ir::ObjectRef::Source).then_some(Requirement::Source(None));
    }
    let ir::CounterAmount::Count(count) = amount else {
        return None;
    };
    let count = super::chosen_count(terms, Some(count))??;
    let enough = ir::ObjectFilter::Counters {
        // No kind: the payer chooses among the counters (rule 118.3).
        kind: kind.clone(),
        comparison: ir::Comparison::GreaterOrEqual,
        value: ir::Expr::Constant(i64::from(count)),
    };
    if matches!(object, ir::ObjectRef::Source) {
        return Some(Requirement::Source(Some(enough)));
    }
    if super::lone_target(scope, object) {
        return Some(one_of(ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter: ir::ObjectFilter::AllOf(vec![
                ir::ObjectFilter::SameObject(object.clone()),
                enough,
            ]),
        }));
    }
    one_permanent(scope, object, enough)
}

/// An effect on players can always be created. An effect that changes one
/// object, such as a change of control, needs that object.
fn affected_by_effect<'a>(scope: &Scope, affected: &ir::EffectSubjects) -> Option<Requirement<'a>> {
    if let ir::EffectSubjects::Players(..) = affected {
        return Some(Requirement::Nothing);
    }
    let ir::EffectSubjects::Objects(ir::ObjectSet::One(object)) = affected else {
        return None;
    };
    if matches!(object, ir::ObjectRef::Source) {
        return Some(Requirement::Source(None));
    }
    if super::lone_target(scope, object) {
        return Some(Requirement::Nothing);
    }
    let exact = match object {
        ir::ObjectRef::Target { slot, index } => scope
            .bindings
            .target(slot.0, *index)
            .is_some_and(|target| target.permanent),
        ir::ObjectRef::AttachedTo(host) | ir::ObjectRef::AttachedToCurrentOrLastKnown(host) => {
            matches!(host.as_ref(), ir::ObjectRef::Source)
        }
        ir::ObjectRef::Primitive { .. }
        | ir::ObjectRef::AbilityHolder
        | ir::ObjectRef::Discarded
        | ir::ObjectRef::Damage(..)
        | ir::ObjectRef::Query { .. }
        | ir::ObjectRef::Candidate
        | ir::ObjectRef::Source
        | ir::ObjectRef::Affected
        | ir::ObjectRef::EventSubject
        | ir::ObjectRef::BlockPair(..)
        | ir::ObjectRef::EventDestination
        | ir::ObjectRef::Chosen
        | ir::ObjectRef::Bound(..)
        | ir::ObjectRef::Result { .. }
        | ir::ObjectRef::EventStackObject
        | ir::ObjectRef::RecipientObject { .. }
        | ir::ObjectRef::EventOther
        | ir::ObjectRef::MadeHere
        | ir::ObjectRef::ChosenBy { .. }
        | ir::ObjectRef::GrantingObject
        | ir::ObjectRef::PairedWith(..)
        | ir::ObjectRef::SoleTargetOf(..)
        | ir::ObjectRef::Recorded { .. }
        | ir::ObjectRef::Earlier { .. }
        | ir::ObjectRef::SourceOf(..)
        | ir::ObjectRef::Scoped
        | ir::ObjectRef::RingBearer(..)
        | ir::ObjectRef::HauntedBy(..)
        | ir::ObjectRef::NthChosen { .. }
        | ir::ObjectRef::TheOther { .. }
        | ir::ObjectRef::AtEnd { .. }
        | ir::ObjectRef::AuraAfterEnchantedLeft { .. }
        | ir::ObjectRef::MoveArrivalAt { .. }
        | ir::ObjectRef::MoveArrivalFrom { .. }
        | ir::ObjectRef::CurrentCard(..)
        | ir::ObjectRef::PermanentFromCast(..)
        | ir::ObjectRef::LastLinkedExile { .. } => false,
    };
    exact.then(|| one_of(permanent(object)))
}

/// The pool of one chosen card, or of any number of cards.
fn choice<'a>(
    scope: &Scope,
    terms: Terms<'a>,
    objects: &'a ir::ObjectSet,
    count: &ir::Count,
) -> Option<Requirement<'a>> {
    // A player can name none, so the choice is possible with an empty pool.
    if matches!(count, ir::Count::AnyNumber) {
        return (terms.optional || terms.partial).then_some(Requirement::Nothing);
    }
    // An option of a choice is possible when it can do a part of "as many as
    // it can" (CR 609.3), and a cost must be paid in full (CR 118.3).
    let some = matches!(count, ir::Count::AsManyAsCan(ir::Expr::Constant(1)))
        || terms.partial
            && matches!(count, ir::Count::AsManyAsCan(ir::Expr::Constant(most)) if *most > 1);
    let count = if some {
        1
    } else {
        super::chosen_count(terms, Some(count))??
    };
    if !matches!(terms.player, ir::PlayerRef::AbilityController)
        && hand_of(objects).is_some_and(|hand| same_player(hand, terms.player))
    {
        let filter = &ir::ObjectFilter::Any;
        return Some(Requirement::Exists(Need::Hand { filter, count }));
    }
    // Cards of a hand that the payer looked at, or that a player revealed.
    // Another player must not learn from the offer what the hand holds.
    if observed_hand(objects) || another_hand(objects) {
        return Some(Requirement::Exists(Need::Observed {
            objects: Cow::Borrowed(objects),
            count,
        }));
    }
    choice_domain(scope, objects, count).map(Requirement::Exists)
}

/// Cards of the hand of a player that the effect names. The instruction that
/// chooses from them needs the payer to see them.
fn another_hand(objects: &ir::ObjectSet) -> bool {
    matches!(
        objects,
        ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Card,
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Hand,
                players: ir::PlayerSet::One(
                    ir::PlayerRef::Target { .. } | ir::PlayerRef::Bound(..),
                ),
            },
            ..
        }
    )
}

fn observed_hand(objects: &ir::ObjectSet) -> bool {
    let ir::ObjectSet::Matching { objects, .. } = objects else {
        return false;
    };
    let ir::ObjectSet::InZone {
        objects,
        zone: ir::EventZone::Hand,
    } = objects.as_ref()
    else {
        return false;
    };
    matches!(objects.as_ref(), ir::ObjectSet::Observed(..))
}

/// The player whose whole hand `objects` names.
pub(super) fn hand_of(objects: &ir::ObjectSet) -> Option<&ir::PlayerRef> {
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Card,
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Hand,
                players: ir::PlayerSet::One(player),
            },
        filter: ir::ObjectFilter::Any,
    } = objects
    else {
        return None;
    };
    Some(player)
}

/// Whether `objects` is the top card of the payer's library.
fn own_top_card(terms: Terms<'_>, objects: &ir::ObjectSet) -> bool {
    let ir::ObjectSet::Take {
        objects,
        count: ir::Expr::Constant(1),
        from: ir::SequenceEnd::Top,
    } = objects
    else {
        return false;
    };
    matches!(
        objects.as_ref(),
        ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Card,
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Library,
                players: ir::PlayerSet::One(player),
            },
            filter: ir::ObjectFilter::Any,
        } if same_player(player, terms.player)
    )
}

/// A move inside a cost: of a chosen object, of the source, of a target, or of
/// cards that an earlier instruction exiled or returned (CR 400.7).
fn moved<'a>(scope: &Scope, chosen: &[u32], objects: &'a ir::ObjectSet) -> Option<Requirement<'a>> {
    if let ir::ObjectSet::Selected(..) = objects {
        return chosen_before(chosen, objects);
    }
    if let ir::ObjectSet::One(object) = objects {
        return moved_object(scope, object);
    }
    // "Exile the top card. You may put it ...": the card must still be there.
    if let ir::ObjectSet::InZone {
        objects: named,
        zone: ir::EventZone::Exile,
    } = objects
        && matches!(
            named.as_ref(),
            ir::ObjectSet::One(ir::ObjectRef::Result {
                phase: ir::ObjectPhase::After,
                ..
            })
        )
    {
        return Some(one_of(objects.clone()));
    }
    // "Put target face-up card in exile on the bottom of their library".
    if let ir::ObjectSet::InZone {
        objects: named,
        zone: ir::EventZone::Exile,
    } = objects
        && let ir::ObjectSet::One(object) = named.as_ref()
    {
        return super::lone_target(scope, object).then_some(Requirement::Nothing);
    }
    if let ir::ObjectSet::Take {
        objects: pile,
        count: ir::Expr::Constant(1),
        from: ir::SequenceEnd::Top,
    } = objects
    {
        return public_domain(pile).then_some(Requirement::Exists(Need::Public {
            objects: Cow::Borrowed(objects),
            count: 1,
        }));
    }
    // "All land cards from it", "the sought cards": every card of a set of the
    // payer's hand moves, and there may be none.
    if every_card_of_a_set(objects) {
        return Some(Requirement::Nothing);
    }
    let ir::ObjectSet::InZone {
        objects: transition,
        zone: ir::EventZone::Exile | ir::EventZone::Battlefield,
    } = objects
    else {
        return None;
    };
    matches!(
        transition.as_ref(),
        ir::ObjectSet::Transition {
            phase: ir::ObjectPhase::After,
            ..
        }
    )
    .then_some(Requirement::Exists(Need::Public {
        objects: Cow::Borrowed(objects),
        count: 1,
    }))
}

fn every_card_of_a_set(objects: &ir::ObjectSet) -> bool {
    if let ir::ObjectSet::InZone {
        objects,
        zone: ir::EventZone::Hand,
    } = objects
    {
        return matches!(
            objects.as_ref(),
            ir::ObjectSet::Matching { objects, .. }
                if matches!(objects.as_ref(), ir::ObjectSet::Observed(..))
        );
    }
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Card,
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Hand,
                ..
            },
        filter: ir::ObjectFilter::InSet(set),
    } = objects
    else {
        return false;
    };
    matches!(set.as_ref(), ir::ObjectSet::Transition { .. })
}

/// A move of one named object. A lone illegal target removes the ability, and
/// another target that is illegal or gone cannot be moved (CR 608.2b).
fn moved_object<'a>(scope: &Scope, object: &ir::ObjectRef) -> Option<Requirement<'a>> {
    if matches!(object, ir::ObjectRef::Source) {
        return Some(Requirement::Source(None));
    }
    if super::lone_target(scope, object) {
        return Some(Requirement::Nothing);
    }
    // "Put it on the bottom": the spell that was cast is still on the stack
    // (rules 400.7 and 608.2d).
    if matches!(object, ir::ObjectRef::EventSubject) && scope.subject_role == Role::CastSpell {
        return Some(one_of(ir::ObjectSet::InZone {
            objects: Box::new(ir::ObjectSet::One(object.clone())),
            zone: ir::EventZone::Stack,
        }));
    }
    let ir::ObjectRef::Target { slot, index } = object else {
        return None;
    };
    let target = scope.bindings.target(slot.0, *index)?;
    if target.permanent {
        return Some(one_of(permanent(object)));
    }
    let held = &scope.bindings;
    (held.own_graveyard_targets.contains(&target.register)
        || held.controller_graveyard_targets.contains(&target.register))
    .then(|| {
        one_of(ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Card,
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            },
            filter: ir::ObjectFilter::SameObject(object.clone()),
        })
    })
}

/// The payer chooses from a public set or from their own hand.
fn choice_domain<'a>(scope: &Scope, objects: &'a ir::ObjectSet, count: u16) -> Option<Need<'a>> {
    if let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Card,
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Hand,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            },
        filter,
    } = objects
    {
        return Some(Need::Hand { filter, count });
    }
    (public_domain(objects) || moved_cards(scope, objects)).then_some(Need::Public {
        objects: Cow::Borrowed(objects),
        count,
    })
}

#[cfg(test)]
mod top_reveal_payment_tests {
    use super::*;

    fn reveal(count: ir::Expr, zone: ir::EventZone, player: ir::PlayerRef) -> ir::Operation {
        ir::Operation::Reveal {
            objects: ir::ObjectSet::Take {
                objects: Box::new(ir::ObjectSet::Zone {
                    kind: ir::ObjectKind::Card,
                    scope: ir::ZoneScope::Players {
                        zone,
                        players: ir::PlayerSet::One(player),
                    },
                    filter: ir::ObjectFilter::Any,
                }),
                count,
                from: ir::SequenceEnd::Top,
            },
        }
    }

    #[test]
    fn reveal_one_from_own_library_requires_one_card() {
        let player = ir::PlayerRef::AbilityController;
        let terms = Terms {
            player: &player,
            optional: true,
            partial: false,
        };
        let operation = reveal(
            ir::Expr::Constant(1),
            ir::EventZone::Library,
            ir::PlayerRef::AbilityController,
        );
        let scope = Scope::default();
        let Some(Requirement::Exists(Need::Library { amount })) =
            requirement(&scope, terms, &[], &operation)
        else {
            panic!("a top-card reveal must require a card in the payer's library");
        };
        assert!(matches!(amount.as_ref(), ir::Expr::Constant(1)));
    }

    #[test]
    fn reveal_other_prefixes_have_no_top_card_payment_reading() {
        let player = ir::PlayerRef::AbilityController;
        let terms = Terms {
            player: &player,
            optional: true,
            partial: false,
        };
        let scope = Scope::default();
        for operation in [
            reveal(
                ir::Expr::Constant(2),
                ir::EventZone::Library,
                ir::PlayerRef::AbilityController,
            ),
            reveal(
                ir::Expr::Constant(1),
                ir::EventZone::Graveyard,
                ir::PlayerRef::AbilityController,
            ),
            reveal(
                ir::Expr::Constant(1),
                ir::EventZone::Library,
                ir::PlayerRef::EventSubject,
            ),
        ] {
            assert!(requirement(&scope, terms, &[], &operation).is_none());
        }
    }
}
