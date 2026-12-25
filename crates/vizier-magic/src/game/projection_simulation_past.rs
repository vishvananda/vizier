//! Canonical permitted past incarnations referenced by public abilities. The
//! lookup keys stay here; output identities depend only on public facts/roles.

use std::collections::BTreeMap;

use vizier_core::{ObjectId, PlayerId};

use crate::state::{ObjectReference, ObjectRole, TargetRef};
use crate::{
    AnalysisIdentity, AnalysisPermanentFacts, MagicEngine, MagicView, SimulationError,
    SimulationPastHandle, SimulationPastPermanent, ViewerProjection,
};

pub(super) struct SimulationPastProjection {
    pub spells: Vec<crate::SimulationPastSpell>,
    pub permanents: Vec<SimulationPastPermanent>,
    pub handles: BTreeMap<ObjectId, SimulationPastHandle>,
}

impl MagicEngine {
    pub(super) fn simulation_past_permanents(
        &self,
        viewer: PlayerId,
        view: &MagicView,
        projection: &ViewerProjection,
    ) -> Result<SimulationPastProjection, SimulationError> {
        let mut needed: BTreeMap<ObjectId, (crate::state::LastKnownId, Vec<(usize, u8)>)> =
            BTreeMap::new();
        for (index, entry) in view.stack.iter().enumerate() {
            let object = projection
                .resolve(entry.handle)
                .ok_or(SimulationError::IncompleteKnowledge)?;
            let Some(ObjectRole::StackAbility(ability)) =
                self.rules_query().object(object).map(|object| &object.role)
            else {
                continue;
            };
            if let ObjectReference::LastKnown(id) = ability.source {
                let known = self
                    .rules_query()
                    .last_known(id)
                    .ok_or(SimulationError::IncompleteKnowledge)?;
                // A plane that was planeswalked away from was no permanent,
                // so it has no permanent facts to state.
                if matches!(known.object.role, ObjectRole::ZoneCard) {
                    continue;
                }
                needed
                    .entry(known.object.id)
                    .or_insert_with(|| (id, Vec::new()))
                    .1
                    .push((index, 0));
            }
            for target in ability.choices.targets() {
                if let TargetRef::Object(object) = target
                    && self.rules_query().object(*object).is_none()
                {
                    let id = self
                        .state
                        .last_known
                        .latest_for(*object)
                        .ok_or(SimulationError::IncompleteKnowledge)?;
                    needed
                        .entry(*object)
                        .or_insert_with(|| (id, Vec::new()))
                        .1
                        .push((index, 1));
                }
            }
        }
        if needed.len() > crate::MAX_SIMULATION_PAST_PERMANENTS {
            return Err(SimulationError::InvalidObservation);
        }
        let mut rows = needed
            .into_iter()
            .map(|(object, (id, roles))| {
                let (facts, ready) = self.simulation_past_facts(viewer, id)?;
                Ok((facts, ready, roles, object))
            })
            .collect::<Result<Vec<_>, SimulationError>>()?;
        rows.sort_by(|left, right| (&left.0, left.1, &left.2).cmp(&(&right.0, right.1, &right.2)));
        let mut handles = BTreeMap::new();
        let permanents = rows
            .into_iter()
            .enumerate()
            .map(|(index, (facts, controlled_since_turn_start, _, object))| {
                let handle =
                    SimulationPastHandle(u64::try_from(index).expect("bounded past count") + 1);
                handles.insert(object, handle);
                SimulationPastPermanent {
                    handle,
                    facts,
                    controlled_since_turn_start,
                }
            })
            .collect();
        Ok(SimulationPastProjection {
            spells: Vec::new(),
            permanents,
            handles,
        })
    }

    pub(super) fn simulation_past_facts(
        &self,
        viewer: PlayerId,
        id: crate::state::LastKnownId,
    ) -> Result<(AnalysisPermanentFacts, bool), SimulationError> {
        let reference = ObjectReference::LastKnown(id);
        let mut projection = ViewerProjection::new(viewer, 1);
        // This shared visibility owner checks public/recipient LKI scope and
        // refuses face-down identity before any facts enter the observation.
        let source = self
            .stack_ability_source(viewer, &reference, &mut projection)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let ObjectRole::Permanent(permanent) = &source.state.role else {
            return Err(SimulationError::UnsupportedTiming);
        };
        let identity = source
            .state
            .representation
            .card_like()
            .and_then(crate::state::CardLikeRepresentation::card_definition)
            .map(AnalysisIdentity::Card)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let owner = self
            .rules_query()
            .reference_owner(&reference)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let mut counters = source
            .state
            .counters
            .iter()
            .map(|(kind, count)| (*kind, count.get()))
            .collect::<Vec<_>>();
        counters.sort();
        let mut colors = super::colors(source.characteristics.colors);
        colors.sort();
        let facts = AnalysisPermanentFacts {
            identity,
            owner,
            controller: source
                .characteristics
                .controller
                .unwrap_or(permanent.base_controller),
            tapped: permanent.tapped,
            phased_out: permanent.phased_out,
            face_down: false,
            damage: permanent.damage.marked.get(),
            power: source.characteristics.power.map(crate::state::GameInt::get),
            toughness: source
                .characteristics
                .toughness
                .map(crate::state::GameInt::get),
            counters,
            colors,
        };
        Ok((
            facts,
            permanent.controlled_since <= self.active_flow().turn.started_at,
        ))
    }
}
