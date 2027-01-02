use super::RulesQuery;
use crate::game::evaluator::{
    CastOriginRead, QualityValue, RuntimeLookup, RuntimeQueries, RuntimeRegionObjects, StackTargets,
};
use crate::game::query::{
    attached_object_for_reference, object_has_original_expansion, region_zone,
};
use crate::state::{
    BLOCKED_SINCE_UPKEEP_DESIGNATION, CardSubstrate, ObjectLocation, ObjectReference, ObjectRole,
    RelationEndpoint, RelationKind, TypedValue, ZoneKind,
};
use std::collections::BTreeSet;
use vizier_content_magic::{BasicLandType, ExpansionCode, ManaColor};
use vizier_core::PlayerId;
use vizier_rules::{CardProperty, RegionKind};

#[cfg(test)]
#[path = "query_context_runtime_aura_tests.rs"]
pub(in crate::game) mod aura_tests;

#[path = "query_hand_size.rs"]
mod hand_size;

#[path = "query_opponents.rs"]
mod opponents;

#[path = "query_keyword_family.rs"]
mod keyword_families;
#[path = "query_object_qualities.rs"]
mod qualities;

/// The names one object has. Only a split card and a fused spell have two, and
/// an object with no name has none.
pub(in crate::game) type CardNames = [Option<vizier_content_magic::CardNameId>; 2];

/// The players of a ring, the active player first when they are among them.
fn from_active(mut players: Vec<PlayerId>, active: Option<PlayerId>) -> Vec<PlayerId> {
    if let Some(active) = active
        && let Some(index) = players.iter().position(|player| *player == active)
    {
        players.rotate_left(index);
    }
    players
}

impl RulesQuery<'_> {
    /// The names of an object, current or last known (rules 201.2a, 708.2a and
    /// 709.4).
    pub(in crate::game) fn object_card_names(
        &self,
        reference: &ObjectReference,
    ) -> Option<CardNames> {
        let object = self.reference_object(reference)?;
        let card = object.representation.card_like();
        let current_name = match reference {
            ObjectReference::Live(object) => {
                self.current_characteristics_shared(*object).ok()?.name
            }
            ObjectReference::LastKnown(known) => self.last_known(*known)?.characteristics.name,
        };
        // The name field of the listed characteristics of a face-down object is
        // only a placeholder (rule 708.2a). An effect can still give it a name.
        if let Some(rule) = card.and_then(|card| card.face.face_down) {
            let listed = self.characteristic_rules.face_down_values(rule)?.name;
            return Some([(current_name != listed).then_some(current_name), None]);
        }
        // A copy of a face-down object takes the listed characteristics, which
        // have no name (rule 708.2a). Their name field is only a placeholder.
        if card
            .and_then(|card| card.copy.as_ref())
            .is_some_and(|copy| {
                copy.copiable.name == current_name
                    && self
                        .characteristic_rules
                        .is_face_down_values(&copy.copiable)
            })
        {
            return Some([None, None]);
        }
        let catalog = self.pack.catalog();
        if let Some(card) = card
            && card.copy.is_none()
            // A token has no face row in a match pack: ask for the card first.
            && let Some(definition) = card.card_definition()
            && catalog.face(card.face.face)?.name == current_name
            && let Some([left, right]) = self.pack.split_halves(definition)
            && (!matches!(object.role, ObjectRole::Spell(_))
                || self.pack.fused_face(definition) == Some(card.face.face))
        {
            // A split card in a zone and a fused spell each have both half names.
            return Some([left, right].map(|half| catalog.face(half).map(|face| face.name)));
        }
        Some([Some(current_name), None])
    }

    /// Activation gates can stop at their minimum. Numeric expressions
    /// require the exact cardinality, including all types of multitype cards.
    pub(in crate::game) fn player_graveyard_types(
        &self,
        player: PlayerId,
        minimum: Option<i64>,
    ) -> Option<i64> {
        let location = self.optional_location(ZoneKind::Graveyard, Some(player))?;
        self.graveyard_type_count(self.objects_in(location).iter().copied(), minimum)
    }

    pub(in crate::game) fn graveyard_type_count(
        &self,
        cards: impl Iterator<Item = vizier_core::ObjectId>,
        minimum: Option<i64>,
    ) -> Option<i64> {
        let mut types = std::collections::BTreeSet::new();
        let minimum = minimum.map_or(Some(usize::MAX), |n| usize::try_from(n).ok())?;
        for id in cards {
            let card = self.object(id)?;
            if matches!(card.role, crate::state::ObjectRole::ZoneCard) {
                let current = self.current_characteristics_shared(id).ok()?;
                types.extend(current.type_line.card_types.iter().copied());
                if types.len() >= minimum {
                    break;
                }
            }
        }
        i64::try_from(types.len()).ok()
    }

    /// Apply a player predicate to the ring and subtract the activator's
    /// team once. A pairwise opponent check would scan the teams per player.
    pub(in crate::game) fn count_matching_opponents(
        &self,
        player: PlayerId,
        matches: impl Fn(&crate::state::PlayerState) -> bool,
    ) -> Option<i64> {
        self.player(player)?;
        let game = self.active_game();
        opponents::count(
            player,
            &game.player_ring,
            game.teams.values().map(|team| team.members.as_slice()),
            |candidate| {
                self.player(candidate).is_some_and(|state| {
                    matches!(
                        state.participation,
                        crate::state::PlayerParticipation::Playing
                    ) && matches(state)
                })
            },
        )
    }
}

