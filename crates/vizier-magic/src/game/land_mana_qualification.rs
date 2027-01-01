//! CR 106.7. Evaluate mana effects without paying costs or committing events.
use std::collections::{BTreeMap, VecDeque};

use vizier_content_magic::{AbilityDefinition, ActivationDefinition};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{LandManaScope, ValueType};

use super::{
    CoreActionEffect, ProgramEffect, RuntimeValue, evaluate_verified, mana_program_inputs,
};
use crate::game::query::RulesQuery;
use crate::game::{EngineFault, ManaAbilityActivation};
use crate::state::{ManaKind, ObjectRole, ZoneKind};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(in crate::game) struct ManaKinds(u8);

impl ManaKinds {
    pub(in crate::game) fn contains(self, kind: ManaKind) -> bool {
        self.0 & Self::bit(kind) != 0
    }

    fn bit(kind: ManaKind) -> u8 {
        1 << crate::game::payment::mana_kind_tag(kind)
    }

    fn from_kinds(kinds: impl IntoIterator<Item = ManaKind>) -> Self {
        Self(
            kinds
                .into_iter()
                .fold(0, |mask, kind| mask | Self::bit(kind)),
        )
    }

    fn is_empty(self) -> bool {
        self.0 == 0
    }

    fn include(&mut self, other: Self) -> bool {
        let before = self.0;
        self.0 |= other.0;
        self.0 != before
    }
}

pub(in crate::game) type ScopeKey = (PlayerId, LandManaScope);

struct Land {
    object: ObjectId,
    controller: PlayerId,
    basic: bool,
    gate: bool,
}

#[derive(Default)]
struct Production {
    direct: ManaKinds,
    dependent: Vec<Dependency>,
}

#[derive(Clone, Copy)]
struct Dependency {
    from: ScopeKey,
    choices: ManaKinds,
    replacements: ManaKinds,
}

impl Dependency {
    fn output(self, available: ManaKinds) -> ManaKinds {
        let intrinsic = ManaKinds(self.choices.0 & available.0);
        if intrinsic.is_empty() || self.replacements.is_empty() {
            intrinsic
        } else {
            self.replacements
        }
    }
}

pub(in crate::game) fn solve(
    query: RulesQuery<'_>,
    controller: PlayerId,
    scope: LandManaScope,
) -> Result<BTreeMap<ScopeKey, ManaKinds>, EngineFault> {
    let root = (controller, scope);
    let lands = lands(query)?;
    let mut productions = BTreeMap::new();
    let mut kinds = BTreeMap::new();
    let mut dependents = BTreeMap::<ScopeKey, Vec<(ScopeKey, Dependency)>>::new();
    let mut pending = VecDeque::from([root]);
    while let Some(key @ (observer, scope)) = pending.pop_front() {
        if kinds.contains_key(&key) {
            continue;
        }
        let mut output = ManaKinds::default();
        for land in lands.iter().filter(|land| match scope {
            LandManaScope::Opponent => query.players_are_opponents(observer, land.controller),
            LandManaScope::Controller => land.controller == observer,
            LandManaScope::ControllerBasic => land.controller == observer && land.basic,
            LandManaScope::ControllerGate => land.controller == observer && land.gate,
        }) {
            let production = match productions.entry(land.object) {
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::btree_map::Entry::Vacant(entry) => {
                    entry.insert(produce(query, land)?)
                }
            };
            output.include(production.direct);
            for dependency in production.dependent.iter().copied() {
                dependents
                    .entry(dependency.from)
                    .or_default()
                    .push((key, dependency));
                pending.push_back(dependency.from);
            }
        }
        kinds.insert(key, output);
    }

    // Start with independent producers and propagate each new type along the
    // dependency edges. An unseeded cycle never enters this work queue. A
    // scope can gain only six kinds, so even a mutual dependency terminates.
    let mut pending = kinds
        .iter()
        .filter_map(|(key, output)| (!output.is_empty()).then_some(*key))
        .collect::<VecDeque<_>>();
    while let Some(source) = pending.pop_front() {
        let available = kinds[&source];
        for (key, dependency) in dependents.get(&source).into_iter().flatten() {
            let target = kinds.get_mut(key).expect("discovered scope");
            if target.include(dependency.output(available)) {
                pending.push_back(*key);
            }
        }
    }
    Ok(kinds)
}

