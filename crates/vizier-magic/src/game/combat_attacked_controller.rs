//! Attack declarations are observed once per creature, including planeswalker defenders.
use super::{EngineFault, MagicEngine};
use crate::game::triggers::ObservedTrigger;
use crate::state::{AttackerAssignment, ObjectReference, TypedValue};
use vizier_content_magic::{AbilityDefinition, TriggerControllerScope};
use vizier_core::{EventSeq, ObjectId, PlayerId};

type Declaration<'a> = (&'a [ObjectId], PlayerId, &'a [AttackerAssignment]);

pub(super) fn observe(
    engine: &MagicEngine,
    ability: &AbilityDefinition,
    source: ObjectId,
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
            assignments
                .iter()
                .find(|row| row.attacker == **attacker)
                .map_or(default_defender, |row| row.defending_player)
                == controller
        })
        .map(|attacker| ObservedTrigger {
            address: engine.state.active_flow_address(),
            ability: ability.clone(),
            source: ObjectReference::Live(source),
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
