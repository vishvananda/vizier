use super::*;
use crate::{
    AnalysisPermanentFacts, SimulationPastHandle, SimulationPastPermanent, SimulationPastSpell,
    SimulationProfileId,
};

// This is a sampler constraint fixture. Reachability and production past-root
// reconstruction are checked by the native ability tests, not inferred here.
fn history_fixture() -> Fixture {
    let mut data = fixture();
    data.observation.profile = SimulationProfileId::DeclaredTapDamageV1;
    library(&mut data).count -= 2;
    let graveyard = data
        .observation
        .zones
        .iter_mut()
        .find(|zone| zone.kind == ZoneKind::Graveyard && zone.owner == Some(PlayerId(2)))
        .unwrap();
    graveyard.count = 2;
    graveyard.known = [901, 902]
        .into_iter()
        .map(|id| AnalysisKnownCard {
            handle: AnalysisHandle(id),
            definition: data.bears,
            owner: PlayerId(2),
        })
        .collect();
    data.observation.past_permanents = [1, 2]
        .into_iter()
        .map(|id| SimulationPastPermanent {
            handle: SimulationPastHandle(id),
            facts: AnalysisPermanentFacts {
                identity: AnalysisIdentity::Card(data.bears),
                owner: PlayerId(2),
                controller: PlayerId(2),
                tapped: true,
                phased_out: false,
                face_down: false,
                damage: 2,
                power: Some(2),
                toughness: Some(2),
                counters: Vec::new(),
                colors: Vec::new(),
            },
            controlled_since_turn_start: true,
        })
        .collect();
    data
}

fn spell_history_fixture() -> Fixture {
    let mut data = history_fixture();
    data.observation.profile = SimulationProfileId::DeclaredTargetedSpellsV1;
    let removed = data.observation.past_permanents.pop().unwrap();
    data.observation.past_spells.push(SimulationPastSpell {
        handle: removed.handle,
        definition: data.bears,
        owner: removed.facts.owner,
        controller: removed.facts.controller,
        targets: Vec::new(),
    });
    data
}

#[test]
fn past_spell_and_permanent_witnesses_share_inventory_without_replacement() {
    let mut data = spell_history_fixture();
    let mut bindings = BTreeSet::new();
    for id in 1..=32 {
        let world = sample(&data, id).unwrap();
        assert_eq!(world.past_cards.len(), 2);
        assert_eq!(world.past_cards[0].past, SimulationPastHandle(1));
        assert_eq!(world.past_cards[1].past, SimulationPastHandle(2));
        assert_ne!(
            world.past_cards[0].current_card,
            world.past_cards[1].current_card
        );
        bindings.insert(world.past_cards[1].current_card);
        assert_eq!(
            world
                .zones
                .iter()
                .map(|zone| zone.cards.len())
                .sum::<usize>(),
            data.decks
                .iter()
                .map(|deck| deck.definitions.len())
                .sum::<usize>()
        );
    }
    assert_eq!(bindings, [AnalysisHandle(901), AnalysisHandle(902)].into());
    let original = sample(&data, 1).unwrap();
    for zone in &mut data.observation.zones {
        zone.known.reverse();
    }
    data.observation.zones.reverse();
    assert_eq!(sample(&data, 1).unwrap(), original);
}

#[test]
fn past_spell_witnesses_reject_legacy_duplicate_owner_and_combined_capacity_errors() {
    for case in 0..6 {
        let mut data = spell_history_fixture();
        match case {
            0 => data.observation.profile = SimulationProfileId::DeclaredTapDamageV1,
            1 => data.observation.past_spells[0].handle = SimulationPastHandle(0),
            2 => {
                data.observation.past_spells[0].handle = data.observation.past_permanents[0].handle;
            }
            3 => data.observation.past_spells[0].controller = PlayerId(1),
            4 => data.observation.past_spells[0].definition = data.forest,
            _ => {
                data.observation.past_spells.resize(
                    crate::MAX_SIMULATION_PAST_OBJECTS,
                    data.observation.past_spells[0].clone(),
                );
            }
        }
        assert!(sample(&data, 1).is_err(), "case {case}");
    }
}

#[test]
fn past_witnesses_sample_ambiguous_copies_without_adding_physical_cards() {
    let mut data = history_fixture();
    let mut bindings = BTreeSet::new();
    for id in 1..=32 {
        let world = sample(&data, id).unwrap();
        assert_eq!(world.past_cards.len(), 2);
        assert_ne!(
            world.past_cards[0].current_card,
            world.past_cards[1].current_card
        );
        assert_eq!(world.past_cards[0].past, SimulationPastHandle(1));
        assert_eq!(world.past_cards[1].past, SimulationPastHandle(2));
        bindings.insert(world.past_cards[0].current_card);
        for deck in &data.decks {
            let mut actual = world
                .zones
                .iter()
                .flat_map(|zone| &zone.cards)
                .filter(|card| card.owner == deck.player)
                .map(|card| card.definition)
                .collect::<Vec<_>>();
            actual.sort_unstable();
            let mut expected = deck.definitions.clone();
            expected.sort_unstable();
            assert_eq!(actual, expected);
        }
    }
    assert_eq!(bindings, [AnalysisHandle(901), AnalysisHandle(902)].into());
    let original = sample(&data, 1).unwrap();
    data.observation.past_permanents.reverse();
    for zone in &mut data.observation.zones {
        zone.known.reverse();
    }
    data.observation.zones.reverse();
    assert_eq!(sample(&data, 1).unwrap(), original);
}

#[test]
fn past_witnesses_reject_missing_unknown_duplicate_or_wrong_owner_relations() {
    for case in 0..8 {
        let mut data = history_fixture();
        match case {
            0 => data.observation.profile = SimulationProfileId::DeclaredPrintedCombatV1,
            1 => data.observation.past_permanents[0].handle = SimulationPastHandle(0),
            2 => {
                data.observation.past_permanents[1].handle =
                    data.observation.past_permanents[0].handle;
            }
            3 => data.observation.past_permanents[0].facts.identity = AnalysisIdentity::Unknown,
            4 => data.observation.past_permanents[0].facts.controller = PlayerId(1),
            5 => {
                data.observation.past_permanents[0].facts.identity =
                    AnalysisIdentity::Card(data.forest);
            }
            6 => {
                let mut past = data.observation.past_permanents[0].clone();
                past.handle = SimulationPastHandle(3);
                data.observation.past_permanents.push(past);
            }
            _ => {
                let graveyard = data
                    .observation
                    .zones
                    .iter_mut()
                    .find(|zone| {
                        zone.kind == ZoneKind::Graveyard && zone.owner == Some(PlayerId(2))
                    })
                    .unwrap();
                graveyard.owner = Some(PlayerId(1));
            }
        }
        assert!(sample(&data, 1).is_err(), "case {case}");
    }
    let mut data = history_fixture();
    data.observation.past_permanents.resize(
        crate::MAX_SIMULATION_PAST_PERMANENTS + 1,
        data.observation.past_permanents[0].clone(),
    );
    assert_eq!(sample(&data, 1), Err(SamplingError::LimitExceeded));
}
