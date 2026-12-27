//! The sets, conditions and values that this family of owners lowers.

use crate::CardSource;

fn printed(type_line: &str, text: &str) -> CardSource {
    let mut source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000005701",
        "name": "Node Probe",
        "layout": "normal",
        "mana_cost": "{2}{B}",
        "type_line": type_line,
        "oracle_text": text,
    }))
    .expect("card source");
    if type_line.contains("Creature") {
        source.power = Some("1".into());
        source.toughness = Some("1".into());
    }
    source
}

fn refused(source: &CardSource) -> bool {
    let audits = crate::OracleGrammarCompiler::shared()
        .expect("grammar")
        .audit_nodes(source)
        .expect("audit");
    audits.iter().any(|audit| !audit.refusals.is_empty())
}

#[test]
fn attachments_of_a_target_or_of_the_creature_that_died_are_read() {
    for source in [
        printed(
            "Instant",
            "Destroy target nonblack creature. It can't be regenerated. \
             You gain control of all Equipment that were attached to it.",
        ),
        printed(
            "Creature — Spirit",
            "Whenever an enchanted creature dies, draw a card for each Aura you \
             controlled that was attached to it.",
        ),
    ] {
        assert!(!refused(&source), "{:?}", source.oracle_text);
    }
    // A departed attachment keeps no tapped state to test.
    let tapped = printed(
        "Instant",
        "Destroy target nonblack creature. It can't be regenerated. \
         You gain control of all tapped Equipment that were attached to it.",
    );
    assert!(refused(&tapped), "{:?}", tapped.oracle_text);
}

#[test]
fn an_aura_on_any_permanent_has_a_host_at_the_second_check() {
    let source = printed(
        "Enchantment — Aura",
        "Enchant artifact or creature\nWhen this Aura enters, if enchanted permanent is a \
         creature with the greatest power among creatures on the battlefield, draw a card.\n\
         As long as enchanted permanent is a creature, it gets +2/+1.",
    );
    assert!(!refused(&source), "{:?}", source.oracle_text);
}

#[test]
fn a_return_of_up_to_one_asks_whether_it_happened() {
    let source = printed(
        "Creature — Faerie Rogue",
        "Flying\nWhen this creature enters, return up to one target non-Faerie, nonland \
         permanent you control to its owner's hand. If a permanent was returned this way, \
         put a +1/+1 counter on this creature.",
    );
    assert!(!refused(&source), "{:?}", source.oracle_text);
}

#[test]
fn a_nonland_or_creature_card_discarded_this_way_has_defined_characteristics() {
    for source in [
        printed(
            "Sorcery",
            "Each player discards a card. Then each player who didn't discard a creature \
             card this way loses 4 life.",
        ),
        printed(
            "Creature — Elder Giant",
            "Whenever this creature enters or attacks, each opponent discards a card, then \
             each opponent who didn't discard a nonland card this way loses 3 life.",
        ),
    ] {
        assert!(!refused(&source), "{:?}", source.oracle_text);
    }
}

#[test]
fn the_granted_ability_reads_the_counters_of_the_aura_that_granted_it() {
    let source = printed(
        "Enchantment — Aura",
        "Enchant creature\nThis Aura enters with four task counters on it.\nEnchanted \
         creature can't attack or block. It loses all abilities and has \"{T}: Remove a task \
         counter from this Aura. Then if it has no task counters on it, destroy this Aura.\"",
    );
    assert!(!refused(&source), "{:?}", source.oracle_text);
}
