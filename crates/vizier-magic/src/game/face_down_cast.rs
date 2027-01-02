use crate::state::MagicCost as _;
use std::collections::BTreeSet;
use vizier_content_magic::TypeLine;

use vizier_core::{CheckedI64, DenseId, ObjectId};
use vizier_rules::ActionKind;

use super::command::{BoundaryPlan, faulted, rejected};
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CastMethod, FaceOrientation, MagicEventKind, ManaExpiry, ManaUnit, ObjectReference, ObjectRole,
    RegionPlacement, RuleTag, RulesSource, SpellState, StackAbilityState, StackChoices,
    ZoneChangeRequest, ZoneKind,
};

pub(super) const FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS: RuleTag = RuleTag(52);
pub(super) const FACE_DOWN_EXILED_CARD: RuleTag = RuleTag(53);

pub(super) fn is_face_down(engine: &MagicEngine, object: ObjectId) -> bool {
    engine
        .state
        .objects()
        .get(object)
        .and_then(|state| state.representation.card_like())
        .is_some_and(|card| {
            matches!(
                card.face.face_down,
                Some(
                    FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS
                        | super::morph::MORPH_FACE_DOWN
                        | super::manifest::MANIFEST_FACE_DOWN
                        | super::cloak::CLOAK_FACE_DOWN
                        | super::morph::DISGUISE_FACE_DOWN
                        | super::turn_face_down::TURNED_FACE_DOWN
                        | super::manifest::CYBERMAN_FACE_DOWN
                        | super::manifest::FOREST_LAND_FACE_DOWN
                        | super::manifest::FIVE_FIVE_ARTIFACT_FACE_DOWN
                )
            )
        })
}

pub(super) fn push_exiled_face_down_event(
    engine: super::query::RulesQuery<'_>,
    object: ObjectId,
    events: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    push_face_down_event(engine, object, events)
}

pub(super) fn push_exiled_card_hand_knowledge(
    engine: super::query::RulesQuery<'_>,
    request: &ZoneChangeRequest,
    events: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let Some(card) = engine
        .object(request.object)
        .and_then(|state| state.representation.card_like())
    else {
        return Ok(());
    };
    if card.face.face_down != Some(FACE_DOWN_EXILED_CARD) {
        return Ok(());
    }
    let Some(owner) = engine.owner(request.object) else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let crate::state::ZoneDestination::Move { game, location, .. } = &request.destination else {
        return Ok(());
    };
    if *game != engine.address().game || *location != engine.location(ZoneKind::Hand, Some(owner)) {
        return Ok(());
    }
    let successor = successor(request.object).ok_or(EngineFault::EffectIdentity)?;
    if let Some(knowledge) = super::knowledge::moved_object_mutation(
        engine,
        &RulesSource::Rule(FACE_DOWN_EXILED_CARD),
        owner,
        request,
        successor,
    )? {
        events.push(knowledge);
    }
    Ok(())
}

