use vizier_content_magic::{FaceDefId, PermanentType, StaticRestriction, TypeLine};
use vizier_core::{ObjectId, PlayerId};

use super::{EngineFault, query::RulesQuery};
use crate::state::CopyState;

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
        self.permanent_types_enter_tapped_with_types(controller, || {
            self.prospective_permanent_types(object, controller, entering_copy, selected_face)
        })
    }

    pub(super) fn permanent_types_enter_tapped_with_types(
        &self,
        controller: PlayerId,
        types: impl Fn() -> Result<TypeLine, EngineFault>,
    ) -> Result<bool, EngineFault> {
        let restrictions = self.live_static_restrictions()?;
        let mut prospective = None;
        for live in restrictions {
            if live.restriction == StaticRestriction::PermanentsEnterTapped {
                return Ok(true);
            }
            let (permanent_types, opponents_only) = match live.restriction {
                StaticRestriction::OpponentsPermanentTypesEnterTapped { permanent_types } => {
                    (permanent_types, true)
                }
                StaticRestriction::PermanentTypesEnterTapped { permanent_types } => {
                    (permanent_types, false)
                }
                _ => continue,
            };
            if opponents_only {
                let Some(source_controller) = self
                    .current_controller(live.source)
                    .map_err(|_| EngineFault::Characteristics)?
                else {
                    continue;
                };
                if source_controller == controller {
                    continue;
                }
            }
            let line = if let Some(line) = &prospective {
                line
            } else {
                prospective.insert(types()?)
            };
            let type_registry = &self.pack.catalog().registries.card_types;
            if permanent_types.iter().any(|permanent_type| {
                type_registry
                    .id_for(permanent_type.oracle_name())
                    .is_some_and(|id| line.card_types.contains(&id))
            }) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
