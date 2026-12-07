//! Compose mode-local typed spell programs using the production mode model.

use oracle_ir_grammar::model::ir;

use crate::ability_spec::{EntwineCostSpec, modal_spell_effects};
use crate::compiler_modal::one_or_both::{assemble, mode_from_spell};
use crate::{AbilityAst, EffectPrimitive, EffectSpec, ModeSpec};

use super::{Lowered, Source, spell_program};

#[path = "compiler_oracle_grammar_modal_destruction.rs"]
mod destruction;
#[path = "compiler_oracle_grammar_modal_operations.rs"]
mod operations;
#[path = "compiler_oracle_grammar_modal_union.rs"]
mod union;

pub(super) fn non_spell(ability: &ir::Ability, source: Source<'_>) -> Option<Lowered> {
    let (ability, reminder) = match ability {
        ir::Ability::WithPresentation {
            ability, reminder, ..
        } => (ability.as_ref(), *reminder),
        ability => (ability, false),
    };
    match ability {
        ir::Ability::Activated {
            origin: ir::ActivationOrigin::Ordinary,
            cost,
            limits,
            announcement,
            body,
        } => {
            let modes = announcement.modes.as_ref()?;
            let (activation, additional) = super::activation::fixed_cost(cost, limits)?;
            if additional.is_none()
                && simple_announced_choice(announcement, modes, body)
                && let Some((destroy, replace)) = destruction::target_pair(&modes.options)
            {
                return Some(crate::compiler_destruction_replacement::activated(
                    activation,
                    destroy,
                    replace,
                    crate::EffectDuration::UntilEndOfTurn,
                ));
            }
            let (spell, syntax, mechanic) = spell(announcement, modes, body, reminder, source)?;
            crate::compiler_modal::activated_modal(
                activation,
                additional.into_iter().collect(),
                spell,
                syntax,
                mechanic,
            )
        }
        ir::Ability::Spree { modes } => spree(modes, reminder, source),
        _ => None,
    }
}

fn spree(modes: &[ir::SpreeMode], reminder: bool, source: Source<'_>) -> Option<Lowered> {
    let maximum = u16::try_from(modes.len())
        .ok()
        .filter(|count| *count >= 2)?;
    let mut costs = Vec::with_capacity(modes.len());
    let mut instructions = Vec::with_capacity(modes.len());
    for mode in modes {
        let ir::Ability::Spell { announcement, body } = mode.ability.as_ref() else {
            return None;
        };
        if announcement.modes.is_some() {
            return None;
        }
        let mana = super::super::casting::parsed_mana_cost(&mode.cost)?;
        if mana.symbols.is_empty() || mana.symbols.contains(&crate::ManaSymbol::Variable) {
            return None;
        }
        costs.push(mana);
        instructions.push(mode_program(announcement, body, reminder, source)?);
    }
    let (mut ast, _, _) = assemble(1, maximum, instructions, false, false, "modal.spree")?;
    let AbilityAst::SpellEffects(spell) = &mut ast else {
        return None;
    };
    spell.mode_choice.as_mut()?.extension.spree_costs = costs;
    Some((ast, "modal.spree", "modal.spree"))
}

pub(super) fn triggered(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
    host: Option<super::aura::Host>,
    source: Source<'_>,
) -> Option<Lowered> {
    use crate::compiler_triggers::{modal_entry, source_entry_return};
    let modes = announcement.modes.as_ref()?;
    if let Some(lowered) = attached_trigger(event, announcement, modes, body, host, source) {
        return Some(lowered);
    }
    if matches!(
        event,
        ir::EventSpec::Turn {
            point: ir::TurnPoint::CombatBegins,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        }
    ) {
        let (AbilityAst::SpellEffects(spell), _, _) =
            spell(announcement, modes, body, reminder, source)?
        else {
            return None;
        };
        return crate::compiler_triggers::step_modal_from_spell(
            crate::TriggerStep::BeginningOfCombat,
            crate::TriggerControllerScope::SourceController,
            spell,
        );
    }
    let attack = |event: &ir::EventSpec| {
        matches!(
            event,
            ir::EventSpec::Object {
                event: ir::ObjectEvent::Attacks,
                objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            }
        )
    };
    if let ir::EventSpec::AnyOf(events) = event
        && matches!(events.as_slice(), [first, second]
            if (super::is_source_entry(first) && attack(second)) || (attack(first) && super::is_source_entry(second)))
    {
        let (AbilityAst::SpellEffects(spell), _, _) =
            spell(announcement, modes, body, reminder, source)?
        else {
            return None;
        };
        return source_entry_return::entry_attack_modes(spell);
    }
    if !super::is_source_entry(event) {
        return None;
    }
    let (intro, header) = source.clause?.lines().next()?.split_once(' ')?;
    (intro == "When").then_some(())?;
    let (subject, _) = header.split_once(" enters, choose ")?;
    let (AbilityAst::SpellEffects(spell), _, _) =
        spell(announcement, modes, body, reminder, source)?
    else {
        return None;
    };
    modal_entry::from_spell(source.name, subject, spell)
}

