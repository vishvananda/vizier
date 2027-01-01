//! Current legal source incarnations for an evaluated prevention instruction.

use crate::game::MagicEngine;
use crate::state::{ObjectRole, SourceChoiceInstruction, ZoneKind};
use vizier_core::ObjectId;

pub(super) fn candidates(engine: &MagicEngine, request: SourceChoiceInstruction) -> Vec<ObjectId> {
    // No color can be shared with an empty record or a colorless payment.
    if request == SourceChoiceInstruction::Bind(crate::state::ChosenSourceFilter::Color(0)) {
        return Vec::new();
    }
    match request {
        SourceChoiceInstruction::UnblockedCombat { .. } => {
            let mut candidates: Vec<_> =
                crate::state::partial_damage_prevention::unblocked_attackers(engine.active_flow())
                    .collect();
            candidates.sort_unstable();
            candidates.dedup();
            return candidates;
        }
        SourceChoiceInstruction::Redirection(target)
            if engine.state.objects().get(target).is_none() =>
        {
            return Vec::new();
        }
        _ => {}
    }
    let mut candidates = references(engine);
    if let SourceChoiceInstruction::Prevention(filter) | SourceChoiceInstruction::Bind(filter) =
        request
    {
        let query = engine.rules_query();
        // The source has to match when selected. The shield checks it again
        // when the source would deal damage (CR 609.7b and 615.9).
        candidates.retain(|_, source| {
            query
                .source_has_prevention_quality(source, filter)
                .unwrap_or(false)
        });
    }
    candidates.into_keys().collect()
}

/// Choice IDs identify the incarnation being referred to, including a retired source.
/// Resolve only sources currently admitted by 609.7a; never scan arbitrary history.
pub(super) fn reference(
    engine: &MagicEngine,
    selected: ObjectId,
) -> Option<crate::state::ObjectReference> {
    references(engine).remove(&selected)
}

fn references(
    engine: &MagicEngine,
) -> std::collections::BTreeMap<ObjectId, crate::state::ObjectReference> {
    use crate::state::{
        EffectKind, ObjectReference, Representation, RulesSource, TargetRef, TypedValue,
    };
    let query = engine.rules_query();
    let mut result = std::collections::BTreeMap::new();
    let mut add = |mut reference: ObjectReference| {
        if query.resume_information_reference(&mut reference).is_some()
            && let Some(object) = query.reference_object(&reference)
            && !matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.phased_out)
        {
            result.insert(object.id, reference);
        }
    };
    for id in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
        add(ObjectReference::Live(*id));
    }
    for id in engine.objects_in(engine.location(ZoneKind::Command, None)) {
        if engine.state.objects().get(*id).is_some_and(|object| {
            matches!(&object.representation, Representation::CardLike(card) if card.face.face_down.is_none())
        }) {
            add(ObjectReference::Live(*id));
        }
    }
    for id in engine.objects_in(engine.location(ZoneKind::Stack, None)) {
        let Some(object) = engine.state.objects().get(*id) else {
            continue;
        };
        let choices = match &object.role {
            ObjectRole::Spell(spell) => {
                add(ObjectReference::Live(*id));
                &spell.choices
            }
            ObjectRole::StackAbility(ability) => {
                add(ability.source.clone());
                for value in &ability.captured {
                    if let TypedValue::Object(reference) = value {
                        add(reference.clone());
                    }
                }
                &ability.choices
            }
            _ => continue,
        };
        for target in choices.targets() {
            if let TargetRef::Object(id) = target {
                add(ObjectReference::Live(*id));
            }
        }
        for reference in &choices.ordered_objects {
            add(reference.clone());
        }
    }
    for (_, effect) in query.effects() {
        if !query.duration_active(&effect.duration)
            || !matches!(
                &effect.kind,
                EffectKind::Replacement(_)
                    | EffectKind::Prevention(_)
                    | EffectKind::DelayedTrigger(_)
            )
        {
            continue;
        }
        if let RulesSource::Object(reference) = &effect.source {
            // Effect provenance retains the resolved ability occurrence. It
            // is not itself the source of that ability under 113.7. The
            // actual referred source stays eligible under 609.7a, including
            // its exact departed incarnation, without offering a provenance
            // record as a damage source.
            if let Some(source) = effect_ability_source(engine, reference) {
                add(source);
            }
        }
        for value in &effect.captured {
            if let TypedValue::Object(reference) = value {
                add(reference.clone());
            }
        }
    }
    result
}

