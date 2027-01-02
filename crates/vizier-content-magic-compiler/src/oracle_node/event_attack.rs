//! An attack is an occurrence for one declared attacker. A whole batch
//! observes the simultaneous declaration once (rules 508.1 and 508.3).

use oracle_ir_grammar::model::visit::{Visitor, Walk as _};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_magic::AttackGroupDefenders;
use vizier_rules::ObjectPredicate;

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::trigger::{NodeTrigger, spec};
use super::{filter, targets};
use crate::{
    TriggerControllerScope, TriggerEventKind, TriggerObservationCondition, TriggerSubject,
};

pub(super) fn lower(lowering: &mut Lowering, event: &ir::EventSpec) -> Lowered<NodeTrigger> {
    if lowering.battlefield_only() {
        return declaration(lowering, event);
    }
    // A card in a graveyard observes a group of attackers, or each attacker
    // that a filter describes.
    if lowering.graveyard_only() {
        let trigger = declaration(lowering, event)?;
        if trigger.spec.subject == TriggerSubject::SimultaneousMatching
            || trigger.spec.subject == TriggerSubject::Any && trigger.spec.object_filter.is_some()
        {
            return Ok(trigger);
        }
    }
    Err(lowering.refuse(
        "EventSpec",
        event,
        NodeCapability::Engine("attack observer outside the battlefield"),
    ))
}

/// "You attack with exactly two creatures": the declaration of at least that
/// many, and a count of the attacking creatures as the event happens (rules
/// 508.1m and 603.2). `None` for another form of the count.
fn exact_declaration(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
) -> Option<Lowered<NodeTrigger>> {
    let ir::EventSpec::Batch {
        event: inner,
        per: ir::BatchPer::Whole,
        count: Some(count),
        including: None,
    } = event
    else {
        return None;
    };
    let &(ir::Comparison::Equal, ir::Expr::Constant(number)) = count else {
        return None;
    };
    let ir::EventSpec::Attack {
        attackers: ir::ObjectFilter::CardType(CardType::Creature),
        by: Some(by @ ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        defenders: ir::AttackDefenders::Any,
    } = inner.as_ref()
    else {
        return None;
    };
    let at_least = ir::EventSpec::Batch {
        event: inner.clone(),
        per: ir::BatchPer::Whole,
        count: Some((ir::Comparison::GreaterOrEqual, ir::Expr::Constant(number))),
        including: None,
    };
    let attacking = ir::ObjectSet::Zone {
        filter: ir::ObjectFilter::AllOf(vec![
            ir::ObjectFilter::CardType(CardType::Creature),
            ir::ObjectFilter::ControlledBy(by.clone()),
            ir::ObjectFilter::Attacking,
        ]),
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
    };
    let exact = ir::Condition::Compare {
        left: ir::Expr::CountObjects(Box::new(attacking)),
        test: ir::NumberTest::Compare {
            comparison: ir::Comparison::Equal,
            value: ir::Expr::Constant(number),
        },
    };
    Some(declaration(lowering, &at_least).and_then(|mut trigger| {
        let mut guard = super::event_condition::state(lowering, &exact)?;
        if let Some(program) = super::event_condition::take(&mut guard.spec) {
            super::event_condition::attach(&mut trigger.spec, program);
        }
        Ok(trigger)
    }))
}

/// "Attacks a player with a lower life total than them": one group for each
/// such player. The life totals are part of the event, not an intervening
/// "if", so nothing reads them again (rules 603.2 and 603.4).
pub(super) fn poorer_defender(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    condition: &ir::Condition,
) -> Option<Lowered<NodeTrigger>> {
    let ir::EventSpec::Batch {
        event: inner,
        per: ir::BatchPer::Defender,
        count: None,
        including: None,
    } = event
    else {
        return None;
    };
    let ir::EventSpec::Attack {
        attackers: attackers @ ir::ObjectFilter::Any,
        by,
        defenders: defenders @ ir::AttackDefenders::Players(ir::PlayerSet::All),
    } = inner.as_ref()
    else {
        return None;
    };
    let poorer = matches!(
        condition,
        ir::Condition::Compare {
            left: ir::Expr::PlayerNumber {
                player: ir::PlayerRef::DefendingPlayer,
                number: ir::PlayerNumber::Life,
            },
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::Less,
                value: ir::Expr::PlayerNumber {
                    player: ir::PlayerRef::AttackingPlayer,
                    number: ir::PlayerNumber::Life,
                },
            },
        }
    );
    poorer.then(|| {
        let mut trigger = defender_groups(lowering, attackers, by.as_ref(), defenders, 1, false)?;
        if let Some(TriggerObservationCondition::AttackGroup { defenders, .. }) =
            trigger.spec.observation_condition.as_mut()
        {
            *defenders = AttackGroupDefenders::PlayersWithLessLife;
        }
        Ok(trigger)
    })
}

