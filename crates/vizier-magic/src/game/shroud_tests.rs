use super::query::TargetingContext;
use super::test_support::{CARDS, move_to_zone, setup_battlefield};
use crate::state::{ObjectReference, ObjectRole, ZoneKind};
use vizier_content_magic::AbilityKind;
use vizier_core::{MatchId, PlayerId};

const SHROUD: &str = "00000000-0000-4000-8000-00000000e183";
const PLAIN: &str = "00000000-0000-4000-8000-00000000e184";

pub(super) fn shroud_rejects_both_controllers_only_on_the_battlefield() {
    let cards = format!(
        "{CARDS}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000e183","name":"Generic Shroud Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature — Insect","oracle_text":"Shroud","power":"2","toughness":"2","keywords":["Shroud"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000e184","name":"Generic Plain Source","layout":"normal","mana_cost":"{0}","type_line":"Creature — Insect","oracle_text":"","power":"2","toughness":"2"}"#,
    );
    let (mut engine, _, _, first, second) = setup_battlefield(
        MatchId(*b"shroud-targeting"),
        &cards,
        &[SHROUD, PLAIN],
        &[PLAIN],
    );
    for ability_kind in [
        AbilityKind::Spell,
        AbilityKind::Activated,
        AbilityKind::Triggered,
    ] {
        let context = TargetingContext {
            ability_kind: Some(ability_kind),
            ..TargetingContext::default()
        };
        for source in [first[1], second[0]] {
            assert!(!engine.rules_query().allows_targeting(
                first[0],
                &ObjectReference::Live(source),
                context,
            ));
            assert!(engine.rules_query().allows_targeting(
                first[1],
                &ObjectReference::Live(source),
                context,
            ));
        }
    }
    let mut subject = first[0];
    for (zone, command) in [(ZoneKind::Graveyard, 901), (ZoneKind::Hand, 902)] {
        move_to_zone(
            &mut engine,
            subject,
            zone,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            command,
        );
        subject = engine.objects_in(engine.location(zone, Some(PlayerId(1))))[0];
        for source in [first[1], second[0]] {
            assert!(engine.rules_query().allows_targeting(
                subject,
                &ObjectReference::Live(source),
                TargetingContext::default(),
            ));
        }
    }
}
