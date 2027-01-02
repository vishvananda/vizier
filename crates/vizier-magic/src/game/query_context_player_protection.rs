//! Whether a player has protection from a source (rules 702.16b, 702.16c,
//! 702.16e and 702.16k). Targeting, Auras on players and damage ask here.
//!
//! Work: one pass over the abilities of the battlefield permanents for each
//! player that is asked about; a damage batch keeps the result.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{PlayerProtectionQuality, StaticRestriction};
use vizier_core::{ObjectId, PlayerId};

use super::RulesQuery;
use crate::game::EngineFault;
use crate::game::evaluator::RuntimeQueries as _;
use crate::state::{ObjectQuality, ObjectReference, ObjectRole, ZoneKind};

/// The protection of one player, read once and then asked for each source.
pub(in crate::game) struct PlayerProtections<'a> {
    player: PlayerId,
    everything: bool,
    /// Each permanent that gives the player protection, and the quality.
    grants: Vec<(ObjectId, &'a PlayerProtectionQuality)>,
    /// The qualities that resolved spells and abilities give.
    lasting: Vec<PlayerProtectionQuality>,
}

impl<'a> RulesQuery<'a> {
    /// `controller` is the controller of a spell or ability that targets.
    /// Without it the source answers, by its owner if it has no controller.
    pub(in crate::game) fn player_protected_from(
        &self,
        player: PlayerId,
        source: &ObjectReference,
        controller: Option<PlayerId>,
    ) -> Result<bool, EngineFault> {
        self.protects_from(&self.player_protections(player)?, source, controller)
    }

    /// Work: one pass over the abilities of the battlefield permanents.
    pub(in crate::game) fn player_protections(
        &self,
        player: PlayerId,
    ) -> Result<PlayerProtections<'a>, EngineFault> {
        let mut protections = PlayerProtections {
            player,
            everything: crate::game::rule_query_effect::player_has_rule(
                *self,
                player,
                crate::game::rule_query_effect::PLAYER_PROTECTION_FROM_EVERYTHING,
            ),
            grants: Vec::new(),
            lasting: Vec::new(),
        };
        if protections.everything {
            return Ok(protections);
        }
        let battlefield = self.location(ZoneKind::Battlefield, None);
        for bearer in self.battlefield_ability_sources(battlefield) {
            self.read_bearer(*bearer, &mut protections)?;
        }
        protections.lasting = crate::game::player_rule_effect::protections(*self, player)?;
        Ok(protections)
    }

    /// Work: one test for each grant of the player until one matches.
    pub(in crate::game) fn protects_from(
        &self,
        protections: &PlayerProtections<'a>,
        source: &ObjectReference,
        controller: Option<PlayerId>,
    ) -> Result<bool, EngineFault> {
        if protections.everything {
            return Ok(true);
        }
        for (bearer, quality) in &protections.grants {
            let player = protections.player;
            if self.has_protected_quality(quality, Some(*bearer), player, source, controller)? {
                return Ok(true);
            }
        }
        for quality in &protections.lasting {
            let player = protections.player;
            if self.has_protected_quality(quality, None, player, source, controller)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn read_bearer(
        &self,
        bearer: ObjectId,
        protections: &mut PlayerProtections<'a>,
    ) -> Result<(), EngineFault> {
        let present = self.object(bearer).is_some_and(|object| {
            matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        });
        if !present {
            return Ok(());
        }
        let characteristics = self
            .current_characteristics_shared(bearer)
            .map_err(|_| EngineFault::Characteristics)?;
        if characteristics.controller != Some(protections.player) {
            return Ok(());
        }
        let pack: &'a crate::CardPack = self.pack;
        for ability in characteristics
            .abilities
            .iter()
            .filter_map(|ability| pack.catalog().ability(*ability))
        {
            for (_, restriction) in pack.ability_static_restrictions(ability) {
                if let StaticRestriction::ControllerHasProtection(quality) = restriction
                    && self.static_guard_holds(bearer, ability.programs.condition)?
                {
                    protections.grants.push((bearer, &**quality));
                }
            }
        }
        Ok(())
    }

    fn has_protected_quality(
        &self,
        protection: &PlayerProtectionQuality,
        bearer: Option<ObjectId>,
        player: PlayerId,
        source: &ObjectReference,
        controller: Option<PlayerId>,
    ) -> Result<bool, EngineFault> {
        match protection {
            PlayerProtectionQuality::Opponents => {
                let controller = match controller {
                    Some(controller) => controller,
                    None => self.controller_or_owner(source)?,
                };
                Ok(self.players_are_opponents(controller, player))
            }
            PlayerProtectionQuality::Objects { quality, operands } => {
                let colors = self.damage_source_colors(source)?;
                crate::game::protection::object_quality_holds(
                    *self,
                    source,
                    &ObjectQuality {
                        predicate: quality.clone(),
                        operands: operands.clone(),
                        you: None,
                    },
                    bearer,
                    colors,
                )
            }
        }
    }

    fn controller_or_owner(&self, source: &ObjectReference) -> Result<PlayerId, EngineFault> {
        let (source, _) = self.damage_source_reference(source)?;
        self.object_controller(&source)
            .or_else(|| self.object_owner(&source))
            .ok_or(EngineFault::Characteristics)
    }
}
