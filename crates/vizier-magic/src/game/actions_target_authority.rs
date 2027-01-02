#[allow(
    clippy::wildcard_imports,
    reason = "this private implementation shard shares its parent module's imports"
)]
use super::*;
use crate::game::in_flight::{InFlightAction, InFlightSubject, PlayerChoicePurpose};

impl MagicEngine {
    /// Legal candidates are a set. Their enumeration order belongs to the source
    /// world's player and object allocation, not to target-selection legality.
    pub(in crate::game) fn target_groups_match(
        actual: &[PendingTargetGroup],
        expected: &[PendingTargetGroup],
    ) -> bool {
        let candidates = |targets: &[Target]| {
            targets
                .iter()
                .map(|target| match target {
                    Target::Player(player) => (Some(*player), None),
                    Target::Object(object) => (None, Some(*object)),
                })
                .collect::<std::collections::BTreeSet<_>>()
        };
        let partitions = |group: &PendingTargetGroup| {
            group
                .candidate_partitions
                .iter()
                .map(|partition| candidates(partition))
                .collect::<std::collections::BTreeSet<_>>()
        };
        // Members compare as maps, as candidates compare as sets.
        let relations = |group: &PendingTargetGroup| {
            group
                .relations
                .iter()
                .map(|relation| {
                    let members = relation
                        .members
                        .iter()
                        .map(|(target, values)| (*target, values.clone()))
                        .collect::<std::collections::BTreeMap<_, _>>();
                    (relation.rule, members)
                })
                .collect::<Vec<_>>()
        };
        actual.len() == expected.len()
            && actual.iter().zip(expected).all(|(actual, expected)| {
                let actual_candidates = candidates(&actual.legal_targets);
                actual.id == expected.id
                    && actual.minimum == expected.minimum
                    && actual.maximum == expected.maximum
                    && actual.ordered == expected.ordered
                    && actual.allow_repeated == expected.allow_repeated
                    && actual_candidates.len() == actual.legal_targets.len()
                    && actual_candidates == candidates(&expected.legal_targets)
                    && actual.candidate_partitions.len() == expected.candidate_partitions.len()
                    && actual
                        .candidate_partitions
                        .iter()
                        .all(|partition| candidates(partition).len() == partition.len())
                    && partitions(actual) == partitions(expected)
                    && relations(actual) == relations(expected)
            })
    }

    pub(in crate::game) fn target_choices_match_groups(
        choices: &StackChoices,
        expected: &[PendingTargetGroup],
    ) -> bool {
        if choices.target_groups.len() != expected.len() {
            return false;
        }
        let mut answered = Vec::with_capacity(choices.target_groups.len());
        for group in &choices.target_groups {
            let Some(expected_group) = expected
                .iter()
                .find(|value| value.id == group.restriction.0)
            else {
                return false;
            };
            let Ok(count) = u32::try_from(group.targets.len()) else {
                return false;
            };
            let selected = group
                .targets
                .iter()
                .map(|target| match target {
                    crate::state::TargetRef::Player(player) => Some(Target::Player(*player)),
                    crate::state::TargetRef::Object(object) => Some(Target::Object(*object)),
                    crate::state::TargetRef::Team(_) => None,
                })
                .collect::<Option<Vec<_>>>();
            let Some(targets) = selected else {
                return false;
            };
            if count < expected_group.minimum
                || count > expected_group.maximum
                || targets
                    .iter()
                    .any(|target| !expected_group.legal_targets.contains(target))
                || !vizier_engine::target::in_single_partition(
                    &expected_group.candidate_partitions,
                    &targets,
                )
            {
                return false;
            }
            answered.push((expected_group, targets));
        }
        let answered = answered
            .iter()
            .map(|(group, targets)| (group.id, group.relations.as_slice(), targets.as_slice()))
            .collect::<Vec<_>>();
        if !vizier_engine::target_relation::answer_holds(&answered) {
            return false;
        }
        choices.divisions.iter().all(|division| {
            choices
                .target_groups
                .iter()
                .find(|group| group.occurrence == division.occurrence)
                .is_some_and(|group| usize::from(division.target_index) < group.targets.len())
                && division.amount >= CheckedI64::ZERO
        })
    }

