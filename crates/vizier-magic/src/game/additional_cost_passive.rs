//! Non-resource handling for printed additional-cost routes.
//! Their mana is quoted and committed by the canonical payment owner.
use vizier_content_magic::AdditionalCostDefinition as Cost;
pub(super) fn satisfied_without_objects(costs: &[Cost]) -> bool {
    matches!(
        costs,
        [] | [Cost::Flash(_)
            | Cost::Waterbend(_)
            | Cost::SacrificePermanentOrPay { .. }
            | Cost::SacrificePermanentOrPayMana { .. }
            | Cost::SacrificeAnyNumber(_)]
    )
}

pub(super) fn needs_no_plan(costs: &[Cost]) -> bool {
    matches!(
        costs,
        [Cost::Behold { .. } | Cost::Flash(_) | Cost::Waterbend(_) | Cost::ForecastReveal { .. }]
    )
}