/// The player-Aura collector groups a declaration by the directly attacked
/// player and retains the appropriate participant.
fn attacked_enchanted_player(lowering: &Lowering, event: &ir::EventSpec) -> Option<NodeTrigger> {
    if lowering.enchanted_controller.is_some()
        && let ir::EventSpec::Batch {
            event: inner,
            per: ir::BatchPer::Defender,
            count: None,
            including: None,
        } = event
        && let ir::EventSpec::Attack {
            attackers: ir::ObjectFilter::Any,
            by: Some(attacker),
            defenders: ir::AttackDefenders::Players(defender),
        } = inner.as_ref()
    {
        let subject = if matches!(
            attacker,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        ) && matches!(defender, ir::PlayerSet::One(ir::PlayerRef::EnchantedBy(source)) if matches!(source.as_ref(), ir::ObjectRef::Source))
        {
            Some(TriggerSubject::AttacksAttachedPlayer)
        } else if matches!(attacker, ir::PlayerSet::All)
            && matches!(
                defender,
                ir::PlayerSet::One(ir::PlayerRef::AbilityController)
            )
        {
            Some(TriggerSubject::PlayerAttacksSourceController)
        } else {
            None
        };
        if let Some(subject) = subject {
            return Some(NodeTrigger::single(
                spec(TriggerEventKind::AttackersDeclared, subject),
                true,
            ));
        }
    }
    None
}

