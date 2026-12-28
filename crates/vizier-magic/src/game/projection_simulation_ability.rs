//! Viewer-scoped fixed-ability semantics. Presentation text and opaque live
//! object/decision IDs are never used as the public semantic contract.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeMap;

use vizier_core::{ObjectId, PlayerId};

use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::{
    AnalysisHandle, MagicEngine, MagicView, SimulationError, SimulationSourceRef,
    SimulationStackEntry, SimulationStackKind, SimulationStackTarget, SimulationTarget,
    SimulationTargetChoice, ViewerProjection, VisibleStackObjectKind, VisibleTarget,
};

impl MagicEngine {
    pub(super) fn simulation_ability_roles(
        &self,
        viewer: PlayerId,
        view: &MagicView,
        projection: &ViewerProjection,
    ) -> BTreeMap<ObjectId, Vec<(usize, u8)>> {
        let mut roles: BTreeMap<ObjectId, Vec<(usize, u8)>> = BTreeMap::new();
        for (index, stack) in view.stack.iter().enumerate() {
            if let Some(source) = stack.source.and_then(|handle| projection.resolve(handle)) {
                roles.entry(source).or_default().push((index, 0));
            }
            for target in &stack.targets {
                if let VisibleTarget::Handle(handle) = target
                    && let Some(object) = projection.resolve(*handle)
                {
                    roles.entry(object).or_default().push((index, 1));
                }
            }
        }
        // A recipient's own visible target request establishes access to their
        // activation subject; another player's private continuation is ignored.
        if view
            .decision
            .as_ref()
            .is_some_and(|choice| choice.authority == viewer)
            && let Some(cursor) = &self.in_flight
            && let InFlightSubject::ActivatedAbility(activation) = cursor.subject
        {
            roles
                .entry(activation.source)
                .or_default()
                .push((view.stack.len(), 2));
        }
        roles
    }

    pub(super) fn simulation_target_choice(
        &self,
        viewer: PlayerId,
        view: &MagicView,
        projection: &ViewerProjection,
        bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    ) -> Result<Option<SimulationTargetChoice>, SimulationError> {
        let Some(choice) = &view.decision else {
            return Ok(None);
        };
        if choice.authority != viewer || choice.subject != viewer || !choice.cancelable {
            return Err(SimulationError::UnsupportedTiming);
        }
        let cursor = self
            .in_flight
            .as_ref()
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let announcement = match cursor.subject {
            InFlightSubject::Cast(source) | InFlightSubject::CastBack(source) => {
                crate::SimulationAnnouncement::Spell {
                    card: bound(bindings, source)?,
                }
            }
            InFlightSubject::ActivatedAbility(activation) => {
                crate::SimulationAnnouncement::ActivatedAbility {
                    source: bound(bindings, activation.source)?,
                    ability_ordinal: activation.ability_ordinal,
                }
            }
            InFlightSubject::PlayLand(_)
            | InFlightSubject::ResolutionAbility(_)
            | InFlightSubject::ResolutionSpell(_)
            | InFlightSubject::ReturnEntry(_)
            | InFlightSubject::SpecialAction(_)
            | InFlightSubject::TurnUntap(_)
            | InFlightSubject::CombatDamage
            | InFlightSubject::CombatDamageAssignment
            | InFlightSubject::CombatDeclaration
            | InFlightSubject::TurnBoundary
            | InFlightSubject::TriggerPlacement(_)
            | InFlightSubject::OpeningHand => return Err(SimulationError::UnsupportedTiming),
        };
        if !matches!(cursor.stage, InFlightStage::Targets { .. }) {
            return Err(SimulationError::UnsupportedTiming);
        }
        let [group] = choice.groups.as_slice() else {
            return Err(SimulationError::UnsupportedTiming);
        };
        if group.minimum != 1 || group.maximum != 1 || group.ordered || group.allow_repeated {
            return Err(SimulationError::UnsupportedTiming);
        }
        let mut candidates = group
            .candidates
            .iter()
            .map(|target| live_target(target, projection, bindings))
            .collect::<Result<Vec<_>, _>>()?;
        candidates.sort();
        candidates.dedup();
        Ok(Some(SimulationTargetChoice {
            player: viewer,
            announcement,
            candidates,
        }))
    }

