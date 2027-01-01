//! Every actionable object named by the UI must have one recipient identity.
//! This is an export fence, not a second projection or a legality oracle.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::AbilityZone;

use crate::state::{
    CardSubstrate, HistoryFactKind, HistoryRecipient, ManaKind, RegionScope, VisibilityPolicy,
    ZoneKind,
};
use crate::{
    MagicView, PlayerViewError, SemanticObjectReference, SemanticPendingSubject,
    SemanticPriorityState, SemanticReferenceGraph, VisibleActionKind, VisibleMana,
    VisiblePermanentDefinition, VisibleTarget,
};

#[path = "player_view_decision_bindings.rs"]
mod decision_bindings;
#[path = "player_view_graveyard_land_bindings.rs"]
mod graveyard_land_bindings;
#[path = "player_view_graveyard_spell_bindings.rs"]
mod graveyard_spell_bindings;
#[path = "player_view_library_bindings.rs"]
mod library_bindings;

struct Known(BTreeSet<u64>);

impl Known {
    fn from_graph(graph: &SemanticReferenceGraph) -> Result<Self, PlayerViewError> {
        let mut handles = BTreeSet::new();
        for handle in graph
            .battlefield
            .iter()
            .map(|row| row.handle.0)
            .chain(graph.stack.iter().map(|entry| entry.object.0))
            .chain(graph.zones.iter().flat_map(|zone| {
                zone.cards
                    .iter()
                    .map(|row| row.handle.0)
                    .chain(zone.emblems.iter().map(|emblem| emblem.handle.0))
            }))
            .chain(graph.recipient_hand.iter().map(|card| card.handle.0))
            .chain(graph.visible_other_hands.iter().map(|card| card.handle.0))
            .chain(graph.revealed_draw.iter().map(|card| card.handle.0))
            .chain(graph.prior_revealed_draws.iter().map(|card| card.handle.0))
            .chain(graph.visible_library.iter().map(|card| card.handle.0))
            .chain(
                graph
                    .library_cast_sources
                    .iter()
                    .map(|source| source.handle.0),
            )
            .chain(
                graph
                    .pending_object_choice
                    .iter()
                    .flat_map(|choice| choice.inspected.iter().map(|card| card.handle.0)),
            )
            .chain(
                graph
                    .pending_object_choice
                    .iter()
                    .flat_map(|choice| choice.retained_candidates.keys().map(|handle| handle.0)),
            )
            .chain(
                graph
                    .pending_object_group
                    .iter()
                    .flat_map(|choice| choice.inspected.iter().map(|card| card.handle.0)),
            )
        {
            if handle == 0 || !handles.insert(handle) {
                return Err(PlayerViewError::InconsistentFact("graph.identity"));
            }
        }
        Ok(Self(handles))
    }

    fn check(&self, handle: u64) -> Result<(), u64> {
        self.0.contains(&handle).then_some(()).ok_or(handle)
    }

    fn target(&self, target: &VisibleTarget) -> Result<(), u64> {
        match target {
            VisibleTarget::Handle(handle) => self.check(*handle),
            VisibleTarget::Player(_) | VisibleTarget::Team(_) => Ok(()),
        }
    }

    fn facts(&self, view: &MagicView) -> Result<(), u64> {
        for handle in view
            .battlefield
            .iter()
            .map(|card| card.handle)
            .chain(view.stack.iter().map(|object| object.handle))
            .chain(
                view.zones
                    .iter()
                    .flat_map(|zone| zone.cards.iter().map(|card| card.handle)),
            )
            .chain(
                view.players
                    .iter()
                    .flat_map(|player| player.hand.iter().map(|card| card.handle)),
            )
            .chain(view.permanent_details.iter().map(|detail| detail.handle))
        {
            self.check(handle)?;
        }
        for detail in &view.permanent_details {
            for handle in &detail.attachments {
                self.check(*handle)?;
            }
        }
        for object in &view.stack {
            for candidate in &object.targets {
                self.target(candidate)?;
            }
        }
        for fact in &view.history {
            let check_object = |object: &crate::VisibleHistoryObject| {
                object.handle.map_or(Ok(()), |handle| self.check(handle))
            };
            let check_recipient =
                |recipient: &HistoryRecipient<crate::VisibleHistoryObject>| match recipient {
                    HistoryRecipient::Player(_) => Ok(()),
                    HistoryRecipient::Object(object) => check_object(object),
                };
            match &fact.kind {
                HistoryFactKind::Damage {
                    source, recipient, ..
                } => {
                    if let Some(source) = source {
                        check_object(source)?;
                    }
                    check_recipient(recipient)?;
                }
                HistoryFactKind::DamagedThisGame { source, recipient } => {
                    check_object(source)?;
                    check_recipient(recipient)?;
                }
                HistoryFactKind::FriendlyTargeted { object }
                | HistoryFactKind::Happened { object, .. } => check_object(object)?,
                HistoryFactKind::PermanentAcquired { permanent, .. } => check_object(permanent)?,
                HistoryFactKind::Died { creature, arrivals } => {
                    check_object(creature)?;
                    for arrival in arrivals {
                        check_object(arrival)?;
                    }
                }
                HistoryFactKind::Drew { card, .. } => {
                    if let Some(card) = card {
                        check_object(card)?;
                    }
                }
                HistoryFactKind::TappedForAbility { permanent, source } => {
                    if let Some(permanent) = permanent {
                        check_object(permanent)?;
                    }
                    check_object(source)?;
                }
                HistoryFactKind::Discarded { card, .. } => check_object(card)?,
                HistoryFactKind::Moved { object, .. } => {
                    if let Some(object) = object {
                        check_object(object)?;
                    }
                }
                HistoryFactKind::Paired { actor, object, .. } => {
                    check_object(actor)?;
                    check_object(object)?;
                }
                HistoryFactKind::PermanentLeft { .. }
                | HistoryFactKind::NonlandPermanentLeft
                | HistoryFactKind::SpellWarped
                | HistoryFactKind::LifeGained { .. }
                | HistoryFactKind::Tallied { .. }
                | HistoryFactKind::NonlandPermanentEntered { .. }
                | HistoryFactKind::TurnEnded { .. } => {}
            }
        }
        if let Some(combat) = &view.combat {
            for attack in &combat.attackers {
                self.check(attack.attacker)?;
            }
            for block in &combat.blockers {
                self.check(block.blocker)?;
                for attacker in &block.attackers {
                    self.check(*attacker)?;
                }
            }
        }
        Ok(())
    }

