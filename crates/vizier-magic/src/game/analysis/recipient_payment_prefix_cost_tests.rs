use super::*;

#[path = "recipient_payment_preview_cost_tests.rs"]
mod preview;

const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000711","name":"Sacrifice owner","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"{1}, Sacrifice two creatures: You gain 3 life."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000712","name":"Tap owner","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"{1}, Tap two untapped white creatures you control: You gain 3 life."}"#,
    "\n",
    r#"{"oracle_id":"3165fe8f-52d7-40f7-bb14-8f4300a564e6","name":"Night Soil","layout":"normal","mana_cost":"{1}{G}","type_line":"Enchantment","oracle_text":"{1}, Exile two creature cards from a single graveyard: Create a 1/1 green Saproling creature token."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000713","name":"Life owner","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"{1}, Pay 2 life: Draw a card."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000714","name":"Body","layout":"normal","mana_cost":"{W}","type_line":"Creature","power":"1","toughness":"1","oracle_text":""}"#,
    "\n",
    r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"{T}: Add {G}."}"#,
);

fn pack() -> CardPack {
    CardPack::from_json_lines(CARDS).expect("cost fixture pack")
}

fn quote_cost_picks(name: &str, taps: bool) {
    let mut fixture = Fixture::with_pack(pack(), &[], &[name, "Body", "Body", "Forest"]);
    let payment = fixture.activate(name);
    let view = fixture.view();
    let projected = view.view().payment.as_ref().expect("payment");
    assert_eq!(projected.sacrifices.len(), 2);
    let first_id = projected.sacrifices[0].id;
    let second_id = projected.sacrifices[1].id;
    let first_handle = AnalysisHandle(projected.sacrifices[0].object);
    let second_handle = AnalysisHandle(projected.sacrifices[1].object);
    let before = fixture.engine.serialization_record();
    let empty = fixture.quote(&[]).expect("empty");
    assert!(!empty.selected.additional_costs_complete);
    let first = fixture.quote(&[first_id]).expect("partial cost");
    assert!(!first.selected.additional_costs_complete);
    let exists = first
        .selected
        .after
        .permanents
        .iter()
        .find(|row| row.handle == first_handle);
    if taps {
        assert!(exists.expect("tapped permanent").tapped);
    } else {
        assert!(
            exists.is_none(),
            "sacrifice quote removes the selected object"
        );
    }
    let unselected = first
        .selected
        .after
        .permanents
        .iter()
        .find(|row| row.handle == second_handle)
        .expect("unselected");
    assert!(!unselected.tapped);
    assert!(
        first
            .next
            .iter()
            .find(|row| row.offer_id == first_id)
            .expect("duplicate row")
            .quote
            .is_err()
    );
    let complete = fixture
        .quote(&[first_id, second_id, projected.sources[0].id])
        .expect("complete prefix");
    assert!(complete.selected.additional_costs_complete);
    assert!(complete.selected.remaining.is_empty());
    assert_eq!(fixture.engine.serialization_record(), before);
    assert_eq!(
        fixture
            .quote(&[])
            .expect("undo")
            .selected
            .after
            .permanents
            .len(),
        empty.selected.after.permanents.len()
    );
    fixture.pay(
        &payment,
        crate::PaymentSelection {
            sources: vec![payment.sources[0]],
            sacrifices: payment.sacrifices.clone(),
            ..Default::default()
        },
    );
    let committed = fixture.engine.project(PlayerId(1));
    assert_eq!(
        committed.players[0].life, complete.selected.after.players[0].life,
        "ability remains on the stack"
    );
    assert_eq!(
        committed.battlefield.len(),
        complete.selected.after.permanents.len()
    );
    assert_eq!(
        committed
            .battlefield
            .iter()
            .filter(|row| row.tapped)
            .count(),
        complete
            .selected
            .after
            .permanents
            .iter()
            .filter(|row| row.tapped)
            .count()
    );
}

