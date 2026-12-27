use vizier_content_magic::TextWordDomain;
use vizier_core::{ObjectId, PlayerId};

use super::command::{faulted, rejected};
use super::effect_creation::locked_affected_set;
use super::resolve::InstantResolutionEffects;
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingTextWordDecision,
};
use crate::state::{
    ContinuousEffect, ContinuousLayer, Duration, EffectId, EffectKind, EffectState, LayerPart,
    MagicEventKind, ObjectReference, ObjectRole, RulesSource, StackAbilityState,
    TextWordSubstitution, TypedValue,
};

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    spell: &crate::state::SpellState,
    effects: &[super::evaluator::ProgramEffect],
) -> Option<MagicOutcome> {
    let [
        super::evaluator::ProgramEffect::ChangeTextWords {
            target: crate::state::TargetRef::Object(target),
            domain,
            ..
        },
    ] = effects
    else {
        return None;
    };
    Some(engine.suspend_resolution_for_text_word_choice(
        meta,
        stack_object,
        spell.controller,
        *target,
        *domain,
    ))
}

pub(super) fn begin_ability(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    ability: &StackAbilityState,
    effects: &[super::evaluator::ProgramEffect],
) -> Option<MagicOutcome> {
    let Some(super::evaluator::ProgramEffect::ChangeTextWords {
        target: crate::state::TargetRef::Object(target),
        domain,
        ..
    }) = effects.first()
    else {
        return None;
    };
    Some(engine.suspend_resolution_for_text_word_choice_subject(
        meta,
        super::in_flight::InFlightSubject::ResolutionAbility(stack_object),
        ability.controller,
        *target,
        *domain,
    ))
}

impl MagicEngine {
    pub(super) fn current_text_word_choice(
        &self,
        stack_object: ObjectId,
    ) -> Option<(PlayerId, ObjectId, TextWordDomain)> {
        self.current_text_word_effect(stack_object)
            .map(|(player, target, domain, _)| (player, target, domain))
    }

    /// The same choice, and whether the change ends this turn.
    fn current_text_word_effect(
        &self,
        stack_object: ObjectId,
    ) -> Option<(PlayerId, ObjectId, TextWordDomain, bool)> {
        let role = self.state.objects().get(stack_object)?.role.clone();
        let ObjectRole::Spell(spell) = role else {
            if let ObjectRole::StackAbility(ability) = role {
                let (target, domain, ends) =
                    super::triggers::ability_text_word_choice(self, &ability)?;
                return Some((ability.controller, target, domain, ends));
            }
            return None;
        };
        let target = spell.choices.targets().find_map(|target| match target {
            crate::state::TargetRef::Object(object) => Some(*object),
            crate::state::TargetRef::Player(_) | crate::state::TargetRef::Team(_) => None,
        })?;
        let ability = self.spell_ability(stack_object)?;
        let (program, verification) = self.pack.verified_program(ability.programs.resolution?)?;
        let parameters = super::resolve::spell_program_inputs(
            program,
            ability,
            &spell.choices,
            spell.controller,
        )?;
        let queries = super::query::AbilityTargetQueries {
            observation: crate::game::query::TargetObservation::default(),
            query: self.rules_query(),
            ability: ability.id,
            groups: &ability.targets,
            choices: &spell.choices,
            source_controller: spell.controller,
            source: ObjectReference::Live(stack_object),
            variables: Some(&spell.choices.variables),
            settled: None,
        };
        let mut effects = super::evaluator::evaluate_verified(
            &queries,
            self.pack.ruleset(),
            program,
            verification,
            parameters,
        )
        .ok()?;
        super::text_words::program_effects(
            self,
            &ObjectReference::Live(stack_object),
            &mut effects,
        );
        match effects.as_slice() {
            [
                super::evaluator::ProgramEffect::ChangeTextWords {
                    target: crate::state::TargetRef::Object(effect_target),
                    domain,
                    until_end_of_turn,
                },
            ] if *effect_target == target => {
                Some((spell.controller, target, *domain, *until_end_of_turn))
            }
            _ => None,
        }
    }

    pub(super) fn suspend_resolution_for_text_word_choice(
        &mut self,
        meta: MagicCommandMeta,
        stack_object: ObjectId,
        decision_player: PlayerId,
        target: ObjectId,
        domain: TextWordDomain,
    ) -> MagicOutcome {
        self.suspend_resolution_for_text_word_choice_subject(
            meta,
            super::in_flight::InFlightSubject::ResolutionSpell(stack_object),
            decision_player,
            target,
            domain,
        )
    }

    pub(super) fn suspend_resolution_for_text_word_choice_subject(
        &mut self,
        meta: MagicCommandMeta,
        subject: super::in_flight::InFlightSubject,
        decision_player: PlayerId,
        target: ObjectId,
        domain: TextWordDomain,
    ) -> MagicOutcome {
        let in_flight =
            match super::in_flight::InFlightAction::for_resolution_text_word_choice_subject(
                &self.state,
                meta,
                subject,
                decision_player,
                target,
                domain,
            ) {
                Ok(value) => value,
                Err(error) => return faulted(error),
            };
        self.in_flight = Some(in_flight);
        MagicOutcome::SuspendedTextWord(
            self.pending_text_word()
                .expect("validated decision subject"),
        )
    }

