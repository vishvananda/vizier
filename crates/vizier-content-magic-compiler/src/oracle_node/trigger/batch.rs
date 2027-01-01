//! "Whenever one or more ..." (rule 603.2c): the whole simultaneous event is one
//! occurrence, so the ability triggers once when at least one member matches.
//! An event qualifies only when the engine commits it as one event: a zone
//! change batch or a block declaration.

use oracle_ir_grammar::model::ir;
use vizier_content_magic::TargetObjectDomain;
use vizier_rules::{CardProperty, KeywordFamilyFact, ObjectPredicate};

use super::{NodeTrigger, TYPE, moves, other_object_event, other_zone_change, spec};
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::{event_attack, filter, group_trigger, targets};
use crate::{AbilityZone, TriggerEventKind, TriggerObservationCondition, TriggerSubject};

/// A group of attackers, or one with a count or a named member, has its own
/// owner. The others group here.
pub(super) fn lower(lowering: &mut Lowering, event: &ir::EventSpec) -> Lowered<NodeTrigger> {
    // Each permanent's counters are an occurrence of their own, and for the
    // source alone the two groupings are the same.
    if let ir::EventSpec::Batch {
        event: member,
        per,
        count: None,
        including: None,
    } = event
        && let ir::EventSpec::Counters { objects, .. } = member.as_ref()
        && (*per == ir::BatchPer::Subject
            || matches!(objects, ir::ObjectFilter::SameObject(ir::ObjectRef::Source)))
    {
        return super::event_state::counters_changed(lowering, event, member, false);
    }
    let ir::EventSpec::Batch {
        event: member,
        per: ir::BatchPer::Whole,
        count: None,
        including: None,
    } = event
    else {
        return event_attack::lower(lowering, event);
    };
    if matches!(member.as_ref(), ir::EventSpec::Attack { .. }) {
        return event_attack::lower(lowering, event);
    }
    // Only the observers on the battlefield have a collector.
    if !lowering.battlefield_only() {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("group event observer outside the battlefield"),
        ));
    }
    let lowered = lowering.field("event", |lowering| member_event(lowering, member))?;
    grouped(lowering, event, lowered)
}

/// Keep no member of the event. A body that names "them", "that many" or
/// "those cards" then has no binding, and is refused.
pub(super) fn grouped(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    mut trigger: NodeTrigger,
) -> Lowered<NodeTrigger> {
    // The other subjects, such as "this creature or another", have observers
    // of their own that do not group. Alternatives are the origins of one
    // line, which the engine counts together.
    if std::iter::once(&trigger.spec)
        .chain(&trigger.alternatives)
        .any(|spec| {
            !matches!(
                spec.subject,
                TriggerSubject::Any | TriggerSubject::SimultaneousMatching
            ) || !spec.additional_events.is_empty()
                || (!trigger.alternatives.is_empty() && spec.event != TriggerEventKind::ZoneChange)
        })
        || trigger.captures.is_some()
    {
        return Err(lowering.refuse(
            TYPE,
            event,
            NodeCapability::Engine("one trigger for a group beside its source"),
        ));
    }
    for spec in trigger.specs_mut() {
        spec.subject = TriggerSubject::SimultaneousMatching;
    }
    trigger.captures = Some(Vec::new());
    Ok(trigger)
}