fn effect_ability_source(
    engine: &MagicEngine,
    reference: &crate::state::ObjectReference,
) -> Option<crate::state::ObjectReference> {
    let query = engine.rules_query();
    let mut reference = reference.clone();
    query.resume_information_reference(&mut reference)?;
    let object = query.reference_object(&reference)?;
    match &object.role {
        ObjectRole::StackAbility(ability) => Some(ability.source.clone()),
        ObjectRole::Spell(_)
        | ObjectRole::Permanent(_)
        | ObjectRole::ZoneCard
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => Some(reference),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::AbilityActivation;
    use crate::game::{MagicCommand, MagicOutcome, Target, test_support};
    use crate::state::{ChosenSourceFilter, ObjectReference};
    use vizier_core::{MatchId, PlayerId};

    pub(in crate::game) fn source_choices_include_referred_departed_incarnations_without_unrelated_history()
     {
        const WARD: &str = "00000000-0000-4000-8000-00000000c064";
        const SOURCE: &str = "00000000-0000-4000-8000-00000000c063";
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000c063","name":"Generic Damage Source","layout":"normal","mana_cost":"{R}","type_line":"Creature","power":"1","toughness":"1","oracle_text":"{0}: This creature deals 3 damage to any target."}"#;
        let ward = r#"{"oracle_id":"00000000-0000-4000-8000-00000000c064","name":"Generic Red Ward","layout":"normal","type_line":"Enchantment","oracle_text":"{0}: The next time a red source of your choice would deal damage to you this turn, prevent that damage."}"#;
        let cards = format!("{}\n{source}\n{ward}", test_support::CARDS);
        let (mut engine, _, mut driver, first, second) = test_support::setup_battlefield(
            MatchId([64; 16]),
            &cards,
            &[SOURCE, WARD],
            &[test_support::BEARS],
        );
        let source = first[0];
        let unrelated = second[0];
        let request = SourceChoiceInstruction::Prevention(ChosenSourceFilter::Color(
            vizier_content_magic::ManaColor::Red.runtime_bit(),
        ));
        assert!(!candidates(&engine, request).contains(&unrelated));
        let outcome = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
            String::new(),
        );
        let MagicOutcome::Suspended(decision) = outcome else {
            panic!("{outcome:?}");
        };
        driver.commit(
            &mut engine,
            PlayerId(1),
            decision.choose_single(Target::Player(PlayerId(1))).unwrap(),
        );
        test_support::move_to_zone(
            &mut engine,
            source,
            ZoneKind::Graveyard,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            900,
        );
        test_support::move_to_zone(
            &mut engine,
            unrelated,
            ZoneKind::Graveyard,
            Some(PlayerId(2)),
            ObjectRole::ZoneCard,
            901,
        );
        let options = candidates(&engine, request);
        assert!(options.contains(&source));
        assert!(!options.contains(&unrelated));
        assert_eq!(
            reference(&engine, source),
            Some(ObjectReference::LastKnown(
                engine.state.last_known.latest_for(source).unwrap()
            ))
        );
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: first[1],
                    ability_ordinal: 0,
                },
            },
        );
        for _ in 0..3 {
            if engine.pending_object_choice_decision().is_some() {
                break;
            }
            driver.pass_holder(&mut engine);
        }
        let decision = engine
            .pending_object_choice_decision()
            .expect("source choice");
        // A committed pass can open a continuation; its answer retains that
        // transaction's command identity even when the chooser is another player.
        driver.next_command = engine.in_flight.as_ref().unwrap().meta.command_id.0;
        driver.checkpoint(&engine);
        driver.commit(
            &mut engine,
            PlayerId(1),
            decision
                .choose(source)
                .expect("retired source remains legal"),
        );
        driver.resolve(&mut engine);
        assert_eq!(
            engine.state.root_instance().players[&PlayerId(1)]
                .life
                .get(),
            20
        );
        assert_eq!(
            crate::MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .unwrap(),
            engine.state
        );
    }
}
