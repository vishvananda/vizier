//! Require source receipts for every field populated by Oracle frame parsers.
//!
//! This gate belongs to Oracle compilation, before publication of a compiled card.
//! Structured compilation deliberately does not claim English source provenance.
use crate::source::{NormalizedCard, NormalizedFace};
use crate::{CardCoverage, Diagnostic, FrameSyntax, FrameSyntaxSubject, ManaCostExpr};

pub(crate) fn validate_fields(
    card: &NormalizedCard,
    kicker_costs: &[Option<crate::KickerCost<ManaCostExpr>>],
    origins: &[FrameSyntax],
    coverage: &mut CardCoverage,
) {
    for (face, subject) in required(card, kicker_costs) {
        if origins.iter().any(|origin| {
            let source = origin.value();
            source.subject == subject && face.is_none_or(|index| source.face_index == index)
        }) {
            continue;
        }
        coverage.diagnostics.push(Diagnostic {
            reason: crate::UnsupportedReason::InvalidSource,
            face,
            ability: None,
            source_start: 0,
            source_end: face.map_or(0, |index| card.faces[index].oracle_text.len()),
            detail: format!("Oracle frame field {subject:?} has no accepting syntax record"),
        });
    }
}

fn required(
    card: &NormalizedCard,
    kicker_costs: &[Option<crate::KickerCost<ManaCostExpr>>],
) -> Vec<(Option<usize>, FrameSyntaxSubject)> {
    // Name every field so a new normalized destination forces provenance review.
    // These ignored fields are structured import facts, not parsed frame clauses.
    // Printed keyword obligations are derived separately through the existing
    // accepting grammars; imported metadata alone does not require a receipt.
    let NormalizedCard {
        oracle_id: _,
        local_id: _,
        // Geometry is imported; room instructions have ability source receipts.
        dungeon: _,
        name: _,
        original_set_codes: _,
        layout: _,
        faces,
        keywords: _,
        produced_mana: _,
        color_identity: _,
        components: _,
        printing: _,
        unconsumed_source_keys: _,
        deck_restrictions,
        partner_with,
        casting_restrictions,
    } = card;
    let mut required = Vec::new();
    for (index, face) in faces.iter().enumerate() {
        required.extend(face_fields(face).map(|subject| (Some(index), subject)));
        if kicker_costs.get(index).is_some_and(Option::is_some) {
            required.push((Some(index), FrameSyntaxSubject::KickerCost));
        }
    }
    required.extend(
        casting_restrictions
            .iter()
            .map(|restriction| (None, FrameSyntaxSubject::CastingRestriction(*restriction))),
    );
    // The lit numbers come from the printings, not from a clause of the text.
    required.extend(
        deck_restrictions
            .iter()
            .filter(|restriction| {
                !matches!(
                    restriction,
                    vizier_content_magic::CardDeckRestriction::AttractionLights(_)
                )
            })
            .map(|restriction| (None, FrameSyntaxSubject::DeckRestriction(*restriction))),
    );
    required.extend(
        partner_with
            .iter()
            .map(|partner| (None, FrameSyntaxSubject::PartnerWith(partner.clone()))),
    );
    required
}

fn face_fields(face: &NormalizedFace) -> impl Iterator<Item = FrameSyntaxSubject> {
    use FrameSyntaxSubject as Subject;
    // No `..`: new fields must explicitly choose imported or parsed provenance.
    let NormalizedFace {
        oracle_id: _,
        name: _,
        mana_symbols: _,
        type_line: _,
        oracle_text: _,
        power: _,
        toughness: _,
        loyalty: _,
        defense: _,
        colors: _,
        color_indicator: _,
        produced_mana: _,
        // The kicker cost's own syntax subject covers these.
        kicker_additional_costs: _,
        bestow_cost,
        evoke_cost,
        evoke_exile_color,
        flashback_cost,
        // The flashback cost's own syntax subject covers these.
        flashback_additional_costs: _,
        harmonize_cost,
        mayhem,
        freerunning_cost,
        freerunning_additional_costs: _,
        prowl_cost,
        spectacle_cost,
        disturb_cost,
        converted_cast_cost,
        sneak_cost,
        gift,
        splice,
        escape,
        suspend,
        madness_cost,
        miracle_cost,
        graveyard_discard_permission,
        buyback,
        mutate,
    } = face;
    [
        (bestow_cost.is_some(), Subject::BestowCost),
        (
            evoke_cost.is_some() || evoke_exile_color.is_some(),
            Subject::EvokeCost,
        ),
        (flashback_cost.is_some(), Subject::FlashbackCost),
        (harmonize_cost.is_some(), Subject::HarmonizeCost),
        (mayhem.is_some(), Subject::Mayhem),
        (freerunning_cost.is_some(), Subject::FreerunningCost),
        (prowl_cost.is_some(), Subject::ProwlCost),
        (spectacle_cost.is_some(), Subject::SpectacleCost),
        (disturb_cost.is_some(), Subject::DisturbCost),
        (converted_cast_cost.is_some(), Subject::ConvertedCastCost),
        (sneak_cost.is_some(), Subject::SneakCost),
        (gift.is_some(), Subject::Gift),
        (escape.is_some(), Subject::EscapeCost),
        (suspend.is_some(), Subject::SuspendCost),
        (madness_cost.is_some(), Subject::MadnessCost),
        (miracle_cost.is_some(), Subject::MiracleCost),
        (
            graveyard_discard_permission.is_some(),
            Subject::GraveyardDiscardPermission,
        ),
        (buyback.is_some(), Subject::BuybackCost),
        (mutate.is_some(), Subject::MutateCost),
        (
            mutate.as_ref().is_some_and(|spec| spec.from_graveyard),
            Subject::MutateGraveyardPermission,
        ),
    ]
    .into_iter()
    .filter_map(|(present, subject)| present.then_some(subject))
    .chain((0..splice.len()).map(Subject::SpliceCost))
}

#[cfg(test)]
#[path = "compiler_frame_coverage_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "compiler_source_coverage_tests.rs"]
mod source_tests;

#[cfg(test)]
#[path = "compiler_incoming_frame_tests.rs"]
mod incoming_tests;