fn lands(query: RulesQuery<'_>) -> Result<Vec<Land>, EngineFault> {
    let battlefield = query.objects_in(query.location(ZoneKind::Battlefield, None));
    let mut lands = Vec::new();
    visit_lands(query, battlefield, |land| lands.push(land))?;
    Ok(lands)
}

fn visit_lands(
    query: RulesQuery<'_>,
    candidates: &[ObjectId],
    mut visit: impl FnMut(Land),
) -> Result<(), EngineFault> {
    let Some(land_type) = query.pack.land_type() else {
        return Ok(());
    };
    let basic = query.pack.catalog().registries.supertypes.id_for("Basic");
    let gate = query.pack.catalog().registries.subtypes.id_for("Gate");
    for &object in candidates {
        if !query.object(object).is_some_and(|state| {
            matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        }) {
            continue;
        }
        let current = query
            .current_characteristics_shared(object)
            .map_err(|_| EngineFault::Characteristics)?;
        if current.type_line.card_types.contains(&land_type)
            && let Some(controller) = current.controller
        {
            visit(Land {
                object,
                controller,
                basic: basic.is_some_and(|basic| current.type_line.supertypes.contains(&basic)),
                gate: gate.is_some_and(|gate| current.type_line.subtypes.contains(&gate)),
            });
        }
    }
    Ok(())
}

