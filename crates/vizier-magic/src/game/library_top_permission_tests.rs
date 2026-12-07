use super::{MagicEngine, library_top_permission};
use crate::state::{ObjectRole, ZoneKind};
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

fn setup(text: &str) -> MagicEngine {
    let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009702",
        "name":"Generic Library Permission", "layout":"normal", "type_line":"Artifact", "mana_cost":"{2}", "oracle_text":text}).to_string();
    let card = r#"{"oracle_id":"00000000-0000-4000-8000-000000009703","name":"Generic Library Dragon","layout":"normal","type_line":"Creature — Dragon","mana_cost":"{0}","oracle_text":"","power":"1","toughness":"1"}"#;
    let pack = CardPack::from_json_lines(&format!("{source}\n{card}")).expect("pack");
    let observer = pack
        .id_for_oracle("00000000-0000-4000-8000-000000009702")
        .unwrap();
    let dragon = pack
        .id_for_oracle("00000000-0000-4000-8000-000000009703")
        .unwrap();
    let make = |definition, owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    MagicEngine::new_puzzle(
        MatchId(*b"library-top-test"),
        [17; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                make(observer, PlayerId(1), ZoneKind::Battlefield),
                make(dragon, PlayerId(1), ZoneKind::Library),
                make(dragon, PlayerId(1), ZoneKind::Library),
                make(dragon, PlayerId(2), ZoneKind::Library),
            ],
        },
    )
    .expect("puzzle")
}

pub(crate) fn permissions_follow_live_control_and_phasing() {
    let base = setup(
        "You may look at the top card of your library any time.\nYou may cast Dragon spells from the top of your library.",
    );
    let a = PlayerId(1);
    let b = PlayerId(2);
    let source = base.objects_in(base.location(ZoneKind::Battlefield, None))[0];
    let library = base.objects_in(base.location(ZoneKind::Library, Some(a)));
    assert!(library_top_permission::can_look(&base, a));
    assert!(!library_top_permission::can_look(&base, b));
    assert!(library_top_permission::can_cast(
        &base, a, library[1], false
    ));
    assert!(!library_top_permission::can_cast(
        &base, a, library[0], false
    ));
    let top_b = base.objects_in(base.location(ZoneKind::Library, Some(b)))[0];
    assert!(!library_top_permission::can_cast(&base, a, top_b, false));
    for (controller, phased, allowed_a, allowed_b) in
        [(a, true, false, false), (b, false, false, true)]
    {
        let mut engine = base.clone();
        let ObjectRole::Permanent(permanent) =
            &mut engine.state.objects_mut().get_mut(source).unwrap().role
        else {
            panic!("permanent")
        };
        permanent.base_controller = controller;
        permanent.phased_out = phased;
        assert_eq!(library_top_permission::can_look(&engine, a), allowed_a);
        assert_eq!(library_top_permission::can_look(&engine, b), allowed_b);
        assert_eq!(
            library_top_permission::can_cast(&engine, b, top_b, false),
            allowed_b
        );
    }
}

pub(crate) fn looking_and_casting_are_independent_permissions() {
    let a = PlayerId(1);
    for (text, look, cast) in [
        (
            "You may look at the top card of your library any time.",
            true,
            false,
        ),
        (
            "You may cast Dragon spells from the top of your library.",
            false,
            true,
        ),
        (
            "You may cast Elf spells from the top of your library.",
            false,
            false,
        ),
    ] {
        let engine = setup(text);
        let top = *engine
            .objects_in(engine.location(ZoneKind::Library, Some(a)))
            .last()
            .unwrap();
        assert_eq!(library_top_permission::can_look(&engine, a), look);
        assert_eq!(
            library_top_permission::can_cast(&engine, a, top, false),
            cast
        );
    }
}
