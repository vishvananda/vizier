#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use super::{MagicEngine, PlayerId, TargetGroupRequest, ViewerProjection};
use crate::game::{actions::target_reference, in_flight::InFlightSubject, target_reassignment};
use crate::state::{ObjectReference, ObjectRole};
use crate::{
    ActionOffer, VisibleActionKind, VisibleActionPreview, VisibleAttackOption, VisibleBlockGroup,
    VisibleBlockOption, VisibleDecisionSource,
};

impl MagicEngine {
    pub(super) fn project_action_previews(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
        actions: &mut [ActionOffer],
    ) {
        for action in actions {
            let mut preview = VisibleActionPreview::default();
            let source = action.source.and_then(|handle| projection.resolve(handle));
            let subject = match action.kind {
                VisibleActionKind::CastSpell => source.map(InFlightSubject::Cast),
                VisibleActionKind::PlayBackFace => source.and_then(|source| {
                    self.card_definition(source)
                        .and_then(|definition| self.pack.cast_back_face(definition))
                        .filter(|face| !self.pack.is_land_face(*face))
                        .map(|_| InFlightSubject::CastBack(source))
                }),
                VisibleActionKind::ActivateAbility => {
                    source
                        .zip(action.ability_ordinal)
                        .map(|(source, ability_ordinal)| {
                            InFlightSubject::ActivatedAbility(crate::AbilityActivation {
                                source,
                                ability_ordinal,
                            })
                        })
                }
                VisibleActionKind::PlayFirst
                | VisibleActionKind::DrawFirst
                | VisibleActionKind::KeepOpeningHand
                | VisibleActionKind::Mulligan
                | VisibleActionKind::PlayLand
                | VisibleActionKind::ActivateManaAbility
                | VisibleActionKind::TakeSpecialAction
                | VisibleActionKind::PassPriority
                | VisibleActionKind::DeclareAttackers
                | VisibleActionKind::DeclareBlockers
                | VisibleActionKind::AssignCombatDamage
                | VisibleActionKind::Concede => None,
            };
            // Search chooses variables and targets from the prompts
            // themselves; only the combat options are its inputs.
            if let Some(subject) = subject.filter(|_| !projection.is_search()) {
                let division =
                    self.target_division_total(subject, &crate::state::StackChoices::default());
                let variable = match subject {
                    InFlightSubject::Cast(_)
                    | InFlightSubject::CastBack(_)
                    | InFlightSubject::ActivatedAbility(_) => {
                        self.subject_has_variable_cost(subject)
                    }
                    InFlightSubject::ResolutionAbility(_)
                    | InFlightSubject::ResolutionSpell(_)
                    | InFlightSubject::SpecialAction(_)
                    | InFlightSubject::PlayLand(_)
                    | InFlightSubject::TurnUntap(_)
                    | InFlightSubject::CombatDamage
                    | InFlightSubject::CombatDamageAssignment
                    | InFlightSubject::CombatDeclaration
                    | InFlightSubject::TurnBoundary
                    | InFlightSubject::TriggerPlacement(_)
                    | InFlightSubject::OpeningHand => false,
                };
                if variable {
                    preview.variables = self
                        .payable_variable_range(viewer, subject)
                        .ok()
                        .flatten()
                        .into_iter()
                        .collect();
                }

                let mut groups = self.legal_target_groups_for_subject(subject);
                if variable
                    && self
                        .ability_for_subject(subject)
                        .is_some_and(target_reassignment::spell_target_defines_x)
                    && let [group] = groups.as_mut_slice()
                {
                    let query = self.rules_query();
                    group.legal_targets.retain(|target| {
                        target_reassignment::spell_target_cost(query, &target_reference(*target))
                            .is_some_and(|cost| preview.variables.iter().any(|x| x.contains(cost)))
                    });
                }
                preview.targets = groups
                    .into_iter()
                    .map(|group| TargetGroupRequest {
                        id: group.id,
                        occurrence_id: 0,
                        minimum: group.minimum,
                        maximum: if group.allow_repeated {
                            group.maximum
                        } else {
                            group.maximum.min(
                                u32::try_from(group.legal_targets.len())
                                    .expect("bounded target group"),
                            )
                        },
                        ordered: group.ordered,
                        allow_repeated: group.allow_repeated,
                        prompt: String::new(),
                        division_total: division
                            .filter(|(id, _)| *id == group.id)
                            .map(|(_, total)| total),
                        candidates: group
                            .legal_targets
                            .into_iter()
                            .map(|target| super::project_domain_target(target, projection))
                            .collect(),
                        candidate_partitions: group
                            .candidate_partitions
                            .into_iter()
                            .map(|partition| {
                                partition
                                    .into_iter()
                                    .map(|target| super::project_domain_target(target, projection))
                                    .collect()
                            })
                            .collect(),
                    })
                    .collect();
            }
            if action.kind == VisibleActionKind::DeclareAttackers {
                let _span = crate::state::profile::span("preview_attacks");
                preview.attacks =
                    self.project_attack_options(viewer, projection, &action.player_candidates);
            }
            if action.kind == VisibleActionKind::DeclareBlockers {
                let _span = crate::state::profile::span("preview_blocks");
                preview.blocks = self.project_block_options(viewer, projection);
            }
            action.preview = Some(preview);
        }
    }