/// Each card goes to exile as a new face-down object (rules 400.7, 406.3).
/// The knowledge of the viewer lasts while the card stays there (406.3a).
/// One pass over the set.
pub(super) fn plan_exile_set(
    query: super::query::RulesQuery<'_>,
    objects: &[ObjectReference],
    viewer: super::evaluator::ExileViewer,
    sink: &mut super::core_action_plan::CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    use super::evaluator::ExileViewer;
    let destination = query.location(ZoneKind::Exile, None);
    let (viewer, looked, rule) = match viewer {
        ExileViewer::Nobody => (None, false, FACE_DOWN_EXILED_CARD),
        ExileViewer::Player(player) => (Some(player), false, FACE_DOWN_EXILED_CARD),
        ExileViewer::Looker(player) => (Some(player), true, FACE_DOWN_EXILED_CARD),
        ExileViewer::ForetoldLessTwo(player) => {
            if objects.len() > 1
                || objects.iter().any(|object| match object {
                    ObjectReference::Live(id) => query.object(*id).is_some_and(|row| {
                        row.location != query.location(ZoneKind::Hand, Some(player))
                            || query.owner(*id) != Some(player)
                    }),
                    ObjectReference::LastKnown(_) => false,
                })
            {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            (Some(player), false, super::foretell::FORETOLD_LESS_TWO)
        }
    };
    let requests = objects
        .iter()
        .filter_map(|reference| match reference {
            ObjectReference::Live(object) if query.object(*object).is_some() => Some(*object),
            ObjectReference::Live(_) | ObjectReference::LastKnown(_) => None,
        })
        .map(|object| {
            ZoneChangeRequest::move_to(
                object,
                query.address().game,
                destination,
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )
            .with_face_down(Some(rule))
        })
        .collect::<Vec<_>>();
    if let Some(viewer) = viewer {
        let after = sink
            .after
            .as_deref_mut()
            .ok_or(EngineFault::InvalidResolutionEffect)?;
        let movements = requests
            .iter()
            .filter(|request| !looked || query.object_knowledge(viewer, request.object).0 != 0)
            .map(|request| {
                Ok((
                    request,
                    successor(request.object).ok_or(EngineFault::EffectIdentity)?,
                ))
            })
            .collect::<Result<Vec<_>, EngineFault>>()?;
        if let Some(knowledge) = super::knowledge::moved_objects_mutation(
            query,
            &RulesSource::Rule(rule),
            viewer,
            &movements,
        )? {
            after.push(knowledge);
        }
    }
    sink.requests.extend(requests);
    Ok(())
}

fn push_face_down_event(
    engine: super::query::RulesQuery<'_>,
    object: ObjectId,
    events: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let Some((mut before, definition)) = engine
        .object(object)
        .and_then(|state| state.representation.card_like())
        .map(|card| (card.face.clone(), card.card_definition()))
    else {
        return Ok(());
    };
    let generation = object
        .generation
        .checked_add(1)
        .ok_or(EngineFault::EffectIdentity)?;
    before.face_down = None;
    before.cast_method = None;
    before.mask_payment = None;
    before.orientation = FaceOrientation::Normal;
    if let Some(definition) = definition {
        before.face = engine
            .pack
            .catalog()
            .card(definition)
            .ok_or(EngineFault::SpellDefinition)?
            .default_face;
    }
    let mut after = before.clone();
    after.face_down = Some(FACE_DOWN_EXILED_CARD);
    events.push(MagicEventKind::FaceStateChanged {
        object: ObjectId::from_parts(object.slot, generation),
        before,
        after,
    });
    Ok(())
}

pub(super) fn register_face_down_profile(
    pack: &crate::CardPack,
    rules: &mut crate::state::CharacteristicRules,
) {
    let exiled_card = crate::state::CopiableValues {
        mana_cost: None,
        // Card names are closed catalog IDs. The opaque face-down
        // projection never exposes this placeholder, and the profile
        // has no name-dependent abilities.
        name: DenseId::from_index(0),
        colors: vizier_content_magic::ColorSet::default(),
        type_line: TypeLine {
            supertypes: vizier_content_magic::TypeList::default(),
            card_types: vizier_content_magic::TypeList::default(),
            subtypes: vizier_content_magic::TypeList::default(),
        },
        abilities: vizier_content_magic::TypeList::default(),
        keywords: vizier_content_magic::TypeList::default(),
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
    };
    rules
        .register_face_down_values(FACE_DOWN_EXILED_CARD, exiled_card.clone())
        .expect("unique face-down exile profile");
    rules
        .register_face_down_values(crate::state::agenda::HIDDEN_AGENDA, exiled_card.clone())
        .expect("unique hidden agenda profile");
    rules
        .register_face_down_values(super::foretell::FORETELL_FACE_DOWN, exiled_card.clone())
        .expect("unique foretold exile profile");
    rules
        .register_face_down_values(super::foretell::FORETOLD_LESS_TWO, exiled_card.clone())
        .expect("unique reduced foretell exile profile");
    let Some(creature) = pack.catalog().registries.card_types.id_for("Creature") else {
        return;
    };
    let two_two = crate::state::CopiableValues {
        type_line: TypeLine {
            card_types: [creature].into(),
            ..exiled_card.type_line
        },
        power: Some(CheckedI64::new(2)),
        toughness: Some(CheckedI64::new(2)),
        ..exiled_card
    };
    rules
        .register_face_down_values(FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS, two_two.clone())
        .expect("unique face-down casting profile");
    rules
        .register_face_down_values(super::morph::MORPH_FACE_DOWN, two_two.clone())
        .expect("unique morph face-down profile");
    super::disguise::register_profile(pack, rules, two_two.clone());
    super::manifest::register_entry_profiles(pack, rules, &two_two);
    rules
        .register_face_down_values(super::turn_face_down::TURNED_FACE_DOWN, two_two.clone())
        .expect("unique turned face-down profile");
    rules
        .register_face_down_values(super::manifest::MANIFEST_FACE_DOWN, two_two)
        .expect("unique manifest face-down profile");
}

pub(super) fn resolve(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    ability: &StackAbilityState,
    player: vizier_core::PlayerId,
    maximum: u16,
) -> MagicOutcome {
    if player != ability.controller {
        return faulted(EngineFault::InvalidResolutionEffect);
    }
    match face_down_spell_allowed(engine, player) {
        Ok(true) => {}
        Ok(false) => return finish(engine, meta, object, None),
        Err(error) => return faulted(error),
    }
    let candidates = candidates_for_ability(engine, ability, maximum);
    if candidates.is_empty() {
        return finish(engine, meta, object, None);
    }
    engine.suspend_resolution_for_object_choice(meta, object, ability.controller, candidates)
}

pub(super) fn current_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(vizier_core::PlayerId, Vec<ObjectId>)> {
    let ability = face_down_cast_ability(engine, object)?;
    if !face_down_spell_allowed(engine, ability.controller).ok()? {
        return None;
    }
    let maximum = face_down_cast_maximum(engine, ability)?;
    let candidates = candidates_for_ability(engine, ability, maximum);
    (!candidates.is_empty()).then_some((ability.controller, candidates))
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    selected: Option<ObjectId>,
) -> MagicOutcome {
    let Some(ability) = face_down_cast_ability(engine, stack_object).cloned() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let source = RulesSource::Object(ObjectReference::Live(stack_object));
    let Some(selected) = selected else {
        return finish_without_cast(engine, meta, stack_object, source);
    };
    match face_down_spell_allowed(engine, ability.controller) {
        Ok(true) => {}
        Ok(false) => return rejected(CommandRejection::IllegalObjectDecision),
        Err(error) => return faulted(error),
    }
    let Some(maximum) = face_down_cast_maximum(engine, &ability) else {
        return faulted(EngineFault::InvalidResolutionEffect);
    };
    if !candidates_for_ability(engine, &ability, maximum).contains(&selected) {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let Some(state) = engine.state.objects().get(selected) else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let Some(card_like) = state.representation.card_like() else {
        return faulted(EngineFault::SpellDefinition);
    };
    let old_location = state.location;
    let before_face = card_like.face.clone();
    let mut after_face = before_face.clone();
    after_face.face_down = Some(FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS);
    after_face.cast_method = Some(FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS);
    after_face.mask_payment = Some(Box::new(
        ability
            .payment
            .payments
            .iter()
            .filter(|payment| payment.requirement.0 == 0)
            .map(|payment| crate::state::FaceDownCastMana {
                kind: payment.kind,
                amount: payment.amount,
                snow: payment.snow,
                restrictions: payment.restrictions.clone(),
            })
            .collect(),
    ));
    let Some(successor) = successor(selected) else {
        return faulted(EngineFault::EffectIdentity);
    };
    let choices = StackChoices::default();
    if ability.activation_cost.is_none() {
        return faulted(EngineFault::InvalidResolutionEffect);
    }
    let spell = ObjectRole::Spell(vizier_core::Shared::new(SpellState {
        controller: ability.controller,
        cast_from: old_location,
        cast_via: CastMethod::Alternative(FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS),
        program: super::query_spell_program::CORE_SPELL_PROGRAM,
        choices,
        cost: crate::state::LockedCost::spell(Vec::new(), 0),
        payment: crate::state::PaymentRecord {
            payments: Vec::new(),
        },
        cast_event: engine.state.next_event,
    }));
    let mut origins = Vec::new();
    if engine.pack.tracks_player_acts()
        && let Err(error) = super::cast_record::entry_for_role(
            engine.rules_query(),
            &spell,
            engine.state.next_timestamp,
            &mut origins,
        )
    {
        return faulted(error);
    }
    let mut cast_request = ZoneChangeRequest::move_to(
        selected,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Stack, None),
        RegionPlacement::Top,
        spell,
    );
    cast_request.entering_designations = origins;
    let mut after = vec![super::resolve::stop_resolving(engine, stack_object)];
    match super::knowledge::moved_object_mutation(
        engine.rules_query(),
        &RulesSource::Rule(FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS),
        ability.controller,
        &cast_request,
        successor,
    ) {
        Ok(Some(event)) => after.push(event),
        Ok(None) => {}
        Err(error) => return faulted(error),
    }
    engine.commit_with_state_based_plan(
        meta,
        source,
        BoundaryPlan {
            lifelink: None,
            reveal_grants: Vec::new(),
            payment_prefix: Vec::new(),
            before: vec![
                super::resolve::start_resolving(engine, stack_object),
                MagicEventKind::FaceStateChanged {
                    object: selected,
                    before: before_face,
                    after: after_face,
                },
            ],
            before_zone_change_batches: Vec::new(),
            middle: Vec::new(),
            middle_zone_change_batches: Vec::new(),
            post_middle: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
            ordered_draws: Vec::new(),
            draws: Vec::new(),
            random_discards: Vec::new(),
            zone_change_batches: vec![vec![
                ZoneChangeRequest::retire(stack_object),
                cast_request.with_completed_cast(),
            ]],
            post_zone_change_library_edits: Vec::new(),
            after,
            mana_activations: Vec::new(),
        },
        engine.priority_starter(),
    )
}

fn face_down_spell_allowed(
    engine: &MagicEngine,
    caster: vizier_core::PlayerId,
) -> Result<bool, EngineFault> {
    Ok(
        super::spell_casting_prohibition::allowed(engine.rules_query())
            && super::spell_casting_prohibition::within_spell_limit(engine, caster)
            && !engine.split_second_on_stack()?
            && engine.opponents_turn_cast_allowed(caster)?
            && engine.controller_may_cast_creature_spell(caster)
            && engine.bounded_spell_value_allowed(caster, 0)?
            && engine.described_face_down_allowed(caster, None)?,
    )
}

fn finish_without_cast(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    source: RulesSource,
) -> MagicOutcome {
    engine.commit_with_state_based_plan(
        meta,
        source,
        BoundaryPlan {
            lifelink: None,
            reveal_grants: Vec::new(),
            payment_prefix: Vec::new(),
            before: vec![super::resolve::start_resolving(engine, object)],
            before_zone_change_batches: Vec::new(),
            middle: Vec::new(),
            middle_zone_change_batches: Vec::new(),
            post_middle: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
            ordered_draws: Vec::new(),
            draws: Vec::new(),
            random_discards: Vec::new(),
            zone_change_batches: vec![vec![ZoneChangeRequest::retire(object)]],
            post_zone_change_library_edits: Vec::new(),
            after: vec![super::resolve::stop_resolving(engine, object)],
            mana_activations: Vec::new(),
        },
        engine.priority_starter(),
    )
}

fn face_down_cast_ability(engine: &MagicEngine, object: ObjectId) -> Option<&StackAbilityState> {
    let ability = engine.state.objects().get(object).and_then(|state| {
        let ObjectRole::StackAbility(ability) = &state.role else {
            return None;
        };
        Some(ability)
    })?;
    let definition = engine.pack.catalog().ability(ability.definition)?;
    let program = engine
        .pack
        .catalog()
        .program(definition.programs.resolution?)?;
    super::program_action::contains(&program.operations, ActionKind::MayCastCreatureCardFaceDown)
        .then_some(ability)
}

fn face_down_cast_maximum(engine: &MagicEngine, ability: &StackAbilityState) -> Option<u16> {
    let definition = engine.pack.catalog().ability(ability.definition)?;
    let program = engine
        .pack
        .catalog()
        .program(definition.programs.resolution?)?;
    super::program_action::item_bound(&program.operations, ActionKind::MayCastCreatureCardFaceDown)
}

fn candidates_for_ability(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    maximum: u16,
) -> Vec<ObjectId> {
    let spent = spent_on_x(ability);
    let mut candidates = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(ability.controller)))
        .iter()
        .copied()
        .filter(|object| {
            let Some(definition) = engine.card_definition(*object) else {
                return false;
            };
            payable_from_spent(&engine.pack, definition, &spent)
        })
        .collect::<Vec<_>>();
    candidates.sort_unstable();
    candidates.truncate(usize::from(maximum));
    candidates
}

