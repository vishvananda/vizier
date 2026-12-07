use super::test_support::{BEARS, CARDS, move_to_zone, setup_battlefield};
use super::*;
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::{MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000e121";
const LORD: &str = "00000000-0000-4000-8000-00000000e122";
fn cards() -> String {
    let source = serde_json::json!({"oracle_id": SUBJECT, "name": "Generic Melee Attacker", "layout":"normal",
        "type_line":"Creature", "power":"2", "toughness":"3", "mana_cost":"{0}", "oracle_text":"Melee"});
    let lord = serde_json::json!({"oracle_id": LORD, "name": "Generic Melee Lord", "layout":"normal",
        "type_line":"Creature", "power":"4", "toughness":"4", "mana_cost":"{0}",
        "oracle_text":"Melee\nOther creatures you control have melee."});
    format!("{CARDS}\n{source}\n{lord}")
}

pub(crate) fn melee_uses_declared_player_history_after_an_attacker_leaves() {
    use super::evaluator::RuntimeQueries;
    let (mut engine, _, mut driver, allies, _) = setup_battlefield(
        MatchId(*b"melee-history!!!"),
        &cards(),
        &[SUBJECT, BEARS],
        &[],
    );
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attackers: allies.clone(),
            defender: PlayerId(2),
            attacker_defenders: Vec::new(),
            bands: Vec::new(),
        },
    );
    assert_eq!(
        engine
            .rules_query()
            .player_opponents_attacked_this_combat(PlayerId(1)),
        Some(1)
    );
    move_to_zone(
        &mut engine,
        allies[1],
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        900,
    );
    assert_eq!(
        engine
            .rules_query()
            .player_opponents_attacked_this_combat(PlayerId(1)),
        Some(1)
    );
    assert_eq!(
        engine
            .rules_query()
            .player_opponents_attacked_this_combat(PlayerId(2)),
        Some(0)
    );
    driver.pass_window(&mut engine);
    let stats = engine.current_characteristics(allies[0]).unwrap();
    assert_eq!(stats.power, Some(3.into()));
    assert_eq!(stats.toughness, Some(4.into()));
}

pub(crate) fn melee_grants_preserve_instances_and_exclude_the_source_and_opponents() {
    let (engine, _, _, allies, enemies) = setup_battlefield(
        MatchId(*b"melee-instances!"),
        &cards(),
        &[SUBJECT, LORD],
        &[SUBJECT],
    );
    let observed = super::combat_partition::observe_attackers(
        &engine,
        &allies,
        PlayerId(2),
        engine.state.next_event,
    )
    .unwrap();
    assert_eq!(observed.len(), 3);
    assert_eq!(
        observed
            .iter()
            .filter(|trigger| trigger.source == crate::state::ObjectReference::Live(allies[0]))
            .count(),
        2
    );
    assert_eq!(
        observed
            .iter()
            .filter(|trigger| trigger.source == crate::state::ObjectReference::Live(allies[1]))
            .count(),
        1
    );
    let enemy = super::combat_partition::observe_attackers(
        &engine,
        &enemies,
        PlayerId(1),
        engine.state.next_event,
    )
    .unwrap();
    assert_eq!(enemy.len(), 1);
}
