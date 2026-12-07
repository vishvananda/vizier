//! One planner for core typed actions, shared by spell and ability resolution.
//!
//! Spell and trigger resolution used to plan the same `CoreActionEffect`
//! variants through two copies that differed only in where the resolving
//! object's identity came from and which collections received the work.

#[path = "core_action_plan_attached_tapped.rs"]
mod attached_tapped;
#[path = "core_action_object_selection.rs"]
mod object_selection;
#[path = "core_action_object_set_zone_change.rs"]
mod object_set_zone_change;

use vizier_content_magic::{ManaSpendRestrictionDefinition, ProgramId};
use vizier_core::PlayerId;

use super::core_action_face_up::plan as plan_face_up;
use super::evaluator::CoreActionEffect;
use super::payment::ManaSourcePaymentPlan;
use super::query::RulesQuery;
use super::random_discard::RandomDiscardInstruction;
use super::{EngineFault, MagicEngine};
use crate::state::{
    EffectId, EndReason, MagicEventKind, ObjectReference, ObjectRole, RegionPlacement,
    RegionRandomSelectionEvent, RulesSource, TargetRef, TurnMachineState, ZoneChangeRequest,
};

#[path = "core_action_plan_discard.rs"]
mod discard;
#[path = "core_action_plan_emblem.rs"]
mod emblem;

/// Which resolution owns the action. Spells suspend chosen and ordered work
/// before planning; triggers do not support that work yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ResolutionSite {
    Spell,
    Trigger,
}

/// The resolving object as core actions see it.
pub(super) struct CoreActionSource<'a> {
    pub(super) site: ResolutionSite,
    /// The resolving stack object; regeneration shields cite it as their source.
    pub(super) stack_object: ObjectReference,
    /// The ability's source permanent, or the spell itself, for every other action.
    pub(super) source: ObjectReference,
    pub(super) controller: PlayerId,
    pub(super) program: ProgramId,
    pub(super) chosen_object: Option<vizier_core::ObjectId>,
    pub(super) token_definitions: &'a [vizier_content_magic::TokenDefId],
    pub(super) mana_spend_restrictions: &'a [ManaSpendRestrictionDefinition],
    /// Mana sources this resolution's payment already tapped or moved.
    pub(super) source_plan: Option<&'a ManaSourcePaymentPlan>,
}

impl<'a> CoreActionSource<'a> {
    /// A resolving spell: its stack object, controller and cast program.
    pub(super) fn for_spell(
        engine: &'a super::MagicEngine,
        stack_object: vizier_core::ObjectId,
        spell: &crate::state::SpellState,
    ) -> Self {
        Self {
            site: ResolutionSite::Spell,
            stack_object: ObjectReference::Live(stack_object),
            source: ObjectReference::Live(stack_object),
            controller: spell.controller,
            program: spell.program,
            chosen_object: spell.choices.ordered_objects.first().and_then(|reference| {
                match reference {
                    ObjectReference::Live(object) => Some(*object),
                    ObjectReference::LastKnown(_) => None,
                }
            }),
            token_definitions: engine
                .splice_invocation(stack_object, spell)
                .map(|ability| ability.token_definitions.as_slice())
                .unwrap_or_default(),
            mana_spend_restrictions: engine
                .splice_invocation(stack_object, spell)
                .map(|ability| ability.resolution_mana_spend_restrictions.as_slice())
                .unwrap_or_default(),
            source_plan: None,
        }
    }

    /// A resolving stack ability: its source object, controller and program,
    /// plus the payment plan whose taps must not be planned twice.
    pub(super) fn for_ability(
        engine: &'a super::MagicEngine,
        stack_object: &ObjectReference,
        ability: &crate::state::StackAbilityState,
        source_plan: &'a ManaSourcePaymentPlan,
        resolution_choices: &crate::state::StackChoices,
    ) -> Self {
        Self {
            site: ResolutionSite::Trigger,
            stack_object: stack_object.clone(),
            source: ability.source.clone(),
            controller: ability.controller,
            program: engine.pack.catalog().ability(ability.definition).map_or(
                ability.program,
                |definition| {
                    super::triggers::selected_resolution_program(
                        definition,
                        ability,
                        &ability.choices,
                    )
                },
            ),
            chosen_object: resolution_choices
                .ordered_objects
                .first()
                .and_then(|reference| match reference {
                    ObjectReference::Live(object) => Some(*object),
                    ObjectReference::LastKnown(_) => None,
                }),
            token_definitions: engine
                .pack
                .catalog()
                .ability(ability.definition)
                .map(|definition| definition.token_definitions.as_slice())
                .unwrap_or_default(),
            mana_spend_restrictions: engine
                .pack
                .catalog()
                .ability(ability.definition)
                .map(|definition| definition.resolution_mana_spend_restrictions.as_slice())
                .unwrap_or_default(),
            source_plan: Some(source_plan),
        }
    }
}