fn member_event(lowering: &mut Lowering, member: &ir::EventSpec) -> Lowered<NodeTrigger> {
    match member {
        ir::EventSpec::Object {
            event: object_event,
            objects,
        } => object_member(lowering, member, *object_event, objects),
        // The counters that one change puts on several permanents.
        ir::EventSpec::Counters { .. } => {
            super::event_state::counters_changed(lowering, member, member, false)
        }
        ir::EventSpec::ZoneChange { objects, from, to } => {
            zone_member(lowering, member, objects, from.as_ref(), to)
        }
        // "From your library and/or your graveyard": one group of moves from
        // a set of origins.
        ir::EventSpec::AnyOf(events) => origins(lowering, member, events),
        // The cards of one mill move at the same time.
        ir::EventSpec::Player {
            event: event @ (ir::PlayerEvent::MillsCard | ir::PlayerEvent::Mills),
            players,
            objects,
        } => super::moves::milled(lowering, *event, players, objects.as_ref()),
        // "One or more opponents each lose exactly 1 life": each loss is
        // tested by its own amount, and the engine joins the triggers of one
        // event.
        ir::EventSpec::Filtered { event, condition }
            if matches!(
                event.as_ref(),
                ir::EventSpec::Player {
                    event: ir::PlayerEvent::LosesLife,
                    ..
                }
            ) =>
        {
            life_member(lowering, member, event, condition)
        }
        // The engine joins the events of the tokens of one change.
        ir::EventSpec::Player {
            event: ir::PlayerEvent::EntersUnderControl,
            ..
        } => entry(lowering, member),
        ir::EventSpec::Player {
            event: ir::PlayerEvent::CreatesToken,
            ..
        } => super::lower_event(lowering, member),
        // "Enters unplayed" and "puts onto the battlefield" also ask how the
        // permanent got there.
        ir::EventSpec::Player { .. }
        | ir::EventSpec::Activated { .. }
        | ir::EventSpec::Discard { .. }
        | ir::EventSpec::Spell { .. }
        | ir::EventSpec::Turn { .. }
        | ir::EventSpec::Damage(_)
        | ir::EventSpec::State { .. }
        | ir::EventSpec::Filtered { .. }
        | ir::EventSpec::SagaChapter(_)
        | ir::EventSpec::Primitive { .. }
        | ir::EventSpec::FirstEachTurn(_)
        | ir::EventSpec::NthEachTurn { .. }
        | ir::EventSpec::Pair { .. }
        | ir::EventSpec::BecomesTarget { .. }
        | ir::EventSpec::Attack { .. }
        | ir::EventSpec::Batch { .. }
        | ir::EventSpec::ClassLevel { .. }
        | ir::EventSpec::FirstForObjectEachTurn(_)
        | ir::EventSpec::FirstEachGame(_)
        | ir::EventSpec::Caused { .. }
        | ir::EventSpec::ZoneChangeFromElsewhere { .. }
        | ir::EventSpec::NthCounter { .. }
        | ir::EventSpec::AttackUnblocked { .. }
        | ir::EventSpec::AllAttack(_)
        | ir::EventSpec::OntoStack(_)
        | ir::EventSpec::Resolves(_)
        | ir::EventSpec::CausesTrigger { .. }
        | ir::EventSpec::ExploresCard { .. }
        | ir::EventSpec::TappedForManaOf { .. }
        | ir::EventSpec::ManaAdded { .. }
        | ir::EventSpec::TargetsChosen { .. }
        | ir::EventSpec::ControlChanges { .. }
        | ir::EventSpec::CountersOnPlayer { .. }
        | ir::EventSpec::AttacksWith { .. }
        | ir::EventSpec::AttacksAsGroup { .. }
        | ir::EventSpec::SpellTargeting { .. }
        | ir::EventSpec::SpellOrActivation { .. }
        | ir::EventSpec::PaysToActivate { .. }
        | ir::EventSpec::ObjectBecomes(_)
        | ir::EventSpec::WhileActivating { .. }
        | ir::EventSpec::StateWithPlayer { .. }
        | ir::EventSpec::WithOtherObject { .. }
        | ir::EventSpec::OptionalCostUnpaid { .. } => Err(ungrouped(lowering, member)),
    }
}

/// Moves to one destination from several origins. Each origin is one
/// definition of the line, and one batch of moves triggers the line once.
fn origins(
    lowering: &mut Lowering,
    member: &ir::EventSpec,
    events: &[ir::EventSpec],
) -> Lowered<NodeTrigger> {
    let mut group: Option<NodeTrigger> = None;
    let mut destination = None;
    for event in events {
        let ir::EventSpec::ZoneChange { objects, from, to } = event else {
            return Err(ungrouped(lowering, member));
        };
        if from.is_none() || destination.replace(to).is_some_and(|known| known != to) {
            return Err(ungrouped(lowering, member));
        }
        let next = zone_member(lowering, event, objects, from.as_ref(), to)?;
        if next.captures.is_some() || !next.alternatives.is_empty() {
            return Err(ungrouped(lowering, member));
        }
        match &mut group {
            Some(group) => group.alternatives.push(next.spec),
            None => group = Some(next),
        }
    }
    group.ok_or_else(|| ungrouped(lowering, member))
}

