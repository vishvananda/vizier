//! Refuse altered extort triggers, payments or drains instead of printing a keyword.
use super::super::token::{
    ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken,
    TermCase,
};
use super::{CanonicalAbility, RulesTextRenderer};
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityTrait, AbilityZone, DefinitionCatalog,
    ManaKind, ManaSymbol, ResolutionPaymentCost, ResolutionPaymentOutcome, SourceTapCondition,
    TargetPredicate, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerPlayer, TriggerSubject,
    ZoneChangeReasonFilter,
};
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind, Register, SelectorKind,
    ValueType,
};

impl RulesTextRenderer<'_> {
    pub(super) fn render_extort(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        if !valid(self.catalog, ability) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "extort trigger, payment and drain",
            ));
        }
        let keyword = self
            .catalog
            .registries
            .keywords
            .id_for("Extort")
            .ok_or(RulesTextErrorKind::MissingMechanic)?;
        let mut tokens = vec![RulesTextToken::Keyword(keyword, TermCase::Canonical)];
        if self.reminder_policy == ReminderPolicy::Standard {
            tokens.push(RulesTextToken::Text(" (Whenever you cast a spell, you may pay {W/B}. If you do, each opponent loses 1 life and you gain that much life.)".to_owned()));
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens,
        })
    }
}

fn valid(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let expected = TriggerDefinition {
        event: TriggerEventKind::SpellCast,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: TriggerActivationCostFilter::Any,
        activation_kind_filter: TriggerActivationKindFilter::Any,
        condition_program: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: ZoneChangeReasonFilter::Any,
        object_filter: Some(TargetPredicate::Spell),
        controller_scope: TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: TriggerSubject::Any,
        captures: Vec::new(),
        observation_condition: None,
    };
    let Some(payment) = &ability.resolution_payment else {
        return false;
    };
    let ResolutionPaymentCost::Fixed(cost) = payment.cost else {
        return false;
    };
    if payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Paid
        || payment.preparation_program.is_some()
        || payment.alternate_program.is_some()
        || !catalog.cost(cost).is_some_and(|cost| {
            cost.symbols.as_slice() == [ManaSymbol::Hybrid(ManaKind::White, ManaKind::Black)]
        })
    {
        return false;
    }
    let mut unstaged = ability.clone();
    unstaged.resolution_payment = None;
    ability.kind == AbilityKind::Triggered
        && ability.trigger.as_deref() == Some(&expected)
        && crate::ability_contract::unstaged_metadata(&unstaged)
        && ability.active_zones.zones.as_slice() == [AbilityZone::Battlefield]
        && ability.targets.is_empty()
        && ability.captures.is_empty()
        && ability.static_contributions.is_empty()
        && ability.traits.iter().copied().collect::<Vec<_>>() == [AbilityTrait::TriggeredAbility]
        && ability.programs
            == (AbilityPrograms {
                resolution: ability.programs.resolution,
                ..AbilityPrograms::default()
            })
        && valid_program(catalog, ability)
}

fn valid_program(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    let controller = Register::new(0, ValueType::Player);
    let players = Register::new(1, ValueType::PlayerSet);
    let loss = Register::new(2, ValueType::Int);
    program.kind == ProgramKind::TriggerResolution
        && program.parameters == [controller]
        && program.captures.is_empty()
        && program.required_capabilities
            == [
                Capability::CandidateSelection,
                Capability::StateQuery,
                Capability::LifeChangeProposal,
                Capability::CoreAction(ActionKind::DrainOpponentLife),
            ]
            .into_iter()
            .collect()
        && program.operations
            == [
                Operation::Select {
                    out: players,
                    selector: SelectorKind::PlayersInTurnOrder,
                    inputs: Vec::new(),
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::ConstInt {
                    out: loss,
                    value: 1,
                },
                Operation::ApplyAction {
                    kind: ActionKind::DrainOpponentLife,
                    inputs: vec![players, controller, loss],
                    continuation_slot: None,
                    item_bound: MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::Return,
            ]
}
