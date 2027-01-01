use crate::state::CopyState;
use crate::state::MagicCost as _;
use std::collections::BTreeMap;

use vizier_content_magic::AbilityDefinition;
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::command::{BoundaryPlan, faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::mana::{ManaSpendKind, SpendTraits, spend_mana};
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
    let card = engine
        .state
        .objects()
        .get(object)?
        .representation
        .card_like()?;
    // A copy has the morph cost that its copiable values hold, and no other,
    // also while it is face down (rules 707.2 and 702.37e).
    if let Some(copy) = &card.copy {
        return copied_abilities(engine, copy).find(|ability| is_morph_ability(engine, ability));
    }
    engine
        .pack
        .abilities(card.card_definition()?)
        .into_iter()
        .find(|ability| is_morph_ability(engine, ability))
}

pub(super) fn copied_abilities<'a>(
    engine: &'a MagicEngine,
    copy: &'a CopyState,
) -> impl Iterator<Item = &'a AbilityDefinition> {
    let catalog = engine.pack.catalog();
    copy.copiable
        .abilities
        .iter()
        .filter_map(move |id| catalog.ability(*id))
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

/// The printed morph special action: its program does nothing, and its cost
/// is any list of payment components (rule 702.37e).
pub(super) fn is_printed_morph(pack: &crate::CardPack, ability: &AbilityDefinition) -> bool {
    pack.catalog().registries.mechanics.id_for("morph") == Some(ability.mechanic)
        && ability.activation.is_some()
        && ability
            .programs
            .resolution
            .and_then(|program| pack.catalog().program(program))
            .is_some_and(|program| program.operations == [vizier_rules::Operation::Return])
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
    if castable_from_here(engine, meta.player, object) {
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
        Some(ZoneKind::Hand | ZoneKind::Exile | ZoneKind::Library | ZoneKind::Graveyard)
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
        && castable_from_here(engine, player, object)
        && (engine.sorcery_timing(player) || engine.face_down_flash_permitted(player, object))
        && engine.card_definition(object).is_some_and(|definition| {
            engine.casting_restrictions_allow_any_face(player, definition)
                && engine
                    .described_face_down_allowed(player, Some(object))
                    .ok()
                    == Some(true)
                && engine.original_expansion_action_allowed(definition).ok() == Some(true)
        })
}

/// Whether `player` may start to cast this card face down from where it is.
/// The face-down spell has its own characteristics (rule 702.37c), so from
/// the library or the graveyard only a permission that names no kind of card
/// is taken from the card's face.
fn castable_from_here(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    engine.can_play_card_from_hand_or_exile(object, player)
        || super::play_permission::names_no_kind(engine, player, object, true)
}

pub(super) fn cast_requirements() -> Vec<ManaRequirement> {
    vec![ManaRequirement::Generic(CheckedI64::new(3))]
}

pub(super) fn cast_spend_kind(engine: &MagicEngine, object: ObjectId) -> ManaSpendKind {
    // A face-down spell is a colorless creature with no other types (708.2a).
    let mut traits = SpendTraits::from(
        engine
            .pack
            .catalog()
            .registries
            .card_types
            .id_for("Creature")
            .into_iter()
            .collect::<Vec<_>>(),
    );
    traits.colors = Some(vizier_content_magic::ColorSet::default());
    // It has mana value zero and no abilities (708.2a).
    traits.spell = super::mana::SpellFacts {
        mana_value: Some(0),
        variable_cost: false,
        x_open: false,
        without_abilities: true,
        commander: engine.is_payers_commander(object),
        paid_only_with: None,
    };
    engine.set_cast_facts(&mut traits, object, None);
    traits
        .subject
        .set(vizier_content_magic::ManaSpendSubjectFact::FaceDown, true);
    ManaSpendKind::SpellWithObject(traits, object)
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
        || !castable_from_here(engine, meta.player, object)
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
        || engine.face_down_flash_permitted(meta.player, object))
        || !engine.casting_restrictions_allow_any_face(meta.player, definition)
        || engine
            .described_face_down_allowed(meta.player, Some(object))
            .ok()
            != Some(true)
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
    // An effect that waits for this spell can change its cost (rule 601.2f).
    let Some(requirements) =
        super::spell_change::face_down_requirements(engine, meta.player, object)
    else {
        return rejected(CommandRejection::CannotPay);
    };
    if let Some(payment) = spend_mana(
        &before_mana,
        &requirements,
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
    let Some(requirements) = super::spell_change::face_down_requirements(engine, player, object)
    else {
        return rejected(CommandRejection::CannotPay);
    };
    let Some(payment) = spend_mana(
        &mana,
        &requirements,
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
    requirements: Vec<ManaRequirement>,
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
    let role = ObjectRole::Spell(vizier_core::Shared::new(SpellState {
        controller: player,
        cast_from: entry.location,
        cast_via: CastMethod::Alternative(face_down_tag),
        program: super::query_spell_program::CORE_SPELL_PROGRAM,
        choices: StackChoices::default(),
        cost: LockedCost::spell(requirements, 0),
        payment,
        cast_event: state.next_event,
    }));
    let request = ZoneChangeRequest::move_to(
        object,
        state.active_game_id(),
        super::query::location(state, ZoneKind::Stack, None),
        RegionPlacement::Top,
        role,
    )
    .with_face_down(Some(face_down_tag));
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
    let Some(requirements) =
        super::spell_change::face_down_requirements(engine, meta.player, object)
    else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let entry = stack_entry(
        &engine.state,
        meta.player,
        object,
        tag,
        requirements,
        payment,
    );
    let (face, request) = match entry {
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
    // A rule can forbid this special action (rule 101.2).
    if super::object_change::prohibited(
        engine.rules_query(),
        object,
        vizier_rules::ObjectChange::TurnFaceUp,
    ) {
        return rejected(CommandRejection::UnknownAbility);
    }
    let before_face = card.face.clone();
    let Some(ability) = ability(engine, object) else {
        return rejected(CommandRejection::UnknownAbility);
    };
    // A cost with other components is paid by the activation procedure,
    // which offers their choices (rules 116.2b and 702.37e).
    // An X of the cost is announced there too (rule 702.37f).
    if !ability.additional_costs.is_empty()
        || engine.pack.activation_has_variable_mana_cost(ability)
    {
        let ordinal = ability.ordinal;
        return engine.begin_activation(
            meta,
            AbilityActivation {
                source: object,
                ability_ordinal: ordinal,
            },
        );
    }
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
        // Disguise and megamorph left above, so this pays a morph cost.
        &engine.turn_face_up_spend_kind(object, true),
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
    let mut before = vec![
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
    ];
    if let Err(error) =
        super::core_action_face_up::as_turned_face_up(engine, meta.player, object, 0, &mut before)
    {
        return faulted(error);
    }
    let plan = BoundaryPlan {
        before,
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
