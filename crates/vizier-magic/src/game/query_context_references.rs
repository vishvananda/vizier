use super::RulesQuery;
use crate::state::{LastKnownId, ObjectReference, RelationEndpoint, RelationKind};
use vizier_core::PlayerId;
use vizier_rules::AttackedKind;

impl<'a> RulesQuery<'a> {
    /// Recover an attachment lost while reducing the same simultaneous departure.
    /// A later departure after the host has left must keep its empty attachment;
    /// an older host snapshot cannot recreate a relation that already ended.
    pub(in crate::game) fn retired_attached_object(
        &self,
        source: &ObjectReference,
    ) -> Option<ObjectReference> {
        let ObjectReference::LastKnown(source) = source else {
            return None;
        };
        let source = self.last_known(*source)?;
        self.state
            .last_known
            .iter()
            .filter(|(_, candidate)| {
                candidate.game == source.game
                    && candidate.observed_at == source.observed_at
                    && candidate.relations.iter().any(|relation| {
                        relation.kind == crate::state::RelationKind::Attachment
                            && relation.from
                                == crate::state::RelationEndpoint::Object(source.object.id)
                            && relation.to
                                == crate::state::RelationEndpoint::Object(candidate.object.id)
                    })
            })
            .max_by_key(|(_, candidate)| candidate.observed_at)
            .map(|(id, _)| ObjectReference::LastKnown(id))
    }

    /// Whether `candidate` was attached to `host` as the host left the
    /// battlefield (rules 603.10a and 608.2h). `None` for a host that is
    /// still the same object. Work: one pass over the relations that the
    /// host kept.
    pub(in crate::game) fn attached_to_departed(
        &self,
        candidate: &ObjectReference,
        host: &ObjectReference,
    ) -> Option<bool> {
        let mut host = host.clone();
        self.resume_information_reference(&mut host)?;
        let ObjectReference::LastKnown(host) = host else {
            return None;
        };
        let snapshot = self.last_known(host)?;
        let ObjectReference::Live(candidate) = candidate else {
            return Some(false);
        };
        let kept = crate::state::RelationSnapshot {
            kind: crate::state::RelationKind::Attachment,
            from: crate::state::RelationEndpoint::Object(*candidate),
            to: crate::state::RelationEndpoint::Object(snapshot.object.id),
        };
        Some(snapshot.relations.contains(&kept))
    }

    /// Whether a departed creature was attacking the player that `defender`
    /// names (rule 608.2h). Its snapshot keeps the player that it attacked and
    /// its defending player. It keeps no planeswalker or battle, so those
    /// kinds are not held.
    pub(in crate::game) fn departed_attacked_player(
        &self,
        departed: LastKnownId,
        defender: AttackedKind,
        player: PlayerId,
    ) -> Option<bool> {
        let mut relations = self.last_known(departed)?.relations.iter();
        Some(relations.any(|relation| {
            let RelationEndpoint::Player(to) = relation.to else {
                return false;
            };
            let attacked = relation.kind == RelationKind::AttackingPlayer;
            match defender {
                AttackedKind::Player => attacked && to == player,
                AttackedKind::AnyPlayer => attacked,
                AttackedKind::OpponentPlayer => attacked && self.players_are_opponents(player, to),
                AttackedKind::DefendingPlayer => {
                    relation.kind == RelationKind::CombatAttacking && to == player
                }
                AttackedKind::PlayerOrPlaneswalker
                | AttackedKind::OpponentPlayerOrPlaneswalker
                | AttackedKind::Battle => false,
            }
        }))
    }

    pub(in crate::game) fn controlled_snow_land_count(
        &self,
        player: vizier_core::PlayerId,
    ) -> Result<i64, crate::EngineFault> {
        crate::game::trigger_effect::controlled_snow_land_count(*self, player)
    }

    pub(in crate::game) fn controlled_snow_basic_land_count(
        &self,
        player: vizier_core::PlayerId,
        land_type: vizier_content_magic::BasicLandType,
    ) -> Result<i64, crate::EngineFault> {
        crate::game::trigger_effect::controlled_snow_basic_land_count(*self, player, land_type)
    }