fn declaration(lowering: &mut Lowering, event: &ir::EventSpec) -> Lowered<NodeTrigger> {
    if let Some(trigger) = exact_declaration(lowering, event) {
        return trigger;
    }
    if let Some(trigger) = attacked_enchanted_player(lowering, event) {
        return Ok(trigger);
    }
    if let Some(trigger) = source_with_others(lowering, event) {
        return trigger;
    }
    if let ir::EventSpec::Batch {
        event: inner,
        per: per @ ir::BatchPer::Defender,
        count,
        including: None,
    } = event
        && let ir::EventSpec::Attack {
            attackers,
            by,
            defenders,
        } = inner.as_ref()
    {
        let Some(minimum) = minimum_attackers(count.as_ref())
            .and_then(|minimum| u16::try_from(minimum).ok())
            .filter(|minimum| *minimum > 0)
        else {
            return Err(lowering.refuse(
                "BatchPer",
                per,
                NodeCapability::Engine("this count of attackers at the declaration observer"),
            ));
        };
        return defender_groups(lowering, attackers, by.as_ref(), defenders, minimum, false);
    }
    let (occurrence, batch) = if let ir::EventSpec::Batch {
        event: inner,
        per,
        count,
        including,
    } = event
    {
        match per {
            ir::BatchPer::Whole => (inner.as_ref(), Some((count.as_ref(), including.as_ref()))),
            ir::BatchPer::Subject | ir::BatchPer::Defender => {
                return Err(lowering.refuse(
                    "BatchPer",
                    per,
                    NodeCapability::Engine("this grouping of one declaration of attackers"),
                ));
            }
        }
    } else {
        (event, None)
    };
    let ir::EventSpec::Attack {
        attackers,
        by,
        defenders,
    } = occurrence
    else {
        return Err(lowering.refuse(
            "EventSpec",
            event,
            NodeCapability::Engine("group of simultaneous events of this kind"),
        ));
    };
    // One trigger for each creature attacking the controller or one
    // of that player's planeswalkers. A battle is not in this domain.
    if batch.is_none()
        && by.is_none()
        && all_attackers(attackers)
        && matches!(
            defenders,
            ir::AttackDefenders::PlayersAndPlaneswalkers(ir::PlayerSet::One(
                ir::PlayerRef::AbilityController
            ))
        )
    {
        return Ok(NodeTrigger::single(
            spec(
                TriggerEventKind::AttackersDeclared,
                TriggerSubject::AttackerAgainstController,
            ),
            true,
        ));
    }
    let source_attacker = by.is_none()
        && matches!(
            attackers,
            ir::ObjectFilter::SameObject(ir::ObjectRef::Source)
        );
    // One trigger for each attacker, which the subscription and the event
    // condition describe.
    if batch.is_none()
        && by.is_none()
        && !(matches!(defenders, ir::AttackDefenders::Any) && source_attacker)
    {
        return super::event_defender::per_attacker(lowering, attackers, defenders);
    }
    // "Whenever one or more of your opponents are attacked": one trigger for
    // the whole declaration.
    if let Some((None, None)) = batch
        && toward_you_or_opponents(defenders)
    {
        return defender_groups(lowering, attackers, by.as_ref(), defenders, 1, true);
    }
    match defenders {
        ir::AttackDefenders::Any => {}
        ir::AttackDefenders::Objects(_)
        | ir::AttackDefenders::Players(_)
        | ir::AttackDefenders::PlayersAttackedAlone(_)
        | ir::AttackDefenders::PlayersAndPlaneswalkers(_)
        | ir::AttackDefenders::DefendingPlayers(_) => {
            return Err(lowering.refuse(
                "AttackDefenders",
                defenders,
                NodeCapability::Engine("counted group of attackers toward described defenders"),
            ));
        }
    }
    let controlled_attackers = matches!(attackers, ir::ObjectFilter::AllOf(parts)
        if matches!(parts.as_slice(),
            [ir::ObjectFilter::CardType(CardType::Creature),
             ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))]));
    if let Some((count, including)) = batch
        && let Some(trigger) =
            attackers_beside(lowering, attackers, by.as_ref(), (count, including))
    {
        return trigger;
    }
    let subject = if let Some((count, including)) = batch {
        let minimum = minimum_attackers(count).ok_or_else(|| {
            lowering.refuse(
                "EventSpec",
                event,
                NodeCapability::Engine("this count of attackers at the declaration observer"),
            )
        })?;
        // Two forms need no filter of the attackers: every attacker, or
        // every attacker of the controller.
        let unfiltered = all_attackers(attackers) || controlled_attackers;
        if unfiltered
            && matches!(including, Some(ir::ObjectRef::Source))
            && by.is_none()
            && minimum == 3
        {
            TriggerSubject::SourceWithTwoOtherAttackers
        } else if unfiltered
            && including.is_none()
            && minimum == 1
            && (controlled_attackers && by.is_none()
                || matches!(
                    by,
                    Some(ir::PlayerSet::All | ir::PlayerSet::One(ir::PlayerRef::AbilityController))
                ))
        {
            TriggerSubject::Any
        } else {
            let with_source = match including {
                None => false,
                // The source has to be one of the counted attackers, so the
                // filter has to describe it for certain.
                Some(ir::ObjectRef::Source) if unfiltered || names_source(attackers) => true,
                Some(_) => {
                    return Err(lowering.refuse(
                        "EventSpec",
                        event,
                        NodeCapability::Engine(
                            "an attacker that a counted declaration must include",
                        ),
                    ));
                }
            };
            let minimum = u16::try_from(minimum)
                .ok()
                .filter(|minimum| *minimum > 0)
                .ok_or_else(|| {
                    lowering.refuse(
                        "EventSpec",
                        event,
                        NodeCapability::Engine(
                            "this count of attackers at the declaration observer",
                        ),
                    )
                })?;
            return group_declaration(lowering, attackers, by.as_ref(), minimum, with_source);
        }
    } else if source_attacker {
        TriggerSubject::Source
    } else if matches!(defenders, ir::AttackDefenders::Any)
        && matches!(
            by,
            Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    {
        return attack_with(lowering, attackers, by.as_ref());
    } else {
        return Err(lowering.refuse(
            "EventSpec",
            event,
            NodeCapability::Engine("one trigger for each attacker beside this declaration test"),
        ));
    };
    let mut trigger = NodeTrigger::single(spec(TriggerEventKind::AttackersDeclared, subject), true);
    if subject == TriggerSubject::Any
        && (controlled_attackers
            || matches!(
                by,
                Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
            ))
    {
        trigger.spec.controller_scope = TriggerControllerScope::SourceController;
        if !controlled_attackers {
            trigger.captures = Some(Vec::new());
        }
    }
    Ok(trigger)
}

/// "Whenever you attack with [a creature]": each described creature that you
/// declare is one occurrence (rules 508.3c and 603.2c). "This creature and/or
/// your commander" is one group of the declaration.
fn attack_with(
    lowering: &mut Lowering,
    attackers: &ir::ObjectFilter,
    by: Option<&ir::PlayerSet>,
) -> Lowered<NodeTrigger> {
    if matches!(attackers, ir::ObjectFilter::AnyOf(_)) && names_source(attackers) {
        return group_declaration(lowering, attackers, by, 1, false);
    }
    let yours =
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    let each = ir::EventSpec::Object {
        event: ir::ObjectEvent::Attacks,
        objects: ir::ObjectFilter::AllOf(vec![attackers.clone(), yours]),
    };
    super::trigger::lower_event(lowering, &each)
}

