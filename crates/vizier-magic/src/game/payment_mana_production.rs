//! Mana-production evaluation and triggered-mana additions.

use super::mana_program_inputs;
use crate::SimulationError;
use crate::game::evaluator::{
    CoreActionEffect, EvaluationError, ProgramEffect, RuntimeValue, evaluate_verified,
};
use crate::game::{
    EngineFault, MagicEngine, ManaAbilityActivation, TriggeredManaSelection,
    mana_activation_triggers, resolve,
};
use crate::state::VariableId;
use crate::state::{
    ManaExpiry, ManaPick, ManaUnit, ObjectReference, StackChoices, TargetRef, ZoneKind,
};
use vizier_content_magic::ActivationSourceDisposition;
use vizier_core::PlayerId;

#[path = "payment_mana_color.rs"]
mod color;
#[path = "land_mana_qualification.rs"]
pub(in crate::game) mod qualification;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) enum ManaProductionQuery {
    NoProduction,
    UnavailableChoice,
    Single(ManaUnit),
    Multiple(Vec<ManaUnit>),
}

#[derive(Debug, PartialEq, Eq)]
enum ManaProgramError {
    Engine(EngineFault),
    Evaluation(EvaluationError),
}

impl From<EngineFault> for ManaProgramError {
    fn from(fault: EngineFault) -> Self {
        Self::Engine(fault)
    }
}

impl ManaProgramError {
    fn fault(self) -> EngineFault {
        match self {
            Self::Engine(fault) => fault,
            Self::Evaluation(_) => EngineFault::ProgramEvaluation,
        }
    }

    fn unavailable_query(&self) -> bool {
        matches!(
            self,
            Self::Evaluation(
                EvaluationError::UnavailableSelectorQuery(_)
                    | EvaluationError::UnavailableStateQuery(_)
            )
        )
    }
}

impl ManaProductionQuery {
    pub(in crate::game) fn units(&self) -> &[ManaUnit] {
        match self {
            Self::NoProduction | Self::UnavailableChoice => &[],
            Self::Single(unit) => std::slice::from_ref(unit),
            Self::Multiple(units) => units,
        }
    }

    fn into_units(self) -> Vec<ManaUnit> {
        match self {
            Self::NoProduction | Self::UnavailableChoice => Vec::new(),
            Self::Single(unit) => vec![unit],
            Self::Multiple(units) => units,
        }
    }
}

impl MagicEngine {
    pub(in crate::game) fn optional_triggered_mana_selections(
        &self,
        activation: ManaAbilityActivation,
    ) -> Result<Vec<TriggeredManaSelection>, EngineFault> {
        let player = self.default_mana_player(activation)?;
        self.optional_triggered_mana_selections_for(player, activation)
    }

    pub(in crate::game) fn optional_triggered_mana_selections_for(
        &self,
        player: PlayerId,
        activation: ManaAbilityActivation,
    ) -> Result<Vec<TriggeredManaSelection>, EngineFault> {
        if !mana_activation_triggers::has_activation_trigger_sources(self.rules_query()) {
            return Ok(Vec::new());
        }
        let production = self.mana_production_for(player, activation)?;
        let Some(first) = production.units().first() else {
            return Ok(Vec::new());
        };
        mana_activation_triggers::optional_selections(
            self.rules_query(),
            player,
            activation,
            first.kind,
            self.state.next_event,
        )
    }

    pub(in crate::game) fn land_tap_mana_replacements(
        &self,
        source: vizier_core::ObjectId,
    ) -> Result<crate::game::query::context::LandTapReplacements, EngineFault> {
        self.rules_query().land_tap_mana_replacements(source)
    }

    fn replace_land_mana_units(
        &self,
        activation: ManaAbilityActivation,
        units: &mut Vec<ManaUnit>,
    ) -> Result<(), EngineFault> {
        if units.is_empty() {
            return Ok(());
        }
        let taps_source = self
            .effective_mana_ability_definition(activation.source, activation.ability_ordinal)
            .and_then(|ability| ability.activation.as_ref())
            .ok_or(EngineFault::AbilityDefinition)?
            .taps_source;
        if !taps_source {
            return Ok(());
        }
        let replacements = self.land_tap_mana_replacements(activation.source)?;
        let source = ObjectReference::Live(activation.source);
        if !replacements.kinds.is_empty() {
            let amounts = replacements.amounts.as_deref().unwrap_or_default();
            let (kind, index) = match activation.mana_kind {
                Some(ManaPick::Replacement { kind, amount_index }) if amounts.len() > 1 => {
                    (kind, usize::from(amount_index))
                }
                Some(ManaPick::Kind(kind))
                    if amounts.len() <= 1 && replacements.kinds.len() > 1 =>
                {
                    (kind, 0)
                }
                None if amounts.len() <= 1 && replacements.kinds.len() == 1 => {
                    (replacements.kinds[0], 0)
                }
                Some(
                    ManaPick::Replacement { .. } | ManaPick::Kind(_) | ManaPick::Combination(_),
                )
                | None => return Err(EngineFault::ManaAbilityShape),
            };
            if !replacements.kinds.contains(&kind) {
                return Err(EngineFault::ManaAbilityShape);
            }
            if !amounts.is_empty() {
                let amount = *amounts.get(index).ok_or(EngineFault::ManaAbilityShape)?;
                replace_whole_production(units, &source, kind, amount);
                return Ok(());
            }
            for unit in units.iter_mut().filter(|unit| unit.source == source) {
                unit.kind = kind;
            }
        }
        // A change of type alone commutes with a multiplier.
        let factor = self
            .rules_query()
            .tapped_mana_multiplier(activation.source)?;
        if factor == 1 {
            return Ok(());
        }
        // Mana that another effect adds beside this production has that
        // effect as its source and stays as it is.
        for unit in units.iter_mut().filter(|unit| unit.source == source) {
            unit.amount = unit
                .amount
                .get()
                .checked_mul(factor)
                .ok_or(EngineFault::ManaAbilityEffect)?
                .into();
        }
        Ok(())
    }

