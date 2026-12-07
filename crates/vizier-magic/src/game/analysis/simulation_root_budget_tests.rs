//! Exact permitted decision 428 from the frozen V8 shuffled duel; no live state.

use super::*;
use vizier_content_magic::{CardDefId, ManaColor};

fn known(handle: u64, definition: u32, owner: PlayerId) -> AnalysisKnownCard {
    AnalysisKnownCard {
        handle: AnalysisHandle(handle),
        definition: CardDefId::from_index(definition),
        owner,
    }
}

fn captured_root(pack: &CardPack) -> SimulationObservation {
    let one = PlayerId(1);
    let two = PlayerId(2);
    let mut observation = captured_payment(pack);
    observation.viewer = two;
    for entry in &mut observation.players {
        let own = entry.id == two;
        entry.life = if own { 4 } else { 15 };
        entry.lands_played = i64::from(own);
        entry.cards_drawn = i64::from(own);
        entry.spells_cast = 0;
        entry.floating_mana = [0; 6];
        entry.known_mana_order = own.then(Vec::new);
    }
    observation.timing.ordinal = 16;
    observation.timing.active_player = two;
    observation.timing.priority_holder = Some(two);
    observation.payment = None;
    let facts = [
        (1, 2),
        (4, 1),
        (4, 1),
        (4, 2),
        (4, 2),
        (4, 2),
        (5, 1),
        (5, 1),
        (5, 1),
        (5, 2),
        (6, 1),
        (6, 2),
        (6, 2),
        (6, 2),
        (7, 1),
        (7, 1),
    ];
    observation.battlefield = facts
        .into_iter()
        .enumerate()
        .map(|(index, (definition, owner))| {
            let handle = u64::try_from(index).unwrap() + 1;
            let mut card = land(
                handle,
                CardDefId::from_index(definition),
                PlayerId(owner),
                handle >= 15,
                handle != 4,
            );
            if definition == 1 || definition == 7 {
                card.facts.power = Some(if definition == 1 { 2 } else { 3 });
                card.facts.toughness = Some(if definition == 1 { 2 } else { 5 });
                card.facts.colors = vec![ManaColor::Green];
            }
            card
        })
        .collect();
    let mut first_graveyard = zone(
        ZoneKind::Graveyard,
        Some(one),
        3,
        vec![known(21, 2, one), known(22, 2, one), known(23, 3, one)],
    );
    first_graveyard.positions = [23, 21, 22]
        .into_iter()
        .enumerate()
        .map(|(index, handle)| SimulationKnownPosition {
            index: u32::try_from(index).unwrap(),
            card: AnalysisHandle(handle),
        })
        .collect();
    observation.zones = vec![
        zone(ZoneKind::Library, Some(one), 26, Vec::new()),
        zone(ZoneKind::Library, Some(two), 25, Vec::new()),
        zone(ZoneKind::Hand, Some(one), 3, Vec::new()),
        zone(
            ZoneKind::Hand,
            Some(two),
            4,
            vec![
                known(17, 0, two),
                known(18, 6, two),
                known(19, 9, two),
                known(20, 9, two),
            ],
        ),
        first_graveyard,
        zone(
            ZoneKind::Graveyard,
            Some(two),
            3,
            vec![known(24, 2, two), known(25, 3, two), known(26, 7, two)],
        ),
        zone(ZoneKind::Stack, None, 0, Vec::new()),
        zone(ZoneKind::Exile, None, 0, Vec::new()),
    ];
    observation
}

#[test]
fn simulation_captured_root_budget_stop_retains_a_scored_action() {
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/targeted-spells.vzc"
    )))
    .unwrap();
    let observation = captured_root(&pack);
    assert_eq!(
        format!("{observation:#?}"),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/analysis/root-budget-428-observation.txt"
        ))
        .trim_end()
    );
    let observed = ObservedSimulationPosition::import(pack.clone(), observation.clone()).unwrap();
    let mut seed = [17; 32];
    seed[..4].copy_from_slice(&2_u32.to_le_bytes());
    let worlds = (1..=2)
        .map(|id| {
            let hypothesis =
                sample_hypothesis(&pack, &observation, &observation.declared_decks, seed, id)
                    .unwrap();
            PrototypePolicyPosition::new(observed.materialize(&hypothesis).unwrap())
        })
        .collect::<Vec<_>>();
    let before = worlds
        .iter()
        .map(SearchPosition::transposition_key)
        .collect::<Vec<_>>();
    let report = belief_minimax(
        &worlds,
        &MaterialEvaluator::new(pack),
        PlayerId(2),
        SearchLimits {
            max_depth: 3,
            max_nodes: 1024,
            max_rules_work: 40_960,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert!(report.completed_depth > 0 && !report.candidates.is_empty());
    assert!(
        report
            .candidates
            .iter()
            .any(|candidate| Some(&candidate.action) == report.action.as_ref())
    );
    assert!(report.stats.nodes <= 2048 && report.stats.rules_work <= 81_920);
    assert_eq!(
        before,
        worlds
            .iter()
            .map(SearchPosition::transposition_key)
            .collect::<Vec<_>>()
    );
    println!(
        "decision428 depth={} interrupted={} nodes={} work={} action={:?}",
        report.completed_depth,
        report.interrupted,
        report.stats.nodes,
        report.stats.rules_work,
        report.action
    );
}