/// "You attack with this creature and another legendary creature": the source
/// and enough described creatures beside it (rule 508.3c).
fn source_with_others(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
) -> Option<Lowered<NodeTrigger>> {
    let ir::EventSpec::AttacksWith {
        by,
        count,
        different_defenders: false,
        object: ir::ObjectRef::Source,
        others,
    } = event
    else {
        return matches!(event, ir::EventSpec::AttacksWith { .. })
            .then(|| Err(relation_refused(lowering, event)));
    };
    let yours = matches!(
        by,
        None | Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
    );
    if !yours || all_attackers(others) || names_source(others) {
        return Some(Err(relation_refused(lowering, event)));
    }
    let beside = attackers_beside(
        lowering,
        others,
        by.as_ref(),
        (Some(count), Some(&ir::ObjectRef::Source)),
    );
    Some(beside.unwrap_or_else(|| Err(relation_refused(lowering, event))))
}

fn relation_refused(lowering: &mut Lowering, event: &ir::EventSpec) -> super::context::Refused {
    lowering.refuse(
        "EventSpec",
        event,
        NodeCapability::Engine("declaration that relates one attacker to the others"),
    )
}

/// "Whenever this creature and at least one Human attack" and "equipped
/// creature and at least one other creature attack": the named creature is
/// declared, and so are enough other described ones (rules 508.1m and
/// 603.2c). `None` for a declaration that counts the source among the
/// described creatures, which the other arms read.
fn attackers_beside(
    lowering: &mut Lowering,
    attackers: &ir::ObjectFilter,
    by: Option<&ir::PlayerSet>,
    (count, including): (Option<&(ir::Comparison, ir::Expr)>, Option<&ir::ObjectRef>),
) -> Option<Lowered<NodeTrigger>> {
    let including = including?;
    let is_host = |object: &ir::ObjectRef| {
        matches!(object, ir::ObjectRef::AttachedTo(source)
            if matches!(source.as_ref(), ir::ObjectRef::Source))
    };
    let host = is_host(including) && lowering.host_type() == Some(crate::PermanentType::Creature);
    let source = matches!(including, ir::ObjectRef::Source)
        && !all_attackers(attackers)
        && !names_source(attackers);
    if !host && !source {
        return None;
    }
    let counted = u16::try_from(minimum_attackers(count)?).ok()?;
    // A filter that names the host counts it: "equipped creature and at
    // least one other creature" is two of the host and the creatures.
    let named = |part: &ir::ObjectFilter| {
        host && matches!(part, ir::ObjectFilter::SameObject(object) if is_host(object))
    };
    let (described, others) = if let ir::ObjectFilter::AnyOf(parts) = attackers
        && parts.iter().any(named)
    {
        let [first, second] = parts.as_slice() else {
            return None;
        };
        let rest = if named(first) { second } else { first };
        (rest, counted.checked_sub(1)?)
    } else {
        (attackers, counted)
    };
    if others == 0 {
        return None;
    }
    Some(
        group_declaration(lowering, described, by, others, false).map(|mut trigger| {
            trigger.spec.observation_condition =
                Some(TriggerObservationCondition::DeclaredAttackersBeside { others, host });
            trigger
        }),
    )
}

/// "Whenever you attack with two or more creatures with flying": one trigger
/// for a declaration with enough attackers that the shared predicate
/// describes. The collector tests it on the attackers as they are declared
/// (rule 508.1). The body can name none of them.
pub(super) fn group_declaration(
    lowering: &mut Lowering,
    attackers: &ir::ObjectFilter,
    by: Option<&ir::PlayerSet>,
    minimum: u16,
    with_source: bool,
) -> Lowered<NodeTrigger> {
    let predicate = attacker_predicate(lowering, attackers, by)?;
    let mut group = spec(
        TriggerEventKind::AttackersDeclared,
        TriggerSubject::SimultaneousMatching,
    );
    group.object_filter = Some(predicate);
    if minimum > 1 || with_source {
        group.observation_condition = Some(TriggerObservationCondition::DeclaredAttackers {
            minimum,
            with_source,
        });
    }
    let mut trigger = NodeTrigger::single(group, true);
    // The frame drops the player again when the body does not read it.
    trigger.captures = Some(if another_player_attacks(by) {
        vec![crate::TriggerCapture::AttackingPlayer]
    } else {
        Vec::new()
    });
    Ok(trigger)
}

/// Whether the printed subject of the attack is a player other than the
/// ability's controller. "That player" is then the attacking player, and the
/// attacked player is the second player of the event (rule 508.1).
pub(super) fn another_player_attacks(by: Option<&ir::PlayerSet>) -> bool {
    matches!(
        by,
        Some(
            ir::PlayerSet::All
                | ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
                | ir::PlayerSet::OthersThan(ir::PlayerRef::AbilityController)
        )
    )
}

