//! The land sacrifice some static abilities charge for declaring an attacker.
//!
//! Rule 508.1c pays these costs as attackers are declared: a declaration that
//! cannot pay is illegal, and one that can pay only one way needs no decision.
//! Anything else suspends the declaration for the attacking player to choose
//! the lands, then commits the declaration and the sacrifice together. Mana
//! an attack costs is asked for after the lands, by
//! [`super::combat_declaration_payment`].

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::PermanentType;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{CombatCharge, CombatCostUnit, CombatTax};

use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ObjectGroupChoiceKind,
};
use crate::state::{DefenderRef, ZoneKind};

/// The declaration a suspended payment belongs to. The engine keeps the
/// originating command, so the pending attack needs no second copy.
struct SuspendedAttackDeclaration {
    attackers: Vec<ObjectId>,
    defender: PlayerId,
    bands: Vec<super::AttackBand>,
    attacker_defenders: Vec<super::AttackerDefender>,
}

fn suspended_declaration(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
) -> Option<SuspendedAttackDeclaration> {
    let MagicCommand::DeclareAttackers {
        attackers,
        defender,
        bands,
        attacker_defenders,
    } = &engine
        .idempotency
        .get(&(in_flight.meta.actor, in_flight.meta.command_id))?
        .command
    else {
        return None;
    };
    Some(SuspendedAttackDeclaration {
        attackers: attackers.clone(),
        defender: *defender,
        bands: bands.clone(),
        attacker_defenders: attacker_defenders.clone(),
    })
}

pub(super) fn is_pending(engine: &MagicEngine, in_flight: &InFlightAction) -> bool {
    in_flight.subject == InFlightSubject::TurnBoundary
        && matches!(
            in_flight.stage,
            InFlightStage::ObjectGroupChoice {
                kind: ObjectGroupChoiceKind::SacrificePermanents,
                ..
            }
        )
        && suspended_declaration(engine, in_flight).is_some()
}

struct PaymentSpec {
    required: u32,
    charge: CombatCharge,
    requirements: Vec<crate::state::AttackLandSacrificeRequirement>,
    candidates: Vec<ObjectId>,
}

/// What each attacker of a declaration attacks: its stated defender, or the
/// defending player of the declaration.
pub(super) fn targets(
    attackers: &[ObjectId],
    defender: PlayerId,
    stated: &[super::AttackerDefender],
) -> BTreeMap<ObjectId, DefenderRef> {
    let mut targets = stated
        .iter()
        .map(|choice| (choice.attacker, choice.defender.clone()))
        .collect::<BTreeMap<_, _>>();
    for attacker in attackers {
        targets
            .entry(*attacker)
            .or_insert(DefenderRef::Player(defender));
    }
    targets
}

/// What attacking `target` adds to this attacker's cost.
pub(super) fn target_cost(
    engine: &MagicEngine,
    attacker: ObjectId,
    target: &DefenderRef,
) -> Result<CombatCharge, EngineFault> {
    let Some(defending) = engine.controller(attacker).and_then(|controller| {
        super::attack_defenders::defending_player(engine, controller, target)
    }) else {
        return Ok(CombatCharge::default());
    };
    // A creature that attacks a battle attacks neither its protector nor a
    // planeswalker of that player (rule 508.1b).
    if matches!(target, DefenderRef::Battle(_)) {
        return Ok(CombatCharge::default());
    }
    defender_charge(
        engine,
        attacker,
        defending,
        matches!(target, DefenderRef::Planeswalker(_)),
    )
}

/// The taxes of resolved effects on every attack of this creature.
fn any_attack_tax(engine: &MagicEngine, attacker: ObjectId) -> Option<CombatCharge> {
    super::live_rules::tax(engine, attacker, |kind, _| kind == CombatTax::Attack)
}

/// The taxes of resolved effects on an attack of `defending`, or of one of
/// that player's planeswalkers.
fn defender_tax(
    engine: &MagicEngine,
    attacker: ObjectId,
    defending: PlayerId,
    planeswalker: bool,
) -> CombatCharge {
    super::live_rules::tax(engine, attacker, move |kind, controller| {
        controller == Some(defending)
            && match kind {
                CombatTax::AttackControllerOrPlaneswalkers => true,
                CombatTax::AttackController => !planeswalker,
                CombatTax::Attack | CombatTax::Block => false,
            }
    })
    .unwrap_or_default()
}

