use vizier_core::ObjectId;

use super::{
    DestroySelection, DestructionPlan, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    ObjectReference, ObjectRole, ProgramEffect, TargetRef,
};

pub(super) fn begin_payment(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    effects: &[ProgramEffect],
) -> Option<MagicOutcome> {
    if let Some(outcome) =
        super::super::destruction_payment::begin_for_effects(engine, meta, spell_object, effects)
    {
        return Some(outcome);
    }
    super::super::destruction_life_payment::begin_for_effects(engine, meta, spell_object, effects)
}

impl MagicEngine {
    pub(in crate::game) fn destruction_plan(
        &self,
        selection: DestroySelection,
        regeneration_allowed: bool,
    ) -> Result<DestructionPlan, EngineFault> {
        let mut combat = crate::game::regeneration::CombatProgress::new();
        crate::game::umbra_armor::plan_with_choices(
            self.rules_query(),
            self.destroyed_objects(selection)?,
            regeneration_allowed,
            &mut combat,
            &[],
        )
        .map_err(|error| match error {
            super::super::umbra_armor::PlanError::Fault(fault) => fault,
            super::super::umbra_armor::PlanError::Choice { .. } => EngineFault::DecisionRouting,
        })
    }

    pub(in crate::game) fn destroyed_objects(
        &self,
        selection: DestroySelection,
    ) -> Result<Vec<ObjectId>, EngineFault> {
        let objects = match selection {
            DestroySelection::Target(TargetRef::Object(target)) => self
                .rules_query()
                .object(target)
                .is_some_and(|value| matches!(&value.role, ObjectRole::Permanent(permanent) if !permanent.phased_out))
                .then_some(target)
                .into_iter()
                .collect(),
            DestroySelection::Target(_) => return Err(EngineFault::UnsupportedTeamTarget),
            DestroySelection::Objects(objects) => objects
                .into_iter()
                .filter_map(|object| match object {
                    ObjectReference::Live(object)
                        if self.rules_query().object(object).is_some_and(|value| {
                            matches!(&value.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
                        }) =>
                    {
                        Some(object)
                    }
                    ObjectReference::Live(_) | ObjectReference::LastKnown(_) => None,
                })
                .collect(),
        };
        Ok(objects)
    }
}