/// The creatures of a grouped declaration, as the shared predicate. Each
/// attacker is a creature (rule 508.1a).
pub(super) fn attacker_predicate(
    lowering: &mut Lowering,
    attackers: &ir::ObjectFilter,
    by: Option<&ir::PlayerSet>,
) -> Lowered<crate::TargetSpecPredicate> {
    let mut lowered = filter::lower_scoped_filter(
        lowering,
        &mut Scope::default(),
        by,
        filter::Reads {
            source: true,
            attached: true,
            ..filter::Reads::default()
        },
        attackers,
    )?;
    lowered.predicate.get_or_insert_with(|| {
        ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit())
    });
    targets::matching(vizier_content_magic::TargetObjectDomain::Permanent, lowered)
        .map(|(_, predicate)| predicate)
        .ok_or_else(|| {
            lowering.refuse(
                "ObjectFilter",
                attackers,
                NodeCapability::Engine("a declared attacker predicate reads no computed value"),
            )
        })
}

/// Record whether the body or the condition of an attack trigger names the
/// other player of the declaration. Only the group of an attacked player reads
/// this.
///
/// Work: one visit of the body and the condition of an attack trigger.
pub(super) fn mark_other_player(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    intervening_if: Option<&ir::Condition>,
    body: &ir::Program,
) {
    lowering.names_other_player = false;
    let occurrence = if let ir::EventSpec::Batch { event, .. } = event {
        event.as_ref()
    } else {
        event
    };
    if !matches!(occurrence, ir::EventSpec::Attack { .. }) {
        return;
    }
    let mut visitor = OtherPlayer { found: false };
    body.walk(&mut visitor);
    if let Some(condition) = intervening_if {
        condition.walk(&mut visitor);
    }
    lowering.names_other_player = visitor.found;
}

struct OtherPlayer {
    found: bool,
}

impl Visitor for OtherPlayer {
    fn player_ref(&mut self, player: &ir::PlayerRef) -> bool {
        self.found |= matches!(player, ir::PlayerRef::EventOtherPlayer);
        !self.found
    }
}

/// "Whenever one or more Merfolk you control attack a player": one trigger for
/// each attacked player or planeswalker (rule 603.2c). "That player" is the
/// attacker for attacks on the controller and where another player is the
/// printed subject of the attack, and the attacked player for the controller's
/// own attacks on players. Elsewhere it has two readings, so the trigger keeps
/// no player.
pub(super) fn defender_groups(
    lowering: &mut Lowering,
    attackers: &ir::ObjectFilter,
    by: Option<&ir::PlayerSet>,
    defenders: &ir::AttackDefenders,
    minimum: u16,
    together: bool,
) -> Lowered<NodeTrigger> {
    let (players, planeswalkers) = match defenders {
        ir::AttackDefenders::Players(players) => (Some(players), false),
        ir::AttackDefenders::PlayersAndPlaneswalkers(players) => (Some(players), true),
        ir::AttackDefenders::Objects(_) => (None, true),
        ir::AttackDefenders::Any
        | ir::AttackDefenders::PlayersAttackedAlone(_)
        | ir::AttackDefenders::DefendingPlayers(_) => {
            return Err(lowering.refuse(
                "AttackDefenders",
                defenders,
                NodeCapability::Engine("attack group of these defenders"),
            ));
        }
    };
    let watched = if let Some(players) = players {
        watched_players(lowering, players, planeswalkers)?
    } else {
        watched_planeswalkers(lowering, defenders)?
    };
    // "You and/or one or more planeswalkers you control": every defender of
    // this description is one group (rule 603.2c).
    let watched = if watched == AttackGroupDefenders::Controller && planeswalkers {
        AttackGroupDefenders::ControllerTogether
    } else if !together {
        watched
    } else if watched == AttackGroupDefenders::Opponents {
        AttackGroupDefenders::OpponentsTogether
    } else {
        AttackGroupDefenders::ControllersPlaneswalkersTogether
    };
    let predicate = attacker_predicate(lowering, attackers, by)?;
    let own = matches!(
        by,
        Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
    ) || by.is_none() && controlled_by_controller(attackers);
    // "Attacking that opponent": only the attacked player needs a capture,
    // since the player who attacks is the active player.
    let attacked = lowering.names_other_player
        && watched == AttackGroupDefenders::Opponents
        && !planeswalkers
        && another_player_attacks(by);
    let named = if attacked {
        Some(crate::TriggerCapture::DefendingPlayer)
    } else if matches!(
        watched,
        AttackGroupDefenders::Controller | AttackGroupDefenders::ControllerTogether
    ) || another_player_attacks(by)
    {
        Some(crate::TriggerCapture::AttackingPlayer)
    } else {
        // "Enchanted player is attacked": that player is the attacked one.
        // A planeswalker is no player, so "that player or planeswalker" stays
        // unnamed.
        // Several players can be attacked in one group of all of them.
        (matches!(
            watched,
            AttackGroupDefenders::Enchanted | AttackGroupDefenders::Initiative
        ) || own && !planeswalkers && !together)
            .then_some(crate::TriggerCapture::DefendingPlayer)
    };
    let mut group = spec(
        TriggerEventKind::AttackersDeclared,
        TriggerSubject::SimultaneousMatching,
    );
    group.object_filter = Some(predicate);
    group.observation_condition = Some(TriggerObservationCondition::AttackGroup {
        minimum,
        planeswalkers,
        defenders: watched,
    });
    let mut trigger = NodeTrigger::single(group, true);
    trigger.attacker_is_active = attacked;
    trigger.captures = Some(named.into_iter().collect());
    Ok(trigger)
}

