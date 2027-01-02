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

use vizier_content_magic::simultaneous_sacrifice::SacrificeScope;
use vizier_content_magic::{ManaSpendRestrictionDefinition, ProgramId};
use vizier_core::PlayerId;

use super::core_action_face_up::plan as plan_face_up;
use super::evaluator::CoreActionEffect;
use super::payment::ManaSourcePaymentPlan;
use super::query::RulesQuery;
use super::random_discard::RandomDiscardInstruction;
use super::{EngineFault, MagicEngine};
use crate::state::{
    EffectId, MagicEventKind, ObjectReference, ObjectRole, RegionPlacement,
    RegionRandomSelectionEvent, RulesSource, TargetRef, TurnMachineState, ZoneChangeRequest,
};

#[path = "core_action_plan_discard.rs"]
mod discard;
#[path = "core_action_plan_emblem.rs"]
mod emblem;
#[path = "core_action_plan_ring.rs"]
mod ring;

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
        CoreActionEffect::CompleteManifestDread { players, chosen } => {
            super::manifest::complete_dread(query, players, chosen, sink)?;
        }
        CoreActionEffect::AddResource { .. } => plan_added_resource(engine, source, action, sink)?,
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
        CoreActionEffect::PerpetualChange { objects, change } => {
            let change = super::perpetual::named(engine, source, change)?;
            let objects = super::perpetual::selected(engine, source.controller, objects, &change);
            super::perpetual::plan(engine, &objects, &change, sink.mutations)?;
        }
        CoreActionEffect::ConjureCards { .. } => plan_conjured_cards(engine, source, action, sink)?,
        CoreActionEffect::RecordSourceDirection(direction) => {
            super::attack_direction::record(query, &source.source, *direction, sink.mutations);
        }
        CoreActionEffect::DoubleTeam => {
            super::conjured_card::plan_double_team(engine, source, sink.mutations)?;
        }
        CoreActionEffect::ConjureDuplicate { .. } => {
            plan_conjured_duplicates(engine, action, sink)?;
        }
        CoreActionEffect::EmblemCreation { player, ability } => {
            emblem::plan(engine, *player, *ability, sink.mutations)?;
        }
        CoreActionEffect::RingTemptation { player, bearer } => {
            ring::plan(engine, *player, bearer.as_ref(), sink.mutations)?;
        }
        CoreActionEffect::SetObjectsTapped { objects, tapped } => {
            plan_objects_tapped(engine, source, objects, *tapped, sink)?;
        }
        CoreActionEffect::ObjectSetZoneChange { objects, procedure } => {
            object_selection::change_zones(engine, query, source, (objects, *procedure), sink)?;
        }
        CoreActionEffect::MoveResolvingSpell { destination } => {
            sink.requests
                .extend(crate::game::spell_exit::instructed_move(
                    query,
                    &source.stack_object,
                    *destination,
                )?);
        }
        CoreActionEffect::ConditionalEntry { .. }
        | CoreActionEffect::AttachedEntry { .. }
        | CoreActionEffect::ReturnWithCounters { .. } => {
            plan_worded_entry(engine, source, action, sink)?;
        }
        CoreActionEffect::TransferCounters { .. }
        | CoreActionEffect::DuplicateDepartedCounters { .. }
        | CoreActionEffect::GiveAnotherOfEachCounter { .. }
        | CoreActionEffect::RemoveAllCountersFromObject { .. }
        | CoreActionEffect::DistributeCounters { .. }
        | CoreActionEffect::TakeInitiative { .. }
        | CoreActionEffect::DrainOpponentLife { .. }
        | CoreActionEffect::BecomeMonarch { .. }
        | CoreActionEffect::MakeDayOrNight { .. }
        | CoreActionEffect::OpenAttraction { .. }
        | CoreActionEffect::Planar { .. }
        | CoreActionEffect::PlanarDeck { .. }
        | CoreActionEffect::RecordGivenGift
        | CoreActionEffect::TakeAbilityAction { .. }
        | CoreActionEffect::Ascend { .. }
        | CoreActionEffect::IncreaseSpeed { .. }
        | CoreActionEffect::ReduceSpeed { .. }
        | CoreActionEffect::DiscardRandom { .. }
        | CoreActionEffect::Bolster { .. }
        | CoreActionEffect::SetObjectTapped { .. }
        | CoreActionEffect::Amass { .. }
        | CoreActionEffect::CreateTokenWithAttachmentCounters { .. }
        | CoreActionEffect::CreateTokensByChosenSubtype { .. }
        | CoreActionEffect::CreateTokensWithEntryCounters { .. }
        | CoreActionEffect::Awaken { .. }
        | CoreActionEffect::Earthbend { .. }
        | CoreActionEffect::ZoneMoveWithTapState { .. }
        | CoreActionEffect::PlaceTargetInLibrary { .. }
        | CoreActionEffect::PlaceTargetFromLibraryTop { .. }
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
        | CoreActionEffect::TurnFaceDown { .. }
        | CoreActionEffect::MeldObjects { .. }
        | CoreActionEffect::BecomeSaddled { .. }
        | CoreActionEffect::TransformThroughExile { .. }
        | CoreActionEffect::ReturnCardTransformed { .. }
        | CoreActionEffect::RelocateWithAttachmentChoice { .. }
        | CoreActionEffect::ReturnCraftedSource { .. }
        | CoreActionEffect::AttackingTokenBatchWithDelayedSacrifice { .. }
        | CoreActionEffect::CreationBatchWithDelayedEffect { .. }
        | CoreActionEffect::CreateCopiesForEachOpponent { .. }
        | CoreActionEffect::TokenCopyWithKeywordException { .. }
        | CoreActionEffect::BecomeCopy { .. }
        | CoreActionEffect::PairObjects { .. }
        | CoreActionEffect::Renown { .. }
        | CoreActionEffect::RemoveSuspectedObject { .. }
        | CoreActionEffect::ClearObjectStatus { .. }
        | CoreActionEffect::SuspectObject { .. }
        | CoreActionEffect::SolveCase { .. }
        | CoreActionEffect::HarnessObject { .. }
        | CoreActionEffect::Specialize { .. }
        | CoreActionEffect::Monstrosity { .. }
        | CoreActionEffect::ExertObject { .. }
        | CoreActionEffect::PrepareObject { .. }
        | CoreActionEffect::TapTargetForManaValue { .. }
        | CoreActionEffect::WinIfArtifactNameGroupAtLeast { .. } => {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        CoreActionEffect::ExileSetFaceDown { objects, viewer } => {
            super::face_down_cast::plan_exile_set(query, objects, *viewer, sink)?;
        }
        CoreActionEffect::ExileObjectFaceDown {
            target,
            destination,
            controller: _,
        } => plan_exile_object_face_down(query, source, target, *destination, sink)?,
        CoreActionEffect::TurnSourceFaceUp { .. } => {
            plan_face_up(engine, source.controller, action, sink)?;
        }
        CoreActionEffect::ShuffleGraveyard(player) => sink
            .mutations
            .push(super::shuffle::graveyard_event(engine, *player)?),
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
        CoreActionEffect::AttachObjects {
            attachments,
            target,
        } => sink.mutations.extend(super::attach_object::set_events(
            engine,
            attachments,
            target,
        )?),
        CoreActionEffect::UnattachObjects { attachments } => sink
            .mutations
            .extend(super::attach_object::unattach_events(engine, attachments)),
        CoreActionEffect::BindReanimatedAura {
            ability,
            controller,
            tapped,
        } => super::aura_reanimation::plan(query, source, *ability, *controller, *tapped, sink)?,
        CoreActionEffect::SacrificeObject { target } => {
            super::blitz::plan_sacrifice(engine, source, target, sink)?;
        }
        CoreActionEffect::CounterStackObject {
            target,
            destination,
        } => {
            plan_counter_stack(query, source, target, *destination, sink)?;
        }
        CoreActionEffect::SweepStackObjects { objects, counter } => {
            super::stack_sweep::plan(engine, source, objects, *counter, sink)?;
        }
        CoreActionEffect::Airbend { target } => super::airbend::plan(engine, source, target, sink)?,
        CoreActionEffect::RememberPlayer { player } => {
            if let Some(event) = super::remembered_player::record(query, source, *player)? {
                sink.mutations.push(event);
            }
        }
        CoreActionEffect::RegenerateObject { target } => {
            plan_regeneration(engine, source, target, sink)?;
        }
        CoreActionEffect::ArmDelayedTriggerAfterTargetDestruction { .. } => {
            plan_destroy_then_arm(engine, source, action, sink)?;
        }
        CoreActionEffect::AttachmentTapState { tapped } => {
            attached_tapped::plan(engine, &query, source, *tapped, sink)?;
        }
        CoreActionEffect::InspectObject { .. }
        | CoreActionEffect::InspectHandObjects { .. }
        | CoreActionEffect::InspectHand { .. }
        | CoreActionEffect::InspectLibraryTop { .. }
        | CoreActionEffect::InspectLibraryObjects { .. } => {
            plan_inspection(engine, source, action, sink)?;
        }
        CoreActionEffect::PlotCard { target, player: _ } => {
            plan_plot_card(query, source, target, sink)?;
        }
        CoreActionEffect::PhaseInCreatures => {
            // Read before this instruction: what it phases out with the same
            // act does not return (rule 608.2f).
            sink.mutations
                .extend(super::phasing::phase_in_creatures(engine)?);
        }
        CoreActionEffect::PhaseOutObjects { objects } => {
            plan_phase_out_objects(engine, source, objects, sink)?;
        }
        CoreActionEffect::PhaseInObjects { objects } => {
            let staged = super::phasing::state_after(engine, &source.source, sink.mutations)?;
            sink.mutations
                .extend(super::phasing::phase_in_objects_for_state(
                    engine, &staged, objects,
                )?);
        }
        CoreActionEffect::GainSuspend {
            objects,
            only_if_lacking,
        } => super::gained_suspend::grant(query, source, objects, *only_if_lacking, sink)?,
        CoreActionEffect::PlotExiledCards { objects } => {
            super::gained_suspend::plot(query, source, objects, sink)?;
        }
        CoreActionEffect::TurnExiledCardsFaceUp { objects } => {
            sink.mutations
                .extend(super::exile_record::turned_face_up(engine, objects));
        }
        CoreActionEffect::PhaseOutControlledPermanents { player, maximum } => {
            let staged = super::phasing::state_after(engine, &source.source, sink.mutations)?;
            sink.mutations
                .extend(super::phasing::phase_out_controlled_permanents_for_state(
                    engine, &staged, *player, *maximum,
                )?);
        }
        CoreActionEffect::LoseGame { player } => {
            plan_loss(query, source, *player, sink)?;
        }
        CoreActionEffect::WinGame { .. }
        | CoreActionEffect::EndTheTurn
        | CoreActionEffect::EndCombatPhase
        | CoreActionEffect::GrantExtraTurn { .. }
        | CoreActionEffect::GrantExtraTurnAfterNext { .. }
        | CoreActionEffect::ControlPlayer { .. }
        | CoreActionEffect::ExchangeControl { .. }
        | CoreActionEffect::PassControl { .. }
        | CoreActionEffect::SkipTurnPart { .. }
        | CoreActionEffect::AddTurnPhases { .. } => {
            super::game_action::plan(engine, source, action, sink)?;
        }
        CoreActionEffect::CloakTargetAndLibrary { .. }
        | CoreActionEffect::ManifestPile { .. }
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
        | CoreActionEffect::ChooseOutsideCard(_)
        | CoreActionEffect::DiscardUnlessWaterbend(_)
        | CoreActionEffect::DrawThenDiscardChosen { .. }
        | CoreActionEffect::LibraryTopChoiceAfterDraw { .. }
        | CoreActionEffect::RegionCardSelection(_)
        | CoreActionEffect::Bidding(_)
        | CoreActionEffect::BoundedPlayerDraws(_)
        | CoreActionEffect::MillAllThenReturnEvenCreature { .. }
        | CoreActionEffect::OfferCraftedCreatureAttacking { .. }
        | CoreActionEffect::MillUntilAndReanimate { .. }
        | CoreActionEffect::PublicLibraryPiles(_)
        | CoreActionEffect::AdjustExistingCounters(_)
        | CoreActionEffect::CounterChoice(_)
        | CoreActionEffect::DistributeCopiedCounterKinds { .. }
        | CoreActionEffect::CounterDistribution(_)
        | CoreActionEffect::SimultaneousSacrifice(_)
        | CoreActionEffect::PlayersObjectSelection(_)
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
            plan_resumable_action(query, source, action)?;
        }
    }
    Ok(())
}

