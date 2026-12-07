use super::*;

const FIXTURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/analysis/fixed-tap-damage.jsonl"
));
const PRODIGAL: &str = "5e961d15-5972-4e4b-9385-1cd7cd7c6bbe";

fn fixture() -> (CardPack, vizier_content_magic::CardDefId) {
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/fixed-tap-damage.vzc"
    )))
    .unwrap();
    let card = pack.id_for_oracle(PRODIGAL).unwrap();
    (pack, card)
}

#[test]
fn simulation_fixed_damage_profile_admits_compiled_prodigal_without_name_dispatch() {
    let (pack, card) = fixture();
    assert!(admitted(&pack, card));
    let renamed = FIXTURE.replace("Prodigal Sorcerer", "Independent Test Pinger");
    let renamed = CardPack::from_json_lines(&renamed).unwrap();
    assert!(admitted(&renamed, renamed.id_for_oracle(PRODIGAL).unwrap()));
    assert!(!admitted(
        &pack,
        pack.id_for_oracle("14c8f55d-d177-4c25-a931-ebeb9e6062a0")
            .unwrap()
    ));
    assert!(matches!(
        super::super::profile::validate(&pack),
        Err(super::super::CombatAnalysisError::UnsupportedProfile)
    ));
}

#[test]
fn simulation_fixed_damage_profile_rejects_different_damage_operand_and_extra_cost() {
    for changed in [
        FIXTURE.replace("deals 1 damage", "deals 2 damage"),
        FIXTURE.replace("{T}: This creature", "{1}, {T}: This creature"),
    ] {
        let pack = CardPack::from_json_lines(&changed).unwrap();
        assert!(!admitted(&pack, pack.id_for_oracle(PRODIGAL).unwrap()));
    }
}

#[test]
fn simulation_fixed_damage_profile_rejects_target_authority_and_tracking_changes() {
    let (pack, card) = fixture();
    for change in 0..3 {
        let mut ability = (*pack.abilities(card)[0]).clone();
        match change {
            0 => ability.activation.as_mut().unwrap().authority = ActivationAuthority::AnyPlayer,
            1 => ability.activation.as_mut().unwrap().tracking = ActivationTracking::OnceEachTurn,
            _ => ability.targets[0].chooser = TargetChooser::OpponentChosenByAbilityController,
        }
        assert!(!metadata(&pack, &ability));
    }
}