fn defender_charge(
    engine: &MagicEngine,
    attacker: ObjectId,
    defending: PlayerId,
    planeswalker: bool,
) -> Result<CombatCharge, EngineFault> {
    crate::state::attack_defender_mana_cost(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        attacker,
        defending,
        planeswalker,
    )
    .map(|printed| {
        CombatCharge::of(CombatCostUnit::GenericMana, printed).and(defender_tax(
            engine,
            attacker,
            defending,
            planeswalker,
        ))
    })
    .map_err(|_| EngineFault::Characteristics)
}

/// Whether one of `defenders` charges this attacker, for itself or for its
/// planeswalkers. It reads no target.
fn any_defender_charges(
    engine: &MagicEngine,
    attacker: ObjectId,
    defenders: &[PlayerId],
) -> Result<bool, EngineFault> {
    for &defender in defenders {
        for planeswalker in [false, true] {
            if !defender_charge(engine, attacker, defender, planeswalker)?.is_nothing() {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// The lands `player` owes for this declaration and the lands they may pay
/// with. Nothing is owed when no attacker carries a cost.
fn payment_spec(
    engine: &MagicEngine,
    player: PlayerId,
    attackers: &[ObjectId],
    targets: &BTreeMap<ObjectId, DefenderRef>,
) -> Result<Option<PaymentSpec>, EngineFault> {
    let requirements = attackers.iter().try_fold(Vec::new(), |mut all, attacker| {
        all.extend(
            crate::state::attack_land_sacrifice_requirements(
                &engine.state,
                engine.pack.catalog(),
                &engine.characteristic_rules,
                *attacker,
            )
            .map_err(|_| EngineFault::Characteristics)?,
        );
        Ok::<_, EngineFault>(all)
    })?;
    let required = requirements.iter().try_fold(0_u32, |total, requirement| {
        total
            .checked_add(u32::from(requirement.count))
            .ok_or(EngineFault::ProgramEvaluation)
    })?;
    let charge = attackers
        .iter()
        .try_fold(CombatCharge::default(), |cost, attacker| {
            let printed = crate::state::attack_controller_mana_cost(
                &engine.state,
                engine.pack.catalog(),
                &engine.characteristic_rules,
                *attacker,
            )
            .map_err(|_| EngineFault::Characteristics)?;
            let defender = targets
                .get(attacker)
                .map(|target| target_cost(engine, *attacker, target))
                .transpose()?
                .unwrap_or_default();
            Ok::<_, EngineFault>(
                cost.and(CombatCharge::of(CombatCostUnit::GenericMana, printed))
                    .and(defender)
                    .and(any_attack_tax(engine, *attacker).unwrap_or_default()),
            )
        })?;
    if required == 0 && charge.is_nothing() {
        return Ok(None);
    }
    let candidates = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| engine.controller(*object) == Some(player))
        .filter(|object| {
            engine
                .object_has_permanent_type(*object, PermanentType::Land)
                .unwrap_or(false)
        })
        .filter(|object| {
            requirements
                .iter()
                .any(|requirement| matches_requirement(engine, *object, *requirement))
        })
        .collect();
    Ok(Some(PaymentSpec {
        required,
        charge,
        requirements,
        candidates,
    }))
}

/// Whether no attack that `object` may make is free. Then no requirement
/// makes it attack (rule 508.1d).
pub(super) fn attacker_has_cost(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<bool, EngineFault> {
    if every_attack_has_cost(engine, object)? {
        return Ok(true);
    }
    let Some(player) = engine.controller(object) else {
        return Ok(false);
    };
    // Finding the targets reads the battlefield, so a creature that no
    // defender charges stops here.
    let defenders = engine.legal_defenders(player);
    if !any_defender_charges(engine, object, &defenders)? {
        return Ok(false);
    }
    let mut charged = false;
    for defender in defenders {
        for target in super::attack_defenders::choices(engine, player, defender) {
            if !engine.can_attack_target(object, player, &target) {
                continue;
            }
            if target_cost(engine, object, &target)?.is_nothing() {
                return Ok(false);
            }
            charged = true;
        }
    }
    Ok(charged)
}

/// Whether this attacker carries a cost for each attack it makes.
fn every_attack_has_cost(engine: &MagicEngine, object: ObjectId) -> Result<bool, EngineFault> {
    let state = &engine.state;
    let catalog = engine.pack.catalog();
    let rules = &engine.characteristic_rules;
    let mana = crate::state::attack_controller_mana_cost(state, catalog, rules, object)
        .map_err(|_| EngineFault::Characteristics)?;
    if mana != 0 || any_attack_tax(engine, object).is_some() {
        return Ok(true);
    }
    let lands = crate::state::attack_land_sacrifice_requirements(state, catalog, rules, object)
        .map_err(|_| EngineFault::Characteristics)?;
    Ok(lands.iter().any(|cost| cost.count != 0))
}

/// Whether some attack that `player` may declare with `object` costs mana.
pub(super) fn attack_may_cost_mana(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
) -> bool {
    generic_cost(engine, player, &[object], &BTreeMap::new()).is_some_and(|cost| cost > 0)
        || any_defender_charges(engine, object, &engine.legal_defenders(player))
            .is_ok_and(|charged| charged)
}

/// The generic mana declaring `attackers` costs `player`.
pub(super) fn generic_cost(
    engine: &MagicEngine,
    player: PlayerId,
    attackers: &[ObjectId],
    targets: &BTreeMap<ObjectId, DefenderRef>,
) -> Option<u32> {
    payment_spec(engine, player, attackers, targets)
        .ok()
        .map(|spec| spec.map_or(0, |spec| spec.charge.generic))
}

/// The lands a declaration sacrifices with no choice to make: none, or
/// every candidate when exactly that many are owed.
fn forced_lands(spec: &PaymentSpec) -> Option<Vec<ObjectId>> {
    let required = usize::try_from(spec.required).ok()?;
    if required == 0 {
        Some(Vec::new())
    } else if spec.candidates.len() == required {
        Some(spec.candidates.clone())
    } else {
        None
    }
}

/// Recompute the unpaid land group from its retained declaration. Checkpoint
/// validation and recipient export use the same production cost owner.
pub(super) fn current_choice(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    if !is_pending(engine, cursor)
        || cursor.meta.player != cursor.decision_player
        || cursor.evaluation.is_some()
        || !cursor.object_group_selections.is_empty()
    {
        return None;
    }
    let SuspendedAttackDeclaration {
        attackers,
        defender,
        attacker_defenders,
        ..
    } = suspended_declaration(engine, cursor)?;
    let spec = payment_spec(
        engine,
        cursor.decision_player,
        &attackers,
        &targets(&attackers, defender, &attacker_defenders),
    )
    .ok()
    .flatten()?;
    if forced_lands(&spec).is_some()
        || usize::try_from(spec.required).ok()? > spec.candidates.len()
        || !requirements_assignable(engine, &spec.requirements, &spec.candidates)
    {
        return None;
    }
    Some((
        cursor.decision_player,
        ObjectGroupChoiceSpec {
            source: None,
            kind: ObjectGroupChoiceKind::SacrificePermanents,
            minimum: spec.required,
            maximum: spec.required,
            ordered: false,
            candidates: spec.candidates,
        },
    ))
}

/// Commits the declaration with `lands` sacrificed, first asking for its
/// mana when it costs any. `cursor` is the land choice just answered; with
/// none, `bands` completes the declaration being submitted now.
fn commit_or_ask_for_mana(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    declared: (&[ObjectId], PlayerId, &super::attack_defenders::AttackPlan),
    bands: &[super::AttackBand],
    spec: &PaymentSpec,
    lands: Vec<ObjectId>,
    cursor: Option<InFlightAction>,
) -> MagicOutcome {
    let (attackers, defender, band_ids) = declared;
    let generic = spec.charge.generic;
    if generic == 0 || super::combat_declaration_payment::is_free(engine, meta.player, generic) {
        let payment = match super::combat_declaration_payment::with_life(
            engine,
            meta.player,
            spec.charge.life,
            None,
        ) {
            Ok(payment) => payment,
            Err(rejection) => return rejected(rejection),
        };
        return engine
            .commit_declared_attackers(meta, attackers, defender, band_ids, lands, payment);
    }
    let command = cursor.is_none().then(|| MagicCommand::DeclareAttackers {
        attacker_defenders: band_ids
            .defenders
            .iter()
            .map(|(attacker, defender)| super::AttackerDefender {
                attacker: *attacker,
                defender: defender.clone(),
            })
            .collect(),
        attackers: attackers.to_vec(),
        defender,
        bands: bands.to_vec(),
    });
    super::combat_declaration_payment::suspend(engine, meta, cursor, command)
}

/// Commits a declaration its payment paid for, sacrificing `lands` when
/// they were chosen and the lands owed with no choice otherwise.
pub(super) fn commit_paid(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    attackers: &[ObjectId],
    defender: PlayerId,
    declarations: (&[super::AttackBand], &[super::AttackerDefender]),
    lands: Option<Vec<ObjectId>>,
    payment: super::combat_declaration_payment::DeclarationPayment,
) -> MagicOutcome {
    let (bands, attacker_defenders) = declarations;
    let Ok(band_ids) = super::attack_defenders::plan(
        engine,
        meta.player,
        attackers,
        defender,
        attacker_defenders,
        bands,
    ) else {
        return rejected(CommandRejection::IllegalAttacker);
    };
    let spec = match payment_spec(engine, meta.player, attackers, &band_ids.defenders) {
        Ok(Some(spec)) => spec,
        Ok(None) => return faulted(EngineFault::InvalidInFlightCursor),
        Err(error) => return faulted(error),
    };
    let Some(lands) = lands.or_else(|| forced_lands(&spec)) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let payment = match super::combat_declaration_payment::with_life(
        engine,
        meta.player,
        spec.charge.life,
        Some(payment),
    ) {
        Ok(payment) => payment,
        Err(rejection) => return rejected(rejection),
    };
    engine.commit_declared_attackers(meta, attackers, defender, &band_ids, lands, payment)
}

fn matches_requirement(
    engine: &MagicEngine,
    object: ObjectId,
    requirement: crate::state::AttackLandSacrificeRequirement,
) -> bool {
    requirement.basic_land_type.is_none_or(|land_type| {
        engine
            .pack
            .catalog()
            .registries
            .subtypes
            .id_for(land_type.oracle_name())
            .is_some_and(|subtype| {
                engine
                    .current_characteristics(object)
                    .is_ok_and(|current| current.type_line.subtypes.contains(&subtype))
            })
    })
}

fn payment_is_satisfied(engine: &MagicEngine, spec: &PaymentSpec, objects: &[ObjectId]) -> bool {
    let Ok(required) = usize::try_from(spec.required) else {
        return false;
    };
    if objects.len() != required
        || objects.iter().copied().collect::<BTreeSet<_>>().len() != objects.len()
        || objects
            .iter()
            .any(|object| !spec.candidates.contains(object))
    {
        return false;
    }
    requirements_assignable(engine, &spec.requirements, objects)
}

fn requirements_assignable(
    engine: &MagicEngine,
    requirements: &[crate::state::AttackLandSacrificeRequirement],
    objects: &[ObjectId],
) -> bool {
    let mut units = Vec::new();
    for requirement in requirements {
        units.extend(std::iter::repeat_n(
            *requirement,
            usize::from(requirement.count),
        ));
    }
    let mut assigned = vec![None; objects.len()];
    units.into_iter().all(|requirement| {
        let mut seen = vec![false; objects.len()];
        assign_requirement(engine, requirement, objects, &mut assigned, &mut seen)
    })
}

fn assign_requirement(
    engine: &MagicEngine,
    requirement: crate::state::AttackLandSacrificeRequirement,
    objects: &[ObjectId],
    assigned: &mut [Option<crate::state::AttackLandSacrificeRequirement>],
    seen: &mut [bool],
) -> bool {
    for (index, object) in objects.iter().copied().enumerate() {
        if seen[index] || !matches_requirement(engine, object, requirement) {
            continue;
        }
        seen[index] = true;
        let previous = assigned[index];
        if previous
            .is_none_or(|previous| assign_requirement(engine, previous, objects, assigned, seen))
        {
            assigned[index] = Some(requirement);
            return true;
        }
    }
    false
}
pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    attackers: &[ObjectId],
    defender: PlayerId,
    bands: &[super::AttackBand],
    band_ids: &super::attack_defenders::AttackPlan,
) -> Option<MagicOutcome> {
    let spec = match payment_spec(engine, meta.player, attackers, &band_ids.defenders) {
        Ok(Some(spec)) => spec,
        Ok(None) => return None,
        Err(error) => return Some(faulted(error)),
    };
    let Ok(required) = usize::try_from(spec.required) else {
        return Some(faulted(EngineFault::ProgramEvaluation));
    };
    if !super::life_paid_mana::can_pay_life(&*engine, meta.player, spec.charge.life.into())
        || spec.candidates.len() < required
        || !requirements_assignable(engine, &spec.requirements, &spec.candidates)
    {
        return Some(rejected(CommandRejection::IllegalAttacker));
    }
    if let Some(lands) = forced_lands(&spec) {
        return Some(commit_or_ask_for_mana(
            engine,
            meta,
            (attackers, defender, band_ids),
            bands,
            &spec,
            lands,
            None,
        ));
    }
    let choice = ObjectGroupChoiceSpec {
        source: None,
        kind: ObjectGroupChoiceKind::SacrificePermanents,
        minimum: spec.required,
        maximum: spec.required,
        ordered: false,
        candidates: spec.candidates,
    };
    let in_flight = match InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        meta.player,
        InFlightSubject::TurnBoundary,
        choice,
    ) {
        Ok(value) => value,
        Err(error) => return Some(faulted(error)),
    };
    let mut in_flight = in_flight;
    if let Some(previous) = &engine.in_flight {
        in_flight
            .object_group_selections
            .clone_from(&previous.object_group_selections);
        in_flight.refresh_hash();
    }
    engine.in_flight = Some(in_flight);
    Some(MagicOutcome::SuspendedObjectGroup(
        engine
            .pending_object_group_decision()
            .expect("stored combat attack payment projects"),
    ))
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseObjectGroup {
        decision_id,
        decision_revision,
        ref objects,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let key = engine.resume_key(meta, &command);
    let Some(stored) = engine.idempotency.get(&key).cloned() else {
        return rejected(CommandRejection::NoPendingCommand);
    };
    if stored.has_resume(meta, &command) {
        return stored.outcome;
    }
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(in_flight) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let Some(SuspendedAttackDeclaration {
        attackers,
        defender,
        bands,
        attacker_defenders,
    }) = suspended_declaration(engine, in_flight)
    else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let in_flight = engine.in_flight.as_ref().expect("pending decision");
    if !in_flight.matches_resume_meta(meta)
        || in_flight.decision_player != meta.player
        || in_flight.decision != decision_id
        || in_flight.decision_revision != decision_revision
        || in_flight.validate_fence_in(engine).is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let Ok(Some(expected)) = payment_spec(
        engine,
        meta.player,
        &attackers,
        &targets(&attackers, defender, &attacker_defenders),
    ) else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let in_flight = engine.in_flight.as_ref().expect("pending decision");
    let stage_matches = matches!(
        &in_flight.stage,
        InFlightStage::ObjectGroupChoice {
            source,
            kind,
            minimum,
            maximum,
            ordered,
            candidates,
        } if source.is_none()
            && *kind == ObjectGroupChoiceKind::SacrificePermanents
            && *minimum == expected.required
            && *maximum == expected.required
            && !*ordered
            && *candidates == expected.candidates
    );
    if !stage_matches
        || usize::try_from(expected.required)
            .map_or(true, |required| expected.candidates.len() < required)
        || !payment_is_satisfied(engine, &expected, objects)
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let mut cursor = engine
        .in_flight
        .take()
        .expect("validated combat attack payment");
    if let Err(error) = cursor.select_object_group(objects.clone()) {
        engine.in_flight = Some(cursor);
        return faulted(error);
    }
    let Ok(band_ids) = super::attack_defenders::plan(
        engine,
        meta.player,
        &attackers,
        defender,
        &attacker_defenders,
        &bands,
    ) else {
        engine.in_flight = Some(cursor);
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let outcome = commit_or_ask_for_mana(
        engine,
        meta,
        (&attackers, defender, &band_ids),
        &bands,
        &expected,
        objects.clone(),
        Some(cursor.clone()),
    );
    if outcome.refused() {
        engine.in_flight = Some(cursor);
    }
    engine.record_resumed_outcome(key, meta, command, outcome)
}
