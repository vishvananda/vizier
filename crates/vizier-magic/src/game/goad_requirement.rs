//! The two attack requirements created by goad (CR 701.15).

#[cfg(test)]
use super::MagicEngine;
pub(super) use crate::state::GOAD_REQUIREMENT as GOAD;
#[cfg(test)]
use crate::state::{EffectKind, ObjectReference, RuleQueryEffect, RuleQueryKind, TypedValue};
#[cfg(test)]
use std::collections::BTreeSet;
#[cfg(test)]
use vizier_core::{ObjectId, PlayerId};

#[cfg(test)]
pub(super) fn satisfied(
    engine: &MagicEngine,
    player: PlayerId,
    defender: PlayerId,
    attackers: &BTreeSet<ObjectId>,
) -> bool {
    super::attack_requirement::satisfied(engine, player, defender, attackers)
}

#[cfg(test)]
fn defender_satisfies(goaders: &[PlayerId], defender: PlayerId, candidates: &[PlayerId]) -> bool {
    let goaders = goaders.iter().copied().collect::<BTreeSet<_>>();
    let satisfied = goaders.iter().filter(|goader| **goader != defender).count();
    let maximum = candidates
        .iter()
        .map(|candidate| goaders.iter().filter(|goader| *goader != candidate).count())
        .max()
        .unwrap_or(0);
    satisfied == maximum
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn repeated_goad_from_one_player_does_not_add_a_requirement() {
        let first = PlayerId(1);
        let second = PlayerId(2);
        assert!(defender_satisfies(
            &[first, first, second],
            first,
            &[first, second]
        ));
        assert!(defender_satisfies(
            &[first, first, second],
            second,
            &[first, second]
        ));
    }

    #[test]
    fn goad_instances_expire_and_do_not_follow_zone_successors() {
        use crate::game::test_support::{BEARS, CARDS, setup_battlefield};
        use crate::state::{
            Duration, EffectState, MagicEventKind, ObjectRole, RegionPlacement, RulesSource,
            ZoneChangeRequest, ZoneKind,
        };
        use vizier_core::MatchId;
        crate::game::detain::tests::detain_restricts_only_its_object_and_expires_at_detainers_next_turn();
        crate::game::detain::tests::detain_survives_source_departure_and_control_change_but_not_zone_successors();
        let (mut engine, _, mut driver, objects, _) = setup_battlefield(
            MatchId(*b"goad-lifecycle01"),
            CARDS,
            &[BEARS, BEARS],
            &[BEARS],
        );
        let player = PlayerId(1);
        let goader = PlayerId(2);
        driver.enter_attack_declaration(&mut engine);
        let game = engine.state.root_game;
        let flow = engine.active_flow_id();
        let turn = engine.active_flow().turn.turn;
        let created_at = engine.state.next_timestamp;
        for object in &objects {
            engine
                .state
                .effects_mut()
                .insert_with(|id| EffectState {
                    id,
                    game,
                    flow: Some(flow),
                    source: RulesSource::Rule(GOAD),
                    controller: Some(goader),
                    created_at,
                    duration: Duration::UntilNextTurn {
                        game,
                        flow,
                        player: goader,
                        created_during: turn,
                    },
                    program: crate::game::query::CORE_SPELL_PROGRAM,
                    kind: EffectKind::Query(RuleQueryEffect {
                        kind: RuleQueryKind::Requirement,
                        query: GOAD,
                        predicate: None,
                        priority: 0,
                    }),
                    captured: vec![TypedValue::Object(ObjectReference::Live(*object))],
                })
                .unwrap();
        }
        assert!(!satisfied(&engine, player, goader, &BTreeSet::new()));
        assert!(!satisfied(
            &engine,
            player,
            goader,
            &BTreeSet::from([objects[0]])
        ));
        assert!(satisfied(
            &engine,
            player,
            goader,
            &objects.iter().copied().collect()
        ));
        let original_role = engine.state.objects().get(objects[0]).unwrap().role.clone();
        let hand = engine.location(ZoneKind::Hand, Some(player));
        let batch = engine
            .zone_batch(&[ZoneChangeRequest::move_to(
                objects[0],
                game,
                hand,
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )])
            .unwrap();
        let successor = batch.transitions[0].successors[0].object.id;
        let outcome = engine.commit(
            driver.meta(&engine, player),
            RulesSource::Rule(GOAD),
            vec![MagicEventKind::ZoneChanged(batch)],
        );
        assert!(matches!(outcome, crate::game::MagicOutcome::Committed(_)));
        driver.next_command += 1;
        assert_ne!(successor, objects[0]);
        assert!(satisfied(
            &engine,
            player,
            goader,
            &BTreeSet::from([objects[1]])
        ));
        let battlefield = engine.location(ZoneKind::Battlefield, None);
        let batch = engine
            .zone_batch(&[ZoneChangeRequest::move_to(
                successor,
                game,
                battlefield,
                RegionPlacement::Top,
                original_role,
            )])
            .unwrap();
        let returned = batch.transitions[0].successors[0].object.id;
        let outcome = engine.commit(
            driver.meta(&engine, player),
            RulesSource::Rule(GOAD),
            vec![MagicEventKind::ZoneChanged(batch)],
        );
        assert!(matches!(outcome, crate::game::MagicOutcome::Committed(_)));
        driver.next_command += 1;
        assert_ne!(returned, objects[0]);
        assert!(engine.can_attack(returned, player));
        assert!(satisfied(
            &engine,
            player,
            goader,
            &BTreeSet::from([objects[1]])
        ));
        driver.commit(
            &mut engine,
            player,
            crate::game::MagicCommand::DeclareAttackers {
                attacker_defenders: Vec::new(),
                attackers: vec![objects[1]],
                defender: goader,
                bands: Vec::new(),
            },
        );
        driver.finish_turn(&mut engine);
        driver.enter_main(&mut engine);
        assert_eq!(
            engine.active_flow().turn.player,
            crate::state::TurnPlayer::Active(goader)
        );
        assert!(satisfied(&engine, player, goader, &BTreeSet::new()));
    }

    pub(crate) fn defender_choice_maximizes_simultaneous_goads() {
        let first = PlayerId(1);
        let second = PlayerId(2);
        let third = PlayerId(3);
        assert!(defender_satisfies(&[first], second, &[first, second]));
        assert!(!defender_satisfies(&[first], first, &[first, second]));
        assert!(defender_satisfies(
            &[first, second],
            third,
            &[first, second, third]
        ));
        assert!(!defender_satisfies(
            &[first, second],
            first,
            &[first, second, third]
        ));
        assert!(defender_satisfies(
            &[first, second],
            first,
            &[first, second]
        ));
        assert!(defender_satisfies(
            &[first, second],
            second,
            &[first, second]
        ));
    }
}
