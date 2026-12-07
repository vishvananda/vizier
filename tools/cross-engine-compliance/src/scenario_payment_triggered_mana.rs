//! Color choices made by triggered mana abilities during a spell payment.

use std::collections::BTreeMap;

use vizier_magic::{SemanticPaymentTriggeredMana, SemanticTriggeredManaSelection};

use super::*;

pub(super) fn spend(
    scenario: &mut Scenario,
    announced: &ActionStep,
    steps: &[ScriptStep],
    declaration: &[DeclaredMana],
) -> Result<Option<usize>> {
    let actor = PlayerId(announced.bot as u32);
    if announced.verb != ScriptVerb::Cast
        || !matches!(steps.first(), Some(ScriptStep::Action(step)) if is_source(step, actor))
    {
        return Ok(None);
    }
    let pack = scenario.engine.card_pack().clone();
    let Some((consumed, paid, lineage)) = scenario.read_recipient(actor, |recipient| {
        let view = recipient.view();
        let Some(payment) = view
            .payment
            .as_ref()
            .filter(|payment| payment.authority == actor)
        else {
            return Ok(None);
        };
        let (consumed, sources, elections) = picks(recipient, &pack, payment, steps)?;
        if elections.is_empty() {
            return Ok(None);
        }
        if declaration
            .iter()
            .any(|mana| mana.as_kind.is_some() || mana.restriction.is_some())
        {
            return Err(ComplianceError::unsupported(
                "mana assignments and restrictions on triggered mana spending",
            ));
        }
        let lineage = pending_cast_lineage(recipient)?;
        let ids = sources.iter().map(|source| source.id).collect::<Vec<_>>();
        let paid = quote_scripted_payment_with_elections(recipient, &pack, view, &ids, &elections)?
            .filter(|paid| {
                let named = scripted_sources(&sources);
                paid.sources == named.sources
                    && paid.special_sources == named.special_sources
                    && paid.triggered_mana == elections
            })
            .ok_or_else(|| ComplianceError::invalid("scripted sources cannot pay the spell"))?;
        Ok(Some((consumed, paid, lineage)))
    })??
    else {
        return Ok(None);
    };
    let outcome = scenario
        .clients
        .answer_payment_offer(&mut scenario.engine, actor, paid)?;
    choices::post_action(outcome)?;
    let mut spent = scenario
        .read_recipient(actor, |recipient| {
            let payment = paid_cast_cost(recipient, lineage)?;
            let mut spent = BTreeMap::<_, i64>::new();
            for line in &payment.payment.payments {
                *spent.entry(line.kind).or_default() += line.amount.get();
            }
            Some(spent)
        })?
        .ok_or_else(|| {
            ComplianceError::unsupported("triggered mana payment has no visible receipt")
        })?;
    for mana in declaration {
        let available = spent.entry(mana.kind).or_default();
        if *available == 0 {
            return Err(ComplianceError::invalid(format!(
                "payment did not spend the declared {:?} mana",
                mana.kind
            )));
        }
        *available -= 1;
    }
    Ok(Some(consumed))
}

fn is_source(step: &ActionStep, actor: PlayerId) -> bool {
    step.bot as u32 == actor.0
        && step.verb == ScriptVerb::Activate
        && step.zone == Some(ZoneKind::Battlefield)
        && step
            .arguments
            .iter()
            .all(|argument| matches!(argument.key.as_deref(), Some("Ability" | "Color")))
}

fn picks(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
    payment: &VisibleManaPaymentDecision,
    steps: &[ScriptStep],
) -> Result<(usize, Vec<ManaSource>, SemanticPaymentTriggeredMana)> {
    let mut sources = Vec::new();
    let mut elections = SemanticPaymentTriggeredMana::new();
    let mut consumed = 0;
    while let Some(ScriptStep::Action(step)) = steps.get(consumed) {
        if !is_source(step, payment.subject) {
            break;
        }
        let Some(source) = named_mana_source(recipient, pack, payment, step, &sources) else {
            break;
        };
        let offer = payment
            .sources
            .iter()
            .find(|offer| offer.id == source.id)
            .ok_or_else(|| ComplianceError::fault("missing offered mana source"))?;
        consumed += 1;
        let mut accepted: Vec<SemanticTriggeredManaSelection> = Vec::new();
        let has_color_choice = offer
            .triggered_mana_options
            .iter()
            .any(|option| option.produced_kind.is_some());
        while has_color_choice && let Some(ScriptStep::Action(mode)) = steps.get(consumed) {
            if mode.bot as u32 != payment.subject.0 || mode.verb != ScriptVerb::Modes {
                break;
            }
            let mut arguments = mode.positional();
            let Some(kind) = arguments
                .next()
                .and_then(|name| super::super::mana_symbol(name).or_else(|| mana_kind(name)))
            else {
                return Err(ComplianceError::invalid(
                    "triggered mana mode needs a mana kind",
                ));
            };
            if arguments.next().is_some() || mode.arguments.len() != 1 {
                return Err(ComplianceError::invalid(
                    "each triggered mana mode chooses one kind",
                ));
            }
            let mut offered = offer.triggered_mana_options.iter().filter(|option| {
                option.produced_kind == Some(kind)
                    && !accepted.iter().any(|chosen| {
                        chosen.source.0 == option.source && chosen.ability == option.ability
                    })
            });
            let option = offered
                .next()
                .ok_or_else(|| ComplianceError::invalid("triggered mana kind is not offered"))?;
            if offered.next().is_some() {
                return Err(ComplianceError::unsupported(
                    "triggered mana kind matches several choices",
                ));
            }
            accepted.push(SemanticTriggeredManaSelection {
                source: AnalysisHandle(option.source),
                ability: option.ability,
                amount: option.amount,
                produced_kind: Some(kind),
            });
            consumed += 1;
        }
        if !accepted.is_empty() {
            if offer.triggered_mana_options.iter().any(|option| {
                !accepted.iter().any(|choice| {
                    choice.source.0 == option.source && choice.ability == option.ability
                })
            }) {
                return Err(ComplianceError::unsupported(
                    "script does not specify every triggered mana choice on this source",
                ));
            }
            accepted.sort_by_key(|choice| (choice.source, choice.ability));
            let handle = source.permanent().ok_or_else(|| {
                ComplianceError::fault("triggered mana source is not a permanent")
            })?;
            elections.insert(AnalysisHandle(handle), accepted);
        }
        sources.push(source);
    }
    Ok((consumed, sources, elections))
}
