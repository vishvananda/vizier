use vizier_content_magic::{FaceDefId, PermanentType, StaticRestriction, StaticZones};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ProhibitedAct;

use super::EngineFault;
use super::evaluator::{PredicateInput, predicate_holds};
use super::query::RulesQuery;
use super::turn::LiveStaticRestriction;
use crate::state::{CopyState, ObjectReference, ObjectState, ZoneChangeBatch};

/// The permanent that is about to enter.
#[derive(Clone, Copy)]
pub(super) enum Entrant<'a> {
    /// A move of an object to the battlefield.
    Move {
        object: ObjectId,
        copy: Option<&'a CopyState>,
        face: Option<FaceDefId>,
    },
    /// A planned new object: a token or a conjured card.
    Created(&'a ObjectState),
    /// The permanent that two exiled cards become when they leave exile.
    Melded {
        retirement: &'a ZoneChangeBatch,
        planned: &'a ObjectState,
    },
}

#[cfg(test)]
#[path = "entry_restriction_opponent_tests.rs"]
pub(super) mod opponent_tests;
#[cfg(test)]
#[path = "entry_restriction_root_maze_tests.rs"]
pub(super) mod root_maze_tests;

impl RulesQuery<'_> {
    pub(super) fn lands_can_enter_battlefield(&self) -> Result<bool, EngineFault> {
        Ok(!self.has_live_static_restriction(&StaticRestriction::LandsCantEnterBattlefield)?)
    }

    pub(super) fn battlefield_entry_prohibited(
        &self,
        object: ObjectId,
        controller: PlayerId,
        entering_copy: Option<&CopyState>,
        face: Option<FaceDefId>,
    ) -> Result<bool, EngineFault> {
        if self.entry_from_zone_prohibited(object)? {
            return Ok(true);
        }
        if self.lands_can_enter_battlefield()? {
            return Ok(false);
        }
        let Some(land) = self
            .pack
            .catalog()
            .registries
            .card_types
            .id_for(PermanentType::Land.oracle_name())
        else {
            return Ok(false);
        };
        Ok(self
            .prospective_permanent_types(object, controller, entering_copy, face)?
            .card_types
            .contains(&land))
    }

    /// "Creature cards in graveyards can't enter the battlefield." The rule
    /// describes the card where it is, so the card is read and not the
    /// permanent that it would become (rule 101.2). The live rules are read
    /// once, and only a rule of the card's zone reads the card.
    fn entry_from_zone_prohibited(&self, object: ObjectId) -> Result<bool, EngineFault> {
        let Some(zone) = self
            .object(object)
            .and_then(|card| crate::state::static_zone_of(self.magic_state(), card))
        else {
            return Ok(false);
        };
        let bit = [
            (StaticZones::GRAVEYARD, ProhibitedAct::FROM_GRAVEYARD),
            (StaticZones::LIBRARY, ProhibitedAct::FROM_LIBRARY),
            (StaticZones::EXILE, ProhibitedAct::FROM_EXILE),
            (StaticZones::HAND, ProhibitedAct::FROM_HAND),
        ]
        .into_iter()
        .find_map(|(named, bit)| (named == zone).then_some(bit));
        let Some(bit) = bit else {
            return Ok(false);
        };
        for live in self.live_static_restrictions()?.iter() {
            let StaticRestriction::Prohibition {
                act: ProhibitedAct::EnterBattlefieldFrom(zones),
                predicate,
                ..
            } = &live.restriction
            else {
                continue;
            };
            if zones & bit != 0
                && (predicate.is_none() || self.entrant_is_described(live, object)?)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) fn permanent_types_enter_tapped(
        &self,
        object: ObjectId,
        controller: PlayerId,
        entering_copy: Option<&CopyState>,
    ) -> Result<bool, EngineFault> {
        self.permanent_types_enter_tapped_selected_face(object, controller, entering_copy, None)
    }

    pub(super) fn permanent_types_enter_tapped_selected_face(
        &self,
        object: ObjectId,
        controller: PlayerId,
        entering_copy: Option<&CopyState>,
        selected_face: Option<vizier_content_magic::FaceDefId>,
    ) -> Result<bool, EngineFault> {
        self.enters_tapped_by_rule(
            controller,
            Entrant::Move {
                object,
                copy: entering_copy,
                face: selected_face,
            },
        )
    }

    /// Whether a live rule makes this entering permanent enter tapped (rules
    /// 614.1d and 614.12). The rules are read once, and the permanent is
    /// previewed once for all of them.
    pub(super) fn enters_tapped_by_rule(
        &self,
        controller: PlayerId,
        entrant: Entrant<'_>,
    ) -> Result<bool, EngineFault> {
        let restrictions = self.live_static_restrictions()?;
        let mut asked = Vec::new();
        for live in restrictions.iter() {
            if live.restriction == StaticRestriction::PermanentsEnterTapped {
                return Ok(true);
            }
            if let StaticRestriction::Prohibition {
                act:
                    act @ (ProhibitedAct::EntersUntapped
                    | ProhibitedAct::EntersUntappedUnderOpponent
                    | ProhibitedAct::EntersUntappedUnderController),
                predicate,
                ..
            } = &live.restriction
            {
                if *act == ProhibitedAct::EntersUntappedUnderOpponent
                    && !self.opponent_of_rule(live.fixed_player, live.source, controller)?
                {
                    continue;
                }
                if *act == ProhibitedAct::EntersUntappedUnderController
                    && self.rule_player(live.fixed_player, live.source)? != Some(controller)
                {
                    continue;
                }
                if predicate.is_none() {
                    return Ok(true);
                }
                asked.push(live);
                continue;
            }
            let opponents_only = match live.restriction {
                StaticRestriction::OpponentsPermanentTypesEnterTapped { .. } => true,
                StaticRestriction::PermanentTypesEnterTapped { .. } => false,
                _ => continue,
            };
            if opponents_only
                && !self.opponent_of_rule(live.fixed_player, live.source, controller)?
            {
                continue;
            }
            asked.push(live);
        }
        if asked.is_empty() {
            return Ok(false);
        }
        self.with_entrant(controller, entrant, |preview, id| {
            for live in &asked {
                if preview.entrant_is_described(live, id)? {
                    return Ok(true);
                }
            }
            Ok(false)
        })
    }

    /// Whether the permanents that one entry rule names hold the entrant.
    fn entrant_is_described(
        &self,
        live: &LiveStaticRestriction,
        entrant: ObjectId,
    ) -> Result<bool, EngineFault> {
        let type_registry = &self.pack.catalog().registries.card_types;
        if let StaticRestriction::PermanentTypesEnterTapped { permanent_types }
        | StaticRestriction::OpponentsPermanentTypesEnterTapped { permanent_types } =
            &live.restriction
        {
            let type_line = self
                .current_characteristics(entrant)
                .map_err(|_| EngineFault::Characteristics)?
                .type_line;
            return Ok(permanent_types.iter().any(|permanent_type| {
                type_registry
                    .id_for(permanent_type.oracle_name())
                    .is_some_and(|id| type_line.card_types.contains(&id))
            }));
        }
        let StaticRestriction::Prohibition {
            predicate: Some(predicate),
            words,
            ..
        } = &live.restriction
        else {
            return Err(EngineFault::AbilityDefinition);
        };
        let source = ObjectReference::Live(live.source);
        let mut inputs = words
            .iter()
            .map(|word| PredicateInput::SubtypeName(word))
            .collect::<Vec<_>>();
        inputs.push(PredicateInput::Object(&source));
        predicate_holds(
            self,
            &ObjectReference::Live(entrant),
            predicate,
            &inputs,
            &[],
        )
        .map_err(|_| EngineFault::Characteristics)
    }

    /// The player that a rule means by "you": the player that a resolution
    /// fixed, or else the controller of the rule's source.
    fn rule_player(
        &self,
        fixed: Option<PlayerId>,
        source: ObjectId,
    ) -> Result<Option<PlayerId>, EngineFault> {
        match fixed {
            Some(you) => Ok(Some(you)),
            None => self
                .current_controller(source)
                .map_err(|_| EngineFault::Characteristics),
        }
    }

    /// Whether `player` is an opponent of the player that a rule means by
    /// "you".
    fn opponent_of_rule(
        &self,
        fixed: Option<PlayerId>,
        source: ObjectId,
        player: PlayerId,
    ) -> Result<bool, EngineFault> {
        Ok(self
            .rule_player(fixed, source)?
            .is_some_and(|you| you != player))
    }
}
