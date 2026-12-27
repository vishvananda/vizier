//! CR 723. While a player controls another player, the decision authority of
//! that player is the controller, and the controller may see each card that
//! the player may see. Every rule of priority, costs and resources reads the
//! player whose decision it is (rules 723.3 and 723.5a).
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::{ObjectId, PlayerId};

use super::EngineFault;
use super::query::RulesQuery;
use crate::CardPack;
use crate::state::{
    CharacteristicRules, DecisionAuthority, Duration, KnowledgeMask, MagicEventKind, MagicState,
    RuleTag, RulesSource, ZoneKind,
};

/// Whether the schedule of the active flow holds an effect of control.
pub(in crate::game) fn any_control(state: &MagicState) -> bool {
    state
        .active_flow_context()
        .ok()
        .and_then(|context| context.flow().turn.schedule())
        .is_some_and(|schedule| !schedule.controls.is_empty())
}

/// The next knowledge that control of a player gives its controller (CR
/// 723.4): the cards in the hand of the controlled player, the face-down
/// objects of that player and each card that the player knows. Each grant
/// adds a missing fact of a finite set, so repeated calls end. The controller
/// keeps what was seen after the control ends.
///
/// Work, only while a control is active: the hand, the battlefield, the stack
/// and the knowledge of the controlled player.
pub(in crate::game) fn next_grant(
    state: &MagicState,
    pack: &CardPack,
    rules_of_play: &CharacteristicRules,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let Ok(query) = RulesQuery::for_flow(state, state.active_flow_address(), pack, rules_of_play)
    else {
        return Ok(None);
    };
    for controlled in query.participating_players() {
        let Some(DecisionAuthority::ControlledBy {
            player: controller, ..
        }) = query.active_game().decision_authority.get(&controlled)
        else {
            continue;
        };
        let controller = *controller;
        if controller == controlled {
            continue;
        }
        let missing = |object: ObjectId, facts: KnowledgeMask| {
            query.object(object).is_some()
                && query.object_knowledge(controller, object).0 & facts.0 != facts.0
        };
        let hidden = hidden_from_others(query, controlled)
            .filter(|object| missing(*object, KnowledgeMask::ALL))
            .collect::<std::collections::BTreeSet<_>>();
        let known = query
            .active_game()
            .knowledge
            .viewers
            .get(&controlled)
            .into_iter()
            .flat_map(|knowledge| &knowledge.object_grants)
            .find(|grant| {
                query.duration_active(&grant.duration) && missing(grant.object, grant.facts)
            });
        let (cards, facts) = if hidden.is_empty() {
            let Some(grant) = known else {
                continue;
            };
            (vec![grant.object], grant.facts)
        } else {
            (hidden.into_iter().collect(), KnowledgeMask::ALL)
        };
        return Ok(super::knowledge::objects_mutations_with(
            query,
            &RulesSource::Rule(RuleTag(723_004)),
            &[controller],
            &cards,
            &super::knowledge::ObjectKnowledgeSpec {
                facts,
                duration: Duration::Permanent,
            },
        )?
        .into_iter()
        .next());
    }
    Ok(None)
}

/// The cards of the hand of `player` and the face-down objects that `player`
/// controls.
fn hidden_from_others(
    query: RulesQuery<'_>,
    player: PlayerId,
) -> impl Iterator<Item = ObjectId> + '_ {
    let face_down = [ZoneKind::Battlefield, ZoneKind::Stack]
        .into_iter()
        .flat_map(move |zone| query.objects_in(query.location(zone, None)).iter())
        .copied()
        .filter(move |object| {
            query.controller(*object) == Some(player)
                && query
                    .object(*object)
                    .and_then(|state| state.representation.card_like())
                    .is_some_and(|card| card.face.face_down.is_some())
        });
    query
        .objects_in(query.location(ZoneKind::Hand, Some(player)))
        .iter()
        .copied()
        .chain(face_down)
}

impl super::MagicEngine {
    /// The players whose decisions `viewer` makes: `viewer`, unless another
    /// player controls them, and each player whom `viewer` controls (CR 723.5
    /// and 723.8).
    pub(super) fn seats_of(&self, viewer: PlayerId) -> impl Iterator<Item = PlayerId> + '_ {
        self.active_game()
            .player_ring
            .iter()
            .copied()
            .filter(move |seat| self.authority_over(*seat) == viewer)
    }

    /// Who makes the decisions of `seat`.
    pub(super) fn authority_over(&self, seat: PlayerId) -> PlayerId {
        self.decision_authority(seat).unwrap_or(seat)
    }
}

impl super::MagicEngine {
    /// Who answers a question of the untap step of `player` (CR 723.5). The
    /// step of a turn that begins asks before the turn change commits, so the
    /// authority is the one that the change will write. An added beginning
    /// phase starts no turn.
    pub(super) fn untap_authority(&self, player: PlayerId) -> PlayerId {
        if self.added_beginning_pending() {
            // The control of the turn itself: `authority_over` asks this
            // function for the question of an untap step.
            return match self.active_game().decision_authority.get(&player) {
                Some(DecisionAuthority::ControlledBy { player, .. }) => *player,
                Some(DecisionAuthority::SelfControlled) | None => player,
            };
        }
        match crate::state::authority_as_turn_begins(&self.active_flow().turn, player) {
            DecisionAuthority::SelfControlled => player,
            DecisionAuthority::ControlledBy { player, .. } => player,
        }
    }
}
