use super::*;
const FIXTURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/analysis/targeted-spells.jsonl"
));
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const COUNTER: &str = "cc187110-1148-4090-bbb8-e205694a39f5";
const SORCERY: &str = "00000000-0000-0000-0000-00000000a801";

#[test]
fn simulation_targeted_spell_profile_admits_real_ir_and_authored_sorcery() {
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/targeted-spells.vzc"
    )))
    .unwrap();
    for oracle in [BOLT, COUNTER, SORCERY] {
        let definition = pack.id_for_oracle(oracle).unwrap();
        assert!(
            admitted(&pack, definition),
            "{oracle}: {:?}",
            pack.abilities(definition)
        );
    }
    let definitions = pack.catalog().cards.iter().map(|card| card.id).collect();
    super::super::profile::validate_declared_targeted(&pack, &definitions).unwrap();
    assert!(super::super::profile::validate_declared_damage(&pack, &definitions).is_err());
    let renamed = FIXTURE
        .replace("Lightning Bolt", "Observed Spark")
        .replace("Counterspell", "Observed Rebuttal");
    let pack = crate::game::test_support::oracle_fixture_pack(&renamed);
    assert!(admitted(&pack, pack.id_for_oracle(BOLT).unwrap()));
    assert!(admitted(&pack, pack.id_for_oracle(COUNTER).unwrap()));
}

#[test]
fn simulation_targeted_spell_profile_rejects_changed_target_contract_and_extra_cost() {
    let pack = CardPack::from_json_lines(FIXTURE).unwrap();
    let original = pack
        .spell_ability_definition(pack.id_for_oracle(BOLT).unwrap())
        .unwrap();
    for variation in 0..4 {
        let mut changed = original.clone();
        match variation {
            0 => changed.targets[0].predicate = TargetPredicate::Spell,
            1 => changed.targets[0].maximum = 2,
            2 => changed.targets[0].chooser = TargetChooser::OpponentChosenByAbilityController,
            _ => changed.programs.condition = changed.programs.resolution,
        }
        assert!(!metadata(&changed) || !program(&pack, &changed));
    }
    let hybrid = FIXTURE.replace("\"mana_cost\":\"{R}\"", "\"mana_cost\":\"{R/U}\"");
    let pack = crate::game::test_support::oracle_fixture_pack(&hybrid);
    assert!(!admitted(&pack, pack.id_for_oracle(BOLT).unwrap()));
}
