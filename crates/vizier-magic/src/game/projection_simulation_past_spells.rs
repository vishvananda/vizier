//! Public reference closure for ordinary selected spell targets. Handles follow
//! public stack/target traversal, never arena allocation or private history.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::simulation_past::SimulationPastProjection;
use crate::state::{ObjectReference, ObjectRole, StackChoices, TargetRef};
use crate::{
    AnalysisHandle, MagicEngine, MagicView, SimulationError, SimulationPastHandle,
    SimulationPastPermanent, SimulationPastSpell, ViewerProjection,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::{ObjectId, PlayerId};

struct Closure<'a> {
    engine: &'a MagicEngine,
    viewer: PlayerId,
    bindings: &'a BTreeMap<AnalysisHandle, ObjectId>,
    handles: BTreeMap<ObjectId, SimulationPastHandle>,
    visiting: BTreeSet<ObjectId>,
    permanents: Vec<SimulationPastPermanent>,
    spells: Vec<SimulationPastSpell>,
}
impl MagicEngine {
    pub(super) fn simulation_past_objects(
        &self,
        viewer: PlayerId,
        view: &MagicView,
        projection: &ViewerProjection,
        bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    ) -> Result<SimulationPastProjection, SimulationError> {
        let mut closure = Closure {
            engine: self,
            viewer,
            bindings,
            handles: BTreeMap::new(),
            visiting: BTreeSet::new(),
            permanents: Vec::new(),
            spells: Vec::new(),
        };
        for entry in &view.stack {
            let object = projection
                .resolve(entry.handle)
                .ok_or(SimulationError::IncompleteKnowledge)?;
            let role = &self
                .rules_query()
                .object(object)
                .ok_or(SimulationError::IncompleteKnowledge)?
                .role;
            let choices = match role {
                ObjectRole::Spell(spell) => &spell.choices,
                ObjectRole::StackAbility(ability) => {
                    if let ObjectReference::LastKnown(id) = ability.source {
                        let object = self
                            .rules_query()
                            .last_known(id)
                            .ok_or(SimulationError::IncompleteKnowledge)?
                            .object
                            .id;
                        closure.visit(object)?;
                    }
                    &ability.choices
                }
                ObjectRole::ZoneCard
                | ObjectRole::Permanent(_)
                | ObjectRole::InherentAbility(_)
                | ObjectRole::Emblem { .. } => return Err(SimulationError::UnsupportedProfile),
            };
            closure.targets(choices)?;
        }
        closure.permanents.sort_by_key(|row| row.handle);
        closure.spells.sort_by_key(|row| row.handle);
        Ok(SimulationPastProjection {
            permanents: closure.permanents,
            spells: closure.spells,
            handles: closure.handles,
        })
    }
}
impl Closure<'_> {
    fn targets(&mut self, choices: &StackChoices) -> Result<(), SimulationError> {
        let mut supported = StackChoices::default();
        supported.target_groups.clone_from(&choices.target_groups);
        if *choices != supported || choices.targets().count() > crate::MAX_SIMULATION_TARGETS {
            return Err(SimulationError::UnsupportedProfile);
        }
        for target in choices.targets() {
            if let TargetRef::Object(object) = target
                && self.engine.rules_query().object(*object).is_none()
            {
                self.visit(*object)?;
            }
        }
        Ok(())
    }
    fn visit(&mut self, object: ObjectId) -> Result<(), SimulationError> {
        if self.visiting.contains(&object) {
            return Err(SimulationError::InvalidObservation);
        }
        if self.handles.contains_key(&object) {
            return Ok(());
        }
        if self.handles.len() >= crate::MAX_SIMULATION_PAST_OBJECTS {
            return Err(SimulationError::InvalidObservation);
        }
        let id = self
            .engine
            .state
            .last_known
            .latest_for(object)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let reference = ObjectReference::LastKnown(id);
        let mut projection = ViewerProjection::new(self.viewer, 1);
        // The production projection owner checks recipient/public LKI visibility
        // and face-down identity before any past role or targets are inspected.
        let source = self
            .engine
            .stack_ability_source(self.viewer, &reference, &mut projection)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let handle = SimulationPastHandle(
            u64::try_from(self.handles.len()).map_err(|_| SimulationError::InvalidObservation)? + 1,
        );
        self.handles.insert(object, handle);
        self.visiting.insert(object);
        match &source.state.role {
            ObjectRole::Permanent(_) => {
                let (facts, controlled_since_turn_start) =
                    self.engine.simulation_past_facts(self.viewer, id)?;
                self.permanents.push(SimulationPastPermanent {
                    handle,
                    facts,
                    controlled_since_turn_start,
                });
            }
            ObjectRole::Spell(spell) => {
                let definition = source
                    .state
                    .representation
                    .card_like()
                    .and_then(crate::state::CardLikeRepresentation::card_definition)
                    .ok_or(SimulationError::IncompleteKnowledge)?;
                let owner = self
                    .engine
                    .rules_query()
                    .reference_owner(&reference)
                    .ok_or(SimulationError::IncompleteKnowledge)?;
                let controller = spell.controller;
                let choices = spell.choices.clone();
                self.targets(&choices)?;
                let targets = super::simulation_ability::simulation_announced_targets(
                    &choices,
                    self.bindings,
                    &self.handles,
                )?;
                self.spells.push(SimulationPastSpell {
                    handle,
                    definition,
                    owner,
                    controller,
                    targets,
                });
            }
            ObjectRole::ZoneCard
            | ObjectRole::StackAbility(_)
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => return Err(SimulationError::UnsupportedProfile),
        }
        self.visiting.remove(&object);
        Ok(())
    }
}
