#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use super::{MagicEngine, PlayerId, TargetGroupRequest, ViewerProjection};
use crate::game::{actions::target_reference, in_flight::InFlightSubject, target_reassignment};
use crate::state::{DefenderRef, ObjectReference, ObjectRole};
use crate::{
    ActionOffer, VisibleActionKind, VisibleActionPreview, VisibleAttackDemand, VisibleAttackLimit,
    VisibleAttackOption, VisibleBlockGroup, VisibleBlockOption, VisibleCombatLimits,
    VisibleDecisionSource,
};

impl MagicEngine {
    pub(super) fn project_action_previews(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
        actions: &mut [ActionOffer],
    ) {
        // The offers of a controlled player are previewed as that player's.
        let holder = self
            .priority_holder()
            .filter(|seat| self.authority_over(*seat) == viewer)
            .unwrap_or(viewer);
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
                self.project_subject_preview(holder, projection, subject, &mut preview);
            }
            if action.kind == VisibleActionKind::DeclareAttackers {
                let _span = crate::state::profile::span("preview_attacks");
                let attacker = self
                    .active_player()
                    .filter(|seat| self.authority_over(*seat) == viewer)
                    .unwrap_or(viewer);
                (preview.attacks, preview.limits) =
                    self.project_attack_options(attacker, projection, &action.player_candidates);
            }
            if action.kind == VisibleActionKind::DeclareBlockers {
                let _span = crate::state::profile::span("preview_blocks");
                let blocker = self
                    .seats_of(viewer)
                    .find(|seat| {
                        self.active_flow().combat.as_ref().is_some_and(|combat| {
                            !self.blocks_declarable_by(combat, *seat).is_empty()
                        })
                    })
                    .unwrap_or(viewer);
                preview.blocks = self.project_block_options(blocker, projection);
                preview.limits.blockers = self.blockers_left();
            }
            action.preview = Some(preview);
        }
    }

    #[cold]
    #[inline(never)]
    fn project_subject_preview(
        &self,
        holder: PlayerId,
        projection: &mut ViewerProjection,
        subject: InFlightSubject,
        preview: &mut VisibleActionPreview,
    ) {
        let division = self.target_division_total(subject, &crate::state::StackChoices::default());
        let variable = match subject {
            InFlightSubject::Cast(_)
            | InFlightSubject::CastBack(_)
            | InFlightSubject::ActivatedAbility(_) => self.subject_has_variable_cost(subject),
            InFlightSubject::ResolutionAbility(_)
            | InFlightSubject::ResolutionSpell(_)
            | InFlightSubject::SpecialAction(_)
            | InFlightSubject::PlayLand(_)
            | InFlightSubject::TurnUntap(_)
            | InFlightSubject::CombatDamage
            | InFlightSubject::CombatDamageAssignment
            | InFlightSubject::CombatDeclaration
            | InFlightSubject::ReturnEntry(_)
            | InFlightSubject::TurnBoundary
            | InFlightSubject::TriggerPlacement(_)
            | InFlightSubject::OpeningHand => false,
        };
        if variable {
            preview.variables = self
                .payable_variable_range(holder, subject)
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
                        u32::try_from(group.legal_targets.len()).expect("bounded target group"),
                    )
                },
                ordered: group.ordered,
                allow_repeated: group.allow_repeated,
                prompt: String::new(),
                division_total: division
                    .filter(|(id, _)| *id == group.id)
                    .map(|(_, total)| total),
                division_at_most: division.is_some_and(|(id, _)| id == group.id)
                    && self.divides_at_most(subject),
                candidates: group
                    .legal_targets
                    .into_iter()
                    .map(|target| super::project_domain_target(target, projection))
                    .collect(),
                relations: group
                    .relations
                    .iter()
                    .map(|relation| super::project_relation(relation, projection))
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

    #[inline(never)]
    fn project_attack_options(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
        defenders: &[PlayerId],
    ) -> (Vec<VisibleAttackOption>, VisibleCombatLimits) {
        let mut options = Vec::new();
        let mut limits = VisibleCombatLimits::default();
        // The limits and requirements are read once for every attacker.
        let Some(conditions) =
            crate::game::attack_requirement::AttackConditions::read(self, viewer)
        else {
            return (options, limits);
        };
        let creatures = self.creatures();
        let oracle = self.block_oracle();
        let mut capped = BTreeMap::new();
        for &defender in defenders {
            let mut targets = crate::game::attack_defenders::choices(self, viewer, defender);
            // A battle can share the defending player of an allowed
            // planeswalker yet be excluded from a directional declaration.
            targets.retain(|target| {
                !matches!(target, crate::state::DefenderRef::Battle(_))
                    || crate::game::attack_direction::allows(
                        self.rules_query(),
                        viewer,
                        defender,
                        target,
                    )
            });
            let choices = targets
                .iter()
                .filter_map(|target| {
                    let shown = crate::game::attack_defenders::project(target, projection)?;
                    if let Some(key) = crate::game::attack_cap::Capped::of(target) {
                        capped.insert(key, shown);
                    }
                    Some(shown)
                })
                .collect::<Vec<_>>();
            let blocking = creatures
                .iter()
                .copied()
                .filter(|blocker| self.can_block(*blocker, defender))
                .collect::<Vec<_>>();
            for &attacker in &creatures {
                if !self.can_attack_defender(attacker, viewer, defender) {
                    continue;
                }
                let count = |player: bool| {
                    targets
                        .iter()
                        .filter(|target| matches!(target, DefenderRef::Player(_)) == player)
                        .map(|target| conditions.count(self, attacker, target))
                        .max()
                        .map_or(0, saturating_u32)
                };
                let blockers = blocking
                    .iter()
                    .copied()
                    .filter(|blocker| oracle.can_block(*blocker, attacker))
                    .map(|object| projection.handle(object))
                    .collect();
                options.push(VisibleAttackOption {
                    defender_choices: choices.clone(),
                    attacker: projection.handle(attacker),
                    defender,
                    required: conditions.must_attack(attacker),
                    blockers,
                    requirement_count: count(true),
                    other_requirement_count: count(false),
                });
            }
        }
        limits.attack_requirements = saturating_u32(conditions.minimum());
        limits.demands = conditions
            .demands()
            .iter()
            .map(|&(defender, count)| VisibleAttackDemand {
                defender,
                count: saturating_u32(count),
            })
            .collect();
        limits.attackers = conditions
            .caps()
            .attackers
            .iter()
            .filter_map(|(key, &most)| {
                let defender = match key {
                    crate::game::attack_cap::Capped::Any => None,
                    crate::game::attack_cap::Capped::Player(_)
                    | crate::game::attack_cap::Capped::Permanent(_) => Some(*capped.get(key)?),
                };
                Some(VisibleAttackLimit {
                    defender,
                    most: saturating_u32(most),
                })
            })
            .collect();
        (options, limits)
    }

    /// The limit on blockers, less those that other players declared.
    fn blockers_left(&self) -> Option<u32> {
        let limit = crate::game::attack_cap::Caps::read(self)?.blockers?;
        let declared = self
            .active_flow()
            .combat
            .as_ref()
            .map_or(0, |combat| combat.blockers.len());
        Some(saturating_u32(limit.saturating_sub(declared)))
    }

    #[inline(never)]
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
        // An effect can move a defending player's declaration to another
        // player, so the preview follows the declarer.
        let covered = self.blocks_declarable_by(combat, viewer);
        if covered.is_empty() {
            return Vec::new();
        }
        let span_blockers = crate::state::profile::span("preview_block_blockers");
        let blockers = self
            .creatures()
            .into_iter()
            .filter(|object| {
                combat.attackers.iter().any(|attack| {
                    covered.contains(&attack.defending_player)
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
            let any = crate::game::forced_blocking::any_block_requirement_count(self, blocker);
            // A requirement never obliges the player to pay a blocking cost.
            let mut free = false;
            for attack in &combat.attackers {
                if !covered.contains(&attack.defending_player) || !seen.insert(attack.attacker) {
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
                        + crate::game::forced_blocking::required_block_count(self, &members)
                        + crate::game::forced_blocking::described_one_count(
                            self, blocker, &members,
                        )
                        + any;
                free |= any != 0 && self.block_is_free(blocker, &members);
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
            // Every group shows the requirement that any block meets, and the
            // minimum counts it once.
            let shown = u32::try_from(any).expect("bounded combat requirements");
            let once = if free && capacity != 0 { shown } else { 0 };
            let mut counts = groups
                .iter()
                .map(|group| group.requirement_count - shown)
                .collect::<Vec<_>>();
            counts.sort_unstable_by(|a, b| b.cmp(a));
            options.push(VisibleBlockOption {
                blocker: projection.handle(blocker),
                capacity: u32::try_from(capacity).expect("bounded combat"),
                required_count: minima.as_ref().map_or_else(
                    || once + counts.into_iter().take(capacity).sum::<u32>(),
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

    #[cold]
    #[inline(never)]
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
            | InFlightSubject::ReturnEntry(_)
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

fn saturating_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}