/// The players whose attackers a group watches.
fn watched_players(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    planeswalkers: bool,
) -> Lowered<AttackGroupDefenders> {
    if let ir::PlayerSet::All = players {
        Ok(AttackGroupDefenders::Each)
    } else if let ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController) = players {
        Ok(AttackGroupDefenders::Opponents)
    } else if let ir::PlayerSet::One(ir::PlayerRef::AbilityController) = players {
        Ok(AttackGroupDefenders::Controller)
    } else if let ir::PlayerSet::One(ir::PlayerRef::EnchantedBy(aura)) = players
        && matches!(aura.as_ref(), ir::ObjectRef::Source)
        && !planeswalkers
    {
        Ok(AttackGroupDefenders::Enchanted)
    } else if let ir::PlayerSet::One(ir::PlayerRef::Holder(holder)) = players
        && matches!(holder, ir::Designation::Initiative)
        && !planeswalkers
    {
        Ok(AttackGroupDefenders::Initiative)
    } else {
        Err(lowering.refuse(
            "PlayerSet",
            players,
            NodeCapability::Engine("attack group of a described player"),
        ))
    }
}

/// "Attacks a planeswalker you control": one group for each such
/// planeswalker, and none for a player (rule 508.3).
fn watched_planeswalkers(
    lowering: &mut Lowering,
    defenders: &ir::AttackDefenders,
) -> Lowered<AttackGroupDefenders> {
    let yours = |filter: &ir::ObjectFilter| {
        matches!(
            filter,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    };
    if let ir::AttackDefenders::Objects(ir::ObjectFilter::AllOf(parts)) = defenders
        && let [a, b] = parts.as_slice()
        && (planeswalker(a) && yours(b) || yours(a) && planeswalker(b))
    {
        return Ok(AttackGroupDefenders::ControllersPlaneswalkers);
    }
    Err(lowering.refuse(
        "AttackDefenders",
        defenders,
        NodeCapability::Engine("attack group of these defenders"),
    ))
}

/// The two descriptions that one declaration can group as a whole: your
/// opponents, and the planeswalkers that you control.
fn toward_you_or_opponents(defenders: &ir::AttackDefenders) -> bool {
    matches!(
        defenders,
        ir::AttackDefenders::Players(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController))
            | ir::AttackDefenders::Objects(ir::ObjectFilter::AllOf(_))
    )
}

fn planeswalker(filter: &ir::ObjectFilter) -> bool {
    matches!(filter, ir::ObjectFilter::CardType(CardType::Planeswalker))
}

/// "Attack a player or planeswalker" is printed as two events of the same
/// declaration, one for players and one for planeswalkers. Grouped by
/// defender they are one group event of both (rule 508.3).
pub(super) fn player_or_planeswalker(events: &[ir::EventSpec]) -> Option<ir::EventSpec> {
    let [first, second] = events else {
        return None;
    };
    let parts = |event: &ir::EventSpec| {
        let ir::EventSpec::Batch {
            event: inner,
            per: ir::BatchPer::Defender,
            count,
            including: None,
        } = event
        else {
            return None;
        };
        let ir::EventSpec::Attack {
            attackers,
            by,
            defenders,
        } = inner.as_ref()
        else {
            return None;
        };
        Some((
            attackers.clone(),
            by.clone(),
            defenders.clone(),
            count.clone(),
        ))
    };
    let (first, second) = (parts(first)?, parts(second)?);
    let (players, objects) = if matches!(first.2, ir::AttackDefenders::Objects(_)) {
        (second, first)
    } else {
        (first, second)
    };
    let ir::AttackDefenders::Players(ir::PlayerSet::All) = players.2 else {
        return None;
    };
    let ir::AttackDefenders::Objects(filter) = &objects.2 else {
        return None;
    };
    // The syntax types have no equality; compare their serialized values.
    let same = serde_json::to_value((&players.0, &players.1, &players.3)).ok()
        == serde_json::to_value((&objects.0, &objects.1, &objects.3)).ok();
    if !planeswalker(filter) || !same {
        return None;
    }
    Some(ir::EventSpec::Batch {
        event: Box::new(ir::EventSpec::Attack {
            attackers: players.0,
            by: players.1,
            defenders: ir::AttackDefenders::PlayersAndPlaneswalkers(ir::PlayerSet::All),
        }),
        per: ir::BatchPer::Defender,
        count: players.3,
        including: None,
    })
}