fn root_bound_buyback_cost_requires_an_explicit_sacrifice_pick() {
    let pack = CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000bc31","name":"Generic Buyback Payment Spell","layout":"normal","type_line":"Instant","mana_cost":"{1}","oracle_text":"Buyback—Sacrifice a land.\nYou gain 2 life.","keywords":["Buyback"]}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000bc32","name":"Generic Payment Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"{T}: Add {G}.","keywords":[],"produced_mana":["G"]}"#,
    ))
    .expect("generic buyback pack");
    let spell = pack
        .id_for_oracle("00000000-0000-4000-8000-00000000bc31")
        .expect("spell definition");
    let forest = pack
        .id_for_oracle("00000000-0000-4000-8000-00000000bc32")
        .expect("Forest definition");
    let card = |definition, zone| crate::PuzzleCard {
        definition,
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut fixture = Fixture::with_cards(
        pack,
        vec![
            card(spell, ZoneKind::Hand),
            card(forest, ZoneKind::Battlefield),
            card(forest, ZoneKind::Battlefield),
        ],
    );
    let cast = fixture.cast("Generic Buyback Payment Spell");
    let payment = fixture.elect_buyback(&cast);
    let view = fixture.view();
    let sacrifice_id = view
        .view()
        .payment
        .as_ref()
        .expect("payment view")
        .sacrifices
        .first()
        .map(|offer| offer.id)
        .expect("land sacrifice offer");

    assert!(fixture.plan(&[]).is_err(), "the extra choice stays manual");
    let empty = fixture.quote(&[]).expect("empty prefix");
    assert!(!empty.selected.additional_costs_complete);
    let selected = fixture
        .quote(&[sacrifice_id])
        .expect("explicit land sacrifice");
    assert!(selected.selected.additional_costs_complete);
    let plan = fixture
        .plan(&[sacrifice_id])
        .expect("complete payment plan")
        .plan
        .expect("payment available");
    let SimulationActionKind::Pay(selection) = &plan.decision.steps[0].kind else {
        panic!("whole payment");
    };
    assert_eq!(selection.sacrifices.len(), 1);
    assert_eq!(selection.sources.len(), 1);
    fixture.pay(
        &payment,
        crate::PaymentSelection {
            sources: vec![payment.sources[0]],
            sacrifices: vec![payment.sacrifices[0]],
            ..Default::default()
        },
    );
}

#[test]
fn partial_counted_sacrifices_quote_only_chosen_objects() {
    sacrifice_or_pay::assert_alternative_costs();
    quote_cost_picks("Sacrifice owner", false);
    root_bound_buyback_cost_requires_an_explicit_sacrifice_pick();
}

#[test]
fn partial_counted_taps_quote_only_chosen_objects() {
    quote_cost_picks("Tap owner", true);
}

#[test]
fn selected_counted_costs_are_mandatory_and_cannot_be_guessed_or_substituted() {
    for name in ["Sacrifice owner", "Tap owner"] {
        let mut fixture = Fixture::with_pack(pack(), &[], &[name, "Body", "Body", "Forest"]);
        let payment = fixture.activate(name);
        let view = fixture.view();
        let picks = &view.view().payment.as_ref().expect("payment").sacrifices;
        let before = fixture.engine.serialization_record();
        assert!(
            fixture.plan(&[]).is_err(),
            "additional choices stay explicit"
        );
        assert!(
            fixture.plan(&[picks[0].id]).is_err(),
            "cannot invent the second creature"
        );
        let plan = fixture
            .plan(&[picks[1].id, picks[0].id])
            .expect("complete chosen costs")
            .plan
            .expect("payment");
        let SimulationActionKind::Pay(selection) = &plan.decision.steps[0].kind else {
            panic!("whole Pay");
        };
        assert_eq!(
            selection.sacrifices,
            vec![
                AnalysisHandle(picks[1].object),
                AnalysisHandle(picks[0].object)
            ]
        );
        assert_eq!(
            selection.sources.len(),
            1,
            "complete mana after chosen costs"
        );
        assert_eq!(fixture.engine.serialization_record(), before);
        fixture.pay(
            &payment,
            crate::PaymentSelection {
                sources: vec![payment.sources[0]],
                sacrifices: payment.sacrifices.clone(),
                ..Default::default()
            },
        );
    }
}

