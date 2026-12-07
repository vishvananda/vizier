use super::*;
use vizier_magic::{
    AnalysisIdentity, AnalysisPermanentFacts, SimulationAnnouncement, SimulationPastCard,
    SimulationPastHandle, SimulationPastPermanent, SimulationSourceRef, SimulationStackEntry,
    SimulationStackKind, SimulationStackTarget, SimulationTarget, SimulationTargetChoice,
};

// This deliberately exercises a synthetic transport envelope. Production
// admission/reconstruction and reachable ability roots have separate tests.
pub(super) fn ability_facts() -> SimulationObservation {
    let (_, engine, _) = fixture(false);
    let mut observation = engine.observe_for_simulation(PlayerId(1)).unwrap();
    observation.profile = SimulationProfileId::DeclaredTapDamageV1;
    observation.stack = vec![SimulationStackEntry {
        handle: AnalysisHandle(100),
        controller: PlayerId(1),
        kind: SimulationStackKind::ActivatedAbility {
            source: SimulationSourceRef::Departed(SimulationPastHandle(1)),
            ability_ordinal: 0,
            targets: vec![SimulationStackTarget::DepartedCard(SimulationPastHandle(2))],
        },
    }];
    observation.past_permanents = [1, 2]
        .into_iter()
        .map(|id| SimulationPastPermanent {
            handle: SimulationPastHandle(id),
            facts: AnalysisPermanentFacts {
                identity: AnalysisIdentity::Card(DenseId::from_index(0)),
                owner: PlayerId(1),
                controller: PlayerId(1),
                tapped: true,
                phased_out: false,
                face_down: false,
                damage: 1,
                power: Some(1),
                toughness: Some(1),
                counters: Vec::new(),
                colors: Vec::new(),
            },
            controlled_since_turn_start: true,
        })
        .collect();
    observation.target_choice = Some(SimulationTargetChoice {
        player: PlayerId(1),
        announcement: SimulationAnnouncement::ActivatedAbility {
            source: AnalysisHandle(101),
            ability_ordinal: 0,
        },
        candidates: vec![
            SimulationTarget::Card(AnalysisHandle(102)),
            SimulationTarget::Player(PlayerId(2)),
        ],
    });
    observation.combat = Some(SimulationCombat {
        stage: vizier_magic::state::CombatStage::BlockersDeclared,
        attackers: vec![SimulationAttacker {
            attacker: AnalysisHandle(103),
            defender: PlayerId(2),
            block_status: SimulationBlockStatus::Blocked,
        }],
        blockers: Vec::new(),
        damage_pending: false,
        assigned_damage: Vec::new(),
    });
    observation
}

#[test]
fn ability_wire_preserves_reference_domains_targets_and_blocked_status() {
    let mut observation = ability_facts();
    for source in [
        SimulationSourceRef::Present(AnalysisHandle(1)),
        SimulationSourceRef::Departed(SimulationPastHandle(1)),
    ] {
        for target in [
            SimulationStackTarget::Player(PlayerId(2)),
            SimulationStackTarget::PresentCard(AnalysisHandle(2)),
            SimulationStackTarget::DepartedCard(SimulationPastHandle(2)),
        ] {
            observation.stack[0].kind = SimulationStackKind::ActivatedAbility {
                source,
                ability_ordinal: 3,
                targets: vec![target],
            };
            let bytes = encode_simulation_observation(&observation);
            assert_eq!(decode_simulation_observation(&bytes).unwrap(), observation);
            let parsed = wire::SimulationObservation::decode(bytes.as_slice()).unwrap();
            assert_eq!(parsed.past_permanents[0].past_handle, 1);
            assert_eq!(parsed.past_permanents[0].facts.as_ref().unwrap().handle, 0);
            assert_eq!(
                parsed.combat.unwrap().attackers[0].block_status,
                wire::SimulationBlockStatus::Blocked as i32
            );
        }
    }
}

