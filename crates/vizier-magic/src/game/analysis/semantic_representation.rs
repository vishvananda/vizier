//! Historical representation uses the production card model. Component handles
//! are local to one record, never links to an inventory card or a hidden successor.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeMap;

use super::semantic_costs::PaymentEvents;
use super::semantic_history::History;
use super::{SemanticEvent, SemanticObjectReference, SemanticTimestamp, SimulationError};
use crate::CardPack;
use crate::MagicEngine;
use crate::state::{
    CardLikeRepresentation, CardSubstrate, ManaExpiry, ManaUnit, ObjectReference, RuleTag,
};
use vizier_content_magic::CardDefId;
use vizier_core::{EventSeq, ObjectId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticRepresentationComponent(pub u64);

pub type SemanticCardRepresentation = CardLikeRepresentation<
    SemanticObjectReference,
    SemanticRepresentationComponent,
    SemanticTimestamp,
    SemanticEvent,
>;

/// The controller can see the underlying definition. An opaque row carries
/// no such identity and must separately satisfy `export_opaque`.
pub(super) fn face_down_definition(
    visible: crate::VisiblePermanentDefinition,
    substrate: &CardSubstrate,
) -> bool {
    use crate::VisiblePermanentDefinition as Visible;
    match visible {
        Visible::FaceDown => true,
        Visible::Card(id) => match substrate {
            CardSubstrate::Components { definition, .. }
            | CardSubstrate::Virtual { definition, .. } => id == *definition,
            CardSubstrate::Token { .. } | CardSubstrate::Opaque { .. } => false,
        },
        Visible::Token(id) => match substrate {
            CardSubstrate::Token { definition, .. } => id == *definition,
            CardSubstrate::Components { .. }
            | CardSubstrate::Virtual { .. }
            | CardSubstrate::Opaque { .. } => false,
        },
    }
}

/// An opaque face-down occurrence has public characteristics and a rule
/// profile, but no printed face, substrate, components or card definition.
/// Its physical card assignment belongs only to a root hypothesis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticOpaqueFaceDown {
    pub rule: RuleTag,
    pub cast_method: Option<RuleTag>,
    /// The public X payment that selected a Mask card, without source or
    /// event identities. Absent for face-down exile.
    pub mask_payment: Option<Vec<SemanticMaskMana>>,
}

pub type SemanticMaskMana = crate::state::FaceDownCastMana;

impl SemanticOpaqueFaceDown {
    /// Only profiles whose public cause fixes the hidden face transition may
    /// travel without the full card representation.
    #[must_use]
    pub fn supported_public_profile(&self) -> bool {
        let payment_valid = self.mask_payment.as_ref().is_some_and(|payment| {
            payment.len() <= crate::MAX_ENUMERATED_OBJECT_CANDIDATES
                && payment.iter().all(|unit| {
                    unit.amount.get() > 0
                        && unit.restrictions.len() <= crate::MAX_ENUMERATED_OBJECT_CANDIDATES
                        && unit
                            .restrictions
                            .iter()
                            .all(|restriction| restriction.definition().is_some())
                })
        });
        (self.rule == crate::game::face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS
            && self.cast_method == Some(self.rule)
            && payment_valid)
            // An effect turned the permanent face down; how it was cast
            // before does not change.
            || (self.rule == crate::game::turn_face_down::TURNED_FACE_DOWN
                && self.mask_payment.is_none())
            // An entry has no cast marker. A turn can retain one from
            // the earlier cast, even after a morph was turned face up.
            || ([
                crate::game::manifest::CYBERMAN_FACE_DOWN,
                crate::game::manifest::FIVE_FIVE_ARTIFACT_FACE_DOWN,
            ]
            .contains(&self.rule)
                && self.mask_payment.is_none()
                && self.cast_method.is_none_or(|method| {
                    [
                        crate::game::morph::MORPH_FACE_DOWN,
                        crate::game::morph::DISGUISE_FACE_DOWN,
                        crate::game::bestow::BESTOW_CAST,
                        crate::game::impending::IMPENDING_CAST,
                    ]
                    .contains(&method)
                }))
            || ([
                crate::game::morph::MORPH_FACE_DOWN,
                crate::game::morph::DISGUISE_FACE_DOWN,
            ]
            .contains(&self.rule)
                && self.cast_method == Some(self.rule)
                && self.mask_payment.is_none())
            || ([
                crate::game::face_down_cast::FACE_DOWN_EXILED_CARD,
                crate::game::manifest::MANIFEST_FACE_DOWN,
                crate::game::cloak::CLOAK_FACE_DOWN,
                crate::game::manifest::FOREST_LAND_FACE_DOWN,
                crate::game::foretell::FORETELL_FACE_DOWN,
                crate::game::foretell::FORETOLD_LESS_TWO,
                crate::state::agenda::HIDDEN_AGENDA,
            ]
            .contains(&self.rule)
                && self.cast_method.is_none()
                && self.mask_payment.is_none())
    }

