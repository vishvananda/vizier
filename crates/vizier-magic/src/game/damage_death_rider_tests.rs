use super::test_support::{Driver, object_in};
use super::*;
use crate::state::ZoneKind;

const SHOT: &str = "00000000-0000-4000-8000-000000087610";
const BODY: &str = "00000000-0000-4000-8000-000000087611";
const DESTROY: &str = "00000000-0000-4000-8000-000000087612";

pub(in crate::game) fn death_rider_allows_regeneration_then_exiles_a_later_death_with_replay() {
    let source = [
        serde_json::json!({ "oracle_id": SHOT, "name": "Generic Cinder", "layout": "normal",
            "mana_cost": "{0}", "type_line": "Instant",
            "oracle_text": "Generic Cinder deals 2 damage to target creature. If that creature would die this turn, exile it instead." }),
        serde_json::json!({ "oracle_id": BODY, "name": "Generic Survivor", "layout": "normal",
            "mana_cost": "{0}", "type_line": "Creature", "power": "1", "toughness": "6",
            "oracle_text": "{0}: Regenerate this creature." }),
        serde_json::json!({ "oracle_id": DESTROY, "name": "Generic Removal", "layout": "normal",
            "mana_cost": "{0}", "type_line": "Instant", "oracle_text": "Destroy target creature." }),
    ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
    let pack = CardPack::from_json_lines(&source).unwrap();
    let deck = [SHOT, BODY, DESTROY, DESTROY]
        .map(|id| pack.id_for_oracle(id).unwrap())
        .to_vec();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([91; 16]),
        [92; 32],
        pack,
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        4,
    )
    .unwrap();
    let initial = engine.state.clone();
    let mut driver = Driver::new();
    let body = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, BODY);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: body },
    );
    driver.pass_window(&mut engine);
    let body = object_in(&engine, None, ZoneKind::Battlefield, BODY);
    let shot = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SHOT);
    driver.cast_target(&mut engine, PlayerId(1), shot, Target::Object(body));
    driver.pass_window(&mut engine);
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: body,
                ability_ordinal: 0,
            },
        },
    );
    driver.pass_window(&mut engine);
    for regenerated in [true, false] {
        let destroy = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, DESTROY);
        driver.cast_target(&mut engine, PlayerId(1), destroy, Target::Object(body));
        driver.pass_window(&mut engine);
        if regenerated {
            assert!(
                engine
                    .objects_in(engine.location(ZoneKind::Battlefield, None))
                    .contains(&body)
            );
        } else {
            object_in(&engine, None, ZoneKind::Exile, BODY);
        }
    }
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
}
