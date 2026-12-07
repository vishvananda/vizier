use super::{
    EngineFault, MagicEngine, ObjectId, PendingTargetGroup, PlayerId, StackChoices, Target,
    ZoneKind,
};
use crate::game::in_flight::InFlightSubject;

impl MagicEngine {
    pub(in crate::game) fn flagbearer_target_selection_is_legal(
        &self,
        subject: InFlightSubject,
        caster: PlayerId,
        chooser: PlayerId,
        groups: &[PendingTargetGroup],
        choices: &StackChoices,
    ) -> Result<bool, EngineFault> {
        if chooser != caster
            || !matches!(
                subject,
                InFlightSubject::Cast(_)
                    | InFlightSubject::CastBack(_)
                    | InFlightSubject::ActivatedAbility(_)
            )
            || !self.has_opposing_flagbearer_choice_rule(caster)?
        {
            return Ok(true);
        }
        if !groups
            .iter()
            .filter(|group| group.maximum > 0)
            .flat_map(|group| &group.legal_targets)
            .filter_map(|target| match target {
                Target::Object(object) => Some(*object),
                Target::Player(_) => None,
            })
            .try_fold(false, |found, object| {
                if found {
                    return Ok(true);
                }
                self.object_is_flagbearer(object)
            })?
        {
            return Ok(true);
        }
        for group in &choices.target_groups {
            for target in &group.targets {
                if let crate::state::TargetRef::Object(object) = target
                    && self.object_is_flagbearer(*object)?
                {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn has_opposing_flagbearer_choice_rule(&self, caster: PlayerId) -> Result<bool, EngineFault> {
        Ok(self.live_static_restrictions()?.into_iter().any(|live| {
            live.restriction
                == vizier_content_magic::StaticRestriction::OpponentsMustChooseFlagbearer
                && self.controller(live.source).is_some_and(|controller| {
                    crate::game::query::players_are_opponents(&self.state, controller, caster)
                })
        }))
    }

    fn object_is_flagbearer(&self, object: ObjectId) -> Result<bool, EngineFault> {
        if !self
            .objects_in(self.location(ZoneKind::Battlefield, None))
            .contains(&object)
        {
            return Ok(false);
        }
        let Some(subtype) = self.pack.flagbearer_subtype() else {
            return Ok(false);
        };
        Ok(self
            .current_characteristics_shared(object)
            .map_err(|_| EngineFault::Characteristics)?
            .type_line
            .subtypes
            .contains(&subtype))
    }
}
