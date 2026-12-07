use super::*;

pub(super) fn assert_multitype_self_reference_normalizes() {
    unrecognized_entry_clauses_are_not_rewritten();
    let printed = "This land enters tapped. As it enters, choose a color other than red.";
    let rendered =
        "This land enters tapped.\nAs this enchantment enters, choose a color other than red.";
    assert_eq!(normalize(printed), normalize(rendered));

    for changed in [
        "This land enters tapped. As it enters, choose a color.",
        "This land enters tapped. As it enters, choose a color other than blue.",
        "As this land enters, choose a color other than red.\nThis land enters tapped.",
        "This land enters tapped. As another land enters, choose a color other than red.",
        "This land enters tapped. As it leaves, choose a color other than red.",
        "This land enters tapped.\nAs this unknown enters, choose a color other than red.",
        "This land enters tapped.\nAs this enchantment another player controls enters, choose a color other than red.",
        "This land enters tapped.\nAs this enchantment enters, choose a color other than blue.",
        "This land enters tapped.\nAs this enchantment enters, choose a color.",
    ] {
        assert_ne!(normalize(printed), normalize(changed), "{changed}");
    }
}

fn unrecognized_entry_clauses_are_not_rewritten() {
    for text in [
        "This unknown enters tapped.\nAs this enchantment enters, choose a color.",
        "This land enters tapped.\nAs this enchantment enters, draw a card.",
        "This land enters tapped.\nAs this enchantment enters tapped, choose a color.",
        "This land enters tapped.\nAs this enchantment enters, choose a color. Draw a card.",
        "This land enters tapped.\nAs another enchantment enters, choose a color.",
    ] {
        assert_eq!(normalize(text), text);
    }
}
