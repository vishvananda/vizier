//! Replay a single Cantrip selection across consecutive Vizier decisions.
use cantrip_script::parse::{ActionStep, ScriptStep, ScriptVerb};
use vizier_compliance::{ComplianceError, ComplianceErrorKind};
use vizier_core::PlayerId;
use vizier_magic::{MagicCommand, ObjectGroupChoiceKind, state::DecisionValue};

use crate::payment;

use super::{ChoiceCommand, Result, Scenario, choose_object, named_objects, reply};

#[derive(Clone, Copy)]
enum ResolutionCostChoice {
    Single,
    Group,
}

pub(crate) fn resolving_trigger_ability(
    recipient: &vizier_magic::PlayerView,
    subject: Option<vizier_magic::SemanticPendingSubject>,
) -> Option<vizier_content_magic::AbilityDefId> {
    let vizier_magic::SemanticPendingSubject::ResolutionAbility(handle) = subject? else {
        return None;
    };
    let trigger = recipient
        .recipient()
        .graph()
        .stack
        .iter()
        .find(|item| item.object == handle)?
        .references
        .triggered
        .as_ref()?;
    Some(trigger.definition)
}

#[derive(Clone, Copy)]
enum SacrificeOrDamageMode {
    Decline,
    Damage,
    Sacrifice(usize),
}

fn sacrifice_or_damage_mode<'a>(
    recipient: &'a vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    step: &ActionStep,
) -> Option<(
    &'a vizier_magic::VisibleObjectGroupDecision,
    SacrificeOrDamageMode,
)> {
    use vizier_rules::{ActionKind, Operation, SelectorKind};

    let group = recipient.view().object_group.as_ref().filter(|group| {
        group.kind == ObjectGroupChoiceKind::SacrificePermanents && group.cancelable
    })?;
    let pending = recipient
        .recipient()
        .graph()
        .pending_object_group
        .as_ref()?;
    let trigger = resolving_trigger_ability(recipient, Some(pending.subject))?;
    let ability = pack.catalog().ability(trigger)?;
    let program = pack.catalog().program(ability.programs.resolution?)?;
    let [source] = program.parameters.as_slice() else {
        return None;
    };
    let (candidates, sacrifice_types, tail) = match program.operations.as_slice() {
        [Operation::AsObjectSet { out, input }, tail @ ..] if input == source => (out, None, tail),
        [
            Operation::ResolveRegion {
                out: battlefield,
                kind: vizier_rules::RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: mask,
                value: types,
            },
            Operation::Select {
                out,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: filters,
                ..
            },
            tail @ ..,
        ] if filters.as_slice() == [*battlefield, *mask] => (out, Some(*types), tail),
        _ => return None,
    };
    let [
        Operation::ConstInt {
            out: count,
            value: required,
        },
        Operation::ConstInt {
            out: damage,
            value: amount,
        },
        tail @ ..,
    ] = tail
    else {
        return None;
    };
    let inputs_match = match tail {
        [
            Operation::ApplyAction {
                kind: ActionKind::AnyPlayerMaySacrificePermanentsOrTakeDamage,
                inputs,
                ..
            },
            Operation::Return,
        ] => {
            sacrifice_types.is_some()
                && inputs.as_slice() == [*source, *candidates, *count, *damage]
        }
        [
            Operation::ConstBool { out: scope, .. },
            Operation::ConstBool {
                out: consequence, ..
            },
            Operation::ApplyAction {
                kind: ActionKind::BatchOptionalSacrificeOrDamage,
                inputs,
                ..
            },
            Operation::Return,
        ] => inputs.as_slice() == [*source, *candidates, *count, *damage, *scope, *consequence],
        _ => false,
    };
    if !inputs_match || (sacrifice_types.is_none() != (*required == 0)) {
        return None;
    }
    let label = step
        .positional()
        .next()
        .filter(|_| step.arguments.len() == 1)?;
    let mode = if label.eq_ignore_ascii_case("Neither") {
        SacrificeOrDamageMode::Decline
    } else if label.eq_ignore_ascii_case(&format!("Take {amount} damage")) {
        SacrificeOrDamageMode::Damage
    } else if label.eq_ignore_ascii_case("Sacrifice two lands")
        && sacrifice_types
            == Some(i64::from(
                vizier_content_magic::PermanentType::Land.runtime_bit(),
            ))
        && *required == 2
    {
        SacrificeOrDamageMode::Sacrifice(2)
    } else {
        return None;
    };
    Some((group, mode))
}

pub(crate) fn sacrifice_or_damage_mode_offered(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    step: &ActionStep,
) -> Option<bool> {
    let (group, mode) = sacrifice_or_damage_mode(recipient, pack, step)?;
    Some(match mode {
        SacrificeOrDamageMode::Decline => group.cancelable,
        SacrificeOrDamageMode::Damage => group.minimum == 0,
        SacrificeOrDamageMode::Sacrifice(count) => group.maximum as usize == count,
    })
}