fn attached_trigger(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    modes: &ir::ModeSelection,
    body: &ir::Program,
    host: Option<super::aura::Host>,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{Expr::Constant, ObjectRef, Operation, PlayerRef::AbilityController, PlayerSet};
    let host = host?;
    let [first, second] = modes.options.as_slice() else {
        return None;
    };
    if host.player() || !simple_announced_choice(announcement, modes, body) {
        return None;
    }
    if matches!(
        event,
        ir::EventSpec::Turn {
            point: ir::TurnPoint::UpkeepBegins,
            players: PlayerSet::One(AbilityController),
        }
    ) && super::unannounced(&first.announcement)
        && super::unannounced(&second.announcement)
        && matches!(super::single_operation(&first.body)?, Operation::Destroy {
            objects: ir::ObjectSet::One(ObjectRef::AttachedTo(holder)), regeneration: true,
        } if matches!(holder.as_ref(), ObjectRef::Source))
        && let Operation::GainLife {
            players: PlayerSet::One(AbilityController),
            amount: Constant(amount),
        } = super::single_operation(&second.body)?
        && *amount > 0
    {
        return Some(
            crate::compiler_triggers::attached_triggers::upkeep_destroy_attachment_or_gain(
                crate::NumberExpr::Constant(*amount),
            ),
        );
    }
    if !matches!(event, ir::EventSpec::Object {
        event: ir::ObjectEvent::BecomesTapped,
        objects: ir::ObjectFilter::SameObject(ObjectRef::AttachedTo(holder)),
    } if matches!(holder.as_ref(), ObjectRef::Source))
        || !host.artifact()
    {
        return None;
    }
    let damage_target = super::single_announced_target(&first.announcement)?;
    let (recipients, Constant(damage)) =
        super::damage::from_source(super::single_operation(&first.body)?)?
    else {
        return None;
    };
    if *damage <= 0
        || super::damage::target(damage_target, recipients)?
            != crate::TargetSpecPredicate::PlayerOrPlaneswalker
    {
        return None;
    }
    let Operation::GainLife {
        players,
        amount: Constant(life),
    } = super::single_operation(&second.body)?
    else {
        return None;
    };
    if *life <= 0
        || !spell_program::first_player(players)
        || !spell_program::plain_player(super::single_announced_target(&second.announcement)?)
    {
        return None;
    }
    let programs = vec![
        mode_program(&first.announcement, &first.body, false, source)?,
        mode_program(&second.announcement, &second.body, false, source)?,
    ];
    Some(crate::compiler_triggers::attached_tap_modal(
        crate::PermanentType::Artifact,
        programs,
    ))
}

fn simple_announced_choice(
    announcement: &ir::Announcement,
    modes: &ir::ModeSelection,
    body: &ir::Program,
) -> bool {
    use ir::{Expr::Constant, ModeChooser, ModeMechanism, ModePicking};
    announcement.targets.is_empty()
        && body.instructions.is_empty()
        && modes.budget.is_none()
        && matches!(
            modes.count,
            ir::ModeCount {
                minimum: Constant(1),
                maximum: Constant(1)
            }
        )
        && matches!(
            modes.mechanism,
            ModeMechanism::Announced {
                chooser: ModeChooser::Controller,
                method: ModePicking::PlayerChoice
            }
        )
        && modes.rules.acceptance == ir::ModeAcceptance::Required
        && matches!(modes.rules.availability, ir::ModeAvailability::Any)
        && modes.rules.targets == ir::ModeTargetPolicy::MayShare
        && modes.rules.repetition == ir::ModeRepetition::OnceEach
        && modes.rules.surcharge.is_none()
        && modes.options.iter().all(|mode| {
            mode.weight == 1 && mode.requires.is_none() && mode.announcement.modes.is_none()
        })
}

