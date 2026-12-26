//! CR 406.3 and 708.5. Static permissions to look at face-down objects.
//!
//! A face-down card in exile that a player may look at once stays visible to
//! that player until it leaves exile (rule 406.3), so the command boundary
//! records that knowledge. The permission for a face-down creature lasts only
//! while the rule does, so it is read each time and never stored.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AbilityDefId, LookControllers, StaticLookRule, decode_static_look_rule,
};
use vizier_core::{ObjectId, PlayerId};

use super::query::RulesQuery;
use super::{EngineFault, MagicEngine};
use crate::CardPack;
use crate::state::{
    KnowledgeMask, MagicEventKind, MagicState, ObjectReference, ObjectRole, ObjectState, RuleTag,
    RulesSource, ZoneKind, exile_record,
};

/// The rules that a permanent has now. Work: its abilities and their programs.
fn rules<'a>(
    pack: &'a CardPack,
    abilities: &'a [AbilityDefId],
) -> impl Iterator<Item = StaticLookRule> + 'a {
    abilities
        .iter()
        .filter_map(|id| pack.catalog().ability(*id))
        .flat_map(|ability| ability.programs.continuous.iter())
        .filter_map(|id| pack.catalog().program(*id))
        .filter_map(decode_static_look_rule)
}

fn face_down(object: &ObjectState) -> bool {
    object
        .representation
        .card_like()
        .is_some_and(|card| card.face.face_down.is_some())
}

/// The next knowledge that a permission for an exile record gives its
/// controller. Each grant removes a pair of the finite set of players and
/// recorded cards, so repeated calls end. Work: the permanents and the entries
/// of their exile records; only a permanent with a face-down card on its
/// record derives its characteristics.
pub(in crate::game) fn next_record_grant(
    state: &MagicState,
    pack: &CardPack,
    rules_of_play: &crate::state::CharacteristicRules,
) -> Result<Option<MagicEventKind>, EngineFault> {
    if !pack.looks_at_exile_record() {
        return Ok(None);
    }
    // An event that moves play to or from a subgame can leave the active game
    // without its flow for one step. No permanent is read then, and the next
    // event of the flow makes the grant.
    let Ok(query) = RulesQuery::for_flow(state, state.active_flow_address(), pack, rules_of_play)
    else {
        return Ok(None);
    };
    let exile = query.location(ZoneKind::Exile, None);
    for source in query.objects_in(query.location(ZoneKind::Battlefield, None)) {
        if !query.object(*source).is_some_and(|object| {
            matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        }) {
            continue;
        }
        let mut cards = exile_record::cards(state, &ObjectReference::Live(*source));
        cards.retain(|card| {
            query
                .object(*card)
                .is_some_and(|object| object.location == exile && face_down(object))
        });
        if cards.is_empty() {
            continue;
        }
        let current = query
            .current_characteristics(*source)
            .map_err(|_| EngineFault::Characteristics)?;
        let Some(controller) = current.controller else {
            continue;
        };
        if !rules(pack, &current.abilities).any(|rule| match rule {
            StaticLookRule::ExiledWithSource => true,
            StaticLookRule::FaceDownCreatures(_) => false,
        }) {
            continue;
        }
        cards.retain(|card| query.object_knowledge(controller, *card) != KnowledgeMask::ALL);
        if cards.is_empty() {
            continue;
        }
        return super::knowledge::objects_mutation(
            query,
            &RulesSource::Rule(RuleTag(406_003)),
            controller,
            &cards,
        );
    }
    Ok(None)
}

impl MagicEngine {
    /// What `viewer` knows of `object` now: the stored grants and the live
    /// permission to look at a face-down creature.
    pub(super) fn recipient_object_knowledge(
        &self,
        viewer: PlayerId,
        object: ObjectId,
    ) -> KnowledgeMask {
        let mut facts = self.rules_query().object_knowledge(viewer, object);
        if self.looks_at_face_down(viewer, object)
            || crate::game::mode_chooser::shown_card(self, viewer) == Some(object)
            || crate::game::hidden_agenda::owns_hidden(self, viewer, object)
        {
            facts.0 |= KnowledgeMask::ALL.0;
        }
        facts
    }

    /// Work for one face-down permanent: one pass over the permanents and
    /// their abilities. Another object takes one lookup.
    fn looks_at_face_down(&self, viewer: PlayerId, object: ObjectId) -> bool {
        if !self.pack.looks_at_face_down_creatures() {
            return false;
        }
        let query = self.rules_query();
        if !query
            .object(object)
            .is_some_and(|row| matches!(row.role, ObjectRole::Permanent(_)) && face_down(row))
        {
            return false;
        }
        let Some(creature) = self.pack.creature_type() else {
            return false;
        };
        let Ok(target) = self.current_characteristics_shared(object) else {
            return false;
        };
        let Some(other) = target.controller else {
            return false;
        };
        if !target.type_line.card_types.contains(&creature) {
            return false;
        }
        let pack: &CardPack = &self.pack;
        self.static_ability_source_candidates(|ability| {
            ability
                .programs
                .continuous
                .iter()
                .filter_map(|id| pack.catalog().program(*id))
                .find_map(decode_static_look_rule)
                .is_some()
        })
        .sources
        .into_iter()
        .any(|source| {
            let Ok(current) = self.current_characteristics_shared(source) else {
                return false;
            };
            let Some(player) = current.controller else {
                return false;
            };
            self.viewer_controls_player(viewer, player)
                && rules(pack, &current.abilities).any(|rule| match rule {
                    StaticLookRule::FaceDownCreatures(LookControllers::OtherPlayers) => {
                        other != player
                    }
                    StaticLookRule::FaceDownCreatures(LookControllers::Opponents) => {
                        query.players_are_opponents(player, other)
                    }
                    StaticLookRule::ExiledWithSource => false,
                })
        })
    }
}
