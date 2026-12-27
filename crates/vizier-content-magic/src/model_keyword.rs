#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GrantedKeyword {
    Banding,
    Changeling,
    Deathtouch,
    DoubleStrike,
    Fear,
    Flanking,
    Flying,
    Forestwalk,
    FirstStrike,
    Horsemanship,
    Indestructible,
    Infect,
    Intimidate,
    Islandwalk,
    Lifelink,
    Mountainwalk,
    /// Landwalk of Plains (rule 702.14).
    Plainswalk,
    Phasing,
    Reach,
    Shadow,
    Skulk,
    Swampwalk,
    Trample,
    Vigilance,
    Wither,
    Defender,
    Haste,
    Hexproof,
    HexproofFrom(super::HexproofFromQuality),
    /// "Hexproof from" a quality that no color names (rule 702.11d). The
    /// keyword marks the object, so that losing hexproof loses it too (rule
    /// 702.11e); the quality is the predicate of the object's targeting rule.
    HexproofFromDescribed,
    /// Marker for removing every landwalk ability in layer 6 (rule 702.14).
    Landwalk,
    Menace,
    Shroud,
    BandsWithOther,
    BandsWithOtherLegendary,
    /// Read by predicates and by the timing of a cast (rule 702.8), printed
    /// or granted.
    Flash,
    /// Rule 702.89, which a static ability can give an Aura.
    UmbraArmor,
}