#[test]
fn ability_wire_rejects_missing_identity_and_new_facts_on_old_schema() {
    let encoded = encode_simulation_observation(&ability_facts());
    let original = wire::SimulationObservation::decode(encoded.as_slice()).unwrap();
    let invalid: &[fn(&mut wire::SimulationObservation)] = &[
        |v| v.schema_version = 6,
        |v| v.stack[0].kind = None,
        |v| v.stack[0].handle = 0,
        |v| v.past_permanents[0].past_handle = 0,
        |v| v.past_permanents[0].facts.as_mut().unwrap().handle = 1,
        |v| v.target_choice.as_mut().unwrap().candidates[0].kind = None,
        |v| v.target_choice.as_mut().unwrap().announcement = None,
        |v| v.combat.as_mut().unwrap().attackers[0].block_status = 0,
        |v| v.combat.as_mut().unwrap().attackers[0].block_status = 999,
        |v| {
            let wire::simulation_stack_entry::Kind::ActivatedAbility(ability) =
                v.stack[0].kind.as_mut().unwrap()
            else {
                unreachable!()
            };
            ability.source = None;
        },
        |v| {
            let wire::simulation_stack_entry::Kind::ActivatedAbility(ability) =
                v.stack[0].kind.as_mut().unwrap()
            else {
                unreachable!()
            };
            ability.targets = vec![wire::SimulationStackTarget {
                kind: Some(wire::simulation_stack_target::Kind::DepartedCard(0)),
            }];
        },
    ];
    for (index, mutate) in invalid.iter().enumerate() {
        let mut bad = original.clone();
        mutate(&mut bad);
        assert!(
            decode_simulation_observation(&bad.encode_to_vec()).is_err(),
            "case {index}"
        );
    }
}

#[test]
fn ability_wire_enforces_stack_history_target_and_aggregate_counter_bounds() {
    let original = ability_facts();
    for case in 0..4 {
        let mut bad = original.clone();
        match case {
            0 => bad
                .stack
                .resize(MAX_SIMULATION_STACK_ENTRIES + 1, bad.stack[0].clone()),
            1 => bad.past_permanents.resize(
                MAX_SIMULATION_PAST_OBJECTS + 1,
                bad.past_permanents[0].clone(),
            ),
            2 => {
                bad.target_choice.as_mut().unwrap().candidates =
                    vec![
                        SimulationTarget::Player(PlayerId(1));
                        MAX_SIMULATION_TARGET_CANDIDATES + 1
                    ];
            }
            _ => {
                for past in &mut bad.past_permanents {
                    past.facts.counters = vec![
                        (vizier_magic::state::CounterKindId(1), 1);
                        MAX_COMBAT_ANALYSIS_CARDS / 2 + 1
                    ];
                }
            }
        }
        assert!(
            decode_simulation_observation(&encode_simulation_observation(&bad)).is_err(),
            "case {case}"
        );
    }
}

#[test]
fn simulation_prior_requires_explicit_profile_and_old_helper_stays_printed_only() {
    use crate::{decode_simulation_decklists, decode_simulation_prior, encode_simulation_prior};
    let (_, _, decks) = fixture(false);
    for profile in [
        SimulationProfileId::DeclaredPrintedCombatV1,
        SimulationProfileId::DeclaredTapDamageV1,
        SimulationProfileId::DeclaredTargetedSpellsV1,
    ] {
        let bytes = encode_simulation_prior(profile, &decks);
        let decoded = decode_simulation_prior(&bytes).unwrap();
        assert_eq!(decoded.profile, profile);
        assert_eq!(decoded.decks, decks);
        assert_eq!(
            decode_simulation_decklists(&bytes).is_ok(),
            profile == SimulationProfileId::DeclaredPrintedCombatV1
        );
        for tag in [0, 1, 2, 99] {
            let mut bad = wire::DeclaredDecks::decode(bytes.as_slice()).unwrap();
            bad.profile = tag;
            assert!(decode_simulation_prior(&bad.encode_to_vec()).is_err());
        }
    }
}

#[test]
fn simulation_hypothesis_preserves_bounded_past_card_witnesses() {
    let (pack, live, decks) = fixture(false);
    let observation = live.observe_for_simulation(PlayerId(1)).unwrap();
    let mut hypothesis =
        vizier_magic::bot_search::sample_hypothesis(&pack, &observation, &decks, [7; 32], 1)
            .unwrap();
    hypothesis.past_cards = vec![SimulationPastCard {
        past: SimulationPastHandle(1),
        current_card: AnalysisHandle(2),
    }];
    let bytes = encode_simulation_hypothesis(1, &hypothesis);
    assert_eq!(decode_simulation_hypothesis(&bytes).unwrap().1, hypothesis);
    for case in 0..3 {
        let mut bad = hypothesis.clone();
        match case {
            0 => bad.past_cards[0].past = SimulationPastHandle(0),
            1 => bad.past_cards[0].current_card = AnalysisHandle(0),
            _ => bad
                .past_cards
                .resize(MAX_SIMULATION_PAST_OBJECTS + 1, bad.past_cards[0].clone()),
        }
        assert!(decode_simulation_hypothesis(&encode_simulation_hypothesis(1, &bad)).is_err());
    }
}