    /// The word choice in flight. A case names a resolving ability by its
    /// source, so the decision names that source while it is live.
    pub(super) fn pending_text_word(&self) -> Option<PendingTextWordDecision> {
        let cursor = self.in_flight.as_ref()?;
        let super::in_flight::InFlightStage::TextWordChoice { target, domain } = cursor.stage
        else {
            return None;
        };
        let stack_object = cursor.subject.object();
        let source = match cursor.subject {
            super::in_flight::InFlightSubject::ResolutionAbility(object) => self
                .rules_query()
                .resolution_ability(object)
                .and_then(|ability| match &ability.source {
                    ObjectReference::Live(source) => Some(*source),
                    ObjectReference::LastKnown(_) => None,
                })
                .unwrap_or(stack_object),
            _ => stack_object,
        };
        Some(PendingTextWordDecision {
            id: cursor.decision,
            player: cursor.decision_player,
            authority: self.decision_authority(cursor.decision_player)?,
            source,
            target,
            domain,
            expected_revision: cursor.decision_revision,
        })
    }

    pub(super) fn resume_text_word_choice(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> MagicOutcome {
        let (decision_id, decision_revision, substitution) = match &command {
            MagicCommand::ChooseTextWordSubstitution {
                decision_id,
                decision_revision,
                substitution,
            } => (*decision_id, *decision_revision, *substitution),
            _ => return faulted(EngineFault::DecisionRouting),
        };
        let (key, _) = match self.stored_resume(meta, &command) {
            Ok(found) => found,
            Err(outcome) => return *outcome,
        };
        if let Err(code) = self.validate_meta(meta) {
            return rejected(code);
        }
        let Some(in_flight) = self.in_flight.as_ref() else {
            return rejected(CommandRejection::NoPendingDecision);
        };
        let super::in_flight::InFlightStage::TextWordChoice { target, domain } = in_flight.stage
        else {
            return rejected(CommandRejection::IllegalObjectDecision);
        };
        if !in_flight.matches_resume_meta(meta)
            || in_flight.decision_player != meta.player
            || in_flight.decision != decision_id
            || in_flight.decision_revision != decision_revision
            || in_flight.validate_fence_in(self).is_err()
            || !domain.admits(substitution.domain())
            || !substitution.has_distinct_words()
            || !self.state.objects().get(target).is_some_and(|object| {
                matches!(object.role, ObjectRole::Spell(_) | ObjectRole::Permanent(_))
            })
        {
            return rejected(CommandRejection::IllegalObjectDecision);
        }
        let stack_object = in_flight.subject.object();
        let subject = in_flight.subject;
        let suspended = self.in_flight.take();
        let outcome = match subject {
            super::in_flight::InFlightSubject::ResolutionAbility(_) => {
                super::triggers::finish_text_word_choice_ability(
                    self,
                    meta,
                    stack_object,
                    target,
                    substitution,
                )
            }
            super::in_flight::InFlightSubject::ResolutionSpell(_) => {
                let Some(ObjectRole::Spell(spell)) = self
                    .state
                    .objects()
                    .get(stack_object)
                    .map(|object| object.role.clone())
                else {
                    return faulted(EngineFault::StackObject);
                };
                let Ok(effect_ids) = self
                    .state
                    .effects()
                    .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
                else {
                    return faulted(EngineFault::EffectIdentity);
                };
                let Some((.., until_end_of_turn)) = self.current_text_word_effect(stack_object)
                else {
                    return faulted(EngineFault::InvalidResolutionEffect);
                };
                let mut effects = InstantResolutionEffects::default();
                effects
                    .mutations
                    .push(super::resolve::start_resolving(self, stack_object));
                effects.mutations.push(text_substitution_effect(
                    self,
                    effect_ids[0],
                    stack_object,
                    spell.controller,
                    spell.program,
                    target,
                    (substitution, until_end_of_turn),
                ));
                self.finish_instant(meta, stack_object, effects)
            }
            _ => faulted(EngineFault::DecisionRouting),
        };
        if !outcome.accepted_boundary() {
            self.in_flight = suspended;
        }
        self.record_resumed_outcome(key, meta, command, outcome)
    }
}

pub(super) fn text_substitution_effect(
    engine: &MagicEngine,
    effect_id: EffectId,
    stack_object: ObjectId,
    controller: PlayerId,
    program: vizier_content_magic::ProgramId,
    target: ObjectId,
    (substitution, until_end_of_turn): (TextWordSubstitution, bool),
) -> MagicEventKind {
    let duration = if until_end_of_turn {
        Duration::UntilEndOfTurn(crate::state::TurnIdRef {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        })
    } else {
        Duration::Permanent
    };
    let (operation, captures) = match substitution {
        TextWordSubstitution::BasicLandType { from, to } => (
            super::command::SUBSTITUTE_BASIC_LAND_TEXT_EFFECT,
            vec![
                TypedValue::Object(ObjectReference::Live(target)),
                TypedValue::BasicLandType(from),
                TypedValue::BasicLandType(to),
            ],
        ),
        TextWordSubstitution::Color { from, to } => (
            super::command::SUBSTITUTE_COLOR_TEXT_EFFECT,
            vec![
                TypedValue::Object(ObjectReference::Live(target)),
                TypedValue::Color(from),
                TypedValue::Color(to),
            ],
        ),
    };
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id: effect_id,
        game: engine.state.active_game_id(),
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(
            engine
                .rules_query()
                .resolution_reference(stack_object)
                .unwrap_or(ObjectReference::Live(stack_object)),
        ),
        controller: Some(controller),
        created_at: engine.state.next_timestamp,
        duration,
        program,
        kind: EffectKind::Continuous(ContinuousEffect {
            affected: locked_affected_set(engine.rules_query(), target),
            duration_conditions: Vec::new(),
            parts: vec![LayerPart {
                layer: ContinuousLayer::Text,
                operation,
                capture_range: 0..3,
                timestamp: engine.state.next_timestamp,
                depends_on: Vec::new(),
                reads: Vec::new(),
                writes: Vec::new(),
            }],
        }),
        captured: captures,
    }))
}