fn spent_on_x(ability: &StackAbilityState) -> Vec<ManaUnit> {
    ability
        .payment
        .payments
        .iter()
        .filter(|payment| payment.requirement.0 == 0)
        .map(|payment| ManaUnit {
            kind: payment.kind,
            amount: payment.amount,
            source: match &payment.source {
                RulesSource::Object(source) => source.clone(),
                RulesSource::Ability(_) | RulesSource::Format(_) | RulesSource::Rule(_) => {
                    ability.source.clone()
                }
            },
            produced_by: payment.produced_by,
            restrictions: payment.restrictions.clone(),
            cast_only: None,
            riders: payment.riders.clone(),
            snow: payment.snow,
            expires: ManaExpiry::Step,
        })
        .collect()
}

/// Eligibility uses the creature card in hand before its face-down
/// characteristics apply. A restricted unit may depend on any card type.
pub(in crate::game) fn payable_from_spent(
    pack: &crate::CardPack,
    card: vizier_content_magic::CardDefId,
    spent: &[ManaUnit],
) -> bool {
    if !pack.is_creature(card) {
        return false;
    }
    let (Some(face), Some(requirements)) = (pack.default_face(card), pack.locked_mana_cost(card))
    else {
        return false;
    };
    let Ok(colors) = crate::state::printed_face_colors(pack.catalog(), face.id) else {
        return false;
    };
    let mut type_line = face.type_line.clone();
    if !face.keywords.is_empty() {
        vizier_content_magic::apply_changeling(pack.catalog(), &mut type_line, &face.keywords);
    }
    vizier_content_magic::apply_defined_subtypes(pack.catalog(), &face.abilities, &mut type_line);
    super::mana::spend_mana(
        spent,
        &requirements,
        &super::mana::ManaSpendKind::Spell(super::mana::SpendTraits::of(type_line, colors)),
        &super::mana::ManaSpendPermissions::default(),
        super::mana::UnlimitedMana::default(),
    )
    .is_some()
}