fn plan_added_resource(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    action: &CoreActionEffect,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let CoreActionEffect::AddResource {
        player,
        kind,
        amount,
        expires,
    } = action
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    sink.mutations.push(super::resource_production::mutation(
        engine,
        source.source.clone(),
        *player,
        *kind,
        *amount,
        source.mana_spend_restrictions,
        *expires,
    )?);
    Ok(())
}

fn plan_conjured_cards(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    action: &CoreActionEffect,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let CoreActionEffect::ConjureCards {
        player,
        count,
        zone,
        which,
    } = action
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };

    super::conjured_card::plan_cards(
        engine,
        source,
        (*player, *count, *zone, *which),
        sink.mutations,
    )?;
    Ok(())
}

fn plan_conjured_duplicates(
    engine: &MagicEngine,
    action: &CoreActionEffect,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let CoreActionEffect::ConjureDuplicate {
        player,
        objects,
        count,
        zone,
    } = action
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };

    super::conjured_card::plan_duplicates(
        engine,
        (*player, objects, *count, *zone),
        false,
        sink.mutations,
    )?;
    Ok(())
}

fn plan_destroy_then_arm(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    action: &CoreActionEffect,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let CoreActionEffect::ArmDelayedTriggerAfterTargetDestruction {
        target,
        combatant,
        ability,
        regeneration_allowed,
        duration,
    } = action
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    plan_destroy_then_arm_if_destroyed(
        engine,
        source,
        (target, *regeneration_allowed),
        combatant,
        *ability,
        duration.clone(),
        sink,
    )
}

