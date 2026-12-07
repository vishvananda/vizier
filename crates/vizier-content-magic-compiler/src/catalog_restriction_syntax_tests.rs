//! Card-wide restrictions retain the face that supplied each clause.
use super::*;
use crate::{CardCastingRestriction, CardDeckRestriction, default_ruleset};
const FIXTURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/registered-card-restrictions.jsonl"
));
fn compile(source: &str) -> CompiledCard {
    crate::compile_oracle_fixture(source, &default_ruleset().unwrap())
        .unwrap_or_else(|error| panic!("{source}: {error:?}"))
}
fn cards() -> Vec<CompiledCard> {
    FIXTURE.lines().map(compile).collect()
}
fn catalog(cards: Vec<CompiledCard>) -> DefinitionCatalog {
    let ruleset = crate::ruleset_for_cards(&default_ruleset().unwrap(), &cards).unwrap();
    crate::build_catalog(cards, &ruleset).unwrap()
}
#[test]
fn restriction_fixture_binds_every_supported_value_and_retained_evidence() {
    crate::compiler_lieutenant::tests::commander_guards_roundtrip_and_render_from_typed_programs();
    crate::compiler_deck_copies::tests::only_exact_unconditional_self_named_permission_is_recognized();
    crate::compiler_deck_copies::tests::permission_roundtrips_hashes_and_renders_from_catalog_metadata();
    crate::compiler_commander::tests::permissions_survive_artifact_roundtrip_and_render_from_typed_metadata();
    let input = cards();
    let expected = [
        CardCastingRestriction::OpponentTurnBeforeAttackers,
        CardCastingRestriction::DeclareBlockersStep,
        CardCastingRestriction::CombatBeforeBlockers,
        CardCastingRestriction::CombatOnYourTurnBeforeBlockers,
        CardCastingRestriction::BeforeCombatDamage,
        CardCastingRestriction::DeclareAttackersStep,
        CardCastingRestriction::BeforeBlockers,
        CardCastingRestriction::OpponentUpkeep,
        CardCastingRestriction::ControlledSnowLand,
        CardCastingRestriction::NoPermanentNamedOnBattlefield,
    ];
    for (index, card) in input.iter().enumerate() {
        assert_eq!(card.frame_syntax.len(), 1);
        let origin = &card.frame_syntax[0];
        let source = origin.value();
        assert_eq!((source.face_index, source.clause_index), (0, 1));
        assert_eq!(source.source_start, "Draw a card.\n".len());
        assert_eq!(
            origin.identity().fixtures,
            ["fixtures/cards/registered-card-restrictions.jsonl"]
        );
        if let Some(restriction) = expected.get(index) {
            assert_eq!(
                source.subject,
                FrameSyntaxSubject::CastingRestriction(*restriction)
            );
            assert_eq!(
                origin.identity().id,
                if index == 9 {
                    "mtg.frame.casting-restriction.named"
                } else {
                    "mtg.frame.casting-restriction.canonical"
                }
            );
        } else {
            assert_eq!(
                source.subject,
                FrameSyntaxSubject::DeckRestriction(CardDeckRestriction::RequiresAnte)
            );
            assert_eq!(origin.identity().id, "mtg.frame.deck-restriction.ante");
        }
        let mut plain = card.clone();
        plain.frame_syntax.clear();
        assert_eq!(
            plain.structured_evidence_hash(),
            card.structured_evidence_hash()
        );
        assert!(crate::draft_evidence(&[plain]).is_err());
        crate::draft_evidence(std::slice::from_ref(card)).unwrap();
    }
    let admitted = crate::compile_catalog(
        &default_ruleset().unwrap(),
        input.clone(),
        None,
        crate::CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    assert_eq!(admitted.frame_syntax.records.len(), 12);
    assert_eq!(admitted.catalog, catalog(input.clone()));
    let evidence = crate::draft_evidence(&input).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(FIXTURE, &evidence).unwrap();
    assert_eq!(
        crate::encode_cardpack(&crate::load_cardpack(&bytes).unwrap()).unwrap(),
        bytes
    );
}
#[test]
fn restriction_bindings_refuse_missing_or_replaced_card_fields() {
    let input = cards();
    let original = catalog(input.clone());
    for index in [0, 10] {
        let mut changed = original.clone();
        if index == 0 {
            changed.cards[index].casting_restrictions.clear();
            changed.cards[index]
                .casting_restrictions
                .insert(CardCastingRestriction::ControlledSnowLand);
        } else {
            changed.cards[index].deck_restrictions.clear();
        }
        assert!(bind(prepare(&input).unwrap(), &changed).is_err());
        let mut source = input.clone();
        source[index].card.casting_restrictions.clear();
        source[index].card.deck_restrictions.clear();
        assert!(prepare(&source).is_err());
    }
    let altered = compile(&FIXTURE.lines().next().unwrap().replace(
        "during an opponent's turn, before attackers are declared",
        "if you control a snow land",
    ));
    let admitted = catalog(vec![altered]);
    assert!(bind(prepare(&input[..1]).unwrap(), &admitted).is_err());
}
#[test]
fn split_face_restrictions_keep_source_order_and_card_ownership() {
    let clause = "Cast this spell only if you control a snow land.";
    let mut source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-0000000000ef",
        "name": "Left // Right", "layout": "split", "card_faces": [
            {"name": "Left", "type_line": "Instant", "mana_cost": "{U}", "oracle_text": format!("{clause}\nDraw a card.")},
            {"name": "Right", "type_line": "Instant", "mana_cost": "{U}", "oracle_text": "Draw a card.\nRemove this card from your deck before playing if you're not playing for ante."},
        ],
    });
    let failure = crate::compile_oracle_fixture(&source.to_string(), &default_ruleset().unwrap())
        .expect_err("cast restriction needs a face-local field");
    assert!(failure.diagnostics.iter().any(|diagnostic| {
        diagnostic.face == Some(0)
            && diagnostic.detail == "casting restriction requires a face-local catalog field"
    }));

    source["card_faces"][0]["oracle_text"] = "Kicker {2}\nDraw a card.".into();
    let card = compile(&source.to_string());
    assert!(card.kicker_costs[0].is_some());
    assert_eq!(card.card.deck_restrictions.len(), 1);
    let pending = prepare(std::slice::from_ref(&card)).unwrap();
    let admitted = catalog(vec![card]);
    let bound = bind(pending, &admitted).unwrap();
    assert_eq!(bound.records.len(), 2);
    assert_eq!(
        bound
            .records
            .iter()
            .map(|record| (
                record.subject.source.face_index,
                record.subject.source.clause_index
            ))
            .collect::<Vec<_>>(),
        [(0, 0), (1, 1)]
    );
    assert!(
        bound
            .records
            .iter()
            .all(|record| record.subject.card == bound.records[0].subject.card)
    );
    assert_ne!(bound.records[0].subject.face, bound.records[1].subject.face);
    let mut wrong_face = bound.records[1].subject.clone();
    wrong_face.face = bound.records[0].subject.face;
    assert!(project(&admitted, &wrong_face).is_none());
}
#[test]
fn restriction_near_misses_refuse_and_structured_rules_claim_no_parsed_origin() {
    crate::compiler_commander::tests::recognizes_only_the_sources_unconditional_permission();
    for (index, from, to) in [
        (
            0,
            "before attackers are declared.",
            "after attackers are declared.",
        ),
        (9, "named Restriction Probe 9", "named Some Other Card"),
        (10, "Remove this card", "Remove some card"),
        (
            11,
            "playing for ante.",
            "playing for ante. Then draw a card.",
        ),
    ] {
        let source = FIXTURE.lines().nth(index).unwrap().replace(from, to);
        assert!(crate::compile_oracle_fixture(&source, &default_ruleset().unwrap()).is_err());
    }
    let mut ast = crate::compiler_draw::controller_draw_spell(1).0;
    let crate::AbilityAst::SpellEffects(ref mut spell) = ast else {
        panic!("expected spell")
    };
    spell.casting_restriction = Some(CardCastingRestriction::ControlledSnowLand);
    let mut source: crate::CardSource =
        serde_json::from_str(FIXTURE.lines().next().unwrap()).unwrap();
    source.oracle_text = None;
    let card = crate::compile_structured_card(
        source,
        &[crate::StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast,
        }],
        &default_ruleset().unwrap(),
    )
    .unwrap();
    assert!(
        card.card
            .casting_restrictions
            .contains(&CardCastingRestriction::ControlledSnowLand)
    );
    assert!(card.frame_syntax.is_empty());
    assert!(
        card.abilities
            .iter()
            .all(|ability| ability.syntax_origin.is_none())
    );
    let admitted = catalog(vec![card.clone()]);
    assert!(
        bind(prepare(&[card]).unwrap(), &admitted)
            .unwrap()
            .records
            .is_empty()
    );
}