    pub(in crate::game) fn mana_unit(&self, activation: ManaAbilityActivation) -> Option<ManaUnit> {
        self.checked_mana_unit(activation).ok().flatten()
    }

    /// Unlike a display hint, an exact cost query must distinguish a failed
    /// production query from a valid activation that produces several units.
    pub(in crate::game) fn checked_mana_unit(
        &self,
        activation: ManaAbilityActivation,
    ) -> Result<Option<ManaUnit>, EngineFault> {
        self.mana_production(activation).map(|query| match query {
            ManaProductionQuery::Single(unit) => Some(unit),
            ManaProductionQuery::NoProduction
            | ManaProductionQuery::UnavailableChoice
            | ManaProductionQuery::Multiple(_) => None,
        })
    }

    fn default_mana_player(
        &self,
        activation: ManaAbilityActivation,
    ) -> Result<PlayerId, EngineFault> {
        self.rules_query()
            .mana_source_player(activation.source)
            .ok_or(EngineFault::ManaAbilityPlayer)
    }

    /// A source's normal production is memoized by activation. An activation
    /// under another player's permission has a different program parameter
    /// and spending condition, and cannot reuse or replace that memo.
    pub(in crate::game) fn mana_production_for(
        &self,
        player: PlayerId,
        activation: ManaAbilityActivation,
    ) -> Result<ManaProductionQuery, EngineFault> {
        if self.state.effects().is_empty()
            || super::delve::is_delve(activation)
            || super::convoke::is_tapping(activation)
            || self.default_mana_player(activation)? == player
        {
            return self.mana_production(activation);
        }
        let production = self.mana_unit_uncached_slow(player, activation)?;
        if production == ManaProductionQuery::UnavailableChoice {
            return Ok(production);
        }
        let mut units = production.into_units();
        self.restrict_other_mana(player, activation, &mut units)?;
        Ok(classify_mana_production(units))
    }

    fn restrict_other_mana(
        &self,
        player: PlayerId,
        activation: ManaAbilityActivation,
        units: &mut [ManaUnit],
    ) -> Result<(), EngineFault> {
        let ability = self
            .effective_mana_ability_definition(activation.source, activation.ability_ordinal)
            .ok_or(EngineFault::AbilityDefinition)?;
        let payments = self
            .rules_query()
            .other_mana_permission(player, activation.source, ability)
            .ok_or(EngineFault::ManaAbilityPlayer)?;
        // Separate effects can add their own mana to this activation.
        // Only the land's output inherits the spending restriction.
        for unit in units
            .iter_mut()
            .filter(|unit| unit.source == ObjectReference::Live(activation.source))
        {
            super::super::mana_unit_restrictions::restrict_payments(unit, payments)
                .ok_or(EngineFault::ManaAbilityShape)?;
        }
        Ok(())
    }

    pub(in crate::game) fn mana_production(
        &self,
        activation: ManaAbilityActivation,
    ) -> Result<ManaProductionQuery, EngineFault> {
        if super::delve::is_delve(activation) {
            return Ok(ManaProductionQuery::Single(super::delve::unit(activation)));
        }
        if super::convoke::is_tapping(activation) {
            return Ok(ManaProductionQuery::Single(super::convoke::unit(
                activation,
            )));
        }
        if let crate::game::payment_memo::Remembered::Known(unit) =
            crate::game::payment_memo::unit(&self.state, activation)
        {
            if crate::state::verifying_memos() {
                crate::state::check_memo("mana unit", &unit, &self.mana_unit_uncached(activation));
            }
            return unit;
        }
        let unit = self.mana_unit_uncached(activation);
        crate::game::payment_memo::remember_unit(&self.state, activation, &unit);
        unit
    }

    fn mana_unit_uncached(
        &self,
        activation: ManaAbilityActivation,
    ) -> Result<ManaProductionQuery, EngineFault> {
        if !crate::state::verifying_memos()
            && activation.mana_kind.is_none()
            && activation.sacrifice.is_none()
            && activation.counters_removed.is_none()
            && self.rules_query().has_static_free_battlefield()
            && let Some(simple) = self.simple_tap_mana_source(activation)
        {
            let restrictions = if self.pack.marks_mana_producers() {
                super::super::mana_unit_restrictions::simple_producer_restrictions(
                    simple.is_basic_land,
                    simple.is_creature,
                )
                .ok_or(EngineFault::ManaAbilityShape)?
            } else {
                Vec::new()
            };
            return Ok(ManaProductionQuery::Single(ManaUnit {
                kind: simple.kind,
                amount: simple.amount.into(),
                source: ObjectReference::Live(activation.source),
                produced_by: self.state.next_event,
                restrictions,
                riders: Vec::new(),
                snow: simple.is_snow,
                cast_only: None,
                expires: ManaExpiry::Step,
            }));
        }
        self.mana_unit_uncached_slow(self.default_mana_player(activation)?, activation)
    }