/// A single land qualifies at most once, regardless of the number of mana
/// abilities or units produced. Activation costs and tap status do not enter
/// the qualification (rule 106.7).
pub(in crate::game) fn could_produce(
    query: RulesQuery<'_>,
    object: ObjectId,
    kind: ManaKind,
) -> Result<bool, EngineFault> {
    let mut candidate = None;
    visit_lands(query, &[object], |land| candidate = Some(land))?;
    let Some(land) = candidate else {
        return Ok(false);
    };
    let production = produce(query, &land)?;
    if production.direct.contains(kind) {
        return Ok(true);
    }
    for dependency in production.dependent {
        let (controller, scope) = dependency.from;
        let kinds = query.qualified_land_mana_kinds(controller, scope)?;
        if dependency.output(kinds).contains(kind) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn produce(query: RulesQuery<'_>, land: &Land) -> Result<Production, EngineFault> {
    let mut production = Production::default();
    let mut replacements = None;
    for ability in query.effective_mana_ability_definitions(land.object) {
        let Some(activation) = ability.activation.as_ref() else {
            continue;
        };
        let replacements = if activation.taps_source {
            match replacements {
                Some(kinds) => kinds,
                None => *replacements.insert(replacement_kinds(query, land)?),
            }
        } else {
            ManaKinds::default()
        };
        let modes = ability
            .mode_choice
            .as_ref()
            .into_iter()
            .flat_map(|choice| &choice.modes);
        let programs = ability
            .programs
            .resolution
            .into_iter()
            .chain(modes.map(|mode| mode.program));
        for program_id in programs {
            let (program, verification) = query
                .pack
                .verified_program(program_id)
                .ok_or(EngineFault::ManaAbilityProgram)?;
            if let Some(scope) = vizier_content_magic::land_mana_scope(program) {
                production.dependent.push(Dependency {
                    from: (land.controller, scope),
                    choices: ManaKinds::from_kinds(
                        activation
                            .mana_kind_choices
                            .iter()
                            .copied()
                            .map(crate::cardpack::map_mana_kind),
                    ),
                    replacements,
                });
            } else {
                let direct = direct_kinds(query, land, ability, activation, program, verification)?;
                production
                    .direct
                    .include(if direct.is_empty() || replacements.is_empty() {
                        direct
                    } else {
                        replacements
                    });
            }
        }
    }
    Ok(production)
}

fn replacement_kinds(query: RulesQuery<'_>, land: &Land) -> Result<ManaKinds, EngineFault> {
    let current = query
        .current_characteristics_shared(land.object)
        .map_err(|_| EngineFault::Characteristics)?;
    let static_kinds = query.land_tap_mana_replacements(land.object)?.kinds;
    let runtime_kinds = query.effects().filter_map(|(_, effect)| {
        let (kind, amount) = crate::game::mana_activation_triggers::land_mana_production_modifier(
            query,
            &current,
            land.controller,
            effect,
        )?;
        // Extra units granted by a different source do not constitute types
        // this permanent's own mana abilities could produce.
        (amount == -1).then_some(kind)
    });
    Ok(ManaKinds::from_kinds(
        static_kinds.into_iter().chain(runtime_kinds),
    ))
}

fn direct_kinds(
    query: RulesQuery<'_>,
    land: &Land,
    ability: &AbilityDefinition,
    activation: &ActivationDefinition,
    program: &vizier_rules::Program,
    verification: vizier_rules::VerificationReport,
) -> Result<ManaKinds, EngineFault> {
    let mut result = ManaKinds::default();
    let kinds = &activation.mana_kind_choices;
    let fixed = kinds.is_empty().then_some(None);
    let offered = kinds.iter().copied().map(crate::cardpack::map_mana_kind);
    let offered = match &activation.mana_colors_among {
        Some(predicate) => {
            crate::game::mana_colors_among::narrow(query, land.object, predicate, offered.collect())
        }
        None => offered.collect(),
    };
    let alternatives = offered.into_iter().map(Some);
    for mana_kind in fixed.into_iter().chain(alternatives) {
        let sample = ManaAbilityActivation {
            source: land.object,
            ability_ordinal: 0,
            mana_kind: mana_kind.map(Into::into),
            counters_removed: None,
            sacrifice: None,
        };
        let mut inputs = if let Some((_, variable)) =
            ability.activation_time_source_counter_payment()
        {
            let choices = crate::state::StackChoices {
                // The ability may be evaluated even when this cost cannot be paid.
                variables: [(crate::state::VariableId(u32::from(variable)), 1_i64.into())].into(),
                ..Default::default()
            };
            let Some(inputs) = crate::game::resolve::spell_program_inputs_for_source(
                program,
                ability,
                &choices,
                land.controller,
                &crate::state::ObjectReference::Live(land.object),
            ) else {
                continue;
            };
            inputs
        } else {
            let Some(inputs) = mana_program_inputs(program, land.controller, sample, kinds, None)
            else {
                continue;
            };
            inputs
        };
        if program
            .parameters
            .last()
            .is_some_and(|parameter| parameter.value_type == ValueType::Ability)
        {
            inputs.push(RuntimeValue::Ability(ability.id));
        }
        let effects =
            match evaluate_verified(&query, query.pack.ruleset(), program, verification, inputs) {
                Ok(effects) => effects,
                Err(
                    super::EvaluationError::ExplicitFailure(_)
                    | super::EvaluationError::UnavailableSelectorQuery(_)
                    | super::EvaluationError::UnavailableStateQuery(_),
                ) => continue,
                Err(_) => return Err(EngineFault::ProgramEvaluation),
            };
        result.include(ManaKinds::from_kinds(effects.into_iter().filter_map(
            |effect| match effect {
                ProgramEffect::CoreAction(CoreActionEffect::AddResource {
                    kind, amount, ..
                }) if amount > 0 => Some(kind),
                _ => None,
            },
        )));
    }
    Ok(result)
}