pub(super) fn spell(
    announcement: &ir::Announcement,
    selection: &ir::ModeSelection,
    body: &ir::Program,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{Expr::Constant, ModeAvailability, ModeChooser, ModeMechanism, ModePicking};

    if !announcement.targets.is_empty()
        || !body.instructions.is_empty()
        || selection.budget.is_some()
        || !matches!(selection.rules.availability, ModeAvailability::Any)
        || selection.rules.acceptance != ir::ModeAcceptance::Required
        || selection.rules.targets != ir::ModeTargetPolicy::MayShare
    {
        return None;
    }
    let (minimum, maximum, commander) = match &selection.count {
        ir::ModeCount {
            minimum: Constant(minimum),
            maximum: Constant(maximum),
        } => (
            u16::try_from(*minimum).ok()?,
            u16::try_from(*maximum).ok()?,
            false,
        ),
        count if operations::commander_both(count) => (1, 2, true),
        _ => return None,
    };
    let repeated = selection.rules.repetition == ir::ModeRepetition::MayRepeat;
    let option_count = u16::try_from(selection.options.len()).ok()?;
    let simple_choice =
        minimum == 1 && maximum == 1 && !repeated && selection.rules.surcharge.is_none();
    if matches!(selection.mechanism, ModeMechanism::Implied) && simple_choice {
        return union::implied(&selection.options);
    }
    if !matches!(
        selection.mechanism,
        ModeMechanism::Announced {
            chooser: ModeChooser::Controller,
            method: ModePicking::PlayerChoice
        }
    ) {
        return None;
    }
    if simple_choice && let Some(blast) = union::counter_or_destroy(&selection.options) {
        return Some(blast);
    }
    if option_count < 2 || (!repeated && maximum > option_count) {
        return None;
    }
    if commander && (option_count != 2 || repeated || selection.rules.surcharge.is_some()) {
        return None;
    }
    let header = source.clause.and_then(|clause| clause.lines().next());
    let surcharge = if let Some(cost) = &selection.rules.surcharge {
        if repeated || minimum != 1 || maximum != option_count {
            return None;
        }
        Some(escalate_cost(cost)?)
    } else {
        None
    };
    let syntax = match (minimum, maximum, repeated) {
        (1, 2, false) if commander => "modal.commander_both",
        (1, _, false) if surcharge.is_some() => "modal.escalate",
        (0, 1, false) if surcharge.is_none() => "modal.choose_up_to_one",
        (1, 1, false) => "modal.choose_one",
        (1, 2, false) if option_count == 2 && header != Some("Choose one or more —") => {
            "modal.choose_one_or_both"
        }
        (1, max, false) if max == option_count => "modal.choose_one_or_more",
        (2, 2, false) => "modal.choose_two",
        (3, 3, false) => "modal.choose_three",
        (3, 3, true) => "modal.choose_three_repeated",
        _ => return None,
    };

    let modes = selection
        .options
        .iter()
        .map(|mode| {
            if mode.weight != 1 || mode.requires.is_some() || mode.announcement.modes.is_some() {
                return None;
            }
            // Each mode owns its own target namespace. Its ordinary spell lowerer
            // checks both declarations and the references in the mode program.
            mode_program(&mode.announcement, &mode.body, reminder, source)
        })
        .collect::<Option<Vec<_>>>()?;
    if syntax == "modal.choose_one" && life_or_prevention(&modes) {
        let first = modes.first()?;
        let (targets, effects) = (first.targets.clone(), first.effects.clone());
        return Some((
            modal_spell_effects(targets, modes, effects),
            "modal.life_gain_or_prevent_damage",
            "life.change_or_damage.prevention",
        ));
    }
    let (mut ast, syntax, mechanic) =
        assemble(minimum, maximum, modes, repeated, commander, syntax)?;
    if let Some(cost) = surcharge {
        let AbilityAst::SpellEffects(spell) = &mut ast else {
            return None;
        };
        spell.mode_choice.as_mut()?.extension.escalate = Some(cost);
    }
    Some((ast, syntax, mechanic))
}

