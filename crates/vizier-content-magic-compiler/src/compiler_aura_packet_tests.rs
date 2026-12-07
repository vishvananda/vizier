//! Full Oracle compilation, codec, and rules-text proof of attachment compositions.
pub(crate) fn aura_oracle_contracts_roundtrip_and_render() {
    for (name, mana_cost, text) in [
        (
            "Land Animation Aura",
            "{3}{G}",
            "Enchant land you control\nEnchanted land is a 4/5 green Spirit creature with vigilance and haste. It's still a land.\nIf enchanted land would be destroyed, instead sacrifice this Aura and that land gains indestructible until end of turn.",
        ),
        (
            "Upkeep Payment Aura",
            "{U}",
            "Enchant green or white creature\nEnchanted creature has \"At the beginning of your upkeep, sacrifice this creature unless you discard a card.\"",
        ),
        (
            "Player Truce Aura",
            "{1}{W}",
            "Enchant opponent\nAt the beginning of enchanted opponent's end step, you and that player each draw a card.\nWhen you attack enchanted opponent or a planeswalker they control or when they attack you or a planeswalker you control, sacrifice this Aura.",
        ),
        (
            "Player Rivalry Aura",
            "{1}{U}{B}",
            "Enchant opponent\nWhenever you attack enchanted player, that player loses 2 life. You draw a card and gain 2 life.\nWhenever a player attacks you, you may attach this Aura to that player.",
        ),
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f731",
            "name": name, "layout": "normal", "mana_cost": mana_cost,
            "type_line": "Enchantment — Aura", "keywords": ["Enchant"], "oracle_text": text,
        })
        .to_string();
        let rules = crate::default_ruleset().unwrap();
        let compiled = crate::compile_json_line(&source, &rules)
            .unwrap_or_else(|failure| panic!("{name}: {:#?}", failure.diagnostics));
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&artifact).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), artifact);
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{name}: {:?}", report.errors);
        assert_eq!(report.plain_text(&pack.catalog).unwrap(), text, "{name}");
    }
}

pub(crate) fn assert_packet_contract() {
    crate::compiler_aura_characteristics::assert_aura_packet_contract();
    crate::compiler_triggers::upkeep_discard::assert_packet_contract();
    crate::compiler_triggers::attached_player_combat::assert_packet_contract();
    crate::compiler_granted_ability::attached::tests::parses_upkeep_discard_trigger_granted_to_enchanted_creature();
    aura_oracle_contracts_roundtrip_and_render();
}

use crate::*;

fn round_trip(text: &str) {
    for (index, name) in ["Generic Attached Subject", "Another Attached Subject"]
        .into_iter()
        .enumerate()
    {
        let source = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-{:012}", 92001 + index),
            "name": name,
            "layout": "normal",
            "mana_cost": "{U}",
            "type_line": "Enchantment — Aura",
            "oracle_text": text,
        })
        .to_string();
        let card = compile_json_line(&source, &default_ruleset().unwrap())
            .unwrap_or_else(|error| panic!("{text}: {error:#?}"));
        let evidence = draft_evidence(&[card]).unwrap();
        let artifact = compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = load_cardpack(&artifact).unwrap();
        assert_eq!(encode_cardpack(&loaded).unwrap(), artifact);
        let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{text}: {:?}", report.errors);
        let rendered = report.plain_text(&loaded.catalog).unwrap();
        assert_eq!(rendered, text);
    }
}

pub(crate) fn land_animation_and_death_return_round_trip() {
    round_trip(
        "Enchant land\nEnchanted land is a 2/2 blue Elemental creature with flying. It's still a land.\nWhen enchanted land dies, return that card to its owner's hand.",
    );
}

pub(crate) fn mandatory_upkeep_sacrifice_and_creature_types_round_trip() {
    round_trip(
        "Enchant creature\nAt the beginning of your upkeep, sacrifice a creature.\nEnchanted creature gets +3/+3 and has trample.\nEnchanted creature is a Demon Spirit.",
    );
}

pub(crate) fn casting_target_restriction_keeps_unrestricted_enchant_round_trip() {
    round_trip(
        "Enchant permanent\nYou can't choose an untapped permanent as this spell's target as you cast it.\nYou control enchanted permanent.",
    );
}

pub(crate) fn conditional_entry_untap_and_control_round_trip() {
    round_trip(
        "Enchant permanent\nWhen this Aura enters, if enchanted permanent is tapped, untap it.\nYou control enchanted permanent.",
    );
}