/// Where planned work lands. Spell resolution offers `before_requests`; both
/// resolution sites may append mutations that must follow a zone change.
pub(super) struct CoreActionSink<'a> {
    pub(super) mutations: &'a mut Vec<MagicEventKind>,
    pub(super) requests: &'a mut Vec<ZoneChangeRequest>,
    pub(super) random_discards: &'a mut Vec<RandomDiscardInstruction>,
    pub(super) conditional_zone_moves: &'a mut Vec<super::command::ConditionalZoneMovePlan>,
    pub(super) library_edits: &'a mut Vec<crate::state::LibraryEdit>,
    pub(super) effect_ids: &'a mut std::vec::IntoIter<EffectId>,
    pub(super) turn_after: &'a mut TurnMachineState,
    pub(super) before_requests: Option<&'a mut Vec<Vec<ZoneChangeRequest>>>,
    pub(super) after: Option<&'a mut Vec<MagicEventKind>>,
}

pub(super) fn push_random_discard(
    random_discards: &mut Vec<RandomDiscardInstruction>,
    player: PlayerId,
    count: i64,
) {
    if count != 0 {
        random_discards.push(RandomDiscardInstruction {
            player,
            count,
            cause: crate::state::DiscardCause::Effect,
            library_top: Vec::new(),
            selection: None,
        });
    }
}

