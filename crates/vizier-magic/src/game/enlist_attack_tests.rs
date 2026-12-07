use super::*;
use crate::game::test_support::{CARDS, Driver, setup_battlefield};
use vizier_core::{MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-000000001540";
const HELPER: &str = "00000000-0000-4000-8000-000000001541";
const SICK: &str = "00000000-0000-4000-8000-000000001542";

fn setup() -> (MagicEngine, Driver, Vec<ObjectId>, Vec<ObjectId>) {
    let mut source = CARDS.to_owned();
    for (id, text, power, keywords) in [
        (SUBJECT, "Haste\nEnlist", "2", &["Haste", "Enlist"][..]),
        (HELPER, "Haste", "4", &["Haste"][..]),
        (SICK, "", "3", &[][..]),
    ] {
        source.push('\n');
        source.push_str(&serde_json::json!({"oracle_id":id,"name":id,"layout":"normal",
            "mana_cost":"{0}","type_line":"Creature","oracle_text":text,"keywords":keywords,"power":power,"toughness":"5"}).to_string());
    }
    let (engine, _, driver, first, second) = setup_battlefield(
        MatchId(*b"enlist-rule-test"),
        &source,
        &[SUBJECT, HELPER, SICK],
        &[HELPER],
    );
    (engine, driver, first, second)
}

pub(crate) fn enlist_domain_excludes_attackers_foreign_sick_and_already_used_creatures() {
    let (mut engine, _, first, second) = setup();
    let timestamp = engine.state.next_timestamp;
    if let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(first[2]).unwrap().role
    {
        permanent.controlled_since = timestamp;
    }
    let offered = choice(&engine, first[0], &[first[0]], &[]);
    assert_eq!(offered.candidates, vec![first[1]]);
    assert!(!offered.candidates.contains(&second[0]));
    assert!(
        choice(&engine, first[0], &[first[0], first[1]], &[])
            .candidates
            .is_empty()
    );
    assert!(
        choice(&engine, first[0], &[first[0]], &[first[1]])
            .candidates
            .is_empty()
    );
}

pub(crate) fn enlist_choice_checkpoint_resolves_separate_reflexive_power_trigger() {
    let (mut engine, mut driver, first, _) = setup();
    driver.enter_main(&mut engine);
    driver.enter_attack_declaration(&mut engine);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attackers: vec![first[0]],
            defender: PlayerId(2),
            bands: Vec::new(),
            attacker_defenders: Vec::new(),
        },
        "enlist attack".to_owned(),
    );
    let MagicOutcome::SuspendedObjectGroup(decision) = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(decision.source, Some(first[0]));
    assert!(decision.candidates.contains(&first[1]));
    assert!(!decision.candidates.contains(&first[0]));
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChooseObjectGroup {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            objects: vec![first[1]],
        },
    );
    assert_eq!(
        engine
            .current_characteristics(first[0])
            .unwrap()
            .power
            .unwrap()
            .get(),
        2
    );
    assert!(
        matches!(&engine.state.objects().get(first[1]).unwrap().role,
        ObjectRole::Permanent(permanent) if permanent.tapped)
    );
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .current_characteristics(first[0])
            .unwrap()
            .power
            .unwrap()
            .get(),
        6
    );
    assert_eq!(
        engine
            .current_characteristics(first[0])
            .unwrap()
            .toughness
            .unwrap()
            .get(),
        5
    );
}
