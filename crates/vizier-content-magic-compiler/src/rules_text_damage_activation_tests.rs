use super::source_damage::assert_artifact_text;

pub(super) fn damage_and_activation_contracts_survive_codec_and_text_round_trips() {
    for (index, (kind, cost, text)) in [
        ("Creature — Human Wizard", "{G}", "{X}, {T}: Untap X target lands."),
        ("Instant", "{6}{R}", "Generic Source deals 6 damage divided as you choose among any number of target creatures."),
        ("Instant", "{6}{R}{R}", "Generic Source deals 5 damage divided as you choose among any number of targets."),
        ("Instant", "{2}{R}", "Generic Source deals 4 damage to any target and 2 damage to you."),
        ("Kindred Instant — Goblin", "{R}", "Generic Source deals 2 damage to any target."),
        ("Sorcery", "{1}{R}{R}", "Generic Source deals 3 damage to any target.\n{2}{R}{R}{R}: Return this card from your graveyard to your hand. Activate only during your upkeep."),
        ("Instant", "{W}", "Generic Source deals 1 damage to each attacking creature."),
        ("Instant", "{X}{R}", "Generic Source deals X damage divided as you choose among any number of targets."),
    ].into_iter().enumerate() {
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012}", 990 + index),
            "name": "Generic Source", "layout": "normal", "mana_cost": cost,
            "type_line": kind, "oracle_text": text,
            "power": if kind.starts_with("Creature") { Some("1") } else { None },
            "toughness": if kind.starts_with("Creature") { Some("2") } else { None },
        }).to_string();
        assert_artifact_text(&source, text);
    }
}
