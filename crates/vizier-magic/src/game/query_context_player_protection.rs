//! Whether a player has protection from a source (rules 702.16b, 702.16c,
//! 702.16e and 702.16k). Targeting, Auras on players and damage ask here.
//!
//! Work: one pass over the abilities of the battlefield permanents.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{PlayerProtectionQuality, StaticRestriction};
use vizier_core::{ObjectId, PlayerId};

use super::RulesQuery;
use crate::game::EngineFault;
use crate::game::evaluator::RuntimeQueries as _;
use crate::state::{ObjectQuality, ObjectReference, ObjectRole, ZoneKind};

impl RulesQuery<'_> {
    /// `controller` is the controller of a spell or ability that targets.
    /// Without it the source answers, by its owner if it has no controller.
    pub(in crate::game) fn player_protected_from(
        &self,
        player: PlayerId,
        source: &ObjectReference,
        controller: Option<PlayerId>,
    ) -> Result<bool, EngineFault> {
        if crate::game::rule_query_effect::player_has_rule(
            *self,
            player,
            crate::game::rule_query_effect::PLAYER_PROTECTION_FROM_EVERYTHING,
        ) {
            return Ok(true);
        }
        let battlefield = self.location(ZoneKind::Battlefield, None);
        for bearer in self.battlefield_ability_sources(battlefield) {
            if self.bearer_protects(*bearer, player, source, controller)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn bearer_protects(
        &self,
        bearer: ObjectId,
        player: PlayerId,
        source: &ObjectReference,
        controller: Option<PlayerId>,
    ) -> Result<bool, EngineFault> {
        let present = self.object(bearer).is_some_and(|object| {
            matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        });
        if !present {
            return Ok(false);
        }
        let characteristics = self
            .current_characteristics_shared(bearer)
            .map_err(|_| EngineFault::Characteristics)?;
        if characteristics.controller != Some(player) {
            return Ok(false);
        }
        for ability in characteristics
            .abilities
            .iter()
            .filter_map(|ability| self.pack.catalog().ability(*ability))
        {
            for (_, restriction) in self.pack.ability_static_restrictions(ability) {
                if let StaticRestriction::ControllerHasProtection(quality) = restriction
                    && self.static_guard_holds(bearer, ability.programs.condition)?
                    && self.has_protected_quality(quality, bearer, player, source, controller)?
                {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn has_protected_quality(
        &self,
        protection: &PlayerProtectionQuality,
        bearer: ObjectId,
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
                    Some(bearer),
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