/// "Whenever one or more players discard one or more cards. This ability
/// triggers only once each turn": the first card of the first discard is the
/// whole use, so the event of one card states it. The body keeps no member.
pub(in crate::oracle_node) fn once_each_turn_group(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
) -> Option<NodeTrigger> {
    let ir::EventSpec::Batch {
        event: member,
        per: ir::BatchPer::Whole,
        count: None,
        including: None,
    } = event
    else {
        return None;
    };
    if !matches!(member.as_ref(), ir::EventSpec::Discard { .. }) {
        return None;
    }
    let mut trigger = lowering.trial(|lowering| super::lower_event(lowering, member))?;
    if trigger
        .captures
        .as_ref()
        .is_some_and(|captures| !captures.is_empty())
    {
        return None;
    }
    trigger.captures = Some(Vec::new());
    Some(trigger)
}

fn object_member(
    lowering: &mut Lowering,
    member: &ir::EventSpec,
    object_event: ir::ObjectEvent,
    objects: &ir::ObjectFilter,
) -> Lowered<NodeTrigger> {
    match object_event {
        ir::ObjectEvent::LeavesGraveyard => graveyard_cards(lowering, objects),
        ir::ObjectEvent::LeavesBattlefield | ir::ObjectEvent::LeavesWithoutDying => {
            other_object_event(lowering, object_event, objects)
        }
        // A declaration of blockers is one event for each side of it.
        ir::ObjectEvent::BecomesBlocked | ir::ObjectEvent::Blocks => group_trigger::lower(
            lowering,
            objects,
            if object_event == ir::ObjectEvent::Blocks {
                TriggerEventKind::BecomesBlocking
            } else {
                TriggerEventKind::BecomesBlocked
            },
            TriggerSubject::SimultaneousMatching,
        ),
        // The two creatures of a fight are events of one change, and the
        // engine joins their triggers.
        ir::ObjectEvent::Fights => {
            super::object_act::object_event(lowering, member, object_event, objects)
        }
        // Permanents that one change taps are one group (rule 603.2c).
        ir::ObjectEvent::BecomesTapped => group_trigger::lower(
            lowering,
            objects,
            TriggerEventKind::PermanentTapped,
            TriggerSubject::SimultaneousMatching,
        ),
        ir::ObjectEvent::Attacks
        | ir::ObjectEvent::AttacksAlone
        | ir::ObjectEvent::AttacksAndIsNotBlocked
        | ir::ObjectEvent::BecomesUntapped
        | ir::ObjectEvent::TurnsFaceUp
        | ir::ObjectEvent::Transforms
        | ir::ObjectEvent::BecomesMonstrous
        | ir::ObjectEvent::Mutates
        | ir::ObjectEvent::Specializes
        | ir::ObjectEvent::TappedForMana
        | ir::ObjectEvent::Crewed
        | ir::ObjectEvent::Explores
        | ir::ObjectEvent::PhasesIn
        | ir::ObjectEvent::PhasesOut
        | ir::ObjectEvent::Connives
        | ir::ObjectEvent::BecomesRenowned
        | ir::ObjectEvent::BecomesSaddled
        | ir::ObjectEvent::Evolves
        | ir::ObjectEvent::Devoured
        | ir::ObjectEvent::Destroyed
        | ir::ObjectEvent::Sacrificed
        | ir::ObjectEvent::Trains
        | ir::ObjectEvent::CumulativeUpkeepPaid
        | ir::ObjectEvent::EchoPaid
        | ir::ObjectEvent::TappedForTeamwork
        | ir::ObjectEvent::FinalChapterResolves
        | ir::ObjectEvent::FinalChapterTriggers
        | ir::ObjectEvent::Countered
        | ir::ObjectEvent::Plotted => Err(ungrouped(lowering, member)),
    }
}

fn zone_member(
    lowering: &mut Lowering,
    member: &ir::EventSpec,
    objects: &ir::ObjectFilter,
    from: Option<&ir::EventZone>,
    to: &ir::EventZone,
) -> Lowered<NodeTrigger> {
    if matches!(to, ir::EventZone::Battlefield) {
        return entry(lowering, member);
    }
    let Some(destination) = moves::card_zone(to) else {
        return Err(ungrouped(lowering, member));
    };
    match from {
        // The permanents that leave are read by the ordinary departure filter.
        Some(ir::EventZone::Battlefield) => other_zone_change(lowering, member, objects, from, to),
        None
        | Some(
            ir::EventZone::Graveyard
            | ir::EventZone::Hand
            | ir::EventZone::Library
            | ir::EventZone::Exile,
        ) => moves::cards(
            lowering,
            objects,
            from.and_then(moves::card_zone),
            destination,
        ),
        Some(
            ir::EventZone::Stack
            | ir::EventZone::Command
            | ir::EventZone::Ante
            | ir::EventZone::Outside
            | ir::EventZone::PlanarDeck,
        ) => Err(ungrouped(lowering, member)),
    }
}

