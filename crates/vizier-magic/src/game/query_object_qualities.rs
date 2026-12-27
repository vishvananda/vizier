//! The values that one object has of a quality: its names, card types,
//! creature types, colors or counter kinds (rules 105.2, 122.1, 201.2 and
//! 205). One object gives any number of values, also none.
//!
//! Work: one read of the object. Creature types are matched against the
//! registered list, which the pack bounds.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::borrow::Cow;

use vizier_content_magic::RegionCardType;
use vizier_rules::{ObjectQuality, SharedQuality};

use super::RulesQuery;
use crate::game::evaluator::QualityValue;
use crate::state::ObjectReference;

impl RulesQuery<'_> {
    /// The reference that reads an object. One that left is read as it last
    /// was (rule 608.2h): a target stays a live reference after an earlier
    /// instruction moves it.
    pub(in crate::game) fn as_it_last_was<'a>(
        &self,
        reference: &'a ObjectReference,
    ) -> Option<Cow<'a, ObjectReference>> {
        Some(match reference {
            ObjectReference::Live(id) if self.object(*id).is_none() => Cow::Owned(
                ObjectReference::LastKnown(self.state.last_known.latest_for(*id)?),
            ),
            ObjectReference::Live(_) | ObjectReference::LastKnown(_) => Cow::Borrowed(reference),
        })
    }

    /// The values by which an object is compared with another. A card type
    /// restriction keeps only the types that the mask names.
    pub(super) fn shared_values(
        &self,
        reference: &ObjectReference,
        quality: SharedQuality,
    ) -> Option<Vec<QualityValue>> {
        match quality {
            SharedQuality::Of(quality) => self.qualities_of(reference, quality),
            SharedQuality::CardTypeAmong(mask) => {
                let admitted: Vec<_> = RegionCardType::ALL
                    .into_iter()
                    .filter(|kind| mask & kind.runtime_bit() != 0)
                    .filter_map(|kind| self.pack.region_card_type_id(kind))
                    .collect();
                let mut values = self.qualities_of(reference, ObjectQuality::CardType)?;
                values.retain(|value| {
                    matches!(value, QualityValue::CardType(kind) if admitted.contains(kind))
                });
                Some(values)
            }
        }
    }

    pub(super) fn qualities_of(
        &self,
        reference: &ObjectReference,
        quality: ObjectQuality,
    ) -> Option<Vec<QualityValue>> {
        let reference = self.as_it_last_was(reference)?;
        let object = self.reference_object(&reference)?;
        // Rules 108.2b and 111.7: a token outside the battlefield waits to
        // cease to exist and is not a card.
        if matches!(*reference, ObjectReference::Live(_))
            && object.is_token()
            && !matches!(object.role, crate::state::ObjectRole::Permanent(_))
        {
            return Some(Vec::new());
        }
        if quality == ObjectQuality::Name {
            let names = self.object_card_names(&reference)?;
            return Some(
                names
                    .into_iter()
                    .flatten()
                    .map(QualityValue::Name)
                    .collect(),
            );
        }
        if quality == ObjectQuality::CounterKind {
            return Some(
                object
                    .counters
                    .iter()
                    .filter(|(_, count)| count.get() > 0)
                    .map(|(kind, _)| QualityValue::CounterKind(*kind))
                    .collect(),
            );
        }
        let current;
        let characteristics = match &*reference {
            ObjectReference::Live(object) => {
                current = self.current_characteristics_shared(*object).ok()?;
                &*current
            }
            ObjectReference::LastKnown(known) => &self.last_known(*known)?.characteristics,
        };
        let type_line = &characteristics.type_line;
        Some(match quality {
            ObjectQuality::CardType => type_line
                .card_types
                .iter()
                .map(|kind| QualityValue::CardType(*kind))
                .collect(),
            // A changeling already has every creature type on its type line
            // (rule 702.73a).
            ObjectQuality::CreatureType => self
                .pack
                .creature_types
                .iter()
                .filter(|kind| type_line.subtypes.contains(kind))
                .map(|kind| QualityValue::CreatureType(*kind))
                .collect(),
            ObjectQuality::Color => [1, 2, 4, 8, 16]
                .into_iter()
                .filter(|bit| characteristics.colors.bits() & bit != 0)
                .map(QualityValue::Color)
                .collect(),
            ObjectQuality::ColorSet => vec![QualityValue::ColorSet(characteristics.colors.bits())],
            ObjectQuality::CardTypeSet => vec![QualityValue::card_type_set(&type_line.card_types)?],
            ObjectQuality::Name | ObjectQuality::CounterKind => return None,
        })
    }
}
