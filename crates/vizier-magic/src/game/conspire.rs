//! Conspire's Magic color qualification delegates tapping to the normal cost owner.
use super::{MagicEngine, in_flight::InFlightSubject};
use crate::state::StackChoices;
use vizier_content_magic::{AdditionalCostDefinition, ManaColor, TargetPredicate, TriggerCapture};

pub(super) fn tap_count(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<u16> {
    let Some(face) = super::replicate::face(engine, subject) else {
        return Some(0);
    };
    for (id, count) in choices.replicate_payments() {
        if super::conspire_grant::is_conspire(engine.pack.catalog(), *id)
            && (*count == 0 || *count > super::conspire_grant::limit(engine, subject, *id))
        {
            return None;
        }
    }
    face_tap_count(engine, face.id, choices)
}

pub(in crate::game) fn face_tap_count(
    engine: &MagicEngine,
    face: vizier_content_magic::FaceDefId,
    choices: &StackChoices,
) -> Option<u16> {
    engine.pack.catalog().face(face)?;
    let mut total = 0_u16;
    for (id, count) in choices.replicate_payments() {
        let ability = engine.pack.catalog().ability(*id)?;
        if ability
            .trigger
            .as_ref()
            .is_some_and(|t| t.captures == [TriggerCapture::ConspirePaid])
        {
            if *count == 0 || *count > u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
                return None;
            }
            total = total.checked_add(u16::try_from(count.checked_mul(2)?).ok()?)?;
        }
    }
    Some(total)
}

pub(super) fn append_cost(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
    costs: &mut Vec<AdditionalCostDefinition>,
) -> Option<()> {
    let count = tap_count(engine, subject, choices)?;
    if count == 0 {
        return Some(());
    }
    let face = super::replicate::face(engine, subject)?;
    let colors = ManaColor::ALL
        .into_iter()
        .filter(|c| face.colors.contains(*c))
        .collect();
    costs.push(AdditionalCostDefinition::TapPermanentCount {
        count,
        predicate: TargetPredicate::PermanentTypeColors {
            card_types: vec![engine.pack.creature_type()?],
            colors,
        },
    });
    Some(())
}

#[cfg(test)]
#[path = "conspire_tests.rs"]
pub(in crate::game) mod tests;