/// Losses of life of exactly the printed amount.
fn life_member(
    lowering: &mut Lowering,
    member: &ir::EventSpec,
    event: &ir::EventSpec,
    condition: &ir::Condition,
) -> Lowered<NodeTrigger> {
    let ir::Condition::Compare {
        left: ir::Expr::EventAmount,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value: ir::Expr::Constant(amount),
            },
    } = condition
    else {
        return Err(ungrouped(lowering, member));
    };
    let mut trigger = super::lower_event(lowering, event)?;
    let amount = u32::try_from(*amount).ok().filter(|amount| *amount > 0);
    let (Some(amount), TriggerEventKind::LifeChange, None, true) = (
        amount,
        trigger.spec.event,
        trigger.spec.observation_condition.as_ref(),
        trigger.alternatives.is_empty(),
    ) else {
        return Err(ungrouped(lowering, member));
    };
    trigger.spec.observation_condition = Some(TriggerObservationCondition::LifeLostExactly(amount));
    Ok(trigger)
}

/// Permanents that enter. An observer of another event does not group them.
fn entry(lowering: &mut Lowering, member: &ir::EventSpec) -> Lowered<NodeTrigger> {
    let trigger = super::lower_event(lowering, member)?;
    if trigger.spec.event != TriggerEventKind::ZoneChange
        || trigger.spec.to_zone != Some(AbilityZone::Battlefield)
    {
        return Err(ungrouped(lowering, member));
    }
    Ok(trigger)
}

fn ungrouped(
    lowering: &mut Lowering,
    member: &ir::EventSpec,
) -> crate::oracle_node::context::Refused {
    lowering.refuse(
        TYPE,
        member,
        NodeCapability::Engine("group of simultaneous events of this kind"),
    )
}

/// Cards that leave a graveyard. A graveyard holds only its owner's cards
/// (rule 404.2), so "your graveyard" is a test of the owner.
pub(super) fn graveyard_cards(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
) -> Lowered<NodeTrigger> {
    let mut named = 0;
    let members = owner_of_graveyard(objects, &mut named);
    if named != 1 {
        return Err(refused_members(lowering, objects));
    }
    // "Cards": a token that ceases to exist there does not leave the
    // graveyard (rules 111.7 and 111.8).
    let members = super::moves::only_cards(members);
    let Some(predicate) = card_predicate(lowering, "objects", &members)? else {
        return Err(refused_members(lowering, objects));
    };
    let mut change = spec(TriggerEventKind::ZoneChange, TriggerSubject::Any);
    change.from_zone = Some(AbilityZone::Graveyard);
    change.object_filter = Some(predicate);
    Ok(NodeTrigger::single(change, true))
}

/// The predicate that an observer tests on a card of an event, or `None` when
/// a card outside the battlefield cannot answer the filter.
pub(super) fn card_predicate(
    lowering: &mut Lowering,
    field: &'static str,
    cards: &ir::ObjectFilter,
) -> Lowered<Option<crate::TargetSpecPredicate>> {
    card_predicate_in(lowering, field, cards, TargetObjectDomain::Graveyard)
}

/// The same test for an observer that reads the card in this domain.
pub(in crate::oracle_node) fn card_predicate_in(
    lowering: &mut Lowering,
    field: &'static str,
    cards: &ir::ObjectFilter,
    domain: TargetObjectDomain,
) -> Lowered<Option<crate::TargetSpecPredicate>> {
    let lowered = lowering.field(field, |lowering| {
        filter::lower_reading(
            lowering,
            &mut Scope::default(),
            filter::Reads {
                source: true,
                card_subtypes: true,
                ..filter::Reads::default()
            },
            cards,
        )
    })?;
    let answered = lowered.predicate.as_ref().is_some_and(card_answers);
    Ok(answered
        .then(|| targets::matching(domain, lowered))
        .flatten()
        .map(|(_, predicate)| predicate))
}

pub(super) fn refused_members(
    lowering: &mut Lowering,
    objects: &ir::ObjectFilter,
) -> crate::oracle_node::context::Refused {
    lowering.refuse(
        "ObjectFilter",
        objects,
        NodeCapability::Engine("graveyard event that tests its cards with this predicate"),
    )
}

