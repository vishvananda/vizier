use super::*;
use crate::ManaAbilityActivation;

#[test]
fn selected_snow_reward_rebinds_with_the_payment_source() {
    const SPELL: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000b7aa","name":"Blue Payment Witness","layout":"normal","mana_cost":"{U}","type_line":"Creature","oracle_text":"","power":"1","toughness":"1"}"#;
    let island_card = PAID_ISLAND_CARD
        .replace("Land — Island", "Snow Land — Island")
        .replace("{1}, {T}:", "{T}:");
    let pack = CardPack::from_json_lines(&format!("{island_card}\n{SNOWFALL_CARD}\n{SPELL}"))
        .expect("pack with optional snow mana");
    let payer = PlayerId(1);
    let island = pack.id_for_name("Paid Island").unwrap();
    let snowfall = pack.id_for_name("Test Snowfall").unwrap();
    let spell = pack.id_for_name("Blue Payment Witness").unwrap();
    let mut live = MagicEngine::new_puzzle(
        MatchId([183; 16]),
        [183; 32],
        pack.clone(),
        &crate::PuzzleSetup {
            life: [20, 20],
            cards: [
                (island, payer, ZoneKind::Battlefield),
                (snowfall, PlayerId(2), ZoneKind::Battlefield),
                (spell, payer, ZoneKind::Hand),
            ]
            .into_iter()
            .map(|(definition, owner, zone)| crate::PuzzleCard {
                definition,
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect(),
        },
    )
    .expect("puzzle");
    let find = |definition, zone, owner| {
        live.objects_in(live.location(zone, owner))
            .iter()
            .copied()
            .find(|object| live.card_definition(*object) == Some(definition))
            .unwrap()
    };
    let island = find(island, ZoneKind::Battlefield, None);
    let spell = find(spell, ZoneKind::Hand, Some(payer));
    let outcome = live.submit(
        meta(&live, payer, 1),
        MagicCommand::CastSpell { object: spell },
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    let activation = ManaAbilityActivation {
        source: island,
        ability_ordinal: 0,
        mana_kind: None,
        sacrifice: None,
        counters_removed: None,
    };
    let offered = live
        .optional_triggered_mana_selections(activation)
        .expect("reward choices");
    assert_eq!(
        offered
            .iter()
            .map(|reward| reward.amount.get())
            .collect::<Vec<_>>(),
        [1, 2]
    );
    live.stage_payment_source_with_rewards(activation, (&offered[..1]).into())
        .unwrap_or_else(|refusal| panic!("choose one blue: {:?}", refusal.outcome()));
    let graph = live.semantic_reference_graph(payer).expect("payer graph");
    let pending = graph.pending_payment.as_ref().expect("payment");
    assert_eq!(pending.selected_mana_rewards.len(), 1);
    assert_eq!(
        pending.selected_mana_rewards.values().next().unwrap()[0]
            .amount
            .get(),
        1
    );
    let truth = truth(&live, &graph);
    let mut forged = graph.clone();
    forged
        .pending_payment
        .as_mut()
        .unwrap()
        .selected_mana_rewards
        .values_mut()
        .next()
        .unwrap()[0]
        .amount = 3_u32.try_into().unwrap();
    assert!(
        MagicEngine::from_semantic_graph_with_bindings(
            MatchId([184; 16]),
            [184; 32],
            pack.clone(),
            &forged,
            &truth,
        )
        .is_err()
    );
    let (mut root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([185; 16]),
        [185; 32],
        pack,
        &graph,
        &truth,
    )
    .expect("independent root");
    assert_eq!(root.semantic_reference_graph(payer).unwrap(), graph);
    for engine in [&mut live, &mut root] {
        let payment = engine.pending_payment().expect("staged payment");
        let outcome = engine.submit(
            meta(engine, payer, 1),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection::default()),
            },
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        let mana = &engine.player(payer).unwrap().mana;
        assert_eq!(mana.len(), 1);
        assert_eq!(mana[0].amount.get(), 1);
        assert_eq!(
            mana[0].restrictions[0].definition(),
            Some(vizier_content_magic::ManaSpendRestrictionDefinition::PayCumulativeUpkeep,)
        );
    }
}