/// Every object of the filter is one that the ability controller controls.
fn controlled_by_controller(filter: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)) =
        filter
    {
        true
    } else if let ir::ObjectFilter::AllOf(parts) = filter {
        parts.iter().any(controlled_by_controller)
    } else if let ir::ObjectFilter::AnyOf(parts) = filter {
        !parts.is_empty() && parts.iter().all(controlled_by_controller)
    } else {
        false
    }
}

/// "This creature and at least one other Warrior": the source is a named
/// alternative of the attackers.
fn names_source(filter: &ir::ObjectFilter) -> bool {
    matches!(filter, ir::ObjectFilter::AnyOf(choices)
    if choices.iter().any(|choice| {
        matches!(choice, ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
    }))
}

/// One direction of an attack between an Aura's controller and its host.
/// A single direction cannot use the symmetric runtime observer by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AttachedPlayerAttack {
    ControllerAttacksHost,
    HostAttacksController,
}

pub(super) fn attached_player_attack(event: &ir::EventSpec) -> Option<AttachedPlayerAttack> {
    let ir::EventSpec::Batch {
        event,
        per: ir::BatchPer::Whole,
        count: None,
        including: None,
    } = event
    else {
        return None;
    };
    let ir::EventSpec::Attack {
        attackers: ir::ObjectFilter::Any,
        by: Some(attacker),
        defenders: ir::AttackDefenders::PlayersAndPlaneswalkers(defender),
    } = event.as_ref()
    else {
        return None;
    };
    let controller = |players: &ir::PlayerSet| {
        matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
    };
    let host = |players: &ir::PlayerSet| matches!(players, ir::PlayerSet::One(ir::PlayerRef::EnchantedBy(source)) if matches!(source.as_ref(), ir::ObjectRef::Source));
    if controller(attacker) && host(defender) {
        Some(AttachedPlayerAttack::ControllerAttacksHost)
    } else if host(attacker) && controller(defender) {
        Some(AttachedPlayerAttack::HostAttacksController)
    } else {
        None
    }
}

/// A declaration must have a matching attacker even without a printed count.
pub(super) fn minimum_attackers(count: Option<&(ir::Comparison, ir::Expr)>) -> Option<i64> {
    match count {
        None => Some(1),
        Some((ir::Comparison::GreaterOrEqual, ir::Expr::Constant(n))) => Some(*n),
        Some((ir::Comparison::Greater, ir::Expr::Constant(n))) => n.checked_add(1),
        Some(_) => None,
    }
}

