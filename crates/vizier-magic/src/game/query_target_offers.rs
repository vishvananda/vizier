use std::collections::BTreeMap;

use super::actions::{TargetOfferBindings, target_reference};
use super::query::RulesQuery;
use super::{PendingTargetGroup, Target};
use crate::state::{ObjectReference, StackChoices, VariableId, ZoneKind};
use vizier_content_magic::{AbilityDefinition, TargetPredicate};
use vizier_core::PlayerId;

#[cfg(test)]
#[path = "query_transaction_tests.rs"]
mod tests;

fn chosen_target_count(
    ability: &AbilityDefinition,
    variables: Option<&BTreeMap<VariableId, crate::state::GameInt>>,
) -> Option<u32> {
    if !ability
        .traits
        .contains(&vizier_content_magic::AbilityTrait::TargetsEqualChosenX)
    {
        return None;
    }
    let count = variables?.get(&VariableId(0))?.get();
    u32::try_from(count).ok()
}

pub(super) fn chosen_target_maximum(
    engine: &super::MagicEngine,
    subject: super::in_flight::InFlightSubject,
) -> Option<i64> {
    let ability = engine.ability_for_subject(subject)?;
    if !ability
        .traits
        .contains(&vizier_content_magic::AbilityTrait::TargetsEqualChosenX)
    {
        return None;
    }
    let group = engine
        .legal_target_groups_for_subject_with_variables(subject, None)
        .into_iter()
        .next()?;
    let candidates = i64::try_from(group.legal_targets.len()).ok()?;
    Some(candidates.min(i64::from(group.maximum)))
}

