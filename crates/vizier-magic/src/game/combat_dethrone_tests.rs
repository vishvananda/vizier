use super::*;
use crate::game::MagicCommand;
use crate::game::combat_partition::{observe_attackers, observe_declared_attackers};
use crate::game::test_support::{BEARS, CARDS, move_to_zone, setup_battlefield};
use crate::state::{AttackOrigin, BlockStatus, ObjectReference, ObjectRole, ZoneKind};
use vizier_core::MatchId;

const SUBJECT: &str = "00000000-0000-4000-8000-000000000105";

fn cards(text: &str) -> String {
    let source = serde_json::json!({
        "oracle_id": SUBJECT, "name": "Generic Dethrone Creature", "layout": "normal",
        "type_line": "Creature", "mana_cost": "{0}", "power": "1", "toughness": "3",
        "oracle_text": text, "keywords": ["Dethrone"]
    });
    format!("{CARDS}\n{source}")
}

fn set_life(engine: &mut MagicEngine, player: PlayerId, life: i64) {
    let root = engine.state.root_game;
    engine
        .state
        .instances
        .get_mut(root)
        .unwrap()
        .players
        .get_mut(&player)
        .unwrap()
        .life = life.into();
}

fn dethrone_observes_ties_leaders_and_each_source_instance() {
    let (mut engine, _, _, allies, _) = setup_battlefield(
        MatchId(*b"dethrone-count!!"),
        &cards("Dethrone\nDethrone"),
        &[SUBJECT, BEARS],
        &[],
    );
    for (own, opponent, count) in [(20, 20, 2), (19, 20, 2), (21, 20, 0)] {
        set_life(&mut engine, PlayerId(1), own);
        set_life(&mut engine, PlayerId(2), opponent);
        let observed =
            observe_attackers(&engine, &allies, PlayerId(2), engine.state.next_event).unwrap();
        assert_eq!(observed.len(), count);
        for trigger in observed {
            assert_eq!(trigger.source, ObjectReference::Live(allies[0]));
            assert!(trigger.captured.is_empty());
            assert!(crate::game::trigger_capture_schema::valid(
                &trigger.ability,
                engine.pack.catalog(),
                &trigger.captured
            ));
        }
    }
    set_life(&mut engine, PlayerId(1), 20);
    let root = engine.state.root_game;
    let game = engine.state.instances.get_mut(root).unwrap();
    let mut third = game.players[&PlayerId(2)].clone();
    third.id = PlayerId(3);
    third.life = 21_i64.into();
    game.players.insert(PlayerId(3), third);
    game.player_ring.push(PlayerId(3));
    assert!(
        observe_attackers(&engine, &allies, PlayerId(2), engine.state.next_event)
            .unwrap()
            .is_empty()
    );
    set_life(&mut engine, PlayerId(3), 20);
    assert_eq!(
        observe_attackers(&engine, &allies, PlayerId(2), engine.state.next_event)
            .unwrap()
            .len(),
        2
    );
    assert!(
        observe_attackers(&engine, &allies[1..], PlayerId(2), engine.state.next_event)
            .unwrap()
            .is_empty()
    );
}

fn dethrone_uses_each_declared_player_and_rejects_planeswalkers() {
    let (engine, _, _, allies, _) = setup_battlefield(
        MatchId(*b"dethrone-target!"),
        &cards("Dethrone"),
        &[SUBJECT],
        &[],
    );
    let mut assignment = AttackerAssignment {
        attacker: allies[0],
        controller: PlayerId(1),
        origin: AttackOrigin::Declared,
        declared_defender: DefenderRef::Player(PlayerId(2)),
        current_defender: Some(DefenderRef::Player(PlayerId(2))),
        defending_player: PlayerId(2),
        declared_at: engine.state.next_event,
        block_status: BlockStatus::Unblocked,
        band: None,
        blockers_seen: std::collections::BTreeSet::new(),
    };
    // Explicit assignments override the fallback defender.
    assert_eq!(
        observe_declared_attackers(
            &engine,
            &allies,
            PlayerId(99),
            engine.state.next_event,
            &[assignment.clone()]
        )
        .unwrap()
        .len(),
        1
    );
    assignment.declared_defender = DefenderRef::Planeswalker(ObjectReference::Live(allies[0]));
    assert!(
        observe_declared_attackers(
            &engine,
            &allies,
            PlayerId(2),
            engine.state.next_event,
            &[assignment]
        )
        .unwrap()
        .is_empty()
    );
}

fn dethrone_does_not_recheck_life_and_does_not_follow_a_new_incarnation() {
    for mode in 0..3 {
        let (mut engine, _, mut driver, allies, _) = setup_battlefield(
            MatchId(*b"dethrone-leave!!"),
            &cards("Dethrone"),
            &[SUBJECT],
            &[],
        );
        driver.enter_attack_declaration(&mut engine);
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::DeclareAttackers {
                attacker_defenders: Vec::new(),
                attackers: allies.clone(),
                defender: PlayerId(2),
                bands: Vec::new(),
            },
        );
        // A life change after observation cannot cancel the trigger.
        if mode == 2 {
            let role = engine.state.objects().get(allies[0]).unwrap().role.clone();
            move_to_zone(
                &mut engine,
                allies[0],
                ZoneKind::Graveyard,
                Some(PlayerId(1)),
                ObjectRole::ZoneCard,
                900,
            );
            let graveyard = engine.location(ZoneKind::Graveyard, Some(PlayerId(1)));
            let departed = engine.objects_in(graveyard)[0];
            move_to_zone(
                &mut engine,
                departed,
                ZoneKind::Battlefield,
                None,
                role,
                901,
            );
        } else if mode == 1 {
            set_life(&mut engine, PlayerId(1), 30);
        }
        if mode == 0 {
            driver.checkpoint(&engine);
        }
        driver.pass_window(&mut engine);
        let battlefield = engine.location(ZoneKind::Battlefield, None);
        let subject = engine
            .objects_in(battlefield)
            .iter()
            .copied()
            .find(|id| engine.card_definition(*id) == engine.pack.id_for_oracle(SUBJECT))
            .unwrap();
        assert_eq!(
            engine.current_characteristics(subject).unwrap().power,
            Some(if mode == 2 { 1 } else { 2 }.into())
        );
    }
}

pub(in crate::game) fn assert_contract() {
    dethrone_observes_ties_leaders_and_each_source_instance();
    dethrone_uses_each_declared_player_and_rejects_planeswalkers();
    dethrone_does_not_recheck_life_and_does_not_follow_a_new_incarnation();
}