fn successor(object: ObjectId) -> Option<ObjectId> {
    object
        .generation
        .checked_add(1)
        .map(|generation| ObjectId::from_parts(object.slot, generation))
}

pub(super) fn plan_reveals(engine: &MagicEngine, mut plan: BoundaryPlan) -> BoundaryPlan {
    let mut revealed = BTreeSet::new();
    for step in &mut plan.payment_prefix {
        if let super::command::InitialMutation::Events(events) = step {
            *events = reveal_before_events(engine, std::mem::take(events), &mut revealed);
        }
    }
    plan.before = reveal_before_events(engine, plan.before, &mut revealed);
    plan.middle = reveal_before_events(engine, plan.middle, &mut revealed);
    plan.post_middle = reveal_before_events(engine, plan.post_middle, &mut revealed);
    plan.after = reveal_before_events(engine, plan.after, &mut revealed);
    plan
}

pub(super) fn events_with_reveals(
    engine: &MagicEngine,
    events: Vec<MagicEventKind>,
) -> Vec<MagicEventKind> {
    reveal_before_events(engine, events, &mut BTreeSet::new())
}

/// Apply source reveals to the assignment view before its sources assign.
pub(super) fn apply_combat_reveals(
    calculation: &mut std::borrow::Cow<'_, MagicEngine>,
    objects: impl IntoIterator<Item = ObjectId>,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    for object in objects {
        let Some(mutation) = reveal_mutation(calculation, object) else {
            continue;
        };
        let event = super::command::boundary_event(
            &calculation.state,
            RulesSource::Rule(FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS),
            crate::state::CauseRef::Rule(FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS),
            None,
            mutation.clone(),
        );
        crate::state::apply_committed_batch_production(&mut calculation.to_mut().state, &[event])
            .map_err(|_| EngineFault::EventApply)?;
        mutations.push(mutation);
        record_replacement_actor(calculation.rules_query(), object, mutations);
    }
    Ok(())
}