impl RulesQuery<'_> {
    pub(super) fn legal_target_groups_for_ability(
        &self,
        ability: &vizier_content_magic::AbilityDefinition,
        source_controller: PlayerId,
        source: &ObjectReference,
        bindings: TargetOfferBindings<'_>,
    ) -> Vec<PendingTargetGroup> {
        let targets = if let Some(choice) = ability.announcement_mode_choice() {
            let Some(modes) = bindings.modes else {
                return Vec::new();
            };
            modes
                .iter()
                .filter_map(|selected| choice.modes.iter().find(|mode| mode.ordinal == selected.0))
                .flat_map(|mode| mode.targets.iter())
                .collect::<Vec<_>>()
        } else {
            ability.targets.iter().collect::<Vec<_>>()
        };
        let scaled_target_count = chosen_target_count(ability, bindings.variables);
        let mut groups = targets
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(index, group)| {
                let (minimum, mut maximum) = if index == 0 {
                    scaled_target_count.map_or(
                        (u32::from(group.minimum), u32::from(group.maximum)),
                        |count| (count, count),
                    )
                } else {
                    (u32::from(group.minimum), u32::from(group.maximum))
                };
                if let Some(counter) = group.maximum_source_counter {
                    let count = self
                        .reference_object(source)
                        .and_then(|object| {
                            object
                                .counters
                                .get(&super::source_counter::kind_id(counter))
                        })
                        .map_or(0, |count| count.get());
                    maximum = maximum.min(u32::try_from(count).unwrap_or(0));
                }
                (maximum != 0).then(|| {
                    let (predicate, same_controller) = match &group.predicate {
                        TargetPredicate::SameController(inner) => (inner.as_ref(), true),
                        predicate => (predicate, false),
                    };
                    let mut legal_targets = self.targets_for_predicate(
                        predicate,
                        source_controller,
                        source,
                        bindings.variables,
                        super::query::TargetingContext {
                            teamwork_paid: bindings
                                .choices
                                .is_some_and(|choices| choices.teamwork_paid.is_paid()),
                            observation: bindings.observation,
                            gift_promised: bindings
                                .choices
                                .is_some_and(|choices| choices.gift.recipient().is_some()),
                            ability_kind: Some(ability.kind),
                            source_colors: bindings.source_colors,
                            source_controller: Some(source_controller),
                            target_player: dependent_target_player(bindings.choices, predicate),
                            matching_target: dependent_target_object(bindings.choices, predicate),
                        },
                        excluded_announced_targets(bindings.choices, predicate),
                    );
                    if let Some(host) = self.attachment_host_to_exclude(ability, index, &bindings) {
                        legal_targets.retain(|candidate| *candidate != Target::Object(host));
                    }
                    if !matches!(
                        bindings.observation,
                        super::query::TargetObservation::AttachedAttacker(_)
                    ) && let Some(subject) =
                        self.attached_subject_to_exclude(ability, source, predicate)
                    {
                        legal_targets.retain(|candidate| *candidate != Target::Object(subject));
                    }
                    let candidate_partitions = if same_controller {
                        self.controller_partitions(&legal_targets)
                    } else {
                        Vec::new()
                    };
                    let mut offer = PendingTargetGroup {
                        id: u32::try_from(index + 1).expect("bounded ability target groups"),
                        minimum,
                        maximum,
                        ordered: false,
                        allow_repeated: !group.distinct,
                        legal_targets,
                        candidate_partitions,
                    };
                    if same_controller && offer.candidate_partitions.is_empty() {
                        offer.legal_targets.clear();
                    }
                    super::target_selection::restrict_offer_to_partitions(&mut offer);
                    offer
                })
            })
            .collect::<Vec<_>>();
        if targets.len() > 1 {
            restrict_single_distinct_recipient(&targets, &mut groups);
        }
        crate::game::opponent_target_groups::expand(*self, &targets, source_controller, groups)
    }

    fn controller_partitions(&self, candidates: &[Target]) -> Vec<Vec<Target>> {
        let mut partitions = std::collections::BTreeMap::new();
        for target in candidates {
            let Target::Object(object) = target else {
                continue;
            };
            if let Ok(Some(controller)) = self.current_controller(*object) {
                partitions
                    .entry(controller)
                    .or_insert_with(Vec::new)
                    .push(*target);
            }
        }
        partitions.into_values().collect()
    }

    /// CR 701.3d: attaching a permanent "to another" object may not choose the
    /// object it is already attached to, so the destination group drops the
    /// current host of the permanent chosen in the first group.
    fn attachment_host_to_exclude(
        &self,
        ability: &vizier_content_magic::AbilityDefinition,
        index: usize,
        bindings: &TargetOfferBindings<'_>,
    ) -> Option<vizier_core::ObjectId> {
        if index != 1
            || !ability
                .traits
                .contains(&vizier_content_magic::AbilityTrait::AttachesTargetToTarget)
        {
            return None;
        }
        let selected = bindings
            .choices?
            .target_groups
            .iter()
            .find(|selected| selected.restriction.0 == 1)?;
        let [crate::state::TargetRef::Object(attachment)] = selected.targets.as_slice() else {
            return None;
        };
        self.attached_object(*attachment)
    }

    /// A triggered ability of an Aura can refer to its enchanted creature as
    /// "it" and then target "another" creature. The target predicate's
    /// existing `exclude_source` bit records that relation; target offers use
    /// the Aura's live attachment as the object to omit.
    fn attached_subject_to_exclude(
        &self,
        ability: &vizier_content_magic::AbilityDefinition,
        source: &ObjectReference,
        predicate: &TargetPredicate,
    ) -> Option<vizier_core::ObjectId> {
        if !matches!(
            predicate,
            TargetPredicate::PermanentCharacteristics {
                exclude_source: true,
                ..
            }
        ) || ability.trigger.as_ref().is_none_or(|trigger| {
            trigger.subject != vizier_content_magic::TriggerSubject::AttachedObject
        }) {
            return None;
        }
        let ObjectReference::Live(aura) = source else {
            return None;
        };
        self.attached_object(*aura)
    }

    pub(super) fn targets_for_predicate(
        &self,
        predicate: &TargetPredicate,
        source_controller: PlayerId,
        source: &ObjectReference,
        variables: Option<
            &std::collections::BTreeMap<crate::state::VariableId, crate::state::GameInt>,
        >,
        context: super::query::TargetingContext,
        excluded_targets: &[crate::state::TargetRef],
    ) -> Vec<Target> {
        let mut candidates = self
            .active_game()
            .player_ring
            .iter()
            .copied()
            .map(Target::Player)
            .collect::<Vec<_>>();
        match predicate {
            TargetPredicate::PermanentOtherThanTarget { .. }
            | TargetPredicate::PermanentTypesOtherThanTarget { .. } => {
                candidates.extend(
                    self.objects_in(self.location(ZoneKind::Battlefield, None))
                        .iter()
                        .copied()
                        .map(Target::Object),
                );
            }
            TargetPredicate::CapturedCombatDamageGraveyardSpell => {
                if let Some((player, _)) = context.observation.damage() {
                    candidates.extend(
                        self.objects_in(self.location(ZoneKind::Graveyard, Some(player)))
                            .iter()
                            .copied()
                            .map(Target::Object),
                    );
                }
            }
            TargetPredicate::AnteCard => {
                if let Some(ante) = self.optional_location(ZoneKind::Ante, None) {
                    candidates.extend(self.objects_in(ante).iter().copied().map(Target::Object));
                }
            }
            TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype {
                zone: vizier_content_magic::AbilityZone::Library,
                ..
            }
            | TargetPredicate::SourceControllerZoneCardsWithAnySubtype {
                zone: vizier_content_magic::AbilityZone::Library,
                ..
            }
            | TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue {
                zone: vizier_content_magic::AbilityZone::Library,
                ..
            }
            | TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
                zone: vizier_content_magic::AbilityZone::Library,
                ..
            }
            | TargetPredicate::SourceControllerZoneCards {
                zone: vizier_content_magic::AbilityZone::Library,
                ..
            }
            | TargetPredicate::SourceControllerZoneCardsWithColors {
                zone: vizier_content_magic::AbilityZone::Library,
                ..
            } => candidates.extend(
                self.objects_in(self.location(ZoneKind::Library, Some(source_controller)))
                    .iter()
                    .copied()
                    .map(Target::Object),
            ),
            TargetPredicate::SourceControllerGraveyardCreatureWithMutate
            | TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype {
                zone: vizier_content_magic::AbilityZone::Graveyard,
                ..
            }
            | TargetPredicate::SourceControllerZoneCardsWithAnySubtype {
                zone: vizier_content_magic::AbilityZone::Graveyard,
                ..
            }
            | TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue {
                zone: vizier_content_magic::AbilityZone::Graveyard,
                ..
            }
            | TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
                zone: vizier_content_magic::AbilityZone::Graveyard,
                ..
            }
            | TargetPredicate::SourceControllerZoneCards {
                zone: vizier_content_magic::AbilityZone::Graveyard,
                ..
            }
            | TargetPredicate::SourceControllerZoneCardsWithColors {
                zone: vizier_content_magic::AbilityZone::Graveyard,
                ..
            } => candidates.extend(
                self.objects_in(self.location(ZoneKind::Graveyard, Some(source_controller)))
                    .iter()
                    .copied()
                    .map(Target::Object),
            ),
            TargetPredicate::ZoneCards {
                zone: vizier_content_magic::AbilityZone::Library,
                ..
            } => {
                for player in self.active_game().player_ring.iter().copied() {
                    candidates.extend(
                        self.objects_in(self.location(ZoneKind::Library, Some(player)))
                            .iter()
                            .copied()
                            .map(Target::Object),
                    );
                }
            }
            TargetPredicate::ZoneCards {
                zone: vizier_content_magic::AbilityZone::Graveyard,
                ..
            } => {
                for player in self.active_game().player_ring.iter().copied() {
                    candidates.extend(
                        self.objects_in(self.location(ZoneKind::Graveyard, Some(player)))
                            .iter()
                            .copied()
                            .map(Target::Object),
                    );
                }
            }
            TargetPredicate::TargetPlayerZoneCards {
                zone: vizier_content_magic::AbilityZone::Graveyard,
                ..
            } => {
                let players = context.target_player.map_or_else(
                    || self.active_game().player_ring.clone(),
                    |player| vec![player],
                );
                for player in players {
                    candidates.extend(
                        self.objects_in(self.location(ZoneKind::Graveyard, Some(player)))
                            .iter()
                            .copied()
                            .map(Target::Object),
                    );
                }
            }
            TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype { .. }
            | TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue { .. }
            | TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue { .. }
            | TargetPredicate::SourceControllerZoneCards { .. }
            | TargetPredicate::SourceControllerZoneCardsWithColors { .. }
            | TargetPredicate::ZoneCards { .. }
            | TargetPredicate::TargetPlayerZoneCards { .. } => {}
            _ => candidates.extend(
                self.objects_in(self.location(ZoneKind::Battlefield, None))
                    .iter()
                    .copied()
                    .chain(self.stack_objects())
                    .map(Target::Object),
            ),
        }
        candidates
            .into_iter()
            .filter(|target| {
                let target = target_reference(*target);
                !excluded_targets.contains(&target)
                    && super::query::target_matches_with_context(
                        *self,
                        predicate,
                        source_controller,
                        source,
                        variables,
                        &target,
                        context,
                    )
            })
            .collect()
    }
}