fn plan_inspection(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    action: &CoreActionEffect,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    if let CoreActionEffect::InspectObject { viewer, target } = action {
        plan_inspect_object(query, source, *viewer, target, sink)
    } else if let CoreActionEffect::InspectHandObjects {
        viewer,
        player,
        objects,
    } = action
    {
        plan_named_hand_inspection(query, source, *viewer, *player, objects, sink)
    } else if let CoreActionEffect::InspectHand {
        viewer,
        player,
        random_card,
    } = action
    {
        plan_inspect_hand(engine, source, *viewer, *player, *random_card, sink)
    } else if let CoreActionEffect::InspectLibraryTop {
        viewer,
        player,
        count,
    } = action
    {
        plan_library_inspection(query, source, *viewer, *player, *count, sink.mutations)
    } else if let CoreActionEffect::InspectLibraryObjects {
        viewer,
        player,
        objects,
    } = action
    {
        plan_named_library_inspection(engine, source, (*viewer, *player), objects, sink)
    } else {
        Err(EngineFault::InvalidResolutionEffect)
    }
}

fn plan_phase_out_objects(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    objects: &[ObjectReference],
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let staged = super::phasing::state_after(engine, &source.source, sink.mutations)?;
    sink.mutations
        .extend(super::phasing::phase_out_objects_for_state(
            engine, &staged, objects,
        )?);
    Ok(())
}

