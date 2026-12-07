use vizier_content_text::cardinal::{DecimalSyntax, ENGLISH_CARDINALS as CARDINAL_WORDS};
use vizier_rules::MAXIMUM_BOUNDED_ITEMS;

use crate::{CardCastingRestriction, ManaColor, ManaKind, ManaKindSet, ManaSymbol};

/// Printed limit on a spell's announced X.
#[must_use]
pub const fn variable_maximum_text(maximum: crate::VariableMaximum) -> &'static str {
    match maximum {
        crate::VariableMaximum::ControlledSnowLands => {
            "X can't be greater than the number of snow lands you control."
        }
    }
}

/// Printed definition for the chosen-X opponent-graveyard count trait.
pub const OPPONENT_GRAVEYARD_X_DEFINITION: &str = "X is the number of artifact and/or creature cards in an opponent's graveyard as you cast this spell.";

pub const ATTACHED_REANIMATION_ENTRY_TEXT: &str = "When this Aura enters, if it's on the battlefield, it loses \"enchant creature card in a graveyard\" and gains \"enchant creature put onto the battlefield with this Aura.\" Return enchanted creature card to the battlefield under your control and attach this Aura to it.";
pub const ATTACHED_REANIMATION_ENTRY_TAPPED_TEXT: &str = "When this Aura enters, if it's on the battlefield, it loses \"enchant creature card in a graveyard\" and gains \"enchant creature put onto the battlefield with this Aura.\" Put enchanted creature card onto the battlefield tapped under your control and attach this Aura to it.";
pub const ATTACHED_REANIMATION_LEAVE_TEXT: &str =
    "When this Aura leaves the battlefield, that creature's controller sacrifices it.";
pub(super) const BANDING_REMINDER: &str = "Any creatures with banding, and up to one without, can attack in a band. Bands are blocked as a group. If any creatures with banding you control are blocking or being blocked by a creature, you divide that creature's combat damage, not its controller, among any of the creatures it's being blocked by or is blocking.";

pub(super) const PHASING_REMINDER: &str = "This phases in or out before its controller untaps during each of their untap steps. While it's phased out, it's treated as though it doesn't exist.";

vizier_content_text::define_vocabulary! {
    const COLOR_WORDS: ManaColor {
        ManaColor::White => "white",
        ManaColor::Blue => "blue",
        ManaColor::Black => "black",
        ManaColor::Red => "red",
        ManaColor::Green => "green",
        ManaColor::Colorless => "colorless",
    }
    pub const fn color_name;
    pub fn parse_color_name;
}

vizier_content_text::define_vocabulary! {
    const MANA_KIND_WORDS: ManaKind {
        ManaKind::White => "white",
        ManaKind::Blue => "blue",
        ManaKind::Black => "black",
        ManaKind::Red => "red",
        ManaKind::Green => "green",
        ManaKind::Colorless => "colorless",
    }
    pub const fn mana_kind_name;
    pub fn parse_mana_kind_name;
}

#[must_use]
pub fn mana_kind_set_name(set: ManaKindSet) -> Option<String> {
    let names = set
        .kinds()
        .into_iter()
        .map(mana_kind_name)
        .collect::<Vec<_>>();
    match names.as_slice() {
        [] => None,
        [name] => Some((*name).to_owned()),
        _ => Some(format!(
            "{} and/or {}",
            names[..names.len() - 1].join(", "),
            names[names.len() - 1]
        )),
    }
}

/// Formats one typed mana symbol using the source grammar's brace syntax.
#[must_use]
pub fn mana_symbol_text(symbol: &ManaSymbol) -> String {
    match symbol {
        ManaSymbol::Generic(value) => format!("{{{value}}}"),
        ManaSymbol::Kind(kind) => format!("{{{}}}", mana_letter(*kind)),
        ManaSymbol::Variable => "{X}".to_owned(),
        ManaSymbol::Snow => "{S}".to_owned(),
        ManaSymbol::Hybrid(left, right) => {
            format!("{{{}/{}}}", mana_letter(*left), mana_letter(*right))
        }
        ManaSymbol::Phyrexian(kind) => format!("{{{}/P}}", mana_letter(*kind)),
        ManaSymbol::GenericHybrid(value, kind) => {
            format!("{{{value}/{}}}", mana_letter(*kind))
        }
    }
}