pub(crate) fn try_sacrifice_or_damage_mode(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
    next: Option<&ScriptStep>,
) -> Result<Option<usize>> {
    let pack = scenario.engine.card_pack().clone();
    let answer = scenario.read_recipient(actor, |recipient| {
        let Some((group, mode)) = sacrifice_or_damage_mode(recipient, &pack, step) else {
            return Ok(None);
        };
        let (extra, choice) = match mode {
            SacrificeOrDamageMode::Decline => (0, (
                group.subject,
                ChoiceCommand::Direct(MagicCommand::DecisionCancellation {
                    decision_id: group.id,
                    decision_revision: group.revision,
                }),
            )),
            SacrificeOrDamageMode::Damage => (0, (
                group.subject,
                ChoiceCommand::ObjectGroup {
                    id: group.id, revision: group.revision, handles: Vec::new(),
                },
            )),
            SacrificeOrDamageMode::Sacrifice(count) => {
                let Some(ScriptStep::Action(choice)) = next.filter(|next| matches!(next,
                    ScriptStep::Action(choice) if choice.bot == step.bot && choice.verb == ScriptVerb::Choose
                )) else {
                    return Err(ComplianceError::unsupported("sacrifice mode needs a choice of objects"));
                };
                if group.maximum as usize != count || choice.positional().count() != count {
                    return Err(ComplianceError::invalid("the full sacrifice is required"));
                }
                let choice = named_objects(recipient, &pack, choice)?.ok_or_else(|| {
                    ComplianceError::invalid("the sacrifice is not on offer")
                })?;
                (1, choice)
            }
        };
        Ok(Some((extra, choice)))
    })??;
    let Some((extra, choice)) = answer else {
        return Ok(None);
    };
    reply(scenario, actor, choice)?;
    Ok(Some(extra))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SelectionSubject {
    Discard(
        vizier_magic::SemanticPendingSubject,
        vizier_magic::SemanticObjectChoiceOrigin,
    ),
    LibrarySearch(vizier_magic::SemanticPendingSubject),
    HandToLibrary(vizier_magic::SemanticPendingSubject),
    CloakFromLibrary(vizier_magic::SemanticPendingSubject),
    ConstrainedUntap(vizier_magic::AnalysisHandle),
}

pub(super) fn is_discard_selection(recipient: &vizier_magic::PlayerView) -> bool {
    recipient
        .recipient()
        .graph()
        .pending_object_choice
        .as_ref()
        .is_some_and(|pending| {
            pending.origin == vizier_magic::SemanticObjectChoiceOrigin::EvaluatedDiscard
                || recipient
                    .view()
                    .object_choice
                    .as_ref()
                    .is_some_and(|choice| {
                        choice.prompt == "Choose a card to discard"
                            || optional_resolution_discard(recipient).is_some()
                    })
        })
}

pub(super) fn optional_resolution_discard(
    recipient: &vizier_magic::PlayerView,
) -> Option<&vizier_magic::VisibleObjectChoiceDecision> {
    let choice = recipient.view().object_choice.as_ref()?;
    let pending = recipient
        .recipient()
        .graph()
        .pending_object_choice
        .as_ref()?;
    (choice.cancelable
        && choice.prompt == "Choose cards to discard, or cancel to decline"
        && payment::is_resolution(Some(pending.subject)))
    .then_some(choice)
}

pub(crate) fn try_resolution_discard_payment(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
    next: Option<&ScriptStep>,
) -> Result<bool> {
    let Some(ScriptStep::Action(choose)) = next else {
        return Ok(false);
    };
    if choose.bot != step.bot || choose.verb != ScriptVerb::Choose {
        return Ok(false);
    }
    if !scenario.read_recipient(actor, |recipient| {
        optional_resolution_discard(recipient).is_some_and(|choice| choice.authority == actor)
    })? {
        return Ok(false);
    }
    // The native prompt combines accepting the cost with choosing its cards.
    // Send those exact cards to the unresolved payment without auto-picking.
    if try_sequential_objects(scenario, actor, choose)? {
        return Ok(true);
    }
    let choice = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            named_objects(recipient, scenario.engine.card_pack(), choose)
        })??
        .ok_or_else(|| ComplianceError::invalid("named discard cost was not offered"))?;
    reply(scenario, actor, choice)?;
    Ok(true)
}

fn selection_progress<'a>(
    recipient: &'a vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    verb: ScriptVerb,
) -> Option<(
    SelectionSubject,
    &'a [vizier_magic::AnalysisHandle],
    &'a [vizier_magic::SemanticInspectedCard],
)> {
    let graph = recipient.recipient().graph();
    if verb == ScriptVerb::Choose
        && let Some(untap) = &graph.pending_constrained_untap
    {
        return Some((
            SelectionSubject::ConstrainedUntap(untap.source),
            &untap.chosen,
            &[],
        ));
    }
    let pending = graph.pending_object_choice.as_ref()?;
    let subject = match verb {
        ScriptVerb::Choose if is_discard_selection(recipient) => {
            SelectionSubject::Discard(pending.subject, pending.origin)
        }
        ScriptVerb::Choose if cloak_from_library(recipient, pack, pending) => {
            SelectionSubject::CloakFromLibrary(pending.subject)
        }
        ScriptVerb::Choose if order_hand_on_library(recipient, pack, pending) => {
            SelectionSubject::HandToLibrary(pending.subject)
        }
        ScriptVerb::Search
            if !pending.inspected.is_empty()
                && pending.ordered_inspection.is_empty()
                && pending.origin == vizier_magic::SemanticObjectChoiceOrigin::Direct =>
        {
            SelectionSubject::LibrarySearch(pending.subject)
        }
        _ => return None,
    };
    Some((subject, &pending.chosen, &pending.inspected))
}

