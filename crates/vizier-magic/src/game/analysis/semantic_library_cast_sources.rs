//! Blind library casts bind only an issued current-top occurrence, never its face.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::Context;
use crate::state::{EffectKind, RuleQueryKind, TypedValue, ZoneKind};
use crate::{
    AnalysisHandle, MagicEngine, SemanticReferenceGraph, SimulationError, VisibleActionKind,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::PlayerId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticLibraryCastSource {
    pub handle: AnalysisHandle,
    pub owner: PlayerId,
    pub front: bool,
    pub back: bool,
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Vec<SemanticLibraryCastSource>, SimulationError> {
    let visible = context
        .view
        .zones
        .iter()
        .flat_map(|zone| &zone.cards)
        .map(|card| card.handle)
        .collect::<BTreeSet<_>>();
    let mut sources = BTreeMap::new();
    for offer in &context.view.actions {
        let back = match offer.kind {
            VisibleActionKind::CastSpell => false,
            VisibleActionKind::PlayBackFace => true,
            VisibleActionKind::PlayFirst
            | VisibleActionKind::DrawFirst
            | VisibleActionKind::KeepOpeningHand
            | VisibleActionKind::Mulligan
            | VisibleActionKind::PlayLand
            | VisibleActionKind::ActivateManaAbility
            | VisibleActionKind::ActivateAbility
            | VisibleActionKind::TakeSpecialAction
            | VisibleActionKind::PassPriority
            | VisibleActionKind::DeclareAttackers
            | VisibleActionKind::DeclareBlockers
            | VisibleActionKind::AssignCombatDamage
            | VisibleActionKind::Concede => continue,
        };
        let source = offer.source.ok_or(SimulationError::InvalidObservation)?;
        if visible.contains(&source) {
            continue;
        }
        let handle = context.handle(source)?;
        let object = context.object(handle)?;
        let owner = context.view.viewer;
        if engine
            .objects_in(engine.location(ZoneKind::Library, Some(owner)))
            .last()
            != Some(&object)
        {
            // A public opaque exile is already bound by its object-row owner.
            continue;
        }
        if !crate::game::library_top_permission::can_cast(engine, owner, object, back) {
            return Err(SimulationError::InvalidObservation);
        }
        let row = sources.entry(handle).or_insert(SemanticLibraryCastSource {
            handle,
            owner,
            front: false,
            back: false,
        });
        if back {
            row.back = true;
        } else {
            row.front = true;
        }
    }
    Ok(sources.into_values().collect())
}

impl SemanticReferenceGraph {
    /// Validate the identity-only source domain before decoding or construction.
    /// # Errors
    /// Rejects foreign, duplicate, pending, unoffered or definition-bearing aliases.
    pub fn validate_library_cast_sources(&self) -> Result<(), SimulationError> {
        self.validate_library_top_look_shape()?;
        if self.library_cast_sources.len() > 1 {
            return Err(SimulationError::InvalidObservation);
        }
        let visible = self
            .battlefield
            .iter()
            .map(|row| row.handle)
            .chain(self.stack.iter().map(|row| row.object))
            .chain(
                self.zones
                    .iter()
                    .flat_map(|zone| &zone.cards)
                    .map(|row| row.handle),
            )
            .chain(self.recipient_hand.iter().map(|row| row.handle))
            .chain(self.visible_other_hands.iter().map(|row| row.handle))
            .chain(self.visible_library.iter().map(|row| row.handle))
            .chain(self.revealed_draw.iter().map(|row| row.handle))
            .chain(self.prior_revealed_draws.iter().map(|row| row.handle))
            .chain(
                self.pending_object_choice
                    .iter()
                    .flat_map(|choice| &choice.inspected)
                    .map(|row| row.handle),
            )
            .chain(
                self.pending_object_group
                    .iter()
                    .flat_map(|choice| &choice.inspected)
                    .map(|row| row.handle),
            )
            .collect::<BTreeSet<_>>();
        for row in &self.library_cast_sources {
            if self.pending
                || row.handle.0 == 0
                || row.owner != self.viewer
                || !self.players.iter().any(|player| player.id == row.owner)
                || (!row.front && !row.back)
                || visible.contains(&row.handle)
            {
                return Err(SimulationError::InvalidObservation);
            }
        }
        Ok(())
    }
}

pub(super) fn look_owners(engine: &MagicEngine, viewer: PlayerId) -> Vec<PlayerId> {
    engine
        .players()
        .into_iter()
        .filter(|owner| {
            crate::game::library_top_permission::reveals_top(engine, *owner)
                || (engine.decision_authority(*owner) == Some(viewer)
                    && crate::game::library_top_permission::can_look(engine, *owner))
        })
        .collect()
}

impl SemanticReferenceGraph {
    /// Checks current-top capability scope without interpreting pinned programs.
    /// # Errors
    /// Rejects duplicate, unordered or unauthorized participant scopes.
    pub fn validate_library_top_look_shape(&self) -> Result<(), SimulationError> {
        if self
            .library_top_look
            .windows(2)
            .any(|pair| pair[0] >= pair[1])
            || self
                .library_top_look
                .iter()
                .any(|owner| !self.players.iter().any(|player| player.id == *owner))
        {
            return Err(SimulationError::InvalidObservation);
        }
        Ok(())
    }

    /// A transient top-look must have a current public producer in pinned content.
    /// Concrete root admission additionally re-evaluates the native permission.
    /// # Errors
    /// Rejects forged permissions, inactive sources and invalid participant scopes.
    pub fn validate_library_top_look(&self, pack: &crate::CardPack) -> Result<(), SimulationError> {
        self.validate_library_top_look_shape()?;
        let catalog = pack.catalog();
        // "Players play with the top card of their libraries revealed" is a
        // static rule about each player, whoever controls its source. A
        // face-up plane states it from the command zone (rule 901.7).
        let command = self
            .zones
            .iter()
            .filter(|zone| {
                self.locations.regions.iter().any(|region| {
                    region.handle == zone.location.region
                        && region.configuration.kind == crate::state::ZoneKind::Command
                })
            })
            .flat_map(|zone| &zone.cards);
        let all_revealed = !self.library_top_look.is_empty()
            && self
                .battlefield
                .iter()
                .filter(|row| {
                    row.permanent
                        .as_ref()
                        .is_some_and(|permanent| !permanent.phased_out)
                })
                .chain(command)
                .flat_map(|row| &row.characteristics.abilities)
                .filter_map(|id| catalog.ability(*id))
                .flat_map(|ability| &ability.programs.continuous)
                .filter_map(|id| catalog.program(*id))
                .any(|program| {
                    vizier_content_magic::decode_static_restriction(program).is_ok_and(|rule| {
                        rule == vizier_content_magic::StaticRestriction::PlayersTopCardsRevealed
                    })
                });
        for owner in &self.library_top_look {
            let allowed = all_revealed
                || self
                    .battlefield
                    .iter()
                    .filter(|row| {
                        row.characteristics.controller == Some(*owner)
                            && row
                                .permanent
                                .as_ref()
                                .is_some_and(|permanent| !permanent.phased_out)
                    })
                    .flat_map(|row| &row.characteristics.abilities)
                    .filter_map(|id| catalog.ability(*id))
                    .flat_map(|ability| &ability.programs.continuous)
                    .filter_map(|id| catalog.program(*id))
                    .filter_map(|program| {
                        vizier_content_magic::decode_static_library_top_permission(program).ok()
                    })
                    .any(|permission| match permission {
                        vizier_content_magic::StaticLibraryTopPermission::Look => {
                            *owner == self.viewer
                                || self.decision_control.is_some_and(|control| {
                                    control.authority == self.viewer && control.subject == *owner
                                })
                        }
                        vizier_content_magic::StaticLibraryTopPermission::PlayTypes {
                            look,
                            ..
                        } => {
                            look && (*owner == self.viewer
                                || self.decision_control.is_some_and(|control| {
                                    control.authority == self.viewer && control.subject == *owner
                                }))
                        }
                        vizier_content_magic::StaticLibraryTopPermission::Reveal => true,
                        vizier_content_magic::StaticLibraryTopPermission::CastSubtype(_) => false,
                    })
                || self.resolved_look(pack, *owner);
            if !allowed {
                return Err(SimulationError::InvalidObservation);
            }
        }
        Ok(())
    }
}

impl SemanticReferenceGraph {
    /// Whether a rule that a resolution gave lets `owner` look, and the
    /// viewer is that player or decides for them. One pass over the public
    /// effects.
    fn resolved_look(&self, pack: &crate::CardPack, owner: PlayerId) -> bool {
        let sees = owner == self.viewer
            || self.decision_control.is_some_and(|control| {
                control.authority == self.viewer && control.subject == owner
            });
        sees && self.effects.iter().any(|effect| {
            matches!(&effect.kind, EffectKind::Query(rule)
                if rule.kind == RuleQueryKind::Restriction
                    && rule.query == crate::game::player_rule_effect::PLAYER_STATIC_RULE)
                && matches!(effect.captured.as_slice(), [TypedValue::Player(named)] if *named == owner)
                && pack
                    .catalog()
                    .program(effect.program)
                    .and_then(vizier_content_magic::decode_player_rule_contribution)
                    .is_some_and(|(_, rule)| {
                        rule == vizier_content_magic::PlayerRuleContribution::LibraryLook
                    })
        })
    }

    /// Validate live library permissions against their pinned public producers.
    /// # Errors
    /// Rejects malformed occurrences and missing or inactive static producers.
    pub fn validate_library_permissions(
        &self,
        pack: &crate::CardPack,
    ) -> Result<(), SimulationError> {
        self.validate_library_cast_sources()?;
        self.validate_library_top_look(pack)?;
        if self
            .library_cast_sources
            .iter()
            .any(|source| !self.library_cast_definition_allowed(pack, source.owner, None, false))
        {
            return Err(SimulationError::InvalidObservation);
        }
        for (source, owner, back) in self.announced_library_casts() {
            // A resolving instruction is the permission of the spell that it
            // offers (rule 608.2g).
            if self.resolving.is_some() {
                continue;
            }
            let card = self
                .visible_library
                .iter()
                .find(|card| card.handle == source)
                .ok_or(SimulationError::InvalidObservation)?;
            if !self.library_cast_definition_allowed(pack, owner, Some(card.definition), back) {
                return Err(SimulationError::InvalidObservation);
            }
        }
        Ok(())
    }

    /// Exact chooser-only current-top sources bound by a casting continuation.
    /// They expire with the cursor and never become durable position grants.
    #[must_use]
    pub fn announced_library_casts(&self) -> Vec<(AnalysisHandle, PlayerId, bool)> {
        use crate::SemanticPendingSubject;
        if !self.pending
            || self
                .decision_control
                .is_none_or(|control| control.authority != self.viewer)
        {
            return Vec::new();
        }
        [
            self.pending_modes
                .as_ref()
                .map(|choice| (choice.subject, choice.command_player)),
            self.pending_variables
                .as_ref()
                .map(|choice| (choice.subject, choice.command_player)),
            self.pending_targets
                .as_ref()
                .map(|choice| (choice.subject, choice.command_player)),
            self.pending_payment
                .as_ref()
                .map(|choice| (choice.subject, choice.command_player)),
        ]
        .into_iter()
        .flatten()
        .filter_map(|(subject, owner)| {
            let (source, back) = match subject {
                SemanticPendingSubject::Cast(source)
                | SemanticPendingSubject::CastFace { source, .. } => (source, false),
                SemanticPendingSubject::CastBack(source) => (source, true),
                SemanticPendingSubject::ResolutionSpell(_)
                | SemanticPendingSubject::ResolutionAbility(_)
                | SemanticPendingSubject::RetainedResolutionAbility(_)
                | SemanticPendingSubject::SpecialAction(_)
                | SemanticPendingSubject::ActivatedAbility { .. }
                | SemanticPendingSubject::ReturnEntry(_)
                | SemanticPendingSubject::TurnBoundary
                | SemanticPendingSubject::CombatDeclaration => return None,
            };
            self.visible_library
                .iter()
                .any(|card| {
                    card.handle == source
                        // A resolving instruction can offer the card of
                        // another player (rule 608.2g).
                        && (card.owner == owner && card.depth == 0
                            || self.resolving.is_some())
                })
                .then_some((source, owner, back))
        })
        .collect()
    }

    pub(crate) fn library_cast_definition_allowed(
        &self,
        pack: &crate::CardPack,
        owner: PlayerId,
        definition: Option<vizier_content_magic::CardDefId>,
        back: bool,
    ) -> bool {
        let catalog = pack.catalog();
        let face = definition.and_then(|definition| {
            if back {
                pack.cast_back_face(definition)
                    .and_then(|face| catalog.face(face))
            } else {
                pack.default_face(definition)
            }
        });
        if face.is_some_and(|face| {
            pack.land_type()
                .is_some_and(|land| face.type_line.card_types.contains(&land))
        }) {
            return false;
        }
        if definition.is_some() && face.is_none() {
            return false;
        }
        // The top card shows its default face, with the values that effects
        // on the cards of a library give it.
        let default_face =
            !back && definition.is_some_and(|definition| pack.split_halves(definition).is_none());
        let shown = face.filter(|_| default_face).and_then(|face| {
            crate::game::recipient_zone_card::values(
                self,
                pack,
                owner,
                vizier_content_magic::StaticZones::LIBRARY,
                face.id,
            )
        });
        let type_line = if default_face {
            shown.as_ref().map(|shown| &shown.type_line)
        } else {
            face.map(|face| &face.type_line)
        };
        self.battlefield
            .iter()
            .filter(|row| {
                row.characteristics.controller == Some(owner)
                    && row
                        .permanent
                        .as_ref()
                        .is_some_and(|permanent| !permanent.phased_out)
            })
            .flat_map(|row| &row.characteristics.abilities)
            .filter_map(|id| catalog.ability(*id))
            .flat_map(|ability| &ability.programs.continuous)
            .filter_map(|id| catalog.program(*id))
            .filter_map(|program| {
                vizier_content_magic::decode_static_library_top_permission(program).ok()
            })
            .any(|permission| match permission {
                vizier_content_magic::StaticLibraryTopPermission::Look
                | vizier_content_magic::StaticLibraryTopPermission::Reveal => false,
                vizier_content_magic::StaticLibraryTopPermission::PlayTypes { types, .. } => {
                    type_line.is_none_or(|type_line| {
                        [
                            vizier_content_magic::PermanentType::Artifact,
                            vizier_content_magic::PermanentType::Creature,
                            vizier_content_magic::PermanentType::Enchantment,
                            vizier_content_magic::PermanentType::Planeswalker,
                        ]
                        .into_iter()
                        .any(|kind| {
                            types & u32::from(kind.runtime_bit()) != 0
                                && pack
                                    .permanent_type_id(kind)
                                    .is_some_and(|id| type_line.card_types.contains(&id))
                        })
                    })
                }
                vizier_content_magic::StaticLibraryTopPermission::CastSubtype(subtype) => type_line
                    .is_none_or(|type_line| {
                        catalog
                            .registries
                            .subtypes
                            .id_for(subtype)
                            .is_some_and(|subtype| type_line.subtypes.contains(&subtype))
                    }),
            })
            || crate::game::play_permission::recipient_allows(
                self,
                pack,
                owner,
                definition,
                vizier_rules::PlayZone::LibraryTop,
                back,
                false,
                shown.as_ref(),
            )
    }
}