    pub(in crate::game) fn source_is_snow(
        &self,
        source: &ObjectReference,
    ) -> Result<bool, crate::EngineFault> {
        self.reference_object(source)
            .ok_or(crate::EngineFault::Characteristics)?;
        let Some(snow) = self.pack.snow_type() else {
            return Ok(false);
        };
        match source {
            ObjectReference::Live(object) => Ok(self
                .current_characteristics_shared(*object)
                .map_err(|_| crate::EngineFault::Characteristics)?
                .type_line
                .supertypes
                .contains(&snow)),
            ObjectReference::LastKnown(known) => Ok(self
                .last_known(*known)
                .ok_or(crate::EngineFault::Characteristics)?
                .characteristics
                .type_line
                .supertypes
                .contains(&snow)),
        }
    }

    pub(in crate::game) fn object_is_snow(
        &self,
        object: &ObjectReference,
    ) -> Result<bool, crate::EngineFault> {
        self.source_is_snow(object)
    }

    /// A live stack incarnation, or the selected flow's currently resolving
    /// incarnation after it has left. This never searches historical objects.
    pub(in crate::game) fn resolution_reference(
        &self,
        object: vizier_core::ObjectId,
    ) -> Option<ObjectReference> {
        let reference = if self.object(object).is_some() {
            ObjectReference::Live(object)
        } else {
            let reference @ ObjectReference::LastKnown(_) =
                self.active_flow().stack.resolving.as_ref()?
            else {
                return None;
            };
            reference.clone()
        };
        let state = self.reference_object(&reference)?;
        (state.id == object
            && state.location == self.location(crate::state::ZoneKind::Stack, None)
            && matches!(
                state.role,
                crate::state::ObjectRole::Spell(_)
                    | crate::state::ObjectRole::StackAbility(_)
                    | crate::state::ObjectRole::InherentAbility(_)
            ))
        .then_some(reference)
    }