pub(crate) fn cloak_from_library(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    pending: &vizier_magic::SemanticPendingObjectChoice,
) -> bool {
    if pending.origin != vizier_magic::SemanticObjectChoiceOrigin::Direct
        || pending.ordered_inspection.is_empty()
    {
        return false;
    }
    let vizier_magic::SemanticPendingSubject::ResolutionSpell(spell) = pending.subject else {
        return false;
    };
    let Some(definition) = recipient
        .view()
        .stack
        .iter()
        .find(|item| item.handle == spell.0 && item.split_face_index.is_none())
        .and_then(|item| item.definition)
    else {
        return false;
    };
    pack.abilities(definition).iter().any(|ability| {
        ability
            .programs
            .resolution
            .and_then(|id| pack.catalog().program(id))
            .and_then(vizier_content_magic::cloak_program::decode)
            .is_some_and(|cloak| {
                cloak.procedure == vizier_rules::CloakProcedure::InspectedLibraryTop
            })
    })
}

fn order_hand_on_library(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    pending: &vizier_magic::SemanticPendingObjectChoice,
) -> bool {
    use vizier_rules::{ActionKind, Capability};
    if pending.origin != vizier_magic::SemanticObjectChoiceOrigin::Direct {
        return false;
    }
    let vizier_magic::SemanticPendingSubject::ResolutionSpell(spell) = pending.subject else {
        return false;
    };
    let Some(definition) = recipient
        .view()
        .stack
        .iter()
        .find(|item| item.handle == spell.0 && item.split_face_index.is_none())
        .and_then(|item| item.definition)
    else {
        return false;
    };
    pack.abilities(definition).iter().any(|ability| {
        ability
            .programs
            .resolution
            .and_then(|id| pack.catalog().program(id))
            .is_some_and(|program| {
                program
                    .required_capabilities
                    .contains(&Capability::CoreAction(
                        ActionKind::OrderRegionCardsIntoRegion,
                    ))
            })
    })
}

pub(super) fn try_learn_discard(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<bool> {
    use vizier_magic::SemanticValueChoiceSubject;

    let pack = scenario.engine.card_pack().clone();
    let Some((subject, spell, id, revision)) = scenario.read_recipient(actor, |recipient| {
        let pending = recipient
            .recipient()
            .graph()
            .pending_value_choice
            .as_ref()?;
        let SemanticValueChoiceSubject::Spell(spell) = pending.subject else {
            return None;
        };
        let choice = recipient.view().value_choice.as_ref()?;
        if pending.decision_player != actor
            || !pending.prior.is_empty()
            || !choice.candidates.contains(&DecisionValue::Bool(false))
        {
            return None;
        }
        let card = recipient
            .view()
            .stack
            .iter()
            .find(|item| item.handle == spell.0 && item.split_face_index.is_none())?
            .definition?;
        pack.abilities(card)
            .into_iter()
            .any(|ability| {
                ability
                    .programs
                    .resolution
                    .and_then(|program| pack.catalog().program(program))
                    .is_some_and(vizier_content_magic::decode_learn)
            })
            .then_some((choice.subject, spell, choice.id, choice.revision))
    })?
    else {
        return Ok(false);
    };
    let decline_lesson = || {
        (
            subject,
            ChoiceCommand::Direct(MagicCommand::ChooseValue {
                decision_id: id,
                decision_revision: revision,
                value: DecisionValue::Bool(false),
            }),
        )
    };
    // The hand-card selection elects rummage. Verify the second question
    // and the selected card on the same resolving spell before applying it.
    let source = scenario.bind(actor, spell.0)?;
    let mut fork = probe_fork(scenario)?;
    let before = fork.engine.batches().len();
    reply(&mut fork, actor, decline_lesson())?;
    if fork.engine.batches().len() != before
        || !fork
            .read_recipient(actor, |recipient| {
                let pending = recipient
                    .recipient()
                    .graph()
                    .pending_value_choice
                    .as_ref()?;
                let SemanticValueChoiceSubject::Spell(spell) = pending.subject else {
                    return None;
                };
                (pending.prior == [DecisionValue::Bool(false)] && pending.decision_player == actor)
                    .then_some(spell)
            })?
            .is_some_and(|spell| fork.bind(actor, spell.0).is_ok_and(|bound| bound == source))
        || !try_optional_discard(&mut fork, actor, step)?
    {
        return Ok(false);
    }
    reply(scenario, actor, decline_lesson())?;
    if !try_optional_discard(scenario, actor, step)? {
        return Err(ComplianceError::fault(
            "Learn discard offer changed after the Lesson choice",
        ));
    }
    Ok(true)
}

pub(super) fn try_optional_discard(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<bool> {
    let election = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            let choice = recipient.view().value_choice.as_ref()?;
            let pending = recipient
                .recipient()
                .graph()
                .pending_value_choice
                .as_ref()?;
            (pending.decision_player == actor
                && choice.candidates.len() == 2
                && choice.candidates.contains(&DecisionValue::Bool(true))
                && choice.candidates.contains(&DecisionValue::Bool(false)))
            .then_some((choice.subject, choice.id, choice.revision))
        })?;
    let Some((subject, id, revision)) = election else {
        return Ok(false);
    };
    let answer = |accept| {
        (
            subject,
            ChoiceCommand::Direct(MagicCommand::ChooseValue {
                decision_id: id,
                decision_revision: revision,
                value: DecisionValue::Bool(accept),
            }),
        )
    };
    // Bind a combined "discard this card or decline" only if accepting the
    // scalar question really opens a discard without another committed action.
    let mut fork = probe_fork(scenario)?;
    let prior = fork.engine.batches().len();
    if reply(&mut fork, actor, answer(true)).is_err()
        || fork.engine.batches().len() != prior
        || !fork
            .clients
            .read(&fork.engine, actor, is_discard_selection)?
    {
        return Ok(false);
    }
    let discard = step.positional().next().is_some();
    if !discard {
        reply(scenario, actor, answer(false))?;
        return Ok(true);
    }
    let offered = fork
        .clients
        .read(&fork.engine, actor, |recipient| {
            named_objects(recipient, fork.engine.card_pack(), step)
        })??
        .is_some();
    if !offered {
        return Ok(false);
    }
    reply(scenario, actor, answer(true))?;
    let choice = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            named_objects(recipient, scenario.engine.card_pack(), step)
        })??
        .ok_or_else(|| ComplianceError::fault("discard offer changed after acceptance"))?;
    reply(scenario, actor, choice)?;
    Ok(true)
}