/// The card came from the acting player's hand (see `candidates_for_ability`).
/// Both ownership and control of the permanent can change after that cast.
/// Combat also reads this record after applying the face-up event.
pub(super) fn record_replacement_actor(
    query: super::query::RulesQuery<'_>,
    object: ObjectId,
    mutations: &mut Vec<MagicEventKind>,
) {
    if query.pack.tracks_player_acts()
        && let Some(state) = query.object(object)
        && let Some(Some(cast)) = super::cast_record::object_origin(query, state)
        && cast.zone == vizier_rules::CastZone::Hand
        && let Some(player) = cast.owner
    {
        super::core_action_face_up::record_actor(query, player, object, mutations);
    }
}

fn reveal_before_events(
    engine: &MagicEngine,
    events: Vec<MagicEventKind>,
    revealed: &mut BTreeSet<ObjectId>,
) -> Vec<MagicEventKind> {
    // The original state determines every reveal in this proposal. When it
    // contains no matching face-down object, preserve the event buffer itself.
    if !engine
        .state
        .has_face_down_rule(FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS)
    {
        return events;
    }
    let mut result = Vec::with_capacity(events.len());
    for event in events {
        let mut objects = Vec::new();
        match &event {
            MagicEventKind::FaceStateChanged { object, after, .. } if after.face_down.is_none() => {
                revealed.insert(*object);
            }
            MagicEventKind::PermanentChanged {
                object,
                before,
                after,
                ..
            } if !before.tapped && after.tapped => objects.push(*object),
            MagicEventKind::DamageDealt(damage) => {
                for assignment in &damage.assignments {
                    if let ObjectReference::Live(source) = assignment.source {
                        objects.push(source);
                    }
                    for recipient in &assignment.recipients {
                        if let crate::state::DamageRecipient::Object { object, .. } = recipient {
                            objects.push(*object);
                        }
                    }
                }
            }
            _ => {}
        }
        objects.sort_unstable();
        objects.dedup();
        for object in objects {
            if revealed.insert(object)
                && let Some(mutation) = reveal_mutation(engine, object)
            {
                result.push(mutation);
                record_replacement_actor(engine.rules_query(), object, &mut result);
            }
        }
        result.push(event);
    }
    result
}

