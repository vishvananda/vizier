//! Transport guarantees; reachable spell roots are covered by native parity.

use super::*;
use vizier_magic::{
    MAX_SIMULATION_TARGETS, SimulationAnnouncement, SimulationPastHandle, SimulationPastSpell,
    SimulationStackEntry, SimulationStackKind, SimulationStackTarget, SimulationTarget,
    SimulationTargetChoice,
};

fn spell_facts() -> SimulationObservation {
    let (_, live, decks) = fixture(false);
    let mut observation = live.observe_for_simulation(PlayerId(1)).unwrap();
    observation.profile = SimulationProfileId::DeclaredTargetedSpellsV1;
    observation.declared_decks = decks;
    observation.stack = vec![SimulationStackEntry {
        handle: AnalysisHandle(10),
        controller: PlayerId(1),
        kind: SimulationStackKind::Spell {
            card: AnalysisHandle(10),
            targets: vec![SimulationStackTarget::DepartedCard(SimulationPastHandle(1))],
        },
    }];
    observation.past_spells = vec![SimulationPastSpell {
        handle: SimulationPastHandle(1),
        definition: DenseId::from_index(0),
        owner: PlayerId(2),
        controller: PlayerId(2),
        targets: vec![SimulationStackTarget::Player(PlayerId(1))],
    }];
    observation.target_choice = Some(SimulationTargetChoice {
        player: PlayerId(1),
        announcement: SimulationAnnouncement::Spell {
            card: AnalysisHandle(11),
        },
        candidates: vec![SimulationTarget::Card(AnalysisHandle(10))],
    });
    observation.payment = Some(SimulationPayment {
        player: PlayerId(1),
        announcement: SimulationAnnouncement::Spell {
            card: AnalysisHandle(12),
        },
        targets: vec![SimulationStackTarget::PresentCard(AnalysisHandle(10))],
        selected: vec![SimulationManaActivation {
            source: AnalysisHandle(13),
            ordinal: 0,
            mana: None,
            sacrifice: None,
            counters_removed: None,
        }],
        floating: Vec::new(),
    });
    observation
}

#[test]
fn spell_wire_preserves_announcements_payment_targets_and_past_target_closure() {
    let mut observation = spell_facts();
    for announcement in [
        SimulationAnnouncement::Spell {
            card: AnalysisHandle(11),
        },
        SimulationAnnouncement::ActivatedAbility {
            source: AnalysisHandle(12),
            ability_ordinal: 3,
        },
    ] {
        observation.target_choice.as_mut().unwrap().announcement = announcement;
        observation.payment.as_mut().unwrap().announcement = announcement;
        let bytes = encode_simulation_observation(&observation);
        assert_eq!(decode_simulation_observation(&bytes).unwrap(), observation);
    }
}

#[test]
fn spell_wire_rejects_missing_kinds_zero_references_and_previous_versions() {
    let bytes = encode_simulation_observation(&spell_facts());
    let original = wire::SimulationObservation::decode(bytes.as_slice()).unwrap();
    let corruptions: &[fn(&mut wire::SimulationObservation)] = &[
        |v| v.schema_version = 7,
        |v| v.past_spells[0].past_handle = 0,
        |v| v.past_spells[0].owner = 0,
        |v| v.past_spells[0].controller = 0,
        |v| v.past_spells[0].targets[0].kind = None,
        |v| {
            v.target_choice
                .as_mut()
                .unwrap()
                .announcement
                .as_mut()
                .unwrap()
                .kind = None;
        },
        |v| {
            v.target_choice
                .as_mut()
                .unwrap()
                .announcement
                .as_mut()
                .unwrap()
                .kind = Some(wire::simulation_announcement::Kind::Spell(0));
        },
        |v| {
            v.payment
                .as_mut()
                .unwrap()
                .announcement
                .as_mut()
                .unwrap()
                .kind = Some(wire::simulation_announcement::Kind::ActivatedAbility(
                wire::AbilityAction {
                    source: 0,
                    ordinal: 0,
                },
            ));
        },
        |v| {
            v.payment.as_mut().unwrap().targets[0].kind =
                Some(wire::simulation_stack_target::Kind::PresentCard(0));
        },
        |v| {
            let wire::simulation_stack_entry::Kind::Spell(spell) =
                v.stack[0].kind.as_mut().unwrap()
            else {
                unreachable!()
            };
            spell.card = 0;
        },
    ];
    for (index, corrupt) in corruptions.iter().enumerate() {
        let mut value = original.clone();
        corrupt(&mut value);
        assert!(
            decode_simulation_observation(&value.encode_to_vec()).is_err(),
            "case {index}"
        );
    }
}

#[test]
fn spell_wire_bounds_every_target_list_and_combined_history() {
    for case in 0..4 {
        let mut value = spell_facts();
        let targets = vec![SimulationStackTarget::Player(PlayerId(1)); MAX_SIMULATION_TARGETS + 1];
        match case {
            0 => value.past_spells[0].targets = targets,
            1 => value.payment.as_mut().unwrap().targets = targets,
            2 => {
                let SimulationStackKind::Spell {
                    targets: current, ..
                } = &mut value.stack[0].kind
                else {
                    unreachable!()
                };
                *current = targets;
            }
            _ => {
                value.past_permanents = abilities::ability_facts().past_permanents;
                value.past_spells.resize(
                    MAX_SIMULATION_PAST_OBJECTS - 1,
                    value.past_spells[0].clone(),
                );
            }
        }
        assert!(
            decode_simulation_observation(&encode_simulation_observation(&value)).is_err(),
            "case {case}"
        );
    }
}
