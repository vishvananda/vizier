use super::*;

const ZOMBIE_MASTER: &str = "5446c92f-ff22-4e9b-a2f6-e64c8560c1e0";
const SCATHE_ZOMBIES: &str = "e0fefaf0-da20-4d58-8db7-019dba16c780";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const GRANTED_REGENERATION_ORDINAL: u32 = 0;

const ZOMBIE_CARDS: &str = concat!(
    r#"{"oracle_id":"5446c92f-ff22-4e9b-a2f6-e64c8560c1e0","name":"Zombie Master","layout":"normal","mana_cost":"{0}","type_line":"Creature — Zombie","oracle_text":"Other Zombie creatures have swampwalk. (They can't be blocked as long as defending player controls a Swamp.)\nOther Zombies have \"{B}: Regenerate this permanent.\"","power":"2","toughness":"3"}"#,
    "\n",
    r#"{"oracle_id":"e0fefaf0-da20-4d58-8db7-019dba16c780","name":"Scathe Zombies","layout":"normal","mana_cost":"{0}","type_line":"Creature — Zombie","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"56719f6a-1a6c-4c0a-8d21-18f7d7350b68","name":"Swamp","layout":"normal","mana_cost":"","type_line":"Basic Land — Swamp","oracle_text":"({T}: Add {B}.)","keywords":[],"produced_mana":["B"]}"#,
);

fn engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(ZOMBIE_CARDS).expect("Zombie card pack");
    let master = pack.id_for_oracle(ZOMBIE_MASTER).expect("Zombie Master");
    let zombies = pack.id_for_oracle(SCATHE_ZOMBIES).expect("Scathe Zombies");
    let swamp = pack.id_for_oracle(SWAMP).expect("Swamp");
    MagicEngine::new_with_opening_hands(
        MatchId(*b"zombie-master-t!"),
        [31; 32],
        pack,
        [
            (PlayerId(1), vec![swamp, zombies, master]),
            (PlayerId(2), vec![swamp, swamp, zombies]),
        ],
        3,
    )
    .expect("engine")
}

fn resolve_permanent(engine: &mut MagicEngine, command: &mut u64, oracle_id: &str) -> ObjectId {
    let object = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, oracle_id);
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::CastSpell { object },
    );
    pass(engine, PlayerId(1), command);
    pass(engine, PlayerId(2), command);
    object_in(engine, None, ZoneKind::Battlefield, oracle_id)
}

#[test]
fn other_zombies_receive_swampwalk_and_an_activatable_regeneration_ability() {
    crate::game::coven_tests::current_power_control_type_zone_and_phasing_determine_distinct_count(
    );
    crate::game::coven_tests::spell_query_observes_its_own_prior_continuous_effect();
    vizier_engine_testkit::query_distinct::qualified_values_are_distinct_and_failures_are_preserved(
    );
    crate::game::activation_condition_distinct_power::assert_packet_contracts();
    let mut engine = engine();
    let initial = engine.state.clone();
    let mut command = 1;
    play_and_tap(&mut engine, PlayerId(1), &mut command, SWAMP);
    let zombies = resolve_permanent(&mut engine, &mut command, SCATHE_ZOMBIES);
    let master = resolve_permanent(&mut engine, &mut command, ZOMBIE_MASTER);

    let swampwalk = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Swampwalk")
        .expect("Swampwalk registry entry");
    assert!(
        engine
            .current_characteristics(zombies)
            .expect("other Zombie characteristics")
            .keywords
            .contains(&swampwalk)
    );
    assert!(
        !engine
            .current_characteristics(master)
            .expect("Zombie Master characteristics")
            .keywords
            .contains(&swampwalk),
        "the source is excluded from both grants"
    );
    assert!(
        engine
            .effective_activated_ability_definition(zombies, GRANTED_REGENERATION_ORDINAL)
            .is_some(),
        "current abilities: {:?}; source abilities: {:?}",
        engine
            .current_characteristics(zombies)
            .expect("other Zombie characteristics")
            .abilities,
        engine
            .current_characteristics(master)
            .expect("source characteristics")
            .abilities
            .iter()
            .filter_map(|ability| engine.pack.catalog().ability(*ability))
            .map(|ability| (
                ability.id,
                ability.ordinal,
                ability.kind,
                ability
                    .static_contributions
                    .iter()
                    .map(|value| vizier_content_magic::decode_static_operation(
                        engine
                            .pack
                            .catalog()
                            .program(value.program)
                            .expect("program")
                    ))
                    .collect::<Vec<_>>()
            ))
            .collect::<Vec<_>>()
    );
    assert!(
        engine
            .effective_activated_ability_definition(master, GRANTED_REGENERATION_ORDINAL)
            .is_none()
    );

    let projection = engine.project(PlayerId(1));
    let granted_text = projection
        .permanent_details
        .iter()
        .flat_map(|detail| &detail.rules_text)
        .filter(|block| block.provenance == crate::VisibleRulesTextProvenance::Granted)
        .flat_map(|block| &block.tokens)
        .map(|token| token.text.as_str())
        .collect::<String>();
    assert!(granted_text.contains("Swampwalk"), "{granted_text}");
    assert!(granted_text.contains("Regenerate"), "{granted_text}");

    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: zombies,
                ability_ordinal: GRANTED_REGENERATION_ORDINAL,
            },
        },
    );
    let ability = *engine.stack_objects().last().expect("regeneration ability");
    let ObjectRole::StackAbility(stack) = &engine.state.objects().get(ability).expect("stack").role
    else {
        panic!("activated ability on stack")
    };
    assert_eq!(stack.source, ObjectReference::Live(zombies));
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    assert!(
        !engine.state.effects().is_empty(),
        "regeneration shield created"
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}
