//! Object operands for an intervening condition, independent of its body.
//! The caller must invoke this after the observer capability check.

use super::NodeTrigger;
use crate::{
    AbilityZone, EffectCondition, TriggerConditionSpec, TriggerEventKind, TriggerStep,
    TriggerSubject,
};
use oracle_ir_grammar::model::{
    ir,
    visit::{Visitor, Walk as _},
};

/// The bound player must have strictly more life than every other player.
/// The engine's unique-maximum selector evaluates all players and rejects ties.
pub(super) fn unique_greatest_life_exists(condition: &ir::Condition) -> bool {
    let ir::Condition::ExistsPlayer {
        players: ir::PlayerSet::All,
        binding,
        condition,
    } = condition
    else {
        return false;
    };
    let ir::Condition::Compare {
        left:
            ir::Expr::PlayerNumber {
                player: ir::PlayerRef::Bound(left),
                number: ir::PlayerNumber::Life,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Greater,
                value:
                    ir::Expr::AmongPlayers {
                        players: ir::PlayerSet::OthersThan(ir::PlayerRef::Bound(right)),
                        number: ir::PlayerNumber::Life,
                        aggregation: ir::Aggregation::Maximum,
                    },
            },
    } = condition.as_ref()
    else {
        return false;
    };
    binding.0 == left.0 && binding.0 == right.0
}

/// Compare live battlefield land counts for an opponent and the controller.
fn opponent_controls_more_lands(condition: &ir::Condition) -> bool {
    fn lands(expr: &ir::Expr, binding: Option<u32>) -> bool {
        let ir::Expr::CountObjects(objects) = expr else {
            return false;
        };
        let ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::AllOf(filters),
        } = objects.as_ref()
        else {
            return false;
        };
        filters.len() == 2
            && filters.iter().any(|f| {
                matches!(
                    f,
                    ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Land)
                )
            })
            && filters.iter().any(|f| {
                if let ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::Bound(
                    id,
                ))) = f
                {
                    binding == Some(id.0)
                } else {
                    binding.is_none()
                        && matches!(
                            f,
                            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                                ir::PlayerRef::AbilityController
                            ))
                        )
                }
            })
    }
    let ir::Condition::ExistsPlayer {
        players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
        binding,
        condition,
    } = condition
    else {
        return false;
    };
    let ir::Condition::Compare {
        left,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Greater,
                value,
            },
    } = condition.as_ref()
    else {
        return false;
    };
    lands(left, Some(binding.0)) && lands(value, None)
}

/// A test of the counters of the object that the event moved, or of the
/// source that waits. Return whether the condition is such a test.
fn counter_condition(condition: &ir::Condition, trigger: &mut NodeTrigger) -> bool {
    // Check the source incarnation both times (603.4), including its
    // last known counters for a death trigger (603.10a).
    if ((trigger.spec.event == TriggerEventKind::ZoneChange
        && trigger.spec.subject == TriggerSubject::Source
        && trigger.spec.from_zone == Some(AbilityZone::Battlefield)
        && trigger.spec.to_zone == Some(AbilityZone::Graveyard))
        || (trigger.spec.event == TriggerEventKind::StepOrPhase
            && trigger.spec.subject == TriggerSubject::Any))
        && let ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter:
                ir::ObjectFilter::Counters {
                    kind: Some(kind),
                    comparison: ir::Comparison::Equal,
                    value: ir::Expr::Constant(0),
                },
        } = condition
        && let Some(counter) = super::super::vocabulary::resolved_counter(kind)
    {
        trigger.spec.intervening_condition =
            Some(TriggerConditionSpec::SourceHasNoCounter { counter });
        return true;
    }
    // Both intervening-if checks use the same departed incarnation (603.10a).
    if trigger.spec.event == TriggerEventKind::ZoneChange
        && trigger.spec.subject == TriggerSubject::Source
        && trigger.spec.from_zone == Some(AbilityZone::Battlefield)
        && trigger.spec.to_zone == Some(AbilityZone::Graveyard)
        && matches!(
            condition,
            ir::Condition::ObjectMatches {
                object: ir::ObjectRef::Source,
                filter: ir::ObjectFilter::Counters {
                    kind: None,
                    comparison: ir::Comparison::Greater,
                    value: ir::Expr::Constant(0),
                },
            }
        )
    {
        trigger.spec.intervening_condition = Some(TriggerConditionSpec::DepartedObjectHadCounters);
        return true;
    }
    // The predecessor capture refers to the object that caused this event,
    // even when it is another permanent rather than the ability source.
    if trigger.spec.event == TriggerEventKind::ZoneChange
        && trigger.spec.subject == TriggerSubject::SourceOrMatching
        && trigger.spec.from_zone == Some(AbilityZone::Battlefield)
        && trigger.spec.to_zone == Some(AbilityZone::Graveyard)
        && matches!(
            condition,
            ir::Condition::ObjectMatches {
                object: ir::ObjectRef::EventSubject,
                filter: ir::ObjectFilter::Counters {
                    kind: None,
                    comparison: ir::Comparison::Greater,
                    value: ir::Expr::Constant(0),
                },
            }
        )
    {
        trigger.spec.intervening_condition = Some(TriggerConditionSpec::DepartedObjectHadCounters);
        trigger.captures = Some(vec![crate::TriggerCapture::ZoneChangePredecessor]);
        return true;
    }
    false
}