impl GrantedKeyword {
    /// Counters that grant their named keyword in the ability layer (CR 122.1b).
    pub const COUNTERS: &'static [(crate::CounterKind, Self)] = &[
        (crate::CounterKind::DoubleStrike, Self::DoubleStrike),
        (crate::CounterKind::Lifelink, Self::Lifelink),
        (crate::CounterKind::Reach, Self::Reach),
        (crate::CounterKind::Trample, Self::Trample),
        (crate::CounterKind::Flying, Self::Flying),
        (crate::CounterKind::FirstStrike, Self::FirstStrike),
        (crate::CounterKind::Deathtouch, Self::Deathtouch),
        (crate::CounterKind::Hexproof, Self::Hexproof),
        (crate::CounterKind::Menace, Self::Menace),
        (crate::CounterKind::Vigilance, Self::Vigilance),
        (crate::CounterKind::Indestructible, Self::Indestructible),
        (crate::CounterKind::Shadow, Self::Shadow),
        (crate::CounterKind::Haste, Self::Haste),
    ];

    /// The keyword granted by this counter under rule 122.1b.
    #[must_use]
    pub fn from_counter(counter: crate::CounterKind) -> Option<Self> {
        Self::COUNTERS
            .iter()
            .find_map(|(kind, keyword)| (*kind == counter).then_some(*keyword))
    }

    #[must_use]
    pub const fn oracle_name(self) -> &'static str {
        match self {
            Self::Banding => "Banding",
            Self::Changeling => "Changeling",
            Self::Deathtouch => "Deathtouch",
            Self::DoubleStrike => "Double strike",
            Self::Fear => "Fear",
            Self::Flash => "Flash",
            Self::UmbraArmor => "Umbra armor",
            Self::Flanking => "Flanking",
            Self::Flying => "Flying",
            Self::Forestwalk => "Forestwalk",
            Self::FirstStrike => "First strike",
            Self::Horsemanship => "Horsemanship",
            Self::Indestructible => "Indestructible",
            Self::Infect => "Infect",
            Self::Intimidate => "Intimidate",
            Self::Islandwalk => "Islandwalk",
            Self::Lifelink => "Lifelink",
            Self::Mountainwalk => "Mountainwalk",
            Self::Plainswalk => "Plainswalk",
            Self::Phasing => "Phasing",
            Self::Reach => "Reach",
            Self::Shadow => "Shadow",
            Self::Skulk => "Skulk",
            Self::Swampwalk => "Swampwalk",
            Self::Trample => "Trample",
            Self::Vigilance => "Vigilance",
            Self::Wither => "Wither",
            Self::Defender => "Defender",
            Self::Haste => "Haste",
            Self::Hexproof => "Hexproof",
            Self::HexproofFrom(quality) => quality.oracle_name(),
            Self::HexproofFromDescribed => "Hexproof from a quality",
            Self::Landwalk => "Landwalk",
            Self::Menace => "Menace",
            Self::Shroud => "Shroud",
            Self::BandsWithOther => "Bands with Other",
            Self::BandsWithOtherLegendary => "Bands with Other Legendary Creatures",
        }
    }

    #[must_use]
    pub const fn runtime_tag(self) -> i64 {
        match self {
            Self::Banding => 6,
            Self::Changeling => 23,
            Self::Deathtouch => 18,
            Self::DoubleStrike => 21,
            Self::Fear => 7,
            Self::Flash => 38,
            Self::UmbraArmor => 44,
            Self::Flanking => 27,
            Self::Flying => 1,
            Self::Forestwalk => 12,
            Self::Horsemanship => 26,
            Self::Indestructible => 8,
            Self::Infect => 24,
            Self::Intimidate => 30,
            Self::Islandwalk => 2,
            Self::Lifelink => 19,
            Self::Mountainwalk => 3,
            Self::Plainswalk => 39,
            Self::Phasing => 28,
            Self::FirstStrike => 4,
            Self::Reach => 5,
            Self::Shadow => 25,
            Self::Skulk => 31,
            Self::Swampwalk => 9,
            Self::Trample => 10,
            Self::Vigilance => 16,
            Self::Wither => 29,
            Self::Defender => 11,
            Self::Haste => 13,
            Self::Hexproof => 22,
            Self::HexproofFrom(quality) => quality.runtime_tag(),
            Self::HexproofFromDescribed => 42,
            Self::Landwalk => 43,
            Self::Menace => 14,
            Self::Shroud => 15,
            Self::BandsWithOther => 17,
            Self::BandsWithOtherLegendary => 20,
        }
    }

    /// The largest runtime tag.
    pub const LAST_TAG: i64 = 39;

    #[must_use]
    pub const fn from_runtime_tag(tag: i64) -> Option<Self> {
        match tag {
            1 => Some(Self::Flying),
            12 => Some(Self::Forestwalk),
            2 => Some(Self::Islandwalk),
            19 => Some(Self::Lifelink),
            3 => Some(Self::Mountainwalk),
            39 => Some(Self::Plainswalk),
            4 => Some(Self::FirstStrike),
            5 => Some(Self::Reach),
            6 => Some(Self::Banding),
            23 => Some(Self::Changeling),
            25 => Some(Self::Shadow),
            28 => Some(Self::Phasing),
            29 => Some(Self::Wither),
            30 => Some(Self::Intimidate),
            31 => Some(Self::Skulk),
            18 => Some(Self::Deathtouch),
            21 => Some(Self::DoubleStrike),
            7 => Some(Self::Fear),
            8 => Some(Self::Indestructible),
            24 => Some(Self::Infect),
            27 => Some(Self::Flanking),
            26 => Some(Self::Horsemanship),
            9 => Some(Self::Swampwalk),
            10 => Some(Self::Trample),
            16 => Some(Self::Vigilance),
            11 => Some(Self::Defender),
            13 => Some(Self::Haste),
            22 => Some(Self::Hexproof),
            14 => Some(Self::Menace),
            15 => Some(Self::Shroud),
            17 => Some(Self::BandsWithOther),
            20 => Some(Self::BandsWithOtherLegendary),
            32 => Some(Self::HexproofFrom(super::HexproofFromQuality::White)),
            33 => Some(Self::HexproofFrom(super::HexproofFromQuality::Blue)),
            34 => Some(Self::HexproofFrom(super::HexproofFromQuality::Black)),
            35 => Some(Self::HexproofFrom(super::HexproofFromQuality::Red)),
            36 => Some(Self::HexproofFrom(super::HexproofFromQuality::Green)),
            37 => Some(Self::HexproofFrom(super::HexproofFromQuality::Monocolored)),
            38 => Some(Self::Flash),
            42 => Some(Self::HexproofFromDescribed),
            43 => Some(Self::Landwalk),
            44 => Some(Self::UmbraArmor),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::GrantedKeyword;

    #[test]
    fn combat_keyword_tags_keep_shadow_and_new_mechanics_distinct() {
        for (keyword, tag) in [
            (GrantedKeyword::Shadow, 25),
            (GrantedKeyword::Horsemanship, 26),
            (GrantedKeyword::Flanking, 27),
            (GrantedKeyword::Phasing, 28),
            (GrantedKeyword::Wither, 29),
        ] {
            assert_eq!(keyword.runtime_tag(), tag);
            assert_eq!(GrantedKeyword::from_runtime_tag(tag), Some(keyword));
        }
        assert_eq!(GrantedKeyword::from_runtime_tag(40), None);
        for (event, tag) in [
            (crate::TriggerEventKind::ClassLevel(0), 19),
            (crate::TriggerEventKind::DrawCard, 20),
            (crate::TriggerEventKind::EnlistedAsAttacker, 31),
            (crate::TriggerEventKind::ExertedAsAttacker, 21),
            (crate::TriggerEventKind::CreatureBlocks, 22),
        ] {
            assert_eq!(event.tag(), tag);
        }
        assert_eq!(vizier_rules::ActionKind::AdvanceClassLevel.tag(), 154);
        assert_eq!(vizier_rules::ActionKind::Ascend.tag(), 166);
        assert_eq!(
            vizier_rules::ActionKind::from_tag(166),
            Some(vizier_rules::ActionKind::Ascend)
        );
    }
}
