//! Classify a non-targeted group exile and return of its actual arrivals.
//!
//! Match the chosen set, actual zone arrivals, and delayed return together.
use ir::{
    Count, EventZone, Instruction, ObjectFilter as F, ObjectKind, ObjectPhase, ObjectRef,
    ObjectSet, Operation, PlayerRef, PlayerSet, ZoneScope,
};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

/// Nonland remains a negative card-type filter, including mixed-type objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ExileSelectedOwnNonlandsUntilEndStep;

#[cfg(test)]
fn classify(ability: &ir::Ability) -> Option<ExileSelectedOwnNonlandsUntilEndStep> {
    let ir::Ability::Triggered {
        event,
        announcement,
        body,
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
    } = ability
    else {
        return None;
    };
    classify_parts(event, announcement, body)
}

pub(super) fn classify_parts(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<ExileSelectedOwnNonlandsUntilEndStep> {
    if !super::super::is_source_entry(event) || !super::super::unannounced(announcement) {
        return None;
    }
    let [
        Instruction::Effect {
            result: chosen,
            operation:
                Operation::ChooseObjects {
                    player: PlayerRef::AbilityController,
                    objects:
                        ObjectSet::Zone {
                            kind: ObjectKind::Permanent,
                            scope: ZoneScope::Shared(EventZone::Battlefield),
                            filter,
                        },
                    count: Count::AnyNumber,
                    constraints,
                },
        },
        Instruction::Effect {
            result: moved,
            operation:
                Operation::Move {
                    objects: ObjectSet::Selected(selected),
                    destination:
                        ir::MovementDestination::Exile {
                            visibility: ir::ExileVisibility::FaceUp,
                            arrival,
                        },
                    qualifiers,
                },
        },
        Instruction::Effect {
            operation: delayed, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !constraints.is_empty()
        || selected.0 != chosen.0
        || !qualifiers.is_empty()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !own_other_nonlands(filter)
    {
        return None;
    }
    let delayed = super::super::delayed_events::next_end_step(delayed)?;
    let Operation::Move {
        objects:
            ObjectSet::InZone {
                objects,
                zone: EventZone::Exile,
            },
        destination:
            ir::MovementDestination::Battlefield {
                controller: ir::EntryController::Player(PlayerRef::AbilityController),
                arrival,
            },
        qualifiers,
    } = super::super::single_operation(delayed)?
    else {
        return None;
    };
    if !matches!(objects.as_ref(), ObjectSet::Transition { result, phase: ObjectPhase::After } if result.0 == moved.0)
        || !qualifiers.is_empty()
        || arrival.controller.is_some()
        || arrival.tapped
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
    {
        return None;
    }
    Some(ExileSelectedOwnNonlandsUntilEndStep)
}

fn own_other_nonlands(filter: &F) -> bool {
    let F::AllOf(parts) = filter else {
        return false;
    };
    if parts.len() != 4 {
        return false;
    }
    let nonland = parts.iter().filter(|part| matches!(part, F::Not(inner) if matches!(inner.as_ref(), F::CardType(CardType::Land)))).count();
    let controlled = parts
        .iter()
        .filter(|part| {
            matches!(
                part,
                F::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        })
        .count();
    let owned = parts
        .iter()
        .filter(|part| {
            matches!(
                part,
                F::OwnedBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        })
        .count();
    let other = parts.iter().filter(|part| matches!(part, F::Not(inner) if matches!(inner.as_ref(), F::SameObject(ObjectRef::Source)))).count();
    (nonland, controlled, owned, other) == (1, 1, 1, 1)
}

#[cfg(test)]
mod tests {
    use serde_json::Value;
    fn ability() -> Value {
        serde_json::from_str(include_str!("testdata/yorion-v240-entry-ability.json")).unwrap()
    }
    fn parses_and_matches(value: Value) -> bool {
        let ability: oracle_ir_grammar::model::ir::Ability = serde_json::from_value(value).unwrap();
        super::classify(&ability).is_some()
    }
    #[test]
    fn printed_selection_requires_owned_controlled_nonland_and_actual_exile_arrivals() {
        let original = ability();
        assert!(parses_and_matches(original.clone()));
        let mut wrong = original.clone();
        wrong["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["objects"]["args"]["filter"]["args"].as_array_mut().unwrap().remove(2);
        assert!(!parses_and_matches(wrong));
        let mut wrong = original.clone();
        wrong["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["objects"]["args"] =
            17.into();
        assert!(!parses_and_matches(wrong));
        let mut wrong = original;
        wrong["args"]["body"]["instructions"][2]["args"]["operation"]["args"]["body"]["instructions"]
            [0]["args"]["operation"]["args"]["objects"]["args"]["objects"]["args"]["result"] =
            17.into();
        assert!(!parses_and_matches(wrong));
    }
    #[test]
    fn printed_yorion_full_card_compiles_and_renders() {
        let source = r#"{"oracle_id":"e15504a7-2b67-4185-b916-172145f10b19","name":"Yorion, Sky Nomad","layout":"normal","mana_cost":"{3}{W/U}{W/U}","type_line":"Legendary Creature — Bird Serpent","oracle_text":"Companion — Your starting deck contains at least twenty cards more than the minimum deck size. (If this card is your chosen companion, you may put it into your hand from outside the game for {3} as a sorcery.)\nFlying\nWhen Yorion enters, exile any number of other nonland permanents you own and control. Return those cards to the battlefield at the beginning of the next end step.","power":"4","toughness":"5"}"#;
        let compiled = crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
            .expect("printed Yorion");
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&bytes).expect("pack");
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let rendered = report
            .blocks
            .iter()
            .map(|block| block.plain_text(&pack.catalog).unwrap())
            .collect::<Vec<_>>();
        assert!(rendered.iter().any(|line| line == "When Yorion enters, exile any number of other nonland permanents you own and control. Return those cards to the battlefield at the beginning of the next end step."));
    }
}
