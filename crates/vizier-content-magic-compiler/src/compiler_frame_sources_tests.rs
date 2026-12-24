use crate::{
    CardCompilerInput, CatalogCompilationError, CatalogRulesTextPolicy, CompiledCard, FrameSource,
    FrameSyntaxSubject, ManaSymbol, compile_catalog, compile_oracle_fixture, default_ruleset,
};
const FIXTURES: [&str; 8] = [
    include_str!("../../../fixtures/cards/registered-frame-costs.jsonl"),
    include_str!("../../../fixtures/cards/registered-keyword-procedures.jsonl"),
    include_str!("../../../fixtures/cards/registered-card-restrictions.jsonl"),
    include_str!("../../../fixtures/cards/registered-splice-sneak-disturb.jsonl"),
    include_str!("../../../fixtures/cards/registered-keyword-metadata.jsonl"),
    include_str!("../../../fixtures/cards/registered-parameterized-keywords.jsonl"),
    include_str!("../../../fixtures/cards/foundation-converted-cast.jsonl"),
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000011d","name":"Compound keyword probe","layout":"normal","type_line":"Creature","oracle_text":"Flying, haste, vigilance, trample, toxic 2","power":"2","toughness":"2"}"#,
];
fn compile(source: &str) -> CompiledCard {
    compile_oracle_fixture(source, &default_ruleset().unwrap()).unwrap()
}
fn refused(card: CompiledCard) {
    assert!(card.validate_frame_sources().is_err());
    let rules = default_ruleset().unwrap();
    for policy in [
        CatalogRulesTextPolicy::RequireComplete,
        CatalogRulesTextPolicy::AllowSyntheticOverlay,
    ] {
        assert!(
            matches!(compile_catalog(&rules, vec![card.clone()], None, policy),
            Err(CatalogCompilationError::Compilation(errors))
                if errors.diagnostics.iter().any(|d| d.reason == crate::UnsupportedReason::InvalidSource))
        );
    }
    let empty = compile_catalog(
        &rules,
        vec![],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap();
    assert!(matches!(
        crate::extend_catalog(&empty.catalog, &empty.ruleset, vec![card.clone()]),
        Err(CatalogCompilationError::Compilation(_))
    ));
    assert!(crate::draft_evidence(&[card]).is_err());
}
fn erase(card: &mut CompiledCard, source: &FrameSource) {
    use FrameSyntaxSubject as S;
    let face = &mut card.card.faces[source.face_index];
    match &source.subject {
        S::Keyword(word) | S::KeywordMetadata(word) => card.card.keywords.retain(|v| v != word),
        S::CastingRestriction(value) => {
            card.card.casting_restrictions.remove(value);
        }
        S::DeckRestriction(value) => {
            card.card.deck_restrictions.remove(value);
        }
        S::BestowCost => face.bestow_cost = None,
        S::BuybackCost => face.buyback = None,
        S::KickerCost => card.kicker_costs[source.face_index] = None,
        S::FlashbackCost => face.flashback_cost = None,
        S::HarmonizeCost => face.harmonize_cost = None,
        S::FreerunningCost => face.freerunning_cost = None,
        S::ProwlCost => face.prowl_cost = None,
        S::SpectacleCost => face.spectacle_cost = None,
        S::Mayhem => face.mayhem = None,
        S::DisturbCost => face.disturb_cost = None,
        S::ConvertedCastCost => face.converted_cast_cost = None,
        S::SneakCost => face.sneak_cost = None,
        S::Gift => face.gift = None,
        S::SpliceCost(index) => {
            face.splice.remove(*index);
        }
        S::EscapeCost => face.escape = None,
        S::EvokeCost => {
            face.evoke_cost = None;
            face.evoke_exile_color = None;
        }
        S::MadnessCost => face.madness_cost = None,
        S::MiracleCost => face.miracle_cost = None,
        S::GraveyardDiscardPermission => face.graveyard_discard_permission = false,
        S::SuspendCost => face.suspend = None,
        S::MutateCost => face.mutate = None,
        S::MutateGraveyardPermission => face.mutate.as_mut().unwrap().from_graveyard = false,
        S::PartnerWith(_) => card.card.partner_with = None,
    }
    card.frame_syntax.retain(|r| {
        r.value().subject != source.subject || r.value().face_index != source.face_index
    });
}
fn change_value(card: &mut CompiledCard, source: &FrameSource) -> bool {
    use FrameSyntaxSubject as S;
    let face = &mut card.card.faces[source.face_index];
    match &source.subject {
        S::Keyword(_)
        | S::KeywordMetadata(_)
        | S::CastingRestriction(_)
        | S::DeckRestriction(_) => return false,
        S::BestowCost => face
            .bestow_cost
            .as_mut()
            .unwrap()
            .symbols
            .push(ManaSymbol::Generic(1)),
        S::BuybackCost => face.buyback.as_mut().unwrap().additional_costs.push(
            crate::AdditionalCostSpec::PayLife(crate::NumberExpr::Constant(2)),
        ),
        S::KickerCost => card.kicker_costs[source.face_index]
            .as_mut()
            .unwrap()
            .mana_cost
            .symbols
            .push(ManaSymbol::Generic(1)),
        S::FlashbackCost => face
            .flashback_cost
            .as_mut()
            .unwrap()
            .symbols
            .push(ManaSymbol::Generic(1)),
        S::HarmonizeCost => face
            .harmonize_cost
            .as_mut()
            .unwrap()
            .symbols
            .push(ManaSymbol::Generic(1)),
        S::FreerunningCost => {
            face.freerunning_cost = Some(crate::ManaCostExpr {
                symbols: vec![ManaSymbol::Generic(99)],
            });
        }
        S::ProwlCost => {
            face.prowl_cost = Some(crate::ManaCostExpr {
                symbols: vec![ManaSymbol::Generic(99)],
            });
        }
        S::SpectacleCost => {
            face.spectacle_cost = Some(crate::ManaCostExpr {
                symbols: vec![ManaSymbol::Generic(99)],
            });
        }
        S::Mayhem => {
            face.mayhem.as_mut().unwrap().mana_cost = Some(crate::ManaCostExpr {
                symbols: vec![ManaSymbol::Generic(99)],
            });
        }
        S::DisturbCost => face
            .disturb_cost
            .as_mut()
            .unwrap()
            .symbols
            .push(ManaSymbol::Generic(1)),
        S::ConvertedCastCost => face
            .converted_cast_cost
            .as_mut()
            .unwrap()
            .symbols
            .push(ManaSymbol::Generic(1)),
        S::SneakCost => face
            .sneak_cost
            .as_mut()
            .unwrap()
            .symbols
            .push(ManaSymbol::Generic(1)),
        S::Gift => {
            face.gift = Some(if face.gift == Some(crate::GiftKind::Card) {
                crate::GiftKind::Food
            } else {
                crate::GiftKind::Card
            });
        }
        S::SpliceCost(index) => face.splice[*index]
            .mana_cost
            .symbols
            .push(ManaSymbol::Generic(1)),
        S::EscapeCost => face.escape.as_mut().unwrap().exile_count += 1,
        S::EvokeCost => {
            if face.evoke_exile_color.is_some() {
                face.evoke_exile_color = Some(crate::ManaColor::Blue);
            } else {
                face.evoke_cost
                    .as_mut()
                    .unwrap()
                    .symbols
                    .push(ManaSymbol::Generic(1));
            }
        }
        S::MadnessCost => face
            .madness_cost
            .as_mut()
            .unwrap()
            .symbols
            .push(ManaSymbol::Generic(1)),
        S::MiracleCost => face
            .miracle_cost
            .as_mut()
            .unwrap()
            .symbols
            .push(ManaSymbol::Generic(1)),
        S::GraveyardDiscardPermission => face.graveyard_discard_permission = false,
        S::SuspendCost => face.suspend.as_mut().unwrap().time_counters += 1,
        S::MutateCost => face
            .mutate
            .as_mut()
            .unwrap()
            .mana_cost
            .symbols
            .push(ManaSymbol::Generic(1)),
        S::MutateGraveyardPermission => face.mutate.as_mut().unwrap().from_graveyard = false,
        S::PartnerWith(_) => card.card.partner_with = Some("Another Partner".to_owned()),
    }
    true
}

#[test]
fn owned_frame_obligations_survive_field_and_receipt_erasure() {
    let mut checked = 0;
    for line in FIXTURES.into_iter().flat_map(str::lines) {
        let original = compile(line);
        crate::draft_evidence(std::slice::from_ref(&original)).unwrap();
        for origin in &original.frame_syntax {
            let mut changed = original.clone();
            erase(&mut changed, origin.value());
            assert_eq!(changed.abilities, original.abilities);
            refused(changed);
            checked += 1;
        }
        // A node declaration binds its keyword as a frame receipt does.
        for (_, keyword) in original.declared_keywords() {
            let mut changed = original.clone();
            changed.card.keywords.retain(|listed| listed != keyword);
            refused(changed);
            checked += 1;
        }
    }
    assert!(
        checked >= 50,
        "cover costs, restrictions and keyword paths: {checked}"
    );
}

#[test]
fn owned_frame_obligations_bind_exact_values_under_unchanged_receipts() {
    let mut checked = 0;
    for line in FIXTURES.into_iter().flat_map(str::lines) {
        let original = compile(line);
        for origin in &original.frame_syntax {
            if origin.value().subject == FrameSyntaxSubject::KickerCost {
                let mut changed = original.clone();
                let cost = changed.kicker_costs[origin.value().face_index]
                    .as_mut()
                    .unwrap();
                cost.repeatable = !cost.repeatable;
                assert_eq!(changed.frame_syntax, original.frame_syntax);
                refused(changed);
            }
            let mut changed = original.clone();
            if !change_value(&mut changed, origin.value()) {
                continue;
            }
            assert_eq!(changed.frame_syntax, original.frame_syntax);
            assert_eq!(changed.abilities, original.abilities);
            refused(changed);
            checked += 1;
        }
    }
    assert_eq!(checked, 22);
}

#[test]
fn owned_frame_obligations_require_unique_ordered_source_occurrences() {
    let mut source: serde_json::Value =
        serde_json::from_str(FIXTURES[2].lines().nth(9).unwrap()).unwrap();
    let text = source["oracle_text"].as_str().unwrap();
    let mut duplicate = source.clone();
    duplicate["oracle_text"] = format!("{text}\n{}", text.lines().last().unwrap()).into();
    let error =
        compile_oracle_fixture(&duplicate.to_string(), &default_ruleset().unwrap()).unwrap_err();
    assert!(
        error
            .diagnostics
            .iter()
            .any(|diagnostic| { diagnostic.reason == crate::UnsupportedReason::UnsupportedSyntax })
    );
    source["oracle_text"] = format!(
        "{text}\nRemove this card from your deck before playing if you're not playing for ante."
    )
    .into();
    let original = compile(&source.to_string());
    assert_eq!(original.frame_syntax.len(), 2);
    for mutation in 0..5 {
        let mut changed = original.clone();
        match mutation {
            0 => {
                changed.frame_syntax.remove(0);
            }
            1 => changed.frame_syntax.swap(0, 1),
            2 => changed.frame_syntax[1] = changed.frame_syntax[0].clone(),
            3 => {
                changed.frame_syntax[0] = changed.frame_syntax[0].clone().map(|mut value| {
                    value.source_start += 1;
                    value
                });
            }
            4 => changed.frame_syntax.push(changed.frame_syntax[0].clone()),
            _ => unreachable!(),
        }
        assert_eq!(
            changed.card.casting_restrictions,
            original.card.casting_restrictions
        );
        refused(changed);
    }
    // An unclaimed imported frame stays origin-free; injected valid claims fail.
    let mut source: crate::CardSource =
        serde_json::from_str(FIXTURES[0].lines().next().unwrap()).unwrap();
    source.oracle_text = None;
    source.keywords.clear();
    let mut unclaimed = CardCompilerInput::Oracle(source)
        .compile(&default_ruleset().unwrap())
        .unwrap();
    let donor = compile(FIXTURES[0].lines().next().unwrap());
    unclaimed.card.faces[0].bestow_cost = donor.card.faces[0].bestow_cost.clone();
    unclaimed.frame_syntax = donor.frame_syntax;
    refused(unclaimed);
}

#[test]
fn gift_frame_retains_its_kind_and_source_obligation() {
    let card = compile(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009174","name":"Generic Offering","layout":"normal","mana_cost":"{1}","type_line":"Instant","oracle_text":"Gift a card\nDraw a card."}"#,
    );
    let source = card
        .frame_syntax
        .iter()
        .find(|r| r.value().subject == FrameSyntaxSubject::Gift)
        .unwrap()
        .value()
        .clone();
    let mut erased = card.clone();
    erase(&mut erased, &source);
    refused(erased);
    let mut changed = card;
    assert!(change_value(&mut changed, &source));
    refused(changed);
}
