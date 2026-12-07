use super::*;
use crate::game::test_support::object_in;
use crate::state::{TargetGroup, TargetOccurrenceId, TargetSpecId, ZoneKind};
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::MatchId;

const SPELL: &str = "00000000-0000-4000-8000-000000009760";
const TWO: &str = "00000000-0000-4000-8000-000000009762";
const THREE: &str = "00000000-0000-4000-8000-000000009763";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009760","name":"Generic Evidence Spell","layout":"normal","type_line":"Instant","mana_cost":"{1}","oracle_text":"As an additional cost to cast this spell, collect evidence X, where X is the total mana value of the permanents this spell targets.\nDestroy up to one target artifact and up to one target creature."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009762","name":"Generic Two Evidence","layout":"normal","type_line":"Artifact Creature","mana_cost":"{2}","power":"2","toughness":"2","oracle_text":""}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009763","name":"Generic Three Evidence","layout":"normal","type_line":"Artifact Creature","mana_cost":"{3}","power":"1","toughness":"1","oracle_text":""}"#,
);

fn board() -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let cards = [
        (SPELL, 1, ZoneKind::Hand),
        (TWO, 2, ZoneKind::Battlefield),
        (TWO, 1, ZoneKind::Graveyard),
        (THREE, 1, ZoneKind::Graveyard),
        (THREE, 2, ZoneKind::Graveyard),
    ]
    .into_iter()
    .map(|(oracle, owner, zone)| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner: PlayerId(owner),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    MagicEngine::new_puzzle(
        MatchId([97; 16]),
        [97; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

pub(crate) fn threshold_counts_distinct_targets_and_rejects_invalid_evidence_without_mutation() {
    let engine = board();
    let player = PlayerId(1);
    let spell = object_in(&engine, Some(player), ZoneKind::Hand, SPELL);
    let target = object_in(&engine, None, ZoneKind::Battlefield, TWO);
    let first = object_in(&engine, Some(player), ZoneKind::Graveyard, TWO);
    let second = object_in(&engine, Some(player), ZoneKind::Graveyard, THREE);
    let foreign = object_in(&engine, Some(PlayerId(2)), ZoneKind::Graveyard, THREE);
    let subject = InFlightSubject::Cast(spell);
    let mut choices = StackChoices::default();
    for spec in [1_u32, 2] {
        choices.target_groups.push(TargetGroup {
            occurrence: TargetOccurrenceId(u64::from(spec)),
            restriction: TargetSpecId(spec),
            targets: vec![TargetRef::Object(target)],
        });
    }
    assert_eq!(
        minimum(&engine, EvidenceRequirement::TargetManaValue, &choices),
        Some(2)
    );
    for (selected, expected) in [
        (vec![], false),
        (vec![first], true),
        (vec![second], true),
        (vec![first, second], true),
        (vec![first, first], false),
        (vec![foreign], false),
        (vec![target], false),
        (vec![spell], false),
    ] {
        choices.ordered_objects = selected.into_iter().map(ObjectReference::Live).collect();
        assert_eq!(
            satisfied(
                &engine,
                player,
                subject,
                EvidenceRequirement::TargetManaValue,
                &choices
            ),
            expected
        );
        assert_eq!(
            engine.state.objects().get(first).unwrap().location,
            engine.location(ZoneKind::Graveyard, Some(player))
        );
    }
    choices = StackChoices::default();
    assert!(satisfied(
        &engine,
        player,
        subject,
        EvidenceRequirement::TargetManaValue,
        &choices
    ));
    assert!(!satisfied(
        &engine,
        player,
        subject,
        EvidenceRequirement::Fixed(1),
        &choices
    ));
    assert!(has_completion(
        &engine,
        player,
        subject,
        EvidenceRequirement::Fixed(5),
        &choices
    ));
    assert!(!has_completion(
        &engine,
        player,
        subject,
        EvidenceRequirement::Fixed(6),
        &choices
    ));
}