/// Put a set of objects onto the battlefield with the words of its entry.
fn plan_worded_entry(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    action: &CoreActionEffect,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    if let CoreActionEffect::ConditionalEntry {
        objects,
        owners_control,
        tapped,
        counted,
    } = action
    {
        let entry = object_set_zone_change::ConditionalEntry {
            owners_control: *owners_control,
            tapped,
            counted,
        };
        object_set_zone_change::plan_conditional(query, source, objects, &entry, sink)?;
    } else if let CoreActionEffect::AttachedEntry {
        objects,
        host,
        owners_control,
        among,
    } = action
    {
        let entry = object_set_zone_change::AttachedEntry {
            host: host.as_ref(),
            owners_control: *owners_control,
            among: among.as_deref(),
        };
        object_set_zone_change::plan_attached(query, source, objects, &entry, sink)?;
    } else if let CoreActionEffect::ReturnWithCounters {
        objects,
        owners_control,
        tapped,
        counter,
        amount,
    } = action
    {
        let entry = object_set_zone_change::CounteredEntry {
            owners_control: *owners_control,
            tapped: *tapped,
            counter: *counter,
            amount: *amount,
        };
        object_set_zone_change::plan_countered(query, source, objects, entry, sink)?;
    } else {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    Ok(())
}

/// Tap or untap each object of the set that is still live.
fn plan_objects_tapped(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    objects: &[ObjectReference],
    tapped: bool,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    for object in objects {
        if let ObjectReference::Live(id) = object {
            attached_tapped::plan_target(engine, source, &TargetRef::Object(*id), tapped, sink)?;
        }
    }
    Ok(())
}

/// The viewer learns one object that is revealed.
fn plan_inspect_object(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    viewer: PlayerId,
    target: &TargetRef,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let TargetRef::Object(object) = target else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    sink.mutations
        .extend(super::knowledge::inspected_objects_mutations(
            query,
            &RulesSource::Object(source.source.clone()),
            viewer,
            &[*object],
            &super::knowledge::ObjectKnowledgeSpec::REVEALED,
        )?);
    Ok(())
}

/// The viewer learns exactly these cards of the library top. A program that
/// orders a bound remainder grants them to its stack object.
fn plan_named_library_inspection(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    (viewer, player): (PlayerId, PlayerId),
    objects: &[ObjectReference],
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    let objects = super::library_inspection::exact_top(query, player, objects)?;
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
        viewer,
        &objects,
    )?);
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
            super::aura_return_attached::plan(
                engine,
                &source.source,
                host,
                source.controller,
                sink,
            )?;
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
        chosen,
    } = action
    {
        let army = (*amount, subtype.as_str(), *chosen);
        super::amass::plan(engine, source, sink, *controller, army)?;
        return Ok(true);
    }
    if let CoreActionEffect::CreateTokensByChosenSubtype {
        object,
        controller,
        count,
        colors,
        size,
    } = action
    {
        super::token_creation::plan_chosen_subtype(
            engine,
            source,
            sink,
            object,
            (*controller, *count),
            (*colors, *size),
        )?;
        return Ok(true);
    }
    if let CoreActionEffect::CreateTokensWithEntryCounters {
        definition,
        controller,
        count,
        copied,
        counter,
        amount,
    } = action
    {
        super::token_creation::plan_with_entry_counters(
            engine,
            source,
            sink,
            (*definition, *controller, *count),
            copied.as_ref(),
            (*counter, *amount),
        )?;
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

/// An action that asks a player cannot be planned in place, with one
/// exception: each player who was to sacrifice left while the payment before
/// it waited. Nobody is asked and nothing of theirs is left (rule 800.4a).
fn plan_resumable_action(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    action: &CoreActionEffect,
) -> Result<(), EngineFault> {
    if let CoreActionEffect::SimultaneousSacrifice(instruction) = action
        && instruction.pair.scope == SacrificeScope::Player
        && !query.player_is_playing(instruction.player)
    {
        return Ok(());
    }
    // A later visit of a loop over objects can still name a player who left,
    // to choose an object that left with them.
    if let CoreActionEffect::ObjectSelection {
        player, objects, ..
    } = action
        && !query.player_is_playing(*player)
        && objects
            .iter()
            .all(|object| matches!(object, ObjectReference::LastKnown(_)))
    {
        return Ok(());
    }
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

/// Only the named, current incarnations in this hand are visible (402.3).
/// Grant the set together so the look has one observation and distinct grant IDs.
fn plan_named_hand_inspection(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    viewer: PlayerId,
    player: PlayerId,
    objects: &[ObjectReference],
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    query
        .player(player)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    let hand = query.location(crate::state::ZoneKind::Hand, Some(player));
    let mut cards = Vec::with_capacity(objects.len());
    let mut seen = std::collections::BTreeSet::new();
    for reference in objects {
        let ObjectReference::Live(id) = reference else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        if !seen.insert(*id)
            || query.object(*id).is_none_or(|card| card.location != hand)
            || query.owner(*id) != Some(player)
        {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        cards.push(*id);
    }
    sink.mutations
        .extend(super::knowledge::inspected_objects_mutations(
            query,
            &RulesSource::Object(source.source.clone()),
            viewer,
            &cards,
            &super::knowledge::ObjectKnowledgeSpec::REVEALED,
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
    sink.mutations
        .push(MagicEventKind::RegionRandomSelection(Box::new(
            RegionRandomSelectionEvent {
                game: engine.address().game,
                region: hand.region,
                candidates: creatures,
                selected: selected.clone(),
                rng_before,
                rng_after,
                draws,
            },
        )));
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
    sink.mutations
        .push(MagicEventKind::RegionRandomSelection(Box::new(
            RegionRandomSelectionEvent {
                game: engine.address().game,
                region: hand.region,
                candidates,
                selected: selected.clone(),
                rng_before,
                rng_after,
                draws,
            },
        )));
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
    choices: &crate::state::StackChoices,
    target_group: u32,
    total: i64,
    legal: &[crate::state::TargetRef],
) -> Result<Vec<(crate::state::TargetRef, i64)>, EngineFault> {
    let occurrence = crate::state::TargetOccurrenceId(u64::from(target_group));
    let Some(group) = choices
        .target_groups
        .iter()
        .find(|group| group.occurrence == occurrence)
        .filter(|group| !group.targets.is_empty())
    else {
        // "Up to" targets that were not chosen: nothing is divided.
        return if choices
            .divisions
            .iter()
            .any(|division| division.occurrence == occurrence)
        {
            Err(EngineFault::InvalidResolutionEffect)
        } else {
            Ok(Vec::new())
        };
    };
    let mut shares = vec![None; group.targets.len()];
    for division in &choices.divisions {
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
    if !vizier_content_magic::counted_division(total) && allocated != total {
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
    super::loss_replacement::directed(query, player, after)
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

pub(super) fn plan_counter_stack(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    target: &TargetRef,
    destination: Option<vizier_rules::CounterDestination>,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let controller = source.controller;
    let spell = match (&source.site, &source.stack_object) {
        (ResolutionSite::Spell, ObjectReference::Live(id)) => Some(*id),
        (ResolutionSite::Spell, ObjectReference::LastKnown(_)) | (ResolutionSite::Trigger, _) => {
            None
        }
    };
    if let Some(request) = super::zone_move::counter_request_by(query, target, spell)? {
        if let Ok(id) = crate::game::object_target(target)
            && query
                .object(id)
                .is_some_and(|object| matches!(object.role, ObjectRole::Spell(_)))
        {
            sink.mutations
                .extend(super::opponent_marks::countered(query, id, controller)?);
            sink.mutations.push(MagicEventKind::KeywordActionPerformed {
                game: query.address().game,
                player: controller,
                action: crate::state::PerformedKeywordAction::Counter,
                object: None,
                other: None,
                amount: 0,
            });
        }
        sink.requests.push(match destination {
            None => request,
            Some(destination) => {
                super::zone_move::countered_to(query, target, request, destination)?
            }
        });
    }
    Ok(())
}