impl RuntimeQueries for RulesQuery<'_> {
    fn player_graveyard_card_count(&self, player: vizier_core::PlayerId) -> Option<i64> {
        crate::state::characteristics::controller_counts::graveyard_cards(
            self.state,
            self.address().game,
            player,
        )
        .ok()
    }

    fn control_exchange_possible(&self, objects: &[ObjectReference]) -> Option<bool> {
        crate::game::game_action::exchange_sides(*self, objects)
            .ok()
            .map(|sides| sides.is_some())
    }

    fn object_incarnation(&self, object: &ObjectReference) -> Option<vizier_core::ObjectId> {
        self.reference_object(object).map(|object| object.id)
    }

    fn object_cast_test(
        &self,
        object: &ObjectReference,
        test: vizier_content_magic::CastTest,
    ) -> Option<bool> {
        if test.fact == vizier_content_magic::CastFact::SnowManaOfOwnColorSpent {
            return crate::game::mana_spent::snow_of_own_color_spent(*self, object)
                .map(|holds| holds != test.negated);
        }
        let role = &self.reference_object(object)?.role;
        let record = crate::game::cast_record::CastRecord::from_role(role);
        let Some(record) = record else {
            return Some(test.negated);
        };
        Some(crate::game::cast_record::holds(
            *self,
            Some(record),
            None,
            record.caster(),
            test,
        ))
    }

    fn plane_cards(&self, cards: &[ObjectReference]) -> Option<Vec<ObjectReference>> {
        Some(
            cards
                .iter()
                .filter(|card| match card {
                    ObjectReference::Live(id) => {
                        crate::game::variant_deck::is_plane_card(*self, *id)
                    }
                    ObjectReference::LastKnown(_) => false,
                })
                .cloned()
                .collect(),
        )
    }

    fn entering_matches(
        &self,
        objects: &[ObjectReference],
        owners_control: bool,
        predicate: &vizier_rules::ObjectPredicate,
        inputs: &[crate::game::evaluator::PredicateInput<'_>],
        substitutions: &[crate::state::TextWordSubstitution],
    ) -> Option<Vec<ObjectReference>> {
        let controller = if owners_control {
            None
        } else {
            Some(crate::game::counter_actor::resolving_controller(*self)?)
        };
        crate::game::entering_match::matching(
            self,
            objects,
            controller,
            predicate,
            inputs,
            substitutions,
        )
    }

    fn attachable_cards(
        &self,
        cards: &[ObjectReference],
        host: &ObjectReference,
    ) -> Option<Vec<ObjectReference>> {
        crate::game::aura_entry::attachable(*self, cards, host).ok()
    }

    /// Work: one visit of each card and of each object on the stack.
    fn stack_copies_of(&self, cards: &[ObjectReference]) -> Option<usize> {
        let cards = cards
            .iter()
            .filter_map(|card| match card {
                ObjectReference::Live(card) => Some(*card),
                ObjectReference::LastKnown(_) => None,
            })
            .collect::<std::collections::BTreeSet<_>>();
        Some(
            self.stack_objects()
                .iter()
                .copied()
                .filter(|&spell| {
                    self.object(spell)
                        .and_then(|object| object.representation.card_like())
                        .filter(|card| {
                            matches!(
                                card.substrate,
                                crate::state::CardSubstrate::Virtual {
                                    kind: crate::state::VirtualObjectKind::SpellCopy,
                                    ..
                                }
                            )
                        })
                        .and_then(|card| card.copy.as_ref())
                        .is_some_and(|copy| {
                            matches!(copy.copied_from, ObjectReference::Live(card) if cards.contains(&card))
                        })
                })
                .count(),
        )
    }

    fn outside_game_choices(
        &self,
        player: PlayerId,
        predicate: &vizier_rules::ObjectPredicate,
        inputs: &[crate::game::evaluator::PredicateInput<'_>],
        substitutions: &[crate::state::TextWordSubstitution],
        also: &[ObjectReference],
    ) -> Option<Vec<crate::state::CardComponentId>> {
        crate::game::outside_game_choice::candidates(
            self,
            player,
            predicate,
            inputs,
            substitutions,
            also,
        )
    }

    fn conjure_mark(&self) -> Option<i64> {
        i64::try_from(self.state.next_event.0).ok()
    }

    fn conjured_since(&self, mark: i64) -> Option<Vec<ObjectReference>> {
        let mark = u64::try_from(mark).ok()?;
        let conjured = self
            .state
            .named_conjured_in(self.address().game, crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)?
            .into_iter()
            .filter(|id| {
                self.object(*id)
                    .and_then(|object| object.representation.card_like())
                    .is_some_and(|card| {
                        matches!(
                            card.substrate,
                            CardSubstrate::Virtual { created_by, .. } if created_by.0 >= mark
                        )
                    })
            })
            .map(ObjectReference::Live)
            .collect::<Vec<_>>();
        (conjured.len() <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).then_some(conjured)
    }

    fn intensity_added(&self, card: &ObjectReference) -> Option<i64> {
        let rows = &self.reference_object(card)?.designations;
        Some(crate::state::perpetual::intensity(rows).get())
    }

    fn source_text_substitutions(&self) -> Vec<crate::state::TextWordSubstitution> {
        self.guard_words().to_vec()
    }

    fn object_stack_targets(&self, object: &ObjectReference) -> Option<StackTargets> {
        let ObjectReference::Live(object) = object else {
            return None;
        };
        let choices = match &self.object(*object)?.role {
            ObjectRole::Spell(spell) => &spell.choices,
            ObjectRole::StackAbility(ability) => &ability.choices,
            ObjectRole::Permanent(_)
            | ObjectRole::ZoneCard
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => return None,
        };
        Some(crate::game::cast_record::stack_targets(*self, choices))
    }

    fn object_counterable(&self, object: &ObjectReference) -> Option<bool> {
        let ObjectReference::Live(object) = object else {
            return Some(false);
        };
        crate::game::stack_sweep::counterable(*self, *object, None).ok()
    }

    fn object_stack_fact(
        &self,
        object: &ObjectReference,
        fact: vizier_rules::StackFact,
    ) -> Option<bool> {
        let ObjectReference::Live(object) = object else {
            return None;
        };
        Some(crate::game::stack_fact::holds(*self, *object, fact))
    }

    fn object_ability_source(&self, object: &ObjectReference) -> Option<Option<ObjectReference>> {
        // A countered ability is read as it last was on the stack. A later
        // slice of the program names the record itself.
        let role = match object {
            ObjectReference::Live(object) => match self.object(*object) {
                Some(value) => &value.role,
                None => {
                    &self
                        .last_known(self.latest_last_known(*object)?)?
                        .object
                        .role
                }
            },
            ObjectReference::LastKnown(known) => &self.last_known(*known)?.object.role,
        };
        Some(match role {
            ObjectRole::StackAbility(ability) => Some(ability.source.clone()),
            ObjectRole::Spell(_)
            | ObjectRole::Permanent(_)
            | ObjectRole::ZoneCard
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => None,
        })
    }

    fn object_cast_origin(&self, object: &ObjectReference) -> Option<Option<CastOriginRead>> {
        let Some(state) = self.reference_object(object) else {
            // A prospective token has no object and was not cast (rule 614.12).
            return matches!(object, ObjectReference::Live(id) if self.entering_spell() == Some(*id))
                .then_some(None);
        };
        crate::game::cast_record::object_origin(*self, state)
    }

    fn death_arrivals_of_creatures_damaged_by_source(
        &self,
        source: &ObjectReference,
        maximum: u16,
    ) -> Option<Vec<ObjectReference>> {
        let mut seen = BTreeSet::new();
        let arrivals = crate::game::turn_history::damage_death_receipts(*self, source)
            .flat_map(|(_, arrivals)| arrivals)
            .filter_map(|arrival| match arrival {
                ObjectReference::Live(object) if seen.insert(*object) => Some(arrival.clone()),
                ObjectReference::Live(_) | ObjectReference::LastKnown(_) => None,
            })
            .take(usize::from(maximum) + 1)
            .collect();
        Some(arrivals)
    }

    fn aura_can_attach(&self, aura: &ObjectReference, target: &ObjectReference) -> Option<bool> {
        Some(match (aura, target) {
            (ObjectReference::Live(aura), ObjectReference::Live(target)) => {
                self.can_attach_aura(*aura, *target)
            }
            (ObjectReference::LastKnown(_), _) | (_, ObjectReference::LastKnown(_)) => false,
        })
    }

    fn object_can_host(
        &self,
        host: &ObjectReference,
        attachment: &ObjectReference,
    ) -> Option<bool> {
        Some(match (host, attachment) {
            (ObjectReference::Live(host), ObjectReference::Live(attachment)) => {
                self.can_host(*host, *attachment)
            }
            (ObjectReference::LastKnown(_), _) | (_, ObjectReference::LastKnown(_)) => false,
        })
    }

    fn immediate_successor_in_region(
        &self,
        reference: &ObjectReference,
        region: ObjectLocation,
    ) -> RuntimeLookup<ObjectReference> {
        let Some(previous) = self.reference_object(reference) else {
            return RuntimeLookup::Absent;
        };
        let successor = vizier_engine::incarnation::immediate_successor(
            previous.id,
            self.objects_in(region).iter().copied(),
            |object| {
                self.object(object)
                    .and_then(|current| current.provenance.prior_object)
            },
        );
        successor.map_or(RuntimeLookup::Absent, |object| {
            RuntimeLookup::Present(ObjectReference::Live(object))
        })
    }
    fn continuous_capture_tags(
        &self,
        ability: vizier_content_magic::AbilityDefId,
    ) -> Option<BTreeSet<u16>> {
        let definition = self.pack.catalog().continuous_program_owner(ability)?;
        let mut tags = BTreeSet::new();
        for id in
            definition
                .programs
                .continuous
                .iter()
                .chain(definition.mode_choice.iter().flat_map(|choice| {
                    choice
                        .modes
                        .iter()
                        .flat_map(|mode| &mode.continuous_programs)
                }))
        {
            let program = self.pack.catalog().program(*id)?;
            tags.extend(program.captures.iter().map(|capture| capture.tag));
        }
        Some(tags)
    }
    fn library_top_shares_source_creature_type(
        &self,
        source: &ObjectReference,
        player: PlayerId,
    ) -> Option<bool> {
        crate::game::kinship::shares_top(*self, source, player)
    }

    fn meld_candidates(
        &self,
        source: &ObjectReference,
        controller: PlayerId,
        ability: vizier_content_magic::AbilityDefId,
        attacking: bool,
    ) -> Option<Vec<ObjectReference>> {
        crate::game::meld::candidates(*self, source, controller, ability, attacking)
    }
    fn source_can_transform(&self, target: &crate::state::TargetRef) -> Option<bool> {
        crate::game::transform_guard::can_transform(*self, target).ok()
    }
    fn target_is_legal(&self, target_spec: u32, target: &crate::state::TargetRef) -> bool {
        if target_spec == vizier_rules::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC {
            // This guard requires the resolving ability's captured controller.
            return false;
        }
        if target_spec == vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC {
            return matches!(
                target,
                crate::state::TargetRef::Object(object)
                    if self.object(*object).is_some()
            );
        }
        match target {
            crate::state::TargetRef::Object(object) => self.object(*object).is_some(),
            crate::state::TargetRef::Player(player) => self.player(*player).is_some(),
            crate::state::TargetRef::Team(team) => self.active_game().teams.contains_key(team),
        }
    }

    fn resolve_card_name(
        &self,
        hash: vizier_core::Hash256,
    ) -> Option<vizier_content_magic::CardNameId> {
        vizier_content_magic::card_name_by_semantic_hash(self.pack.catalog(), hash)
            .map(|(name, _)| name)
    }

    fn object_has_any_card_name(
        &self,
        reference: &ObjectReference,
        names: &[vizier_content_magic::CardNameId],
    ) -> Option<bool> {
        let own = self.object_card_names(reference)?;
        Some(own.into_iter().flatten().any(|name| names.contains(&name)))
    }

    fn object_qualities(
        &self,
        object: &ObjectReference,
        quality: vizier_rules::ObjectQuality,
    ) -> Option<Vec<QualityValue>> {
        self.qualities_of(object, quality)
    }

    fn object_has_nonmana_activated_ability(&self, object: &ObjectReference) -> Option<bool> {
        self.nonmana_activated_ability(object)
    }

    fn object_has_keyword_family(
        &self,
        object: &ObjectReference,
        family: vizier_rules::KeywordFamilyFact,
    ) -> Option<bool> {
        self.keyword_family(object, family)
    }

    fn object_shared_values(
        &self,
        object: &ObjectReference,
        quality: vizier_rules::SharedQuality,
    ) -> Option<Vec<QualityValue>> {
        self.shared_values(object, quality)
    }

    fn object_counts_as_named(
        &self,
        object: &ObjectReference,
        name: vizier_core::Hash256,
    ) -> Option<bool> {
        self.counts_as_named(object, name)
    }

    fn object_has_card_name(
        &self,
        object: &ObjectReference,
        name: vizier_content_magic::CardNameId,
    ) -> Option<bool> {
        self.object_has_any_card_name(object, &[name])
    }

    fn object_controller(&self, object: &ObjectReference) -> Option<PlayerId> {
        match object {
            ObjectReference::Live(object) => self.controller(*object),
            ObjectReference::LastKnown(last_known) => self
                .last_known(*last_known)
                .and_then(|state| state.characteristics.controller),
        }
    }

    fn object_owner(&self, object: &ObjectReference) -> Option<PlayerId> {
        self.reference_owner(object)
    }

    fn current_object(&self, reference: &ObjectReference) -> RuntimeLookup<ObjectReference> {
        if let Some(domain) = self.cost_regions {
            if !domain.matches(self.state.header.match_id, self.address()) {
                return RuntimeLookup::Unavailable;
            }
            if let ObjectReference::LastKnown(id) = reference
                && self
                    .last_known(*id)
                    .is_some_and(|known| domain.is_unlinked(known.object.id))
            {
                return RuntimeLookup::Unavailable;
            }
        }
        RuntimeLookup::from_complete(self.current_reference(reference))
    }

    fn object_information(&self, reference: &ObjectReference) -> RuntimeLookup<ObjectReference> {
        let mut current = reference.clone();
        if self.resume_information_reference(&mut current).is_none() {
            return RuntimeLookup::Absent;
        }
        RuntimeLookup::from_complete(self.information_reference(&current))
    }

    fn immediate_successor(&self, reference: &ObjectReference) -> RuntimeLookup<ObjectReference> {
        let mut information = reference.clone();
        if self
            .resume_information_reference(&mut information)
            .is_none()
        {
            return RuntimeLookup::Unavailable;
        }
        let reference = &information;
        match self.current_object(reference) {
            RuntimeLookup::Present(ObjectReference::Live(current)) => {
                let Some(original) = self.reference_object(reference) else {
                    return RuntimeLookup::Absent;
                };
                if self
                    .object(current)
                    .is_some_and(|object| object.provenance.prior_object == Some(original.id))
                {
                    RuntimeLookup::Present(ObjectReference::Live(current))
                } else {
                    RuntimeLookup::Absent
                }
            }
            RuntimeLookup::Present(ObjectReference::LastKnown(_)) | RuntimeLookup::Absent => {
                RuntimeLookup::Absent
            }
            RuntimeLookup::Unavailable => RuntimeLookup::Unavailable,
        }
    }

    fn chosen_object(&self, source: &ObjectReference) -> RuntimeLookup<ObjectReference> {
        let chosen = self.reference_object(source).and_then(|object| {
            crate::state::characteristics::entry_choice(
                self.state,
                object,
                vizier_rules::EntryValueKind::OtherCreature,
            )
        });
        // An object that left is a new object wherever it is now (rule 400.7).
        match chosen {
            Some(crate::state::TypedValue::Object(ObjectReference::Live(chosen)))
                if self.object(*chosen).is_some() =>
            {
                RuntimeLookup::from_complete(
                    self.information_reference(&ObjectReference::Live(*chosen)),
                )
            }
            Some(_) | None => RuntimeLookup::Absent,
        }
    }

    fn sacrificeable(&self, objects: &[ObjectReference]) -> RuntimeLookup<Vec<ObjectReference>> {
        let able = objects.iter().filter(|object| {
            matches!(object, ObjectReference::Live(id)
                if crate::game::forbidden_change::can_sacrifice(*self, *id))
        });
        RuntimeLookup::Present(able.cloned().collect())
    }

    fn attached_to_departed(
        &self,
        candidate: &ObjectReference,
        host: &ObjectReference,
    ) -> Option<bool> {
        RulesQuery::attached_to_departed(self, candidate, host)
    }

    fn attached_object(&self, source: &ObjectReference) -> RuntimeLookup<ObjectReference> {
        let Some(attached) = attached_object_for_reference(*self, source) else {
            return RuntimeLookup::from_complete(self.retired_attached_object(source));
        };
        let mut reference = ObjectReference::Live(attached);
        if self.resume_information_reference(&mut reference).is_none() {
            return RuntimeLookup::Absent;
        }
        RuntimeLookup::from_complete(self.information_reference(&reference))
    }

    fn target_owner(&self, target: &crate::state::TargetRef) -> Option<PlayerId> {
        let crate::state::TargetRef::Object(object) = target else {
            return None;
        };
        if self.object(*object).is_some() {
            return self.owner(*object);
        }
        // The target has left: its last known owner (rule 608.2h).
        let mut departed = ObjectReference::Live(*object);
        self.resume_information_reference(&mut departed)?;
        self.reference_owner(&departed)
    }

    fn milled_number(&self, player: PlayerId, count: i64) -> Option<i64> {
        crate::game::counted_replacement::milled_number(*self, player, count).ok()
    }

    fn scried_number(&self, player: PlayerId, count: i64) -> Option<i64> {
        crate::game::counted_replacement::scried_number(*self, player, count).ok()
    }

    fn scry_is_drawn(&self, player: PlayerId) -> Option<bool> {
        crate::game::counted_replacement::scry_is_drawn(*self, player).ok()
    }

    fn proliferated_number(&self, player: PlayerId, times: i64) -> Option<i64> {
        crate::game::counted_replacement::proliferated_number(*self, player, times).ok()
    }

    fn region(&self, kind: RegionKind, owner: Option<PlayerId>) -> Option<ObjectLocation> {
        self.optional_location(region_zone(kind), owner)
    }

    fn objects_in_region(&self, region: ObjectLocation) -> Option<RuntimeRegionObjects> {
        self.context.objects_in(region)?;
        if let Some(domain) = self.cost_regions {
            if !domain.matches(self.state.header.match_id, self.address()) {
                return None;
            }
            if domain.has(region) {
                return domain.objects(self.state.header.match_id, self.context, region);
            }
        }
        Some(RuntimeRegionObjects::complete(
            self.rules_objects_in(region)
                .map(ObjectReference::Live)
                .collect(),
        ))
    }

    fn present_objects(&self, set: vizier_rules::PresentSet) -> Option<Vec<ObjectReference>> {
        crate::game::query::present::objects(self, set)
    }

    fn region_object_count(&self, region: ObjectLocation) -> Option<i64> {
        self.context.objects_in(region)?;
        let count = if let Some(domain) = self.cost_regions {
            i64::from(domain.count(self.state.header.match_id, self.context, region)?)
        } else {
            i64::try_from(self.context.objects_in(region)?.len()).ok()?
        };
        Some(count - i64::from(self.lists_announced_spell(region)))
    }

    fn object_can_move_to_region(
        &self,
        object: &ObjectReference,
        destination: ObjectLocation,
        controller: PlayerId,
    ) -> Option<bool> {
        self.reference_object(object)?;
        let ObjectReference::Live(id) = object else {
            return Some(false);
        };
        crate::game::zone_move::can_move_to(*self, *id, destination, controller).ok()
    }

    fn object_in_region(&self, object: &ObjectReference, region: ObjectLocation) -> Option<bool> {
        self.reference_object(object)?;
        let ObjectReference::Live(id) = object else {
            return Some(false);
        };
        self.context.objects_in(region)?;
        if self
            .cost_regions
            .is_some_and(|domain| !domain.matches(self.state.header.match_id, self.address()))
        {
            return None;
        }
        if self.object(*id)?.location != region {
            return Some(false);
        }
        let member = if let Some(domain) = self.cost_regions.filter(|domain| domain.has(region)) {
            domain
                .objects(self.state.header.match_id, self.context, region)?
                .contains(object)?
        } else {
            true
        };
        Some(
            member
                && self.object(*id).is_some_and(|state| {
                    !matches!(
                        &state.role,
                        ObjectRole::Permanent(permanent) if permanent.phased_out
                    )
                }),
        )
    }

    fn object_has_permanent_type(
        &self,
        object: &ObjectReference,
        permanent_type: vizier_content_magic::PermanentType,
    ) -> Option<bool> {
        let Some(card_type) = self.pack.permanent_type_id(permanent_type) else {
            // An uninterned type cannot occur in this pinned catalog.
            return self.reference_object(object).map(|_| false);
        };
        match object {
            ObjectReference::Live(object) => Some(
                self.current_characteristics_shared(*object)
                    .ok()?
                    .type_line
                    .card_types
                    .contains(&card_type),
            ),
            ObjectReference::LastKnown(last_known) => Some(
                self.last_known(*last_known)?
                    .characteristics
                    .type_line
                    .card_types
                    .contains(&card_type),
            ),
        }
    }

    fn object_has_any_region_card_type(
        &self,
        reference: &ObjectReference,
        types: &[vizier_content_magic::RegionCardType],
    ) -> Option<bool> {
        let object = self.reference_object(reference)?;
        let includes = |line: &vizier_content_magic::TypeLine| {
            types
                .iter()
                .filter_map(|kind| self.pack.region_card_type_id(*kind))
                .any(|kind| line.card_types.contains(&kind))
        };
        if matches!(object.role, ObjectRole::ZoneCard)
            && let Some(card) = object.representation.card_like()
            && card.copy.is_none()
            && card.face.face_down.is_none()
            && let Some(halves) = card
                .card_definition()
                .and_then(|definition| self.pack.split_halves(definition))
        {
            let printed = halves.into_iter().any(|face| {
                self.pack
                    .catalog()
                    .face(face)
                    .is_some_and(|face| includes(&face.type_line))
            });
            // An effect on the cards of a zone can add a type to both halves.
            if printed {
                return Some(true);
            }
        }
        match reference {
            ObjectReference::Live(object) => Some(includes(
                &self.current_characteristics_shared(*object).ok()?.type_line,
            )),
            ObjectReference::LastKnown(snapshot) => Some(includes(
                &self.last_known(*snapshot)?.characteristics.type_line,
            )),
        }
    }

    fn object_has_supertype(
        &self,
        object: &ObjectReference,
        supertype: vizier_content_magic::Supertype,
    ) -> Option<bool> {
        let id = self.pack.supertype_id(supertype);
        match object {
            ObjectReference::Live(object) => {
                let characteristics = self.current_characteristics_shared(*object).ok()?;
                Some(id.is_some_and(|id| characteristics.type_line.supertypes.contains(&id)))
            }
            ObjectReference::LastKnown(object) => {
                let known = self.last_known(*object)?;
                Some(id.is_some_and(|id| known.characteristics.type_line.supertypes.contains(&id)))
            }
        }
    }

    fn object_has_color(&self, object: &ObjectReference, color: ManaColor) -> Option<bool> {
        self.object_has_any_colors(
            object,
            vizier_content_magic::ColorSet::from_bits(color.runtime_bit()).ok()?,
        )
    }

    fn object_has_any_colors(
        &self,
        object: &ObjectReference,
        colors: vizier_content_magic::ColorSet,
    ) -> Option<bool> {
        let current = match object {
            ObjectReference::Live(object) => {
                self.current_characteristics_shared(*object).ok()?.colors
            }
            ObjectReference::LastKnown(known) => self.last_known(*known)?.characteristics.colors,
        };
        Some(if colors.bits() == 0 {
            current.bits() == 0
        } else {
            current.bits() & colors.bits() != 0
        })
    }

    fn object_has_deck_card_type(
        &self,
        object: &ObjectReference,
        kind: vizier_content_magic::DeckCardType,
    ) -> Option<bool> {
        let id = self
            .pack
            .catalog()
            .registries
            .card_types
            .id_for(kind.oracle_name());
        match object {
            ObjectReference::Live(object) => {
                let characteristics = self.current_characteristics_shared(*object).ok()?;
                Some(id.is_some_and(|id| characteristics.type_line.card_types.contains(&id)))
            }
            ObjectReference::LastKnown(object) => {
                let known = self.last_known(*object)?;
                Some(id.is_some_and(|id| known.characteristics.type_line.card_types.contains(&id)))
            }
        }
    }

    fn object_has_basic_land_type(
        &self,
        object: &ObjectReference,
        land_type: BasicLandType,
    ) -> Option<bool> {
        let subtype = self
            .pack
            .catalog()
            .registries
            .subtypes
            .id_for(land_type.oracle_name())?;
        match object {
            ObjectReference::Live(object) => Some(
                self.current_characteristics_shared(*object)
                    .ok()?
                    .type_line
                    .subtypes
                    .contains(&subtype),
            ),
            ObjectReference::LastKnown(last_known) => Some(
                self.last_known(*last_known)?
                    .characteristics
                    .type_line
                    .subtypes
                    .contains(&subtype),
            ),
        }
    }

    fn object_has_subtype(&self, object: &ObjectReference, subtype: &str) -> Option<bool> {
        match self.pack.catalog().registries.subtypes.id_for(subtype) {
            Some(subtype) => self.object_has_subtype_id(object, subtype),
            None => self.reference_object(object).map(|_| false),
        }
    }

    fn attachment_information(&self, source: &ObjectReference) -> Option<Vec<ObjectReference>> {
        let object = match source {
            ObjectReference::Live(object) => self.attached_object(*object),
            ObjectReference::LastKnown(known) => {
                let snapshot = self.last_known(*known)?;
                snapshot.relations.iter().find_map(|relation| {
                    match (relation.kind, relation.from, relation.to) {
                        (
                            RelationKind::Attachment,
                            RelationEndpoint::Object(from),
                            RelationEndpoint::Object(to),
                        ) if from == snapshot.object.id => Some(to),
                        _ => None,
                    }
                })
            }
        };
        let Some(object) = object else {
            return Some(Vec::new());
        };
        let mut reference = ObjectReference::Live(object);
        self.resume_information_reference(&mut reference)?;
        Some(vec![self.information_reference(&reference)?])
    }
    fn enchantable_objects(&self, source: &ObjectReference) -> Option<Vec<ObjectReference>> {
        crate::game::aura_reincarnation::candidates(*self, source, self.state).ok()
    }

    fn objects_share_creature_type(
        &self,
        left: &ObjectReference,
        right: &ObjectReference,
    ) -> Option<bool> {
        crate::game::kinship::share_objects(*self, left, right)
    }

    fn chosen_quality(
        &self,
        source: &ObjectReference,
        kind: vizier_rules::EntryValueKind,
    ) -> Result<
        Option<crate::game::evaluator::ChosenQuality>,
        crate::game::evaluator::EvaluationError,
    > {
        Ok(self.reference_object(source).and_then(|object| {
            crate::game::evaluator::chosen_quality(self.state, self.pack, object, kind)
        }))
    }

    fn object_has_any_subtype_id(
        &self,
        object: &ObjectReference,
        subtypes: &[vizier_content_magic::SubtypeId],
    ) -> Option<bool> {
        // Read the layered type line once, even if many players chose.
        let current;
        let line = match object {
            ObjectReference::Live(id) => {
                current = self.current_characteristics_shared(*id).ok()?;
                &current.type_line
            }
            ObjectReference::LastKnown(id) => &self.last_known(*id)?.characteristics.type_line,
        };
        Some(subtypes.iter().any(|id| line.subtypes.contains(id)))
    }

    fn object_has_subtype_id(
        &self,
        object: &ObjectReference,
        subtype: vizier_content_magic::SubtypeId,
    ) -> Option<bool> {
        match object {
            ObjectReference::Live(object) => Some(
                self.current_characteristics_shared(*object)
                    .ok()?
                    .type_line
                    .subtypes
                    .contains(&subtype),
            ),
            ObjectReference::LastKnown(last_known) => Some(
                self.last_known(*last_known)?
                    .characteristics
                    .type_line
                    .subtypes
                    .contains(&subtype),
            ),
        }
    }

    fn object_has_keyword(
        &self,
        object: &ObjectReference,
        keyword: vizier_content_magic::GrantedKeyword,
    ) -> Option<bool> {
        let keyword = self
            .pack
            .catalog()
            .registries
            .keywords
            .id_for(keyword.oracle_name());
        match object {
            ObjectReference::Live(object) => {
                let characteristics = self.current_characteristics_shared(*object).ok()?;
                Some(keyword.is_some_and(|keyword| characteristics.keywords.contains(&keyword)))
            }
            ObjectReference::LastKnown(last_known) => {
                let snapshot = self.last_known(*last_known)?;
                Some(
                    keyword.is_some_and(|keyword| {
                        snapshot.characteristics.keywords.contains(&keyword)
                    }),
                )
            }
        }
    }

    fn object_is_token(&self, object: &ObjectReference) -> Option<bool> {
        let state = match object {
            ObjectReference::Live(object) => self.object(*object)?,
            ObjectReference::LastKnown(last_known) => &self.last_known(*last_known)?.object,
        };
        Some(state.is_token())
    }

    fn object_was_blocked_only_by_this_combat(
        &self,
        object: &ObjectReference,
        blocker: &ObjectReference,
    ) -> Option<bool> {
        let query = *self;
        query.reference_object(object)?;
        query.reference_object(blocker)?;
        let ObjectReference::Live(object) = object else {
            return Some(false);
        };
        Some(self.active_flow().combat.as_ref().is_some_and(|combat| {
            combat.attackers.iter().any(|assignment| {
                assignment.attacker == *object
                    && assignment.blockers_seen.len() == 1
                    && assignment.blockers_seen.iter().any(|seen| {
                        crate::state::object_information::incarnation(self.state, seen)
                            == crate::state::object_information::incarnation(self.state, blocker)
                    })
            })
        }))
    }

    fn cards_exiled_with(&self, source: &ObjectReference) -> Option<Vec<ObjectReference>> {
        Some(
            crate::state::exile_record::cards(self.state, source)
                .into_iter()
                .map(ObjectReference::Live)
                .collect(),
        )
    }

    fn object_was_created_by(
        &self,
        object: &ObjectReference,
        creator: &ObjectReference,
    ) -> Option<bool> {
        crate::game::object_provenance::created_by(*self, object, creator)
    }

    fn object_has_original_expansion(
        &self,
        object: &ObjectReference,
        expansion: ExpansionCode,
    ) -> Option<bool> {
        self.reference_object(object)?;
        object_has_original_expansion(
            self.state,
            self.pack,
            self.characteristic_rules,
            object,
            expansion,
        )
    }

    fn object_is_attacking(&self, object: &ObjectReference) -> Option<bool> {
        self.reference_object(object)?;
        // A departed creature was attacking if its snapshot says so.
        if let ObjectReference::LastKnown(id) = object {
            let relations = &self.last_known(*id)?.relations;
            return Some(
                relations
                    .iter()
                    .any(|relation| relation.kind == RelationKind::CombatAttacking),
            );
        }
        let ObjectReference::Live(object) = object else {
            return Some(false);
        };
        Some(self.active_flow().combat.as_ref().is_some_and(|combat| {
            combat
                .attackers
                .iter()
                .any(|attacker| attacker.attacker == *object)
        }))
    }

    fn object_attacks_player(
        &self,
        object: &ObjectReference,
        defender: vizier_rules::AttackedKind,
        player: PlayerId,
    ) -> Option<bool> {
        use crate::state::DefenderRef;
        use vizier_rules::AttackedKind;
        self.reference_object(object)?;
        let object = match object {
            ObjectReference::Live(object) => object,
            ObjectReference::LastKnown(id) => {
                return self.departed_attacked_player(*id, defender, player);
            }
        };
        let Some(assignment) = self.active_flow().combat.as_ref().and_then(|combat| {
            combat
                .attackers
                .iter()
                .find(|assignment| assignment.attacker == *object)
        }) else {
            return Some(false);
        };
        // A planeswalker that left combat leaves its attacker with a
        // defending player and no defender (rule 506.4c).
        let attacked = assignment.current_defender.as_ref();
        Some(match defender {
            AttackedKind::Battle => matches!(attacked, Some(DefenderRef::Battle(_))),
            AttackedKind::AnyPlayer => matches!(attacked, Some(DefenderRef::Player(_))),
            AttackedKind::DefendingPlayer => assignment.defending_player == player,
            AttackedKind::Player => matches!(
                attacked,
                Some(DefenderRef::Player(attacked)) if *attacked == player
            ),
            AttackedKind::PlayerOrPlaneswalker => match attacked {
                Some(DefenderRef::Player(attacked)) => *attacked == player,
                Some(DefenderRef::Planeswalker(walker)) => {
                    self.object_controller(walker) == Some(player)
                }
                Some(DefenderRef::Battle(_)) | None => false,
            },
            AttackedKind::OpponentPlayer => matches!(
                attacked,
                Some(DefenderRef::Player(attacked))
                    if self.players_are_opponents(player, *attacked)
            ),
            AttackedKind::OpponentPlayerOrPlaneswalker => {
                let defender = match attacked {
                    Some(DefenderRef::Player(attacked)) => Some(*attacked),
                    Some(DefenderRef::Planeswalker(walker)) => self.object_controller(walker),
                    Some(DefenderRef::Battle(_)) | None => None,
                };
                defender.is_some_and(|defender| self.players_are_opponents(player, defender))
            }
        })
    }

    fn same_object(&self, left: &ObjectReference, right: &ObjectReference) -> bool {
        let id = |reference: &ObjectReference| match reference {
            ObjectReference::Live(object) => Some(*object),
            ObjectReference::LastKnown(known) => {
                self.last_known(*known).map(|known| known.object.id)
            }
        };
        left == right || id(left).is_some_and(|left| id(right) == Some(left))
    }

    fn object_blocks(&self, blocker: &ObjectReference, attacker: &ObjectReference) -> Option<bool> {
        self.reference_object(blocker)?;
        let attacker = self.as_it_last_was(attacker)?;
        self.reference_object(&attacker)?;
        let ObjectReference::Live(blocker) = blocker else {
            return Some(false);
        };
        let Some(assignment) = self.active_flow().combat.as_ref().and_then(|combat| {
            combat
                .blockers
                .iter()
                .find(|assignment| assignment.blocker == *blocker)
        }) else {
            return Some(false);
        };
        Some(match attacker.as_ref() {
            ObjectReference::Live(attacker) => assignment.attackers.contains(attacker),
            // A departed attacker leaves its blockers blocking. They are the
            // creatures that blocked it as it last was (rules 509.1h and
            // 608.2h). Work: one pass over the combat records of this turn.
            ObjectReference::LastKnown(_) => {
                crate::game::combat_opponents::opponents(*self, &attacker)?.contains(blocker)
            }
        })
    }

    fn object_acted_with(
        &self,
        object: &ObjectReference,
        act: (vizier_rules::PairAct, vizier_rules::PairRole),
        inputs: &[crate::game::evaluator::PredicateInput<'_>],
        test: &mut crate::game::evaluator::PartnerTest<'_>,
    ) -> Option<Result<bool, crate::game::evaluator::EvaluationError>> {
        crate::game::filtered_history::acted_with(*self, object, act, inputs, test)
    }

    fn object_block_partners(
        &self,
        object: &ObjectReference,
        role: vizier_rules::BlockRole,
    ) -> Option<Vec<ObjectReference>> {
        self.reference_object(object)?;
        // A departed creature has no place in this combat.
        let ObjectReference::Live(object) = object else {
            return Some(Vec::new());
        };
        let Some(combat) = self.active_flow().combat.as_ref() else {
            return Some(Vec::new());
        };
        let partners = match role {
            vizier_rules::BlockRole::Blocker => combat
                .blockers
                .iter()
                .filter(|assignment| assignment.blocker == *object)
                .flat_map(|assignment| assignment.attackers.iter().copied())
                .map(ObjectReference::Live)
                .collect(),
            vizier_rules::BlockRole::Blocked => combat
                .blockers
                .iter()
                .filter(|assignment| assignment.attackers.contains(object))
                .map(|assignment| ObjectReference::Live(assignment.blocker))
                .collect(),
        };
        Some(partners)
    }

    fn object_paired_partner(&self, object: &ObjectReference) -> Option<Option<ObjectReference>> {
        self.reference_object(object)?;
        // A departed creature is paired with no creature.
        let ObjectReference::Live(object) = object else {
            return Some(None);
        };
        // Phasing preserves the stored pair, but phased-out permanents
        // cannot be found by an effect (rule 702.26b).
        let present = |id| {
            self.object(id).is_some_and(|object| {
                matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
            })
        };
        Some(
            self.paired_partner(*object)
                .filter(|partner| present(*object) && present(*partner))
                .map(ObjectReference::Live),
        )
    }

    fn spell_mana_spent(&self, color: Option<vizier_content_magic::ManaColor>) -> Option<i64> {
        let source = ObjectReference::Live(self.entering_spell()?);
        Some(crate::game::mana_spent::source_count(*self, &source, color))
    }
    fn spell_snow_mana_spent(&self) -> Option<i64> {
        let source = ObjectReference::Live(self.entering_spell()?);
        Some(crate::game::mana_spent::source_payment(*self, &source).snow())
    }
    /// As a permanent enters, the spell that it was holds the records of who
    /// convoked it (rule 614.12).
    fn permanent_casting_mana(&self, selector: i64) -> Option<i64> {
        if selector != vizier_rules::CONVOKERS_SELECTOR {
            return None;
        }
        let source = ObjectReference::Live(self.entering_spell()?);
        crate::game::casting_mana::read(*self, &source, selector)
    }
    fn spell_mana_total(&self) -> Option<i64> {
        let source = ObjectReference::Live(self.entering_spell()?);
        Some(crate::game::mana_spent::source_payment(*self, &source).total())
    }
    fn spell_mana_colors_spent(&self) -> Option<i64> {
        let source = ObjectReference::Live(self.entering_spell()?);
        Some(crate::game::converge::source_count(*self, &source))
    }

    fn activation_mana_color_mask(&self) -> Option<vizier_content_magic::ColorSet> {
        crate::game::spent_mana_sources::activation_color_mask(*self)
    }

    fn activation_mana_colors_spent(&self) -> Option<i64> {
        crate::game::spent_mana_sources::activation_colors(*self)
    }

    fn mana_sources(&self, object: &ObjectReference) -> Option<Vec<ObjectReference>> {
        crate::game::spent_mana_sources::of(*self, object)
    }
    fn casting_mana_sources(&self) -> Option<Vec<ObjectReference>> {
        crate::game::spent_mana_sources::of_casting(*self)
    }
    fn activation_mana_sources(&self) -> Option<Vec<ObjectReference>> {
        crate::game::spent_mana_sources::of_activation(*self)
    }

    fn object_attachments(&self, object: &ObjectReference) -> Option<Vec<ObjectReference>> {
        self.reference_object(object)?;
        // A host that left keeps what was attached to it as it left (rule
        // 608.2h).
        let ObjectReference::Live(host) = object else {
            return self.related_objects(object, vizier_rules::ObjectRelationKind::Attachments);
        };
        let sources = self
            .state
            .attachment_sources(self.address().game, *host)
            .ok()?;
        Some(
            sources
                .iter()
                .filter(|source| self.object(**source).is_some())
                .map(|source| ObjectReference::Live(*source))
                .collect(),
        )
    }

    fn player_attachments(&self, player: PlayerId) -> Option<Vec<ObjectReference>> {
        Some(
            self.context
                .relations()
                .filter(|(_, relation)| {
                    relation.kind == RelationKind::Attachment
                        && relation.to == RelationEndpoint::Player(player)
                })
                .filter_map(|(_, relation)| {
                    if let RelationEndpoint::Object(source) = relation.from {
                        self.object(source).map(|_| ObjectReference::Live(source))
                    } else {
                        None
                    }
                })
                .collect(),
        )
    }

    fn object_is_blocking(&self, object: &ObjectReference) -> Option<bool> {
        self.reference_object(object)?;
        // A departed creature was blocking if its snapshot says so.
        if let ObjectReference::LastKnown(id) = object {
            let relations = &self.last_known(*id)?.relations;
            return Some(
                relations
                    .iter()
                    .any(|relation| relation.kind == RelationKind::CombatBlocking),
            );
        }
        let ObjectReference::Live(object) = object else {
            return Some(false);
        };
        Some(self.active_flow().combat.as_ref().is_some_and(|combat| {
            combat
                .blockers
                .iter()
                .any(|blocker| blocker.blocker == *object)
        }))
    }

    fn object_is_untapped(&self, object: &ObjectReference) -> Option<bool> {
        let ObjectReference::Live(object) = object else {
            return Some(false);
        };
        let state = self.object(*object)?;
        Some(matches!(
            &state.role,
            ObjectRole::Permanent(permanent) if !permanent.tapped && !permanent.phased_out
        ))
    }

    fn target_has_colors(
        &self,
        target: &crate::state::TargetRef,
        colors: &[vizier_content_magic::ManaColor],
    ) -> Option<bool> {
        let crate::state::TargetRef::Object(object) = target else {
            return Some(false);
        };
        let current = self.current_characteristics_shared(*object).ok()?;
        Some(colors.iter().any(|color| current.colors.contains(*color)))
    }

    fn target_is_snow(&self, target: &crate::state::TargetRef) -> Option<bool> {
        let crate::state::TargetRef::Object(object) = target else {
            return Some(false);
        };
        let current = self.current_characteristics_shared(*object).ok()?;
        let snow = self.pack.catalog().registries.supertypes.id_for("Snow")?;
        Some(current.type_line.supertypes.contains(&snow))
    }

    fn object_is_suspended(&self, object: &ObjectReference) -> Option<bool> {
        Some(match object {
            ObjectReference::Live(object) => {
                crate::game::suspend::source_is_suspended(*self, *object)
            }
            ObjectReference::LastKnown(_) => false,
        })
    }

    fn object_is_suspected(&self, object: &ObjectReference) -> Option<bool> {
        let state = match object {
            ObjectReference::Live(object) => self.object(*object)?,
            ObjectReference::LastKnown(last_known) => &self.last_known(*last_known)?.object,
        };
        Some(
            state
                .designations
                .iter()
                .any(|record| record.kind == crate::state::SUSPECTED_DESIGNATION),
        )
    }

    fn object_has_state(
        &self,
        object: &ObjectReference,
        fact: vizier_rules::ObjectStateFact,
    ) -> Option<bool> {
        super::object_state::holds(self, object, fact)
    }

    fn object_was_damaged_by(
        &self,
        object: &ObjectReference,
        source: &ObjectReference,
    ) -> Option<bool> {
        let record = self.reference_object(object)?;
        Some(crate::state::characteristics::damaged_by_this_turn(
            self.state, record, object, source,
        ))
    }

    fn object_convoked(&self, object: &ObjectReference, source: &ObjectReference) -> Option<bool> {
        let record = self.reference_object(source)?;
        Some(crate::game::casting_mana::convoked(record, object))
    }

    fn object_counters_put(
        &self,
        object: &ObjectReference,
        by: Option<PlayerId>,
        kind: Option<vizier_content_magic::CounterKind>,
    ) -> Option<bool> {
        // Counters are noted on permanents alone, and a departed one is a new
        // object (rule 400.7).
        let ObjectReference::Live(object) = object else {
            return Some(false);
        };
        let kind = kind.map(crate::game::counter_kind::kind_id);
        Some(crate::game::happenings::counters_put(
            *self, *object, by, kind,
        ))
    }

    fn object_damaged_player(&self, object: &ObjectReference, player: PlayerId) -> Option<bool> {
        let record = self.reference_object(object)?;
        Some(crate::state::characteristics::damaged_player_this_turn(
            self.state, record, object, player,
        ))
    }

    fn object_may_be_given_up(&self, object: &ObjectReference) -> Option<bool> {
        match object {
            ObjectReference::Live(object) => {
                Some(crate::game::forbidden_change::can_give_up(*self, *object))
            }
            ObjectReference::LastKnown(_) => None,
        }
    }

    fn object_is_tapped(&self, object: &ObjectReference) -> Option<bool> {
        let state = match object {
            ObjectReference::Live(object) => self.object(*object)?,
            ObjectReference::LastKnown(last_known) => &self.last_known(*last_known)?.object,
        };
        Some(matches!(
            &state.role,
            ObjectRole::Permanent(permanent) if permanent.tapped
        ))
    }

    fn object_was_tapped_for_ability_this_turn(
        &self,
        reference: &ObjectReference,
        ability_source: &ObjectReference,
    ) -> Option<bool> {
        self.reference_object(reference)?;
        self.reference_object(ability_source)?;
        let ObjectReference::Live(object) = reference else {
            return Some(false);
        };
        Some(crate::game::turn_history::tapped_for_ability_this_turn(
            *self,
            *object,
            ability_source,
        ))
    }

    fn object_is_snow(&self, object: &ObjectReference) -> Option<bool> {
        RulesQuery::object_is_snow(self, object).ok()
    }

    fn related_objects(
        &self,
        object: &ObjectReference,
        relation_kind: vizier_rules::ObjectRelationKind,
    ) -> Option<Vec<ObjectReference>> {
        if relation_kind != vizier_rules::ObjectRelationKind::Paired {
            self.reference_object(object)?;
        }
        let related = match relation_kind {
            vizier_rules::ObjectRelationKind::Paired => {
                // An earlier instruction may have retired this incarnation.
                // Its last-known identity must never select a new partner.
                let mut held = object.clone();
                self.resume_information_reference(&mut held)?;
                return Some(self.object_paired_partner(&held)?.into_iter().collect());
            }
            vizier_rules::ObjectRelationKind::CombatOpponent => match object {
                ObjectReference::Live(object) => self
                    .active_flow()
                    .combat
                    .iter()
                    .flat_map(|combat| combat.blockers.iter())
                    .flat_map(|assignment| {
                        let mut opponents = Vec::new();
                        if assignment.blocker == *object {
                            opponents.extend(assignment.attackers.iter().copied());
                        }
                        if assignment.attackers.contains(object) {
                            opponents.push(assignment.blocker);
                        }
                        opponents
                    })
                    .collect::<BTreeSet<_>>(),
                ObjectReference::LastKnown(last_known) => {
                    let snapshot = self.last_known(*last_known)?;
                    snapshot
                        .relations
                        .iter()
                        .filter(|relation| relation.kind == RelationKind::CombatOpponent)
                        .filter_map(|relation| match (relation.from, relation.to) {
                            (RelationEndpoint::Object(from), RelationEndpoint::Object(to))
                                if from == snapshot.object.id =>
                            {
                                Some(to)
                            }
                            (RelationEndpoint::Object(from), RelationEndpoint::Object(to))
                                if to == snapshot.object.id =>
                            {
                                Some(from)
                            }
                            _ => None,
                        })
                        .collect::<BTreeSet<_>>()
                }
            },
            vizier_rules::ObjectRelationKind::CombatBandmate => match object {
                ObjectReference::Live(source) => self
                    .active_flow()
                    .combat
                    .iter()
                    .flat_map(|combat| combat.bandmates(*source))
                    .collect::<BTreeSet<_>>(),
                ObjectReference::LastKnown(last_known) => {
                    let snapshot = self.last_known(*last_known)?;
                    let combat = self.active_flow().combat.as_ref();
                    snapshot
                        .relations
                        .iter()
                        .filter(|relation| relation.kind == RelationKind::CombatBandmate)
                        .filter_map(|relation| match (relation.from, relation.to) {
                            (RelationEndpoint::Object(from), RelationEndpoint::Object(to))
                                if from == snapshot.object.id =>
                            {
                                Some(to)
                            }
                            _ => None,
                        })
                        .filter(|bandmate| {
                            combat.is_some_and(|combat| {
                                combat.attackers.iter().any(|attacker| {
                                    attacker.attacker == *bandmate
                                        && attacker.band.is_some()
                                        && attacker.declared_at <= snapshot.observed_at
                                })
                            })
                        })
                        .collect::<BTreeSet<_>>()
                }
            },
            vizier_rules::ObjectRelationKind::Attachment => match object {
                ObjectReference::Live(object) => self
                    .attached_object(*object)
                    .into_iter()
                    .collect::<BTreeSet<_>>(),
                ObjectReference::LastKnown(last_known) => {
                    let snapshot = self.last_known(*last_known)?;
                    snapshot
                        .relations
                        .iter()
                        .filter(|relation| relation.kind == RelationKind::Attachment)
                        .filter_map(|relation| match (relation.from, relation.to) {
                            (RelationEndpoint::Object(from), RelationEndpoint::Object(to))
                                if from == snapshot.object.id =>
                            {
                                Some(to)
                            }
                            _ => None,
                        })
                        .collect::<BTreeSet<_>>()
                }
            },
            // Rules 508.5 and 508.5a. An object that is not attacking has no
            // defending player, so the set is empty. An attacker that left
            // combat keeps the one it attacked.
            vizier_rules::ObjectRelationKind::DefendingPlayerPermanents => {
                let defender = self.active_flow().combat.as_ref().and_then(|_| {
                    match self.object_player(vizier_rules::QueryKind::DefendingPlayer, object) {
                        RuntimeLookup::Present(player) => Some(player),
                        RuntimeLookup::Absent | RuntimeLookup::Unavailable => None,
                    }
                });
                match defender {
                    Some(defender) => self
                        .rules_objects_in(self.location(crate::state::ZoneKind::Battlefield, None))
                        .filter(|permanent| self.controller(*permanent) == Some(defender))
                        .collect(),
                    None => BTreeSet::new(),
                }
            }
            vizier_rules::ObjectRelationKind::Attachments => {
                // A host that left keeps what was attached to it as it left
                // (rule 608.2h).
                let relations: Vec<_> = match object {
                    ObjectReference::Live(host) => self
                        .context
                        .relations()
                        .map(|(_, relation)| (relation.kind, relation.from, relation.to, *host))
                        .collect(),
                    ObjectReference::LastKnown(known) => {
                        let snapshot = self.last_known(*known)?;
                        let host = snapshot.object.id;
                        snapshot
                            .relations
                            .iter()
                            .map(|relation| (relation.kind, relation.from, relation.to, host))
                            .collect()
                    }
                };
                relations
                    .into_iter()
                    .filter_map(|(kind, from, to, host)| {
                        if kind == RelationKind::Attachment
                            && to == RelationEndpoint::Object(host)
                            && let RelationEndpoint::Object(attachment) = from
                        {
                            Some(attachment)
                        } else {
                            None
                        }
                    })
                    .collect()
            }
            vizier_rules::ObjectRelationKind::SharesCreatureType => {
                crate::game::kinship::shared_creature_type_objects(*self, object)?
            }
            vizier_rules::ObjectRelationKind::CombatOpponentThisTurn => {
                crate::game::combat_opponents::opponents(*self, object)?
            }
            vizier_rules::ObjectRelationKind::CurrentBlockers => {
                let ObjectReference::Live(attacker) = object else {
                    return Some(Vec::new());
                };
                self.active_flow()
                    .combat
                    .iter()
                    .flat_map(|combat| &combat.blockers)
                    .filter(|assignment| assignment.attackers.contains(attacker))
                    .map(|assignment| assignment.blocker)
                    .collect()
            }
        };
        Some(
            related
                .into_iter()
                .filter_map(|opponent| {
                    let mut reference = ObjectReference::Live(opponent);
                    // An attachment of a departed host can have left too.
                    if relation_kind == vizier_rules::ObjectRelationKind::Attachment
                        || relation_kind == vizier_rules::ObjectRelationKind::Attachments
                            && matches!(object, ObjectReference::LastKnown(_))
                    {
                        self.resume_information_reference(&mut reference)?;
                    } else {
                        self.object(opponent)?;
                    }
                    Some(reference)
                })
                .collect(),
        )
    }

    fn players_in_turn_order(&self) -> Vec<PlayerId> {
        self.players_in_apnap_order_iter().collect()
    }

    fn players_of_the_game(&self) -> Option<Vec<PlayerId>> {
        let ring = self.active_game().player_ring.to_vec();
        Some(from_active(ring, self.active_player()))
    }

    fn opponent_of(&self, player: PlayerId) -> Option<PlayerId> {
        self.participating_players()
            .into_iter()
            .find(|candidate| self.players_are_opponents(player, *candidate))
    }

    fn opponents_at_least(&self, player: PlayerId, minimum: u16) -> Option<bool> {
        self.player(player)?;
        Some(self.has_opponents_at_least(player, minimum))
    }

    fn controlled_permanents_meet_threshold(
        &self,
        incoming: vizier_core::ObjectId,
        controller: PlayerId,
        threshold: vizier_content_magic::EntryPermanentThreshold,
    ) -> Option<bool> {
        self.player(controller)?;
        self.controlled_permanents_meet_entry_threshold(incoming, controller, threshold)
            .ok()
    }

    fn players_are_opponents(&self, left: PlayerId, right: PlayerId) -> Option<bool> {
        Some(RulesQuery::players_are_opponents(self, left, right))
    }

    fn targets_damaged_by_source(
        &self,
        source: &ObjectReference,
        controller: PlayerId,
    ) -> Option<Vec<crate::state::TargetRef>> {
        RulesQuery::targets_damaged_by_source(self, source, controller).ok()
    }

    fn object_excess_damage_this_turn(&self, object: &ObjectReference) -> Option<i64> {
        crate::game::turn_history::excess_damage_of(*self, object)
    }

    fn object_dealt_damage_to_opponent_this_turn(
        &self,
        source: &ObjectReference,
        controller: PlayerId,
    ) -> Option<bool> {
        self.reference_object(source)?;
        Some(
            crate::game::turn_history::player_damage_this_turn(*self).any(|damage| {
                damage.source == Some(source)
                    && RulesQuery::players_are_opponents(self, controller, damage.player)
            }),
        )
    }

    fn object_has_card_property(
        &self,
        reference: &ObjectReference,
        property: CardProperty,
    ) -> Option<bool> {
        use crate::state::CardSubstrate;
        use vizier_content_magic::{ComponentKind, Layout};

        let object = self.reference_object(reference)?;
        let Some(card) = object.representation.card_like() else {
            return Some(false);
        };
        let substrate = &card.top_component().substrate;
        if matches!(substrate, CardSubstrate::Opaque { .. }) {
            return None;
        }
        if card.face.face_down.is_some() {
            return Some(false);
        }
        match property {
            CardProperty::DoubleFaced => match substrate {
                CardSubstrate::Token { .. } => {
                    Some(crate::state::token_has_two_faces(card, self.pack.catalog()))
                }
                CardSubstrate::Components { definition, .. }
                | CardSubstrate::Virtual { definition, .. } => {
                    let catalog = self.pack.catalog();
                    let definition = catalog.card(*definition)?;
                    Some(
                        matches!(definition.layout, Layout::Transform | Layout::ModalDfc)
                            || definition.layout == Layout::Meld
                                && definition.components.iter().any(|component| {
                                    catalog.component(*component).is_some_and(|component| {
                                        component.kind == ComponentKind::MeldPart
                                            && component.name == definition.name
                                    })
                                }),
                    )
                }
                CardSubstrate::Opaque { .. } => None,
            },
            CardProperty::ManaCostContainsX => {
                Some(self.object_mana_cost_contains_x(reference, object, card))
            }
            CardProperty::ManaCostContainsHybrid => {
                Some(
                    self.object_mana_cost_has(reference, object, card, |symbol| {
                        matches!(
                            symbol,
                            vizier_content_magic::ManaSymbol::Hybrid(..)
                                | vizier_content_magic::ManaSymbol::GenericHybrid(..)
                                | vizier_content_magic::ManaSymbol::PhyrexianHybrid(..)
                        )
                    }),
                )
            }
            CardProperty::ManaCostContainsPhyrexian => {
                Some(
                    self.object_mana_cost_has(reference, object, card, |symbol| {
                        matches!(
                            symbol,
                            vizier_content_magic::ManaSymbol::Phyrexian(..)
                                | vizier_content_magic::ManaSymbol::PhyrexianHybrid(..)
                        )
                    }),
                )
            }
            CardProperty::Transformed => Some(self.is_transformed(object, card)),
            // Rule 702.33d. The choice is a fact of the spell.
            CardProperty::WasKicked => Some(crate::game::kicker_record::times_kicked(object) > 0),
        }
    }

    fn object_command_casts(&self, object: &ObjectReference) -> Option<i64> {
        let state = self.reference_object(self.as_it_last_was(object)?.as_ref())?;
        crate::state::commander::casts_of(self.state, self.active_game(), state)
    }
    fn object_toxic_value(&self, object: &ObjectReference) -> Option<i64> {
        let current = self.as_it_last_was(object)?;
        crate::game::damage_toxic::object_toxic_value(self, current.as_ref())
    }
    fn distinct_mana_costs(&self, objects: &[ObjectReference]) -> Option<i64> {
        self.distinct_reference_mana_costs(objects)
    }
    fn object_mana_value(&self, object: &ObjectReference) -> Option<i64> {
        self.object_reference_mana_value(self.as_it_last_was(object)?.as_ref())
            .map(crate::state::GameInt::get)
    }
    fn spell_object_targets(&self, object: &ObjectReference) -> Option<Vec<ObjectReference>> {
        let state = self.reference_object(self.as_it_last_was(object)?.as_ref())?;
        let choices = match &state.role {
            ObjectRole::Spell(spell) => &spell.choices,
            ObjectRole::StackAbility(ability) => &ability.choices,
            ObjectRole::Permanent(_)
            | ObjectRole::ZoneCard
            | ObjectRole::InherentAbility(_)
            | ObjectRole::Emblem { .. } => return None,
        };
        let mut objects = Vec::new();
        for target in choices.targets() {
            match target {
                crate::state::TargetRef::Object(object) => {
                    let object = ObjectReference::Live(*object);
                    if !objects.contains(&object) {
                        objects.push(object);
                    }
                }
                crate::state::TargetRef::Player(_) | crate::state::TargetRef::Team(_) => {
                    return Some(Vec::new());
                }
            }
        }
        Some(objects)
    }
    fn spell_announced_x(&self, object: &ObjectReference) -> Option<i64> {
        self.reference_object(object)
            .map(crate::game::kicker_record::cast_x)
    }
    fn object_times_kicked(&self, object: &ObjectReference) -> Option<i64> {
        self.reference_object(object)
            .map(|object| i64::from(crate::game::kicker_record::times_kicked(object)))
    }
    fn object_payable_mana_cost(
        &self,
        object: &ObjectReference,
    ) -> Option<Vec<crate::state::ManaRequirement>> {
        self.payable_reference_mana_requirements(object)
    }

    fn object_times_mutated(&self, object: &ObjectReference) -> Option<i64> {
        let known = self.as_it_last_was(object)?;
        let representation = &self.reference_object(known.as_ref())?.representation;
        Some(
            representation
                .card_like()
                .map_or(0, |card| i64::from(card.times_mutated())),
        )
    }

    fn emerge_sacrifice_toughness(&self, object: &ObjectReference, otherwise: i64) -> Option<i64> {
        crate::game::emerge::sacrificed_toughness(*self, object, otherwise)
    }

    fn object_toughness(&self, object: &ObjectReference) -> Option<i64> {
        match object {
            // CR 208.5: undefined toughness is zero when a rule needs it.
            // Unknown references still fail rather than manufacturing information.
            ObjectReference::Live(object) => Some(
                self.measured_characteristics(*object)
                    .ok()?
                    .toughness
                    .map_or(0, crate::state::GameInt::get),
            ),
            ObjectReference::LastKnown(last_known) => Some(
                self.last_known(*last_known)?
                    .characteristics
                    .toughness
                    .map_or(0, crate::state::GameInt::get),
            ),
        }
    }

    fn object_base_power_toughness(&self, object: &ObjectReference) -> Option<(i64, i64)> {
        match object {
            ObjectReference::Live(object) => self.base_numbers(*object).ok(),
            ObjectReference::LastKnown(last_known) => Some(
                self.last_known(*last_known)?
                    .characteristics
                    .base_power_toughness(),
            ),
        }
    }

    fn object_power(&self, object: &ObjectReference) -> Option<i64> {
        match object {
            // CR 208.5: an undefined power is zero when a rule needs it.
            // Unknown references still fail rather than manufacturing information.
            ObjectReference::Live(object) => Some(
                self.measured_characteristics(*object)
                    .ok()?
                    .power
                    .map_or(0, crate::state::GameInt::get),
            ),
            ObjectReference::LastKnown(last_known) => Some(
                self.last_known(*last_known)?
                    .characteristics
                    .power
                    .map_or(0, crate::state::GameInt::get),
            ),
        }
    }

    fn matching_chosen_colors(
        &self,
        source: &ObjectReference,
        object: &ObjectReference,
    ) -> Option<i64> {
        let colors = match object {
            ObjectReference::Live(id) => self.current_characteristics_shared(*id).ok()?.colors,
            ObjectReference::LastKnown(id) => self.last_known(*id)?.characteristics.colors,
        };
        crate::game::chosen_color_mana::matching(*self, source, colors).map(i64::from)
    }

    fn object_chosen_color(&self, object: &ObjectReference) -> Option<i64> {
        crate::game::chosen_color_mana::current(*self, object)
    }

    fn object_chosen_basic_land_type(&self, object: &ObjectReference) -> Option<i64> {
        self.reference_object(object)?;
        crate::game::basic_land_type_choice::current_designation(*self, object)
    }

    fn object_stored_integer(
        &self,
        object: &ObjectReference,
        slot: i64,
        default: i64,
    ) -> Option<i64> {
        self.reference_object(object)?;
        crate::game::stored_integer::current(*self, object, slot, default)
    }

    fn object_characteristic_count(&self, object: &ObjectReference, selector: i64) -> Option<i64> {
        let source = self.reference_object(object)?;
        let selector = vizier_content_magic::CharacteristicCount::from_runtime_tag(selector)?;
        // The payment stays with the spell also after it left the stack.
        if selector == vizier_content_magic::CharacteristicCount::ManaSpentToCast {
            return Some(crate::game::mana_spent::source_payment(*self, object).total());
        }
        match object {
            ObjectReference::Live(object) => crate::state::object_characteristic_count(
                self.state,
                self.pack.catalog(),
                self.characteristic_rules,
                *object,
                selector,
            ),
            ObjectReference::LastKnown(_)
                if selector == vizier_content_magic::CharacteristicCount::ActivePlayerChosenColorNontokenPermanents =>
            {
                crate::state::active_player_chosen_color_count(
                    self.state,
                    self.pack.catalog(),
                    self.characteristic_rules,
                    source,
                )
            }
            // "The sacrificed creature's mana cost" is read from the object
            // as it last was (rule 608.2h).
            ObjectReference::LastKnown(_)
                if let vizier_content_magic::CharacteristicCount::OwnManaSymbols(color) =
                    selector =>
            {
                crate::state::own_mana_symbols(
                    source,
                    self.pack.catalog(),
                    self.characteristic_rules,
                    color,
                )
            }
            ObjectReference::LastKnown(_) => return None,
        }
        .ok()
        .map(crate::state::GameInt::get)
    }

    fn object_other_controlled_subtype_count(
        &self,
        object: &ObjectReference,
        subtype: &str,
    ) -> Option<i64> {
        self.reference_object(object)?;
        let ObjectReference::Live(object) = object else {
            return None;
        };
        crate::state::characteristics::selected_count::count(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            *object,
            subtype,
        )
        .ok()
        .map(crate::state::GameInt::get)
    }

    fn object_other_battlefield_subtype_count(
        &self,
        object: &ObjectReference,
        subtype: &str,
    ) -> Option<i64> {
        self.reference_object(object)?;
        let ObjectReference::Live(object) = object else {
            return None;
        };
        crate::state::other_battlefield_subtype_count(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            *object,
            subtype,
        )
        .ok()
        .map(crate::state::GameInt::get)
    }

    fn ability_activations_this_turn(
        &self,
        object: &ObjectReference,
        ability: vizier_content_magic::AbilityDefId,
    ) -> Option<i64> {
        self.reference_object(object)?;
        Some(i64::from(self.activation_count(object, ability)))
    }

    fn player_opponents_attacked_this_combat(&self, player: PlayerId) -> Option<i64> {
        self.player(player)?;
        let count = self.active_flow().combat.as_ref().map_or(0, |combat| {
            combat
                .player_attacks
                .iter()
                .filter(|(attacker, _)| *attacker == player)
                .count()
        });
        i64::try_from(count).ok()
    }

    fn player_attacked_this_turn(&self, player: PlayerId) -> Option<bool> {
        self.player(player)?;
        Some(crate::game::query::player_attacked_this_turn(*self, player))
    }

    fn object_could_attack_this_turn(&self, object: &ObjectReference) -> Option<bool> {
        crate::game::attack_eligibility::was_eligible(*self, object)
    }

    fn object_attacked_this_turn(&self, object: &ObjectReference) -> Option<bool> {
        Some(matches!(
            &self.reference_object(object)?.role,
            ObjectRole::Permanent(permanent)
                if permanent.last_declared_attacker_turn == Some(self.active_flow().turn.turn)
        ))
    }

    fn object_blocked_or_was_blocked_since_last_upkeep(
        &self,
        object: &ObjectReference,
        player: PlayerId,
    ) -> Option<bool> {
        self.reference_object(object)?;
        let ObjectReference::Live(object) = object else {
            return Some(false);
        };
        let state = self.object(*object)?;
        if !matches!(state.role, ObjectRole::Permanent(_)) {
            return Some(false);
        }
        self.player(player)?;
        Some(state.designations.iter().any(|designation| {
            designation.kind == BLOCKED_SINCE_UPKEEP_DESIGNATION
                && designation.value == TypedValue::Player(player)
        }))
    }

    fn turn_window_is_open(
        &self,
        player: PlayerId,
        window: vizier_rules::TurnWindow,
    ) -> Option<bool> {
        Some(crate::game::turn_window::is_open(self, window, player))
    }

    fn active_player(&self) -> RuntimeLookup<PlayerId> {
        RuntimeLookup::from_complete(RulesQuery::active_player(self))
    }

    fn object_acquired_by_this_turn(
        &self,
        object: &ObjectReference,
        player: PlayerId,
    ) -> Option<bool> {
        crate::game::control_continuity::acquisition::acquired_this_turn(*self, object, player)
    }
    fn object_continuously_controlled_by_since_turn_start(
        &self,
        object: &ObjectReference,
        player: PlayerId,
    ) -> Option<bool> {
        self.reference_object(object)?;
        let ObjectReference::Live(object) = object else {
            return Some(false);
        };
        let ObjectRole::Permanent(_) = &self.object(*object)?.role else {
            return Some(false);
        };
        Some(self.continuously_controlled_since_turn_start(*object, player))
    }

    fn object_continuously_controlled_since_timestamp(
        &self,
        object: &ObjectReference,
        player: PlayerId,
        timestamp: i64,
    ) -> Option<bool> {
        let timestamp = crate::state::Timestamp(u64::try_from(timestamp).ok()?);
        if let ObjectReference::Live(object) = object {
            return Some(self.continuously_controlled_since(*object, player, Some(timestamp)));
        }
        Some(false)
    }

    fn objects_above_source_by_card_type_count(
        &self,
        source: &crate::state::TargetRef,
        permanent_types: &[vizier_content_magic::PermanentType],
        next_only: bool,
    ) -> Option<i64> {
        let crate::state::TargetRef::Object(object) = source else {
            return None;
        };
        let object = self.object(*object)?;
        if self.cost_regions.is_some_and(|domain| {
            domain.incomplete_order(self.state.header.match_id, self.address(), object.location)
        }) {
            return None;
        }
        crate::game::ordered_zones::objects_above_source_in(
            self.state,
            self.context,
            self.pack,
            self.characteristic_rules,
            source,
            permanent_types,
            next_only,
        )
        .ok()
    }

    fn player_hand_size(&self, player: PlayerId) -> Option<i64> {
        hand_size::cards(self, player)
    }

    fn player_controls_own_commander(&self, player: PlayerId) -> Option<bool> {
        self.player(player)?;
        crate::state::commander::controls_own_commander(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            self.address().game,
            player,
        )
        .ok()
    }

    fn players_in_scope(
        &self,
        reference: PlayerId,
        scope: vizier_rules::PlayerScope,
    ) -> Option<Vec<PlayerId>> {
        self.player(reference)?;
        Some(
            self.participating_players_iter()
                .filter(|player| match scope {
                    vizier_rules::PlayerScope::All => true,
                    vizier_rules::PlayerScope::Opponents => {
                        RulesQuery::players_are_opponents(self, reference, *player)
                    }
                    vizier_rules::PlayerScope::Others => *player != reference,
                })
                .collect(),
        )
    }

    fn player_measure(
        &self,
        player: PlayerId,
        measure: vizier_rules::PlayerMeasure,
    ) -> Option<i64> {
        use vizier_rules::PlayerMeasure;
        match measure {
            PlayerMeasure::Life => RuntimeQueries::player_life_total(self, player),
            PlayerMeasure::HandSize => RuntimeQueries::player_hand_size(self, player),
            PlayerMeasure::GraveyardSize => {
                self.player(player)?;
                self.region_object_count(self.location(ZoneKind::Graveyard, Some(player)))
            }
            PlayerMeasure::LifeLost => self.player_fact(player, vizier_rules::PlayerFact::LifeLost),
            PlayerMeasure::DamageTaken => RuntimeQueries::player_damage_this_turn(self, player),
            PlayerMeasure::CardsDrawn => RuntimeQueries::player_cards_drawn_this_turn(self, player),
            PlayerMeasure::Speed => RuntimeQueries::player_speed(self, player),
            PlayerMeasure::CardsThatMayBeDiscarded => {
                if crate::game::forbidden_change::can_discard(*self, player) {
                    RuntimeQueries::player_hand_size(self, player)
                } else {
                    self.player(player).map(|_| 0)
                }
            }
            PlayerMeasure::LibrarySize => {
                self.player(player)?;
                self.region_object_count(self.location(ZoneKind::Library, Some(player)))
            }
        }
    }

    fn player_speed(&self, player: PlayerId) -> Option<i64> {
        Some(i64::from(self.player(player)?.speed.value))
    }

    fn opponent_count(&self, player: PlayerId) -> Option<i64> {
        self.count_matching_opponents(player, |_| true)
    }

    fn player_starting_life(&self, player: PlayerId) -> Option<i64> {
        Some(self.player(player)?.starting_life.get())
    }

    fn player_life_total(&self, player: PlayerId) -> Option<i64> {
        Some(self.player(player)?.life.get())
    }

    fn controlled_permanent_color_count(&self, player: PlayerId) -> Option<i64> {
        self.player(player)?;
        crate::state::vivid_colors_for_player(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            self.active_game().id,
            player,
        )
        .ok()
        .map(|colors| i64::from(colors.bits().count_ones()))
    }

    fn controlled_basic_land_type_count(&self, player: PlayerId) -> Option<i64> {
        self.player(player)?;
        crate::state::count_for_player(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            self.address().game,
            player,
        )
        .ok()
        .map(vizier_core::CheckedI64::get)
    }

    fn controlled_basic_land_count(
        &self,
        player: PlayerId,
        land_type: BasicLandType,
    ) -> Option<i64> {
        self.player(player)?;
        crate::game::trigger_effect::controlled_basic_land_count(*self, player, land_type).ok()
    }

    fn controlled_snow_land_count(&self, player: PlayerId) -> Option<i64> {
        RulesQuery::controlled_snow_land_count(self, player).ok()
    }

    fn player_life_may_become(&self, player: PlayerId, total: i64) -> Option<bool> {
        self.player(player)?;
        crate::game::life_gain_prohibition::may_become(*self, player, total).ok()
    }

    fn player_controls_snow_swamp(&self, player: PlayerId) -> Option<bool> {
        self.player(player)?;
        crate::game::trigger_effect::controlled_snow_swamp(*self, player).ok()
    }

    fn opponents_damage_this_turn(&self, player: PlayerId) -> Option<i64> {
        self.player(player)?;
        crate::game::bloodthirst::opponents_damage(*self, player).ok()
    }

    fn opponents_cards_drawn_this_turn(&self, player: PlayerId) -> Option<i64> {
        self.player(player)?;
        crate::game::bloodthirst::opponents_cards_drawn(*self, player)
    }

    fn player_damage_this_turn(&self, player: PlayerId) -> Option<i64> {
        self.player(player)?;
        super::turn_damage::player_damage_this_turn(self, player).ok()
    }

    fn player_damage_by_permanent_type_this_turn(
        &self,
        player: PlayerId,
        permanent_type: vizier_content_magic::PermanentType,
    ) -> Option<i64> {
        self.player(player)?;
        super::turn_damage::player_damage_by_permanent_type_this_turn(self, player, permanent_type)
            .ok()
    }

    fn controlled_creature_distinct_power_count(&self, player: PlayerId) -> Option<i64> {
        crate::game::activation_condition_distinct_power::controlled_distinct_power_count(
            *self, player,
        )
        .ok()
    }
    fn owned_commanders_on_battlefield_or_command(
        &self,
        player: PlayerId,
    ) -> Option<Vec<ObjectReference>> {
        super::commander_draw_life::candidates(*self, player)
    }

    fn controller_devotion(&self, player: PlayerId, color: i64) -> Option<i64> {
        crate::game::draw_life_count::devotion(*self, player, color).ok()
    }

    fn controlled_creature_count(&self, player: PlayerId, subtype: i64) -> Option<i64> {
        crate::game::draw_life_count::creatures(*self, player, subtype).ok()
    }

    fn controlled_creatures_power_at_least_count(
        &self,
        player: PlayerId,
        threshold: i64,
    ) -> Option<i64> {
        crate::game::creature_power::count(*self, player, threshold).ok()
    }

    fn controlled_creatures_with_counter_count(
        &self,
        player: PlayerId,
        counter: i64,
    ) -> Option<i64> {
        crate::game::countered_creatures::count(*self, player, counter).ok()
    }

    fn object_is_modified(&self, object: &crate::state::ObjectReference) -> Option<bool> {
        let id = match object {
            ObjectReference::Live(id) => id,
            // Its last known information (rule 603.10a).
            ObjectReference::LastKnown(id) => {
                return super::object_state::last_known_modified(self, *id);
            }
        };
        self.reference_object(object)?;
        let current = self.current_characteristics_shared(*id).ok()?;
        crate::state::characteristics::is_modified(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            *id,
            &current,
        )
        .ok()
    }
    fn object_reference_has_counter(&self, object: &crate::state::ObjectReference) -> Option<bool> {
        Some(
            self.reference_object(object)?
                .counters
                .values()
                .any(|count| count.get() > 0),
        )
    }
    fn object_reference_counter_count(
        &self,
        object: &crate::state::ObjectReference,
        counter_kind: i64,
    ) -> Option<i64> {
        // No counter kind has the tag zero: it asks for the counters of
        // every kind together (rule 122.1).
        if counter_kind == 0 {
            return self
                .reference_object(object)?
                .counters
                .values()
                .try_fold(0_i64, |total, count| total.checked_add(count.get().max(0)));
        }
        let kind = crate::game::source_counter::kind_id_from_runtime_tag(counter_kind)?;
        Some(
            self.reference_object(object)?
                .counters
                .get(&kind)
                .copied()
                .unwrap_or(crate::state::GameInt::ZERO)
                .get(),
        )
    }
    fn creator_counter_count(
        &self,
        token: &crate::state::ObjectReference,
        counter_kind: i64,
    ) -> Option<i64> {
        // A creator that left has no counters for its tokens to read, and an
        // object that no effect created has no creator.
        self.reference_object(token)?;
        match crate::game::object_provenance::creator(*self, token) {
            Some(creator @ crate::state::ObjectReference::Live(id)) => {
                // A permanent that is gone, or phased out (rule 702.26b),
                // does not exist.
                if !matches!(self.object(id).map(|object| &object.role),
                    Some(ObjectRole::Permanent(permanent)) if !permanent.phased_out)
                {
                    return Some(0);
                }
                self.object_reference_counter_count(&creator, counter_kind)
            }
            Some(crate::state::ObjectReference::LastKnown(_)) | None => Some(0),
        }
    }
    fn departed_object_had_counters(&self, object: &crate::state::ObjectReference) -> Option<bool> {
        Some(
            !crate::game::counter_duplicate::departed_permanent(*self, object)?
                .counters
                .is_empty(),
        )
    }

    fn object_counter_kind_count(&self, object: vizier_core::ObjectId) -> Option<usize> {
        let object = self.object(object)?;
        Some(
            if matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out) {
                object.counters.len()
            } else {
                0
            },
        )
    }

    fn player_counter_kind_count(&self, player: PlayerId) -> Option<usize> {
        Some(self.player(player)?.counters.len())
    }

    fn damage_until_lethal(
        &self,
        target: &crate::state::TargetRef,
        source: &ObjectReference,
    ) -> Option<i64> {
        let crate::state::TargetRef::Object(object) = *target else {
            return None;
        };
        let characteristics = self.current_characteristics_shared(object).ok()?;
        let Some(threshold) = self
            .lethal_damage_threshold(object, characteristics.power, characteristics.toughness)
            .ok()?
        else {
            return Some(i64::MAX);
        };
        let crate::state::ObjectRole::Permanent(permanent) =
            &self.state.objects().get(object)?.role
        else {
            return None;
        };
        let remaining = threshold
            .get()
            .saturating_sub(permanent.damage.marked.get())
            .max(0);
        let deathtouch = RuntimeQueries::object_has_keyword(
            self,
            source,
            vizier_content_magic::GrantedKeyword::Deathtouch,
        )?;
        Some(if deathtouch {
            remaining.min(1)
        } else {
            remaining
        })
    }

    fn object_counter_count(
        &self,
        target: &crate::state::TargetRef,
        counter_kind: i64,
    ) -> Option<i64> {
        crate::game::source_counter::target_count(*self, target, counter_kind)
    }

    fn player_gained_life_this_turn(&self, player: PlayerId) -> Option<bool> {
        crate::game::infusion::active(*self, player)
    }
    fn player_cards_drawn_this_turn(&self, player: PlayerId) -> Option<i64> {
        let usage = &self.player(player)?.turn_usage;
        Some(if usage.turn == self.active_flow().turn.turn {
            usage.cards_drawn.get()
        } else {
            0
        })
    }

    fn player_spells_cast_this_turn(
        &self,
        player: PlayerId,
        qualifier: Option<vizier_content_magic::SpellCastQualifier>,
    ) -> Option<i64> {
        let usage = &self.player(player)?.turn_usage;
        Some(if usage.turn == self.active_flow().turn.turn {
            qualifier
                .map_or(usage.spells_cast, |kind| {
                    usage.qualified_spells_cast[kind.index()]
                })
                .get()
        } else {
            0
        })
    }
    fn player_graveyard_card_type_count(&self, player: PlayerId) -> Option<i64> {
        self.player_graveyard_types(player, None)
    }
    fn player_party_size(&self, player: PlayerId) -> Option<i64> {
        crate::game::cost_party::count(*self, player).map(i64::from)
    }
    fn player_fact(&self, player: PlayerId, fact: vizier_rules::PlayerFact) -> Option<i64> {
        crate::game::player_facts::read(*self, player, fact)
    }
    fn object_player(
        &self,
        kind: vizier_rules::QueryKind,
        object: &ObjectReference,
    ) -> RuntimeLookup<PlayerId> {
        crate::game::player_relations::object_player(*self, kind, object)
    }
    fn object_chose_anchor_word(&self, object: &ObjectReference, word: i64) -> Option<bool> {
        crate::game::player_relations::chose_anchor_word(*self, object, word)
    }

    fn attacked_recipient(
        &self,
        attacker: &ObjectReference,
    ) -> crate::game::evaluator::RuntimeLookup<crate::state::TargetRef> {
        crate::game::player_relations::attacked_recipient(*self, attacker)
    }
    fn players_relation(
        &self,
        kind: vizier_rules::QueryKind,
        first: PlayerId,
        second: PlayerId,
    ) -> Option<bool> {
        crate::game::player_relations::players_relation(*self, kind, first, second)
    }
    fn moves_this_turn(
        &self,
        moves: vizier_rules::HistoryMoveQuery,
        predicate: Option<&vizier_rules::ObjectPredicate>,
        inputs: &[crate::game::evaluator::PredicateInput<'_>],
        substitutions: &[crate::state::TextWordSubstitution],
    ) -> Option<i64> {
        crate::game::filtered_history::count(*self, moves, predicate, inputs, substitutions)
    }
    fn player_life_gained_this_turn(&self, player: PlayerId) -> Option<i64> {
        crate::game::infusion::amount(*self, player)
    }
    fn player_nonhand_spells_cast_this_turn(&self, player: PlayerId) -> Option<i64> {
        let usage = &self.player(player)?.turn_usage;
        Some(if usage.turn == self.active_flow().turn.turn {
            usage.nonhand_spells_cast.get()
        } else {
            0
        })
    }

    fn player_has_citys_blessing(&self, player: PlayerId) -> Option<bool> {
        self.player(player)?;
        Some(crate::state::citys_blessing::has_blessing(
            self.state,
            self.address().game,
            player,
        ))
    }

    fn player_celebration(&self, player: PlayerId) -> Option<bool> {
        self.player(player)?;
        Some(crate::state::celebration::active(
            self.state,
            self.address().game,
            player,
        ))
    }
    fn player_permanent_left_battlefield_this_turn(&self, player: PlayerId) -> Option<bool> {
        crate::game::revolt::active(*self, player)
    }
    fn void_condition(&self) -> Option<bool> {
        Some(crate::game::void_history::condition(*self))
    }

    fn filtered_creature_deaths_this_turn(
        &self,
        player: vizier_core::PlayerId,
        filter: vizier_rules::CreatureDeathFilter,
    ) -> Option<i64> {
        super::death_history::filtered(*self, player, filter)
    }

    fn creatures_died_this_turn(&self) -> Option<i64> {
        super::death_history::creatures_died_this_turn(self).ok()
    }

    fn target_controller(&self, target: &crate::state::TargetRef) -> Option<PlayerId> {
        match target {
            crate::state::TargetRef::Object(object) if self.object(*object).is_some() => {
                // The controller of an ability on the stack (rule 113.8).
                if let ObjectRole::StackAbility(ability) = &self.object(*object)?.role {
                    return Some(ability.controller);
                }
                self.current_characteristics_shared(*object)
                    .ok()?
                    .controller
            }
            // The target has left: its last known controller (rule 608.2h).
            crate::state::TargetRef::Object(object) => {
                let mut departed = ObjectReference::Live(*object);
                self.resume_information_reference(&mut departed)?;
                self.object_controller(&departed)
            }
            crate::state::TargetRef::Player(player) => self.player(*player).map(|_| *player),
            crate::state::TargetRef::Team(_) => None,
        }
    }

    fn target_matches_characteristics(
        &self,
        target: &crate::state::TargetRef,
        types: &[vizier_content_magic::PermanentType],
        colors: &[vizier_content_magic::ManaColor],
    ) -> Option<bool> {
        let crate::state::TargetRef::Object(object) = target else {
            return Some(false);
        };
        let characteristics = self.current_characteristics_shared(*object).ok()?;
        Some(
            types.iter().all(|kind| {
                self.pack
                    .permanent_type_id(*kind)
                    .is_some_and(|id| characteristics.type_line.card_types.contains(&id))
            }) && (colors.is_empty()
                || colors
                    .iter()
                    .any(|color| characteristics.colors.contains(*color))),
        )
    }

    fn target_power(&self, target: &crate::state::TargetRef) -> Option<i64> {
        let crate::state::TargetRef::Object(object) = target else {
            return None;
        };
        // CR 608.2h: an earlier instruction can move the target that this
        // one reads.
        match self
            .as_it_last_was(&ObjectReference::Live(*object))?
            .as_ref()
        {
            ObjectReference::Live(object) => {
                self.current_characteristics_shared(*object).ok()?.power
            }
            ObjectReference::LastKnown(known) => self.last_known(*known)?.characteristics.power,
        }
        .map(crate::state::GameInt::get)
    }

    fn target_toughness(&self, target: &crate::state::TargetRef) -> Option<i64> {
        let crate::state::TargetRef::Object(object) = target else {
            return None;
        };
        match self
            .as_it_last_was(&ObjectReference::Live(*object))?
            .as_ref()
        {
            ObjectReference::Live(object) => {
                self.current_characteristics_shared(*object).ok()?.toughness
            }
            ObjectReference::LastKnown(known) => self.last_known(*known)?.characteristics.toughness,
        }
        .map(crate::state::GameInt::get)
    }
}
