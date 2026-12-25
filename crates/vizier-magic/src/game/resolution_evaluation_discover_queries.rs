//! Historical queries admit only the public target of a pinned procedure.
#![forbid(clippy::wildcard_enum_match_arm)]
#[path = "resolution_evaluation_discover_admission.rs"]
mod admission;
use crate::game::evaluator::{ProgramEffect, RuntimeQueries};
use crate::game::query::{AbilityTargetQueries, RulesQuery};
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    ObjectLocation, ObjectReference, ObjectRole, TargetRef, VisibilityScope, ZoneKind,
};
use vizier_content_magic::{BasicLandType, TargetPredicate};
use vizier_core::PlayerId;
use vizier_rules::RegionKind;
pub(super) struct Queries<'a> {
    query: RulesQuery<'a>,
    target: Option<TargetRef>,
    owner: Option<PlayerId>,
    definition: vizier_content_magic::AbilityDefId,
}
impl<'a> Queries<'a> {
    pub(super) fn new(
        engine: &'a MagicEngine,
        inputs: &AbilityTargetQueries<'_>,
    ) -> Result<Self, EngineFault> {
        let [group] = inputs.groups else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        let [selected] = inputs.choices.target_groups.as_slice() else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        if selected.restriction.0 != 1 || selected.targets.len() > 1 {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let query = engine.rules_query();
        let Some(target @ TargetRef::Object(object)) = selected.targets.first() else {
            if !selected.targets.is_empty() || group.minimum != 0 {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            return Ok(Self {
                query,
                target: None,
                owner: None,
                definition: inputs.ability,
            });
        };
        let mut reference = ObjectReference::Live(*object);
        query
            .resume_information_reference(&mut reference)
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        let state = query
            .reference_object(&reference)
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        let owner = query
            .reference_owner(&reference)
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        let valid = match &group.predicate {
            TargetPredicate::SpellTypes(types) => {
                (matches!(reference, ObjectReference::LastKnown(_))
                    || crate::game::spell_prohibition::spell_cant_be_countered(query, *object).ok()
                        == Some(true))
                    && matches!(state.role, ObjectRole::Spell(_))
                    && state.location == engine.location(ZoneKind::Stack, None)
                    && state
                        .representation
                        .card_like()
                        .and_then(|card| engine.pack.catalog().face(card.face.face))
                        .is_some_and(|face| {
                            types
                                .iter()
                                .any(|kind| face.type_line.card_types.contains(kind))
                        })
            }
            TargetPredicate::SourceControllerZoneCards {
                zone: vizier_content_magic::AbilityZone::Graveyard,
                card_types,
            } => {
                state
                    .representation
                    .card_like()
                    .and_then(|card| engine.pack.catalog().face(card.face.face))
                    .is_some_and(|face| {
                        card_types
                            .iter()
                            .any(|kind| face.type_line.card_types.contains(kind))
                    })
                    && owner == inputs.source_controller
                    && state.location
                        == engine.location(ZoneKind::Graveyard, Some(inputs.source_controller))
            }
            TargetPredicate::SourceControllerZoneCards { .. }
            | TargetPredicate::Any
            | TargetPredicate::Player
            | TargetPredicate::CreatureOrPlaneswalker
            | TargetPredicate::PlayerOrPlaneswalker
            | TargetPredicate::PlayerAttackedThisTurn
            | TargetPredicate::PlayerHolding { .. }
            | TargetPredicate::OpponentPlayer
            | TargetPredicate::OpponentPlayerOrPlaneswalker
            | TargetPredicate::Spell
            | TargetPredicate::SpellWithSingleTarget
            | TargetPredicate::SpellSubtypes(_)
            | TargetPredicate::SpellNoncreature
            | TargetPredicate::SpellWithSingleTargetAtChosenXHalfManaValue
            | TargetPredicate::Permanent
            | TargetPredicate::FaceDownCreature
            | TargetPredicate::Historic
            | TargetPredicate::PermanentNotEnchanted
            | TargetPredicate::CreatureWithAttachedAura
            | TargetPredicate::PermanentTypes(_)
            | TargetPredicate::SnowLand
            | TargetPredicate::ActivatedOrTriggeredAbility
            | TargetPredicate::StackObject(_)
            | TargetPredicate::ActivatedAbilityFromSourceTypes(_)
            | TargetPredicate::SpellTargetingSourceControllerPermanent { .. }
            | TargetPredicate::SpellCharacteristics { .. }
            | TargetPredicate::AttackingOrBlockingCreature
            | TargetPredicate::SpellCardTypesTargetingSourceControllerPermanent { .. }
            | TargetPredicate::BlockingCreature
            | TargetPredicate::BlockingCreatureControlledBy(_)
            | TargetPredicate::SameController(_)
            | TargetPredicate::SameOwner(_)
            | TargetPredicate::UpToCount { .. }
            | TargetPredicate::Related { .. }
            | TargetPredicate::BlockedAttackingCreature
            | TargetPredicate::CreatureBlockedBySource
            | TargetPredicate::CreatureBlockingOrBlockedBySource
            | TargetPredicate::CreatureDealtDamageThisTurn
            | TargetPredicate::PermanentEnteredThisTurn { .. }
            | TargetPredicate::DefendingPlayerCreature
            | TargetPredicate::AttackingSourceControllerCreature { .. }
            | TargetPredicate::DefendingPlayerPermanentTypes(_)
            | TargetPredicate::TappedCreature
            | TargetPredicate::TappedCreatureControlledBy(_)
            | TargetPredicate::UntappedCreatureControlledBy(_)
            | TargetPredicate::CreaturePowerAtMost(_)
            | TargetPredicate::CreaturePowerToughness { .. }
            | TargetPredicate::CreatureToughnessAtMost { .. }
            | TargetPredicate::PermanentColors(_)
            | TargetPredicate::PermanentTypeColors { .. }
            | TargetPredicate::PermanentSubtypes(_)
            | TargetPredicate::PermanentTypesOrSubtypes { .. }
            | TargetPredicate::PermanentWithoutSubtypes(_)
            | TargetPredicate::ActivePlayerContinuousCreatureWithoutSubtypes(_)
            | TargetPredicate::PermanentCharacteristics { .. }
            | TargetPredicate::WhiteEnchantmentWithoutCumulativeUpkeep
            | TargetPredicate::PermanentWithoutKeyword { .. }
            | TargetPredicate::ObjectMatching { .. }
            | TargetPredicate::KindsMatching { .. }
            | TargetPredicate::SourceControllerPermanentTypes(_)
            | TargetPredicate::PermanentAttachedToTypes { .. }
            | TargetPredicate::PermanentTypesMatchingTarget { .. }
            | TargetPredicate::CreatureWithoutSharedTypesWithTarget { .. }
            | TargetPredicate::PermanentOtherThanTarget { .. }
            | TargetPredicate::PermanentTypesOtherThanTarget { .. }
            | TargetPredicate::PermanentAttachedToTypesByController { .. }
            | TargetPredicate::TeamworkConditionalManaValue { .. }
            | TargetPredicate::ObjectNumericComparison(_)
            | TargetPredicate::SpellColors(_)
            | TargetPredicate::SpellTargetingSource
            | TargetPredicate::SpellOrPermanent
            | TargetPredicate::SpellOrPermanentColors(_)
            | TargetPredicate::SpellOrPermanentColorsConditional(_)
            | TargetPredicate::SpellOrCreatureColors(_)
            | TargetPredicate::SourceControllerGraveyardCreatureWithMutate
            | TargetPredicate::SourceControllerZoneCardsWithColors { .. }
            | TargetPredicate::ZoneCards { .. }
            | TargetPredicate::TargetPlayerZoneCards { .. }
            | TargetPredicate::PermanentTypesOtherThanAttachedObject(_)
            | TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype { .. }
            | TargetPredicate::SourceControllerZoneCardsWithAnySubtype { .. }
            | TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue { .. }
            | TargetPredicate::SourceControllerLibraryCardWithSourceManaValue
            | TargetPredicate::SourceControllerLibraryCreatureCardWithSourceManaValue
            | TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue { .. }
            | TargetPredicate::CapturedCombatDamageGraveyardSpell
            | TargetPredicate::CapturedDamageRecipientCreature
            | TargetPredicate::AnteCard
            | TargetPredicate::OpponentPermanentTypes(_)
            | TargetPredicate::GiftConditionalSpellTypes(_)
            | TargetPredicate::NonCommanderCreature => false,
        };
        if !valid
            || matches!(reference, ObjectReference::LastKnown(id) if query.last_known(id).is_none_or(|snapshot| snapshot.visibility != VisibilityScope::Public))
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        Ok(Self {
            query,
            target: Some(target.clone()),
            owner: Some(owner),
            definition: inputs.ability,
        })
    }
    pub(super) fn proves_effect(&self, effect: &ProgramEffect) -> bool {
        match effect {
            ProgramEffect::CoreAction(effect) => admission::counter_target(effect)
                .is_some_and(|target| self.target.as_ref() == Some(target)),
            ProgramEffect::Proposal(proposal) => admission::return_target(proposal).is_some_and(
                |(target, destination, controller)| {
                    self.target.as_ref() == Some(target)
                        && Some(controller) == self.owner
                        && destination == self.query.location(ZoneKind::Hand, self.owner)
                },
            ),
            ProgramEffect::CopyCardCast { .. }
            | ProgramEffect::Fight { .. }
            | ProgramEffect::DamageFromEach(_)
            | ProgramEffect::RevealObjects { .. }
            | ProgramEffect::RecordChosenValue { .. }
            | ProgramEffect::ValueChoice { .. }
            | ProgramEffect::ManaPayment(_)
            | ProgramEffect::ConsultLibraryForNamedCard { .. }
            | ProgramEffect::Damage { .. }
            | ProgramEffect::DamageCannotBePreventedOrRedirectedIfCreature { .. }
            | ProgramEffect::DamageEachPlayerUnlessPays { .. }
            | ProgramEffect::DamageWithResult { .. }
            | ProgramEffect::GainLifeEqualToDamageDealtBoundedByRecipient { .. }
            | ProgramEffect::GainLifeFromResolvedDamageBoundedByRecipient { .. }
            | ProgramEffect::SetObjectTappedIfDamageDealtToTarget { .. }
            | ProgramEffect::CounterChange { .. }
            | ProgramEffect::RoomDoorChange { .. }
            | ProgramEffect::AdvanceClassLevel { .. }
            | ProgramEffect::SetStoredInteger { .. }
            | ProgramEffect::MarkLandWithCounterType { .. }
            | ProgramEffect::ArmCounterCleanup { .. }
            | ProgramEffect::LifeChange { .. }
            | ProgramEffect::ExchangeLifeTotals { .. }
            | ProgramEffect::DrawRevealDiscardUnlessCardTypes { .. }
            | ProgramEffect::ResolveRandomBinaryOutcome { .. }
            | ProgramEffect::RollDie { .. }
            | ProgramEffect::RollDice { .. }
            | ProgramEffect::FlipCoins { .. }
            | ProgramEffect::SampleUncalledCoinsPerObject { .. }
            | ProgramEffect::RequireSourceAttackAtRandomOpponent { .. }
            | ProgramEffect::PlaceRandomMissingCounter { .. }
            | ProgramEffect::CoinFlipTargetSacrifice { .. }
            | ProgramEffect::RepeatCoinFlipDamage { .. }
            | ProgramEffect::ChangeCombatMembership { .. }
            | ProgramEffect::CounterTargetUnlessControllerPays { .. }
            | ProgramEffect::CounterTargetUnlessControllerPaysAlternatives { .. }
            | ProgramEffect::AttachedObjectDestructionPayment { .. }
            | ProgramEffect::CopyStackObject { .. }
            | ProgramEffect::CopyTargetSpell { .. }
            | ProgramEffect::CopyStackObjectForEach { .. }
            | ProgramEffect::CopyResolvingSpell { .. }
            | ProgramEffect::BecomeCopyOfTarget { .. }
            | ProgramEffect::Destroy { .. }
            | ProgramEffect::ZoneMoveThen { .. }
            | ProgramEffect::MoveObjectsWithResult { .. }
            | ProgramEffect::RelocateObject { .. }
            | ProgramEffect::MoveAttachedObject { .. }
            | ProgramEffect::MayAttachObject { .. }
            | ProgramEffect::GraveyardAttachmentChoice { .. }
            | ProgramEffect::ReanimateTargetOnSourceHost { .. }
            | ProgramEffect::ChangeTextWords { .. }
            | ProgramEffect::TapLandsControlledByTargetPlayer { .. }
            | ProgramEffect::EmptyTargetPlayerManaPool { .. }
            | ProgramEffect::ForcedLandManaTransfer { .. }
            | ProgramEffect::PartitionDefendersAndRestrictBlocks
            | ProgramEffect::ReplaceBlockDeclarationWithRandomPiles { .. }
            | ProgramEffect::ControlPlayerToPlayChosenHandCard { .. }
            | ProgramEffect::EqualizeLandHandCreatureCounts { .. }
            | ProgramEffect::MayCastCreatureCardFaceDown { .. }
            | ProgramEffect::ResolveCascade
            | ProgramEffect::ResolveDiscover { .. }
            | ProgramEffect::ResolveMadness
            | ProgramEffect::MiracleCastInstruction
            | ProgramEffect::ResolveRebound
            | ProgramEffect::CipherEncode
            | ProgramEffect::CipherCastCopy
            | ProgramEffect::ChooseTappedState { .. }
            | ProgramEffect::PhaseOutUntilSourceLeaves { .. }
            | ProgramEffect::ExileTargetAndAttachedAurasUntilSourceLeavesOrUntaps { .. }
            | ProgramEffect::ExileSetUntilSourceLeaves { .. }
            | ProgramEffect::ExileGroupUntilNextEndStep { .. }
            | ProgramEffect::ReturnDelayedExileGroup { .. }
            | ProgramEffect::ImprintExiledTarget { .. }
            | ProgramEffect::Champion { .. }
            | ProgramEffect::ReturnChampion { .. }
            | ProgramEffect::RetainExiledTargetForSource { .. }
            | ProgramEffect::SacrificeSourceAndReturnLinkedExiles { .. }
            | ProgramEffect::TokenCreationWithSourceAttachment { .. }
            | ProgramEffect::TokenCreationAttached { .. }
            | ProgramEffect::JobSelect { .. }
            | ProgramEffect::CreateToken { .. }
            | ProgramEffect::Embalm { .. }
            | ProgramEffect::CopyObjectTokens { .. }
            | ProgramEffect::CopyObjectWithBaseStats { .. }
            | ProgramEffect::CreateCopyToken { .. }
            | ProgramEffect::CreateContinuousEffect { .. }
            | ProgramEffect::EntryContinuousEffect { .. }
            | ProgramEffect::AttachmentContinuousEffect { .. }
            | ProgramEffect::CreateReplacementEffect { .. }
            | ProgramEffect::RestrictObjectUntap { .. }
            | ProgramEffect::ScheduleProgram { .. }
            | ProgramEffect::ProgramForObjectControllerSchedule { .. }
            | ProgramEffect::ScheduleCancellableProgram { .. }
            | ProgramEffect::CreateDelayedTriggeredAbility { .. }
            | ProgramEffect::ChangeSpell(_)
            | ProgramEffect::CreateRuleEffect { .. }
            | ProgramEffect::ForbidDamagePrevention { .. }
            | ProgramEffect::GrantPlay(_)
            | ProgramEffect::CreatePreventionShield { .. }
            | ProgramEffect::PreventionShieldWithCounterRider { .. }
            | ProgramEffect::PreventControllerDamageFromFlyingCreatures
            | ProgramEffect::CreatePreventionPaymentPermission { .. }
            | ProgramEffect::CreateLifePaidManaPermission { .. }
            | ProgramEffect::AnyPlayerMaySacrificePermanentsOrTakeDamage { .. }
            | ProgramEffect::ChooseAndDestroyOneObject { .. }
            | ProgramEffect::CreateDyingCreatureExileReplacement { .. }
            | ProgramEffect::DestroyTargetsThenDamageCreaturesAndPlayersByDestroyedCount {
                ..
            }
            | ProgramEffect::DestroyObjectsThenDamageControllersUnlessPaid { .. }
            | ProgramEffect::LifePaymentProtectedObjectSet { .. }
            | ProgramEffect::CombatTargetPayment { .. }
            | ProgramEffect::CreateChosenSourcePreventionShield { .. }
            | ProgramEffect::CreateChosenSourceObjectPreventionShield { .. }
            | ProgramEffect::ChosenSourceDamageHalfPrevention
            | ProgramEffect::CreateSourceDamagePreventionShield
            | ProgramEffect::CreateChosenSourceDamageRedirection { .. }
            | ProgramEffect::PreventChosenSourceDamageToTarget { .. }
            | ProgramEffect::CreateChosenSourceDamageReflection
            | ProgramEffect::CreateDamageRedirectionToPlayer { .. }
            | ProgramEffect::RedirectAttachedDamageToTarget { .. }
            | ProgramEffect::CreateChosenUnblockedCombatPreventionShield { .. }
            | ProgramEffect::CreateChosenSourcePreventionAndLifeShield
            | ProgramEffect::CombatShield
            | ProgramEffect::CreateObjectCombatDamagePrevention { .. }
            | ProgramEffect::CreateSourceCombatDamagePrevention { .. }
            | ProgramEffect::CreateObjectDamagePrevention { .. }
            | ProgramEffect::CreateDamageEffect(_)
            | ProgramEffect::ChooseDamageSource { .. }
            | ProgramEffect::CreateDepartureExileReplacement { .. }
            | ProgramEffect::DealSacrificedCreaturesPowerDamageAndExile { .. }
            | ProgramEffect::PreventPlayerDamageFromAttackingCreaturesWithoutFlying { .. }
            | ProgramEffect::ReassignDefendingBlocker { .. }
            | ProgramEffect::RetargetStackObject { .. }
            | ProgramEffect::AttachTargetToTarget { .. }
            | ProgramEffect::ReversibleAuraForm { .. }
            | ProgramEffect::AttachSourceToTarget { .. }
            | ProgramEffect::DetachSource
            | ProgramEffect::DetachAttachedObject
            | ProgramEffect::ReassignBlocksBetweenAttackers { .. }
            | ProgramEffect::ForceBlockAllAttackers { .. }
            | ProgramEffect::Haunt { .. }
            | ProgramEffect::ResourcePayment(_)
            | ProgramEffect::DrawCast { .. }
            | ProgramEffect::OfferPlays { .. }
            | ProgramEffect::ExileTopAndPlay { .. }
            | ProgramEffect::AttackingCopies { .. }
            | ProgramEffect::DestroyWithResult { .. }
            | ProgramEffect::DestroySourceThenDamageControllerIfDestroyed { .. } => false,
        }
    }
}
impl RuntimeQueries for Queries<'_> {
    fn selected_legal_targets(
        &self,
        ability: vizier_content_magic::AbilityDefId,
    ) -> Option<Vec<TargetRef>> {
        (ability == self.definition).then(|| self.target.clone().into_iter().collect())
    }
    fn cards_exiled_with(&self, source: &ObjectReference) -> Option<Vec<ObjectReference>> {
        self.query.cards_exiled_with(source)
    }
    fn controlled_basic_land_count(
        &self,
        player: PlayerId,
        land_type: BasicLandType,
    ) -> Option<i64> {
        self.query.controlled_basic_land_count(player, land_type)
    }
    fn target_is_legal(&self, target_spec: u32, target: &TargetRef) -> bool {
        target_spec == 1 && self.target.as_ref() == Some(target)
    }
    fn target_owner(&self, target: &TargetRef) -> Option<PlayerId> {
        (self.target.as_ref() == Some(target))
            .then_some(self.owner?)
            .or_else(|| self.query.target_owner(target))
    }
    fn region(&self, kind: RegionKind, owner: Option<PlayerId>) -> Option<ObjectLocation> {
        self.query.region(kind, owner)
    }
    fn object_controller(&self, object: &ObjectReference) -> Option<PlayerId> {
        self.query.object_controller(object)
    }
    fn object_owner(&self, object: &ObjectReference) -> Option<PlayerId> {
        self.query.object_owner(object)
    }
    fn players_in_turn_order(&self) -> Vec<PlayerId> {
        self.query.players_in_turn_order()
    }
    fn object_payable_mana_cost(
        &self,
        object: &ObjectReference,
    ) -> Option<Vec<crate::state::ManaRequirement>> {
        let mut reference = object.clone();
        self.query.resume_information_reference(&mut reference)?;
        self.query.object_payable_mana_cost(&reference)
    }
    fn object_mana_value(&self, object: &ObjectReference) -> Option<i64> {
        {
            let mut reference = object.clone();
            self.query.resume_information_reference(&mut reference)?;
            self.query.object_mana_value(&reference)
        }
    }
    fn emerge_sacrifice_toughness(&self, object: &ObjectReference, otherwise: i64) -> Option<i64> {
        RuntimeQueries::emerge_sacrifice_toughness(&self.query, object, otherwise)
    }

    fn object_toughness(&self, object: &ObjectReference) -> Option<i64> {
        self.query.object_toughness(object)
    }
    fn object_chosen_color(&self, object: &ObjectReference) -> Option<i64> {
        self.query.object_chosen_color(object)
    }

    fn object_chosen_basic_land_type(&self, object: &ObjectReference) -> Option<i64> {
        self.query.object_chosen_basic_land_type(object)
    }
    fn object_characteristic_count(&self, object: &ObjectReference, selector: i64) -> Option<i64> {
        self.query.object_characteristic_count(object, selector)
    }
    fn opponent_count(&self, player: PlayerId) -> Option<i64> {
        RuntimeQueries::opponent_count(&self.query, player)
    }
    fn players_in_scope(
        &self,
        reference: PlayerId,
        scope: vizier_rules::PlayerScope,
    ) -> Option<Vec<PlayerId>> {
        self.query.players_in_scope(reference, scope)
    }
    fn player_measure(
        &self,
        player: PlayerId,
        measure: vizier_rules::PlayerMeasure,
    ) -> Option<i64> {
        self.query.player_measure(player, measure)
    }
    fn player_fact(&self, player: PlayerId, fact: vizier_rules::PlayerFact) -> Option<i64> {
        self.query.player_fact(player, fact)
    }
    fn moves_this_turn(
        &self,
        moves: vizier_rules::HistoryMoveQuery,
        predicate: Option<&vizier_rules::ObjectPredicate>,
        inputs: &[crate::game::evaluator::PredicateInput<'_>],
        substitutions: &[crate::state::TextWordSubstitution],
    ) -> Option<i64> {
        self.query
            .moves_this_turn(moves, predicate, inputs, substitutions)
    }
    fn player_starting_life(&self, player: PlayerId) -> Option<i64> {
        self.query.player_starting_life(player)
    }

    fn player_life_total(&self, player: PlayerId) -> Option<i64> {
        self.query.player_life_total(player)
    }
    fn opponents_damage_this_turn(&self, player: PlayerId) -> Option<i64> {
        self.query.opponents_damage_this_turn(player)
    }

    fn player_damage_this_turn(&self, player: PlayerId) -> Option<i64> {
        self.query.player_damage_this_turn(player)
    }
    fn object_is_modified(&self, object: &crate::state::ObjectReference) -> Option<bool> {
        self.query.object_is_modified(object)
    }
    fn object_has_state(
        &self,
        object: &crate::state::ObjectReference,
        fact: vizier_rules::ObjectStateFact,
    ) -> Option<bool> {
        self.query.object_has_state(object, fact)
    }
    fn object_stack_fact(
        &self,
        object: &crate::state::ObjectReference,
        fact: vizier_rules::StackFact,
    ) -> Option<bool> {
        self.query.object_stack_fact(object, fact)
    }
    fn object_ability_source(
        &self,
        object: &crate::state::ObjectReference,
    ) -> Option<Option<crate::state::ObjectReference>> {
        self.query.object_ability_source(object)
    }
    fn object_stack_targets(
        &self,
        object: &crate::state::ObjectReference,
    ) -> Option<crate::game::evaluator::StackTargets> {
        self.query.object_stack_targets(object)
    }
    fn object_was_damaged_by(
        &self,
        object: &crate::state::ObjectReference,
        source: &crate::state::ObjectReference,
    ) -> Option<bool> {
        self.query.object_was_damaged_by(object, source)
    }
    fn object_damaged_player(
        &self,
        object: &crate::state::ObjectReference,
        player: vizier_core::PlayerId,
    ) -> Option<bool> {
        self.query.object_damaged_player(object, player)
    }
    fn object_cast_origin(
        &self,
        object: &crate::state::ObjectReference,
    ) -> Option<Option<crate::game::evaluator::CastOriginRead>> {
        self.query.object_cast_origin(object)
    }
    fn object_reference_has_counter(&self, object: &crate::state::ObjectReference) -> Option<bool> {
        self.query.object_reference_has_counter(object)
    }
    fn object_reference_counter_count(
        &self,
        object: &crate::state::ObjectReference,
        counter_kind: i64,
    ) -> Option<i64> {
        self.query
            .object_reference_counter_count(object, counter_kind)
    }
    fn spell_object_targets(&self, object: &ObjectReference) -> Option<Vec<ObjectReference>> {
        self.query.spell_object_targets(object)
    }
    fn spell_announced_x(&self, object: &ObjectReference) -> Option<i64> {
        self.query.spell_announced_x(object)
    }
    fn damage_until_lethal(&self, target: &TargetRef, source: &ObjectReference) -> Option<i64> {
        self.query.damage_until_lethal(target, source)
    }
    fn object_counter_count(&self, target: &TargetRef, counter_kind: i64) -> Option<i64> {
        self.query.object_counter_count(target, counter_kind)
    }
    fn player_gained_life_this_turn(&self, player: PlayerId) -> Option<bool> {
        self.query.player_gained_life_this_turn(player)
    }
    fn player_life_gained_this_turn(&self, player: PlayerId) -> Option<i64> {
        self.query.player_life_gained_this_turn(player)
    }
    fn player_permanent_left_battlefield_this_turn(&self, player: PlayerId) -> Option<bool> {
        self.query
            .player_permanent_left_battlefield_this_turn(player)
    }
    fn void_condition(&self) -> Option<bool> {
        self.query.void_condition()
    }

    fn filtered_creature_deaths_this_turn(
        &self,
        player: vizier_core::PlayerId,
        filter: vizier_rules::CreatureDeathFilter,
    ) -> Option<i64> {
        self.query
            .filtered_creature_deaths_this_turn(player, filter)
    }

    fn creatures_died_this_turn(&self) -> Option<i64> {
        self.query.creatures_died_this_turn()
    }
    fn target_controller(&self, target: &TargetRef) -> Option<PlayerId> {
        self.query.target_controller(target)
    }
    fn target_power(&self, target: &TargetRef) -> Option<i64> {
        self.query.target_power(target)
    }
}
