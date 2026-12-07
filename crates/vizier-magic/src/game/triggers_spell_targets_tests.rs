use crate::game::test_support::{
    Driver, engine_with_card_source_and_opening, move_to_zone, object_in,
};
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::{MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000ab21";
const SPELL: &str = "00000000-0000-4000-8000-00000000ab22";
const PROP: &str = "00000000-0000-4000-8000-00000000ab23";

pub(in crate::game::triggers) fn cast_target_qualification_observes_types_and_controller_once() {
    for (spell_type, target_type, caster, triggers) in [
        ("Instant", "Creature", PlayerId(1), true),
        ("Sorcery", "Creature", PlayerId(1), true),
        ("Instant", "Artifact", PlayerId(1), false),
        ("Instant", "Creature", PlayerId(2), false),
    ] {
        let sources = [
            serde_json::json!({"oracle_id": SUBJECT, "name": "Generic Cast Observer", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature", "power": "2", "toughness": "5", "oracle_text": "Repartee — Whenever you cast an instant or sorcery spell that targets a creature, you gain 2 life."}),
            serde_json::json!({"oracle_id": SPELL, "name": "Generic Targeting Spell", "layout": "normal", "mana_cost": "{0}", "type_line": spell_type, "oracle_text": "Tap target artifact or creature."}),
            serde_json::json!({"oracle_id": PROP, "name": "Generic Target", "layout": "normal", "mana_cost": "{0}", "type_line": target_type, "power": if target_type == "Creature" { Some("3") } else { None }, "toughness": if target_type == "Creature" { Some("4") } else { None }, "oracle_text": "{0}: You gain 1 life."}),
        ].map(|source| source.to_string()).join("\n");
        let mut engine = engine_with_card_source_and_opening(
            MatchId([91; 16]),
            &sources,
            &[SUBJECT, SPELL, PROP],
            &[SUBJECT, SPELL, PROP],
            3,
        );
        for (player, card) in [(PlayerId(1), SUBJECT), (PlayerId(2), PROP)] {
            let object = object_in(&engine, Some(player), ZoneKind::Hand, card);
            let role = crate::game::actions::permanent(player, engine.state.next_timestamp, false);
            move_to_zone(&mut engine, object, ZoneKind::Battlefield, None, role, 0);
        }
        let subject = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
        let target = object_in(&engine, None, ZoneKind::Battlefield, PROP);
        let spell = object_in(&engine, Some(caster), ZoneKind::Hand, SPELL);
        let mut driver = Driver::new();
        if caster == PlayerId(2) {
            driver.pass_holder(&mut engine);
        }
        driver.cast_target(&mut engine, caster, spell, crate::Target::Object(target));
        assert_eq!(engine.stack_objects().len(), if triggers { 2 } else { 1 });
        driver.checkpoint(&engine);
        if triggers {
            driver.pass_holder(&mut engine);
            driver.pass_holder(&mut engine);
            assert_eq!(
                engine.stack_objects().len(),
                1,
                "trigger resolves above the spell"
            );
        }
        // A second target group referring to the same creature remains one cast.
        let spell = engine.stack_objects()[0];
        let ObjectRole::Spell(state) = &mut engine.state.objects_mut().get_mut(spell).unwrap().role
        else {
            panic!("spell")
        };
        let duplicate = state.choices.target_groups[0].clone();
        state.choices.target_groups.push(duplicate);
        let query = crate::game::query::RulesQuery::for_engine_flow(
            &engine,
            engine.state.active_flow_address(),
        )
        .unwrap();
        let creature = engine
            .pack
            .catalog()
            .registries
            .card_types
            .id_for("Creature")
            .unwrap();
        assert_eq!(
            super::matches(
                query,
                &crate::state::ObjectReference::Live(spell),
                PlayerId(1),
                &crate::state::ObjectReference::Live(subject),
                &[creature]
            ),
            target_type == "Creature"
        );
    }
}