    fn offers(&self, view: &MagicView) -> Result<(), u64> {
        for offer in &view.actions {
            if let Some(source) = offer.source {
                self.check(source)?;
            }
            for handle in offer
                .object_candidates
                .iter()
                .chain(&offer.banding_candidates)
                .chain(&offer.auto_payment_sources)
            {
                self.check(*handle)?;
            }
            for damage in &offer.damage_defaults {
                self.target(&damage.recipient)?;
            }
            if let Some(preview) = &offer.preview {
                for group in &preview.targets {
                    for candidate in &group.candidates {
                        self.target(candidate)?;
                    }
                }
                for attack in &preview.attacks {
                    self.check(attack.attacker)?;
                    for blocker in &attack.blockers {
                        self.check(*blocker)?;
                    }
                }
                for limit in &preview.limits.attackers {
                    if let Some(
                        crate::VisibleDefender::Planeswalker(handle)
                        | crate::VisibleDefender::Battle(handle),
                    ) = limit.defender
                    {
                        self.check(handle)?;
                    }
                }
                for block in &preview.blocks {
                    self.check(block.blocker)?;
                    for group in &block.groups {
                        self.check(group.attacker)?;
                        for member in &group.members {
                            self.check(*member)?;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn graph_history(&self, graph: &SemanticReferenceGraph) -> Result<(), PlayerViewError> {
        let snapshots = graph
            .snapshots
            .iter()
            .map(|row| row.handle)
            .collect::<BTreeSet<_>>();
        let turns = graph.history.turns.iter().copied().collect::<BTreeSet<_>>();
        for fact in &graph.rules_history {
            fact.try_map(
                |reference| {
                    let bound = match reference {
                        SemanticObjectReference::Present(handle) => self.check(handle.0).is_ok(),
                        SemanticObjectReference::Snapshot(handle) => snapshots.contains(handle),
                    };
                    bound
                        .then_some(())
                        .ok_or(PlayerViewError::InconsistentFact("history.graph_reference"))
                },
                |turn| {
                    turns
                        .contains(turn)
                        .then_some(())
                        .ok_or(PlayerViewError::InconsistentFact("history.graph_turn"))
                },
                |()| Ok(()),
            )?;
        }
        Ok(())
    }

    fn decisions(&self, view: &MagicView) -> Result<(), u64> {
        for visit in view
            .players
            .iter()
            .filter_map(|player| player.dungeon.visit)
        {
            self.check(visit.source)?;
        }
        if let Some(choice) = &view.proliferate {
            for object in &choice.objects {
                self.check(*object)?;
            }
        }
        if let Some(decision) = &view.decision {
            for option in &decision.options {
                self.target(option)?;
            }
            for group in &decision.groups {
                for candidate in &group.candidates {
                    self.target(candidate)?;
                }
            }
        }
        if let Some(decision) = &view.object_choice {
            for candidate in decision.candidates.iter().chain(&decision.chosen) {
                self.check(*candidate)?;
            }
        }
        if let Some(decision) = &view.tap_state {
            self.check(decision.target)?;
        }
        if let Some(decision) = &view.text_word {
            self.check(decision.target)?;
        }
        for source in view
            .mana_ability
            .iter()
            .flat_map(|decision| &decision.sources)
            .chain(view.payment.iter().flat_map(|decision| &decision.sources))
        {
            if let Some(handle) = source.source {
                self.check(handle)?;
            }
            if let Some(handle) = source.sacrifice {
                self.check(handle)?;
            }
        }
        if let Some(decision) = &view.payment {
            for sacrifice in &decision.sacrifices {
                self.check(sacrifice.object)?;
            }
            for source in &decision.suggested_sources {
                self.check(*source)?;
            }
        }
        if let Some(decision) = &view.damage_order {
            for option in &decision.options {
                if let Some(source) = option.source {
                    self.check(source)?;
                }
            }
        }
        if let Some(decision) = &view.replacement {
            for option in &decision.options {
                if let Some(source) = option.source {
                    self.check(source)?;
                }
            }
        }
        if let Some(decision) = &view.object_group {
            for candidate in &decision.candidates {
                self.check(*candidate)?;
            }
            for selection in &decision.prior_selections {
                for object in &selection.objects {
                    self.check(*object)?;
                }
            }
        }
        if let Some(decision) = &view.trigger_order {
            for candidate in &decision.candidates {
                if let Some(source) = candidate.source {
                    self.check(source)?;
                }
            }
        }
        if let Some(decision) = &view.discard_placement {
            for card in &decision.cards {
                self.check(*card)?;
            }
        }
        Ok(())
    }
}

pub(super) fn validate(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    let known = Known::from_graph(graph)?;
    known.facts(view).map_err(PlayerViewError::UnboundHandle)?;
    known.graph_history(graph)?;
    known.offers(view).map_err(PlayerViewError::UnboundHandle)?;
    known
        .decisions(view)
        .map_err(PlayerViewError::UnboundHandle)?;
    player_facts(view, graph)?;
    turn_facts(view, graph)?;
    visible_facts(view, graph)?;
    decision_bindings::validate(view, graph)?;
    payment_source_bindings(view, graph)?;
    for offer in &view.actions {
        let valid = match offer.kind {
            VisibleActionKind::TakeSpecialAction => {
                offer.effect.is_none()
                    && offer.effect_handle.is_some_and(|handle| {
                        graph.effects.iter().any(|effect| effect.id == handle)
                    })
            }
            VisibleActionKind::PlayFirst
            | VisibleActionKind::DrawFirst
            | VisibleActionKind::KeepOpeningHand
            | VisibleActionKind::Mulligan
            | VisibleActionKind::PlayLand
            | VisibleActionKind::PlayBackFace
            | VisibleActionKind::ActivateManaAbility
            | VisibleActionKind::ActivateAbility
            | VisibleActionKind::CastSpell
            | VisibleActionKind::PassPriority
            | VisibleActionKind::DeclareAttackers
            | VisibleActionKind::DeclareBlockers
            | VisibleActionKind::AssignCombatDamage
            | VisibleActionKind::Concede => offer.effect_handle.is_none() && offer.effect.is_none(),
        };
        if !valid {
            return Err(PlayerViewError::InconsistentFact("offer.effect"));
        }
    }
    offer_source_facts(&offer_view(view, graph), graph)
}

/// The view as the player whose offers it holds: a controlled player who
/// acts, whose offers the controller has (CR 723.5), else the viewer.
fn offer_view<'a>(view: &'a MagicView, graph: &SemanticReferenceGraph) -> Cow<'a, MagicView> {
    let acts = |seat: vizier_core::PlayerId| match &graph.priority {
        SemanticPriorityState::Window { holder, .. } => *holder == seat,
        // No priority: a declaration is open. The defender declares the
        // blockers, and a controlled turn is never the defender's own.
        SemanticPriorityState::Unavailable => {
            graph.turn.player.id() == seat
                && graph.turn.step != Some(crate::state::StepKind::DeclareBlockers)
        }
        SemanticPriorityState::TriggerPlacement { .. } => false,
    };
    let seat = graph.turn.schedule().and_then(|schedule| {
        schedule
            .controls
            .iter()
            .filter(|control| control.active && control.controller == view.viewer)
            .map(|control| control.controlled)
            .find(|seat| *seat != view.viewer && acts(*seat))
    });
    seat.map_or(Cow::Borrowed(view), |seat| {
        let mut own = view.clone();
        own.viewer = seat;
        Cow::Owned(own)
    })
}

/// Life and mana are read by the client and bot from different parts of the
/// same view. Reject a decoded view that gives those consumers different facts.
fn player_facts(view: &MagicView, graph: &SemanticReferenceGraph) -> Result<(), PlayerViewError> {
    use PlayerViewError::InconsistentFact as Wrong;
    if view.players.len() != graph.players.len() {
        return Err(Wrong("player.count"));
    }
    // UI seats follow the turn ring; graph rows are canonicalized by player ID.
    let mut facts = graph
        .players
        .iter()
        .map(|fact| (fact.id, fact))
        .collect::<BTreeMap<_, _>>();
    if facts.len() != graph.players.len() {
        return Err(Wrong("player.identity"));
    }
    graph
        .validate_topology()
        .map_err(|_| Wrong("player.topology"))?;
    if view
        .players
        .iter()
        .map(|player| player.id)
        .ne(graph.topology.player_ring.iter().copied())
    {
        return Err(Wrong("player.topology"));
    }
    for player in &view.players {
        let fact = facts.remove(&player.id).ok_or(Wrong("player.identity"))?;
        if player.dungeon.completed != fact.dungeon.completed
            || player
                .dungeon
                .visit
                .map(|visit| (visit.source, visit.definition, visit.room))
                != fact
                    .dungeon
                    .visit
                    .map(|visit| (visit.source.0, visit.definition, visit.room))
        {
            return Err(Wrong("player.dungeon"));
        }
        let monarch = fact.designations.iter().any(|record| {
            record.kind == crate::state::MONARCH_DESIGNATION
                && record.value == crate::state::TypedValue::Bool(true)
        });
        if player.monarch != monarch {
            return Err(Wrong("player.monarch"));
        }
        if player.life != fact.life.get() {
            return Err(Wrong("player.life"));
        }
        if player.speed != fact.speed
            || player.speed_increase_triggered
                != (fact.speed_triggered_turn == Some(graph.turn.turn))
        {
            return Err(Wrong("player.speed"));
        }
        let mut mana = VisibleMana {
            unlimited: fact.unlimited_mana,
            ..VisibleMana::default()
        };
        for unit in &fact.mana {
            let amount = match unit.kind {
                ManaKind::White => &mut mana.white,
                ManaKind::Blue => &mut mana.blue,
                ManaKind::Black => &mut mana.black,
                ManaKind::Red => &mut mana.red,
                ManaKind::Green => &mut mana.green,
                ManaKind::Colorless => &mut mana.colorless,
            };
            *amount = amount
                .checked_add(unit.amount.get())
                .ok_or(Wrong("player.mana"))?;
        }
        if player.mana != mana {
            return Err(Wrong("player.mana"));
        }
    }
    Ok(())
}

fn turn_facts(view: &MagicView, graph: &SemanticReferenceGraph) -> Result<(), PlayerViewError> {
    use PlayerViewError::InconsistentFact as Wrong;
    let turn = &graph.turn;
    let awaiting_start = view.terminal.is_none()
        && graph.players.iter().any(|player| {
            player.opening_hand.status == crate::state::OpeningHandStatus::ChoosingStartingPlayer
        });
    let (ordinal, active_player) = if awaiting_start {
        (0, None)
    } else {
        (turn.ordinal, turn.player.active())
    };
    if view.turn.ordinal != ordinal
        || view.turn.active_player != active_player
        || view.turn.phase != turn.phase
        || view.turn.step != turn.step
        || view.turn.step_ordinal != turn.step_ordinal
        || view.turn.cleanup_iteration != turn.cleanup_iteration
        || !view
            .turn
            .upcoming_players
            .iter()
            .copied()
            .eq(turn.upcoming_turns_iter().map(|grant| grant.player))
    {
        return Err(Wrong("turn.state"));
    }
    let holder = match &graph.priority {
        SemanticPriorityState::Window { holder, .. } => Some(*holder),
        SemanticPriorityState::Unavailable | SemanticPriorityState::TriggerPlacement { .. } => None,
    };
    if view.priority.holder != holder
        || usize::try_from(view.priority.stack_size).ok() != Some(graph.stack.len())
    {
        return Err(Wrong("priority.state"));
    }
    Ok(())
}

/// A card of the viewer's hand or graveyard, whose mana ability can function
/// there (rule 605.3a).
fn card_of_payer(graph: &SemanticReferenceGraph, handle: crate::AnalysisHandle) -> bool {
    graph
        .recipient_hand
        .iter()
        .any(|card| card.handle == handle)
        || graph.zones.iter().any(|zone| {
            zone.cards.iter().any(|card| card.handle == handle)
                && graph.locations.regions.iter().any(|region| {
                    region.handle == zone.location.region
                        && region.configuration.kind == ZoneKind::Graveyard
                        && region.configuration.scope == RegionScope::Player(graph.viewer)
                })
        })
}

fn payment_source_bindings(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    let mut battlefield = None;
    for (subject, suspended) in graph
        .pending_payment
        .as_ref()
        .map(|pending| (pending.subject, pending.mana_ability.as_ref()))
        .into_iter()
        .chain(
            graph
                .pending_variables
                .as_ref()
                .map(|pending| (pending.subject, pending.mana_ability.as_ref())),
        )
    {
        let Some(suspended) = suspended else {
            continue;
        };
        let battlefield = battlefield.get_or_insert_with(|| {
            graph
                .battlefield
                .iter()
                .map(|row| row.handle)
                .collect::<BTreeSet<_>>()
        });
        if !matches!(
            subject,
            SemanticPendingSubject::ActivatedAbility {
                source,
                ability_ordinal
            } if source == suspended.activation.source
                && ability_ordinal == suspended.activation.ability_ordinal
        ) || !(battlefield.contains(&suspended.activation.source)
            || card_of_payer(graph, suspended.activation.source))
            || suspended.triggered_mana.as_ref().is_some_and(|selected| {
                selected
                    .iter()
                    .any(|trigger| !battlefield.contains(&trigger.source))
            })
        {
            return Err(PlayerViewError::InconsistentFact("payment.mana_ability"));
        }
    }
    let effects = graph
        .effects
        .iter()
        .map(|effect| effect.id.0)
        .collect::<BTreeSet<_>>();
    for source in view.payment.iter().flat_map(|payment| &payment.sources) {
        match (source.source, source.effect_handle, source.special_source) {
            (Some(_), None, None) => {}
            (None, Some(handle), None) if handle.0 != 0 && effects.contains(&handle.0) => {}
            _ => return Err(PlayerViewError::InconsistentFact("payment.effect_source")),
        }
    }
    if graph.pending_payment.as_ref().is_some_and(|payment| {
        payment
            .selected_special_sources
            .iter()
            .any(|handle| handle.0 == 0 || !effects.contains(&handle.0))
    }) {
        return Err(PlayerViewError::InconsistentFact(
            "payment.selected_effect_source",
        ));
    }
    if let Some(payment) = graph
        .pending_payment
        .as_ref()
        .filter(|payment| !payment.selected_floating.is_empty())
    {
        let payer = graph
            .players
            .iter()
            .find(|player| player.id == payment.decision_player)
            .ok_or(PlayerViewError::InconsistentFact(
                "payment.selected_floating",
            ))?;
        let mut available = payer
            .mana
            .iter()
            .map(|unit| unit.amount.get())
            .collect::<Vec<_>>();
        for unit in &payment.selected_floating {
            let Some(amount) = usize::try_from(*unit)
                .ok()
                .and_then(|index| available.get_mut(index))
            else {
                return Err(PlayerViewError::InconsistentFact(
                    "payment.selected_floating",
                ));
            };
            if *amount <= 0 {
                return Err(PlayerViewError::InconsistentFact(
                    "payment.selected_floating",
                ));
            }
            *amount -= 1;
        }
    }
    Ok(())
}

/// A known handle is not sufficient for an action: its source must occupy a
/// zone from which the production offer can use it.
fn offer_source_facts(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    use PlayerViewError::InconsistentFact as Wrong;
    // The hand of the player whose offers these are: the viewer's own, or
    // the seen hand of a player whom the viewer controls.
    let hand = graph
        .recipient_hand
        .iter()
        .filter(|_| view.viewer == graph.viewer)
        .map(|card| card.handle.0)
        .chain(
            graph
                .visible_other_hands
                .iter()
                .filter(|card| card.owner == view.viewer)
                .map(|card| card.handle.0),
        )
        .collect::<Vec<_>>();
    let mut playable = hand.iter().copied().collect::<BTreeSet<_>>();
    // A card's mana ability can function in its owner's hand or graveyard,
    // which the zones below add for the viewer.
    // An offer can name a permanent controlled by another player when
    // a public rule names this viewer. Admission checks the pinned rule
    // and the permanent's current type in card_mana_sources.
    let delegated = mana_rule_programs(graph, view.viewer).next().is_some();
    let mut mana_sources = graph
        .battlefield
        .iter()
        .filter(|row| {
            row.characteristics
                .controller
                .is_some_and(|player| player == view.viewer || delegated)
        })
        .map(|row| row.handle.0)
        .chain(hand.iter().copied())
        .collect::<BTreeSet<_>>();
    // Activated abilities can authorize a source's owner, either player, or
    // an attached permanent's controller. Production checks that authority;
    // this export fence checks that the source has a public bound identity.
    let mut ability_sources = graph
        .battlefield
        .iter()
        .map(|row| row.handle.0)
        .collect::<BTreeSet<_>>();
    let mut castable = playable.clone();
    ability_sources.extend(hand.iter().copied());
    // An emblem's abilities function in the command zone, for its
    // controller (rule 114.4).
    ability_sources.extend(
        graph
            .zones
            .iter()
            .flat_map(|zone| &zone.emblems)
            .filter(|emblem| emblem.owner == view.viewer)
            .map(|emblem| emblem.handle.0),
    );
    for zone in &graph.zones {
        let Some(region) = graph
            .locations
            .regions
            .iter()
            .find(|region| region.handle == zone.location.region)
        else {
            return Err(Wrong("offer.region"));
        };
        if region.configuration.kind == ZoneKind::Exile
            && region.configuration.visibility == VisibilityPolicy::Public
        {
            playable.extend(zone.cards.iter().map(|card| card.handle.0));
            castable.extend(zone.cards.iter().map(|card| card.handle.0));
            // The projection offers exile activations only for the viewer's
            // known face-up cards; opaque or foreign rows cannot justify one.
            ability_sources.extend(
                zone.cards
                    .iter()
                    .filter(|card| {
                        card.owner == view.viewer
                            && card.representation.card_definition().is_some()
                            && card.representation.face_down_rule().is_none()
                    })
                    .map(|card| card.handle.0),
            );
            // A permission to play a card of another player lets the viewer
            // cast it face down too (rules 601.3 and 702.37c). The viewer
            // may look at it, so its identity is bound.
            ability_sources.extend(
                zone.cards
                    .iter()
                    .filter(|card| {
                        card.representation.card_definition().is_some()
                            && granted(graph, view.viewer, card.handle)
                    })
                    .map(|card| card.handle.0),
            );
        }
        if region.configuration.kind == ZoneKind::Graveyard
            && region.configuration.scope == RegionScope::Player(view.viewer)
        {
            // Identity binding only; pinned admission below proves the exact
            // static permission or the card's own discard permission.
            playable.extend(zone.cards.iter().map(|card| card.handle.0));
            ability_sources.extend(zone.cards.iter().map(|card| card.handle.0));
            castable.extend(zone.cards.iter().map(|card| card.handle.0));
            mana_sources.extend(zone.cards.iter().map(|card| card.handle.0));
        } else if region.configuration.kind == ZoneKind::Graveyard {
            // A resolution can name a card of another player's graveyard.
            let named = zone
                .cards
                .iter()
                .map(|card| card.handle)
                .filter(|&handle| granted(graph, view.viewer, handle))
                .map(|handle| handle.0)
                .collect::<Vec<_>>();
            playable.extend(&named);
            castable.extend(&named);
        }
    }
    let mut back_playable = playable.clone();
    let command_casts = graph
        .commander_cast_sources()
        .filter(|card| card.owner == view.viewer)
        .map(|card| card.handle.0)
        .collect::<Vec<_>>();
    castable.extend(&command_casts);
    back_playable.extend(&command_casts);
    // An ability that names the command zone is activated from there.
    ability_sources.extend(&command_casts);
    // Rule 116.2j: the viewer turns up a face-down conspiracy of theirs.
    ability_sources.extend(
        graph
            .zones
            .iter()
            .flat_map(|zone| &zone.cards)
            .filter(|card| {
                card.owner == view.viewer
                    && card.representation.face_down_rule()
                        == Some(crate::state::agenda::HIDDEN_AGENDA)
            })
            .map(|card| card.handle.0),
    );
    for zone in &graph.zones {
        if graph.locations.regions.iter().any(|region| {
            region.handle == zone.location.region
                && region.configuration.kind == ZoneKind::Graveyard
                && region.configuration.scope == RegionScope::Player(view.viewer)
        }) {
            back_playable.extend(zone.cards.iter().map(|card| card.handle.0));
        }
    }
    for card in graph
        .visible_library
        .iter()
        .chain(graph.revealed_draw.iter())
        .chain(&graph.prior_revealed_draws)
    {
        if card.owner == view.viewer && card.depth == 0 {
            playable.insert(card.handle.0);
            castable.insert(card.handle.0);
            back_playable.insert(card.handle.0);
            // A card with morph is cast face down from there (rule 702.37c).
            ability_sources.insert(card.handle.0);
        }
    }
    for source in &graph.library_cast_sources {
        if source.front {
            castable.insert(source.handle.0);
        }
        if source.back {
            back_playable.insert(source.handle.0);
        }
    }
    for offer in &view.actions {
        let (allowed, field) = match offer.kind {
            VisibleActionKind::CastSpell => (&castable, "offer.card_source"),
            VisibleActionKind::PlayLand => (&playable, "offer.card_source"),
            VisibleActionKind::PlayBackFace => (&back_playable, "offer.card_source"),
            VisibleActionKind::ActivateManaAbility => (&mana_sources, "offer.mana_source"),
            VisibleActionKind::ActivateAbility => (&ability_sources, "offer.ability_source"),
            VisibleActionKind::PlayFirst
            | VisibleActionKind::DrawFirst
            | VisibleActionKind::KeepOpeningHand
            | VisibleActionKind::Mulligan
            | VisibleActionKind::TakeSpecialAction
            | VisibleActionKind::PassPriority
            | VisibleActionKind::DeclareAttackers
            | VisibleActionKind::DeclareBlockers
            | VisibleActionKind::AssignCombatDamage
            | VisibleActionKind::Concede => continue,
        };
        if !offer.source.is_some_and(|source| allowed.contains(&source)) {
            return Err(Wrong(field));
        }
    }
    Ok(())
}

fn granted(
    graph: &SemanticReferenceGraph,
    viewer: vizier_core::PlayerId,
    handle: crate::AnalysisHandle,
) -> bool {
    graph.effects.iter().any(|effect| {
        let crate::state::EffectKind::Query(rule) = &effect.kind else {
            return false;
        };
        rule.query == crate::game::play_grant::PLAY_GRANTED_CARD
            && effect.controller == Some(viewer)
            && matches!(
                effect.captured.first(),
                Some(crate::state::TypedValue::Object(SemanticObjectReference::Present(card)))
                    if *card == handle
            )
    })
}

fn discarded_this_turn(
    graph: &SemanticReferenceGraph,
    viewer: vizier_core::PlayerId,
    handle: crate::AnalysisHandle,
) -> bool {
    graph.rules_history.iter().any(|fact| {
        fact.turn == graph.history.current_turn
            && matches!(&fact.kind, HistoryFactKind::Discarded { player, card }
            if *player == viewer && *card == SemanticObjectReference::Present(handle))
    })
}

/// A public exile occurrence binds the owner and time even when the
/// recipient cannot see the face. Order comes from the history table.
fn valid_foretell(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
    pack: &crate::CardPack,
    row: &crate::SemanticObjectState<crate::AnalysisHandle>,
) -> bool {
    let history = &graph.history;
    let Some(rank) = history
        .timestamps
        .iter()
        .position(|time| Some(*time) == row.foretold_at)
    else {
        return false;
    };
    let Some(start) = history
        .timestamps
        .iter()
        .position(|time| *time == history.turn_started_at)
    else {
        return false;
    };
    let definition = row.representation.card_definition();
    if row.owner == graph.viewer && definition.is_none() {
        return false;
    }
    for action in view
        .actions
        .iter()
        .filter(|offer| offer.source == Some(row.handle.0))
    {
        let back = match action.kind {
            VisibleActionKind::CastSpell => false,
            VisibleActionKind::PlayBackFace => true,
            VisibleActionKind::PlayLand
            | VisibleActionKind::ActivateAbility
            | VisibleActionKind::ActivateManaAbility
            | VisibleActionKind::PlayFirst
            | VisibleActionKind::DrawFirst
            | VisibleActionKind::KeepOpeningHand
            | VisibleActionKind::Mulligan
            | VisibleActionKind::TakeSpecialAction
            | VisibleActionKind::PassPriority
            | VisibleActionKind::DeclareAttackers
            | VisibleActionKind::DeclareBlockers
            | VisibleActionKind::AssignCombatDamage
            | VisibleActionKind::Concede => return false,
        };
        let Some(card) = definition else { return false };
        let face = if back {
            pack.cast_back_face(card)
        } else {
            pack.default_face(card).map(|face| face.id)
        };
        let priority = match &graph.priority {
            SemanticPriorityState::Window { holder, .. } => *holder == view.viewer,
            SemanticPriorityState::Unavailable | SemanticPriorityState::TriggerPlacement { .. } => {
                false
            }
        };
        if row.owner != view.viewer
            || rank >= start
            || face.is_none_or(|id| pack.is_land_face(id))
            || !priority
        {
            return false;
        }
    }
    true
}

/// Structural identity binding alone cannot grant a graveyard cast. Initial
/// view admission also checks the exact pinned content's printed permission.
pub(super) fn validate_pinned_offers(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
    pack: &crate::CardPack,
) -> Result<(), PlayerViewError> {
    if view
        .history
        .iter()
        .any(|fact| !fact.kind.valid_cast_names(pack.catalog()))
        || graph
            .rules_history
            .iter()
            .any(|fact| !fact.kind.valid_cast_names(pack.catalog()))
    {
        return Err(PlayerViewError::InconsistentFact("history.cast_names"));
    }
    decision_bindings::validate_pinned_wait(view, graph, pack)?;
    let view = &*offer_view(view, graph);
    library_bindings::validate(view, graph, pack)?;
    if !crate::game::play_permission::records_view::valid(graph, pack, Some(view)) {
        return Err(PlayerViewError::InconsistentFact("offer.exile_record"));
    }
    emblem_sources(view, graph, pack)?;
    card_mana_sources(view, graph, pack)?;
    for zone in &graph.zones {
        let Some(region) = graph
            .locations
            .regions
            .iter()
            .find(|region| region.handle == zone.location.region)
        else {
            return Err(PlayerViewError::InconsistentFact("offer.region"));
        };
        if region.configuration.kind == ZoneKind::Exile {
            for row in &zone.cards {
                if !row.foretell_timing_is_valid() {
                    return Err(PlayerViewError::InconsistentFact("offer.foretell_time"));
                }
                if row.foretold_at.is_some() && !valid_foretell(view, graph, pack, row) {
                    return Err(PlayerViewError::InconsistentFact("offer.foretell"));
                }
            }
        }
        if region.configuration.kind == ZoneKind::Command {
            for row in &zone.cards {
                let definition = row.representation.card_definition();
                let has_offer = |kind| {
                    view.actions
                        .iter()
                        .any(|offer| offer.kind == kind && offer.source == Some(row.handle.0))
                };
                if (has_offer(VisibleActionKind::CastSpell)
                    && definition.is_none_or(|card| pack.is_land(card)))
                    || (has_offer(VisibleActionKind::PlayBackFace)
                        && definition
                            .and_then(|card| pack.cast_back_face(card))
                            .is_none_or(|face| pack.is_land_face(face)))
                {
                    return Err(PlayerViewError::InconsistentFact("offer.card_source"));
                }
            }
        }
        if region.configuration.kind != ZoneKind::Graveyard {
            continue;
        }
        for row in &zone.cards {
            // A resolution named this card for the viewer. Its terms and its
            // deadline are the engine's to apply.
            if granted(graph, view.viewer, row.handle) {
                continue;
            }
            if view.actions.iter().any(|offer| {
                offer.kind == VisibleActionKind::PlayLand && offer.source == Some(row.handle.0)
            }) && !(region.configuration.scope == RegionScope::Player(view.viewer)
                && graveyard_land_bindings::allows(
                    graph,
                    pack,
                    view.viewer,
                    row.representation.card_definition(),
                    false,
                    &row.characteristics,
                ))
                && (row.owner != view.viewer
                    || row
                        .representation
                        .card_definition()
                        .and_then(|definition| pack.default_face(definition))
                        .is_none_or(|face| {
                            crate::game::casting_abilities::mayhem(
                                pack,
                                face,
                                Some(&row.characteristics),
                            )
                            .is_none()
                        })
                    || !discarded_this_turn(graph, view.viewer, row.handle))
            {
                return Err(PlayerViewError::InconsistentFact("offer.card_source"));
            }

            if view.actions.iter().any(|offer| {
                offer.kind == VisibleActionKind::PlayBackFace && offer.source == Some(row.handle.0)
            }) && !(region.configuration.scope == RegionScope::Player(view.viewer)
                && (graveyard_land_bindings::allows(
                    graph,
                    pack,
                    view.viewer,
                    row.representation.card_definition(),
                    true,
                    &row.characteristics,
                ) || row
                    .representation
                    .card_definition()
                    .is_some_and(|definition| {
                        crate::game::play_permission::recipient_allows(
                            graph,
                            pack,
                            view.viewer,
                            Some(definition),
                            vizier_rules::PlayZone::Graveyard,
                            true,
                            false,
                            Some(&row.characteristics),
                        )
                    })))
                && (row.owner != view.viewer
                    || row
                        .representation
                        .card_definition()
                        .and_then(|definition| pack.default_face(definition))
                        .is_none_or(|face| face.disturb_cost.is_none()))
            {
                return Err(PlayerViewError::InconsistentFact("offer.card_source"));
            }
            if view.actions.iter().any(|offer| {
                offer.kind == VisibleActionKind::CastSpell && offer.source == Some(row.handle.0)
            }) && !(region.configuration.scope == RegionScope::Player(view.viewer)
                && (graveyard_spell_bindings::allows(
                    graph,
                    pack,
                    view.viewer,
                    row.representation.card_definition(),
                ) || row
                    .representation
                    .card_definition()
                    .is_some_and(|definition| {
                        crate::game::play_permission::recipient_allows(
                            graph,
                            pack,
                            view.viewer,
                            Some(definition),
                            vizier_rules::PlayZone::Graveyard,
                            false,
                            false,
                            Some(&row.characteristics),
                        )
                    })))
                && (row.owner != view.viewer
                    || row
                        .representation
                        .card_definition()
                        .and_then(|definition| pack.default_face(definition))
                        .is_none_or(|face| {
                            face.escape.is_none()
                                && !crate::game::graveyard_discard::has(pack, face.id)
                                && !crate::game::jump_start::has(pack, face.id)
                                && !crate::game::retrace::has(pack, face.id)
                                && face.flashback_cost.is_none()
                                && face.harmonize_cost.is_none()
                                && face.mayhem.is_none()
                                && !crate::game::casting_abilities::any_granted(
                                    pack,
                                    Some(&row.characteristics),
                                )
                                && !face.mutate.is_some_and(|mutate| mutate.from_graveyard)
                                && !pack.abilities(face.card).iter().any(|ability| {
                                    (pack.catalog().registries.mechanics.id_for("warp")
                                        == Some(ability.mechanic)
                                        || pack.catalog().registries.mechanics.id_for("blitz")
                                            == Some(ability.mechanic))
                                        && ability
                                            .active_zones
                                            .zones
                                            .contains(&vizier_content_magic::AbilityZone::Graveyard)
                                })
                                && !pack.catalog().card(face.card).is_some_and(|card| {
                                    card.faces
                                        .iter()
                                        .any(|face| crate::game::aftermath::has(pack, *face))
                                })
                        }))
            {
                return Err(PlayerViewError::InconsistentFact("offer.card_source"));
            }
        }
    }
    Ok(())
}

fn mana_rule_programs(
    graph: &SemanticReferenceGraph,
    player: vizier_core::PlayerId,
) -> impl Iterator<Item = vizier_content_magic::ProgramId> + '_ {
    use crate::state::{EffectKind, RuleQueryKind, TypedValue};
    graph.effects.iter().filter_map(move |effect| {
        (matches!(&effect.kind, EffectKind::Query(rule)
            if rule.kind == RuleQueryKind::Restriction
            && rule.query == crate::game::player_rule_effect::PLAYER_STATIC_RULE)
            && matches!(effect.captured.as_slice(), [TypedValue::Player(named)] if *named == player))
            .then_some(effect.program)
    })
}

/// A card outside the battlefield is a mana source only when its printed
/// card has a mana ability that functions in its zone (rules 113.6 and 605.3a).
fn card_mana_sources(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
    pack: &crate::CardPack,
) -> Result<(), PlayerViewError> {
    use vizier_content_magic::{PermanentType, PlayerRuleContribution, StaticRestriction};
    let mut rules = mana_rule_programs(graph, view.viewer).peekable();
    let check_delegated = rules.peek().is_some();
    let granted_land = rules.any(|program| {
        matches!(
            pack.catalog()
                .program(program)
                .and_then(vizier_content_magic::decode_player_rule_contribution),
            Some((
                _,
                PlayerRuleContribution::Restriction(StaticRestriction::TapOthersForMana {
                    permanent: PermanentType::Land,
                    ..
                })
            ))
        )
    });
    for source in view
        .actions
        .iter()
        .filter(|offer| offer.kind == VisibleActionKind::ActivateManaAbility)
        .filter_map(|offer| offer.source)
    {
        if check_delegated
            && let Some(row) = graph.battlefield.iter().find(|row| row.handle.0 == source)
            && row.characteristics.controller != Some(view.viewer)
            && !(granted_land
                && pack
                    .land_type()
                    .is_some_and(|land| row.characteristics.type_line.card_types.contains(&land)))
        {
            return Err(PlayerViewError::InconsistentFact("offer.mana_source"));
        }
        let in_hand = graph
            .recipient_hand
            .iter()
            .find(|card| card.handle.0 == source)
            .map(|card| (Some(card.definition), AbilityZone::Hand));
        let in_graveyard = || {
            graph
                .zones
                .iter()
                .filter(|zone| {
                    graph.locations.regions.iter().any(|region| {
                        region.handle == zone.location.region
                            && region.configuration.kind == ZoneKind::Graveyard
                    })
                })
                .flat_map(|zone| &zone.cards)
                .find(|row| row.handle.0 == source)
                .map(|row| (row.representation.card_definition(), AbilityZone::Graveyard))
        };
        let Some((definition, zone)) = in_hand.or_else(in_graveyard) else {
            continue;
        };
        if !definition.is_some_and(|definition| {
            pack.abilities(definition).iter().any(|ability| {
                crate::game::effective_mana::is_mana_ability(ability)
                    && ability.active_zones.zones.contains(&zone)
            })
        }) {
            return Err(PlayerViewError::InconsistentFact("offer.mana_source"));
        }
    }
    Ok(())
}

fn visible_facts(view: &MagicView, graph: &SemanticReferenceGraph) -> Result<(), PlayerViewError> {
    use PlayerViewError::InconsistentFact as Wrong;
    if view.battlefield.len() != graph.battlefield.len() {
        return Err(Wrong("battlefield.count"));
    }
    for (visible, row) in view.battlefield.iter().zip(&graph.battlefield) {
        let definition = match &row.representation {
            crate::SemanticRowRepresentation::Known(value) => match &value.substrate {
                CardSubstrate::Opaque { .. } => {
                    return Err(Wrong("battlefield.ephemeral_substrate"));
                }
                CardSubstrate::Components { definition, .. }
                | CardSubstrate::Virtual { definition, .. } => {
                    VisiblePermanentDefinition::Card(*definition)
                }
                CardSubstrate::Token { definition, .. } => {
                    VisiblePermanentDefinition::Token(*definition)
                }
            },
            crate::SemanticRowRepresentation::OpaqueFaceDown(_) => {
                VisiblePermanentDefinition::FaceDown
            }
        };
        let Some(permanent) = row.permanent.as_ref() else {
            return Err(Wrong("battlefield.role"));
        };
        if visible.handle != row.handle.0
            || visible.definition != definition
            || visible.owner != row.owner
            || Some(visible.controller) != row.characteristics.controller
            || visible.face_down != row.representation.is_face_down()
            || visible.tapped != permanent.tapped
            || visible.damage != permanent.damage.marked.get()
            || visible.power != row.characteristics.power.map(vizier_core::CheckedI64::get)
            || visible.toughness
                != row
                    .characteristics
                    .toughness
                    .map(vizier_core::CheckedI64::get)
        {
            return Err(Wrong("battlefield.card"));
        }
    }
    if view.stack.len() != graph.stack.len() {
        return Err(Wrong("stack.count"));
    }
    for (visible, entry) in view.stack.iter().zip(&graph.stack) {
        if visible.handle != entry.object.0 {
            return Err(Wrong("stack.object"));
        }
        if let Some(inherent) = &entry.references.inherent
            && (!entry.references.valid_inherent_shape()
                || entry.spell.is_some()
                || visible.controller != inherent.controller
                || visible.owner != inherent.controller
                || visible.object_kind != Some(crate::VisibleStackObjectKind::TriggeredAbility)
                || visible.definition.is_some()
                || visible.source.is_some()
                || visible.source_definition.is_some()
                || visible.face_down
                || !graph
                    .players
                    .iter()
                    .any(|player| player.id == inherent.controller))
        {
            return Err(Wrong("stack.inherent"));
        }
        if let Some(spell) = &entry.spell
            && (visible.definition != spell.representation.card_definition()
                || visible.owner != spell.owner
                || Some(visible.controller) != spell.characteristics.controller
                || visible.face_down != spell.representation.is_face_down())
        {
            return Err(Wrong("stack.spell"));
        }
    }
    let hand = view
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(view.viewer))
        .ok_or(Wrong("hand.zone"))?;
    let hand_by_handle = hand
        .cards
        .iter()
        .map(|card| (card.handle, card.definition))
        .collect::<BTreeMap<_, _>>();
    let graph_hand = graph
        .recipient_hand
        .iter()
        .map(|card| (card.handle.0, card.definition))
        .collect::<BTreeMap<_, _>>();
    if hand.cards.len() != graph.recipient_hand.len()
        || hand_by_handle.len() != hand.cards.len()
        || u32::try_from(hand.cards.len()).ok() != Some(hand.count)
        || hand_by_handle != graph_hand
    {
        return Err(Wrong("hand.cards"));
    }
    let player = view
        .players
        .iter()
        .find(|player| player.id == view.viewer)
        .ok_or(Wrong("hand.player"))?;
    if player.hand != hand.cards || player.hand_size != hand.count {
        return Err(Wrong("hand.player_cards"));
    }
    inspected_library_facts(view, graph)?;
    visible_other_hand_facts(view, graph)?;
    revealed_draw_facts(view, graph)?;
    library_card_facts(view, graph)?;
    public_zone_facts(view, graph)
}

fn emblem_sources(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
    pack: &crate::CardPack,
) -> Result<(), PlayerViewError> {
    use PlayerViewError::InconsistentFact as Wrong;
    let templates = graph
        .zones
        .iter()
        .flat_map(|zone| &zone.emblems)
        .map(|emblem| {
            vizier_content_magic::emblem_ability_face(pack.catalog(), emblem.definition)
                .ok_or(Wrong("emblem.template"))?;
            Ok((emblem.handle.0, emblem.definition))
        })
        .collect::<Result<BTreeMap<_, _>, _>>()?;
    for (visible, stack) in view.stack.iter().zip(&graph.stack) {
        let canonical = match &stack.references.source {
            Some(crate::SemanticObjectReference::Present(handle)) => templates
                .get(&handle.0)
                .map(|definition| (handle.0, *definition)),
            Some(crate::SemanticObjectReference::Snapshot(_)) | None => None,
        };
        let projected = visible
            .source
            .filter(|source| templates.contains_key(source))
            .zip(visible.source_definition);
        if canonical != projected {
            return Err(Wrong("stack.emblem_source"));
        }
    }
    Ok(())
}

fn library_card_facts(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    use PlayerViewError::InconsistentFact as Wrong;
    let rows = graph
        .prior_revealed_draws
        .iter()
        .chain(graph.revealed_draw.iter())
        .chain(&graph.visible_library)
        .map(|card| (card.handle.0, card.definition, card.owner))
        .chain(graph.pending_object_choice.iter().flat_map(|choice| {
            choice
                .inspected
                .iter()
                .map(|card| (card.handle.0, card.definition, card.owner))
        }))
        .chain(graph.pending_object_group.iter().flat_map(|choice| {
            choice
                .inspected
                .iter()
                .map(|card| (card.handle.0, card.definition, card.owner))
        }))
        .chain(
            graph
                .zones
                .iter()
                .filter(|zone| {
                    graph.locations.regions.iter().any(|region| {
                        region.handle == zone.location.region
                            && region.configuration.kind == ZoneKind::Library
                    })
                })
                .flat_map(|zone| {
                    zone.cards.iter().filter_map(|card| {
                        card.representation
                            .card_definition()
                            .map(|definition| (card.handle.0, definition, card.owner))
                    })
                }),
        );
    let mut expected = BTreeMap::new();
    for (handle, definition, owner) in rows {
        if expected.insert(handle, (definition, owner)).is_some() {
            return Err(Wrong("library.identity"));
        }
    }
    for zone in view
        .zones
        .iter()
        .filter(|zone| zone.kind == ZoneKind::Library)
    {
        for card in &zone.cards {
            if expected.remove(&card.handle) != Some((card.definition, card.owner)) {
                return Err(Wrong("library.card"));
            }
        }
    }
    if !expected.is_empty() {
        return Err(Wrong("library.card"));
    }
    Ok(())
}

fn visible_other_hand_facts(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    use PlayerViewError::InconsistentFact as Wrong;
    let visible = view
        .zones
        .iter()
        .filter(|zone| zone.kind == ZoneKind::Hand && zone.owner != Some(view.viewer))
        .flat_map(|zone| zone.cards.iter())
        .collect::<Vec<_>>();
    let presented = visible
        .iter()
        .map(|card| (card.handle, (card.owner, card.definition)))
        .collect::<BTreeMap<_, _>>();
    let bound = graph
        .visible_other_hands
        .iter()
        .map(|card| (card.handle.0, (card.owner, card.definition)))
        .collect::<BTreeMap<_, _>>();
    if visible.len() != graph.visible_other_hands.len()
        || presented.len() != visible.len()
        || presented != bound
    {
        return Err(Wrong("hand.visible_other"));
    }
    Ok(())
}

fn revealed_draw_facts(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    use PlayerViewError::InconsistentFact as Wrong;
    if graph.revealed_draw.is_none() && graph.prior_revealed_draws.is_empty() {
        return Ok(());
    }
    for revealed in graph
        .prior_revealed_draws
        .iter()
        .chain(graph.revealed_draw.iter())
    {
        let zone = view
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(revealed.owner))
            .ok_or(Wrong("library.revealed_zone"))?;
        if !graph.pending || revealed.depth >= zone.count {
            return Err(Wrong("library.revealed_position"));
        }
        if !zone.cards.iter().any(|card| {
            card.handle == revealed.handle.0
                && card.definition == revealed.definition
                && card.owner == revealed.owner
        }) {
            return Err(Wrong("library.revealed_card"));
        }
    }
    Ok(())
}

fn inspected_library_facts(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    use PlayerViewError::InconsistentFact as Wrong;
    let inspected = graph
        .pending_object_choice
        .iter()
        .flat_map(|choice| &choice.inspected)
        .chain(
            graph
                .pending_object_group
                .iter()
                .flat_map(|choice| &choice.inspected),
        )
        .collect::<Vec<_>>();
    if inspected.is_empty() {
        return Ok(());
    }
    let mut cards = BTreeMap::new();
    for zone in view
        .zones
        .iter()
        .filter(|zone| zone.kind == ZoneKind::Library)
    {
        let owner = zone.owner.ok_or(Wrong("library.inspected_zone"))?;
        for card in &zone.cards {
            if cards
                .insert(card.handle, (owner, zone.count, card))
                .is_some()
            {
                return Err(Wrong("library.identity"));
            }
        }
    }
    if let Some(choice) = &graph.pending_object_choice
        && !choice.ordered_inspection.is_empty()
    {
        let owner = choice
            .inspected
            .first()
            .ok_or(Wrong("library.inspected_order"))?
            .owner;
        let zone = view
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(owner))
            .ok_or(Wrong("library.inspected_order"))?;
        if !zone
            .cards
            .iter()
            .rev()
            .take(choice.ordered_inspection.len())
            .map(|card| card.handle)
            .eq(choice.ordered_inspection.iter().map(|handle| handle.0))
        {
            return Err(Wrong("library.inspected_order"));
        }
    }
    let mut positions = BTreeSet::new();
    for inspected in inspected {
        let Some((owner, count, visible)) = cards.get(&inspected.handle.0) else {
            return Err(Wrong("library.inspected_missing"));
        };
        if inspected.owner != *owner
            || visible.definition != inspected.definition
            || visible.owner != inspected.owner
            || inspected
                .depth
                .is_some_and(|depth| depth >= *count || !positions.insert((*owner, depth)))
        {
            return Err(Wrong("library.inspected_card"));
        }
    }
    Ok(())
}