/// Every declared attacker is a creature. An explicit source alternative
/// does not narrow the set counted at declaration (rule 508.1a).
fn all_attackers(filter: &ir::ObjectFilter) -> bool {
    let creature =
        |item: &ir::ObjectFilter| matches!(item, ir::ObjectFilter::CardType(CardType::Creature));
    if let ir::ObjectFilter::AnyOf(choices) = filter {
        choices.iter().any(creature)
            && choices.iter().all(|item| {
                creature(item)
                    || matches!(item, ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
            })
    } else {
        creature(filter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ir::{
        AttackDefenders, BatchPer, Comparison, EventSpec, Expr, ObjectFilter as Filter, ObjectRef,
    };

    fn declaration(per: BatchPer, threshold: i64, defenders: AttackDefenders) -> EventSpec {
        EventSpec::Batch {
            event: Box::new(EventSpec::Attack {
                attackers: Filter::AnyOf(vec![
                    Filter::CardType(CardType::Creature),
                    Filter::SameObject(ObjectRef::Source),
                ]),
                by: None,
                defenders,
            }),
            per,
            count: Some((Comparison::GreaterOrEqual, Expr::Constant(threshold))),
            including: Some(ObjectRef::Source),
        }
    }

    #[test]
    fn any_players_attack_declaration_preserves_the_event_scope() {
        let event = EventSpec::Batch {
            event: Box::new(EventSpec::Attack {
                attackers: Filter::CardType(CardType::Creature),
                by: Some(ir::PlayerSet::All),
                defenders: AttackDefenders::Any,
            }),
            per: BatchPer::Whole,
            count: None,
            including: None,
        };
        let trigger = lower(&mut Lowering::default(), &event).unwrap();
        assert_eq!(trigger.spec.event, TriggerEventKind::AttackersDeclared);
        assert_eq!(trigger.spec.subject, TriggerSubject::Any);
        assert_eq!(trigger.spec.controller_scope, TriggerControllerScope::Any);
        assert!(trigger.captures.is_none());
        let mut different = event;
        if let EventSpec::Batch { per, .. } = &mut different {
            *per = BatchPer::Subject;
        }
        assert!(lower(&mut Lowering::default(), &different).is_err());
    }

    #[test]
    fn controlled_creature_batch_binds_the_declaring_controller() {
        let mut event = EventSpec::Batch {
            event: Box::new(EventSpec::Attack {
                attackers: Filter::AllOf(vec![
                    Filter::CardType(CardType::Creature),
                    Filter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
                ]),
                by: None,
                defenders: AttackDefenders::Any,
            }),
            per: BatchPer::Whole,
            count: None,
            including: None,
        };
        let trigger = lower(&mut Lowering::default(), &event).unwrap();
        assert_eq!(trigger.spec.event, TriggerEventKind::AttackersDeclared);
        assert_eq!(trigger.spec.subject, TriggerSubject::Any);
        assert_eq!(
            trigger.spec.controller_scope,
            TriggerControllerScope::SourceController
        );
        if let EventSpec::Batch { per, .. } = &mut event {
            *per = BatchPer::Defender;
        }
        assert!(lower(&mut Lowering::default(), &event).is_err());
    }

    #[test]
    fn declaration_requires_the_source_and_two_other_attackers() {
        let event = declaration(BatchPer::Whole, 3, AttackDefenders::Any);
        let trigger = lower(&mut Lowering::default(), &event).unwrap();
        assert_eq!(
            trigger.spec,
            spec(
                TriggerEventKind::AttackersDeclared,
                TriggerSubject::SourceWithTwoOtherAttackers
            )
        );
        assert!(trigger.alternatives.is_empty());
        // Another count of the same group reads the count at declaration.
        for count in [2_u16, 4] {
            let event = declaration(BatchPer::Whole, i64::from(count), AttackDefenders::Any);
            let trigger = lower(&mut Lowering::default(), &event).unwrap();
            assert_eq!(trigger.spec.subject, TriggerSubject::SimultaneousMatching);
            assert_eq!(
                trigger.spec.observation_condition,
                Some(TriggerObservationCondition::DeclaredAttackers {
                    minimum: count,
                    with_source: true,
                })
            );
        }
        for other in [
            declaration(BatchPer::Defender, 3, AttackDefenders::Any),
            declaration(BatchPer::Subject, 3, AttackDefenders::Any),
            declaration(
                BatchPer::Whole,
                3,
                AttackDefenders::Players(ir::PlayerSet::All),
            ),
        ] {
            assert!(lower(&mut Lowering::default(), &other).is_err());
        }
    }

    #[test]
    fn a_named_source_attacks_beside_a_counted_restricted_group() {
        let mut event = declaration(BatchPer::Whole, 3, AttackDefenders::Any);
        let EventSpec::Batch {
            event: inner,
            including,
            ..
        } = &mut event
        else {
            unreachable!()
        };
        *including = Some(ObjectRef::Source);
        let EventSpec::Attack { attackers, .. } = inner.as_mut() else {
            unreachable!()
        };
        *attackers = Filter::CardType(CardType::Artifact);
        // The source is no artifact of the count, so three others attack.
        let trigger = lower(&mut Lowering::default(), &event).unwrap();
        assert_eq!(trigger.spec.subject, TriggerSubject::SimultaneousMatching);
        assert!(trigger.spec.object_filter.is_some());
        assert_eq!(
            trigger.spec.observation_condition,
            Some(TriggerObservationCondition::DeclaredAttackersBeside {
                others: 3,
                host: false,
            })
        );
    }

    #[test]
    fn an_individual_attack_and_the_players_declaration_are_distinct() {
        let source = EventSpec::Attack {
            attackers: Filter::SameObject(ObjectRef::Source),
            by: None,
            defenders: AttackDefenders::Any,
        };
        let trigger = lower(&mut Lowering::default(), &source).unwrap();
        assert_eq!(trigger.spec.subject, TriggerSubject::Source);
        let attack = EventSpec::Attack {
            attackers: Filter::CardType(CardType::Creature),
            by: Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            defenders: AttackDefenders::Any,
        };
        // Each creature that you declare is one occurrence (rule 508.3c).
        let each = lower(&mut Lowering::default(), &attack).unwrap();
        assert!(each.spec.object_filter.is_some());
        let whole = EventSpec::Batch {
            event: Box::new(attack),
            per: BatchPer::Whole,
            count: None,
            including: None,
        };
        let trigger = lower(&mut Lowering::default(), &whole).unwrap();
        assert_eq!(trigger.spec.subject, TriggerSubject::Any);
        assert_eq!(
            trigger.spec.controller_scope,
            TriggerControllerScope::SourceController
        );
        assert_eq!(trigger.captures, Some(Vec::new()));
    }
}
