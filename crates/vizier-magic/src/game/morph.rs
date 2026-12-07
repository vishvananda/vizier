use crate::state::MagicCost as _;
use std::collections::BTreeMap;

use vizier_content_magic::AbilityDefinition;
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::command::{BoundaryPlan, faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::mana::{ManaSpendKind, spend_mana};
use super::payment::ManaSourcePaymentPlan;
use super::{
    AbilityActivation, CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation,
};
use crate::state::{
    CastMethod, LockedCost, MagicEventKind, ManaRequirement, ObjectReference, ObjectRole,
    PaymentRecord, RegionPlacement, RuleTag, RulesSource, SpellState, StackChoices, VariableId,
    ZoneChangeRequest, ZoneKind,
};

/// Face-down morph objects use the common 2/2 profile without Mask's reveal
/// replacement, so combat and tapping leave them face down.
pub(super) const MORPH_FACE_DOWN: RuleTag = RuleTag(59);
pub(super) const DISGUISE_FACE_DOWN: RuleTag = RuleTag(61);

pub(super) fn ability(engine: &MagicEngine, object: ObjectId) -> Option<&AbilityDefinition> {
    let definition = engine.card_definition(object)?;
    engine
        .pack
        .abilities(definition)
        .into_iter()
        .find(|ability| is_morph_ability(engine, ability))
}

pub(super) fn ability_face_down_tag(
    pack: &crate::CardPack,
    ability: &AbilityDefinition,
) -> Option<RuleTag> {
    [
        ("morph", MORPH_FACE_DOWN),
        ("megamorph", MORPH_FACE_DOWN),
        ("disguise", DISGUISE_FACE_DOWN),
    ]
    .into_iter()
    .find_map(|(name, tag)| {
        (pack.catalog().registries.mechanics.id_for(name) == Some(ability.mechanic)).then_some(tag)
    })
}

pub(super) fn is_morph_ability(engine: &MagicEngine, ability: &AbilityDefinition) -> bool {
    ability_face_down_tag(&engine.pack, ability).is_some()
}

pub(super) fn face_down_tag(engine: &MagicEngine, object: ObjectId) -> RuleTag {
    ability(engine, object)
        .and_then(|ability| ability_face_down_tag(&engine.pack, ability))
        .unwrap_or(MORPH_FACE_DOWN)
}

pub(super) fn is_morph_action(engine: &MagicEngine, activation: AbilityActivation) -> bool {
    ability(engine, activation.source)
        .is_some_and(|ability| ability.ordinal == activation.ability_ordinal)
}

pub(super) fn turn_up_keyword(
    engine: &MagicEngine,
    activation: AbilityActivation,
) -> Option<RuleTag> {
    if !super::face_down_cast::is_face_down(engine, activation.source) {
        return None;
    }
    let ability = ability(engine, activation.source)?;
    if ability.ordinal != activation.ability_ordinal {
        return None;
    }
    ability_face_down_tag(&engine.pack, ability)
}

pub(super) fn turn_up_requirements(
    engine: &MagicEngine,
    object: ObjectId,
    ability: &AbilityDefinition,
    variables: BTreeMap<VariableId, CheckedI64>,
) -> Option<Vec<ManaRequirement>> {
    let mut requirements = engine
        .pack
        .locked_activation_mana_cost(ability, &variables)?;
    engine.apply_static_cost_modifiers(
        super::in_flight::InFlightSubject::ActivatedAbility(AbilityActivation {
            source: object,
            ability_ordinal: ability.ordinal,
        }),
        &StackChoices {
            variables,
            ..StackChoices::default()
        },
        &mut requirements,
    )?;
    Some(requirements)
}

pub(super) fn execute(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    if engine.can_play_card_from_hand_or_exile(object, meta.player) {
        cast_face_down(engine, meta, object)
    } else {
        turn_face_up(engine, meta, object)
    }
}

/// The printed keyword names the action throughout announcement. The card
/// itself stays in its source zone while the private payment cursor is open.
pub(super) fn is_cast_subject(engine: &MagicEngine, activation: AbilityActivation) -> bool {
    matches!(
        engine.source_ability_zone(activation.source),
        Some(ZoneKind::Hand | ZoneKind::Exile)
    ) && is_morph_action(engine, activation)
}

pub(super) fn valid_cast_cursor(engine: &MagicEngine, cursor: &InFlightAction) -> bool {
    let InFlightSubject::ActivatedAbility(activation) = cursor.subject else {
        return false;
    };
    let player = cursor.meta.player;
    is_cast_subject(engine, activation)
        && matches!(&cursor.stage, InFlightStage::Payment(choices) if choices == &StackChoices::default())
        && cursor.decision_player == player
        && cast_allowed(engine, player, activation.source)
}

pub(super) fn cast_allowed(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    !super::airbend::can_cast(engine, object, player)
        && engine.can_play_card_from_hand_or_exile(object, player)
        && (engine.sorcery_timing(player)
            || super::rule_query_effect::cast_spells_as_flash(engine, player))
        && engine.card_definition(object).is_some_and(|definition| {
            engine.card_casting_restrictions_allow(player, definition)
                && engine.original_expansion_action_allowed(definition).ok() == Some(true)
        })
}

pub(super) fn cast_requirements() -> Vec<ManaRequirement> {
    vec![ManaRequirement::Generic(CheckedI64::new(3))]
}

pub(super) fn cast_spend_kind(engine: &MagicEngine, object: ObjectId) -> ManaSpendKind {
    ManaSpendKind::SpellWithObject(
        engine
            .pack
            .catalog()
            .registries
            .card_types
            .id_for("Creature")
            .into_iter()
            .collect(),
        object,
    )
}

pub(super) fn cast_face_down(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    if engine.priority_holder() != Some(meta.player) {
        return rejected(CommandRejection::NoPriority);
    }
    if super::airbend::can_cast(engine, object, meta.player)
        || !engine.can_play_card_from_hand_or_exile(object, meta.player)
    {
        return rejected(CommandRejection::NotInHand);
    }
    let Some(definition) = engine.card_definition(object) else {
        return rejected(CommandRejection::NotCard);
    };
    let Some(ability) = ability(engine, object) else {
        return rejected(CommandRejection::UnknownAbility);
    };
    if !(engine.sorcery_timing(meta.player)
        || super::rule_query_effect::cast_spells_as_flash(engine, meta.player))
        || !engine.card_casting_restrictions_allow(meta.player, definition)
    {
        return rejected(CommandRejection::CastTimingRestriction);
    }
    match engine.original_expansion_action_allowed(definition) {
        Ok(true) => {}
        Ok(false) => return rejected(CommandRejection::CastTimingRestriction),
        Err(error) => return faulted(error),
    }
    let subject = InFlightSubject::ActivatedAbility(AbilityActivation {
        source: object,
        ability_ordinal: ability.ordinal,
    });
    let before_mana = engine
        .player(meta.player)
        .expect("priority player")
        .mana
        .clone();
    if let Some(payment) = spend_mana(
        &before_mana,
        &cast_requirements(),
        &cast_spend_kind(engine, object),
        &engine.mana_spend_permissions_for_subject(meta.player, subject),
        engine.unlimited_mana_for(meta.player),
    ) {
        return commit_cast(
            engine,
            meta,
            object,
            ManaSourcePaymentPlan::default(),
            MagicEventKind::ManaChanged {
                game: engine.state.active_game_id(),
                player: meta.player,
                before: before_mana,
                after: payment.remaining,
            },
            payment.record,
        );
    }
    let choices = StackChoices::default();
    if !engine.subject_can_pay(meta.player, subject, &choices) {
        return rejected(CommandRejection::CannotPay);
    }
    engine.suspend_subject_for_payment(meta, subject, &choices)
}

pub(super) fn finish_paid_cast(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    activation: AbilityActivation,
    sources: &[ManaAbilityActivation],
) -> MagicOutcome {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    if !valid_cast_cursor(engine, cursor)
        || cursor.subject != InFlightSubject::ActivatedAbility(activation)
    {
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    let player = meta.player;
    let object = activation.source;
    let subject = cursor.subject;
    let before = engine.player(player).expect("casting player").mana.clone();
    let super::mana_floating::Floating {
        chosen: mut mana,
        kept,
    } = engine.floating_for(Some(cursor), player);
    let source_plan = match engine.source_activation_plan_for_subject(
        player,
        subject,
        sources,
        &cursor.activated_special_mana,
        Some(&cursor.source_mana_rewards),
        &mut mana,
    ) {
        Ok(plan) => plan,
        Err(reason) => return rejected(reason),
    };
    let permissions = match engine.cast_mana_spend_permissions(meta, player, subject, &source_plan)
    {
        Ok(permissions) => permissions,
        Err(error) => return faulted(error),
    };
    let Some(payment) = spend_mana(
        &mana,
        &cast_requirements(),
        &cast_spend_kind(engine, object),
        &permissions,
        engine.unlimited_mana_for(player),
    ) else {
        return rejected(CommandRejection::CannotPay);
    };
    let mana_change = MagicEventKind::ManaChanged {
        game: engine.state.active_game_id(),
        player,
        before,
        after: kept.into_iter().chain(payment.remaining).collect(),
    };
    let suspended = engine.in_flight.take();
    super::mana_damage::retain_cursor(engine, &source_plan.mana_activations, suspended.as_ref());
    let outcome = commit_cast(
        engine,
        meta,
        object,
        source_plan,
        mana_change,
        payment.record,
    );
    if outcome.refused() {
        engine.in_flight = suspended;
    }
    outcome
}

pub(super) fn stack_entry(
    state: &crate::state::MagicState,
    player: PlayerId,
    object: ObjectId,
    face_down_tag: RuleTag,
    payment: PaymentRecord,
) -> Result<(MagicEventKind, ZoneChangeRequest), EngineFault> {
    let entry = state
        .objects()
        .get(object)
        .ok_or(EngineFault::InvalidInFlightSource)?;
    let card = entry
        .representation
        .card_like()
        .ok_or(EngineFault::InvalidInFlightSource)?;
    let mut face = card.face.clone();
    face.face_down = Some(face_down_tag);
    face.cast_method = Some(face_down_tag);
    let reveal_profile = MagicEventKind::FaceStateChanged {
        object,
        before: card.face.clone(),
        after: face,
    };
    let role = ObjectRole::Spell(Box::new(SpellState {
        controller: player,
        cast_from: entry.location,
        cast_via: CastMethod::Alternative(face_down_tag),
        program: super::query_spell_program::CORE_SPELL_PROGRAM,
        choices: StackChoices::default(),
        cost: LockedCost::spell(cast_requirements(), 0),
        payment,
        cast_event: state.next_event,
    }));
    let request = ZoneChangeRequest::move_to(
        object,
        state.active_game_id(),
        super::query::location(state, ZoneKind::Stack, None),
        RegionPlacement::Top,
        role,
    );
    Ok((reveal_profile, request))
}

fn commit_cast(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    mut sources: ManaSourcePaymentPlan,
    spent: MagicEventKind,
    payment: PaymentRecord,
) -> MagicOutcome {
    let tag = face_down_tag(engine, object);
    let (face, request) = match stack_entry(&engine.state, meta.player, object, tag, payment) {
        Ok(entry) => entry,
        Err(error) => return faulted(error),
    };
    sources.mutations.push(spent);
    sources.mutations.push(face);
    let plan = BoundaryPlan {
        before: sources.mutations,
        before_zone_change_batches: sources.zone_change_batches,
        zone_change_batches: vec![vec![request.with_completed_cast()]],
        mana_activations: sources.mana_activations,
        ..BoundaryPlan::default()
    };
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Rule(tag),
        plan,
        engine.priority_starter(),
    )
}

pub(super) fn turn_face_up(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> MagicOutcome {
    if ability(engine, object).is_some_and(|ability| {
        engine
            .pack
            .catalog()
            .registries
            .mechanics
            .id_for("disguise")
            == Some(ability.mechanic)
            || engine
                .pack
                .catalog()
                .registries
                .mechanics
                .id_for("megamorph")
                == Some(ability.mechanic)
    }) {
        let ordinal = ability(engine, object)
            .expect("face-up special action")
            .ordinal;
        return engine.begin_activation(
            meta,
            AbilityActivation {
                source: object,
                ability_ordinal: ordinal,
            },
        );
    }
    if engine.priority_holder() != Some(meta.player) {
        return rejected(CommandRejection::NoPriority);
    }
    if engine.controller(object) != Some(meta.player)
        || !engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .contains(&object)
    {
        return rejected(CommandRejection::UnknownAbility);
    }
    let Some(state) = engine.state.objects().get(object) else {
        return rejected(CommandRejection::NotCard);
    };
    let Some(card) = state.representation.card_like() else {
        return rejected(CommandRejection::NotCard);
    };
    if card.face.face_down.is_none() {
        return rejected(CommandRejection::UnknownAbility);
    }
    let before_face = card.face.clone();
    let Some(ability) = ability(engine, object) else {
        return rejected(CommandRejection::UnknownAbility);
    };
    let Some(requirements) = turn_up_requirements(engine, object, ability, BTreeMap::new()) else {
        return faulted(EngineFault::AbilityDefinition);
    };
    let before_mana = engine
        .player(meta.player)
        .expect("priority player")
        .mana
        .clone();
    let Some(payment) = spend_mana(
        &before_mana,
        &requirements,
        &ManaSpendKind::Other,
        &engine.mana_spend_permissions(meta.player),
        engine.unlimited_mana_for(meta.player),
    ) else {
        return engine.begin_activation(
            meta,
            AbilityActivation {
                source: object,
                ability_ordinal: ability.ordinal,
            },
        );
    };
    let mut after_face = before_face.clone();
    after_face.face_down = None;
    let plan = BoundaryPlan {
        before: vec![
            MagicEventKind::ManaChanged {
                game: engine.state.active_game_id(),
                player: meta.player,
                before: before_mana,
                after: payment.remaining,
            },
            MagicEventKind::FaceStateChanged {
                object,
                before: before_face,
                after: after_face,
            },
        ],
        ..Default::default()
    };
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(object)),
        plan,
        meta.player,
    )
}

#[cfg(test)]
#[path = "morph_tests.rs"]
pub(super) mod tests;
