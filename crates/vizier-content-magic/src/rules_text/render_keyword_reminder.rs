use super::super::vocabulary;
use super::RulesTextRenderer;

impl RulesTextRenderer<'_> {
    pub(super) fn keyword_reminder(&self, id: crate::KeywordAbilityId) -> Option<&'static str> {
        let name = self
            .catalog
            .registries
            .keywords
            .get(id)?
            .external_id
            .as_str();
        match name {
            "Aftermath" => Some("Cast this spell only from your graveyard. Then exile it."),
            "Bargain" => {
                Some("You may sacrifice an artifact, enchantment, or token as you cast this spell.")
            }
            "Banding" => Some(vocabulary::BANDING_REMINDER),
            "Changeling" => Some("This card is every creature type."),
            "Daybound" => Some(
                "If a player casts no spells during their own turn, it becomes night next turn.",
            ),
            "Nightbound" => Some(
                "If a player casts at least two spells during their own turn, it becomes day next turn.",
            ),
            "Defender" => Some("This creature can't attack."),
            "Deathtouch" => {
                Some("Any amount of damage this deals to a creature is enough to destroy it.")
            }
            "Fear" => Some(
                "This creature can't be blocked except by artifact creatures and/or black creatures.",
            ),
            "First strike" => {
                Some("This creature deals combat damage before creatures without first strike.")
            }
            "Flash" => Some("You may cast this spell any time you could cast an instant."),
            "Flying" => {
                Some("This creature can't be blocked except by creatures with flying or reach.")
            }
            "Fuse" => Some("You may cast one or both halves of this card from your hand."),
            "Haste" => {
                Some("This creature can attack and {T} as soon as it comes under your control.")
            }
            "Hexproof" => Some(
                "This creature can't be the target of spells or abilities your opponents control.",
            ),
            "Hexproof from black" => Some(
                "This creature can't be the target of black spells or abilities your opponents control.",
            ),
            "Hexproof from blue" => Some(
                "This creature can't be the target of blue spells or abilities your opponents control.",
            ),
            "Hexproof from green" => Some(
                "This creature can't be the target of green spells or abilities your opponents control.",
            ),
            "Hexproof from monocolored" => Some(
                "This creature can't be the target of monocolored spells or abilities your opponents control.",
            ),
            "Hexproof from red" => Some(
                "This creature can't be the target of red spells or abilities your opponents control.",
            ),
            "Hexproof from white" => Some(
                "This creature can't be the target of white spells or abilities your opponents control.",
            ),
            "Horsemanship" => {
                Some("This creature can't be blocked except by creatures with horsemanship.")
            }
            "Infect" => Some(
                "This creature deals damage to creatures in the form of -1/-1 counters and to players in the form of poison counters.",
            ),
            "Intimidate" => Some(
                "This creature can't be blocked except by artifact creatures and/or creatures that share a color with it.",
            ),
            "Jump-start" => Some(
                "You may cast this card from your graveyard by discarding a card in addition to paying its other costs. Then exile this card.",
            ),
            "Reach" => Some("This creature can block creatures with flying."),
            "Phasing" => Some(vocabulary::PHASING_REMINDER),
            "Retrace" => Some(
                "You may cast this card from your graveyard by discarding a land card in addition to paying its other costs.",
            ),
            "Shadow" => {
                Some("This creature can block or be blocked by only creatures with shadow.")
            }
            "Skulk" => Some("This creature can't be blocked by creatures with greater power."),
            "Shroud" => Some("This creature can't be the target of spells or abilities."),
            "Trample" => Some(
                "This creature can deal excess combat damage to the player or planeswalker it's attacking.",
            ),
            "Vigilance" => Some("Attacking doesn't cause this creature to tap."),
            value if value.ends_with("walk") => Some(
                "This creature can't be blocked as long as defending player controls a land of the named type.",
            ),
            _ => None,
        }
    }
}