fn escalate_cost(cost: &ir::Cost) -> Option<EntwineCostSpec> {
    use crate::{AdditionalCostExtension, AdditionalCostSpec, ManaCostExpr, ManaSymbol};
    use ir::{CostPart, Expr::Constant, ObjectFilter};
    if let Some(mana_cost) = super::super::casting::parsed_mana_cost(cost) {
        return (!mana_cost.symbols.contains(&ManaSymbol::Variable)).then_some(EntwineCostSpec {
            mana_cost,
            additional_costs: Vec::new(),
        });
    }
    let payment = match cost.parts.as_slice() {
        [
            CostPart::Discard {
                count: Constant(1),
                filter: ObjectFilter::Any,
                random: false,
            },
        ] => AdditionalCostSpec::Extension(AdditionalCostExtension::DiscardChosenCard),
        [
            CostPart::ChangeTapState {
                selections,
                tapped: true,
                symbol: false,
            },
        ] => AdditionalCostSpec::Exhaust(super::activation_costs::tap_payment(selections)?),
        _ => return None,
    };
    Some(EntwineCostSpec {
        mana_cost: ManaCostExpr {
            symbols: Vec::new(),
        },
        additional_costs: vec![payment],
    })
}

fn mode_program(
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
    source: Source<'_>,
) -> Option<ModeSpec> {
    if let Some(target) = super::single_target(announcement)
        && super::target_domain(target, &ir::ObjectKind::Card, ir::EventZone::Graveyard)
    {
        use ir::{Instruction::Effect, MovementDestination, ObjectFilter, Operation};
        // These moves have standalone resolution and rendering owners. Mode
        // programs need the same operand and sequencing support before admission.
        match body.instructions.as_slice() {
            [
                Effect {
                    operation:
                        Operation::Move {
                            destination: MovementDestination::OwnersHand(_),
                            ..
                        },
                    ..
                },
            ] if matches!(
                super::target_move::controller_graveyard_filter(target),
                Some(ObjectFilter::AnyOf(types)) if !super::conditions::is_permanent_card_union(types)
            ) =>
            {
                return None;
            }
            [
                Effect {
                    operation:
                        Operation::Move {
                            destination: MovementDestination::Exile { .. },
                            ..
                        },
                    ..
                },
                Effect {
                    operation: Operation::Draw { .. },
                    ..
                },
            ] if matches!(target.filter, ObjectFilter::Any) => return None,
            _ => {}
        }
    }
    spell_program::lower(announcement, body, reminder, source)
        .and_then(|(ast, _, _)| mode_from_spell(ast))
        .filter(|mode| {
            // The ordinary fight planner owns source-attributed damage and its
            // interception decision. The modal evaluator has no equivalent.
            !mode
                .effects
                .iter()
                .any(|effect| matches!(effect, EffectSpec::Fight { .. }))
        })
        .or_else(|| super::prevention::creature_shield_mode(announcement, body))
        .or_else(|| operations::mode(announcement, body, source))
}

fn life_or_prevention(modes: &[ModeSpec]) -> bool {
    let [first, second] = modes else {
        return false;
    };
    let fixed_shield = |mode: &ModeSpec| {
        matches!(
            mode.effects.as_slice(),
            [EffectSpec::Primitive(EffectPrimitive::PreventDamage {
                amount: crate::DamagePreventionAmount::Next(_),
                subject: crate::DamagePreventionSubject::Recipient(crate::EffectRecipient::Target),
                source: crate::DamageSourceSpec::Any,
                kind: crate::PreventedDamageKind::Any,
                rider: crate::DamagePreventionRider::None,
            })]
        )
    };
    let life_gain = |mode: &ModeSpec| {
        matches!(
            mode.effects.as_slice(),
            [EffectSpec::Primitive(EffectPrimitive::LifeGain { .. })]
        )
    };
    (life_gain(first) && fixed_shield(second)) || (fixed_shield(first) && life_gain(second))
}