    #[cold]
    #[inline(never)]
    fn mana_unit_uncached_slow(
        &self,
        controller: PlayerId,
        activation: ManaAbilityActivation,
    ) -> Result<ManaProductionQuery, EngineFault> {
        if let Some(unit) = self.try_simple_constant_mana_production(activation)? {
            return Ok(unit);
        }
        let Some(effects) = self.mana_effects_for(controller, activation, None)? else {
            return Ok(ManaProductionQuery::NoProduction);
        };
        let Some(units) = self.mana_units_from_effects_for(controller, activation, &effects)?
        else {
            return Ok(ManaProductionQuery::UnavailableChoice);
        };
        // The ability and its program still run. Only retained effects and
        // continuous abilities can modify or replace its output here.
        if !crate::state::verifying_memos() && self.rules_query().has_static_free_battlefield() {
            return Ok(classify_mana_production(units));
        }
        let mut units = if self.state.effects().is_empty() {
            units
        } else {
            mana_activation_triggers::apply_mana_production_modifications(
                self.rules_query(),
                activation,
                units,
            )?
        };
        self.replace_land_mana_units(activation, &mut units)?;
        Ok(classify_mana_production(units))
    }

    pub(in crate::game) fn simple_tap_mana_source(
        &self,
        activation: ManaAbilityActivation,
    ) -> Option<crate::cardpack::runtime_index::SimpleTapMana> {
        let state = self.state.active_object(activation.source)?;
        if state
            .designations
            .iter()
            .any(|d| !self.characteristic_rules.history_only(d.kind))
        {
            return None;
        }
        let crate::state::ObjectRole::Permanent(permanent) = &state.role else {
            return None;
        };
        if permanent.phased_out {
            return None;
        }
        let card = state.representation.card_like()?;
        if card.copy.is_some() || card.face.face_down.is_some() {
            return None;
        }
        let top = card.top_component();
        let (crate::state::CardSubstrate::Components { definition, .. }
        | crate::state::CardSubstrate::Virtual { definition, .. }) = &top.substrate
        else {
            return None;
        };
        let face_info = self.pack.face_spell_info(top.face.face)?;
        if face_info.card != *definition {
            return None;
        }
        let simple = face_info.simple_tap_mana?;
        (simple.ordinal == activation.ability_ordinal).then_some(simple)
    }

    /// Fast path for unconditional constant `AddResource` mana abilities (such
    /// as basic lands, Strip Mine, and Basalt Monolith) without invoking the
    /// full rules VM. Disabled under memo verification so every cached result
    /// is checked against the full program evaluator.
    fn try_simple_constant_mana_production(
        &self,
        activation: ManaAbilityActivation,
    ) -> Result<Option<ManaProductionQuery>, EngineFault> {
        if crate::state::verifying_memos()
            || activation.mana_kind.is_some()
            || activation.counters_removed.is_some()
        {
            return Ok(None);
        }
        let query = self.rules_query();
        let current = query
            .current_characteristics_shared(activation.source)
            .map_err(|_| EngineFault::Characteristics)?;
        let Some(ability) =
            self.effective_mana_ability_definition(activation.source, activation.ability_ordinal)
        else {
            return Ok(None);
        };
        let Some(activation_definition) = ability.activation.as_ref() else {
            return Ok(None);
        };
        if ability.activation_time_source_counter_payment().is_some()
            || activation_definition.mana_colors_among.is_some()
            || !activation_definition.mana_kind_choices.is_empty()
            || !activation_definition.mana_spend_restrictions.is_empty()
        {
            return Ok(None);
        }
        let observer_free = query.has_static_free_battlefield();
        if !observer_free
            && activation_definition.taps_source
            && !self
                .land_tap_mana_replacements(activation.source)?
                .kinds
                .is_empty()
        {
            return Ok(None);
        }
        let Some(program_id) = ability.programs.resolution else {
            return Ok(None);
        };
        let Some((program, _)) = self.pack.verified_program(program_id) else {
            return Ok(None);
        };
        let Some((kind, amount)) = simple_constant_mana(program) else {
            return Ok(None);
        };
        if query.mana_source_player(activation.source).is_none() {
            return Err(EngineFault::ManaAbilityPlayer);
        }
        let snow = self
            .pack
            .snow_type()
            .is_some_and(|snow| current.type_line.supertypes.contains(&snow));
        let restrictions = if self.pack.marks_mana_producers() {
            super::super::mana_unit_restrictions::for_units(
                query,
                &ObjectReference::Live(activation.source),
                &[],
            )
            .ok_or(EngineFault::ManaAbilityShape)?
            .0
        } else {
            Vec::new()
        };
        let unit = ManaUnit {
            kind,
            amount: amount.into(),
            source: ObjectReference::Live(activation.source),
            produced_by: self.state.next_event,
            restrictions,
            riders: Vec::new(),
            snow,
            cast_only: None,
            expires: ManaExpiry::Step,
        };
        if observer_free {
            return Ok(Some(ManaProductionQuery::Single(unit)));
        }
        let mut units = mana_activation_triggers::apply_mana_production_modifications(
            query,
            activation,
            vec![unit],
        )?;
        self.replace_land_mana_units(activation, &mut units)?;
        Ok(Some(classify_mana_production(units)))
    }
}

