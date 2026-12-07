use super::CLOAK_FACE_DOWN;
use crate::game::command::BoundaryPlan;
use crate::game::test_support::{Driver, engine_with_card_source_and_opening};
use crate::game::{AbilityActivation, CommandRejection, MagicCommand, MagicEngine, MagicOutcome};
use crate::state::{ObjectReference, RulesSource, ZoneKind};
use vizier_core::{MatchId, ObjectId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000c102";

fn cloak(kind: &str) -> (MagicEngine, ObjectId, Driver) {
    let subject = format!(
        r#"{{"oracle_id":"{SUBJECT}","name":"Generic Cloaked Subject","layout":"normal","mana_cost":"{{0}}","type_line":"{kind}","power":"4","toughness":"5","oracle_text":"{oracle}"}}"#,
        oracle = if kind == "Artifact" {
            "{T}: Add {C}."
        } else {
            ""
        }
    );
    let spell = r#"{"oracle_id":"00000000-0000-4000-8000-00000000c103","name":"Generic Cloak Engine","layout":"normal","type_line":"Sorcery","mana_cost":"{0}","oracle_text":"Cloak the top card of your library.","keywords":["Cloak"]}"#;
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"cloak-profile001"),
        &format!("{subject}\n{spell}"),
        &[SUBJECT; 12],
        &[SUBJECT; 12],
        2,
    );
    let player = PlayerId(1);
    let object = engine.objects_in(engine.location(ZoneKind::Hand, Some(player)))[0];
    let mut mutations = Vec::new();
    let mut requests = Vec::new();
    crate::game::manifest::plan_cards_with_profile(
        engine.rules_query(),
        &[ObjectReference::Live(object)],
        player,
        CLOAK_FACE_DOWN,
        &mut mutations,
        &mut requests,
    )
    .unwrap();
    let driver = Driver::new();
    let outcome = engine.commit_with_state_based_plan(
        driver.meta(&engine, player),
        RulesSource::Rule(CLOAK_FACE_DOWN),
        BoundaryPlan {
            before: mutations,
            zone_change_batches: vec![requests],
            ..Default::default()
        },
        player,
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let object = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    (
        engine,
        object,
        Driver {
            next_command: 10,
            restored: Vec::new(),
        },
    )
}

fn cloak_entry_profile_and_turn_up_restore_printed_creature() {
    let (mut engine, object, mut driver) = cloak("Creature — Beast");
    let hidden = engine.current_characteristics(object).unwrap();
    assert_eq!(hidden.power, Some(2_i64.into()));
    assert_eq!(hidden.toughness, Some(2_i64.into()));
    assert_eq!(hidden.colors, vizier_content_magic::ColorSet::default());
    let ward = engine
        .pack
        .catalog()
        .registries
        .mechanics
        .id_for("cloak.ward")
        .unwrap();
    assert!(
        hidden
            .abilities
            .iter()
            .any(|id| engine.pack.catalog().ability(*id).unwrap().mechanic == ward)
    );
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: object,
                ability_ordinal: 0,
            },
        },
    );
    let revealed = engine.current_characteristics(object).unwrap();
    assert_eq!(revealed.power, Some(4_i64.into()));
    assert_eq!(revealed.toughness, Some(5_i64.into()));
    assert!(revealed.abilities.is_empty());
    driver.rejected(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: object,
                ability_ordinal: 0,
            },
        },
        CommandRejection::UnknownAbility,
    );
}

fn cloak_noncreature_has_ward_but_cannot_pay_to_turn_face_up() {
    let (mut engine, object, mut driver) = cloak("Artifact");
    assert!(
        !engine
            .current_characteristics(object)
            .unwrap()
            .abilities
            .is_empty()
    );
    assert!(crate::game::manifest::face_up_payment(&engine, PlayerId(1), object).is_none());
    driver.rejected(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: object,
                ability_ordinal: 0,
            },
        },
        CommandRejection::UnknownAbility,
    );
}

pub(crate) fn assert_cloak_runtime_contract() {
    cloak_entry_profile_and_turn_up_restore_printed_creature();
    cloak_noncreature_has_ward_but_cannot_pay_to_turn_face_up();
}