#[must_use]
const fn mana_letter(kind: ManaKind) -> &'static str {
    match kind {
        ManaKind::White => "W",
        ManaKind::Blue => "U",
        ManaKind::Black => "B",
        ManaKind::Red => "R",
        ManaKind::Green => "G",
        ManaKind::Colorless => "C",
    }
}

/// Parses the bounded cardinal forms accepted by Oracle source clauses.
#[must_use]
pub fn parse_cardinal(value: &str) -> Option<u32> {
    let parsed = parse_nonnegative_cardinal(value)?;
    (1..=u32::from(MAXIMUM_BOUNDED_ITEMS))
        .contains(&parsed)
        .then_some(parsed)
}

/// Parses a nonnegative source count without imposing a choice-enumeration bound.
#[must_use]
pub fn parse_nonnegative_cardinal(value: &str) -> Option<u32> {
    match value {
        "a" => Some(1),
        "twice" => Some(2),
        _ => CARDINAL_WORDS.parse(value, DecimalSyntax::LeadingPlusAndZeros),
    }
}

pub(super) fn cardinal_word(value: i64) -> Option<&'static str> {
    CARDINAL_WORDS.word(u32::try_from(value).ok()?)
}

/// Returns the one canonical sentence for a typed spell timing restriction.
#[must_use]
pub const fn casting_restriction_text(restriction: CardCastingRestriction) -> &'static str {
    match restriction {
        CardCastingRestriction::OpponentTurnBeforeAttackers => {
            "Cast this spell only during an opponent's turn, before attackers are declared."
        }
        CardCastingRestriction::DeclareBlockersStep => {
            "Cast this spell only during the declare blockers step."
        }
        CardCastingRestriction::CombatBeforeBlockers => {
            "Cast this spell only during combat before blockers are declared."
        }
        CardCastingRestriction::CombatOnYourTurnBeforeBlockers => {
            "Cast this spell only during combat on your turn before blockers are declared."
        }
        CardCastingRestriction::BeforeCombatDamage => {
            "Cast this spell only before the combat damage step."
        }
        CardCastingRestriction::DeclareAttackersStep => {
            "Cast this spell only during your declare attackers step."
        }
        CardCastingRestriction::DeclareAttackersStepIfAttacked => {
            "Cast this spell only during the declare attackers step and only if you've been attacked this step."
        }
        CardCastingRestriction::BeforeBlockers => {
            "Cast this spell only before blockers are declared."
        }
        CardCastingRestriction::OpponentUpkeep => {
            "Cast this spell only during an opponent's upkeep."
        }
        CardCastingRestriction::NoPermanentNamedOnBattlefield => {
            "Cast this spell only if no permanents named this card are on the battlefield."
        }
        CardCastingRestriction::NoUntappedPermanentTargets => {
            "You can't choose an untapped permanent as this spell's target as you cast it."
        }
        CardCastingRestriction::ControlledSnowLand => {
            "Cast this spell only if you control a snow land."
        }
    }
}

/// Parses a spell timing sentence using the formatter's canonical vocabulary.
#[must_use]
pub fn parse_casting_restriction(value: &str) -> Option<CardCastingRestriction> {
    [
        CardCastingRestriction::OpponentTurnBeforeAttackers,
        CardCastingRestriction::DeclareBlockersStep,
        CardCastingRestriction::CombatBeforeBlockers,
        CardCastingRestriction::CombatOnYourTurnBeforeBlockers,
        CardCastingRestriction::BeforeCombatDamage,
        CardCastingRestriction::DeclareAttackersStep,
        CardCastingRestriction::DeclareAttackersStepIfAttacked,
        CardCastingRestriction::BeforeBlockers,
        CardCastingRestriction::OpponentUpkeep,
        CardCastingRestriction::ControlledSnowLand,
        CardCastingRestriction::NoUntappedPermanentTargets,
    ]
    .into_iter()
    .find(|restriction| casting_restriction_text(*restriction) == value)
}

