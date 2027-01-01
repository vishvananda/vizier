use vizier_content_magic::{
    ResolutionSacrificeChooser, ResolutionSacrificeDefinition, ResolutionSacrificeOutcome,
};
use vizier_core::{ObjectId, PlayerId};

use super::command::faulted;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{ObjectReference, ObjectRole, StackAbilityState, TypedValue, ZoneKind};

impl super::query::RulesQuery<'_> {
    pub(super) fn current_sacrifice_opponent_choice(
        &self,
        object: ObjectId,
        ability: &StackAbilityState,
    ) -> Option<(PlayerId, Vec<PlayerId>)> {
        let definition = self.pack.catalog().ability(ability.definition)?;
        let sacrifice = definition.resolution_sacrifice.as_ref()?;
        super::resolution_sacrifice_prefix::choice_ready(*self, object, definition).then_some(())?;
        if sacrifice.chooser != ResolutionSacrificeChooser::OpponentChosenByAbilityController
            || self
                .resolution_sacrifice_candidates(ability, sacrifice)?
                .is_empty()
        {
            return None;
        }
        let candidates = self.resolution_opponents(ability.controller);
        (!candidates.is_empty()).then_some((ability.controller, candidates))
    }

    pub(super) fn resolution_sacrifice_candidates(
        &self,
        ability: &crate::state::StackAbilityState,
        sacrifice: &ResolutionSacrificeDefinition,
    ) -> Option<Vec<ObjectId>> {
        if sacrifice.unless_opponent_counters.is_some_and(|condition| {
            crate::state::opponent_counter_condition::holds(
                self.active_game(),
                ability.controller,
                condition,
            )
        }) {
            return Some(Vec::new());
        }
        if self.reference_object(&ability.source).is_none()
            && !self.is_retired_resolving_ability(ability)
        {
            return None;
        }
        let controller =
            super::triggers::resolution_trigger_player(*self, ability, sacrifice.controller)?;
        self.player(controller)?;
        let battlefield = self.location(ZoneKind::Battlefield, None);
        // The controller of a departed host chooses among all they control.
        // An exclusion already compares each candidate with the captured
        // host. Requiring equality as well would empty the whole pool.
        let requires_attached_object = !sacrifice.source_only
            && !matches!(
                &sacrifice.predicate,
                vizier_content_magic::TargetPredicate::PermanentTypesOtherThanAttachedObject(_)
            )
            && sacrifice.controller != vizier_content_magic::TriggerPlayer::SubjectController
            && self.resolution_sacrifice_is_bound_to_attached_object(ability);
        let predicate = super::text_words::ability_predicate(
            *self,
            &ability.source,
            ability.definition,
            &sacrifice.predicate,
        );
        let mut candidates = self
            .rules_objects_in(battlefield)
            .filter(|object| self.controller(*object) == Some(controller))
            .filter(|object| super::forbidden_change::can_sacrifice(*self, *object))
            .filter(|object| {
                (!sacrifice.exclude_source || ability.source != ObjectReference::Live(*object))
                    && (!sacrifice.source_only || ability.source == ObjectReference::Live(*object))
            })
            .filter(|object| {
                !requires_attached_object
                    || is_bound_attached_sacrifice_candidate(&ability.captured, *object)
            })
            .filter(|object| {
                super::resolution_sacrifice_attached::candidate_matches(
                    *self, ability, &predicate, *object,
                )
            })
            .collect::<Vec<_>>();
        candidates.sort_unstable();
        Some(candidates)
    }

    fn resolution_sacrifice_is_bound_to_attached_object(
        &self,
        ability: &crate::state::StackAbilityState,
    ) -> bool {
        self.pack
            .catalog()
            .ability(ability.definition)
            .and_then(|definition| definition.trigger.as_ref())
            .is_some_and(|trigger| {
                trigger.subject == vizier_content_magic::TriggerSubject::AttachedObject
            })
    }

    pub(super) fn current_resolution_sacrifice_candidates(
        &self,
        stack_object: ObjectId,
        decision_player: PlayerId,
    ) -> Option<Vec<ObjectId>> {
        let ability = self.object(stack_object).and_then(|object| {
            let ObjectRole::StackAbility(ability) = &object.role else {
                return None;
            };
            Some(ability)
        })?;
        let definition = self.pack.catalog().ability(ability.definition)?;
        let sacrifice = definition.resolution_sacrifice.as_ref()?;
        super::resolution_sacrifice_prefix::choice_ready(*self, stack_object, definition)
            .then_some(())?;
        let chooser = match sacrifice.chooser {
            vizier_content_magic::ResolutionSacrificeChooser::Controller => {
                super::triggers::resolution_trigger_player(*self, ability, sacrifice.controller)?
            }
            vizier_content_magic::ResolutionSacrificeChooser::OpponentChosenByAbilityController => {
                self.players_are_opponents(ability.controller, decision_player)
                    .then_some(decision_player)?
            }
        };
        (decision_player == chooser)
            .then(|| self.resolution_sacrifice_candidates(ability, sacrifice))?
    }

    pub(super) fn current_resolution_sacrifice_is_optional(&self, stack_object: ObjectId) -> bool {
        self.object(stack_object)
            .and_then(|object| match &object.role {
                ObjectRole::StackAbility(ability) => self
                    .pack
                    .catalog()
                    .ability(ability.definition)
                    .and_then(|definition| definition.resolution_sacrifice.as_ref()),
                _ => None,
            })
            .is_some_and(|sacrifice| sacrifice.minimum == 0)
    }

    pub(super) fn sacrifice_opponent_choice_candidates(
        &self,
        ability: &StackAbilityState,
    ) -> Result<Vec<ObjectId>, EngineFault> {
        let sacrifice = self
            .pack
            .catalog()
            .ability(ability.definition)
            .and_then(|definition| definition.resolution_sacrifice.as_ref())
            .ok_or(EngineFault::AbilityDefinition)?;
        self.resolution_sacrifice_candidates(ability, sacrifice)
            .ok_or(EngineFault::TriggerPlayer)
    }
}

