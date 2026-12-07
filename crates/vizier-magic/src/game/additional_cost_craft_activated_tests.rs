//! Craft material filtering observes abilities, not their activation legality.
use super::*;
use crate::{AbilityActivation, CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::MatchId;

pub(crate) fn filters_nonlands_with_activated_abilities_and_enforces_the_minimum() {
    let pack = CardPack::from_json_lines(include_str!(
        "../../../../fixtures/cards/foundation-craft-activated.jsonl"
    ))
    .unwrap();
    let player = PlayerId(1);
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: [
            (0, ZoneKind::Battlefield),
            (2, ZoneKind::Battlefield),
            (3, ZoneKind::Graveyard),
            (2, ZoneKind::Graveyard),
            (3, ZoneKind::Battlefield),
            (2, ZoneKind::Battlefield),
            (4, ZoneKind::Battlefield),
            (5, ZoneKind::Graveyard),
            (6, ZoneKind::Graveyard),
        ]
        .into_iter()
        .map(|(index, zone)| PuzzleCard {
            definition: pack.catalog().cards[index].id,
            owner: player,
            zone,
            tapped: zone == ZoneKind::Battlefield,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect(),
    };
    let engine =
        MagicEngine::new_puzzle(MatchId(*b"craft-activated1"), [42; 32], pack, &setup).unwrap();
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let source = battlefield[0];
    let subject = InFlightSubject::ActivatedAbility(AbilityActivation {
        source,
        ability_ordinal: 0,
    });
    let recipe = CraftRecipe {
        materials: vec![CraftMaterial::NonlandWithActivatedAbility; 4],
        repeat_last: true,
        distinct_creature_types: false,
    };
    let candidates = pending(&engine, player, subject, &recipe, &StackChoices::default());
    assert_eq!(
        candidates.len(),
        5,
        "tapped, summoning-sick and unaffordable abilities still qualify"
    );
    assert!(!candidates.contains(&source));
    for count in [3, 4, 5] {
        let choices = StackChoices {
            ordered_objects: candidates[..count]
                .iter()
                .copied()
                .map(ObjectReference::Live)
                .collect(),
            ..StackChoices::default()
        };
        assert_eq!(
            satisfied(&engine, player, subject, &recipe, &choices),
            count >= 4
        );
    }
    let choices = StackChoices {
        ordered_objects: vec![ObjectReference::Live(candidates[0]); 4],
        ..StackChoices::default()
    };
    assert!(
        !satisfied(&engine, player, subject, &recipe, &choices),
        "one object cannot pay four slots"
    );
}