pub(super) fn blocking_pile(
    recipient: &vizier_magic::PlayerView,
) -> Option<(
    vizier_magic::SemanticEffectHandle,
    &vizier_magic::VisibleObjectChoiceDecision,
)> {
    let view = recipient.view();
    let pending = recipient
        .recipient()
        .graph()
        .pending_object_choice
        .as_ref()?;
    let vizier_magic::SemanticPendingSubject::SpecialAction(effect) = pending.subject else {
        return None;
    };
    view.object_choice
        .as_ref()
        .filter(|choice| {
            choice.cancelable && choice.prompt == "Choose creatures for this blocking pile"
        })
        .map(|choice| (effect, choice))
}

fn open_sequence<'a>(
    recipient: &'a vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
) -> Option<(
    vizier_magic::SemanticPendingSubject,
    &'a vizier_magic::VisibleObjectChoiceDecision,
)> {
    let pending = recipient
        .recipient()
        .graph()
        .pending_object_choice
        .as_ref()?;
    if let Some((_, pile)) = blocking_pile(recipient) {
        return Some((pending.subject, pile));
    }
    let choice = recipient.view().object_choice.as_ref()?;
    let partition = matches!(
        choice.prompt.as_str(),
        "Choose creatures for the left pile" | "Choose attackers for the left pile"
    ) && resolving_trigger_ability(recipient, Some(pending.subject))
        .and_then(|id| pack.catalog().ability(id))
        .and_then(|ability| ability.programs.resolution)
        .and_then(|id| pack.catalog().program(id))
        .is_some_and(|program| {
            program
                .required_capabilities
                .contains(&vizier_rules::Capability::CoreAction(
                    vizier_rules::ActionKind::PartitionDefendersAndRestrictBlocks,
                ))
        });
    (choice.cancelable
        && (partition
            || choice.prompt == "Choose permanents, then cancel to finish"
                && payment::is_resolution(Some(pending.subject))))
    .then_some((pending.subject, choice))
}