    /// Whether an out-of-band physical assignment obeys the public cause of
    /// this opaque row. The dummy mana provenance cannot affect this check:
    /// Mask uses the default spend permissions and a card-type spend kind.
    #[must_use]
    pub fn permits_card(&self, pack: &CardPack, card: CardDefId) -> bool {
        if !self.supported_public_profile() {
            return false;
        }
        // Only a conspiracy is put into the command zone with a hidden agenda.
        if self.rule == crate::state::agenda::HIDDEN_AGENDA {
            return pack.catalog().card(card).is_some_and(|card| {
                crate::state::variant_deck::is_conspiracy(pack.catalog(), card)
            });
        }
        // A prior cast marker also constrains the recipient's physical
        // hypothesis. Entry or an ordinary turn supplies no such marker.
        if [
            crate::game::manifest::CYBERMAN_FACE_DOWN,
            crate::game::manifest::FIVE_FIVE_ARTIFACT_FACE_DOWN,
        ]
        .contains(&self.rule)
        {
            return match self.cast_method {
                None => pack.catalog().card(card).is_some(),
                Some(crate::game::bestow::BESTOW_CAST) => pack
                    .default_face(card)
                    .is_some_and(|face| face.bestow_cost.is_some()),
                Some(crate::game::impending::IMPENDING_CAST) => {
                    let mechanic = pack
                        .catalog()
                        .registries
                        .mechanics
                        .id_for("casting.impending");
                    crate::game::surge::ability_of(pack, card)
                        .is_some_and(|ability| Some(ability.mechanic) == mechanic)
                }
                Some(
                    crate::game::morph::MORPH_FACE_DOWN | crate::game::morph::DISGUISE_FACE_DOWN,
                ) => pack.abilities(card).iter().any(|ability| {
                    crate::game::morph::ability_face_down_tag(pack, ability) == self.cast_method
                }),
                Some(RuleTag(_)) => false,
            };
        }
        if [
            crate::game::face_down_cast::FACE_DOWN_EXILED_CARD,
            crate::game::foretell::FORETOLD_LESS_TWO,
            crate::game::manifest::MANIFEST_FACE_DOWN,
            crate::game::manifest::FOREST_LAND_FACE_DOWN,
            crate::game::cloak::CLOAK_FACE_DOWN,
            crate::game::turn_face_down::TURNED_FACE_DOWN,
        ]
        .contains(&self.rule)
        {
            return pack.catalog().card(card).is_some();
        }
        if [
            crate::game::morph::MORPH_FACE_DOWN,
            crate::game::morph::DISGUISE_FACE_DOWN,
        ]
        .contains(&self.rule)
        {
            return pack.abilities(card).iter().any(|ability| {
                crate::game::morph::ability_face_down_tag(pack, ability) == Some(self.rule)
            });
        }
        let mechanic =
            (self.rule == crate::game::foretell::FORETELL_FACE_DOWN).then_some("foretell");
        if let Some(mechanic) = mechanic {
            let Some(mechanic) = pack.catalog().registries.mechanics.id_for(mechanic) else {
                return false;
            };
            return pack
                .abilities(card)
                .iter()
                .any(|ability| ability.mechanic == mechanic);
        }
        let Some(payment) = self.mask_payment.as_ref() else {
            return false;
        };
        let spent = payment
            .iter()
            .map(|unit| ManaUnit {
                kind: unit.kind,
                amount: unit.amount,
                source: ObjectReference::Live(ObjectId::from_parts(0, 1)),
                produced_by: EventSeq(0),
                restrictions: unit.restrictions.clone(),
                riders: Vec::new(),
                snow: unit.snow,
                cast_only: None,
                expires: ManaExpiry::Step,
            })
            .collect::<Vec<_>>();
        crate::game::face_down_cast::payable_from_spent(pack, card, &spent)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticRowRepresentation {
    Known(SemanticCardRepresentation),
    OpaqueFaceDown(SemanticOpaqueFaceDown),
}

impl SemanticRowRepresentation {
    #[must_use]
    pub fn face_down_rule(&self) -> Option<RuleTag> {
        match self {
            Self::Known(value) => value.face.face_down,
            Self::OpaqueFaceDown(value) => Some(value.rule),
        }
    }

    #[must_use]
    pub const fn known(&self) -> Option<&SemanticCardRepresentation> {
        match self {
            Self::Known(value) => Some(value),
            Self::OpaqueFaceDown(_) => None,
        }
    }

    pub fn known_mut(&mut self) -> Option<&mut SemanticCardRepresentation> {
        match self {
            Self::Known(value) => Some(value),
            Self::OpaqueFaceDown(_) => None,
        }
    }

    #[must_use]
    pub fn card_definition(&self) -> Option<CardDefId> {
        self.known()
            .and_then(CardLikeRepresentation::card_definition)
    }

    #[must_use]
    pub fn is_token(&self) -> bool {
        self.known().is_some_and(|value| match &value.substrate {
            CardSubstrate::Token { .. } => true,
            CardSubstrate::Components { .. }
            | CardSubstrate::Opaque { .. }
            | CardSubstrate::Virtual { .. } => false,
        })
    }

    pub(in crate::game::analysis) fn is_spell_copy(&self) -> bool {
        self.known().is_some_and(|value| {
            matches!(
                &value.substrate,
                CardSubstrate::Virtual {
                    kind: crate::state::VirtualObjectKind::SpellCopy,
                    ..
                }
            )
        })
    }

    /// A token, a spell copy or a rules-created object such as a dungeon
    /// ceases to exist when it leaves its zone. No card succeeds it.
    pub(in crate::game::analysis) fn leaves_no_card(&self) -> bool {
        self.is_token()
            || self.known().is_some_and(|value| match &value.substrate {
                CardSubstrate::Virtual { kind, .. } => match kind {
                    crate::state::VirtualObjectKind::SpellCopy
                    | crate::state::VirtualObjectKind::RulesCreated => true,
                    crate::state::VirtualObjectKind::Conjured => false,
                },
                CardSubstrate::Components { .. }
                | CardSubstrate::Opaque { .. }
                | CardSubstrate::Token { .. } => false,
            })
    }

    #[must_use]
    pub fn is_face_down(&self) -> bool {
        match self {
            Self::Known(value) => value.face.face_down.is_some(),
            Self::OpaqueFaceDown(_) => true,
        }
    }
}

pub(super) fn export(
    engine: &MagicEngine,
    value: &CardLikeRepresentation,
    definition_visible: bool,
    history: &mut History,
    events: &mut PaymentEvents,
    reference: impl FnMut(&ObjectReference) -> Result<SemanticObjectReference, SimulationError>,
) -> Result<SemanticCardRepresentation, SimulationError> {
    let copy_entries = value
        .copy
        .iter()
        .flat_map(|top| std::iter::once(&**top).chain(&top.beneath))
        .flat_map(|layer| std::iter::once(&layer.copiable).chain(layer.other_face.as_deref()))
        .map(|values| {
            [
                values.type_line.supertypes.len(),
                values.type_line.card_types.len(),
                values.type_line.subtypes.len(),
                values.abilities.len(),
                values.keywords.len(),
                1,
            ]
            .into_iter()
            .fold(0usize, usize::saturating_add)
        })
        .fold(0usize, usize::saturating_add);
    if value.components().len().saturating_add(copy_entries) > 1024 {
        return Err(SimulationError::WorkBudget);
    }
    match &value.substrate {
        CardSubstrate::Opaque { .. } => return Err(SimulationError::OpaqueCardIdentity),
        CardSubstrate::Components { .. }
        | CardSubstrate::Token { .. }
        | CardSubstrate::Virtual { .. } => {}
    }
    if value.face.face_down.is_some_and(|rule| {
        !definition_visible || !engine.characteristic_rules.supports_face_down(rule)
    }) || value
        .intrinsic_owner()
        .is_some_and(|owner| engine.rules_query().player(owner).is_none())
    {
        return Err(SimulationError::IncompleteKnowledge);
    }
    crate::state::validate_card_like(value).map_err(|_| SimulationError::InvalidObservation)?;
    crate::state::validate_card_like_content(engine.pack.catalog(), value)
        .map_err(|_| SimulationError::InvalidObservation)?;
    for layer in value
        .copy
        .iter()
        .flat_map(|top| std::iter::once(&**top).chain(&top.beneath))
    {
        for values in std::iter::once(&layer.copiable).chain(layer.other_face.as_deref()) {
            crate::state::validate_copiable_shape(values)
                .map_err(|_| SimulationError::InvalidObservation)?;
        }
    }
    let mut components = BTreeMap::new();
    value.try_map_references(
        reference,
        |component| {
            let next = SemanticRepresentationComponent(components.len() as u64 + 1);
            Ok(*components.entry(*component).or_insert(next))
        },
        |timestamp| history.timestamp(*timestamp),
        |event| events.bind(*event),
    )
}

pub(super) fn export_opaque(
    engine: &MagicEngine,
    card: &CardLikeRepresentation,
) -> Result<SemanticOpaqueFaceDown, SimulationError> {
    use crate::state::{ComponentArrangement, FaceOrientation};
    let valid_substrate = match &card.substrate {
        CardSubstrate::Components {
            components,
            arrangement,
            ..
        } => match arrangement {
            ComponentArrangement::Single { component } => components.as_slice() == [*component],
            ComponentArrangement::Merged { .. }
            | ComponentArrangement::Melded { .. }
            | ComponentArrangement::Mutated { .. } => false,
        },
        CardSubstrate::Opaque { .. } => engine.cost_query_regions.is_some(),
        CardSubstrate::Token { .. } | CardSubstrate::Virtual { .. } => false,
    };
    let normal = match card.face.orientation {
        FaceOrientation::Normal => true,
        FaceOrientation::Transformed | FaceOrientation::Flipped => false,
    };
    let rule = card
        .face
        .face_down
        .ok_or(SimulationError::IncompleteKnowledge)?;
    // A copy effect under the face-down status is as hidden as the card: the
    // row says no more than for a printed card (rules 707.2 and 708.2a).
    let opaque = SemanticOpaqueFaceDown {
        rule,
        cast_method: card.face.cast_method,
        mask_payment: card.face.mask_payment.as_deref().cloned(),
    };
    if !valid_substrate
        || !opaque.supported_public_profile()
        || !normal
        || !engine.characteristic_rules.supports_face_down(rule)
    {
        return Err(SimulationError::IncompleteKnowledge);
    }
    crate::state::validate_card_like(card).map_err(|_| SimulationError::InvalidObservation)?;
    crate::state::validate_card_like_content(engine.pack.catalog(), card)
        .map_err(|_| SimulationError::InvalidObservation)?;
    Ok(opaque)
}

#[cfg(test)]
#[path = "semantic_representation_morph_tests.rs"]
mod morph_tests;