    fn project_attack_options(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
        defenders: &[PlayerId],
    ) -> Vec<VisibleAttackOption> {
        let mut options = Vec::new();
        let creatures = self.creatures();
        let oracle = self.block_oracle();
        for defender in defenders {
            let all = creatures
                .iter()
                .copied()
                .filter(|object| self.can_attack_defender(*object, viewer, *defender))
                .collect::<BTreeSet<_>>();
            for attacker in &all {
                let mut without = all.clone();
                without.remove(attacker);
                let required =
                    !crate::game::attack_requirement::satisfied(self, viewer, *defender, &without)
                        || !self
                            .intrinsic_attack_requirements_satisfied(viewer, *defender, &without);
                let blockers = creatures
                    .iter()
                    .copied()
                    .filter(|blocker| {
                        self.can_block(*blocker, *defender) && oracle.can_block(*blocker, *attacker)
                    })
                    .map(|object| projection.handle(object))
                    .collect();
                options.push(VisibleAttackOption {
                    defender_choices: crate::game::attack_defenders::choices(
                        self, viewer, *defender,
                    )
                    .iter()
                    .filter_map(|target| crate::game::attack_defenders::project(target, projection))
                    .collect(),
                    attacker: projection.handle(*attacker),
                    defender: *defender,
                    required,
                    blockers,
                });
            }
        }
        options
    }

