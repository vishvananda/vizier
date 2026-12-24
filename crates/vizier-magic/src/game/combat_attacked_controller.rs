//! Attack declarations are observed once per creature, including planeswalker defenders.
use super::EngineFault;
use crate::game::triggers::ObservedTrigger;
use crate::state::{AttackerAssignment, DefenderRef, ObjectReference, TypedValue};
use vizier_content_magic::{AbilityDefinition, TriggerControllerScope};
use vizier_core::{EventSeq, ObjectId, PlayerId};

type Declaration<'a> = (&'a [ObjectId], PlayerId, &'a [AttackerAssignment]);

pub(in crate::game) fn observe(
    address: crate::state::FlowAddress,
    ability: &AbilityDefinition,
    source: &ObjectReference,
    controller: PlayerId,
    caused_by: EventSeq,
    (attackers, default_defender, assignments): Declaration<'_>,
) -> Result<Vec<ObservedTrigger>, EngineFault> {
    let trigger = ability.trigger.as_ref().ok_or(EngineFault::TriggerPlayer)?;
    if trigger.controller_scope != TriggerControllerScope::Any {
        return Err(EngineFault::TriggerConditionProgramUnhandled);
    }
    Ok(attackers
        .iter()
        .filter(|attacker| {
            let Some(row) = assignments.iter().find(|row| row.attacker == **attacker) else {
                return default_defender == controller;
            };
            match row.declared_defender {
                DefenderRef::Player(_) | DefenderRef::Planeswalker(_) => {
                    row.defending_player == controller
                }
                // An attacker of a battle attacks neither a player nor a
                // planeswalker (rule 508.1b).
                DefenderRef::Battle(_) => false,
            }
        })
        .map(|attacker| ObservedTrigger {
            address,
            ability: ability.clone(),
            source: source.clone(),
            controller,
            caused_by,
            captured: vec![TypedValue::Object(ObjectReference::Live(*attacker))],
        })
        .collect())
}

#[cfg(test)]
pub(in crate::game) mod tests {
    use super::*;
    use crate::game::test_support::{BEARS, CARDS, setup_battlefield};
    use vizier_core::MatchId;

    pub(in crate::game) fn attacks_capture_each_creature_only_for_the_defending_controller() {
        const OBSERVER: &str = "00000000-0000-4000-8000-000000001b93";
        let source = serde_json::json!({
            "oracle_id": OBSERVER, "name": "Generic Attack Observer", "layout": "normal",
            "type_line": "Enchantment", "mana_cost": "{0}",
            "oracle_text": "Whenever a creature attacks you or a planeswalker you control, that creature's controller loses 2 life.",
        });
        let (mut engine, _, mut driver, allies, opponents) = setup_battlefield(
            MatchId(*b"attack-observer!"),
            &format!("{CARDS}\n{source}"),
            &[OBSERVER, BEARS, BEARS],
            &[OBSERVER],
        );
        let attackers = &allies[1..];
        let observed = super::super::observe_attackers(
            &engine,
            attackers,
            PlayerId(2),
            engine.state.next_event,
        )
        .unwrap();
        assert_eq!(observed.len(), 2);
        for (trigger, attacker) in observed.iter().zip(attackers) {
            assert_eq!(trigger.source, ObjectReference::Live(opponents[0]));
            assert_eq!(trigger.controller, PlayerId(2));
            assert_eq!(
                trigger.captured,
                [TypedValue::Object(ObjectReference::Live(*attacker))]
            );
            assert!(crate::game::trigger_capture_schema::valid(
                &trigger.ability,
                engine.pack.catalog(),
                &trigger.captured
            ));
        }
        assert!(
            super::super::observe_attackers(&engine, &[], PlayerId(2), engine.state.next_event)
                .unwrap()
                .is_empty()
        );
        let assignment = |attacker, declared_defender: DefenderRef| AttackerAssignment {
            attacker,
            controller: PlayerId(1),
            origin: crate::state::AttackOrigin::Declared,
            current_defender: Some(declared_defender.clone()),
            declared_defender,
            defending_player: PlayerId(2),
            declared_at: engine.state.next_event,
            block_status: crate::state::BlockStatus::Unblocked,
            band: None,
            blockers_seen: std::collections::BTreeSet::new(),
        };
        let battle = DefenderRef::Battle(ObjectReference::Live(opponents[0]));
        let planeswalker = DefenderRef::Planeswalker(ObjectReference::Live(opponents[0]));
        for (defender, triggers) in [(battle, 0), (planeswalker, 1)] {
            let observed = super::super::observe_declared_attackers(
                &engine,
                &attackers[..1],
                PlayerId(2),
                engine.state.next_event,
                &[assignment(attackers[0], defender)],
            )
            .unwrap();
            assert_eq!(observed.len(), triggers);
        }
        driver.enter_attack_declaration(&mut engine);
        driver.commit(
            &mut engine,
            PlayerId(1),
            crate::game::MagicCommand::DeclareAttackers {
                attackers: attackers.to_vec(),
                attacker_defenders: Vec::new(),
                defender: PlayerId(2),
                bands: Vec::new(),
            },
        );
        let pending = engine.pending_trigger_order_decision().unwrap();
        let command = pending.choose(pending.candidates.clone()).unwrap();
        driver.commit(&mut engine, PlayerId(2), command);
        driver.pass_window(&mut engine);
        driver.pass_window(&mut engine);
        assert_eq!(engine.project(PlayerId(1)).players[0].life, 16);
    }
}
