use super::super::in_flight::InFlightSubject;
use super::{
    AdditionalCostPlan, MagicEngine, MagicEventKind, ObjectReference, PlayerId, StackChoices,
};
use crate::state::PerformedKeywordAction;
use vizier_content_magic::TargetPredicate;
use vizier_core::ObjectId;

fn creature_predicate(engine: &MagicEngine) -> Option<TargetPredicate> {
    Some(TargetPredicate::SourceControllerPermanentTypes(vec![
        engine
            .pack
            .catalog()
            .registries
            .card_types
            .id_for("Creature")?,
    ]))
}

fn excludes_source(engine: &MagicEngine, subject: InFlightSubject, object: ObjectId) -> bool {
    engine.ability_for_subject(subject).is_some_and(|ability| {
        ability.additional_costs.iter().any(|cost| {
            matches!(
                cost,
                vizier_content_magic::AdditionalCostDefinition::TapCreaturesTotalPower {
                    exclude_source: true,
                    ..
                }
            )
        })
    }) && engine
        .additional_cost_source(subject)
        .is_some_and(|(_, source)| source == ObjectReference::Live(object))
}

struct PowerCost<'a> {
    engine: &'a MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    predicate: TargetPredicate,
}

// CR 702.122 and 702.171. An as-though bonus is local to one payment.
// Read current abilities so losing the pilot ability also removes its bonus.
fn payment_power(engine: &MagicEngine, subject: InFlightSubject, object: ObjectId) -> Option<i64> {
    use vizier_content_magic::{StaticRestriction, TotalPowerCost};
    let current = engine.current_characteristics_shared(object).ok()?;
    let catalog = engine.pack.catalog();
    let kind = match catalog.total_power_cost(engine.ability_for_subject(subject)?) {
        Some(TotalPowerCost::Crew(_)) => Some(vizier_rules::ToughnessPayment::Crew),
        Some(TotalPowerCost::Saddle(_)) => Some(vizier_rules::ToughnessPayment::Saddle),
        None => None,
    };
    // Rules 702.122a and 702.171a: the creature may pay with its toughness.
    let toughness = engine
        .static_restrictions(object)?
        .iter()
        .any(|restriction| {
            matches!(
                restriction,
                StaticRestriction::Prohibition {
                    act: vizier_rules::ProhibitedAct::PaysWithToughness(paid),
                    ..
                } if Some(*paid) == kind
            )
        });
    let mut total = if toughness {
        current.toughness?.get()
    } else {
        current.power?.get()
    };
    for id in &current.abilities {
        for (_, restriction) in engine
            .pack
            .ability_static_restrictions(catalog.ability(*id)?)
        {
            if let StaticRestriction::TapPowerBonus { crew, saddle } = restriction {
                let bonus = match catalog.total_power_cost(engine.ability_for_subject(subject)?) {
                    Some(TotalPowerCost::Crew(_)) => *crew,
                    Some(TotalPowerCost::Saddle(_)) => *saddle,
                    None => 0,
                };
                total = total.checked_add(i64::from(bonus))?;
            }
        }
    }
    Some(total)
}

/// Whether a rule forbids the creature to crew a Vehicle (rule 702.122a).
/// The rule does not reach saddling.
fn crew_prohibited(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    object: ObjectId,
) -> bool {
    use vizier_content_magic::{StaticRestriction, TotalPowerCost};
    let crews = engine.ability_for_subject(subject).is_some_and(|ability| {
        matches!(
            engine.pack.catalog().total_power_cost(ability),
            Some(TotalPowerCost::Crew(_))
        )
    });
    crews
        && engine
            .static_restrictions_for_player(object, Some(player))
            .is_none_or(|restrictions| {
                restrictions.iter().any(|restriction| {
                    matches!(
                        restriction,
                        StaticRestriction::Prohibition {
                            act: vizier_rules::ProhibitedAct::Crew,
                            ..
                        }
                    )
                })
            })
}

impl vizier_engine::object_cost_threshold::ThresholdRules for PowerCost<'_> {
    type Choice = ObjectReference;
    type Object = ObjectId;

    fn contribution(&self, reference: &ObjectReference) -> Option<(ObjectId, i64)> {
        let ObjectReference::Live(object) = reference else {
            return None;
        };
        if excludes_source(self.engine, self.subject, *object)
            || !self.engine.tap_cost_object_matches(
                self.player,
                self.subject,
                &self.predicate,
                *object,
            )
            || self.engine.selected_mana_activation_disposes(*object)
        {
            return None;
        }
        if crew_prohibited(self.engine, self.player, self.subject, *object) {
            return None;
        }
        Some((*object, payment_power(self.engine, self.subject, *object)?))
    }
}