    pub(in crate::game) fn resolution_object(
        &self,
        object: vizier_core::ObjectId,
    ) -> Option<&'a crate::state::ObjectState> {
        self.reference_object(&self.resolution_reference(object)?)
    }

    /// Test the selected flow's exact resolving incarnation, live or retired.
    pub(in crate::game) fn is_resolving_object(&self, object: vizier_core::ObjectId) -> bool {
        self.resolution_reference(object).is_some_and(|reference| {
            self.active_flow().stack.resolving.as_ref() == Some(&reference)
        })
    }

    pub(in crate::game) fn evaluation_references_are_valid(
        &self,
        continuation: &crate::state::EvaluationContinuation,
    ) -> bool {
        // A register keeps the reference of an object that the resolution
        // moved, such as a card that it exiled. Its last known information
        // answers (rule 608.2h).
        continuation.information_references().all(|reference| {
            self.resume_information_reference(&mut reference.clone())
                .is_some()
        })
    }

    pub(in crate::game) fn is_retired_resolving_ability(
        &self,
        ability: &crate::state::StackAbilityState,
    ) -> bool {
        let Some(ObjectReference::LastKnown(known)) = &self.active_flow().stack.resolving else {
            return false;
        };
        self.last_known(*known).is_some_and(|known| {
            self.resolution_ability(known.object.id)
                .is_some_and(|stored| *stored == *ability)
        })
    }

    pub(in crate::game) fn resolution_ability(
        &self,
        object: vizier_core::ObjectId,
    ) -> Option<std::borrow::Cow<'a, crate::state::StackAbilityState>> {
        use crate::state::ObjectRole;
        let reference = self.resolution_reference(object)?;
        let ObjectRole::StackAbility(ability) = &self.reference_object(&reference)?.role else {
            return None;
        };
        if matches!(reference, ObjectReference::Live(_)) {
            return Some(std::borrow::Cow::Borrowed(ability));
        }
        // Historical snapshots stay immutable. Rebind the executing copy's
        // information references exactly as the reducer does for a live ability.
        let mut ability = ability.as_ref().clone();
        ability
            .try_map_information_references(|reference| {
                self.resume_information_reference(reference).ok_or(())
            })
            .ok()?;
        Some(std::borrow::Cow::Owned(ability))
    }

    pub(in crate::game) fn resume_information_reference(
        &self,
        reference: &mut ObjectReference,
    ) -> Option<()> {
        if let ObjectReference::Live(object) = reference
            && self.object(*object).is_none()
        {
            let known = self.state.last_known.latest_for(*object)?;
            let snapshot = self.last_known(known)?;
            if snapshot.object.game != self.address().game {
                return None;
            }
            *reference = ObjectReference::LastKnown(known);
        }
        self.reference_object(reference).map(|_| ())
    }

    pub(in crate::game) fn information_reference(
        &self,
        reference: &ObjectReference,
    ) -> Option<ObjectReference> {
        self.reference_object(reference)?;
        let information = crate::state::object_information::for_reference(self.state, reference)?;
        self.reference_object(&information)?;
        Some(information)
    }

    pub(in crate::game) fn object_owner_mutations(
        &self,
        object: vizier_core::ObjectId,
        owner: vizier_core::PlayerId,
    ) -> Option<Vec<crate::state::MagicEventKind>> {
        self.object(object)?;
        self.player(owner)?;
        crate::game::object_owner::mutations(self.state, object, owner)
    }

    pub(in crate::game) fn chosen_player(
        &self,
        source: vizier_core::ObjectId,
    ) -> Option<vizier_core::PlayerId> {
        self.object(source)?;
        crate::state::chosen_player(self.state, source, 0)
    }

    pub(in crate::game) fn chosen_color(
        &self,
        source: vizier_core::ObjectId,
    ) -> Option<vizier_content_magic::ManaColor> {
        self.object(source)?;
        crate::state::chosen_color(self.state, source, 0)
    }

    pub(in crate::game) fn current_reference(
        &self,
        reference: &ObjectReference,
    ) -> Option<ObjectReference> {
        match reference {
            ObjectReference::Live(object) => {
                self.object(*object).map(|_| ObjectReference::Live(*object))
            }
            ObjectReference::LastKnown(last_known) => {
                let snapshot = self.last_known(*last_known)?;
                if snapshot.object.game != self.address().game {
                    return None;
                }
                let components = snapshot
                    .object
                    .representation
                    .card_like()
                    .map_or(&[][..], |card| card.components());
                if !components.is_empty() {
                    let mut current = None;
                    for component in components {
                        let candidate = self.state.components.get(*component)?.current_object?;
                        self.object(candidate)?;
                        if current.is_some_and(|current| current != candidate) {
                            return None;
                        }
                        current = Some(candidate);
                    }
                    return current.map(ObjectReference::Live);
                }
                let mut matching = self
                    .context
                    .objects()
                    .filter(|(_, object)| {
                        object.provenance.lineage == snapshot.object.provenance.lineage
                    })
                    .map(|(object, _)| object);
                let current = matching.next()?;
                matching
                    .next()
                    .is_none()
                    .then_some(ObjectReference::Live(current))
            }
        }
    }

    pub(in crate::game) fn activation_count(
        &self,
        source: &ObjectReference,
        ability: vizier_content_magic::AbilityDefId,
    ) -> u32 {
        self.tracked_activation_count(source, ability, false)
    }

    pub(in crate::game) fn tracked_activation_count(
        &self,
        source: &ObjectReference,
        ability: vizier_content_magic::AbilityDefId,
        lifetime: bool,
    ) -> u32 {
        if self.reference_object(source).is_none() {
            return 0;
        }
        self.active_game()
            .players
            .values()
            .flat_map(|player| &player.designations)
            .filter(|designation| {
                designation.kind == crate::game::activation::ACTIVATION_MARKER
                    && designation.value == crate::state::TypedValue::AbilityDefinition(ability)
                    && designation.source == crate::state::RulesSource::Object(source.clone())
                    && self.duration_active(&designation.duration)
                    && (lifetime || designation.created_at >= self.active_flow().turn.started_at)
            })
            .count()
            .try_into()
            .unwrap_or(u32::MAX)
    }
}
