use super::*;

const MAKER: &str = "00000000-0000-4000-8000-000000000914";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000914","name":"Generic Treasure Machine","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Create a Treasure token. (It's an artifact with \"{T}, Sacrifice this token: Add one mana of any color.\")"}"#;

pub(super) fn a_treasure_tokens_own_ability_sacrifices_it_for_selected_mana() {
    let pack = CardPack::from_json_lines(CARDS).expect("Treasure creator compiles");
    let maker = pack.id_for_oracle(MAKER).expect("creator");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"treasure-mana-01"),
        [91; 32],
        pack,
        [(PlayerId(1), vec![maker]), (PlayerId(2), vec![maker])],
        1,
    )
    .expect("engine");
    let initial = engine.state.clone();
    let mut command = 1;
    let card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, MAKER);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: card },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    let creator = object_in(&engine, None, ZoneKind::Battlefield, MAKER);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: creator,
                ability_ordinal: 0,
            },
        },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);

    let token = engine
        .state
        .objects()
        .iter()
        .find_map(|(id, object)| {
            (object.location == engine.location(ZoneKind::Battlefield, None)
                && engine.card_definition(id).is_none())
            .then_some(id)
        })
        .expect("Treasure token");
    let activation = engine
        .available_mana_abilities(PlayerId(1))
        .into_iter()
        .find(|ability| ability.source == token && ability.mana_kind == Some(ManaKind::Blue.into()))
        .expect("Treasure offers blue mana");
    engine =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("Treasure checkpoint");
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::ActivateManaAbility { activation },
    );
    assert!(
        engine.state.objects().get(token).is_none(),
        "Treasure is sacrificed"
    );
    assert_eq!(
        engine
            .project(PlayerId(1))
            .players
            .into_iter()
            .find(|player| player.id == PlayerId(1))
            .expect("player")
            .mana
            .blue,
        1
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("Treasure replay"),
        engine.state
    );
}