fn selected_power(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    objects: &[ObjectReference],
) -> Option<i64> {
    vizier_engine::object_cost_threshold::selected_total(
        &PowerCost {
            engine,
            player,
            subject,
            predicate: creature_predicate(engine)?,
        },
        objects,
    )
}

pub(super) fn choices_satisfied(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    minimum_power: u16,
    static_count: usize,
    choices: &StackChoices,
) -> bool {
    let Some(dynamic_count) = choices.ordered_objects.len().checked_sub(static_count) else {
        return false;
    };
    (dynamic_count > 0 || minimum_power == 0)
        && selected_power(
            engine,
            player,
            subject,
            &choices.ordered_objects[..dynamic_count],
        )
        .is_some_and(|total| total >= i64::from(minimum_power))
        && (static_count == 0
            || engine.static_sacrifices_match(
                player,
                subject,
                &choices.ordered_objects[..dynamic_count],
                &choices.ordered_objects[dynamic_count..],
            ))
}

pub(super) fn pending_objects(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Vec<ObjectId> {
    let Some(predicate) = creature_predicate(engine) else {
        return Vec::new();
    };
    engine
        .objects_in(engine.location(super::ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            engine.tap_cost_object_matches(player, subject, &predicate, *object)
                && !excludes_source(engine, subject, *object)
                && !engine.selected_mana_activation_disposes(*object)
                && !choices
                    .ordered_objects
                    .contains(&ObjectReference::Live(*object))
        })
        .collect()
}

pub(super) fn has_completion(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    minimum_power: u16,
    choices: &StackChoices,
) -> bool {
    if choices_satisfied(engine, player, subject, minimum_power, 0, choices) {
        return true;
    }
    let Some(current) = selected_power(engine, player, subject, &choices.ordered_objects) else {
        return false;
    };
    let mut maximum = current;
    for object in pending_objects(engine, player, subject, choices) {
        let Some(power) = payment_power(engine, subject, object) else {
            return false;
        };
        maximum = maximum.saturating_add(power.max(0));
    }
    maximum >= i64::from(minimum_power)
}

pub(super) fn plan(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    minimum_power: u16,
    static_count: usize,
    choices: &StackChoices,
    preceding_zone_changes: usize,
) -> Option<AdditionalCostPlan> {
    choices_satisfied(
        engine,
        player,
        subject,
        minimum_power,
        static_count,
        choices,
    )
    .then_some(())?;
    let dynamic_count = choices.ordered_objects.len().checked_sub(static_count)?;
    let predicate = creature_predicate(engine)?;
    let mut mutations = Vec::<MagicEventKind>::new();
    engine.append_tap_permanent_count_mutations(
        player,
        subject,
        &predicate,
        &choices.ordered_objects[..dynamic_count],
        &[],
        &mut mutations,
    )?;
    append_acts(
        engine,
        player,
        subject,
        (
            &choices.ordered_objects[..dynamic_count],
            choices.teamwork_paid.is_paid(),
        ),
        &mut mutations,
    )?;
    let mut zone_change_batches = Vec::new();
    let mut locked_choices = choices.clone();
    engine.append_static_sacrifice_costs(
        choices,
        dynamic_count,
        preceding_zone_changes,
        &mut zone_change_batches,
        &mut locked_choices,
    )?;
    Some(AdditionalCostPlan {
        mutations,
        zone_change_batches,
        random_discards: Vec::new(),
        locked_choices,
    })
}

/// One act for each creature that pays the cost: it crews or saddles the
/// source of the ability (rules 702.122b and 702.171c), or is tapped to pay a
/// teamwork cost. A pack that watches no act records none.
fn append_acts(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    (creatures, teamwork): (&[ObjectReference], bool),
    mutations: &mut Vec<MagicEventKind>,
) -> Option<()> {
    use vizier_content_magic::TotalPowerCost;
    if !engine.pack.watches_object_acts() {
        return Some(());
    }
    let InFlightSubject::ActivatedAbility(activation) = subject else {
        // A spell states a total power for teamwork (rule 702.194a).
        for creature in creatures.iter().filter(|_| teamwork) {
            let ObjectReference::Live(creature) = creature else {
                return None;
            };
            mutations.push(MagicEventKind::KeywordActionPerformed {
                game: engine.state.active_game_id(),
                player,
                action: PerformedKeywordAction::Teamwork,
                amount: 0,
                object: Some(*creature),
                other: None,
            });
        }
        return Some(());
    };
    let action = match engine
        .pack
        .catalog()
        .total_power_cost(engine.ability_for_subject(subject)?)
    {
        Some(TotalPowerCost::Crew(_)) => PerformedKeywordAction::Crew,
        Some(TotalPowerCost::Saddle(_)) => PerformedKeywordAction::Saddle,
        // A cost with a total power that no keyword states is no act.
        None => return Some(()),
    };
    for creature in creatures {
        let ObjectReference::Live(creature) = creature else {
            return None;
        };
        mutations.push(MagicEventKind::KeywordActionPerformed {
            game: engine.state.active_game_id(),
            player,
            action,
            amount: 0,
            object: Some(*creature),
            other: Some(activation.source),
        });
    }
    Some(())
}

#[cfg(test)]
pub(in crate::game::additional_cost) mod tests {
    use super::*;
    use crate::state::ZoneKind;
    use crate::{AbilityActivation, CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
    use vizier_core::{MatchId, PlayerId};

    use super::super::super::test_support::object_in;

    const VEHICLE: &str = "00000000-0000-4000-8000-000000001223";
    const ONE: &str = "00000000-0000-4000-8000-000000001224";
    const TWO: &str = "00000000-0000-4000-8000-000000001225";
    const OPPONENT: &str = "00000000-0000-4000-8000-000000001226";
    const CARDS: &str = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000001223","name":"Generic Crew Vehicle","layout":"normal","type_line":"Artifact — Vehicle","oracle_text":"Crew 3 (Tap any number of creatures you control with total power 3 or more: This Vehicle becomes an artifact creature until end of turn.)","keywords":["Crew"],"power":"4","toughness":"4"}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000001224","name":"Generic One Power Pilot","layout":"normal","type_line":"Creature — Human","oracle_text":"","power":"1","toughness":"2"}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000001225","name":"Generic Two Power Pilot","layout":"normal","type_line":"Creature — Human","oracle_text":"","power":"2","toughness":"2"}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000001226","name":"Generic Opposing Pilot","layout":"normal","type_line":"Creature — Human","oracle_text":"","power":"4","toughness":"4"}"#,
    );

    pub(in crate::game::additional_cost) fn assert_crew_requires_distinct_untapped_controlled_creatures_with_enough_combined_power()
     {
        let pack = CardPack::from_json_lines(CARDS).expect("crew pack");
        let card = |oracle, owner, tapped| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("card definition"),
            owner,
            zone: ZoneKind::Battlefield,
            tapped,
            plus_one_counters: 0,
            attached_to: None,
        };
        let cards = vec![
            card(VEHICLE, PlayerId(1), false),
            card(ONE, PlayerId(1), false),
            card(TWO, PlayerId(1), false),
            card(OPPONENT, PlayerId(2), false),
        ];
        let engine = MagicEngine::new_puzzle(
            MatchId(*b"crew-power-test1"),
            [37; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .expect("crew puzzle");
        let vehicle = object_in(&engine, None, ZoneKind::Battlefield, VEHICLE);
        let one = object_in(&engine, None, ZoneKind::Battlefield, ONE);
        let two = object_in(&engine, None, ZoneKind::Battlefield, TWO);
        let opponent = object_in(&engine, None, ZoneKind::Battlefield, OPPONENT);
        let subject = InFlightSubject::ActivatedAbility(AbilityActivation {
            source: vehicle,
            ability_ordinal: 0,
        });
        let choices = |objects: &[vizier_core::ObjectId]| StackChoices {
            ordered_objects: objects.iter().copied().map(ObjectReference::Live).collect(),
            ..StackChoices::default()
        };
        assert!(!choices_satisfied(
            &engine,
            PlayerId(1),
            subject,
            3,
            0,
            &choices(&[one])
        ));
        assert!(choices_satisfied(
            &engine,
            PlayerId(1),
            subject,
            3,
            0,
            &choices(&[one, two])
        ));
        assert!(!choices_satisfied(
            &engine,
            PlayerId(1),
            subject,
            3,
            0,
            &choices(&[two, two])
        ));
        assert!(!choices_satisfied(
            &engine,
            PlayerId(1),
            subject,
            3,
            0,
            &choices(&[opponent])
        ));
    }
}
