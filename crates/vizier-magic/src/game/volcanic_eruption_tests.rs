use super::*;
use crate::{DamageInterception, InFlightStage};

const HYDRA: &str = "00000000-0000-4000-8000-000000000213";
const ERUPTION: &str = "4c15889e-3172-413b-b805-a2b7ad05f636";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000213","name":"Test Rock Hydra","layout":"normal","mana_cost":"{0}","type_line":"Creature — Hydra","oracle_text":"This creature enters with X +1/+1 counters on it.\nFor each 1 damage that would be dealt to this creature, if it has a +1/+1 counter on it, remove a +1/+1 counter from it and prevent that 1 damage.\n{R}: Prevent the next 1 damage that would be dealt to this creature this turn.\n{R}{R}{R}: Put a +1/+1 counter on this creature. Activate only during your upkeep.","power":"0","toughness":"5"}"#,
    "\n",
    r#"{"oracle_id":"4c15889e-3172-413b-b805-a2b7ad05f636","name":"Volcanic Eruption","layout":"normal","mana_cost":"{X}{U}{U}{U}","type_line":"Sorcery","oracle_text":"Destroy X target Mountains. Volcanic Eruption deals damage to each creature and each player equal to the number of Mountains put into a graveyard this way.","colors":["U"]}"#,
    "\n",
    r#"{"oracle_id":"a3fb7228-e76b-4e96-a40e-20b5fed75685","name":"Mountain","layout":"normal","mana_cost":"","type_line":"Basic Land — Mountain","oracle_text":"({T}: Add {R}.)","keywords":[],"produced_mana":["R"]}"#,
);

fn engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).expect("Volcanic Eruption card pack");
    let hydra = pack.id_for_oracle(HYDRA).expect("Hydra");
    let eruption = pack.id_for_oracle(ERUPTION).expect("Volcanic Eruption");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"volcanic-order!!"),
        [41; 32],
        pack,
        [
            (PlayerId(1), vec![hydra, mountain, eruption]),
            (PlayerId(2), vec![mountain; 3]),
        ],
        3,
    )
    .expect("engine");
    let game = engine.state.root_game;
    for player in engine
        .state
        .instances
        .get_mut(game)
        .expect("root game")
        .players
        .values_mut()
    {
        player.unlimited_mana = true;
    }
    engine.initial_state = crate::game::share_state(engine.state.clone());
    engine
}

#[test]
fn volcanic_eruption_resumes_after_damage_interception_choice() {
    let mut engine = engine();
    let mut command = 1;
    let hydra = resolve_hydra(&mut engine, &mut command);
    engine
        .state
        .objects_mut()
        .get_mut(hydra)
        .expect("Hydra")
        .counters
        .insert(crate::PLUS_ONE_PLUS_ONE_COUNTER, 1_i64.into());

    play_land(&mut engine, PlayerId(1), &mut command, MOUNTAIN);
    let mountain = object_in(&engine, None, ZoneKind::Battlefield, MOUNTAIN);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: hydra,
                ability_ordinal: 2,
            },
        },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);

    let eruption = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, ERUPTION);
    let cast_command = command;
    let MagicOutcome::SuspendedVariables(variables) = engine.submit(
        meta(&engine, PlayerId(1), cast_command),
        MagicCommand::CastSpell { object: eruption },
    ) else {
        panic!("Volcanic Eruption should request X");
    };
    let MagicOutcome::Suspended(targets) = engine.submit(
        meta(&engine, PlayerId(1), cast_command),
        variables.choose_x(1_i64.into()).expect("choose X=1"),
    ) else {
        panic!("Volcanic Eruption should request a Mountain");
    };
    committed(
        &engine.submit(
            meta(&engine, PlayerId(1), cast_command),
            targets
                .choose_single(Target::Object(mountain))
                .expect("choose Mountain"),
        ),
    );
    command += 1;

    pass(&mut engine, PlayerId(1), &mut command);
    let before = engine.state.clone();
    let replay_start = engine.batches().len();
    let outcome = engine.submit(
        meta(&engine, PlayerId(2), command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::SuspendedDamageOrder(decision) = outcome else {
        panic!("Volcanic Eruption damage order decision: {outcome:?}");
    };
    assert_eq!(decision.player, PlayerId(1));
    let fixed_shield = engine
        .in_flight
        .as_ref()
        .and_then(|in_flight| match &in_flight.stage {
            InFlightStage::DamageOrder { options, .. } => options
                .iter()
                .find(|option| matches!(option.interception, DamageInterception::Effect(_))),
            _ => None,
        })
        .expect("fixed shield option")
        .id;
    committed(&engine.submit(
        meta(&engine, PlayerId(1), command),
        decision.choose(fixed_shield).expect("offered fixed shield"),
    ));

    assert!(engine.in_flight.is_none());
    assert_eq!(engine.player(PlayerId(1)).expect("player A").life.get(), 19);
    assert_eq!(engine.player(PlayerId(2)).expect("player B").life.get(), 19);
    assert_eq!(
        engine
            .state
            .objects()
            .get(hydra)
            .expect("Hydra")
            .counters
            .get(&crate::PLUS_ONE_PLUS_ONE_COUNTER)
            .map_or(0, |count| count.get()),
        1
    );
    let ObjectRole::Permanent(permanent) = &engine.state.objects().get(hydra).expect("Hydra").role
    else {
        panic!("Hydra should remain a permanent");
    };
    assert_eq!(permanent.damage.marked.get(), 0);
    object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, ERUPTION);
    object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, MOUNTAIN);
    assert_eq!(
        MagicEngine::production_replay(before, &engine.batches()[replay_start..])
            .expect("Volcanic Eruption replay"),
        engine.state
    );
}

fn resolve_hydra(engine: &mut MagicEngine, command: &mut u64) -> ObjectId {
    let hydra = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, HYDRA);
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::CastSpell { object: hydra },
    );
    pass(engine, PlayerId(1), command);
    pass(engine, PlayerId(2), command);
    object_in(engine, None, ZoneKind::Battlefield, HYDRA)
}