#[must_use]
pub const fn characteristic_subtype_tag(value: &str) -> Option<i64> {
    if const_str_eq(value, "Golem") {
        Some(1)
    } else if const_str_eq(value, "Assembly-Worker") {
        Some(2)
    } else if const_str_eq(value, "Frog") {
        Some(3)
    } else if const_str_eq(value, "Fish") {
        Some(4)
    } else if const_str_eq(value, "Coward") {
        Some(5)
    } else if const_str_eq(value, "Insect") {
        Some(6)
    } else if const_str_eq(value, "Wall") {
        Some(7)
    } else if const_str_eq(value, "Citizen") {
        Some(8)
    } else if const_str_eq(value, "Treefolk") {
        Some(9)
    } else if const_str_eq(value, "Clue") {
        Some(10)
    } else if const_str_eq(value, "Monk") {
        Some(11)
    } else if const_str_eq(value, "Plant") {
        Some(12)
    } else if const_str_eq(value, "Boar") {
        Some(13)
    } else if const_str_eq(value, "Human") {
        Some(14)
    } else if const_str_eq(value, "Detective") {
        Some(15)
    } else if const_str_eq(value, "Spirit") {
        Some(16)
    } else if const_str_eq(value, "Dragon") {
        Some(17)
    } else if const_str_eq(value, "Treasure") {
        Some(18)
    } else if const_str_eq(value, "Giant") {
        Some(19)
    } else if const_str_eq(value, "Zombie") {
        Some(20)
    } else if const_str_eq(value, "Assassin") {
        Some(21)
    } else if const_str_eq(value, "Mountain") {
        Some(22)
    } else if const_str_eq(value, "Forest") {
        Some(23)
    } else if const_str_eq(value, "Plains") {
        Some(24)
    } else if const_str_eq(value, "Island") {
        Some(25)
    } else if const_str_eq(value, "Swamp") {
        Some(26)
    } else if const_str_eq(value, "Elemental") {
        Some(27)
    } else if const_str_eq(value, "Demon") {
        Some(28)
    } else if const_str_eq(value, "Angel") {
        Some(29)
    } else if const_str_eq(value, "Ooze") {
        Some(30)
    } else if const_str_eq(value, "Beast") {
        Some(31)
    } else if const_str_eq(value, "Flagbearer") {
        Some(32)
    } else if const_str_eq(value, "Symbiote") {
        Some(33)
    } else if const_str_eq(value, "Elk") {
        Some(34)
    } else {
        None
    }
}

#[must_use]
pub const fn characteristic_subtype_name(tag: i64) -> Option<&'static str> {
    match tag {
        1 => Some("Golem"),
        2 => Some("Assembly-Worker"),
        3 => Some("Frog"),
        4 => Some("Fish"),
        5 => Some("Coward"),
        6 => Some("Insect"),
        7 => Some("Wall"),
        8 => Some("Citizen"),
        9 => Some("Treefolk"),
        10 => Some("Clue"),
        11 => Some("Monk"),
        12 => Some("Plant"),
        13 => Some("Boar"),
        14 => Some("Human"),
        15 => Some("Detective"),
        16 => Some("Spirit"),
        17 => Some("Dragon"),
        18 => Some("Treasure"),
        19 => Some("Giant"),
        20 => Some("Zombie"),
        21 => Some("Assassin"),
        22 => Some("Mountain"),
        23 => Some("Forest"),
        24 => Some("Plains"),
        25 => Some("Island"),
        26 => Some("Swamp"),
        27 => Some("Elemental"),
        28 => Some("Demon"),
        29 => Some("Angel"),
        30 => Some("Ooze"),
        31 => Some("Beast"),
        32 => Some("Flagbearer"),
        33 => Some("Symbiote"),
        34 => Some("Elk"),
        _ => None,
    }
}

#[cfg(test)]
#[path = "vocabulary_elemental_tests.rs"]
mod elemental_tests;

#[cfg(test)]
pub(crate) fn assert_elemental_subtype_contract() {
    elemental_tests::assert_elemental_uses_the_next_characteristic_subtype_tag();
}
#[cfg(test)]
#[path = "characteristic_subtype_vocabulary_tests.rs"]
pub(crate) mod characteristic_subtype_vocabulary_tests;

const fn const_str_eq(left: &str, right: &str) -> bool {
    let left = left.as_bytes();
    let right = right.as_bytes();
    if left.len() != right.len() {
        return false;
    }
    let mut index = 0;
    while index < left.len() {
        if left[index] != right[index] {
            return false;
        }
        index += 1;
    }
    true
}
