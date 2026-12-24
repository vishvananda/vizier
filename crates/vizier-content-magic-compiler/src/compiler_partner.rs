//! Printed partner abilities (rule 702.124), which pair two commanders.
use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

/// Whether `clause` is the printed keyword of this form. "Partner with"
/// names a card and has its own recognizer.
#[cfg(feature = "oracle-grammar")]
pub(super) fn matches_source(form: crate::PartnerAbility, clause: &str) -> bool {
    use crate::PartnerAbility;
    match form {
        PartnerAbility::Partner => clause == "Partner",
        PartnerAbility::CharacterSelect => clause == "Partner\u{2014}Character select",
        PartnerAbility::FatherAndSon => clause == "Partner\u{2014}Father & son",
        PartnerAbility::FriendsForever => {
            matches!(clause, "Partner\u{2014}Friends forever" | "Friends forever")
        }
        PartnerAbility::Survivors => clause == "Partner\u{2014}Survivors",
        PartnerAbility::With(_) => false,
        PartnerAbility::ChooseBackground => clause == "Choose a Background",
        PartnerAbility::DoctorsCompanion => clause == "Doctor's companion",
    }
}

#[cfg(feature = "oracle-grammar")]
pub(super) fn matches_named_source(partner: &str, clause: &str) -> bool {
    !partner.is_empty()
        && clause
            .strip_prefix("Partner with ")
            .is_some_and(|named| named == partner)
}

pub(super) fn registry() -> &'static SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![SyntaxForm {
            id: "mtg.frame.deck-permission.partner",
            mechanic: "deck.partner",
            recognizer: (),
            fixtures: &["compliance/cases/foundation/partner/search.mtg"],
        }])
        .expect("partner permission has a source case")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    vizier_content_text::syntax_evidence::descriptors(registry())
}