/// Replace the graveyard that the cards leave by the test of their owner, and
/// count the graveyards that the conjunction names. Another zone stays, and the
/// filter refuses it.
pub(super) fn owner_of_graveyard(filter: &ir::ObjectFilter, named: &mut usize) -> ir::ObjectFilter {
    if let ir::ObjectFilter::AllOf(parts) = filter {
        return ir::ObjectFilter::AllOf(
            parts
                .iter()
                .map(|part| owner_of_graveyard(part, named))
                .collect(),
        );
    }
    if let ir::ObjectFilter::InZone(ir::ZoneScope::Shared(ir::EventZone::Graveyard)) = filter {
        *named += 1;
        return ir::ObjectFilter::Any;
    }
    if let ir::ObjectFilter::InZone(ir::ZoneScope::Players {
        zone: ir::EventZone::Graveyard,
        players,
    }) = filter
        && matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
                | ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
        )
    {
        *named += 1;
        return ir::ObjectFilter::OwnedBy(players.clone());
    }
    filter.clone()
}

/// Whether a card in a graveyard answers every atom. It has no controller and
/// no state of a permanent.
fn card_answers(predicate: &ObjectPredicate) -> bool {
    match predicate {
        ObjectPredicate::All(parts) | ObjectPredicate::Any(parts) => parts.iter().all(card_answers),
        ObjectPredicate::Not(inner) => card_answers(inner),
        ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Supertype(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::Compare { .. }
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::Token => true,
        ObjectPredicate::CardProperty(property) => *property != CardProperty::Transformed,
        // A card keeps the commander designation in each zone (rule 903.3).
        ObjectPredicate::State(fact) => *fact == vizier_rules::ObjectStateFact::Commander,
        // The engine reads these families of the printed card.
        ObjectPredicate::KeywordFamily(family) => matches!(
            family,
            KeywordFamilyFact::Disturb
                | KeywordFamilyFact::Freerunning
                | KeywordFamilyFact::Kicker
                | KeywordFamilyFact::Mutate
        ),
        ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Tapped
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Modified
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::InSet { .. }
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
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::CountsAsNamed(_) => false,
    }
}

#[test]
fn a_graveyard_observer_tests_the_opposing_owner_on_each_card() {
    use ir::{EventZone, ObjectFilter, PlayerRef, PlayerSet, ZoneScope};
    use oracle_ir_grammar::model::mtg_types::CardType;

    fn checks_opponent(predicate: &ObjectPredicate) -> bool {
        matches!(predicate, ObjectPredicate::OwnedByOpponentOf(_))
            || matches!(predicate, ObjectPredicate::All(parts) if parts.iter().any(checks_opponent))
    }

    let lower = |zone, player, extra| {
        let mut lowering = Lowering::default();
        lowering.zones = Some(vec![zone]);
        let mut parts = vec![
            ObjectFilter::CardType(CardType::Creature),
            ObjectFilter::InZone(ZoneScope::Players {
                zone: EventZone::Graveyard,
                players: PlayerSet::OpponentsOf(player),
            }),
        ];
        if extra {
            parts.push(ObjectFilter::Tapped);
        }
        super::lower_event(
            &mut lowering,
            &ir::EventSpec::Object {
                event: ir::ObjectEvent::LeavesGraveyard,
                objects: ObjectFilter::AllOf(parts),
            },
        )
    };
    let node = lower(AbilityZone::Graveyard, PlayerRef::AbilityController, false).unwrap();
    assert_eq!(node.spec.subject, TriggerSubject::Any);
    assert_eq!(node.spec.from_zone, Some(AbilityZone::Graveyard));
    assert!(node.spec.to_zone.is_none());
    let Some(crate::TargetSpecPredicate::ObjectMatching {
        domain: TargetObjectDomain::Graveyard,
        predicate,
        ..
    }) = node.spec.object_filter
    else {
        panic!("a card predicate in the original graveyard");
    };
    assert!(checks_opponent(&predicate));
    assert!(lower(AbilityZone::Exile, PlayerRef::AbilityController, false).is_err());
    assert!(lower(AbilityZone::Graveyard, PlayerRef::Active, false).is_err());
    assert!(lower(AbilityZone::Graveyard, PlayerRef::AbilityController, true).is_err());
}
