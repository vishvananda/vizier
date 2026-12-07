use super::*;
use crate::MagicOutcome;
use crate::game::test_support::Driver;
use std::collections::BTreeMap;

const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000008001","name":"Attachment Bear","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000008002","name":"Attachment Shroud","layout":"normal","mana_cost":"{G}","type_line":"Creature — Bear","oracle_text":"Shroud","keywords":["Shroud"],"power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000008003","name":"Attachment Protection","layout":"normal","mana_cost":"{W}","type_line":"Creature — Bear","oracle_text":"Protection from red","keywords":["Protection"],"power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000008004","name":"Attachment Aura","layout":"normal","mana_cost":"{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +1/+1.","keywords":["Enchant"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000008005","name":"Attachment Equipment","layout":"normal","mana_cost":"{R}","type_line":"Artifact — Equipment","oracle_text":"Equipped creature gets +1/+1.\nEquip {0}","keywords":["Equip"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000008006","name":"Attachment Player Aura","layout":"normal","mana_cost":"{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant player\nCreatures enchanted player controls get -1/-1.","keywords":["Enchant"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000008007","name":"Attachment Ward","layout":"normal","mana_cost":"{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature has protection from red. This effect doesn't remove this Aura.","keywords":["Enchant"]}"#,
    "\n",
);

fn setup(names: &[&str]) -> (MagicEngine, PositionDraft, BTreeMap<String, ObjectId>) {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let card = |name, owner, zone| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card("Attachment Bear", PlayerId(1), ZoneKind::Battlefield),
        card("Attachment Bear", PlayerId(2), ZoneKind::Battlefield),
        card("Attachment Shroud", PlayerId(1), ZoneKind::Battlefield),
        card("Attachment Protection", PlayerId(2), ZoneKind::Battlefield),
        card("Attachment Bear", PlayerId(1), ZoneKind::Library),
        card("Attachment Bear", PlayerId(2), ZoneKind::Library),
    ];
    cards.extend(
        names
            .iter()
            .map(|name| card(name, PlayerId(1), ZoneKind::Hand)),
    );
    let mut source = MagicEngine::new_puzzle(
        MatchId([31; 16]),
        [31; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    source.set_execution_mode(crate::ExecutionMode::Production);
    let mut draft = source.begin_position_edit().unwrap();
    let edits = source
        .objects_in(source.location(ZoneKind::Hand, Some(PlayerId(1))))
        .iter()
        .copied()
        .map(|object| PositionEdit::Move {
            object,
            destination: EditorZone::Battlefield,
            placement: RegionPlacement::Top,
        })
        .collect::<Vec<_>>();
    draft.apply(0, &edits).unwrap();
    let objects = draft
        .engine()
        .objects_in(draft.engine().location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .map(|object| {
            let definition = draft.engine().card_definition(object).unwrap();
            let name = draft.engine().pack.name_for_definition(definition).unwrap();
            (
                format!("{}:{}", name, draft.engine().owner(object).unwrap().0),
                object,
            )
        })
        .collect();
    (source, draft, objects)
}

#[test]
fn aura_retarget_detach_restore_and_normal_continuation_use_real_relations() {
    let (source, mut draft, cards) = setup(&["Attachment Aura"]);
    let original = source.serialization_record();
    let aura = cards["Attachment Aura:1"];
    let a = cards["Attachment Bear:1"];
    let b = cards["Attachment Bear:2"];
    draft
        .apply(
            1,
            &[PositionEdit::Attachment {
                object: aura,
                target: Some(EditorAttachmentTarget::Object(a)),
            }],
        )
        .unwrap();
    assert_eq!(draft.validate(2).unwrap().power(a).unwrap().get(), 3);
    draft
        .apply(
            2,
            &[PositionEdit::Attachment {
                object: aura,
                target: Some(EditorAttachmentTarget::Object(b)),
            }],
        )
        .unwrap();
    let mut fork = draft.fork(3, MatchId([32; 16])).unwrap();
    assert_eq!(fork.power(a).unwrap().get(), 2);
    assert_eq!(fork.power(b).unwrap().get(), 3);
    let mut restored =
        MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
            .unwrap();
    let mut left = Driver::new();
    let mut right = Driver::new();
    for _ in 0..2 {
        assert!(matches!(
            left.pass_holder(&mut fork),
            MagicOutcome::Committed(_)
        ));
        assert!(matches!(
            right.pass_holder(&mut restored),
            MagicOutcome::Committed(_)
        ));
    }
    assert_eq!(fork.serialization_record(), restored.serialization_record());
    draft
        .apply(
            3,
            &[PositionEdit::Attachment {
                object: aura,
                target: None,
            }],
        )
        .unwrap();
    assert!(draft.engine().state.active_object(aura).is_some());
    assert!(
        draft
            .validate(4)
            .unwrap()
            .state
            .active_object(aura)
            .is_none()
    );
    assert_eq!(source.serialization_record(), original);
}

#[test]
fn setup_candidates_respect_protection_but_do_not_invent_targeting_or_equip_restrictions() {
    let (_, mut draft, cards) = setup(&["Attachment Aura", "Attachment Equipment"]);
    let shroud = cards["Attachment Shroud:1"];
    let protected = cards["Attachment Protection:2"];
    let opponent = cards["Attachment Bear:2"];
    for name in ["Attachment Aura:1", "Attachment Equipment:1"] {
        let source = cards[name];
        let options = draft
            .engine()
            .editor_attachment(source)
            .unwrap()
            .options
            .unwrap();
        assert!(options.contains(&EditorAttachmentTarget::Object(shroud)));
        assert!(options.contains(&EditorAttachmentTarget::Object(opponent)));
        assert!(!options.contains(&EditorAttachmentTarget::Object(protected)));
        assert!(!options.contains(&EditorAttachmentTarget::Object(source)));
        let original = draft.engine().serialization_record();
        assert_eq!(
            draft.apply(
                1,
                &[PositionEdit::Attachment {
                    object: source,
                    target: Some(EditorAttachmentTarget::Object(protected))
                }]
            ),
            Err(PositionEditError::InvalidAttachment)
        );
        assert_eq!(draft.engine().serialization_record(), original);
    }
    draft
        .apply(
            1,
            &[
                PositionEdit::Attachment {
                    object: cards["Attachment Aura:1"],
                    target: Some(EditorAttachmentTarget::Object(shroud)),
                },
                PositionEdit::Attachment {
                    object: cards["Attachment Equipment:1"],
                    target: Some(EditorAttachmentTarget::Object(opponent)),
                },
            ],
        )
        .unwrap();
    let fork = draft.fork(2, MatchId([33; 16])).unwrap();
    assert_eq!(fork.power(shroud).unwrap().get(), 3);
    assert_eq!(fork.power(opponent).unwrap().get(), 3);
}

#[test]
fn player_auras_use_player_endpoints_and_preserve_their_actual_effect() {
    let (_, mut draft, cards) = setup(&["Attachment Player Aura"]);
    let aura = cards["Attachment Player Aura:1"];
    assert_eq!(
        draft
            .engine()
            .editor_attachment(aura)
            .unwrap()
            .options
            .unwrap(),
        vec![
            EditorAttachmentTarget::Player(PlayerId(1)),
            EditorAttachmentTarget::Player(PlayerId(2))
        ]
    );
    draft
        .apply(
            1,
            &[PositionEdit::Attachment {
                object: aura,
                target: Some(EditorAttachmentTarget::Player(PlayerId(2))),
            }],
        )
        .unwrap();
    let fork = draft.fork(2, MatchId([34; 16])).unwrap();
    assert_eq!(fork.power(cards["Attachment Bear:2"]).unwrap().get(), 1);
    assert_eq!(fork.power(cards["Attachment Bear:1"]).unwrap().get(), 2);
    assert_eq!(
        fork.editor_attachment(aura).unwrap().current,
        Some(EditorAttachmentTarget::Player(PlayerId(2)))
    );
}

#[test]
fn protection_gained_after_setup_detaches_equipment_during_normal_validation() {
    let (_, mut draft, cards) = setup(&["Attachment Equipment", "Attachment Ward"]);
    let equipment = cards["Attachment Equipment:1"];
    let ward = cards["Attachment Ward:1"];
    let bear = cards["Attachment Bear:1"];
    draft
        .apply(
            1,
            &[PositionEdit::Attachment {
                object: equipment,
                target: Some(EditorAttachmentTarget::Object(bear)),
            }],
        )
        .unwrap();
    draft
        .apply(
            2,
            &[PositionEdit::Attachment {
                object: ward,
                target: Some(EditorAttachmentTarget::Object(bear)),
            }],
        )
        .unwrap();
    assert!(
        draft
            .engine()
            .editor_attachment(equipment)
            .unwrap()
            .current
            .is_some()
    );
    let normalized = draft.validate(3).unwrap();
    assert!(normalized.state.active_object(equipment).is_some());
    assert_eq!(
        normalized.editor_attachment(equipment).unwrap().current,
        None
    );
    assert_eq!(normalized.power(bear).unwrap().get(), 2);
}

#[test]
fn invalid_attachment_after_detachment_rolls_back_the_whole_batch() {
    let (_, mut draft, cards) = setup(&["Attachment Aura"]);
    let aura = cards["Attachment Aura:1"];
    let bear = cards["Attachment Bear:1"];
    draft
        .apply(
            1,
            &[PositionEdit::Attachment {
                object: aura,
                target: Some(EditorAttachmentTarget::Object(bear)),
            }],
        )
        .unwrap();
    let original = draft.engine().serialization_record();
    for target in [
        EditorAttachmentTarget::Object(aura),
        EditorAttachmentTarget::Player(PlayerId(9)),
        EditorAttachmentTarget::Object(ObjectId::from_parts(999, 1)),
    ] {
        assert!(
            draft
                .apply(
                    2,
                    &[
                        PositionEdit::Attachment {
                            object: aura,
                            target: None
                        },
                        PositionEdit::Attachment {
                            object: aura,
                            target: Some(target)
                        }
                    ]
                )
                .is_err()
        );
        assert_eq!(draft.revision(), 2);
        assert_eq!(draft.engine().serialization_record(), original);
    }
}
