use std::collections::BTreeMap;

use super::actions::{TargetOfferBindings, target_reference};
use super::query::RulesQuery;
use super::query_target_relations::{self as relations, SharedPlayer, shared_player};
use super::{PendingTargetGroup, Target};
use crate::state::{ObjectReference, StackChoices, VariableId, ZoneKind};
use vizier_content_magic::{
    AbilityDefinition, TargetPredicate, TargetPredicateInput, TargetRelation,
};
use vizier_core::PlayerId;
use vizier_engine::target_relation::{TargetGroupRelation, TargetGroupRule};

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

/// The slots of one chosen mode among the announced slots. Its program and
/// its relations number them from one; the announcement numbers the slots of
/// all chosen modes in one sequence (rule 601.2c). A spell without modes has
/// no span: the two numbers agree.
#[derive(Debug, Clone, Copy, Default)]
struct ModeSpan {
    first: usize,
    count: usize,
}

impl ModeSpan {
    /// The earlier choices of this mode under its own numbers, for a mode
    /// that is not the first one.
    fn localized(self, choices: Option<&StackChoices>) -> Option<StackChoices> {
        if self.first == 0 {
            return None;
        }
        crate::game::resolution_evaluation::mode_choices(choices?, self.first, self.count)
    }

    /// The announced number of a slot that the mode names.
    fn group(self, local: u16) -> u16 {
        local.saturating_add(u16::try_from(self.first).unwrap_or(u16::MAX))
    }

    fn announced(self, rule: TargetGroupRule) -> TargetGroupRule {
        let first = u32::try_from(self.first).unwrap_or(u32::MAX);
        match rule {
            TargetGroupRule::OtherThanGroup(local) => {
                TargetGroupRule::OtherThanGroup(local.saturating_add(first))
            }
            TargetGroupRule::ControlledByChosenOf(local) => {
                TargetGroupRule::ControlledByChosenOf(local.saturating_add(first))
            }
            TargetGroupRule::AtMostChosenOf(local) => {
                TargetGroupRule::AtMostChosenOf(local.saturating_add(first))
            }
            TargetGroupRule::Distinct
            | TargetGroupRule::Shared
            | TargetGroupRule::OnePerKey
            | TargetGroupRule::TotalAtMost(_) => rule,
        }
    }
}

/// The span of each announced slot, in the order of the chosen modes. Work is
/// linear in the slots of the chosen modes.
fn mode_spans(
    ability: &vizier_content_magic::AbilityDefinition,
    modes: Option<&[crate::state::ModeId]>,
) -> Vec<ModeSpan> {
    let (Some(choice), Some(modes)) = (ability.announcement_mode_choice(), modes) else {
        return Vec::new();
    };
    let mut spans = Vec::new();
    for selected in modes {
        let Some(mode) = choice.modes.iter().find(|mode| mode.ordinal == selected.0) else {
            continue;
        };
        let span = ModeSpan {
            first: spans.len(),
            count: mode.targets.len(),
        };
        spans.extend(std::iter::repeat_n(span, span.count));
    }
    spans
}