pub(super) fn try_open_sequence(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<bool> {
    let pack = scenario.engine.card_pack().clone();
    let origin = scenario.read_recipient(actor, |recipient| {
        open_sequence(recipient, &pack).map(|(subject, choice)| (subject, choice.prompt.clone()))
    })?;
    let Some(origin) = origin else {
        return Ok(false);
    };
    for name in step.positional() {
        let answer = scenario
            .clients
            .read(&scenario.engine, actor, |recipient| {
                let (_, choice) = open_sequence(recipient, &pack)
                    .filter(|(current, choice)| *current == origin.0 && choice.prompt == origin.1)
                    .ok_or_else(|| {
                        ComplianceError::invalid("the selection ended before all named objects")
                    })?;
                let object = choose_object(
                    recipient,
                    scenario.engine.card_pack(),
                    &choice.candidates,
                    &[],
                    name,
                )?;
                Ok::<_, ComplianceError>((
                    choice.subject,
                    ChoiceCommand::Object {
                        id: choice.id,
                        revision: choice.revision,
                        handle: object,
                    },
                ))
            })??;
        reply(scenario, actor, answer)?;
    }
    let answer = scenario.read_recipient(actor, |recipient| {
        open_sequence(recipient, &pack)
            .filter(|(current, choice)| *current == origin.0 && choice.prompt == origin.1)
            .map(|(_, choice)| complete_open_sequence(choice))
    })?;
    // A resolution selection can conclude automatically when the final
    // candidate is picked. A combat pile always needs its own close answer.
    if let Some(answer) = answer {
        reply(scenario, actor, answer)?;
    } else if matches!(
        origin.0,
        vizier_magic::SemanticPendingSubject::SpecialAction(_)
    ) {
        return Err(ComplianceError::fault("blocking pile cannot be finalized"));
    }
    Ok(true)
}

pub(super) fn complete_open_sequence(
    choice: &vizier_magic::VisibleObjectChoiceDecision,
) -> super::Choice {
    (
        choice.subject,
        ChoiceCommand::Direct(MagicCommand::DecisionCancellation {
            decision_id: choice.id,
            decision_revision: choice.revision,
        }),
    )
}

fn repeated_life_loss_subject(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
) -> Option<vizier_magic::SemanticPendingSubject> {
    use vizier_content_magic::{ResolutionPaymentCost, ResolutionPaymentOutcome, TriggerCapture};

    let pending = recipient
        .recipient()
        .graph()
        .pending_object_choice
        .as_ref()?;
    let id = resolving_trigger_ability(recipient, Some(pending.subject))?;
    let definition = pack.catalog().ability(id)?;
    let payment = definition.resolution_payment.as_ref()?;
    let sacrifice = definition.resolution_sacrifice.as_ref()?;
    (definition
        .trigger
        .as_ref()?
        .captures
        .contains(&TriggerCapture::LifeLost)
        && matches!(
            payment.cost,
            ResolutionPaymentCost::DiscardCards { count: 1 }
        )
        && payment.effect_on == ResolutionPaymentOutcome::Declined
        && sacrifice.minimum == 1
        && sacrifice.exclude_source)
        .then_some(pending.subject)
}

pub(super) fn try_repeated_life_loss_sacrifice(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<bool> {
    if step.verb != ScriptVerb::Choose || step.positional().count() < 2 {
        return Ok(false);
    }
    let pack = scenario.engine.card_pack().clone();
    let subject = scenario.read_recipient(actor, |recipient| {
        (!recipient.view().object_choice.as_ref()?.cancelable)
            .then(|| repeated_life_loss_subject(recipient, &pack))
            .flatten()
    })?;
    let Some(subject) = subject else {
        return Ok(false);
    };
    for (index, name) in step.positional().enumerate() {
        if index != 0 {
            let decline = scenario
                .read_recipient(actor, |recipient| {
                    if repeated_life_loss_subject(recipient, &pack) != Some(subject) {
                        return None;
                    }
                    let payment = optional_resolution_discard(recipient)?;
                    Some((
                        payment.subject,
                        ChoiceCommand::Direct(MagicCommand::DecisionCancellation {
                            decision_id: payment.id,
                            decision_revision: payment.revision,
                        }),
                    ))
                })?
                .ok_or_else(|| ComplianceError::invalid("the repeated sacrifice has ended"))?;
            reply(scenario, actor, decline)?;
        }
        let answer = scenario.read_recipient(actor, |recipient| {
            if repeated_life_loss_subject(recipient, &pack) != Some(subject) {
                return Err(ComplianceError::invalid("different resolving sacrifice"));
            }
            let choice = recipient
                .view()
                .object_choice
                .as_ref()
                .filter(|choice| !choice.cancelable)
                .ok_or_else(|| ComplianceError::invalid("missing sacrifice choice"))?;
            let handle = choose_object(recipient, &pack, &choice.candidates, &[], name)?;
            Ok((
                choice.subject,
                ChoiceCommand::Object {
                    id: choice.id,
                    revision: choice.revision,
                    handle,
                },
            ))
        })??;
        reply(scenario, actor, answer)?;
    }
    if scenario.read_recipient(actor, |recipient| {
        repeated_life_loss_subject(recipient, &pack) == Some(subject)
    })? {
        return Err(ComplianceError::invalid("another sacrifice is required"));
    }
    Ok(true)
}

pub(super) fn try_sequential_objects(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<bool> {
    // Each answer must extend the same recipient-visible selection. Independent
    // prompts from later instructions can share the same resolving subject.
    let mut names = step.positional().collect::<Vec<_>>();
    if names.is_empty() || (names.len() < 2 && step.verb != ScriptVerb::Search) {
        return Ok(false);
    }
    let order_hand_on_library = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            selection_progress(recipient, scenario.engine.card_pack(), step.verb).is_some_and(
                |(subject, _, _)| matches!(subject, SelectionSubject::HandToLibrary(_)),
            )
        })?;
    if order_hand_on_library {
        // Cantrip names cards in placement order. The engine's hand-order
        // decision is top-first, so the last card placed is the first answer.
        names.reverse();
    }
    let mut selection = Vec::new();
    let mut origin = None;
    let mut prompt = None;
    for name in names {
        let next = scenario
            .clients
            .read(&scenario.engine, actor, |recipient| {
                let Some(choice) = recipient.view().object_choice.as_ref() else {
                    return Ok(None);
                };
                let Some((key, chosen, inspected)) =
                    selection_progress(recipient, scenario.engine.card_pack(), step.verb)
                else {
                    if origin.is_some() {
                        return Err(ComplianceError::unsupported(
                            "object continuation is not exported",
                        ));
                    }
                    return Ok(None);
                };
                if origin.is_some_and(|origin| origin != key)
                    || prompt
                        .as_ref()
                        .is_some_and(|prompt| prompt != &choice.prompt)
                    || !chosen
                        .iter()
                        .map(|handle| handle.0)
                        .eq(selection.iter().copied())
                {
                    return Ok(None);
                }
                let handle = choose_object(
                    recipient,
                    scenario.engine.card_pack(),
                    &choice.candidates,
                    inspected,
                    name,
                )?;
                Ok(Some((
                    key,
                    choice.prompt.clone(),
                    handle,
                    (
                        choice.subject,
                        ChoiceCommand::Object {
                            id: choice.id,
                            revision: choice.revision,
                            handle,
                        },
                    ),
                )))
            })??;
        let Some((key, label, handle, answer)) = next else {
            return if origin.is_none() {
                Ok(false)
            } else {
                Err(ComplianceError::invalid(
                    "object selection ended before all named choices",
                ))
            };
        };
        reply(scenario, actor, answer)?;
        origin = Some(key);
        prompt = Some(label);
        selection.push(handle);
    }
    let incomplete = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            recipient
                .view()
                .object_choice
                .as_ref()
                .is_some_and(|choice| {
                    prompt.as_ref() == Some(&choice.prompt)
                        && selection_progress(recipient, scenario.engine.card_pack(), step.verb)
                            .is_some_and(|(subject, chosen, _)| {
                                origin == Some(subject)
                                    && chosen.iter().map(|handle| handle.0).eq(selection)
                            })
                })
        })?;
    if incomplete {
        if matches!(origin, Some(SelectionSubject::LibrarySearch(_))) {
            let close = scenario
                .read_recipient(actor, |recipient| {
                    recipient
                        .view()
                        .object_choice
                        .as_ref()
                        .filter(|choice| choice.cancelable)
                        .map(complete_open_sequence)
                })?
                .ok_or_else(|| {
                    ComplianceError::invalid("named search result cannot be finalized")
                })?;
            reply(scenario, actor, close)?;
        } else {
            return Err(ComplianceError::invalid(
                "object selection needs another named choice",
            ));
        }
    }
    Ok(true)
}