fn public_zone_facts(
    view: &MagicView,
    graph: &SemanticReferenceGraph,
) -> Result<(), PlayerViewError> {
    use PlayerViewError::InconsistentFact as Wrong;
    let mut cards = BTreeMap::new();
    let mut public_counts = BTreeMap::new();
    let mut public_order = BTreeMap::<_, Vec<u64>>::new();
    let mut hidden = BTreeSet::new();
    for zone in &graph.zones {
        let region = graph
            .locations
            .regions
            .iter()
            .find(|region| region.handle == zone.location.region)
            .ok_or(Wrong("public_zone.region"))?;
        // The known cards of a planar deck are rows of a hidden region.
        if zone.location.container.is_some()
            || (region.configuration.visibility != VisibilityPolicy::Public
                && region.configuration.kind != ZoneKind::Command)
        {
            return Err(Wrong("public_zone.region"));
        }
        let kind = region.configuration.kind;
        let owner = match region.configuration.scope {
            RegionScope::Player(player) => Some(player),
            RegionScope::Shared | RegionScope::Team(_) | RegionScope::Flow(()) => None,
        };
        if region.configuration.visibility != VisibilityPolicy::Public {
            hidden.insert((kind, owner));
        }
        if !zone.emblems.is_empty()
            && (kind != ZoneKind::Command
                || owner.is_some()
                || zone
                    .emblems
                    .iter()
                    .any(|emblem| !graph.players.iter().any(|row| row.id == emblem.owner)))
        {
            return Err(Wrong("public_zone.emblems"));
        }
        *public_counts.entry((kind, owner)).or_insert(0_usize) +=
            zone.cards.len() + zone.emblems.len();
        for row in &zone.cards {
            let Some(definition) = row.representation.card_definition() else {
                // A token outside the battlefield has no definition.
                if !row.representation.is_token()
                    && !matches!(
                        &row.representation,
                        crate::SemanticRowRepresentation::OpaqueFaceDown(_)
                    )
                {
                    return Err(Wrong("public_zone.definition"));
                }
                continue;
            };
            if cards
                .insert(row.handle.0, (kind, owner, definition, row.owner))
                .is_some()
            {
                return Err(Wrong("graph.identity"));
            }
            public_order
                .entry((kind, owner))
                .or_default()
                .push(row.handle.0);
        }
    }
    let mut seen = BTreeSet::new();
    let mut visible_order = BTreeMap::<_, Vec<u64>>::new();
    let mut visible_counts = BTreeMap::<_, u32>::new();
    for zone in &view.zones {
        let key = (zone.kind, zone.owner);
        if !public_counts.contains_key(&key) {
            continue;
        }
        let count = visible_counts.entry(key).or_default();
        *count = count
            .checked_add(zone.count)
            .ok_or(Wrong("public_zone.count"))?;
        for card in &zone.cards {
            let Some(&(kind, owner, definition, card_owner)) = cards.get(&card.handle) else {
                return Err(Wrong("public_zone.extra"));
            };
            if !seen.insert(card.handle)
                || zone.kind != kind
                || zone.owner != owner
                || card.definition != definition
                || card.owner != card_owner
            {
                return Err(Wrong("public_zone.card"));
            }
            visible_order
                .entry((kind, owner))
                .or_default()
                .push(card.handle);
        }
    }
    if seen.len() != cards.len() {
        return Err(Wrong("public_zone.count"));
    }
    if public_counts.iter().any(|(key, count)| {
        let rows = u32::try_from(*count).ok();
        let counted = visible_counts.get(key).copied();
        // A hidden region also holds cards that the viewer does not know.
        if hidden.contains(key) {
            rows > counted
        } else {
            rows != counted
        }
    }) {
        return Err(Wrong("public_zone.count"));
    }
    if visible_order != public_order {
        return Err(Wrong("public_zone.order"));
    }
    Ok(())
}
