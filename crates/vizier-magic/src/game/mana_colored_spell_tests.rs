//! Spending for a colored spell whose mana cost has no X.
use super::{ManaSpendKind, ManaSpendPermissions, SpendTraits, UnlimitedMana, spend_mana};
use crate::state::{
    ManaExpiry, ManaKind, ManaRequirement, ManaRestrictionId, ManaUnit, ObjectReference,
};
use vizier_content_magic::{
    ColorSet, ManaColor, ManaPayments, ManaSpendAtom, ManaSpendFact, ManaSpendQuality,
    ManaSpendRestrictionDefinition, ManaSpendTerm,
};
use vizier_core::{EventSeq, ObjectId};

#[test]
fn colored_non_x_spending_accepts_one_color_and_rejects_colorless_or_x() {
    let mut mana = ManaUnit {
        kind: ManaKind::Colorless,
        amount: 1.into(),
        source: ObjectReference::Live(ObjectId::from_parts(0, 1)),
        produced_by: EventSeq(1),
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: ManaExpiry::Step,
    };
    for quality in [
        ManaSpendQuality::Colorless,
        ManaSpendQuality::Fact(ManaSpendFact::VariableCost),
    ] {
        let term = ManaSpendTerm {
            group: 0,
            payments: ManaPayments::CAST,
            negated: true,
            atom: ManaSpendAtom::Quality(quality),
        };
        mana.restrictions.push(
            ManaRestrictionId::from_definition(ManaSpendRestrictionDefinition::Term(term)).unwrap(),
        );
    }
    let mut green = ColorSet::default();
    green.insert(ManaColor::Green);
    let mut both = green;
    both.insert(ManaColor::Blue);
    for (colors, has_x, expected) in [
        (Some(green), false, true),
        (Some(both), false, true),
        (Some(ColorSet::default()), false, false),
        (Some(green), true, false),
        (None, false, false),
    ] {
        let mut traits = SpendTraits::from(Vec::new());
        traits.colors = colors;
        traits.spell.variable_cost = has_x;
        let result = spend_mana(
            std::slice::from_ref(&mana),
            &[ManaRequirement::Generic(1.into())],
            &ManaSpendKind::Spell(traits),
            &ManaSpendPermissions::default(),
            UnlimitedMana::default(),
        );
        assert_eq!(result.is_some(), expected, "{colors:?}, X={has_x}");
    }
}

#[test]
fn exactly_three_color_mana_allows_only_a_three_color_spell() {
    let restriction =
        ManaRestrictionId::from_definition(ManaSpendRestrictionDefinition::Term(ManaSpendTerm {
            group: 0,
            payments: ManaPayments::CAST,
            negated: false,
            atom: ManaSpendAtom::Quality(ManaSpendQuality::Fact(ManaSpendFact::ExactColorCount(3))),
        }))
        .unwrap();
    let mana = ManaUnit {
        kind: ManaKind::Colorless,
        amount: 1.into(),
        source: ObjectReference::Live(ObjectId::from_parts(0, 1)),
        produced_by: EventSeq(1),
        restrictions: vec![restriction],
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: ManaExpiry::Step,
    };
    for count in 0..=5 {
        let mut colors = ColorSet::default();
        for color in ManaColor::ALL.into_iter().take(count) {
            colors.insert(color);
        }
        let mut traits = SpendTraits::from(Vec::new());
        traits.colors = Some(colors);
        let result = spend_mana(
            std::slice::from_ref(&mana),
            &[ManaRequirement::Generic(1.into())],
            &ManaSpendKind::Spell(traits.clone()),
            &ManaSpendPermissions::default(),
            UnlimitedMana::default(),
        );
        assert_eq!(result.is_some(), count == 3, "{count} colors");
        let ability = spend_mana(
            std::slice::from_ref(&mana),
            &[ManaRequirement::Generic(1.into())],
            &ManaSpendKind::ActivatedAbility(traits),
            &ManaSpendPermissions::default(),
            UnlimitedMana::default(),
        );
        assert!(ability.is_none());
    }
}