pub(crate) fn sequential_object_answer_offered(
    scenario: &Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<Option<bool>> {
    let mut fork = probe_fork(scenario)?;
    let answer = try_repeated_life_loss_sacrifice(&mut fork, actor, step).and_then(|answered| {
        if answered {
            Ok(true)
        } else {
            try_sequential_objects(&mut fork, actor, step)
        }
    });
    match answer {
        Ok(true) => Ok(Some(true)),
        Ok(false) => check_single_selection(&mut fork, actor, step),
        Err(error) if error.kind() == ComplianceErrorKind::Invalid => Ok(Some(false)),
        Err(error) => Err(error),
    }
}

fn check_single_selection(
    fork: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<Option<bool>> {
    let selected: Result<_> = fork.clients.read(&fork.engine, actor, |recipient| {
        let graph = recipient.recipient().graph();
        let Some(pending) = &graph.pending_object_choice else {
            return Ok(None);
        };
        let Some(choice) = &recipient.view().object_choice else {
            return Ok(None);
        };
        if !pending.chosen.is_empty()
            || (step.verb == ScriptVerb::Search
                && (pending.inspected.is_empty() || !pending.ordered_inspection.is_empty()))
        {
            return Ok(None);
        }
        let name = step.positional().next().expect("multiple named objects");
        let handle = choose_object(
            recipient,
            fork.engine.card_pack(),
            &choice.candidates,
            &pending.inspected,
            name,
        )?;
        Ok(Some((
            pending.subject,
            pending.origin,
            choice.prompt.clone(),
            (
                choice.subject,
                ChoiceCommand::Object {
                    id: choice.id,
                    revision: choice.revision,
                    handle,
                },
            ),
        )))
    })?;
    let (subject, origin, prompt, answer) = match selected {
        Ok(Some(selected)) => selected,
        Ok(None) => return Ok(None),
        Err(error) if error.kind() == ComplianceErrorKind::Invalid => return Ok(Some(false)),
        Err(error) => return Err(error),
    };
    reply(fork, actor, answer)?;
    fork.clients.read(&fork.engine, actor, |recipient| {
        let graph = recipient.recipient().graph();
        let Some(next) = &recipient.view().object_choice else {
            if graph
                .pending_object_group
                .as_ref()
                .is_some_and(|group| group.subject == subject)
            {
                return None;
            }
            return Some(false);
        };
        let pending = graph.pending_object_choice.as_ref()?;
        if pending.subject == subject && pending.origin == origin && next.prompt == prompt {
            // The same instruction still has unresolved selections.
            None
        } else {
            Some(false)
        }
    })
}

fn optional_counter_cost(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    subject: Option<vizier_magic::SemanticPendingSubject>,
) -> bool {
    use vizier_content_magic::TriggerPlayer;
    use vizier_rules::{Capability, Operation, ProposalKind};

    resolving_trigger_ability(recipient, subject)
        .and_then(|id| pack.catalog().ability(id))
        .is_some_and(|ability| {
            if vizier_content_magic::land_entry_counter_choice::ability_amount(pack.catalog(), ability)
                .is_some()
            {
                return true;
            }
            ability.resolution_object_choice.as_ref().is_some_and(|choice| {
                choice.minimum == 0 && choice.maximum == 1 && !choice.reveal
                    && choice.source_player == TriggerPlayer::SubjectController
                    && choice.chooser == TriggerPlayer::SubjectController
            }) && ability.programs.resolution.and_then(|id| pack.catalog().program(id))
                .is_some_and(|program| {
                    program.required_capabilities.contains(&Capability::CounterChangeProposal)
                        && program.required_capabilities.contains(&Capability::DamageProposal)
                        && matches!(program.operations.as_slice(), [.., Operation::If {
                            then_operations, else_operations, ..
                        }, Operation::Return]
                        if matches!(then_operations.as_slice(), [Operation::ForEach { maximum: 1, operations, .. }]
                            if matches!(operations.last(), Some(Operation::ProposeEvent {
                                kind: ProposalKind::CounterChange, ..
                            })))
                            && matches!(else_operations.last(), Some(Operation::ProposeEvent {
                            kind: ProposalKind::Damage, ..
                        })))
                })
        })
}

pub(crate) fn try_coordinated_land_choice(
    scenario: &mut Scenario,
    subject: PlayerId,
    step: &ActionStep,
    upcoming: &[ScriptStep],
) -> Result<Option<usize>> {
    use vizier_magic::SemanticParticipation;

    if !step.arguments.is_empty()
        && !matches!(upcoming.first(), Some(ScriptStep::Action(next))
            if next.verb == ScriptVerb::Choose && next.arguments.is_empty())
    {
        return Ok(None);
    }
    let pack = scenario.engine.card_pack().clone();
    for &viewer in scenario.seats {
        let plan =
            scenario.read_recipient(viewer, |recipient| {
                let graph = recipient.recipient().graph();
                let pending = graph.pending_object_group.as_ref()?;
                if pending.kind != ObjectGroupChoiceKind::CoordinatedLandSelection
                    || !matches!(
                        pending.subject,
                        vizier_magic::SemanticPendingSubject::ResolutionAbility(_)
                    )
                    || pending.minimum != 0
                    || pending.candidates.is_empty()
                {
                    return None;
                }
                let types = &pack.catalog().registries;
                let creature = types.card_types.id_for("Creature")?;
                let land = types.card_types.id_for("Land")?;
                let plains = types.subtypes.id_for("Plains")?;
                let can_tap =
                    |row: &vizier_magic::SemanticObjectState<vizier_magic::AnalysisHandle>| {
                        row.permanent
                            .as_ref()
                            .is_some_and(|state| !state.tapped && !state.phased_out)
                            && row
                                .characteristics
                                .type_line
                                .card_types
                                .as_slice()
                                .contains(&creature)
                            && row
                                .characteristics
                                .colors
                                .contains(vizier_content_magic::ManaColor::White)
                    };
                let mut tapping = true;
                let mut saving = true;
                for handle in &pending.candidates {
                    let row = graph.battlefield.iter().find(|row| row.handle == *handle)?;
                    tapping &= can_tap(row);
                    let line = &row.characteristics.type_line;
                    saving &= line.card_types.as_slice().contains(&land)
                        && line.subtypes.as_slice().contains(&plains);
                }
                if tapping == saving {
                    return None;
                }
                let ring = &graph.topology.player_ring;
                let active = recipient.view().turn.active_player?;
                let first = ring.iter().position(|player| *player == active)?;
                let order = |player| {
                    if !graph.players.iter().any(|row| {
                        row.id == player && row.participation == SemanticParticipation::Playing
                    }) {
                        return None;
                    }
                    let index = ring.iter().position(|seat| *seat == player)?;
                    Some((index + ring.len() - first) % ring.len())
                };
                let chooser = pending.decision_player;
                let rank = order(chooser)?;
                let selected_no_creatures = |player| {
                    !pending.prior.iter().any(|answer| {
                        answer.decision_player == player && !answer.selected.is_empty()
                    })
                };
                if subject != chooser {
                    if !step.arguments.is_empty() || order(subject)? >= rank {
                        return None;
                    }
                    let skipped = if tapping {
                        !graph.battlefield.iter().any(|row| {
                            row.characteristics.controller == Some(subject) && can_tap(row)
                        })
                    } else {
                        selected_no_creatures(subject)
                    };
                    return skipped.then_some((false, 0));
                }
                if tapping {
                    return None;
                }

                // The tap batch fixes which players receive Plains choices. A
                // Cantrip script can include empty answers for the skipped seats.
                let next_rank = pending
                    .prior
                    .iter()
                    .filter_map(|answer| {
                        let next_rank = order(answer.decision_player)?;
                        (next_rank > rank && !answer.selected.is_empty()).then_some(next_rank)
                    })
                    .min()
                    .unwrap_or(ring.len());
                let mut previous = rank;
                let mut consumed = 0;
                for action in upcoming {
                    let ScriptStep::Action(action) = action else {
                        break;
                    };
                    if action.verb != ScriptVerb::Choose || !action.arguments.is_empty() {
                        break;
                    }
                    let player = PlayerId(action.bot as u32);
                    let Some(index) = order(player) else {
                        break;
                    };
                    if index <= previous || index >= next_rank || !selected_no_creatures(player) {
                        break;
                    }
                    previous = index;
                    consumed += 1;
                }
                (consumed > 0).then_some((true, consumed))
            })?;
        if let Some((answer, consumed)) = plan {
            if answer && !super::try_choice(scenario, viewer, Some(step))? {
                return Err(ComplianceError::fault(
                    "coordinated land choice changed before its answer",
                ));
            }
            return Ok(Some(consumed));
        }
    }
    Ok(None)
}

pub(crate) fn try_accept_cost_group(
    scenario: &mut Scenario,
    actor: PlayerId,
    steps: &[ScriptStep],
) -> Result<Option<usize>> {
    let choice = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            let graph = recipient.recipient().graph();
            let view = recipient.view();
            if view.object_group.as_ref().is_some_and(|group| {
                let subject = graph
                    .pending_object_group
                    .as_ref()
                    .map(|pending| pending.subject);
                group.cancelable
                    && payment::is_resolution(subject)
                    && (group.kind == ObjectGroupChoiceKind::CostPayment
                        || optional_counter_cost(recipient, scenario.engine.card_pack(), subject))
            }) {
                Some(ResolutionCostChoice::Group)
            } else if view
                .object_choice
                .as_ref()
                .is_some_and(|decision| decision.cancelable)
                && resolving_trigger_ability(
                    recipient,
                    graph
                        .pending_object_choice
                        .as_ref()
                        .map(|pending| pending.subject),
                )
                .and_then(|id| scenario.engine.card_pack().catalog().ability(id))
                .is_some_and(|ability| {
                    ability
                        .resolution_sacrifice
                        .as_ref()
                        .is_some_and(|sacrifice| sacrifice.minimum == 0)
                })
                || view
                    .object_choice
                    .as_ref()
                    .is_some_and(|choice| choice.cancelable)
                    && optional_counter_cost(
                        recipient,
                        scenario.engine.card_pack(),
                        graph
                            .pending_object_choice
                            .as_ref()
                            .map(|pending| pending.subject),
                    )
            {
                Some(ResolutionCostChoice::Single)
            } else {
                None
            }
        })?;
    let Some(choice) = choice else {
        return Ok(None);
    };
    let matching =
        |action: &ActionStep| action.bot as u32 == actor.0 && action.verb == ScriptVerb::Choose;
    for (index, step) in steps.iter().enumerate() {
        match step {
            ScriptStep::Refused { action, .. } if matching(action) => {
                let mut fork = probe_fork(scenario)?;
                let attempted = answer_cost_group(&mut fork, actor, action, choice);
                match attempted {
                    Ok(()) => {
                        return Err(ComplianceError::invalid(format!(
                            "resolution cost selection was offered: {}",
                            action.text
                        )));
                    }
                    Err(error)
                        if matches!(
                            error.kind(),
                            vizier_compliance::ComplianceErrorKind::Invalid
                                | vizier_compliance::ComplianceErrorKind::RecipientRejected
                        ) => {}
                    Err(error) => return Err(error),
                }
            }
            ScriptStep::Action(action) if matching(action) => {
                answer_cost_group(scenario, actor, action, choice)?;
                return Ok(Some(index + 1));
            }
            _ => return Ok(None),
        }
    }
    Ok(None)
}

