use super::*;

pub(super) fn unfiltered_mass_damage_preserves_player_scope() {
    let all_creatures = include_str!("testdata/parse-mass-damage-all-creatures.mtg");
    for (source, players) in [
        (all_creatures.to_owned(), false),
        (
            all_creatures.replace("creature all;", "creature all and_players;"),
            true,
        ),
    ] {
        let input = parse_input(&source, "mass-damage-all.mtg").unwrap();
        let Some(proto::local_definition::Kind::Card(card)) = &input.definitions[0].kind else {
            panic!("mass-damage card");
        };
        let operation = &card.abilities[0].operations[0];
        assert_eq!(operation.operation_key, "deal_damage_each");
        assert_eq!(operation.operands.len(), 4);
        assert!(matches!(
            &operation.operands[2].kind,
            Some(proto::value::Kind::RuleKey(mode)) if mode == "all"
        ));
        assert!(matches!(
            operation.operands[3].kind,
            Some(proto::value::Kind::Boolean(value)) if value == players
        ));
    }
    for invalid in [
        "creature all opponents;",
        "artifact all;",
        "creature all and_players extra;",
    ] {
        assert!(
            parse_input(
                &all_creatures.replace("creature all;", invalid),
                "invalid-mass.mtg"
            )
            .is_err()
        );
    }
}

pub(super) fn assert_recipient_filters() {
    unfiltered_mass_damage_preserves_player_scope();
    for (source, path, keyword_mode) in [
        (
            MASS_DAMAGE_WITHOUT_KEYWORD,
            "mass-damage-without-keyword.mtg",
            "excluded_keyword",
        ),
        (
            MASS_DAMAGE_WITH_KEYWORD,
            "mass-damage-with-keyword.mtg",
            "required_keyword",
        ),
    ] {
        let input = parse_input(source, path).expect("parse mass damage");
        let operation = &input
            .definitions
            .iter()
            .find_map(|definition| match &definition.kind {
                Some(proto::local_definition::Kind::Card(card))
                    if card.name.starts_with("Generic") && !card.abilities.is_empty() =>
                {
                    Some(card)
                }
                _ => None,
            })
            .expect("mass-damage card")
            .abilities[0]
            .operations[0];
        assert_eq!(operation.operation_key, "deal_damage_each");
        assert!(operation.operands.iter().any(|operand| {
            matches!(
                operand.kind.as_ref(),
                Some(proto::value::Kind::RuleKey(value)) if value == keyword_mode
            )
        }));
        assert!(operation.operands.iter().any(|operand| {
            matches!(
                operand.kind.as_ref(),
                Some(proto::value::Kind::Keyword(value)) if value == "flying"
            )
        }));
    }
}