fn is_bound_attached_sacrifice_candidate(captured: &[TypedValue], candidate: ObjectId) -> bool {
    matches!(
        captured.last(),
        Some(TypedValue::Object(ObjectReference::Live(object))) if *object == candidate
    )
}

impl MagicEngine {
    pub(super) fn begin_resolution_sacrifice(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        ability: &StackAbilityState,
        sacrifice: &ResolutionSacrificeDefinition,
    ) -> MagicOutcome {
        let Some(candidates) = self.resolution_sacrifice_candidates(ability, sacrifice) else {
            return faulted(EngineFault::TriggerPlayer);
        };
        let catalog = self.pack.catalog();
        if let Some(cost) = catalog.ability(ability.definition).and_then(|definition| {
            vizier_content_magic::source_sacrifice_mill_cost(catalog, definition)
        }) && self
            .objects_in(self.location(ZoneKind::Library, Some(ability.controller)))
            .len()
            < usize::from(cost)
        {
            // CR 701.17b and 118.12a. Milling part of this optional cost is
            // illegal. Resolve the sacrifice consequence without a choice.
            if let [source] = candidates.as_slice() {
                return self.finish_sacrifice_choice(meta, object, Some(*source));
            }
            return self.resolve_stack_ability_sacrifice_outcome(
                meta,
                object,
                ResolutionSacrificeOutcome::Sacrificed,
                None,
            );
        }
        if candidates.is_empty() {
            return self.resolve_stack_ability_sacrifice_outcome(
                meta,
                object,
                ResolutionSacrificeOutcome::Unavailable,
                None,
            );
        }
        match sacrifice.chooser {
            ResolutionSacrificeChooser::Controller => {
                let Some(player) = super::triggers::resolution_trigger_player(
                    self.rules_query(),
                    ability,
                    sacrifice.controller,
                ) else {
                    return faulted(EngineFault::TriggerPlayer);
                };
                self.suspend_resolution_for_object_choice(meta, object, player, candidates)
            }
            ResolutionSacrificeChooser::OpponentChosenByAbilityController => {
                let opponents = self.rules_query().resolution_opponents(ability.controller);
                match opponents.as_slice() {
                    [] => faulted(EngineFault::TriggerPlayer),
                    [opponent] => self
                        .suspend_resolution_for_object_choice(meta, object, *opponent, candidates),
                    _ => self.suspend_resolution_for_player_choice(
                        meta,
                        object,
                        ability.controller,
                        &opponents,
                    ),
                }
            }
        }
    }
}