/// "Whenever a player attacks, if they ...": the condition names the player
/// who declares the attack, so the observer stores that player before the
/// condition is asked (rule 508.1). The body keeps the same capture.
pub(super) fn name_declaring_player(condition: &ir::Condition, trigger: &mut NodeTrigger) {
    let any_attack = trigger.spec.event == TriggerEventKind::AttackersDeclared
        && trigger.spec.subject == TriggerSubject::Any
        && trigger.spec.controller_scope == crate::TriggerControllerScope::Any
        && trigger.spec.additional_events.is_empty()
        && trigger.alternatives.is_empty()
        && trigger.captures.is_none();
    if any_attack {
        let mut named = NamesEventPlayer { found: false };
        condition.walk(&mut named);
        if named.found {
            trigger.captures = Some(vec![crate::TriggerCapture::AttackingPlayer]);
        }
    }
}

struct NamesEventPlayer {
    found: bool,
}

impl Visitor for NamesEventPlayer {
    fn player_ref(&mut self, player: &ir::PlayerRef) -> bool {
        self.found |= matches!(player, ir::PlayerRef::EventSubject);
        !self.found
    }
}

/// Both operands are facts of the damage event (CR 120.4, 603.2c, 603.4).
/// Keep the test on the observer so it neither re-reads a departed creature
/// nor confuses the amount of a recipient with a source's aggregate.
fn damage_amount(condition: &ir::Condition, trigger: &mut NodeTrigger) -> bool {
    use crate::TriggerObservationCondition as Observation;
    let TriggerSubject::MatchingDamage(watch) = trigger.spec.subject else {
        return false;
    };
    if trigger.spec.event != TriggerEventKind::Damage
        || trigger.damage_subject != Some(ir::DamageSubject::Source)
    {
        return false;
    }
    let ir::Condition::Compare {
        left: ir::Expr::EventAmount,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value,
            },
    } = condition
    else {
        return false;
    };
    let observed = &mut trigger.spec.observation_condition;
    if watch.tests_each_recipient()
        && observed.is_none()
        && let ir::Expr::Constant(value) = value
        && let Ok(amount) = u32::try_from(*value)
        && amount > 0
    {
        *observed = Some(Observation::RecipientDamageEquals(amount));
        return true;
    }
    if watch.tests_recipient_toughness()
        && matches!(
            value,
            ir::Expr::ObjectProperty {
                object: ir::ObjectRef::Damage(ir::DamageSubject::Recipient),
                property: ir::Property::Toughness,
                information: ir::Information::CurrentOrLastKnown,
            }
        )
        && let Some(Observation::DamagedPermanent(predicate)) = observed
    {
        *observed = Some(Observation::DamageEqualsToughness(predicate.clone()));
        return true;
    }
    false
}