#[test]
fn graveyard_exile_prefix_uses_one_graveyard_and_does_not_mutate_the_host() {
    let mut fixture = Fixture::with_zones(
        pack(),
        &[
            ("Night Soil", PlayerId(1), ZoneKind::Battlefield),
            ("Forest", PlayerId(1), ZoneKind::Battlefield),
            ("Body", PlayerId(1), ZoneKind::Graveyard),
            ("Body", PlayerId(1), ZoneKind::Graveyard),
            ("Body", PlayerId(2), ZoneKind::Graveyard),
        ],
    );
    let payment = fixture.activate("Night Soil");
    let view = fixture.view();
    let projected = view.view().payment.as_ref().expect("payment");
    let own_handles: Vec<_> = view
        .view()
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Graveyard && zone.owner == Some(PlayerId(1)))
        .expect("own graveyard")
        .cards
        .iter()
        .map(|card| card.handle)
        .collect();
    let own: Vec<_> = projected
        .sacrifices
        .iter()
        .filter(|row| own_handles.contains(&row.object))
        .collect();
    let foreign = projected
        .sacrifices
        .iter()
        .find(|row| !own_handles.contains(&row.object))
        .expect("opponent offer");
    let before = fixture.engine.serialization_record();
    let one = fixture.quote(&[own[0].id]).expect("one exile");
    assert!(!one.selected.additional_costs_complete);
    let exile = one
        .selected
        .after
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Exile)
        .expect("exile");
    assert_eq!(exile.count, 1);
    assert!(
        one.next
            .iter()
            .find(|row| row.offer_id == foreign.id)
            .expect("foreign row")
            .quote
            .is_err()
    );
    assert!(fixture.quote(&[own[0].id, foreign.id]).is_err());
    let two = fixture.quote(&[own[0].id, own[1].id]).expect("two exiles");
    assert!(two.selected.additional_costs_complete);
    assert_eq!(fixture.engine.serialization_record(), before);
    let own_objects: Vec<_> = fixture
        .engine
        .objects_in(
            fixture
                .engine
                .location(ZoneKind::Graveyard, Some(PlayerId(1))),
        )
        .to_vec();
    fixture.pay(
        &payment,
        crate::PaymentSelection {
            sources: vec![payment.sources[0]],
            sacrifices: own_objects,
            ..Default::default()
        },
    );
    let committed = fixture.engine.project(PlayerId(1));
    assert_eq!(
        committed
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Exile)
            .expect("exile")
            .count,
        2
    );
}

#[test]
fn automatic_life_cost_is_quoted_even_when_no_object_is_selected() {
    let mut fixture = Fixture::with_pack(pack(), &[], &["Life owner", "Forest"]);
    let payment = fixture.activate("Life owner");
    let before = fixture.engine.serialization_record();
    let empty = fixture.quote(&[]).expect("life cost");
    assert_eq!(empty.selected.after.players[0].life, 18);
    assert!(empty.selected.additional_costs_complete);
    let view = fixture.view();
    let id = view.view().payment.as_ref().expect("payment").sources[0].id;
    let selected = fixture.quote(&[id]).expect("with mana");
    assert_eq!(selected.selected.after.players[0].life, 18);
    assert_eq!(fixture.engine.serialization_record(), before);
    fixture.pay(
        &payment,
        crate::PaymentSelection {
            sources: vec![payment.sources[0]],
            ..Default::default()
        },
    );
    assert_eq!(fixture.engine.project(PlayerId(1)).players[0].life, 18);
}

#[path = "recipient_payment_sacrifice_or_pay_tests.rs"]
mod sacrifice_or_pay;