pub(super) fn damage_reveals(
    query: super::query::RulesQuery<'_>,
    damage: &crate::state::DamageEvent,
) -> Vec<MagicEventKind> {
    if !query.has_face_down_rule(FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS) {
        return Vec::new();
    }
    let mut objects = BTreeSet::new();
    for assignment in &damage.assignments {
        if let ObjectReference::Live(source) = assignment.source {
            objects.insert(source);
        }
        for recipient in &assignment.recipients {
            if let crate::state::DamageRecipient::Object { object, .. } = recipient {
                objects.insert(*object);
            }
        }
    }
    objects
        .into_iter()
        .filter_map(|object| reveal_mutation_in(query, object))
        .collect()
}

fn reveal_mutation_in(
    query: super::query::RulesQuery<'_>,
    object: ObjectId,
) -> Option<MagicEventKind> {
    let face = &query.object(object)?.representation.card_like()?.face;
    (face.face_down == Some(FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS))
        .then(|| face_up_event(object, face))
}

pub(super) fn reveal_mutation(engine: &MagicEngine, object: ObjectId) -> Option<MagicEventKind> {
    reveal_mutation_in(engine.rules_query(), object)
}

pub(super) fn turn_face_up_mutation(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<MagicEventKind> {
    let card = engine
        .state
        .objects()
        .get(object)?
        .representation
        .card_like()?;
    is_face_down(engine, object).then(|| face_up_event(object, &card.face))
}

fn face_up_event(object: ObjectId, before: &crate::state::FaceState) -> MagicEventKind {
    let mut after = before.clone();
    after.face_down = None;
    MagicEventKind::FaceStateChanged {
        object,
        before: before.clone(),
        after,
    }
}