/// Bind the source for the query, or the entering source for cast provenance
/// and the live attachment. Return false if the observer cannot supply it.
pub(super) fn lower(
    lowering: &mut super::super::context::Lowering,
    condition: &ir::Condition,
    trigger: &mut NodeTrigger,
) -> bool {
    // A grouped trigger has its own captures, which this condition keeps.
    if super::super::cast_facts::group_entry_condition(condition, trigger) {
        return true;
    }
    if !trigger.alternatives.is_empty()
        || trigger.captures.is_some()
        || !trigger.spec.additional_events.is_empty()
        || trigger.spec.intervening_condition.is_some()
    {
        return false;
    }
    if damage_amount(condition, trigger) {
        return true;
    }
    // "If it isn't being declared as an attacker" is a fact of the tap, so
    // the observer of the tap tests it once (rules 508.1f and 603.4).
    if trigger.spec.event == TriggerEventKind::PermanentTapped
        && trigger.spec.observation_condition.is_none()
        && matches!(
            super::super::flow::polarity(condition),
            (
                ir::Condition::Outcome(ir::PriorOutcome::TappedForAttacking),
                true
            )
        )
    {
        trigger.spec.observation_condition =
            Some(crate::TriggerObservationCondition::NotDeclaredAsAttacker);
        return true;
    }
    if trigger.spec.event == TriggerEventKind::StepOrPhase
        && trigger.spec.controller_scope == crate::TriggerControllerScope::SourceController
        && opponent_controls_more_lands(condition)
    {
        trigger.spec.intervening_condition = Some(TriggerConditionSpec::OpponentControlsMoreLands);
        return true;
    }
    // Both checks follow the source's attachment, then test that object's
    // current attachment against the battlefield creature set (603.4).
    if trigger.spec.event == TriggerEventKind::StepOrPhase
        && trigger.spec.subject == TriggerSubject::Any
        && matches!(condition, ir::Condition::ObjectMatches {
            object: ir::ObjectRef::AttachedToCurrentOrLastKnown(source),
            filter: ir::ObjectFilter::AttachedTo(filter),
        } if matches!(source.as_ref(), ir::ObjectRef::Source)
            && matches!(filter.as_ref(), ir::ObjectFilter::InSet(objects)
                if matches!(objects.as_ref(), ir::ObjectSet::Zone {
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    kind: ir::ObjectKind::Permanent,
                    filter: ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature),
                })))
    {
        trigger.spec.subject = TriggerSubject::AttachedObject;
        trigger.spec.intervening_condition =
            Some(TriggerConditionSpec::AttachedObjectHasRelatedPermanent {
                relation: crate::ObjectRelationKind::Attachment,
                permanent_type: crate::PermanentType::Creature,
            });
        trigger.reads_source = true;
        return true;
    }
    // The attack observer and resolution both evaluate this live controller
    // condition; neither check may be replaced with an occurrence snapshot.
    if trigger.spec.event == TriggerEventKind::AttackersDeclared
        && trigger.spec.subject == TriggerSubject::Source
        && let Some(condition @ EffectCondition::SourceControllerHandSizeAtLeast(_)) =
            crate::oracle_node::scoped::hand_size_guard(condition)
    {
        trigger.spec.intervening_condition = Some(TriggerConditionSpec::All(vec![condition]));
        return true;
    }
    // The source is checked at occurrence and again at resolution (603.4).
    if trigger.spec.event == TriggerEventKind::AttackersDeclared
        && trigger.spec.subject == TriggerSubject::Source
        && matches!(condition, ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::Not(inner),
        } if matches!(inner.as_ref(), ir::ObjectFilter::State(ir::ObjectState::Suspected)))
    {
        trigger.spec.intervening_condition =
            Some(TriggerConditionSpec::All(vec![EffectCondition::Not(
                Box::new(EffectCondition::ObjectIsSuspected),
            )]));
        return true;
    }
    // The move reason is fixed by the event and remains true at resolution.
    if trigger.spec.event == TriggerEventKind::ZoneChange
        && trigger.spec.zone_change_reason == crate::ZoneChangeReasonFilter::Any
        && matches!(condition, ir::Condition::Not(inner) if matches!(inner.as_ref(), ir::Condition::EventWasSacrifice))
    {
        trigger.spec.zone_change_reason = crate::ZoneChangeReasonFilter::NotSacrifice;
        return true;
    }
    if counter_condition(condition, trigger) {
        return true;
    }
    // A departing host's subtype is a last-known characteristic. It is
    // fixed for both checks of an intervening condition (603.4, 603.10a).
    if trigger.spec.event == TriggerEventKind::ZoneChange
        && trigger.spec.subject == TriggerSubject::AttachedObject
        && trigger.spec.from_zone == Some(AbilityZone::Battlefield)
        && trigger.spec.to_zone == Some(AbilityZone::Graveyard)
        && let ir::Condition::ObjectMatches {
            object: ir::ObjectRef::EventSubject,
            filter: ir::ObjectFilter::Subtype(subtype),
        } = condition
        && let Some(name) = super::vocabulary::creature_type_name(subtype)
    {
        trigger.spec.subject = TriggerSubject::AttachedObjectMatching;
        trigger.spec.object_filter = Some(crate::TargetSpecPredicate::PermanentSubtype(
            name.to_owned(),
        ));
        return true;
    }
    if trigger.spec.event == TriggerEventKind::StepOrPhase
        && trigger.spec.controller_scope == crate::TriggerControllerScope::SourceController
        && let Some((ir::PlayerRef::AbilityController, filter, 1)) =
            super::super::values::control_count(condition)
        && let Some(ir::ObjectFilter::Property {
            property: ir::Property::Power,
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::GreaterOrEqual,
                    value: ir::Expr::Constant(power),
                },
        }) = super::super::targets::creature_refinement(filter)
    {
        trigger.spec.intervening_condition = Some(TriggerConditionSpec::All(vec![
            EffectCondition::ControllerControlsCreaturePowerAtLeast(*power),
        ]));
        return true;
    }
    let optional = lowering.optional_cost();
    if super::super::cast_facts::entry_condition(condition, trigger, optional) {
        return true;
    }
    let entry = trigger.spec.event == TriggerEventKind::ZoneChange
        && trigger.spec.subject == TriggerSubject::Source
        && trigger.spec.from_zone.is_none()
        && trigger.spec.to_zone == Some(AbilityZone::Battlefield);
    let named = if entry {
        if let ir::Condition::ObjectMatches {
            object: ir::ObjectRef::AttachedTo(source),
            filter: ir::ObjectFilter::HasKeyword(keyword),
        } = condition
            && matches!(source.as_ref(), ir::ObjectRef::Source)
            && lowering.host_type().is_some()
        {
            super::super::keyword::granted(lowering, keyword)
                .ok()
                .map(|keyword| TriggerConditionSpec::AttachedObjectHasKeyword { keyword })
        } else if let ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::State(ir::ObjectState::CostPaid(cost)),
        } = condition
        {
            if matches!(cost, ir::CastCost::Prowl) {
                Some(TriggerConditionSpec::SourceProwlPaid)
            } else if matches!(cost, ir::CastCost::Spectacle) {
                Some(TriggerConditionSpec::SourceSpectaclePaid)
            } else if matches!(cost, ir::CastCost::WebSlinging) {
                Some(TriggerConditionSpec::SourceWasWebSlung)
            } else {
                None
            }
        } else if matches!(condition, ir::Condition::ObjectMatches {
            object: ir::ObjectRef::AttachedTo(source), filter: ir::ObjectFilter::Tapped
        } if matches!(source.as_ref(), ir::ObjectRef::Source))
        {
            Some(TriggerConditionSpec::AttachedObjectIsTapped)
        } else {
            None
        }
    } else if trigger.spec.event == TriggerEventKind::StepOrPhase
        && trigger.spec.step == Some(TriggerStep::End)
        && matches!(
            trigger.spec.subject,
            TriggerSubject::Any | TriggerSubject::Source
        )
        && source_did_not_attack(condition)
    {
        trigger.spec.subject = TriggerSubject::Source;
        trigger.reads_source = true;
        Some(TriggerConditionSpec::All(vec![
            EffectCondition::ObjectDidNotAttackThisTurn,
        ]))
    } else if trigger.spec.event == TriggerEventKind::StepOrPhase
        && trigger.spec.step == Some(TriggerStep::End)
        && matches!(
            trigger.spec.subject,
            TriggerSubject::Any | TriggerSubject::Source
        )
        && source_damaged_opponent(condition)
    {
        trigger.spec.subject = TriggerSubject::Source;
        trigger.reads_source = true;
        Some(TriggerConditionSpec::All(vec![
            EffectCondition::ObjectDealtDamageToOpponentThisTurn,
        ]))
    } else {
        None
    };
    if let Some(named) = named {
        trigger.spec.intervening_condition = Some(named);
        true
    } else {
        false
    }
}

