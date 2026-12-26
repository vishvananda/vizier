use super::{PlayPermission, PlayTerms};

#[test]
fn every_term_code_that_decodes_encodes_to_itself() {
    let mut accepted = 0;
    for code in 0..=u8::MAX {
        if let Some(terms) = PlayTerms::from_code(code) {
            assert_eq!(terms.code(), code);
            accepted += 1;
        }
    }
    // Both prices have 72 codes. Colorless mana as any color has one code in
    // three of the 72 after them.
    assert_eq!(accepted, 72 + 72 + 24);
    assert!(PlayTerms::from_code(144).is_some());
    for between in [145, 146, 216, u8::MAX] {
        assert_eq!(PlayTerms::from_code(between), None);
    }
}

#[test]
fn every_card_tag_that_decodes_encodes_to_itself() {
    for zone in 1..=3 {
        for cards in 0..=u8::MAX {
            for actions in 1..=4 {
                for frequency in [1, 2, 3, u8::MAX] {
                    for window in 0..=u8::MAX {
                        let tags = [zone, cards, actions, frequency, window];
                        if let Some(permission) = PlayPermission::from_tags(tags) {
                            assert_eq!(permission.tags(), tags);
                        }
                    }
                }
            }
        }
    }
    let granted = PlayPermission::from_tags([2, 250, 2, 1, 1]);
    assert_eq!(granted.map(|permission| permission.terms.code()), Some(144));
}