pub(super) fn plan(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    action: &CoreActionEffect,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    if plan_prehandled(engine, source, action, sink)? {
        return Ok(());
    }
    match action {
        CoreActionEffect::ReturnTargetAndOwnedAurasToOwnersHands { .. }
        | CoreActionEffect::ReturnSourceAuraAttachedToObject { .. }
        | CoreActionEffect::ReturnTargetAndAllAttachedAurasToOwnersHands { .. } => {
            plan_aura_return(engine, source, action, sink)?;
        }
        CoreActionEffect::AddResource {
            player,
            kind,
            amount,
            expires,
        } => sink.mutations.push(super::resource_production::mutation(
            engine,
            source.source.clone(),
            *player,
            *kind,
            *amount,
            source.mana_spend_restrictions,
            *expires,
        )?),
        CoreActionEffect::LandQualifiedResource {
            player,
            kind,
            amount,
            scope,
        } => plan_land_qualified_resource(query, source, *player, *kind, *amount, *scope, sink)?,
        CoreActionEffect::RevealHandAndDiscardRandomCreature { player } => {
            plan_random_creature_discard(query, source, *player, sink)?;
        }
        CoreActionEffect::RandomHandOwnershipExchange { player } => {
            plan_hand_ownership_exchange(query, source, *player, sink)?;
        }
        CoreActionEffect::DiscardObject { object } => discard::plan(engine, object, sink)?,
        CoreActionEffect::ConjureNamedCardToHand { player, ability } => {
            super::conjured_card::plan(engine, source, *player, *ability, sink.mutations)?;
        }
        CoreActionEffect::EmblemCreation { player, ability } => {
            emblem::plan(engine, *player, *ability, sink.mutations)?;
        }
        CoreActionEffect::SetObjectsTapped { objects, tapped } => {
            for object in objects {
                if let ObjectReference::Live(id) = object {
                    attached_tapped::plan_target(
                        engine,
                        source,
                        &TargetRef::Object(*id),
                        *tapped,
                        sink,
                    )?;
                }
            }
        }
        CoreActionEffect::ObjectSetZoneChange { objects, procedure } => {
            object_set_zone_change::plan(query, source, objects, *procedure, sink)?;
        }
        CoreActionEffect::TransferCounters { .. }
        | CoreActionEffect::DuplicateDepartedCounters { .. }
        | CoreActionEffect::RemoveAllCountersFromObject { .. }
        | CoreActionEffect::DistributeCounters { .. }
        | CoreActionEffect::TakeInitiative { .. }
        | CoreActionEffect::DrainOpponentLife { .. }
        | CoreActionEffect::BecomeMonarch { .. }
        | CoreActionEffect::Ascend { .. }
        | CoreActionEffect::IncreaseSpeed { .. }
        | CoreActionEffect::DiscardRandom { .. }
        | CoreActionEffect::Bolster { .. }
        | CoreActionEffect::SetObjectTapped { .. }
        | CoreActionEffect::Amass { .. }
        | CoreActionEffect::CreateTokenWithAttachmentCounters { .. }
        | CoreActionEffect::Awaken { .. }
        | CoreActionEffect::Earthbend { .. }
        | CoreActionEffect::ZoneMoveWithTapState { .. }
        | CoreActionEffect::PlaceTargetInLibrary { .. }
        | CoreActionEffect::PositionAttachedObjectInLibrary { .. }
        | CoreActionEffect::Phasing { .. }
        | CoreActionEffect::PhaseOutAttachedObjectUntilNextUntap
        | CoreActionEffect::ChangeObjectOwner { .. }
        | CoreActionEffect::DiscardHands { .. }
        | CoreActionEffect::MoveHandsToLibraries { .. }
        | CoreActionEffect::ManifestCards { .. }
        | CoreActionEffect::MergeMutatingSpell { .. }
        | CoreActionEffect::Incubate { .. }
        | CoreActionEffect::FlipObject { .. }
        | CoreActionEffect::TransformObject { .. }
        | CoreActionEffect::MeldObjects { .. }
        | CoreActionEffect::BecomeSaddled { .. }
        | CoreActionEffect::TransformThroughExile { .. }
        | CoreActionEffect::RelocateWithAttachmentChoice { .. }
        | CoreActionEffect::ReturnCraftedSource { .. }
        | CoreActionEffect::AttackingTokenBatchWithDelayedSacrifice { .. }
        | CoreActionEffect::CreationBatchWithDelayedEffect { .. }
        | CoreActionEffect::TokenCopyWithKeywordException { .. }
        | CoreActionEffect::PairObjects { .. }
        | CoreActionEffect::Renown { .. }
        | CoreActionEffect::RemoveSuspectedObject { .. }
        | CoreActionEffect::ClearObjectStatus { .. }
        | CoreActionEffect::SuspectObject { .. }
        | CoreActionEffect::SolveCase { .. }
        | CoreActionEffect::Monstrosity { .. }
        | CoreActionEffect::ExertObject { .. }
        | CoreActionEffect::PrepareObject { .. }
        | CoreActionEffect::TapTargetForManaValue { .. }
        | CoreActionEffect::WinIfArtifactNameGroupAtLeast { .. } => {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        CoreActionEffect::ExileObjectFaceDown {
            target,
            destination,
            controller: _,
        } => plan_exile_object_face_down(query, source, target, *destination, sink)?,
        CoreActionEffect::TurnSourceFaceUp { .. } => plan_face_up(engine, action, sink)?,
        CoreActionEffect::ShuffleLibrary(instruction) => {
            sink.library_edits
                .push(crate::state::LibraryEdit::Shuffle(instruction.clone()));
        }
        CoreActionEffect::ReorderLibrary(instruction) => {
            sink.library_edits
                .push(crate::state::LibraryEdit::Reorder(instruction.clone()));
        }
        CoreActionEffect::Exploit { target } => super::exploit::plan(engine, source, target, sink)?,
        CoreActionEffect::BatchSacrifice { objects } => {
            object_selection::sacrifice(engine, source, objects, sink)?;
        }
        CoreActionEffect::BindReanimatedAura {
            ability,
            controller,
            tapped,
        } => {
            super::aura_reanimation::plan(query, source, *ability, *controller, *tapped, sink)?;
        }
        CoreActionEffect::SacrificeObject { target } => {
            super::blitz::plan_sacrifice(engine, source, target, sink)?;
        }
        CoreActionEffect::CounterStackObject { target } => {
            plan_counter_stack(query, target, sink)?;
        }
        CoreActionEffect::Airbend { target } => super::airbend::plan(engine, source, target, sink)?,
        CoreActionEffect::RegenerateObject { target } => {
            plan_regeneration(engine, source, target, sink)?;
        }
        CoreActionEffect::ArmDelayedTriggerAfterTargetDestruction {
            target,
            combatant,
            ability,
            regeneration_allowed,
            duration,
        } => plan_destroy_then_arm_if_destroyed(
            engine,
            source,
            (target, *regeneration_allowed),
            combatant,
            *ability,
            duration.clone(),
            sink,
        )?,
        CoreActionEffect::AttachmentTapState { tapped } => {
            attached_tapped::plan(engine, &query, source, *tapped, sink)?;
        }
        CoreActionEffect::GrantExtraTurn { player } => super::turn::push_extra_turn(
            sink.turn_after,
            source.source.clone(),
            *player,
            query.next_timestamp(),
        ),
        CoreActionEffect::InspectObject { viewer, target } => {
            let TargetRef::Object(object) = target else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            sink.mutations
                .extend(super::knowledge::inspected_objects_mutations(
                    query,
                    &RulesSource::Object(source.source.clone()),
                    *viewer,
                    &[*object],
                    &super::knowledge::ObjectKnowledgeSpec::REVEALED,
                )?);
        }
        CoreActionEffect::InspectHand {
            viewer,
            player,
            random_card,
        } => plan_inspect_hand(engine, source, *viewer, *player, *random_card, sink)?,
        CoreActionEffect::PlotCard { target, player: _ } => {
            plan_plot_card(query, source, target, sink)?;
        }
        CoreActionEffect::InspectLibraryTop {
            viewer,
            player,
            count,
        } => plan_library_inspection(query, source, *viewer, *player, *count, sink.mutations)?,
        CoreActionEffect::InspectLibraryObjects {
            viewer,
            player,
            objects,
        } => {
            let objects = super::library_inspection::exact_top(query, *player, objects)?;
            let order = engine
                .pack
                .verified_program(source.program)
                .is_some_and(|(program, _)| {
                    vizier_content_magic::bound_library_remainder::decode(program).is_some()
                });
            let grant_source = if order {
                &source.stack_object
            } else {
                &source.source
            };
            sink.mutations.extend(super::library_inspection::grant(
                query,
                &RulesSource::Object(grant_source.clone()),
                *viewer,
                &objects,
            )?);
        }
        CoreActionEffect::PhaseOutControlledPermanents { player, maximum } => {
            sink.mutations
                .extend(super::phasing::phase_out_controlled_permanents_for_state(
                    engine,
                    &engine.state,
                    *player,
                    *maximum,
                )?);
        }
        CoreActionEffect::LoseGame { player } => {
            plan_loss(query, source, *player, sink)?;
        }
        CoreActionEffect::CloakTargetAndLibrary { .. }
        | CoreActionEffect::CloakDisguiseSubset { .. }
        | CoreActionEffect::CloakFromHand { .. }
        | CoreActionEffect::CloakFromInspectedLibraryTop { .. }
        | CoreActionEffect::ManifestFromInspectedLibraryTop { .. }
        | CoreActionEffect::Hideaway { .. }
        | CoreActionEffect::PlotLibraryTop { .. }
        | CoreActionEffect::DiscardChosen { .. }
        | CoreActionEffect::Populate { .. }
        | CoreActionEffect::PerformBlight { .. }
        | CoreActionEffect::Proliferate { .. }
        | CoreActionEffect::Clash { .. }
        | CoreActionEffect::ObjectSelection { .. }
        | CoreActionEffect::ConductVote { .. }
        | CoreActionEffect::Venture { .. }
        | CoreActionEffect::Explore { .. }
        | CoreActionEffect::Connive { .. }
        | CoreActionEffect::SubsetPhaseOut { .. }
        | CoreActionEffect::LearnLesson { .. }
        | CoreActionEffect::DiscardUnlessWaterbend(_)
        | CoreActionEffect::DrawThenDiscardChosen { .. }
        | CoreActionEffect::LibraryTopChoiceAfterDraw { .. }
        | CoreActionEffect::RegionCardSelection(_)
        | CoreActionEffect::BoundedPlayerDraws(_)
        | CoreActionEffect::MillAllThenReturnEvenCreature { .. }
        | CoreActionEffect::OfferCraftedCreatureAttacking { .. }
        | CoreActionEffect::MillUntilAndReanimate { .. }
        | CoreActionEffect::PublicLibraryPiles(_)
        | CoreActionEffect::AdjustExistingCounters(_)
        | CoreActionEffect::CounterDistribution(_)
        | CoreActionEffect::SimultaneousSacrifice(_)
        | CoreActionEffect::ThisTurnDrawnCardsLifeSettlement { .. }
        | CoreActionEffect::TargetHandDiscardByChooser { .. }
        | CoreActionEffect::LoseLifeDiscardAndSacrificeFraction { .. }
        | CoreActionEffect::CoordinatedLandSelection { .. }
        | CoreActionEffect::RevealRandomHandCardForConditionalLife { .. }
        | CoreActionEffect::EachPlayerMayDiscardUpToThenDamage { .. }
        | CoreActionEffect::EachPlayerMayPutPermanentFromHand { .. }
        | CoreActionEffect::OptionalTopCardAnte { .. }
        | CoreActionEffect::SearchBasicLandToBattlefield { .. }
        | CoreActionEffect::SearchRegion { .. }
        | CoreActionEffect::ChooseInspectedLibraryTopPlacement { .. }
        | CoreActionEffect::InspectedLibraryCardToHand { .. }
        | CoreActionEffect::ReorderRegionTop { .. }
        | CoreActionEffect::WarpExileSource { .. }
        | CoreActionEffect::ExileTopForPlay { .. }
        | CoreActionEffect::RegisterTopExilePlayGrant { .. }
        | CoreActionEffect::RandomlyExileTopCards { .. }
        | CoreActionEffect::MayShuffleLibrary { .. }
        | CoreActionEffect::MoveTargetsToRegionInChosenOrder { .. }
        | CoreActionEffect::OrderRegionCardsIntoRegion { .. }
        | CoreActionEffect::RepeatedRegionCardChoiceWithOptionalManaPayment { .. } => {
            plan_resumable_action(source)?;
        }
    }
    Ok(())
}

fn plan_hand_ownership_exchange(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    player: PlayerId,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let object = query
        .current_reference(&source.source)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    plan_random_hand_ownership_exchange(query, &object, player, sink)
}

/// Moves that return a creature together with Auras attached to it, or an
/// Aura onto its recorded host.
fn plan_aura_return(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    action: &CoreActionEffect,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    match action {
        CoreActionEffect::ReturnTargetAndOwnedAurasToOwnersHands {
            target,
            player,
            colors,
        } => sink
            .requests
            .extend(super::return_target_and_auras::prepare(
                engine, target, *player, *colors,
            )?),
        CoreActionEffect::ReturnSourceAuraAttachedToObject { host } => {
            super::aura_return_attached::plan(engine, &source.source, host, sink)?;
        }
        CoreActionEffect::ReturnTargetAndAllAttachedAurasToOwnersHands { target } => sink
            .requests
            .extend(super::return_target_and_auras::prepare_all(engine, target)?),
        _ => return Err(EngineFault::InvalidResolutionEffect),
    }
    Ok(())
}

fn plan_inspect_hand(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    viewer: PlayerId,
    player: PlayerId,
    random_card: bool,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    if random_card {
        super::random_hand::inspect_one(
            engine,
            &RulesSource::Object(source.source.clone()),
            viewer,
            player,
            sink.mutations,
        )
    } else {
        plan_hand_inspection(engine.rules_query(), source, viewer, player, sink.mutations)
    }
}

fn plan_prehandled(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    action: &CoreActionEffect,
    sink: &mut CoreActionSink<'_>,
) -> Result<bool, EngineFault> {
    if super::core_action_primitives::plan(engine, engine.rules_query(), source, action, sink)? {
        return Ok(true);
    }
    if let CoreActionEffect::WinIfArtifactNameGroupAtLeast { .. } = action {
        super::artifact_name_group_win::plan_action(engine, action, sink)?;
        return Ok(true);
    }
    let hand_reset = match action {
        CoreActionEffect::DiscardHands {
            players,
            restock_bonus: None,
        } => Some(super::hand_reset::discard_hands(engine, players)?),
        CoreActionEffect::MoveHandsToLibraries {
            players,
            mode: mode @ vizier_rules::HandLibraryTransfer::HandAndGraveyard,
            ..
        } => Some(super::hand_reset::move_hands_to_libraries(
            engine, players, *mode,
        )?),
        CoreActionEffect::DiscardHands {
            restock_bonus: Some(_),
            ..
        }
        | CoreActionEffect::MoveHandsToLibraries {
            mode: vizier_rules::HandLibraryTransfer::HandWithRestock,
            ..
        } => {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        _ => None,
    };
    if let Some(requests) = hand_reset {
        push_before(sink, requests)?;
        return Ok(true);
    }
    if let CoreActionEffect::Awaken { target, amount } = action {
        super::awaken::plan(engine, source, sink, target, *amount)?;
        return Ok(true);
    }
    if let CoreActionEffect::Earthbend {
        target,
        amount,
        return_ability,
        return_ordinal,
    } = action
    {
        super::earthbend::plan(
            engine,
            source,
            sink,
            target,
            *amount,
            (*return_ability, *return_ordinal),
        )?;
        return Ok(true);
    }
    if let CoreActionEffect::Bolster { controller, amount } = action {
        super::bolster::plan(engine, source, sink, *controller, *amount)?;
        return Ok(true);
    }
    if let CoreActionEffect::Amass {
        controller,
        amount,
        subtype,
    } = action
    {
        super::amass::plan(engine, source, sink, *controller, *amount, subtype)?;
        return Ok(true);
    }
    if let CoreActionEffect::CreateTokenWithAttachmentCounters {
        definition,
        controller,
        attached_to,
        excluded,
    } = action
    {
        super::token_attachment_counters::plan(
            engine,
            source,
            sink,
            *definition,
            *controller,
            (attached_to, excluded),
        )?;
        return Ok(true);
    }
    if let CoreActionEffect::SetObjectTapped { target, tapped } = action {
        attached_tapped::plan_target(engine, source, target, *tapped, sink)?;
        return Ok(true);
    }
    Ok(false)
}

fn plan_exile_object_face_down(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    target: &TargetRef,
    destination: crate::state::ObjectLocation,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let TargetRef::Object(object) = target else {
        return Err(EngineFault::UnsupportedTeamTarget);
    };
    if query.object(*object).is_none() {
        return Ok(());
    }
    let request = ZoneChangeRequest::move_to(
        *object,
        query.address().game,
        destination,
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    match source.site {
        ResolutionSite::Spell => push_before(sink, vec![request])?,
        ResolutionSite::Trigger => sink.requests.push(request),
    }
    let Some(after) = sink.after.as_deref_mut() else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    super::face_down_cast::push_exiled_face_down_event(query, *object, after)
}

fn plan_destroy_then_arm_if_destroyed(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    (target, regeneration_allowed): (&TargetRef, bool),
    combatant: &ObjectReference,
    ability: vizier_content_magic::AbilityDefId,
    duration: vizier_rules::DurationKind,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let mut destruction = engine.destruction_plan(
        super::evaluator::DestroySelection::Target(target.clone()),
        regeneration_allowed,
    )?;
    let destroyed = !destruction.requests.is_empty();
    sink.mutations.append(&mut destruction.mutations);
    sink.requests.append(&mut destruction.requests);
    if destroyed {
        let effect_id = sink.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        sink.mutations
            .push(super::schedule::destruction_reward_event(
                engine,
                effect_id,
                super::schedule::ScheduledProgramContext {
                    source: source.source.clone(),
                    controller: source.controller,
                    provenance_program: source.program,
                },
                ability,
                combatant.clone(),
                duration,
            )?);
    }
    Ok(())
}

fn plan_regeneration(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    target: &TargetRef,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    if let Some(mutation) = super::regeneration::shield_mutation(
        engine,
        sink.effect_ids,
        &source.stack_object,
        source.controller,
        source.program,
        target,
    )? {
        sink.mutations.push(mutation);
    }
    Ok(())
}

fn plan_resumable_action(source: &CoreActionSource<'_>) -> Result<(), EngineFault> {
    match source.site {
        ResolutionSite::Spell => Err(EngineFault::InvalidResolutionEffect),
        ResolutionSite::Trigger => Err(EngineFault::UnsupportedTriggerEffect),
    }
}

fn plan_library_inspection(
    engine: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    viewer: PlayerId,
    player: PlayerId,
    count: u16,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    mutations.extend(super::library_inspection::mutations(
        engine,
        &RulesSource::Object(source.source.clone()),
        viewer,
        player,
        count,
    )?);
    Ok(())
}

fn plan_hand_inspection(
    engine: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    viewer: PlayerId,
    player: PlayerId,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let rules_source = RulesSource::Object(source.source.clone());
    mutations.extend(super::knowledge::inspected_hand_mutation(
        engine,
        &rules_source,
        viewer,
        player,
    )?);
    Ok(())
}

fn plan_land_qualified_resource(
    engine: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    player: PlayerId,
    kind: crate::state::ManaKind,
    amount: u32,
    scope: vizier_rules::LandManaScope,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    if !engine
        .qualified_land_mana_kinds(player, scope)?
        .contains(kind)
    {
        return Err(EngineFault::ManaAbilityEffect);
    }
    sink.mutations.push(resource_mutation(
        engine,
        source.source.clone(),
        player,
        kind,
        amount,
        source.mana_spend_restrictions,
    )?);
    Ok(())
}

fn plan_random_creature_discard(
    engine: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    player: PlayerId,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let hand = engine.location(crate::state::ZoneKind::Hand, Some(player));
    let cards = engine.objects_in(hand).to_vec();
    if cards.is_empty() {
        return Ok(());
    }
    let rules_source = RulesSource::Object(source.source.clone());
    let viewers = engine.participating_players();
    let mut grants = super::knowledge::objects_mutations(engine, &rules_source, &viewers, &cards)?;
    for grant in &mut grants {
        super::knowledge::record_observation(
            grant,
            player,
            crate::state::CardObservation::Revealed,
        );
    }
    sink.mutations.extend(grants);
    let creatures = cards
        .iter()
        .copied()
        .filter(|object| {
            engine
                .card_definition(*object)
                .is_some_and(|definition| engine.pack.is_creature(definition))
        })
        .collect::<Vec<_>>();
    if creatures.is_empty() {
        return Ok(());
    }
    let rng_before = engine.rng_snapshot();
    let (selected, rng_after, draws) =
        super::random_discard::select(creatures.clone(), 1, rng_before)?;
    sink.mutations.push(MagicEventKind::RegionRandomSelection(
        RegionRandomSelectionEvent {
            game: engine.address().game,
            region: hand.region,
            candidates: creatures,
            selected: selected.clone(),
            rng_before,
            rng_after,
            draws,
        },
    ));
    if let Some(card) = selected.first()
        && let Some(request) =
            super::discard_replacement::request(engine, &ObjectReference::Live(*card))?
    {
        sink.requests.push(request);
    }
    Ok(())
}

fn plan_random_hand_ownership_exchange(
    engine: RulesQuery<'_>,
    object: &ObjectReference,
    player: PlayerId,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let ObjectReference::Live(source_object) = object else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let source_owner = engine
        .owner(*source_object)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    let hand = engine.location(crate::state::ZoneKind::Hand, Some(player));
    let candidates = engine.objects_in(hand).to_vec();
    if candidates.is_empty() {
        move_exchange_source_to_graveyard(engine, *source_object, source_owner, sink)?;
        return Ok(());
    }
    let rng_before = engine.rng_snapshot();
    let (selected, rng_after, draws) =
        super::random_discard::select(candidates.clone(), 1, rng_before)?;
    sink.mutations.push(MagicEventKind::RegionRandomSelection(
        RegionRandomSelectionEvent {
            game: engine.address().game,
            region: hand.region,
            candidates,
            selected: selected.clone(),
            rng_before,
            rng_after,
            draws,
        },
    ));
    let card = *selected
        .first()
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    let card_owner = engine
        .owner(card)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    sink.mutations.extend(super::knowledge::objects_mutations(
        engine,
        &RulesSource::Object(object.clone()),
        &engine.participating_players(),
        &[card],
    )?);
    sink.mutations.extend(super::object_owner::change(
        engine,
        &TargetRef::Object(card),
        source_owner,
    )?);
    sink.mutations.extend(super::object_owner::change(
        engine,
        &TargetRef::Object(*source_object),
        card_owner,
    )?);
    sink.conditional_zone_moves
        .push(super::command::ConditionalZoneMovePlan::Single {
            request: ZoneChangeRequest::move_to(
                card,
                engine.address().game,
                engine.location(crate::state::ZoneKind::Hand, Some(source_owner)),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            ),
            then: Vec::new(),
        });
    move_exchange_source_to_graveyard(engine, *source_object, card_owner, sink)
}

fn move_exchange_source_to_graveyard(
    engine: RulesQuery<'_>,
    source: vizier_core::ObjectId,
    owner: PlayerId,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let graveyard = engine.location(crate::state::ZoneKind::Graveyard, Some(owner));
    if engine
        .object(source)
        .ok_or(EngineFault::InvalidResolutionEffect)?
        .location
        != graveyard
    {
        sink.requests.push(ZoneChangeRequest::move_to(
            source,
            engine.address().game,
            graveyard,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        ));
    }
    Ok(())
}

pub(super) fn push_before(
    sink: &mut CoreActionSink<'_>,
    requests: Vec<ZoneChangeRequest>,
) -> Result<(), EngineFault> {
    let Some(before_requests) = sink.before_requests.as_deref_mut() else {
        return Err(EngineFault::UnsupportedTriggerEffect);
    };
    if !requests.is_empty() {
        before_requests.push(requests);
    }
    Ok(())
}

/// Pairs each still-legal target of the divided group with the share its
/// controller announced. A target that became illegal is simply skipped, so
/// the rest of the division still applies (CR 608.2b).
pub(super) fn announced_shares(
    spell: &crate::state::SpellState,
    target_group: u32,
    total: i64,
    legal: &[crate::state::TargetRef],
) -> Result<Vec<(crate::state::TargetRef, i64)>, EngineFault> {
    let occurrence = crate::state::TargetOccurrenceId(u64::from(target_group));
    let group = spell
        .choices
        .target_groups
        .iter()
        .find(|group| group.occurrence == occurrence)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    let mut shares = vec![None; group.targets.len()];
    for division in &spell.choices.divisions {
        let index = usize::from(division.target_index);
        if division.occurrence != occurrence
            || division.amount <= vizier_core::CheckedI64::ZERO
            || index >= shares.len()
            || shares[index].replace(division.amount.get()).is_some()
        {
            return Err(EngineFault::InvalidResolutionEffect);
        }
    }
    let mut allocated = 0_i64;
    let mut applied = Vec::new();
    for (target, share) in group.targets.iter().zip(shares) {
        let share = share.ok_or(EngineFault::InvalidResolutionEffect)?;
        allocated = allocated
            .checked_add(share)
            .ok_or(EngineFault::InvalidResolutionEffect)?;
        if legal.contains(target) {
            applied.push((target.clone(), share));
        }
    }
    if allocated != total {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    Ok(applied)
}

/// Folds the mana one plan adds in several steps into a single event.
///
/// Each added amount is planned against the pool the plan started from, so a
/// program that adds two kinds would otherwise emit two events that each
/// replace the pool and the first kind would be lost.
pub(super) fn coalesce_mana(mutations: &mut Vec<MagicEventKind>) {
    let mut index = 0;
    while index + 1 < mutations.len() {
        let (left, right) = mutations.split_at_mut(index + 1);
        let merge = match (&mut left[index], &mut right[0]) {
            (
                MagicEventKind::ManaChanged {
                    game: first_game,
                    player: first_player,
                    before: first_before,
                    after: first_after,
                },
                MagicEventKind::ManaChanged {
                    game,
                    player,
                    before,
                    after,
                },
            ) if first_game == game
                && first_player == player
                && first_before == before
                && after.starts_with(before) =>
            {
                first_after.extend_from_slice(&after[before.len()..]);
                true
            }
            _ => false,
        };
        if merge {
            mutations.remove(index + 1);
        } else {
            index += 1;
        }
    }
}

/// The single event that adds `amount` mana of `kind` to a player's pool.
pub(super) fn resource_mutation<'a>(
    engine: impl Into<RulesQuery<'a>>,
    source: ObjectReference,
    player: PlayerId,
    kind: crate::state::ManaKind,
    amount: u32,
    restrictions: &[vizier_content_magic::ManaSpendRestrictionDefinition],
) -> Result<MagicEventKind, EngineFault> {
    super::resource_production::mutation(
        engine,
        source,
        player,
        kind,
        amount,
        restrictions,
        crate::state::ManaExpiry::Step,
    )
}

fn plan_loss(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    player: PlayerId,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    if source.site == ResolutionSite::Spell {
        unreachable!("directed loss is restricted to trigger-resolution programs");
    }
    let Some(after) = sink.after.as_deref_mut() else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    if let Some(loss) = super::loss::attempt(
        query,
        player,
        EndReason::Rule(super::loss::DIRECTED_LOSS_RULE),
    )? {
        after.push(loss);
    }
    Ok(())
}

fn plan_plot_card(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    target: &TargetRef,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    if let TargetRef::Object(object) = target {
        let id = sink.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        let (permission, request) = super::plot::mark(query, *object, source.program, id);
        sink.mutations.push(permission);
        sink.requests.push(request);
    }
    Ok(())
}

fn plan_counter_stack(
    query: RulesQuery<'_>,
    target: &TargetRef,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    if let Some(request) = super::zone_move::counter_request(query, target)? {
        sink.requests.push(request);
    }
    Ok(())
}