pub(super) fn excluded_announced_targets<'a>(
    choices: Option<&'a StackChoices>,
    predicate: &TargetPredicate,
) -> &'a [crate::state::TargetRef] {
    let TargetPredicate::PermanentTypesOtherThanTarget { target_group, .. } = predicate else {
        return &[];
    };
    choices
        .and_then(|choices| {
            choices
                .target_groups
                .iter()
                .find(|group| group.restriction.0 == u32::from(*target_group))
        })
        .map_or(&[], |group| group.targets.as_slice())
}

fn dependent_target_player(
    choices: Option<&StackChoices>,
    predicate: &TargetPredicate,
) -> Option<PlayerId> {
    let TargetPredicate::TargetPlayerZoneCards {
        player_target_group,
        ..
    } = predicate
    else {
        return None;
    };
    let choices = choices?;
    let selected = choices
        .target_groups
        .iter()
        .find(|selected| selected.restriction.0 == u32::from(*player_target_group))?;
    match selected.targets.as_slice() {
        [crate::state::TargetRef::Player(player)] => Some(*player),
        _ => None,
    }
}

/// A required distinct slot with one candidate rules that candidate out
/// of its earlier single-target group. Optional slots can always be empty.
fn restrict_single_distinct_recipient(
    targets: &[&vizier_content_magic::TargetGroupDefinition],
    groups: &mut [PendingTargetGroup],
) {
    for (index, target) in targets.iter().enumerate() {
        let (TargetPredicate::PermanentOtherThanTarget { target_group }
        | TargetPredicate::PermanentTypesOtherThanTarget { target_group, .. }) = target.predicate
        else {
            continue;
        };
        let id = u32::try_from(index + 1).expect("bounded ability target groups");
        let Some(group) = groups
            .iter()
            .find(|group| group.id == id && group.minimum == 1)
        else {
            continue;
        };
        let [only] = group.legal_targets.as_slice() else {
            continue;
        };
        let only = *only;
        if let Some(earlier) = groups
            .iter_mut()
            .find(|group| group.id == u32::from(target_group))
        {
            earlier.legal_targets.retain(|target| *target != only);
        }
    }
}

fn dependent_target_object(
    choices: Option<&StackChoices>,
    predicate: &TargetPredicate,
) -> Option<vizier_core::ObjectId> {
    let (TargetPredicate::PermanentTypesMatchingTarget { target_group, .. }
    | TargetPredicate::PermanentOtherThanTarget { target_group }
    | TargetPredicate::PermanentTypesOtherThanTarget { target_group, .. }
    | TargetPredicate::CreatureWithoutSharedTypesWithTarget { target_group }) = predicate
    else {
        return None;
    };
    let choices = choices?;
    let selected = choices
        .target_groups
        .iter()
        .find(|selected| selected.restriction.0 == u32::from(*target_group))?;
    match selected.targets.as_slice() {
        [crate::state::TargetRef::Object(object)] => Some(*object),
        _ => None,
    }
}