fn answer_cost_group(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
    kind: ResolutionCostChoice,
) -> Result<()> {
    let choice = scenario.clients.read(&scenario.engine, actor, |view| {
        let count = match kind {
            ResolutionCostChoice::Single => 1..=1,
            ResolutionCostChoice::Group => {
                let group = view.view().object_group.as_ref().ok_or_else(|| {
                    ComplianceError::unsupported("resolution cost group is missing")
                })?;
                group.minimum as usize..=group.maximum as usize
            }
        };
        if !count.contains(&step.positional().count()) {
            return Err(ComplianceError::invalid(
                "wrong number of cards for the resolution cost",
            ));
        }
        named_objects(view, scenario.engine.card_pack(), step)?
            .ok_or_else(|| ComplianceError::unsupported("cannot bind resolution cost group"))
    })??;
    reply(scenario, actor, choice)
}

pub(crate) fn try_empty_reattachment(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
) -> Result<bool> {
    use vizier_magic::{VisibleActionKind, VisibleStackObjectKind, state::MagicEventKind};
    if !step.arguments.is_empty() || !step.text.contains('(') {
        return Ok(false);
    }
    let pack = scenario.engine.card_pack().clone();
    let handle = scenario.read(actor, |view| {
        let [item] = view.stack.as_slice() else {
            return None;
        };
        if item.controller != actor
            || item.object_kind != Some(VisibleStackObjectKind::Spell)
            || item.split_face_index.is_some()
        {
            return None;
        }
        let definition = item.definition?;
        pack.abilities(definition)
            .iter()
            .any(|ability| {
                vizier_content_magic::aura_reattachment::host_policy(pack.catalog(), ability)
                    .is_some()
            })
            .then_some(item.handle)
    })?;
    let Some(handle) = handle else {
        return Ok(false);
    };
    let object = scenario.bind(actor, handle)?;
    let mut fork = probe_fork(scenario)?;
    let prior = fork.engine.batches().len();
    // The source script explicitly submits an empty selection. Confirm that
    // the same spell really resolves with priority alone. Any intervening
    // decision ends the probe and leaves the original game at its boundary.
    for _ in scenario.seats {
        let Some(priority) = fork.read(actor, |view| view.priority.holder)? else {
            return Ok(false);
        };
        if !fork.read(priority, |view| {
            view.actions
                .iter()
                .any(|offer| offer.kind == VisibleActionKind::PassPriority)
        })? {
            return Ok(false);
        }
        fork.commit(priority, MagicCommand::PassPriority)?;
        let resolved = fork
            .engine
            .batches()
            .iter()
            .skip(prior)
            .flat_map(|batch| &batch.events)
            .any(|event| {
                matches!(event.kind,
                MagicEventKind::StackResolvingChanged { before: Some(resolved), after: None, .. }
                    if resolved == object)
            });
        if resolved {
            fork.mana_undo = scenario.mana_undo.take();
            *scenario = fork;
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn probe_fork(scenario: &Scenario) -> Result<Scenario> {
    let engine = scenario.engine.clone();
    Ok(Scenario {
        clients: scenario.clients.fork(&engine)?,
        engine,
        seats: scenario.seats,
        payment_draft: None,
        mana_assignment_menu: scenario.mana_assignment_menu.clone(),
        failed_controlled_payment: scenario.failed_controlled_payment.clone(),
        block_takeback: scenario.block_takeback,
        life_election: None,
        ordered_payment: scenario.ordered_payment,
        mana_undo: None,
    })
}
