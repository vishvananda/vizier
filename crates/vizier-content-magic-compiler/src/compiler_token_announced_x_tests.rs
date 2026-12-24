use crate::{ReminderPolicy, RulesTextRenderer};

const ENTREAT: &str = include_str!("testdata/entreat-the-angels-exact.jsonl");

#[test]
fn printed_entreat_binds_announced_x_only_to_the_token_count() {
    let rules = crate::default_ruleset().unwrap();
    let compiled = crate::compile_oracle_fixture(ENTREAT.trim(), &rules)
        .unwrap_or_else(|error| panic!("complete Entreat printing: {error:?}"));
    assert!(compiled.abilities[0].display.is_some());
    assert_eq!(
        compiled.abilities[0]
            .program
            .parameters
            .iter()
            .filter(|r| r.value_type == vizier_rules::ValueType::Int)
            .count(),
        1
    );
    let ability = &compiled.abilities[0];
    let x = ability
        .program
        .parameters
        .iter()
        .find(|parameter| parameter.value_type == vizier_rules::ValueType::Int)
        .expect("announced X parameter");
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::CreateToken,
            inputs,
        } if inputs.len() == 3 && inputs[2] == *x
    )));
    let tokens: Vec<_> = ability.referenced_tokens().collect();
    assert_eq!(tokens.len(), 1);
    assert_eq!((tokens[0].power, tokens[0].toughness), (4, 4));
    assert_eq!(tokens[0].subtypes, ["Angel"]);
    assert_eq!(tokens[0].colors, [crate::ManaColor::White]);
    assert!(tokens[0].keywords.contains(&crate::GrantedKeyword::Flying));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
    let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
    let rendered =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(
        rendered.plain_text(&catalog).unwrap(),
        "Create X 4/4 white Angel creature tokens with flying.\nMiracle {X}{W}{W}"
    );
    let artifact = crate::compile_oracle_fixture_artifact(ENTREAT.trim(), &evidence).unwrap();
    let decoded = crate::load_cardpack(&artifact).unwrap();
    let decoded_text = RulesTextRenderer::new(&decoded.catalog, ReminderPolicy::None)
        .render_card(decoded.catalog.cards[0].id)
        .plain_text(&decoded.catalog)
        .unwrap();
    assert_eq!(decoded_text, rendered.plain_text(&catalog).unwrap());
    assert_eq!(crate::encode_cardpack(&decoded).unwrap(), artifact);
}