    pub(in crate::game) fn validate_target_authority_in_flight(
        &self,
        in_flight: &InFlightAction,
    ) -> Result<bool, EngineFault> {
        match &in_flight.stage {
            crate::game::in_flight::InFlightStage::Targets { groups, choices } => {
                if let Some((expected, expected_choices)) =
                    crate::game::resolution_evaluation::attacking_copy::current_context(
                        self, in_flight,
                    )
                {
                    if !Self::target_groups_match(groups, &expected) || *choices != expected_choices
                    {
                        return Err(EngineFault::InvalidInFlightTargets);
                    }
                    return Ok(true);
                }
                if crate::game::resolution_evaluation::counter_distribution::pending(in_flight)
                    || crate::game::resolution_evaluation::stack_copy::pending(in_flight)
                    || crate::game::resolution_evaluation::retarget::pending(in_flight)
                {
                    crate::game::resolution_evaluation::validate(self, in_flight)?;
                    return Ok(true);
                }
                if crate::game::resolution_evaluation::entry_integer_pending(self)
                    || crate::game::resolution_evaluation::region_card_move::selected_aura(
                        in_flight,
                    )
                    .is_some()
                {
                    crate::game::resolution_evaluation::validate(self, in_flight)?;
                    return Ok(true);
                }
                if matches!(in_flight.subject, InFlightSubject::ResolutionSpell(_))
                    || matches!(in_flight.subject, InFlightSubject::ResolutionAbility(_))
                        && !self.is_pending_trigger_target(in_flight.subject)
                {
                    let Some((expected_groups, expected_choices)) =
                        crate::game::copy_spell::current_target_context(
                            self,
                            in_flight.subject.object(),
                        )
                        .or_else(|| {
                            crate::game::target_reassignment::current_target_context(
                                self,
                                in_flight.subject.object(),
                            )
                        })
                    else {
                        return Err(EngineFault::InvalidInFlightTargets);
                    };
                    if !Self::target_groups_match(groups, &expected_groups)
                        || *choices != expected_choices
                    {
                        return Err(EngineFault::InvalidInFlightTargets);
                    }
                    return Ok(true);
                }
                let all_groups =
                    self.legal_target_groups_for_subject_with_choices(in_flight.subject, choices);
                if self.is_pending_trigger_target(in_flight.subject) {
                    let Some(controller) = self.controller(in_flight.subject.object()) else {
                        return Err(EngineFault::InvalidInFlightTargets);
                    };
                    let chooser = if in_flight.decision_player == controller {
                        vizier_content_magic::TargetChooser::AbilityController
                    } else {
                        vizier_content_magic::TargetChooser::OpponentChosenByAbilityController
                    };
                    let expected_groups = self.target_groups_with_chooser(
                        in_flight.subject,
                        choices,
                        &all_groups,
                        chooser,
                        Some(in_flight.decision_player),
                    );
                    if !Self::target_groups_match(groups, &expected_groups) {
                        return Err(EngineFault::InvalidInFlightTargets);
                    }
                    let prior_groups =
                        if chooser == vizier_content_magic::TargetChooser::AbilityController {
                            Vec::new()
                        } else {
                            self.target_groups_with_chooser(
                                in_flight.subject,
                                choices,
                                &all_groups,
                                vizier_content_magic::TargetChooser::AbilityController,
                                None,
                            )
                        };
                    if !Self::target_choices_match_groups(choices, &prior_groups) {
                        return Err(EngineFault::InvalidInFlightChoices);
                    }
                    return Ok(true);
                }
                let caster = if let InFlightSubject::Cast(object) = in_flight.subject {
                    crate::game::cast_method::controller(self, object, in_flight.meta.player)
                } else {
                    super::super::cascade::cast_controller(self, in_flight.subject.object())
                        .or_else(|| {
                            crate::game::delayed_free_cast::casting_player(self, in_flight.subject)
                        })
                        .unwrap_or(in_flight.meta.player)
                };
                let chooser = if in_flight.decision_player == caster {
                    vizier_content_magic::TargetChooser::AbilityController
                } else {
                    vizier_content_magic::TargetChooser::OpponentChosenByAbilityController
                };
                let expected_groups = self.target_groups_with_chooser(
                    in_flight.subject,
                    choices,
                    &all_groups,
                    chooser,
                    Some(in_flight.decision_player),
                );
                if !Self::target_groups_match(groups, &expected_groups) {
                    return Err(EngineFault::InvalidInFlightTargets);
                }
                self.validate_in_flight_variables(in_flight.subject, caster, choices)?;
                self.validate_in_flight_modes(in_flight.subject, choices)?;
                let prior_groups =
                    if chooser == vizier_content_magic::TargetChooser::AbilityController {
                        Vec::new()
                    } else {
                        self.target_groups_with_chooser(
                            in_flight.subject,
                            choices,
                            &all_groups,
                            vizier_content_magic::TargetChooser::AbilityController,
                            None,
                        )
                    };
                if !Self::target_choices_match_groups(choices, &prior_groups) {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
                Ok(true)
            }
            crate::game::in_flight::InFlightStage::PlayerChoice {
                candidates,
                purpose,
            } => {
                if in_flight.subject == crate::game::in_flight::InFlightSubject::TurnBoundary {
                    let expected =
                        crate::game::battle::protector_choice(&self.state, self.rules_query());
                    if !expected.is_some_and(|choice| {
                        choice.controller == in_flight.decision_player
                            && choice.candidates == *candidates
                    }) {
                        return Err(EngineFault::InvalidInFlightChoices);
                    }
                } else if let PlayerChoicePurpose::Gift(choices) = purpose {
                    if choices.gift != crate::state::GiftPromise::Unannounced
                        || in_flight.decision_player != in_flight.meta.player
                        || *candidates != self.gift_opponents(in_flight.meta.player)
                    {
                        return Err(EngineFault::InvalidInFlightChoices);
                    }
                } else if let PlayerChoicePurpose::ModeChooser(choices) = purpose {
                    if choices.mode_chooser().is_some()
                        || !crate::game::mode_chooser::by_opponent(self, in_flight.subject)
                        || in_flight.decision_player != in_flight.meta.player
                        || *candidates
                            != crate::game::mode_chooser::candidates(self, in_flight.meta.player)
                    {
                        return Err(EngineFault::InvalidInFlightChoices);
                    }
                } else if let PlayerChoicePurpose::CostRecipient(choices) = purpose {
                    if choices.cost_recipient().is_some()
                        || in_flight.decision_player != in_flight.meta.player
                        || *candidates
                            != crate::game::cost_recipient::candidates(
                                self,
                                in_flight.meta.player,
                                in_flight.subject,
                                choices,
                            )
                    {
                        return Err(EngineFault::InvalidInFlightChoices);
                    }
                } else if *purpose == PlayerChoicePurpose::Clash {
                    crate::game::resolution_evaluation::clash::validate(self, in_flight)?;
                } else if crate::game::resolution_evaluation::public_library_piles::current(self)
                    .is_some()
                {
                    crate::game::resolution_evaluation::public_library_piles::validate(
                        self, in_flight,
                    )?;
                } else if matches!(purpose, PlayerChoicePurpose::ResolutionNumber(_)) {
                    crate::game::resolution_number_player::validate_selection(self, in_flight)?;
                } else if let PlayerChoicePurpose::TargetChooser(choices) = purpose {
                    let controller = if self.is_pending_trigger_target(in_flight.subject) {
                        self.controller(in_flight.subject.object())
                            .ok_or(EngineFault::InvalidInFlightChoices)?
                    } else {
                        in_flight.meta.player
                    };
                    let all_groups = self
                        .legal_target_groups_for_subject_with_choices(in_flight.subject, choices);
                    let expected_candidates = self.eligible_target_choosers(
                        in_flight.subject,
                        choices,
                        &all_groups,
                        controller,
                    );
                    let controller_groups = self.target_groups_with_chooser(
                        in_flight.subject,
                        choices,
                        &all_groups,
                        vizier_content_magic::TargetChooser::AbilityController,
                        None,
                    );
                    if in_flight.decision_player != controller
                        || *candidates != expected_candidates
                        || !Self::target_choices_match_groups(choices, &controller_groups)
                        || self
                            .target_groups_with_chooser(
                                in_flight.subject,
                                choices,
                                &all_groups,
                                vizier_content_magic::TargetChooser::OpponentChosenByAbilityController,
                                None,
                            )
                            .is_empty()
                    {
                        return Err(EngineFault::InvalidInFlightChoices);
                    }
                } else if self.current_player_choice(in_flight.subject)
                    != Some((in_flight.decision_player, candidates.clone()))
                {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    pub(in crate::game) fn target_groups_with_chooser(
        &self,
        subject: InFlightSubject,
        choices: &StackChoices,
        groups: &[PendingTargetGroup],
        chooser: vizier_content_magic::TargetChooser,
        selected_player: Option<PlayerId>,
    ) -> Vec<PendingTargetGroup> {
        if self.pack.has_mutate()
            && matches!(subject, InFlightSubject::Cast(_))
            && super::super::mutate::selected(self, subject.object(), choices)
        {
            return if chooser == vizier_content_magic::TargetChooser::AbilityController {
                groups.to_vec()
            } else {
                Vec::new()
            };
        }
        let Some(ability) = self.ability_for_subject(subject) else {
            return Vec::new();
        };
        let mut definitions = if let Some(mode_choice) = ability.announcement_mode_choice() {
            choices
                .modes
                .iter()
                .filter_map(|selected| {
                    mode_choice
                        .modes
                        .iter()
                        .find(|mode| mode.ordinal == selected.0)
                })
                .flat_map(|mode| mode.targets.iter())
                .collect::<Vec<_>>()
        } else {
            ability.targets.iter().collect::<Vec<_>>()
        };
        if self.pack.has_splice() && choices.extras.is_some() {
            definitions.extend(crate::game::splice::target_definitions(self, choices));
        }
        groups
            .iter()
            .filter_map(|group| {
                let definition = if vizier_content_magic::opponent_target_groups::group_player(group.id).is_some() {
                    let [definition] = definitions.as_slice() else { return None; };
                    vizier_content_magic::opponent_target_groups::per_player(definition.chooser).then_some(*definition)?
                } else {
                    *definitions.get(usize::try_from(group.id.checked_sub(1)?).ok()?)?
                };
                let (authority, fixed) =
                    self.target_authority(subject, ability, choices, definition.chooser);
                // A chooser that the ability names is one player: no other
                // player is offered the group.
                if let (Some(fixed), Some(selected)) = (fixed, selected_player)
                    && fixed != selected
                {
                    return None;
                }
                if authority != chooser {
                    return None;
                }
                let mut group = group.clone();
                // An opponent-controlled permanent selected by an opponent
                // belongs to that selected opponent, not another seat.
                if chooser == vizier_content_magic::TargetChooser::OpponentChosenByAbilityController
                    && let Some(player) = selected_player
                    && matches!(
                        definition.predicate,
                        vizier_content_magic::TargetPredicate::PermanentCharacteristics {
                            controller:
                                vizier_content_magic::TargetControllerRelation::OpponentOfSourceController,
                            ..
                        }
                    )
                {
                    group.legal_targets.retain(|target| {
                        matches!(target, Target::Object(object) if self.controller(*object) == Some(player))
                    });
                }
                super::super::target_selection::restrict_offer_to_partitions(&mut group);
                Some(group)
            })
            .collect()
    }

    /// Which of the two announcement steps asks for a group, and the one
    /// player who must choose it where the ability names them (rules 601.2c
    /// and 603.3d). A named player who controls the ability chooses with its
    /// other targets, and so does the controller where no player is named.
    fn target_authority(
        &self,
        subject: InFlightSubject,
        ability: &vizier_content_magic::AbilityDefinition,
        choices: &StackChoices,
        chooser: vizier_content_magic::TargetChooser,
    ) -> (vizier_content_magic::TargetChooser, Option<PlayerId>) {
        use vizier_content_magic::TargetChooser;
        match chooser {
            TargetChooser::AbilityController
            | TargetChooser::AbilityControllerForEachOpponent
            | TargetChooser::AbilityControllerForEachPlayer => {
                (TargetChooser::AbilityController, None)
            }
            TargetChooser::OpponentChosenByAbilityController => {
                (TargetChooser::OpponentChosenByAbilityController, None)
            }
            // No player is asked for these: `random_targets` draws them.
            TargetChooser::Random => (TargetChooser::Random, None),
            // The compiler takes this only where the first target is of an
            // opponent, so the player is never the controller.
            TargetChooser::ControllerOfFirstTarget => (
                TargetChooser::OpponentChosenByAbilityController,
                super::super::target_chooser::of_first_target(self, choices),
            ),
            TargetChooser::EventPlayer
            | TargetChooser::EventObjectController
            | TargetChooser::DefendingPlayer => {
                let named = super::super::target_chooser::named(self, subject, ability, chooser);
                let controller = self.controller(subject.object());
                match named {
                    // Rule 800.4g: the controller chooses another player for
                    // one who left, and another opponent for an opponent.
                    Some(named) if !self.rules_query().player_is_playing(named) => {
                        if controller.is_some_and(|controller| {
                            crate::game::query::players_are_opponents(
                                &self.state,
                                controller,
                                named,
                            )
                        }) {
                            (TargetChooser::OpponentChosenByAbilityController, None)
                        } else {
                            (TargetChooser::AbilityController, None)
                        }
                    }
                    Some(named) if Some(named) != controller => (
                        TargetChooser::OpponentChosenByAbilityController,
                        Some(named),
                    ),
                    Some(_) | None => (TargetChooser::AbilityController, None),
                }
            }
        }
    }

    fn names_target_chooser(
        &self,
        subject: InFlightSubject,
        choices: &StackChoices,
        player: PlayerId,
    ) -> bool {
        self.ability_for_subject(subject).is_some_and(|ability| {
            ability.targets.iter().any(|group| {
                self.target_authority(subject, ability, choices, group.chooser)
                    .1
                    == Some(player)
            })
        })
    }

    pub(in crate::game) fn suspend_for_target(
        &mut self,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        groups: &[PendingTargetGroup],
    ) -> MagicOutcome {
        self.suspend_for_target_with_choices(meta, subject, groups, StackChoices::default())
    }

    pub(in crate::game) fn suspend_for_target_with_choices(
        &mut self,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        groups: &[PendingTargetGroup],
        choices: StackChoices,
    ) -> MagicOutcome {
        let groups = self.target_groups_with_chooser(
            subject,
            &choices,
            groups,
            vizier_content_magic::TargetChooser::AbilityController,
            None,
        );
        if groups.is_empty() {
            return self.suspend_for_opponent_target_groups(meta, subject, choices);
        }
        let mut in_flight = match InFlightAction::for_targets(
            &self.state,
            meta,
            subject,
            groups.clone(),
            choices,
        ) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        // A half of a split card stays the announced face while its targets
        // are chosen, also in a cast during a resolution (rule 709.3a).
        crate::game::collect_evidence_cast::retain_choices(self, &mut in_flight);
        crate::game::resolution_evaluation::retain_discover_cast(self, &mut in_flight);
        let decision = in_flight.decision;
        let decision_revision = in_flight.decision_revision;
        self.in_flight = Some(in_flight);
        let pending = PendingTargetDecision {
            id: decision,
            player: meta.player,
            authority: self
                .decision_authority(meta.player)
                .expect("validated decision subject"),
            spell: subject.object(),
            expected_revision: decision_revision,
            groups,
        };
        MagicOutcome::Suspended(pending)
    }

    fn eligible_target_choosers(
        &self,
        subject: InFlightSubject,
        choices: &StackChoices,
        groups: &[PendingTargetGroup],
        controller: vizier_core::PlayerId,
    ) -> Vec<vizier_core::PlayerId> {
        self.participating_players()
            .into_iter()
            .filter(|&player| {
                // A named chooser need not be an opponent; only the groups
                // of that player come back below.
                if player == controller {
                    return false;
                }
                if !crate::game::query::players_are_opponents(&self.state, controller, player)
                    && !self.names_target_chooser(subject, choices, player)
                {
                    return false;
                }
                let offered = self.target_groups_with_chooser(
                    subject,
                    choices,
                    groups,
                    vizier_content_magic::TargetChooser::OpponentChosenByAbilityController,
                    Some(player),
                );
                !offered.is_empty() && crate::game::actions::target_groups_have_completion(&offered)
            })
            .collect()
    }

    pub(in crate::game) fn suspend_for_opponent_target_groups(
        &mut self,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        choices: StackChoices,
    ) -> MagicOutcome {
        let all_groups = self.legal_target_groups_for_subject_with_choices(subject, &choices);
        let groups = self.target_groups_with_chooser(
            subject,
            &choices,
            &all_groups,
            vizier_content_magic::TargetChooser::OpponentChosenByAbilityController,
            None,
        );
        if groups.is_empty() {
            return faulted(EngineFault::InvalidInFlightTargets);
        }
        let controller = if self.is_pending_trigger_target(subject) {
            match self.controller(subject.object()) {
                Some(controller) => controller,
                None => return faulted(EngineFault::InvalidInFlightTargets),
            }
        } else {
            meta.player
        };
        let opponents = self.eligible_target_choosers(subject, &choices, &all_groups, controller);
        if opponents.is_empty() {
            return rejected(CommandRejection::NoLegalTargets);
        }
        let groups = if let [opponent] = opponents.as_slice() {
            self.target_groups_with_chooser(
                subject,
                &choices,
                &all_groups,
                vizier_content_magic::TargetChooser::OpponentChosenByAbilityController,
                Some(*opponent),
            )
        } else {
            groups
        };
        let previous = self.in_flight.take();
        let in_flight = if let Some(mut in_flight) = previous {
            if !in_flight.matches_resume_meta(meta) || in_flight.subject != subject {
                self.in_flight = Some(in_flight);
                return faulted(EngineFault::InvalidInFlightCursor);
            }
            let transition = if let [opponent] = opponents.as_slice() {
                in_flight.begin_targets_for_player(*opponent, groups.clone(), choices)
            } else {
                in_flight.begin_target_opponent_choice(controller, opponents.clone(), choices)
            };
            if let Err(error) = transition {
                self.in_flight = Some(in_flight);
                return faulted(error);
            }
            in_flight
        } else if let [opponent] = opponents.as_slice() {
            match InFlightAction::for_targets_for_player(
                &self.state,
                meta,
                subject,
                *opponent,
                groups.clone(),
                choices,
            ) {
                Ok(value) => value,
                Err(error) => return faulted(error),
            }
        } else {
            match InFlightAction::for_target_opponent_choice(
                &self.state,
                meta,
                subject,
                controller,
                opponents.clone(),
                choices,
            ) {
                Ok(value) => value,
                Err(error) => return faulted(error),
            }
        };
        let decision = in_flight.decision;
        let decision_revision = in_flight.decision_revision;
        let decision_player = in_flight.decision_player;
        let pending_groups = if opponents.len() == 1 {
            groups
        } else {
            vec![crate::game::player_choice::pending_group(&opponents)]
        };
        self.in_flight = Some(in_flight);
        MagicOutcome::Suspended(PendingTargetDecision {
            id: decision,
            player: decision_player,
            authority: self
                .decision_authority(decision_player)
                .expect("validated decision subject"),
            spell: subject.object(),
            expected_revision: decision_revision,
            groups: pending_groups,
        })
    }
}