fn source_did_not_attack(condition: &ir::Condition) -> bool {
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter,
    } = condition
    else {
        return false;
    };
    let test = if let ir::ObjectFilter::Condition(condition) = filter
        && let ir::Condition::Not(test) = condition.as_ref()
    {
        test
    } else if let ir::ObjectFilter::Not(filter) = filter
        && let ir::ObjectFilter::Condition(test) = filter.as_ref()
    {
        test
    } else {
        return false;
    };
    matches!(
        super::super::turn_history::history_at_least_one(test),
        Some(ir::EventSpec::Object {
            event: ir::ObjectEvent::Attacks,
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Candidate),
        })
    )
}

fn source_damaged_opponent(condition: &ir::Condition) -> bool {
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter: ir::ObjectFilter::Condition(history),
    } = condition
    else {
        return false;
    };
    let ir::Condition::Compare {
        left:
            ir::Expr::EventHistory {
                event,
                window: ir::HistoryWindow::ThisTurn,
                measure: ir::HistoryMeasure::Occurrences,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = history.as_ref()
    else {
        return false;
    };
    matches!(
        event.as_ref(),
        ir::EventSpec::Damage(ir::DamageEvent {
            source_kind: ir::ObjectKind::Permanent,
            sources: ir::ObjectFilter::SameObject(ir::ObjectRef::Candidate),
            recipients: ir::DamageRecipients::Players(ir::PlayerSet::OpponentsOf(
                ir::PlayerRef::AbilityController
            )),
            grouping: ir::DamageGrouping::SourceRecipient,
            subject: ir::DamageSubject::Source,
            kind: ir::DamageKind::Any,
        })
    )
}

pub(super) fn last_turn_spells(condition: &ir::Condition) -> Option<TriggerConditionSpec> {
    if let ir::Condition::ExistsPlayer {
        players: ir::PlayerSet::All,
        binding,
        condition,
    } = condition
    {
        let (ir::PlayerSet::One(ir::PlayerRef::Bound(caster)), ir::Comparison::GreaterOrEqual, 2) =
            last_turn_cast_count(condition)?
        else {
            return None;
        };
        return (caster.0 == binding.0)
            .then_some(TriggerConditionSpec::PlayerCastTwoOrMoreSpellsLastTurn);
    }
    matches!(
        last_turn_cast_count(condition)?,
        (ir::PlayerSet::All, ir::Comparison::Equal, 0)
    )
    .then_some(TriggerConditionSpec::NoSpellsCastLastTurn)
}

fn last_turn_cast_count(
    condition: &ir::Condition,
) -> Option<(&ir::PlayerSet, &ir::Comparison, i64)> {
    let ir::Condition::Compare {
        left:
            ir::Expr::EventHistory {
                event,
                window: ir::HistoryWindow::LastTurn,
                measure: ir::HistoryMeasure::Occurrences,
            },
        test:
            ir::NumberTest::Compare {
                comparison,
                value: ir::Expr::Constant(value),
            },
    } = condition
    else {
        return None;
    };
    let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players,
        spells: ir::ObjectFilter::Any,
    } = event.as_ref()
    else {
        return None;
    };
    Some((players, comparison, *value))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lower(condition: &ir::Condition, trigger: &mut NodeTrigger) -> bool {
        super::lower(
            &mut super::super::super::context::Lowering::default(),
            condition,
            trigger,
        )
    }

    #[test]
    fn hand_count_attack_compiles_a_live_condition_program() {
        use crate::oracle_node::CompilePath;
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f821",
            "name": "Hand Guard Witness", "layout": "normal", "mana_cost": "{1}",
            "type_line": "Creature — Human", "power": "2", "toughness": "2",
            "oracle_text": "Whenever this creature attacks, if you have ten or more cards in hand, it gets +10/+10 until end of turn."
        })).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[0];
        let condition = ability.condition_program.as_ref().unwrap();
        assert!(condition.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::PlayerHandSize,
                ..
            }
        )));
        assert!(
            condition
                .operations
                .iter()
                .any(|op| matches!(op, vizier_rules::Operation::ConstInt { value: 10, .. }))
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn hand_count_guard_binds_only_source_attack_and_controller_hand() {
        let mut json = serde_json::json!({"kind":"Compare","args":{
            "left":{"kind":"CountObjects","args":{"kind":"Zone","args":{
                "scope":{"Players":{"zone":"Hand","players":{"kind":"One","args":{"kind":"AbilityController"}}}},
                "kind":"Card","filter":{"kind":"Any"}}}},
            "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":10}}}
        }});
        let parse = |value| serde_json::from_value::<ir::Condition>(value).unwrap();
        let mut attack = trigger(false);
        attack.spec.event = TriggerEventKind::AttackersDeclared;
        attack.spec.subject = TriggerSubject::Source;
        assert!(lower(&parse(json.clone()), &mut attack));
        assert_eq!(
            attack.spec.intervening_condition,
            Some(TriggerConditionSpec::All(vec![
                EffectCondition::SourceControllerHandSizeAtLeast(10)
            ]))
        );
        assert!(!lower(&parse(json.clone()), &mut trigger(false)));
        json["args"]["left"]["args"]["args"]["scope"]["Players"]["zone"] = "Graveyard".into();
        let mut other = trigger(false);
        other.spec.event = TriggerEventKind::AttackersDeclared;
        other.spec.subject = TriggerSubject::Source;
        assert!(!lower(&parse(json), &mut other));
    }

    #[test]
    fn source_attack_guard_preserves_incarnation_and_turn() {
        let mut json = serde_json::json!({"kind":"ObjectMatches","args":{
            "object":{"kind":"Source"},"filter":{"kind":"Not","args":{
                "kind":"Condition","args":{"kind":"Compare","args":{
                    "left":{"kind":"EventHistory","args":{
                        "event":{"Object":{"event":"Attacks","objects":{
                            "kind":"SameObject","args":{"kind":"Candidate"}}}},
                        "measure":"Occurrences","window":"ThisTurn"}},
                    "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual",
                        "value":{"kind":"Constant","args":1}}}}}}}}});
        let parse = |value| serde_json::from_value::<ir::Condition>(value).unwrap();
        let mut end = trigger(false);
        assert!(lower(&parse(json.clone()), &mut end));
        assert_eq!(end.spec.subject, TriggerSubject::Source);
        assert_eq!(
            end.spec.intervening_condition,
            Some(TriggerConditionSpec::All(vec![
                EffectCondition::ObjectDidNotAttackThisTurn
            ]))
        );
        json["args"]["filter"]["args"]["args"]["args"]["left"]["args"]["window"] =
            "ThisCombat".into();
        assert!(!lower(&parse(json), &mut trigger(false)));
    }

    #[test]
    fn departed_counter_guard_binds_only_the_source_death() {
        let mut event = trigger(true);
        event.spec.from_zone = Some(AbilityZone::Battlefield);
        event.spec.to_zone = Some(AbilityZone::Graveyard);
        let condition: ir::Condition =
            serde_json::from_value(serde_json::json!({"kind":"ObjectMatches","args":{
                "object":{"kind":"Source"}, "filter":{"kind":"Counters","args":{
                    "kind":null,"comparison":"Greater","value":{"kind":"Constant","args":0}
                }}
            }}))
            .unwrap();
        let mut accepted = event.clone();
        assert!(lower(&condition, &mut accepted));
        assert_eq!(
            accepted.spec.intervening_condition,
            Some(TriggerConditionSpec::DepartedObjectHadCounters)
        );
        event.spec.to_zone = Some(AbilityZone::Exile);
        assert!(!lower(&condition, &mut event));
        let mut other = condition.clone();
        if let ir::Condition::ObjectMatches { object, .. } = &mut other {
            *object = ir::ObjectRef::EventSubject;
        }
        let mut death = trigger(true);
        death.spec.from_zone = Some(AbilityZone::Battlefield);
        death.spec.to_zone = Some(AbilityZone::Graveyard);
        assert!(!lower(&other, &mut death));
        death.spec.subject = TriggerSubject::SourceOrMatching;
        let mut observed = death.clone();
        assert!(lower(&other, &mut observed));
        assert_eq!(
            observed.captures,
            Some(vec![crate::TriggerCapture::ZoneChangePredecessor])
        );
        assert_eq!(
            observed.spec.intervening_condition,
            Some(TriggerConditionSpec::DepartedObjectHadCounters)
        );
        death.spec.from_zone = Some(AbilityZone::Hand);
        assert!(!lower(&other, &mut death));
    }
    use crate::{SourceTapCondition, TriggerControllerScope};

    #[test]
    fn non_sacrifice_reason_is_bound_only_to_zone_events() {
        let condition: ir::Condition = serde_json::from_value(serde_json::json!({
            "kind":"Not", "args":{"kind":"EventWasSacrifice"}
        }))
        .unwrap();
        let mut zone = trigger(false);
        zone.spec.event = TriggerEventKind::ZoneChange;
        assert!(lower(&condition, &mut zone));
        assert_eq!(
            zone.spec.zone_change_reason,
            crate::ZoneChangeReasonFilter::NotSacrifice
        );
        assert!(!lower(&condition, &mut trigger(false)));
        assert!(!lower(&condition, &mut zone));
    }

    #[test]
    fn normal_compile_non_sacrifice_trigger_keeps_payment() {
        use crate::oracle_node::CompilePath;
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = crate::oracle_node::tests::probe_source(
            "Artifact",
            "Whenever an artifact you control is put into a graveyard from the battlefield, if it wasn't sacrificed, you may pay {3}. If you do, draw a card.",
        );
        let (path, result) = grammar.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            grammar.audit_nodes(&source)
        );
        let compiled = result.unwrap();
        let trigger = compiled.abilities[0].spec.trigger.as_ref().unwrap();
        assert_eq!(
            trigger.zone_change_reason,
            crate::ZoneChangeReasonFilter::NotSacrifice
        );
        assert!(trigger.resolution_payment.is_some());
    }

    #[test]
    fn unique_life_predicate_checks_comparison_and_bindings() {
        let mut json = serde_json::json!({"kind":"ExistsPlayer","args":{
            "players":{"kind":"All"}, "binding":0,
            "condition":{"kind":"Compare","args":{
                "left":{"kind":"PlayerNumber","args":{"player":{"kind":"Bound","args":0},"number":"Life"}},
                "test":{"kind":"Compare","args":{"comparison":"Greater","value":{
                    "kind":"AmongPlayers","args":{"players":{"kind":"OthersThan","args":{"kind":"Bound","args":0}},"number":"Life","aggregation":"Maximum"}
                }}}
            }}
        }});
        let condition: ir::Condition = serde_json::from_value(json.clone()).unwrap();
        assert!(unique_greatest_life_exists(&condition));
        json["args"]["condition"]["args"]["test"]["args"]["comparison"] =
            serde_json::json!("GreaterOrEqual");
        let condition: ir::Condition = serde_json::from_value(json.clone()).unwrap();
        assert!(!unique_greatest_life_exists(&condition));
        json["args"]["condition"]["args"]["test"]["args"]["comparison"] =
            serde_json::json!("Greater");
        json["args"]["condition"]["args"]["test"]["args"]["value"]["args"]["players"]["args"]["args"] =
            serde_json::json!(1);
        let condition: ir::Condition = serde_json::from_value(json).unwrap();
        assert!(!unique_greatest_life_exists(&condition));
    }

    fn trigger(entry: bool) -> NodeTrigger {
        let mut spec = crate::ability_spec::step_trigger_spec(
            TriggerStep::End,
            TriggerControllerScope::Any,
            SourceTapCondition::Any,
        );
        if entry {
            spec.event = TriggerEventKind::ZoneChange;
            spec.step = None;
            spec.subject = TriggerSubject::Source;
            spec.to_zone = Some(AbilityZone::Battlefield);
        }
        NodeTrigger::single(spec, false)
    }

    #[test]
    fn departed_host_subtype_uses_lki_and_refuses_other_bindings() {
        let mut death = trigger(false);
        death.spec.event = TriggerEventKind::ZoneChange;
        death.spec.step = None;
        death.spec.subject = TriggerSubject::AttachedObject;
        death.spec.from_zone = Some(AbilityZone::Battlefield);
        death.spec.to_zone = Some(AbilityZone::Graveyard);
        let mut json = serde_json::json!({"kind":"ObjectMatches","args":{
            "object":{"kind":"EventSubject"}, "filter":{"kind":"Subtype","args":"Horror"}}});
        let condition: ir::Condition = serde_json::from_value(json.clone()).unwrap();
        let mut lowered = death.clone();
        assert!(lower(&condition, &mut lowered));
        assert_eq!(lowered.spec.subject, TriggerSubject::AttachedObjectMatching);
        assert_eq!(
            lowered.spec.object_filter,
            Some(crate::TargetSpecPredicate::PermanentSubtype(
                "Horror".into()
            ))
        );
        assert!(lowered.spec.intervening_condition.is_none());

        json["args"]["filter"]["args"] = "Elf".into();
        let elf: ir::Condition = serde_json::from_value(json.clone()).unwrap();
        let mut other = death.clone();
        assert!(lower(&elf, &mut other));
        assert_eq!(
            other.spec.object_filter,
            Some(crate::TargetSpecPredicate::PermanentSubtype("Elf".into()))
        );
        json["args"]["object"]["kind"] = "Source".into();
        let source: ir::Condition = serde_json::from_value(json).unwrap();
        assert!(!lower(&source, &mut death.clone()));
        death.spec.to_zone = Some(AbilityZone::Exile);
        assert!(!lower(&condition, &mut death));
    }

    #[test]
    fn source_cast_provenance_requires_source_entry() {
        for (cost, expected) in [
            ("Prowl", TriggerConditionSpec::SourceProwlPaid),
            ("Spectacle", TriggerConditionSpec::SourceSpectaclePaid),
            ("WebSlinging", TriggerConditionSpec::SourceWasWebSlung),
        ] {
            let value = serde_json::json!({"kind":"ObjectMatches","args":{
                "object":{"kind":"Source"}, "filter":{"kind":"State","args":{"CostPaid":cost}}}});
            let condition: ir::Condition = serde_json::from_value(value).unwrap();
            let mut step = trigger(false);
            assert!(!lower(&condition, &mut step));
            assert_eq!(step.spec.intervening_condition, None);
            let mut entry = trigger(true);
            assert!(lower(&condition, &mut entry));
            assert_eq!(entry.spec.intervening_condition, Some(expected));
        }
    }

    #[test]
    fn attached_tapped_guard_requires_the_entering_source() {
        let mut value = serde_json::json!({"kind":"ObjectMatches","args":{
            "object":{"kind":"AttachedTo","args":{"kind":"Source"}},
            "filter":{"kind":"Tapped"}}});
        let condition: ir::Condition = serde_json::from_value(value.clone()).unwrap();
        let mut entry = trigger(true);
        assert!(lower(&condition, &mut entry));
        assert_eq!(
            entry.spec.intervening_condition,
            Some(TriggerConditionSpec::AttachedObjectIsTapped)
        );
        assert!(!lower(&condition, &mut trigger(false)));
        value["args"]["object"]["args"]["kind"] = "EventSubject".into();
        let other: ir::Condition = serde_json::from_value(value).unwrap();
        assert!(!lower(&other, &mut trigger(true)));
    }

    #[test]
    fn attached_host_relation_guard_rejects_other_operands() {
        let mut value = serde_json::json!({"kind":"ObjectMatches","args":{
            "object":{"kind":"AttachedToCurrentOrLastKnown","args":{"kind":"Source"}},
            "filter":{"kind":"AttachedTo","args":{"kind":"InSet","args":{
                "kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent",
                    "filter":{"kind":"CardType","args":"Creature"}}
            }}}
        }});
        let condition: ir::Condition = serde_json::from_value(value.clone()).unwrap();
        let mut step = trigger(false);
        assert!(lower(&condition, &mut step));
        assert_eq!(step.spec.subject, TriggerSubject::AttachedObject);
        value["args"]["filter"]["args"]["args"]["args"]["filter"]["args"] = "Land".into();
        let other: ir::Condition = serde_json::from_value(value).unwrap();
        assert!(!lower(&other, &mut trigger(false)));
        assert!(!lower(&condition, &mut trigger(true)));
    }

    #[test]
    fn damage_history_binds_source_and_rejects_different_history() {
        let mut value = serde_json::json!({"kind":"ObjectMatches","args":{
            "object":{"kind":"Source"}, "filter":{"kind":"Condition","args":{
                "kind":"Compare","args":{
                    "left":{"kind":"EventHistory","args":{"window":"ThisTurn","measure":"Occurrences",
                        "event":{"Damage":{"source_kind":"Permanent","sources":{"kind":"SameObject","args":{"kind":"Candidate"}},
                        "recipients":{"Players":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}}},
                        "grouping":"SourceRecipient","subject":"Source","kind":"Any"}}}},
                    "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}}}}}});
        let condition: ir::Condition = serde_json::from_value(value.clone()).unwrap();
        let mut step = trigger(false);
        assert!(lower(&condition, &mut step));
        assert_eq!(step.spec.subject, TriggerSubject::Source);
        assert!(step.reads_source);
        assert_eq!(
            step.spec.intervening_condition,
            Some(TriggerConditionSpec::All(vec![
                EffectCondition::ObjectDealtDamageToOpponentThisTurn
            ]))
        );
        value["args"]["filter"]["args"]["args"]["test"]["args"]["value"]["args"] = 2.into();
        let condition: ir::Condition = serde_json::from_value(value).unwrap();
        assert!(!lower(&condition, &mut trigger(false)));
    }
}

#[cfg(test)]
#[test]
fn opponent_land_count_requires_the_bound_opponent_and_strict_comparison() {
    let mut value = serde_json::json!({"kind":"ExistsPlayer","args":{
        "binding":0,"players":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}},
        "condition":{"kind":"Compare","args":{
            "left":{"kind":"CountObjects","args":{"kind":"Zone","args":{
                "scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[
                    {"kind":"CardType","args":"Land"},
                    {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"Bound","args":0}}}
                ]}}}},
            "test":{"kind":"Compare","args":{"comparison":"Greater","value":{
                "kind":"CountObjects","args":{"kind":"Zone","args":{
                    "scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[
                        {"kind":"CardType","args":"Land"},
                        {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}
                    ]}}}}}}
        }}
    }});
    let parse = |v| serde_json::from_value::<ir::Condition>(v).unwrap();
    assert!(opponent_controls_more_lands(&parse(value.clone())));
    value["args"]["condition"]["args"]["test"]["args"]["comparison"] = "GreaterOrEqual".into();
    assert!(!opponent_controls_more_lands(&parse(value.clone())));
    value["args"]["condition"]["args"]["test"]["args"]["comparison"] = "Greater".into();
    value["args"]["binding"] = 1.into();
    assert!(!opponent_controls_more_lands(&parse(value)));
}