    pub(super) fn simulation_fixed_stack(
        &self,
        view: &MagicView,
        projection: &ViewerProjection,
        bindings: &mut BTreeMap<AnalysisHandle, ObjectId>,
        past: &BTreeMap<ObjectId, crate::SimulationPastHandle>,
    ) -> Result<Vec<SimulationStackEntry>, SimulationError> {
        view.stack
            .iter()
            .map(|card| {
                if card.face_down || !card.variables.is_empty() {
                    return Err(SimulationError::IncompleteKnowledge);
                }
                let object = projection
                    .resolve(card.handle)
                    .ok_or(SimulationError::IncompleteKnowledge)?;
                let kind = match card.object_kind {
                    Some(VisibleStackObjectKind::Spell) => {
                        let Some(crate::state::ObjectRole::Spell(spell)) =
                            self.rules_query().object(object).map(|state| &state.role)
                        else {
                            return Err(SimulationError::IncompleteKnowledge);
                        };
                        SimulationStackKind::Spell {
                            card: bound(bindings, object)?,
                            targets: simulation_announced_targets(&spell.choices, bindings, past)?,
                        }
                    }
                    Some(VisibleStackObjectKind::ActivatedAbility) => {
                        let definition = card
                            .source_definition
                            .ok_or(SimulationError::IncompleteKnowledge)?;
                        let Some(crate::state::ObjectRole::StackAbility(announced)) =
                            self.rules_query().object(object).map(|object| &object.role)
                        else {
                            return Err(SimulationError::IncompleteKnowledge);
                        };
                        // Which ability is on the stack is a fact the
                        // announcement holds, so it is read rather than
                        // inferred from how many the card prints. This used
                        // to require the card to have exactly one ability,
                        // which is true of most of the Revised recipes and
                        // false of twenty-five cards in the Unlimited
                        // fixture alone -- Pestilence, Rock Hydra, Mana
                        // Vault, every dual land -- and a board holding one
                        // would not project at all.
                        //
                        // Matching by identity is also the exact test for
                        // whether the ordinal below means anything. An
                        // ordinal addresses an ability within its owner, and
                        // `abilities` is the source card's default face, so
                        // an ability found here is one that face owns. An
                        // ability the source does not own -- one an effect
                        // granted it from elsewhere -- has an ordinal that
                        // would name a different ability to whoever reads
                        // it, and there is no honest answer but to say the
                        // profile is unsupported.
                        let abilities = self.pack.abilities(definition);
                        let ability = abilities
                            .iter()
                            .find(|ability| ability.id == announced.definition)
                            .ok_or(SimulationError::UnsupportedProfile)?;
                        let source = match announced.source {
                            crate::state::ObjectReference::Live(source)
                                if card.source.is_some() =>
                            {
                                SimulationSourceRef::Present(bound(bindings, source)?)
                            }
                            crate::state::ObjectReference::LastKnown(id) => {
                                let object = self
                                    .rules_query()
                                    .last_known(id)
                                    .ok_or(SimulationError::IncompleteKnowledge)?
                                    .object
                                    .id;
                                SimulationSourceRef::Departed(
                                    *past
                                        .get(&object)
                                        .ok_or(SimulationError::IncompleteKnowledge)?,
                                )
                            }
                            crate::state::ObjectReference::Live(_) => {
                                return Err(SimulationError::IncompleteKnowledge);
                            }
                        };
                        SimulationStackKind::ActivatedAbility {
                            source,
                            ability_ordinal: ability.ordinal,
                            targets: simulation_announced_targets(
                                &announced.choices,
                                bindings,
                                past,
                            )?,
                        }
                    }
                    Some(
                        VisibleStackObjectKind::TriggeredAbility
                        | VisibleStackObjectKind::ReflexiveTriggeredAbility,
                    )
                    | None => return Err(SimulationError::UnsupportedProfile),
                };
                let handle = match bound(bindings, object) {
                    Ok(handle) => handle,
                    Err(_) => super::simulation::bind(bindings, object),
                };
                Ok(SimulationStackEntry {
                    handle,
                    controller: card.controller,
                    kind,
                })
            })
            .collect()
    }
}

fn live_target(
    target: &VisibleTarget,
    projection: &ViewerProjection,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<SimulationTarget, SimulationError> {
    match target {
        VisibleTarget::Player(player) => Ok(SimulationTarget::Player(*player)),
        VisibleTarget::Handle(handle) => Ok(SimulationTarget::Card(bound(
            bindings,
            projection
                .resolve(*handle)
                .ok_or(SimulationError::IncompleteKnowledge)?,
        )?)),
        VisibleTarget::Team(_) => Err(SimulationError::UnsupportedProfile),
    }
}

fn bound(
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    object: ObjectId,
) -> Result<AnalysisHandle, SimulationError> {
    bindings
        .iter()
        .find_map(|(handle, bound)| (*bound == object).then_some(*handle))
        .ok_or(SimulationError::IncompleteKnowledge)
}

/// Publicly announced or recipient-owned choices only. The caller owns the
/// visibility check before invoking this typed lowering.
pub(super) fn simulation_announced_targets(
    choices: &crate::state::StackChoices,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    past: &BTreeMap<ObjectId, crate::SimulationPastHandle>,
) -> Result<Vec<SimulationStackTarget>, SimulationError> {
    let mut permitted = crate::state::StackChoices::default();
    permitted.target_groups.clone_from(&choices.target_groups);
    if *choices != permitted || choices.targets().count() > crate::MAX_SIMULATION_TARGETS {
        return Err(SimulationError::UnsupportedProfile);
    }
    choices
        .targets()
        .map(|target| match target {
            crate::state::TargetRef::Player(player) => Ok(SimulationStackTarget::Player(*player)),
            crate::state::TargetRef::Object(object) => match bound(bindings, *object) {
                Ok(card) => Ok(SimulationStackTarget::PresentCard(card)),
                Err(_) => Ok(SimulationStackTarget::DepartedCard(
                    *past
                        .get(object)
                        .ok_or(SimulationError::IncompleteKnowledge)?,
                )),
            },
            crate::state::TargetRef::Team(_) => Err(SimulationError::UnsupportedProfile),
        })
        .collect()
}
