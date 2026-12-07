use super::*;
use crate::game::query::TargetObservation;
use crate::{
    CardPack, MagicEngine,
    state::{StackChoices, TargetGroup, TargetOccurrenceId, TargetRef, TargetSpecId, ZoneKind},
};
use vizier_core::MatchId;

#[test]
fn legal_target_queries_keep_order_and_repetition_and_refuse_missing_restrictions() {
    let cards = include_str!("../../../../fixtures/cards/supported-playtest.jsonl")
        .lines()
        .filter(|line| {
            line.contains("\"name\":\"Mountain\"") || line.contains("\"name\":\"Lightning Bolt\"")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let pack = CardPack::from_json_lines(&cards).unwrap();
    let mountain = pack.id_for_name("Mountain").unwrap();
    let bolt = pack.id_for_name("Lightning Bolt").unwrap();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([43; 16]),
        [4; 32],
        pack,
        [
            (PlayerId(1), vec![mountain, bolt]),
            (PlayerId(2), vec![mountain, mountain]),
        ],
        2,
    )
    .unwrap();
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))));
    let source = *hand
        .iter()
        .find(|object| engine.card_definition(**object) == Some(bolt))
        .unwrap();
    let land = *hand
        .iter()
        .find(|object| engine.card_definition(**object) == Some(mountain))
        .unwrap();
    let ability = engine.spell_ability(source).unwrap();
    let selected = vec![
        TargetRef::Player(PlayerId(2)),
        TargetRef::Object(land),
        TargetRef::Player(PlayerId(1)),
        TargetRef::Player(PlayerId(2)),
    ];
    let mut choices = StackChoices {
        target_groups: vec![TargetGroup {
            occurrence: TargetOccurrenceId(7),
            restriction: TargetSpecId(1),
            targets: selected,
        }],
        ..StackChoices::default()
    };
    for invalid in [false, true] {
        if invalid {
            choices.target_groups.push(TargetGroup {
                occurrence: TargetOccurrenceId(9),
                restriction: TargetSpecId(0),
                targets: vec![],
            });
        }
        let queries = AbilityTargetQueries {
            observation: TargetObservation::default(),
            query: engine.rules_query(),
            ability: ability.id,
            groups: &ability.targets,
            choices: &choices,
            source_controller: PlayerId(1),
            source: ObjectReference::Live(source),
            variables: None,
        };
        let expected = vec![
            TargetRef::Player(PlayerId(2)),
            TargetRef::Player(PlayerId(1)),
            TargetRef::Player(PlayerId(2)),
        ];
        assert_eq!(
            queries.selected_legal_targets(ability.id),
            (!invalid).then_some(expected.clone())
        );
        assert_eq!(
            queries.selected_legal_targets_in_group(ability.id, 1),
            Some(expected)
        );
        assert_eq!(queries.selected_legal_targets_in_group(ability.id, 0), None);
    }
}