/// The player of each group of players is none that an earlier group chose:
/// each chosen mode targets a different player.
fn different_players(groups: &mut [PendingTargetGroup]) {
    let mut earlier = Vec::new();
    for group in groups {
        if !group
            .legal_targets
            .iter()
            .all(|target| matches!(target, Target::Player(_)))
        {
            continue;
        }
        group
            .relations
            .extend(earlier.iter().map(|other| TargetGroupRelation {
                rule: TargetGroupRule::OtherThanGroup(*other),
                members: Vec::new(),
            }));
        earlier.push(group.id);
    }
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
        let spans = mode_spans(ability, bindings.modes);
        let scaled_target_count = chosen_target_count(ability, bindings.variables);
        let mut groups = targets
            .iter()
            .copied()
            .enumerate()
            .filter_map(|(index, group)| {
                // A slot of a mode names the slots of its own mode, from one.
                let span = spans.get(index).copied().unwrap_or_default();
                let local = span.localized(bindings.choices);
                let bindings = TargetOfferBindings {
                    choices: local.as_ref().or(bindings.choices),
                    ..bindings
                };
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
                // A group with a computed count stays when the count is zero,
                // because the body reads the group by its position.
                // A count that the targets equal sets both bounds.
                let mut minimum = minimum;
                let exact = relations::stated(&group.predicate).find_map(|relation| {
                    if let TargetRelation::ExactCount(count) = relation {
                        self.target_group_count(count, source_controller, source, &bindings)
                    } else if relation == &TargetRelation::AdditionalPerKick {
                        // A card in hand has no kicker record. The election is
                        // part of this cast, including an election of zero.
                        let kicks = bindings.choices.map_or(0, |choices| choices.times_kicked);
                        Some(minimum.saturating_add(kicks))
                    } else {
                        None
                    }
                });
                if let Some(exact) = exact {
                    minimum = exact;
                    maximum = maximum.min(exact);
                }
                let (stated, counted) =
                    if let TargetPredicate::UpToCount { count, inner } = &group.predicate {
                        if let Some(most) =
                            self.target_group_count(count, source_controller, source, &bindings)
                        {
                            maximum = maximum.min(most);
                        }
                        (inner.as_ref(), true)
                    } else {
                        (&group.predicate, exact.is_some())
                    };
                (maximum != 0 || counted).then(|| {
                    let predicate = stated.individual();
                    let shared = shared_player(stated);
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
                        &excluded_announced_targets(bindings.choices, stated),
                    );
                    if let Some(host) =
                        self.attachment_host_to_exclude(ability, index - span.first, &bindings)
                    {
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
                    let candidate_partitions = shared.map_or_else(Vec::new, |shared| {
                        self.player_partitions(&legal_targets, shared)
                    });
                    let relations = relations::stated(stated)
                        .filter(|relation| {
                            !matches!(
                                relation,
                                TargetRelation::ExactCount(_) | TargetRelation::AdditionalPerKick
                            )
                        })
                        .map(|relation| {
                            let mut held =
                                self.target_relation(relation, &legal_targets, |input| {
                                    let number = self.target_group_count(
                                        input,
                                        source_controller,
                                        source,
                                        &bindings,
                                    );
                                    number.map(i64::from)
                                });
                            held.rule = span.announced(held.rule);
                            held
                        })
                        .collect();
                    let mut offer = PendingTargetGroup {
                        id: u32::try_from(index + 1).expect("bounded ability target groups"),
                        minimum,
                        maximum,
                        ordered: false,
                        allow_repeated: !group.distinct,
                        legal_targets,
                        candidate_partitions,
                        relations,
                    };
                    if shared.is_some() && offer.candidate_partitions.is_empty() {
                        offer.legal_targets.clear();
                    }
                    super::target_selection::restrict_offer_to_partitions(&mut offer);
                    relations::restrict(&mut offer);
                    offer
                })
            })
            .collect::<Vec<_>>();
        if targets.len() > 1 {
            restrict_single_distinct_recipient(&targets, &spans, &mut groups);
        }
        if ability
            .traits
            .contains(&vizier_content_magic::AbilityTrait::ModesTargetDifferentPlayers)
        {
            different_players(&mut groups);
        }
        crate::game::opponent_target_groups::expand(*self, &targets, source_controller, groups)
    }

    /// The number that a computed count of targets states, or none while X is
    /// not chosen. A program that gives no number admits no target.
    fn target_group_count(
        &self,
        count: &TargetPredicateInput,
        controller: PlayerId,
        source: &ObjectReference,
        bindings: &TargetOfferBindings<'_>,
    ) -> Option<u32> {
        let value = match count {
            TargetPredicateInput::ChosenX => bindings.variables?.get(&VariableId(0))?.get(),
            TargetPredicateInput::Counted { program, register } => {
                super::condition_program::count(*self, *program, *register, source, controller)
                    .unwrap_or(0)
            }
            TargetPredicateInput::EventAmount => bindings.observation.event_amount().unwrap_or(0),
            TargetPredicateInput::SourceTimesKicked => {
                let object = match source {
                    ObjectReference::Live(object) => self.object(*object),
                    ObjectReference::LastKnown(known) => {
                        self.last_known(*known).map(|known| &known.object)
                    }
                };
                object.map_or(0, |object| {
                    i64::from(super::kicker_record::times_kicked(object))
                })
            }
            TargetPredicateInput::ScaledX { times, plus } => bindings
                .variables?
                .get(&VariableId(0))?
                .get()
                .saturating_mul(i64::from(*times))
                .saturating_add(i64::from(*plus)),
            TargetPredicateInput::Source
            | TargetPredicateInput::Controller
            | TargetPredicateInput::SourceSuccessor
            | TargetPredicateInput::EventSuccessor
            | TargetPredicateInput::DefendingPlayer
            | TargetPredicateInput::ActivePlayer
            | TargetPredicateInput::EventObject(_)
            | TargetPredicateInput::ControllerGraveyardSize
            | TargetPredicateInput::EventPlayer
            | TargetPredicateInput::Subtype(_) => 0,
        };
        Some(u32::try_from(value.max(0)).unwrap_or(u32::MAX))
    }

    /// One set of candidates for each player, so that a proposed answer is
    /// inside one set.
    fn player_partitions(&self, candidates: &[Target], shared: SharedPlayer) -> Vec<Vec<Target>> {
        let mut partitions = std::collections::BTreeMap::new();
        for target in candidates {
            let Target::Object(object) = target else {
                continue;
            };
            let player = match shared {
                SharedPlayer::Controller => self.current_controller(*object).ok().flatten(),
                SharedPlayer::Owner => self.owner(*object),
            };
            if let Some(player) = player {
                partitions
                    .entry(player)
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

    /// The objects of the zones that a domain names. The domains of one
    /// predicate name each zone once.
    fn push_domain_candidates(
        &self,
        domain: vizier_content_magic::TargetObjectDomain,
        controller: PlayerId,
        candidates: &mut Vec<Target>,
    ) {
        use vizier_content_magic::TargetObjectDomain as Domain;
        let mut zone = |kind, player| {
            candidates.extend(
                self.objects_in(self.location(kind, player))
                    .iter()
                    .copied()
                    .map(Target::Object),
            );
        };
        match domain {
            Domain::Permanent => zone(ZoneKind::Battlefield, None),
            Domain::Exile => zone(ZoneKind::Exile, None),
            Domain::ControllerGraveyard => zone(ZoneKind::Graveyard, Some(controller)),
            Domain::Graveyard => {
                for player in self.active_game().player_ring.iter().copied() {
                    zone(ZoneKind::Graveyard, Some(player));
                }
            }
            Domain::Spell => {
                candidates.extend(self.stack_objects().iter().copied().map(Target::Object));
            }
            // No kind of a union names these.
            Domain::SpellOrPermanent
            | Domain::PermanentOrPlayer
            | Domain::PermanentOrOpponent
            | Domain::AnyPermanentOrPlayer
            | Domain::AnyPermanentOrOpponent
            | Domain::ExiledWithSource
            | Domain::CommanderIdentity => {}
        }
    }

    fn try_fast_static_free_targets(
        &self,
        predicate: &TargetPredicate,
        source_controller: PlayerId,
        source: &ObjectReference,
        excluded_targets: &[crate::state::TargetRef],
    ) -> Option<Vec<Target>> {
        use vizier_content_magic::{RegionCardType, TargetObjectDomain};
        use vizier_rules::ObjectPredicate;
        if !excluded_targets.is_empty()
            || !self.has_static_free_battlefield()
            || self.reference_object(source).is_none()
            || !self.active_game().players.values().all(|player| {
                player
                    .designations
                    .iter()
                    .all(|d| self.characteristic_rules.history_only(d.kind))
            })
        {
            return None;
        }
        let check_plain_perm =
            |object: vizier_core::ObjectId| -> Option<&vizier_content_magic::TypeLine> {
                let state = self.object(object)?;
                let crate::state::ObjectRole::Permanent(perm) = &state.role else {
                    return None;
                };
                if perm.phased_out {
                    return None;
                }
                let card = state.representation.card_like()?;
                if card.copy.is_some() || card.face.face_down.is_some() {
                    return None;
                }
                self.pack
                    .catalog()
                    .face(card.face.face)
                    .map(|f| &f.type_line)
            };
        let battlefield = self.objects_in(self.location(ZoneKind::Battlefield, None));
        let mut out = Vec::new();
        match predicate {
            TargetPredicate::Any => {
                for &player in &self.active_game().player_ring {
                    if self.player_is_playing(player) {
                        out.push(Target::Player(player));
                    }
                }
                let damageable = self.pack.damageable_types();
                for &object in battlefield {
                    let type_line = check_plain_perm(object)?;
                    if damageable
                        .iter()
                        .flatten()
                        .any(|ct| type_line.card_types.contains(ct))
                    {
                        out.push(Target::Object(object));
                    }
                }
                Some(out)
            }
            TargetPredicate::PermanentTypes(types) => {
                for &object in battlefield {
                    let type_line = check_plain_perm(object)?;
                    if types.iter().any(|ct| type_line.card_types.contains(ct)) {
                        out.push(Target::Object(object));
                    }
                }
                Some(out)
            }
            TargetPredicate::Permanent => {
                for &object in battlefield {
                    let _ = check_plain_perm(object)?;
                    out.push(Target::Object(object));
                }
                Some(out)
            }
            TargetPredicate::Player => {
                for &player in &self.active_game().player_ring {
                    if self.player_is_playing(player) {
                        out.push(Target::Player(player));
                    }
                }
                Some(out)
            }
            TargetPredicate::OpponentPlayer => {
                for &player in &self.active_game().player_ring {
                    if self.player_is_playing(player)
                        && self.players_are_opponents(source_controller, player)
                    {
                        out.push(Target::Player(player));
                    }
                }
                Some(out)
            }
            TargetPredicate::CreatureOrPlaneswalker => {
                let creature = self.pack.creature_type();
                let pw = self.pack.planeswalker_type();
                for &object in battlefield {
                    let type_line = check_plain_perm(object)?;
                    if creature.is_some_and(|c| type_line.card_types.contains(&c))
                        || pw.is_some_and(|p| type_line.card_types.contains(&p))
                    {
                        out.push(Target::Object(object));
                    }
                }
                Some(out)
            }
            TargetPredicate::ObjectMatching {
                domain:
                    domain @ (TargetObjectDomain::Permanent | TargetObjectDomain::PermanentOrPlayer),
                predicate: ObjectPredicate::CardTypes(mask),
                inputs,
            } if inputs.is_empty() => {
                if *domain == TargetObjectDomain::PermanentOrPlayer {
                    for &player in &self.active_game().player_ring {
                        if self.player_is_playing(player) {
                            out.push(Target::Player(player));
                        }
                    }
                }
                let damageable = self.pack.damageable_types();
                for &object in battlefield {
                    let type_line = check_plain_perm(object)?;
                    if *domain == TargetObjectDomain::PermanentOrPlayer
                        && !damageable
                            .iter()
                            .flatten()
                            .any(|ct| type_line.card_types.contains(ct))
                    {
                        continue;
                    }
                    if RegionCardType::ALL
                        .into_iter()
                        .filter(|kind| kind.runtime_bit() & mask != 0)
                        .filter_map(|kind| self.pack.region_card_type_id(kind))
                        .any(|ct| type_line.card_types.contains(&ct))
                    {
                        out.push(Target::Object(object));
                    }
                }
                Some(out)
            }
            _ => None,
        }
    }

    /// Fast O(1) legality validation of one chosen target for a single-group
    /// simple targeting ability on a static-free battlefield. Returns
    /// `Some(Ok(group_id))` when legal, `Some(Err(()))` when illegal, or `None`
    /// to fall back to full `legal_target_groups_for_subject_with_choices`.
    pub(super) fn try_fast_single_target_legal(
        &self,
        ability: &vizier_content_magic::AbilityDefinition,
        source_controller: PlayerId,
        source: &ObjectReference,
        target: &crate::state::TargetRef,
    ) -> Option<Result<u32, ()>> {
        use vizier_content_magic::{RegionCardType, TargetObjectDomain};
        use vizier_rules::ObjectPredicate;
        if ability.announcement_mode_choice().is_some()
            || chosen_target_count(ability, None).is_some()
            || ability.trigger.is_some()
            || !self.has_static_free_battlefield()
            || self.reference_object(source).is_none()
            || !self.active_game().players.values().all(|player| {
                player
                    .designations
                    .iter()
                    .all(|d| self.characteristic_rules.history_only(d.kind))
            })
        {
            return None;
        }
        let [group] = ability.targets.as_slice() else {
            return None;
        };
        if group.chooser != vizier_content_magic::TargetChooser::AbilityController
            || group.minimum != 1
            || group.maximum != 1
            || !group.distinct
            || group.maximum_source_counter.is_some()
            || matches!(group.predicate, TargetPredicate::UpToCount { .. })
            || relations::stated(&group.predicate).next().is_some()
            || shared_player(&group.predicate).is_some()
        {
            return None;
        }
        let predicate = group.predicate.individual();
        let battlefield = self.location(ZoneKind::Battlefield, None);
        let perm_type_line =
            |object: vizier_core::ObjectId| -> Option<Option<&vizier_content_magic::TypeLine>> {
                let Some(state) = self.object(object) else {
                    return Some(None);
                };
                if state.location != battlefield {
                    return Some(None);
                }
                let crate::state::ObjectRole::Permanent(perm) = &state.role else {
                    return Some(None);
                };
                if perm.phased_out {
                    return Some(None);
                }
                let card = state.representation.card_like()?;
                if card.copy.is_some() || card.face.face_down.is_some() {
                    return None;
                }
                Some(
                    self.pack
                        .catalog()
                        .face(card.face.face)
                        .map(|f| &f.type_line),
                )
            };
        let legal = match (predicate, target) {
            (TargetPredicate::Any, crate::state::TargetRef::Object(o)) => {
                let Some(tl) = perm_type_line(*o)? else {
                    return Some(Err(()));
                };
                self.pack
                    .damageable_types()
                    .iter()
                    .flatten()
                    .any(|ct| tl.card_types.contains(ct))
            }
            (TargetPredicate::PermanentTypes(types), crate::state::TargetRef::Object(o)) => {
                let Some(tl) = perm_type_line(*o)? else {
                    return Some(Err(()));
                };
                types.iter().any(|ct| tl.card_types.contains(ct))
            }
            (TargetPredicate::Permanent, crate::state::TargetRef::Object(o)) => {
                perm_type_line(*o)?.is_some()
            }
            (
                TargetPredicate::Any | TargetPredicate::Player,
                crate::state::TargetRef::Player(p),
            ) => self.player_is_playing(*p),
            (TargetPredicate::OpponentPlayer, crate::state::TargetRef::Player(p)) => {
                self.player_is_playing(*p) && self.players_are_opponents(source_controller, *p)
            }
            (
                TargetPredicate::Permanent | TargetPredicate::PermanentTypes(_),
                crate::state::TargetRef::Player(_),
            )
            | (
                TargetPredicate::Player | TargetPredicate::OpponentPlayer,
                crate::state::TargetRef::Object(_),
            ) => false,
            (
                TargetPredicate::ObjectMatching {
                    domain: TargetObjectDomain::Permanent,
                    predicate: ObjectPredicate::CardTypes(mask),
                    inputs,
                },
                crate::state::TargetRef::Object(o),
            ) if inputs.is_empty() => {
                let Some(tl) = perm_type_line(*o)? else {
                    return Some(Err(()));
                };
                RegionCardType::ALL
                    .into_iter()
                    .filter(|kind| kind.runtime_bit() & mask != 0)
                    .filter_map(|kind| self.pack.region_card_type_id(kind))
                    .any(|ct| tl.card_types.contains(&ct))
            }
            (
                TargetPredicate::ObjectMatching {
                    domain: TargetObjectDomain::Permanent,
                    predicate: ObjectPredicate::CardTypes(_),
                    inputs,
                },
                crate::state::TargetRef::Player(_),
            ) if inputs.is_empty() => false,
            (
                TargetPredicate::ObjectMatching {
                    domain: TargetObjectDomain::PermanentOrPlayer,
                    predicate: ObjectPredicate::CardTypes(_),
                    inputs,
                },
                crate::state::TargetRef::Player(p),
            ) if inputs.is_empty() => self.player_is_playing(*p),
            (
                TargetPredicate::ObjectMatching {
                    domain: TargetObjectDomain::PermanentOrPlayer,
                    predicate: ObjectPredicate::CardTypes(mask),
                    inputs,
                },
                crate::state::TargetRef::Object(o),
            ) if inputs.is_empty() => {
                let Some(tl) = perm_type_line(*o)? else {
                    return Some(Err(()));
                };
                self.pack
                    .damageable_types()
                    .iter()
                    .flatten()
                    .any(|ct| tl.card_types.contains(ct))
                    && RegionCardType::ALL
                        .into_iter()
                        .filter(|kind| kind.runtime_bit() & mask != 0)
                        .filter_map(|kind| self.pack.region_card_type_id(kind))
                        .any(|ct| tl.card_types.contains(&ct))
            }
            _ => return None,
        };
        Some(if legal { Ok(1) } else { Err(()) })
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
        if let Some(fast) = self.try_fast_static_free_targets(
            predicate,
            source_controller,
            source,
            excluded_targets,
        ) {
            if !crate::state::verifying_memos() {
                return fast;
            }
            let reference = self.targets_for_predicate_slow(
                predicate,
                source_controller,
                source,
                variables,
                context,
                excluded_targets,
            );
            assert_eq!(
                fast, reference,
                "fast static-free target enumeration disagreed with full predicate scan"
            );
            return fast;
        }
        self.targets_for_predicate_slow(
            predicate,
            source_controller,
            source,
            variables,
            context,
            excluded_targets,
        )
    }

    fn targets_for_predicate_slow(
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
        // One reading of each computed bound serves every candidate.
        let bounded = super::query_target_bounds::read(
            *self,
            predicate,
            source_controller,
            source,
            variables,
            context.observation,
        );
        let predicate = bounded.as_ref().unwrap_or(predicate);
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
            TargetPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Exile,
                ..
            } => self.push_domain_candidates(
                vizier_content_magic::TargetObjectDomain::Exile,
                source_controller,
                &mut candidates,
            ),
            // Linear in the source's exile record (CR 607.2a), not all of exile.
            TargetPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::ExiledWithSource,
                ..
            } => {
                if let Some(cards) =
                    super::evaluator::RuntimeQueries::cards_exiled_with(self, source)
                {
                    candidates.extend(cards.into_iter().filter_map(|card| match card {
                        ObjectReference::Live(id) => Some(Target::Object(id)),
                        ObjectReference::LastKnown(_) => None,
                    }));
                }
            }
            TargetPredicate::KindsMatching { kinds, .. } => {
                for (domain, _) in kinds {
                    self.push_domain_candidates(*domain, source_controller, &mut candidates);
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
            TargetPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::ControllerGraveyard,
                ..
            }
            | TargetPredicate::SourceControllerGraveyardCreatureWithMutate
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
            TargetPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Graveyard,
                ..
            }
            | TargetPredicate::ZoneCards {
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
                    || self.active_game().player_ring.to_vec(),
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
                    .chain(self.stack_objects().iter().copied())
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

    /// Short-circuiting existence check for a single simple mandatory target
    /// group (`minimum == 1`, no relations/partitions/bounds), avoiding full
    /// battlefield scans when the first matching player or permanent suffices.
    pub(super) fn simple_single_group_has_legal_target(
        &self,
        ability: &vizier_content_magic::AbilityDefinition,
        source_controller: PlayerId,
        source: &ObjectReference,
    ) -> Option<bool> {
        if ability.announcement_mode_choice().is_some()
            || chosen_target_count(ability, None).is_some()
            || ability.trigger.is_some()
        {
            return None;
        }
        let [group] = ability.targets.as_slice() else {
            return None;
        };
        if group.chooser != vizier_content_magic::TargetChooser::AbilityController
            || group.minimum != 1
            || group.maximum == 0
            || group.maximum_source_counter.is_some()
            || matches!(group.predicate, TargetPredicate::UpToCount { .. })
            || relations::stated(&group.predicate).next().is_some()
            || shared_player(&group.predicate).is_some()
        {
            return None;
        }
        let predicate = group.predicate.individual();
        // The short scan below visits only the battlefield and stack.
        // A union can have its sole legal target in exile or a graveyard.
        if let TargetPredicate::KindsMatching { kinds, .. } = predicate
            && kinds.iter().any(|(domain, _)| {
                use vizier_content_magic::TargetObjectDomain::{Permanent, Spell};
                !matches!(domain, Permanent | Spell)
            })
        {
            return None;
        }
        if matches!(
            predicate,
            TargetPredicate::PermanentOtherThanTarget { .. }
                | TargetPredicate::PermanentTypesOtherThanTarget { .. }
                | TargetPredicate::CapturedCombatDamageGraveyardSpell
                | TargetPredicate::AnteCard
                | TargetPredicate::ObjectMatching { .. }
                | TargetPredicate::SourceControllerGraveyardCreatureWithMutate
                | TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype { .. }
                | TargetPredicate::SourceControllerZoneCardsWithAnySubtype { .. }
                | TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue { .. }
                | TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue { .. }
                | TargetPredicate::SourceControllerZoneCards { .. }
                | TargetPredicate::SourceControllerZoneCardsWithColors { .. }
                | TargetPredicate::ZoneCards { .. }
                | TargetPredicate::TargetPlayerZoneCards { .. }
        ) {
            return None;
        }
        let bounded = super::query_target_bounds::read(
            *self,
            predicate,
            source_controller,
            source,
            None,
            super::query::TargetObservation::default(),
        );
        let predicate = bounded.as_ref().unwrap_or(predicate);
        let context = super::query::TargetingContext {
            teamwork_paid: false,
            observation: super::query::TargetObservation::default(),
            gift_promised: false,
            ability_kind: Some(ability.kind),
            source_colors: None,
            source_controller: Some(source_controller),
            target_player: None,
            matching_target: None,
        };
        for &player in &self.active_game().player_ring {
            let target = crate::state::TargetRef::Player(player);
            if super::query::target_matches_with_context(
                *self,
                predicate,
                source_controller,
                source,
                None,
                &target,
                context,
            ) {
                return Some(true);
            }
        }
        for &object in self
            .objects_in(self.location(ZoneKind::Battlefield, None))
            .iter()
            .chain(self.stack_objects().iter())
        {
            let target = crate::state::TargetRef::Object(object);
            if super::query::target_matches_with_context(
                *self,
                predicate,
                source_controller,
                source,
                None,
                &target,
                context,
            ) {
                return Some(true);
            }
        }
        Some(false)
    }
}

pub(super) fn excluded_announced_targets(
    choices: Option<&StackChoices>,
    predicate: &TargetPredicate,
) -> Vec<crate::state::TargetRef> {
    let mut groups = relations::stated(predicate)
        .filter_map(other_than_group)
        .collect::<Vec<_>>();
    if let TargetPredicate::PermanentTypesOtherThanTarget { target_group, .. } =
        predicate.individual()
    {
        groups.push(*target_group);
    }
    let Some(choices) = choices else {
        return Vec::new();
    };
    choices
        .target_groups
        .iter()
        .filter(|group| {
            groups
                .iter()
                .any(|other| group.restriction.0 == u32::from(*other))
        })
        .flat_map(|group| group.targets.iter().cloned())
        .collect()
}

fn other_than_group(relation: &TargetRelation<TargetPredicateInput>) -> Option<u16> {
    match relation {
        TargetRelation::OtherThanTargets { target_group } => Some(*target_group),
        TargetRelation::ExactCount(_)
        | TargetRelation::AdditionalPerKick
        | TargetRelation::DifferentNames
        | TargetRelation::DifferentControllers
        | TargetRelation::DifferentOwners
        | TargetRelation::DifferentManaValues
        | TargetRelation::DifferentPowers
        | TargetRelation::SharedCardType
        | TargetRelation::SharedCreatureType
        | TargetRelation::OneOfEachCardType
        | TargetRelation::OneOfEachColor
        | TargetRelation::AtAnnouncement
        | TargetRelation::TotalAtMost { .. }
        | TargetRelation::ControlledByTargetPlayer { .. }
        | TargetRelation::SharesTypeWithTargets { .. }
        | TargetRelation::AttachedToTargets { .. }
        | TargetRelation::AtMostTargets { .. } => None,
    }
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

/// What a required later group leaves no completion for, removed from the
/// earlier group. Optional slots can always be empty.
fn restrict_single_distinct_recipient(
    targets: &[&vizier_content_magic::TargetGroupDefinition],
    spans: &[ModeSpan],
    groups: &mut [PendingTargetGroup],
) {
    for (index, target) in targets.iter().enumerate() {
        let mut others = relations::stated(&target.predicate)
            .filter_map(other_than_group)
            .collect::<Vec<_>>();
        if let TargetPredicate::PermanentOtherThanTarget { target_group }
        | TargetPredicate::PermanentTypesOtherThanTarget { target_group, .. } =
            target.predicate.individual()
        {
            others.push(*target_group);
        }
        let span = spans.get(index).copied().unwrap_or_default();
        for other in &mut others {
            *other = span.group(*other);
        }
        let id = u32::try_from(index + 1).expect("bounded ability target groups");
        let Some(position) = groups
            .iter()
            .position(|group| group.id == id && group.minimum == 1)
        else {
            continue;
        };
        remove_without_seat(groups, position, &others);
        if too_few_others(groups, position, &others) {
            groups[position].legal_targets.clear();
            continue;
        }
        let [only] = groups[position].legal_targets.as_slice() else {
            continue;
        };
        let only = *only;
        for other in others {
            if let Some(earlier) = groups
                .iter_mut()
                .find(|group| group.id == u32::from(other) && group.maximum == 1)
            {
                earlier.legal_targets.retain(|target| *target != only);
            }
        }
    }
}

/// "A third target creature" needs three of them: the slot and each earlier
/// slot that it differs from take one each.
fn too_few_others(groups: &[PendingTargetGroup], position: usize, others: &[u16]) -> bool {
    let mut candidates = groups[position]
        .legal_targets
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    let mut needed = 1;
    for group in groups {
        if group.minimum == 1
            && group.maximum == 1
            && others.iter().any(|other| group.id == u32::from(*other))
        {
            needed += 1;
            candidates.extend(group.legal_targets.iter().copied());
        }
    }
    candidates.len() < needed
}

/// "Target creature that player controls": the earlier slot can name only a
/// player for whom this slot has a candidate. The same holds for a number
/// that bounds this slot: it can name only a target that some candidate fits.
fn remove_without_seat(groups: &mut [PendingTargetGroup], position: usize, others: &[u16]) {
    use vizier_engine::target_relation::TargetGroupRule as Rule;
    let Some((relation, named, at_most)) =
        groups[position]
            .relations
            .iter()
            .find_map(|relation| match relation.rule {
                Rule::ControlledByChosenOf(named) => Some((relation, named, false)),
                Rule::AtMostChosenOf(named) => Some((relation, named, true)),
                Rule::Distinct
                | Rule::Shared
                | Rule::OnePerKey
                | Rule::TotalAtMost(_)
                | Rule::OtherThanGroup(_) => None,
            })
    else {
        return;
    };
    // A member holds a seat, or each type of a permanent.
    let held = relation
        .members
        .iter()
        .map(|(member, values)| (*member, values.clone()))
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut of_value = std::collections::BTreeMap::<i64, usize>::new();
    let candidates = groups[position]
        .legal_targets
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    for candidate in &candidates {
        for value in held.get(candidate).into_iter().flatten() {
            *of_value.entry(*value).or_default() += 1;
        }
    }
    let excluded = others.iter().any(|other| u32::from(*other) == named);
    if let Some(earlier) = groups
        .iter_mut()
        .find(|group| group.id == named && group.maximum == 1)
    {
        earlier.legal_targets.retain(|target| {
            let itself = usize::from(excluded && candidates.contains(target));
            held.get(target).into_iter().flatten().any(|value| {
                let fitting = if at_most {
                    of_value.range(..=*value).map(|(_, count)| *count).sum()
                } else {
                    of_value.get(value).copied().unwrap_or(0)
                };
                fitting > itself
            })
        });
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