/// Preserve the producer's restrictions, riders, snow quality and expiry.
/// Additional mana from a different source is a separate event (rule 106.12).
fn replace_whole_production(
    units: &mut Vec<ManaUnit>,
    source: &ObjectReference,
    kind: crate::state::ManaKind,
    amount: i64,
) {
    let mut replaced = false;
    units.retain_mut(|unit| {
        if &unit.source != source {
            return true;
        }
        if replaced || unit.amount.get() <= 0 {
            return false;
        }
        unit.kind = kind;
        unit.amount = amount.into();
        replaced = true;
        true
    });
}

fn simple_constant_mana(program: &vizier_rules::Program) -> Option<(crate::state::ManaKind, i64)> {
    use vizier_rules::{ActionKind, Operation, ValueType};
    let [player] = program.parameters.as_slice() else {
        return None;
    };
    if player.value_type != ValueType::Player || !program.captures.is_empty() {
        return None;
    }
    let [
        Operation::ConstInt {
            out: kind_reg,
            value: kind_val,
        },
        Operation::ConstInt {
            out: amount_reg,
            value: amount_val,
        },
        Operation::ApplyAction {
            kind: ActionKind::AddResource,
            inputs,
            continuation_slot: None,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if inputs.as_slice() != [*player, *kind_reg, *amount_reg] || *amount_val <= 0 {
        return None;
    }
    let kind = crate::game::evaluator::mana_kind(*kind_val).ok()?;
    Some((kind, *amount_val))
}

impl MagicEngine {
    #[cfg(test)]
    pub(in crate::game) fn mana_effects(
        &self,
        activation: ManaAbilityActivation,
        choices: Option<&StackChoices>,
    ) -> Result<Option<Vec<ProgramEffect>>, EngineFault> {
        self.mana_effects_for(self.default_mana_player(activation)?, activation, choices)
    }

    pub(in crate::game) fn mana_effects_for(
        &self,
        controller: PlayerId,
        activation: ManaAbilityActivation,
        choices: Option<&StackChoices>,
    ) -> Result<Option<Vec<ProgramEffect>>, EngineFault> {
        self.mana_effects_detailed(controller, activation, choices)
            .map_err(ManaProgramError::fault)
    }

    fn mana_effects_detailed(
        &self,
        controller: PlayerId,
        activation: ManaAbilityActivation,
        choices: Option<&StackChoices>,
    ) -> Result<Option<Vec<ProgramEffect>>, ManaProgramError> {
        self.rules_query()
            .current_characteristics_shared(activation.source)
            .map_err(|_| EngineFault::Characteristics)?;
        let ability = self
            .effective_mana_ability_definition(activation.source, activation.ability_ordinal)
            .ok_or(EngineFault::AbilityDefinition)?;
        let activation_definition = ability
            .activation
            .as_ref()
            .ok_or(EngineFault::AbilityDefinition)?;
        // The number of removed counters is an input of the program, beside
        // the named color (rule 107.3a).
        let counters = match ability.activation_time_source_counter_payment() {
            Some((_, variable)) => Some(
                match choices {
                    Some(choices) => choices
                        .variables
                        .get(&VariableId(u32::from(variable)))
                        .map(|value| value.get()),
                    None => self.mana_counter_quote(activation).map(i64::from),
                }
                .ok_or(EngineFault::ManaAbilityShape)?,
            ),
            None => None,
        };
        let choices = choices.filter(|_| counters.is_none());
        // An announced X of the cost is the same input. Without one, an offer
        // quotes one unit, as for removed counters.
        let counters = counters.or_else(|| {
            (choices.is_none() && self.mana_announced_variable(ability).is_some())
                .then(|| super::counter_mana::stated_mana_number(activation))
        });
        let program_id = choices
            .map_or(ability.programs.resolution, |choices| {
                crate::game::activation_announcement::resolution_program(ability, choices)
            })
            .ok_or(EngineFault::ManaAbilityProgram)?;
        let (program, verification) = self
            .pack
            .verified_program(program_id)
            .ok_or(EngineFault::ManaAbilityProgram)?;
        if !crate::state::verifying_memos()
            && choices.is_none()
            && activation.mana_kind.is_none()
            && activation.counters_removed.is_none()
            && let Some((kind, amount)) = simple_constant_mana(program)
            && let Ok(amount) = u32::try_from(amount)
        {
            return Ok(Some(vec![ProgramEffect::CoreAction(
                CoreActionEffect::AddResource {
                    player: controller,
                    kind,
                    amount,
                    expires: ManaExpiry::Step,
                },
            )]));
        }
        let parameters =
            if let Some(choices) = choices {
                resolve::spell_program_inputs_for_source(
                    program,
                    ability,
                    choices,
                    controller,
                    &ObjectReference::Live(activation.source),
                )
                .ok_or(EngineFault::ManaAbilityShape)?
            } else {
                let mut intrinsic_activation = activation;
                let replaces_mana = activation_definition.taps_source
                    && !self
                        .land_tap_mana_replacements(activation.source)?
                        .kinds
                        .is_empty();
                if (replaces_mana || activation.mana_kind.is_none())
                    && let Some(scope) = vizier_content_magic::land_mana_scope(program)
                {
                    let kinds = self
                        .rules_query()
                        .qualified_land_mana_kinds(controller, scope)?;
                    let available = activation_definition
                        .mana_kind_choices
                        .iter()
                        .copied()
                        .map(crate::cardpack::map_mana_kind)
                        .find(|kind| kinds.contains(*kind));
                    let Some(kind) = available else {
                        return Ok(Some(Vec::new()));
                    };
                    if !replaces_mana {
                        return Err(EngineFault::ManaAbilityShape.into());
                    }
                    intrinsic_activation.mana_kind = Some(kind.into());
                } else if replaces_mana {
                    intrinsic_activation.mana_kind = self
                        .intrinsic_mana_kinds(controller, activation.source, ability)?
                        .first()
                        .copied()
                        .map(Into::into);
                }
                // An unavailable intrinsic choice produces nothing to replace.
                if intrinsic_activation.mana_kind.is_none()
                    && activation_definition.mana_colors_among.is_some()
                {
                    return Ok(Some(Vec::new()));
                }
                let mut parameters = mana_program_inputs(
                    program,
                    controller,
                    intrinsic_activation,
                    &activation_definition.mana_kind_choices,
                    counters,
                )
                .ok_or(EngineFault::ManaAbilityShape)?;
                if program.parameters.last().is_some_and(|parameter| {
                    parameter.value_type == vizier_rules::ValueType::Ability
                }) {
                    parameters.push(RuntimeValue::Ability(ability.id));
                }
                parameters
            };
        let effects = classify_mana_evaluation(evaluate_verified(
            &self.rules_query(),
            self.pack.ruleset(),
            program,
            verification,
            parameters,
        ))?;
        Ok(match activation.mana_kind {
            Some(ManaPick::Combination(combination))
                if vizier_content_magic::mana_combination(program) =>
            {
                effects.map(|effects| crate::game::mana_combination::divide(effects, combination))
            }
            Some(ManaPick::Combination(_)) => Some(Vec::new()),
            Some(ManaPick::Kind(_) | ManaPick::Replacement { .. }) | None => effects,
        })
    }

    #[cfg(test)]
    fn mana_units_from_effects(
        &self,
        activation: ManaAbilityActivation,
        effects: &[ProgramEffect],
    ) -> Result<Option<Vec<ManaUnit>>, EngineFault> {
        self.mana_units_from_effects_for(self.default_mana_player(activation)?, activation, effects)
    }

    fn mana_units_from_effects_for(
        &self,
        controller: PlayerId,
        activation: ManaAbilityActivation,
        effects: &[ProgramEffect],
    ) -> Result<Option<Vec<ManaUnit>>, EngineFault> {
        let source = ObjectReference::Live(activation.source);
        if super::super::linked_exile_mana::restores_payment(effects, &source) {
            return super::super::linked_exile_mana::noted_mana(self.rules_query(), &source)
                .map(Some);
        }
        let resource_count = effects
            .iter()
            .take_while(|effect| {
                matches!(
                    effect,
                    ProgramEffect::CoreAction(
                        CoreActionEffect::AddResource { .. }
                            | CoreActionEffect::LandQualifiedResource { .. },
                    )
                )
            })
            .count();
        if !effects[..resource_count].iter().all(|effect| {
            matches!(
                effect,
                ProgramEffect::CoreAction(
                    CoreActionEffect::AddResource { player, .. }
                        | CoreActionEffect::LandQualifiedResource { player, .. },
                )
                    if *player == controller
            )
        }) || !effects[resource_count..].iter().all(|effect| {
            matches!(
                effect,
                ProgramEffect::ScheduleProgram { .. }
                    | ProgramEffect::CreateDelayedTriggeredAbility { .. }
                    | ProgramEffect::LifeChange { .. }
            )
                || matches!(effect, ProgramEffect::CreateContinuousEffect { .. }
                    if resource_count == 1 && effects.len() == 2)
                || matches!(effect, ProgramEffect::RestrictObjectUntap { target: TargetRef::Object(object), .. } if *object == activation.source)
                || matches!(effect, ProgramEffect::CounterChange {
                        target: TargetRef::Object(object),
                        ..
                    } if *object == activation.source)
                || matches!(effect, ProgramEffect::CounterChange {
                        target: TargetRef::Player(player), amount, ..
                    } if *player == controller && *amount > 0)
                || matches!(effect, ProgramEffect::Damage {
                        target: crate::state::TargetRef::Player(recipient), amount,
                    } if *recipient == controller && *amount > 0)
                || sacrifices(effect, activation.source)
        }) {
            return Err(EngineFault::ManaAbilityShape);
        }
        let definition = self
            .effective_mana_ability_definition(activation.source, activation.ability_ordinal)
            .ok_or(EngineFault::AbilityDefinition)?
            .activation
            .as_ref()
            .ok_or(EngineFault::AbilityDefinition)?;
        let (restrictions, riders) = super::super::mana_unit_restrictions::for_units(
            self.rules_query(),
            &ObjectReference::Live(activation.source),
            &definition.mana_spend_restrictions,
        )
        .ok_or(EngineFault::ManaAbilityShape)?;
        let snow = self
            .rules_query()
            .source_is_snow(&ObjectReference::Live(activation.source))
            .map_err(|_| EngineFault::Characteristics)?;
        let units = effects[..resource_count]
            .iter()
            .map(|effect| {
                let ProgramEffect::CoreAction(
                    CoreActionEffect::AddResource { kind, amount, .. }
                    | CoreActionEffect::LandQualifiedResource { kind, amount, .. },
                ) = effect
                else {
                    unreachable!("resource prefix was validated")
                };
                if let ProgramEffect::CoreAction(CoreActionEffect::LandQualifiedResource {
                    scope,
                    ..
                }) = effect
                    && !self
                        .rules_query()
                        .qualified_land_mana_kinds(controller, *scope)?
                        .contains(*kind)
                {
                    return Ok(None);
                }
                Ok(Some(ManaUnit {
                    kind: *kind,
                    amount: i64::from(*amount).into(),
                    source: ObjectReference::Live(activation.source),
                    produced_by: self.state.next_event,
                    restrictions: restrictions.clone(),
                    riders: riders.clone(),
                    snow,
                    cast_only: None,
                    expires: ManaExpiry::Step,
                }))
            })
            .collect::<Result<Option<Vec<_>>, EngineFault>>()?;
        Ok(units)
    }

    /// The disposition of the source that this activation leaves: the one of
    /// its cost, or the sacrifice that its program makes after it adds mana.
    pub(in crate::game) fn mana_source_disposition(
        &self,
        player: PlayerId,
        activation: ManaAbilityActivation,
        cost: ActivationSourceDisposition,
    ) -> Result<ActivationSourceDisposition, crate::game::EngineFault> {
        let may_sacrifice = self
            .effective_mana_ability_definition(activation.source, activation.ability_ordinal)
            .and_then(|ability| ability.programs.resolution)
            .and_then(|program| self.pack.catalog().program(program))
            .is_some_and(|program| {
                [
                    vizier_rules::ActionKind::SacrificeObject,
                    vizier_rules::ActionKind::BatchSacrifice,
                ]
                .iter()
                .any(|action| {
                    program
                        .required_capabilities
                        .contains(&vizier_rules::Capability::CoreAction(*action))
                })
            });
        if !may_sacrifice
            || self
                .controller(activation.source)
                .is_some_and(|controller| controller != player)
        {
            return Ok(cost);
        }
        let sacrificed = self
            .mana_effects_for(player, activation, None)?
            .is_some_and(|effects| {
                effects
                    .iter()
                    .any(|effect| sacrifices(effect, activation.source))
            });
        Ok(if sacrificed {
            ActivationSourceDisposition::Sacrifice
        } else {
            cost
        })
    }

    pub(in crate::game) fn append_mana_followups(
        &self,
        controller: PlayerId,
        activation: ManaAbilityActivation,
        choices: Option<&StackChoices>,
        mutations: &mut Vec<crate::state::MagicEventKind>,
    ) -> Result<(), crate::game::EngineFault> {
        let effects = self
            .mana_effects_for(controller, activation, choices)?
            .ok_or(EngineFault::ManaAbilityEffect)?;
        if super::super::linked_exile_mana::restores_payment(
            &effects,
            &ObjectReference::Live(activation.source),
        ) {
            return Ok(());
        }
        self.mana_units_from_effects_for(controller, activation, &effects)?
            .ok_or(crate::game::EngineFault::ManaAbilityEffect)?;
        let definition = self
            .effective_mana_ability_definition(activation.source, activation.ability_ordinal)
            .ok_or(crate::game::EngineFault::AbilityDefinition)?;
        if !self.state.effects().is_empty()
            && self.pack.has_mana_activation_triggers()
            && let Some(owner) = self.rules_query().controller(activation.source)
            && owner != controller
        {
            // Permission to activate another player's source does not move a
            // reward naming that permanent's controller into the payer's pool.
            let produced = self.mana_production_for(controller, activation)?;
            mana_activation_triggers::credit_land_controller(
                self.rules_query(),
                activation,
                controller,
                owner,
                produced.units(),
                mutations,
            )?;
        }
        // A legal activation can produce no mana. Skip the evaluated resource
        // effects even when the selected ability produced no mana units.
        for effect in effects.into_iter().skip_while(|effect| {
            matches!(
                effect,
                ProgramEffect::CoreAction(
                    CoreActionEffect::AddResource { .. }
                        | CoreActionEffect::LandQualifiedResource { .. }
                ) | ProgramEffect::CreateRuleEffect {
                    rule: vizier_rules::CapturedRuleKind::RestoreLinkedExilePayment,
                    ..
                }
            )
        }) {
            // Damage proposals are prepared at the command boundary, after costs
            // have been staged and before state-based actions or priority.
            if matches!(effect, ProgramEffect::Damage { .. }) {
                continue;
            }
            if matches!(effect, ProgramEffect::CounterChange { .. }) {
                continue;
            }
            // The sacrifice moves the source with the disposition of its cost.
            if sacrifices(&effect, activation.source) {
                continue;
            }
            // Life gain replacements apply where the command commits.
            if let ProgramEffect::LifeChange { player, amount } = effect {
                crate::game::trigger_effect::push_life_change(
                    self.rules_query(),
                    mutations,
                    player,
                    amount,
                )?;
                continue;
            }
            if let ProgramEffect::RestrictObjectUntap { target, duration } = effect {
                crate::game::mana_next_untap::append(
                    self, activation, &target, duration, mutations,
                )?;
                continue;
            }
            if matches!(effect, ProgramEffect::CreateContinuousEffect { .. }) {
                color::append(self, activation, definition, controller, effect, mutations)?;
                continue;
            }
            let id = self
                .state
                .effects()
                .next_id_after_events(mutations.iter(), crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
                .map_err(|_| crate::game::EngineFault::EffectIdentity)?;
            let context = crate::game::schedule::ScheduledProgramContext {
                source: ObjectReference::Live(activation.source),
                controller,
                provenance_program: definition
                    .programs
                    .resolution
                    .ok_or(crate::game::EngineFault::AbilityDefinition)?,
            };
            let event = if let ProgramEffect::ScheduleProgram {
                second,
                ability,
                boundary,
                captures,
            } = effect
            {
                crate::game::schedule::program_event(
                    self.rules_query(),
                    id,
                    context,
                    crate::game::schedule::Payload {
                        creator: ability,
                        second,
                    },
                    boundary,
                    &captures,
                )?
            } else if let ProgramEffect::CreateDelayedTriggeredAbility {
                ability,
                second,
                subject,
                duration,
                captures,
            } = effect
            {
                // The created trigger watches what happens after the mana
                // ability resolves (rule 603.7a).
                let payload = crate::game::schedule::Payload {
                    creator: ability,
                    second,
                };
                crate::game::schedule::triggered_program_event(
                    self, id, context, payload, &subject, duration, &captures,
                )?
            } else {
                return Err(crate::game::EngineFault::ManaAbilityEffect);
            };
            mutations.push(event);
        }
        Ok(())
    }

    pub(in crate::game) fn apply_mana_ability_counter_changes(
        &self,
        controller: PlayerId,
        activation: ManaAbilityActivation,
        choices: Option<&StackChoices>,
        mutations: &mut Vec<crate::state::MagicEventKind>,
    ) -> Result<(), crate::game::EngineFault> {
        let effects = self
            .mana_effects_for(controller, activation, choices)?
            .ok_or(EngineFault::ManaAbilityEffect)?;
        for effect in effects {
            let ProgramEffect::CounterChange {
                target,
                counter_kind,
                amount,
            } = effect
            else {
                continue;
            };
            let valid = match &target {
                TargetRef::Object(object) => *object == activation.source,
                TargetRef::Player(player) => amount > 0 && *player == controller,
                TargetRef::Team(_) => false,
            };
            if !valid {
                return Err(crate::game::EngineFault::ManaAbilityEffect);
            }
            crate::game::source_counter::change_target(
                self.rules_query(),
                &target,
                counter_kind,
                amount,
                mutations,
            )?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub(in crate::game) fn checked_mana_units_with_choices(
        &self,
        activation: ManaAbilityActivation,
        choices: &StackChoices,
    ) -> Result<Vec<ManaUnit>, EngineFault> {
        self.checked_mana_units_with_choices_for(
            self.default_mana_player(activation)?,
            activation,
            choices,
        )
    }

    pub(in crate::game) fn checked_mana_units_with_choices_for(
        &self,
        player: PlayerId,
        activation: ManaAbilityActivation,
        choices: &StackChoices,
    ) -> Result<Vec<ManaUnit>, EngineFault> {
        let effects = self
            .mana_effects_for(player, activation, Some(choices))?
            .ok_or(EngineFault::ManaAbilityEffect)?;
        let base_units = self
            .mana_units_from_effects_for(player, activation, &effects)?
            .ok_or(EngineFault::ManaAbilityEffect)?;
        let mut units = if self.state.effects().is_empty() {
            base_units
        } else {
            mana_activation_triggers::apply_mana_production_modifications(
                self.rules_query(),
                activation,
                base_units,
            )?
        };
        self.replace_land_mana_units(activation, &mut units)?;
        if !self.state.effects().is_empty() && self.default_mana_player(activation)? != player {
            self.restrict_other_mana(player, activation, &mut units)?;
        }
        if (self.pack.has_mana_activation_triggers() || !self.state.effects().is_empty())
            && !units.is_empty()
        {
            units.extend(mana_activation_triggers::additional_mana_units_for(
                self.rules_query(),
                player,
                activation,
                &units,
                self.state.next_event,
                None,
            )?);
        }
        Ok(units)
    }

    pub(in crate::game) fn mana_units_for(
        &self,
        player: PlayerId,
        activation: ManaAbilityActivation,
    ) -> Option<Vec<ManaUnit>> {
        self.checked_mana_units_with_triggered_mana_choices(player, activation, None)
            .ok()
    }

    pub(in crate::game) fn mana_units(
        &self,
        activation: ManaAbilityActivation,
    ) -> Option<Vec<ManaUnit>> {
        if super::delve::is_delve(activation) {
            return Some(vec![super::delve::unit(activation)]);
        }
        if super::convoke::is_tapping(activation) {
            return Some(vec![super::convoke::unit(activation)]);
        }
        self.checked_mana_units(activation).ok()
    }

    pub(in crate::game) fn checked_mana_units(
        &self,
        activation: ManaAbilityActivation,
    ) -> Result<Vec<ManaUnit>, EngineFault> {
        self.checked_mana_units_with_triggered_mana_choices(
            self.default_mana_player(activation)?,
            activation,
            None,
        )
    }

    /// Cost preparation must not read an infallible display projection first:
    /// it may omit a source whose characteristics or mana program failed.
    fn payment_mana_query_failure(
        &self,
        player: vizier_core::PlayerId,
    ) -> Result<(), (EngineFault, Option<ManaAbilityActivation>)> {
        let query = self.rules_query();
        for object in query.rules_objects_in(query.location(ZoneKind::Battlefield, None)) {
            query
                .current_characteristics_shared(object)
                .map_err(|_| (EngineFault::Characteristics, None))?;
        }
        let offers = self.mana_abilities_with_funding(player, false);
        if let Some(fault) = offers.fault {
            return Err((fault, None));
        }
        for activation in offers.activations {
            self.mana_production_for(player, activation)
                .map_err(|fault| (fault, Some(activation)))?;
        }
        Ok(())
    }

    /// Preserve a recipient-only query gap without changing saved command
    /// faults. Native mana execution keeps its existing fault code.
    pub(in crate::game) fn validate_recipient_payment_mana_queries(
        &self,
        player: vizier_core::PlayerId,
    ) -> Result<(), SimulationError> {
        self.payment_mana_query_failure(player)
            .map_err(|(fault, activation)| {
                self.recipient_mana_query_error(player, fault, activation)
            })
    }

    /// A standalone preview needs only the chosen source's production query.
    /// Another source may lack an exact quote without poisoning this one.
    pub(in crate::game) fn validate_recipient_mana_activation_query(
        &self,
        activation: ManaAbilityActivation,
    ) -> Result<(), SimulationError> {
        let player = self
            .in_flight
            .as_ref()
            .map(|cursor| cursor.decision_player)
            .or_else(|| self.priority_holder())
            .ok_or(SimulationError::InvalidAction)?;
        self.mana_production_for(player, activation)
            .map(|_| ())
            .map_err(|fault| self.recipient_mana_query_error(player, fault, Some(activation)))
    }

    fn recipient_mana_query_error(
        &self,
        player: PlayerId,
        fault: EngineFault,
        activation: Option<ManaAbilityActivation>,
    ) -> SimulationError {
        if fault == EngineFault::ProgramEvaluation
            && self.cost_query_regions.is_some()
            && activation.is_some_and(|activation| {
                self.mana_effects_detailed(player, activation, None)
                    .is_err_and(|error| error.unavailable_query())
            })
        {
            SimulationError::QueryUnavailable
        } else {
            SimulationError::RulesFault(fault)
        }
    }

    pub(in crate::game) fn mana_trigger_questions(
        &self,
        player: PlayerId,
        activation: ManaAbilityActivation,
    ) -> Result<Vec<mana_activation_triggers::ManaTriggerQuestion>, EngineFault> {
        // Production has already applied the replacements once (rule 614.5).
        let produced = self.mana_production_for(player, activation)?.into_units();
        mana_activation_triggers::choices(
            self.rules_query(),
            player,
            activation,
            &produced,
            self.state.next_event,
        )
    }

    pub(in crate::game) fn mana_trigger_elections_valid(
        &self,
        player: PlayerId,
        activation: ManaAbilityActivation,
        elections: &[TriggeredManaSelection],
    ) -> Result<bool, EngineFault> {
        let questions = self.mana_trigger_questions(player, activation)?;
        let options = questions
            .iter()
            .flat_map(|question| &question.options)
            .filter_map(|(selection, _)| *selection);
        let optional = self.optional_triggered_mana_selections_for(player, activation)?;
        let mut identities = std::collections::BTreeSet::new();
        for selection in elections {
            if !identities.insert((selection.source, selection.ability))
                || !(optional.contains(selection)
                    || options.clone().any(|answer| answer == *selection))
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(in crate::game) fn checked_mana_units_with_triggered_mana_choices(
        &self,
        player: PlayerId,
        activation: ManaAbilityActivation,
        accepted_triggered_mana: Option<&[TriggeredManaSelection]>,
    ) -> Result<Vec<ManaUnit>, EngineFault> {
        if super::delve::is_delve(activation) {
            return Ok(vec![super::delve::unit(activation)]);
        }
        if super::convoke::is_tapping(activation) {
            return Ok(vec![super::convoke::unit(activation)]);
        }
        let mut units = self.mana_production_for(player, activation)?.into_units();
        if !units.is_empty() {
            units.extend(mana_activation_triggers::additional_mana_units_for(
                self.rules_query(),
                player,
                activation,
                &units,
                self.state.next_event,
                accepted_triggered_mana,
            )?);
        }
        Ok(units)
    }
}

/// Whether the effect is the sacrifice of this source. A program with more
/// than one instruction sacrifices the source as a set of one.
fn sacrifices(effect: &ProgramEffect, source: vizier_core::ObjectId) -> bool {
    matches!(effect, ProgramEffect::CoreAction(CoreActionEffect::SacrificeObject {
        target: crate::state::TargetRef::Object(object),
    }) if *object == source)
        || matches!(effect, ProgramEffect::CoreAction(CoreActionEffect::BatchSacrifice {
            objects,
        }) if objects.as_slice() == [ObjectReference::Live(source)])
}

fn classify_mana_production(mut units: Vec<ManaUnit>) -> ManaProductionQuery {
    match units.len() {
        0 => ManaProductionQuery::NoProduction,
        1 => ManaProductionQuery::Single(units.pop().expect("one unit")),
        _ => ManaProductionQuery::Multiple(units),
    }
}

fn classify_mana_evaluation(
    result: Result<Vec<ProgramEffect>, EvaluationError>,
) -> Result<Option<Vec<ProgramEffect>>, ManaProgramError> {
    match result {
        Ok(effects) => Ok(Some(effects)),
        Err(EvaluationError::ExplicitFailure(_)) => Ok(None),
        Err(error) => Err(ManaProgramError::Evaluation(error)),
    }
}

#[cfg(test)]
#[path = "payment_mana_production_tests.rs"]
pub(in crate::game) mod counted_tests;
#[cfg(test)]
#[path = "payment_mana_query_tests.rs"]
mod tests;