    fn project_block_options(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
    ) -> Vec<VisibleBlockOption> {
        let Some(combat) = &self.active_flow().combat else {
            return Vec::new();
        };
        let mut options = Vec::new();
        let oracle = self.block_oracle();
        // A blocker-control effect moves every defending player's declaration
        // to one player, so the preview follows that player instead.
        let controls_blockers = match crate::game::rule_query_effect::blocker_controller(self) {
            Some(player) => {
                if player != viewer {
                    return Vec::new();
                }
                true
            }
            None => false,
        };
        let span_blockers = crate::state::profile::span("preview_block_blockers");
        let blockers = self
            .creatures()
            .into_iter()
            .filter(|object| {
                combat.attackers.iter().any(|attack| {
                    (attack.defending_player == viewer || controls_blockers)
                        && self.can_block(*object, attack.defending_player)
                })
            })
            .collect::<Vec<_>>();
        drop(span_blockers);
        let minima = crate::game::forced_blocking::has_joint_restrictions(self, combat)
            .then(|| crate::game::forced_blocking::preview_minima(self, combat));
        for blocker in blockers {
            let mut seen = BTreeSet::new();
            let mut groups = Vec::new();
            let span_groups = crate::state::profile::span("preview_block_groups");
            for attack in &combat.attackers {
                if (attack.defending_player != viewer && !controls_blockers)
                    || !seen.insert(attack.attacker)
                {
                    continue;
                }
                let members = crate::game::combat::band_members(combat, attack.attacker);
                seen.extend(members.iter().copied());
                if !crate::game::forced_blocking::group_has_enough_blockers(
                    self,
                    attack.defending_player,
                    &members,
                ) {
                    continue;
                }
                let Some(representative) = members
                    .iter()
                    .copied()
                    .find(|member| oracle.can_block(blocker, *member))
                else {
                    continue;
                };
                let requirement_count =
                    crate::game::forced_blocking::requirement_count(self, blocker, &members)
                        + crate::game::forced_blocking::required_block_count(self, &members);
                groups.push(VisibleBlockGroup {
                    attacker: projection.handle(representative),
                    members: members
                        .into_iter()
                        .map(|member| projection.handle(member))
                        .collect(),
                    requirement_count: u32::try_from(requirement_count)
                        .expect("bounded combat group"),
                });
            }
            drop(span_groups);
            let _span_capacity = crate::state::profile::span("preview_block_capacity");
            let capacity = self.block_capacity(blocker).min(groups.len());
            let mut counts = groups
                .iter()
                .map(|group| group.requirement_count)
                .collect::<Vec<_>>();
            counts.sort_unstable_by(|a, b| b.cmp(a));
            options.push(VisibleBlockOption {
                blocker: projection.handle(blocker),
                capacity: u32::try_from(capacity).expect("bounded combat"),
                required_count: minima.as_ref().map_or_else(
                    || counts.into_iter().take(capacity).sum(),
                    |minima| {
                        u32::try_from(minima.get(&blocker).copied().unwrap_or(0))
                            .expect("bounded combat requirements")
                    },
                ),
                groups,
            });
        }
        options
    }

    pub(super) fn project_decision_source(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
    ) -> Option<VisibleDecisionSource> {
        let cursor = self
            .in_flight
            .as_ref()
            .filter(|cursor| cursor.address == self.rules_query().address())?;
        if self.decision_authority(cursor.decision_player)? != viewer {
            return None;
        }
        let object = cursor.subject.object_opt()?;
        let state = self.rules_query().object(object)?;
        if let ObjectRole::StackAbility(ability) = &state.role {
            let source = self.stack_ability_source(viewer, &ability.source, projection)?;
            return Some(VisibleDecisionSource {
                definition: source.state.representation.card_like()?.card_definition()?,
                is_ability: true,
                ability_ordinal: self
                    .activated_abilities_from_characteristics(
                        source.state,
                        &source.characteristics,
                        &crate::game::effective_ability_identity::intrinsic_ability_ids(
                            self.pack.catalog(),
                            &source.state.representation,
                        )?,
                    )
                    .and_then(|abilities| {
                        abilities.into_iter().find_map(|(ordinal, definition)| {
                            (definition.id == ability.definition).then_some(ordinal)
                        })
                    }),
            });
        }
        let source =
            self.stack_ability_source(viewer, &ObjectReference::Live(object), projection)?;
        let (is_ability, ability_ordinal) = match cursor.subject {
            InFlightSubject::ActivatedAbility(activation) => {
                (true, Some(activation.ability_ordinal))
            }
            InFlightSubject::Cast(_)
            | InFlightSubject::CastBack(_)
            | InFlightSubject::ResolutionAbility(_)
            | InFlightSubject::ResolutionSpell(_)
            | InFlightSubject::SpecialAction(_)
            | InFlightSubject::PlayLand(_)
            | InFlightSubject::TurnUntap(_)
            | InFlightSubject::CombatDamage
            | InFlightSubject::CombatDamageAssignment
            | InFlightSubject::CombatDeclaration
            | InFlightSubject::TurnBoundary
            | InFlightSubject::TriggerPlacement(_)
            | InFlightSubject::OpeningHand => (false, None),
        };
        Some(VisibleDecisionSource {
            definition: source.state.representation.card_like()?.card_definition()?,
            ability_ordinal,
            is_ability,
        })
    }
}
