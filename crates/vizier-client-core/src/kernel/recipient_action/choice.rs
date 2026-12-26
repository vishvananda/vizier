use std::collections::BTreeSet;

use vizier_protocol::vizier::{analysis::v8 as action, mtg::v2 as mtg};

use super::{ActionBinding, INVALID, KernelError, UiIntent, bounded, payment, unique};
use crate::intent::{TargetGroupInput, TargetInput, VariableInput};

use action::simulation_action::Kind;
use mtg::typed_decision::Request;

impl ActionBinding {
    pub(super) fn choice(
        &self,
        kind: Kind,
        battlefield: &[crate::model::RenderPermanent],
    ) -> Result<UiIntent, KernelError> {
        let decision = self.decision.as_ref().ok_or(INVALID)?;
        if decision
            .authority
            .as_ref()
            .is_none_or(|p| p.value != self.viewer)
        {
            return Err(INVALID);
        }
        let binding = Choice {
            id: decision.decision.as_ref().ok_or(INVALID)?.value,
            revision: decision.decision_revision,
            request: decision.request.as_ref().ok_or(INVALID)?,
        };
        match kind {
            Kind::CancelChoice(_) | Kind::CancelTarget(_) | Kind::CancelPayment(_) => {
                let matching = match kind {
                    Kind::CancelTarget(_) => matches!(binding.request, Request::Targets(_)),
                    Kind::CancelPayment(_) => matches!(binding.request, Request::ManaPayment(_)),
                    _ => true,
                };
                if !decision.cancelable || !matching {
                    return Err(INVALID);
                }
                Ok(UiIntent::CancelDecision {
                    decision_id: binding.id,
                    decision_revision: binding.revision,
                })
            }
            Kind::Teamwork(_) => {
                let Request::ManaPayment(request) = binding.request else {
                    return Err(INVALID);
                };
                if !(1..=2).contains(&request.teamwork_available) {
                    return Err(INVALID);
                }
                Ok(UiIntent::ChoosePayment {
                    assist_player: None,
                    assist_amount: None,
                    phyrexian_life: 0,
                    decision_id: binding.id,
                    decision_revision: binding.revision,
                    choice: mtg::PaymentChoiceKind::Teamwork as i32,
                    payment_offer_ids: Vec::new(),
                    counter_payments: Vec::new(),
                    floating_assignments: Vec::new(),
                    prospective_sources: Vec::new(),
                })
            }
            Kind::Bargain(_) => {
                let Request::ManaPayment(request) = binding.request else {
                    return Err(INVALID);
                };
                if request.bargain_available != 1 {
                    return Err(INVALID);
                }
                Ok(UiIntent::ChoosePayment {
                    assist_player: None,
                    assist_amount: None,
                    phyrexian_life: 0,
                    decision_id: binding.id,
                    decision_revision: binding.revision,
                    choice: mtg::PaymentChoiceKind::Bargain as i32,
                    payment_offer_ids: Vec::new(),
                    counter_payments: Vec::new(),
                    floating_assignments: Vec::new(),
                    prospective_sources: Vec::new(),
                })
            }
            Kind::Kick(_) => {
                let Request::ManaPayment(request) = binding.request else {
                    return Err(INVALID);
                };
                if !request.kicker_available {
                    return Err(INVALID);
                }
                Ok(UiIntent::ChoosePayment {
                    assist_player: None,
                    assist_amount: None,
                    phyrexian_life: 0,
                    decision_id: binding.id,
                    decision_revision: binding.revision,
                    choice: mtg::PaymentChoiceKind::Kick as i32,
                    payment_offer_ids: Vec::new(),
                    counter_payments: Vec::new(),
                    floating_assignments: Vec::new(),
                    prospective_sources: Vec::new(),
                })
            }
            Kind::KickSecond(_) => {
                let Request::ManaPayment(request) = binding.request else {
                    return Err(INVALID);
                };
                if !request.second_kicker_available {
                    return Err(INVALID);
                }
                Ok(UiIntent::ChoosePayment {
                    assist_player: None,
                    assist_amount: None,
                    phyrexian_life: 0,
                    decision_id: binding.id,
                    decision_revision: binding.revision,
                    choice: mtg::PaymentChoiceKind::KickSecond as i32,
                    payment_offer_ids: Vec::new(),
                    counter_payments: Vec::new(),
                    floating_assignments: Vec::new(),
                    prospective_sources: Vec::new(),
                })
            }
            Kind::Replicate(ability) => {
                let Request::ManaPayment(request) = binding.request else {
                    return Err(INVALID);
                };
                if !request.replicate_available.contains(&ability) {
                    return Err(INVALID);
                }
                Ok(UiIntent::ChoosePayment {
                    assist_player: None,
                    assist_amount: None,
                    phyrexian_life: 0,
                    decision_id: binding.id,
                    decision_revision: binding.revision,
                    choice: mtg::PaymentChoiceKind::Replicate as i32,
                    payment_offer_ids: vec![u64::from(ability)],
                    counter_payments: Vec::new(),
                    floating_assignments: Vec::new(),
                    prospective_sources: Vec::new(),
                })
            }
            Kind::ChooseProliferate(value) => {
                let Request::Proliferate(request) = binding.request else {
                    return Err(INVALID);
                };
                bounded(value.objects.len())?;
                bounded(value.players.len())?;
                if value.objects.iter().collect::<BTreeSet<_>>().len() != value.objects.len()
                    || value.players.iter().collect::<BTreeSet<_>>().len() != value.players.len()
                    || !value
                        .objects
                        .iter()
                        .all(|h| request.permanents.iter().any(|v| v.value == *h))
                    || !value
                        .players
                        .iter()
                        .all(|p| request.players.iter().any(|v| v.value == *p))
                {
                    return Err(INVALID);
                }
                Ok(UiIntent::ChooseProliferate {
                    decision_id: binding.id,
                    decision_revision: binding.revision,
                    objects: value.objects,
                    players: value.players,
                })
            }
            Kind::Pay(selection) => {
                let Request::ManaPayment(request) = binding.request else {
                    return Err(INVALID);
                };
                let choice = match (selection.assist_player, selection.assist_amount) {
                    (Some(player), None)
                        if request.assist_players.iter().any(|p| p.value == player)
                            && selection.phyrexian_life == 0
                            && selection.sources.is_empty()
                            && selection.special_sources.is_empty()
                            && selection.floating.is_empty()
                            && selection.sacrifices.is_empty() =>
                    {
                        mtg::PaymentChoiceKind::Assist
                    }
                    (None, Some(amount))
                        if request
                            .assist_maximum
                            .is_some_and(|max| amount >= 0 && amount <= max)
                            && selection.phyrexian_life == 0
                            && selection.sacrifices.is_empty()
                            && selection.floating_assignments.is_empty() =>
                    {
                        mtg::PaymentChoiceKind::Contribute
                    }
                    (None, None) => {
                        if selection.phyrexian_life > 0 {
                            mtg::PaymentChoiceKind::PayPhyrexianLife
                        } else {
                            mtg::PaymentChoiceKind::Pay
                        }
                    }
                    _ => return Err(INVALID),
                };
                let (assist_player, assist_amount, phyrexian_life) = (
                    selection.assist_player,
                    selection.assist_amount,
                    selection.phyrexian_life,
                );
                let payment::PaymentOffers {
                    ids: payment_offer_ids,
                    counters: counter_payments,
                    floating_assignments,
                    prospective_sources,
                } = payment::offers(request, selection, battlefield)?;
                Ok(UiIntent::ChoosePayment {
                    assist_player,
                    assist_amount,
                    phyrexian_life,
                    decision_id: binding.id,
                    decision_revision: binding.revision,
                    choice: choice as i32,
                    payment_offer_ids,
                    counter_payments,
                    floating_assignments,
                    prospective_sources,
                })
            }
            Kind::ChooseTarget(_)
            | Kind::ChooseTargets(_)
            | Kind::ChooseVariables(_)
            | Kind::ChooseModes(_)
            | Kind::SelectCards(_)
            | Kind::OrderTriggers(_)
            | Kind::ChooseDiscardPlacement(_) => binding.structured(kind),
            Kind::ChooseTextWord(_)
            | Kind::ChooseComponentDefinition(_)
            | Kind::ChooseManaAbility(_)
            | Kind::ChooseScalar(_)
            | Kind::ChooseBoolean(_) => binding.semantic(kind),
            other => binding.simple(other),
        }
    }
}

struct Choice<'a> {
    id: u64,
    revision: u64,
    request: &'a Request,
}

impl Choice<'_> {
    fn simple(&self, kind: Kind) -> Result<UiIntent, KernelError> {
        let decision_id = self.id;
        let decision_revision = self.revision;
        Ok(match (kind, self.request) {
            (Kind::ChooseObject(object), Request::ObjectChoice(r))
                if r.candidates.iter().any(|c| c.value == object) =>
            {
                UiIntent::ChooseObject {
                    decision_id,
                    decision_revision,
                    object,
                }
            }
            (Kind::ChooseTappedState(a), Request::TapState(r))
                if r.target.as_ref().is_some_and(|h| h.value == a.target)
                    && r.options.contains(
                        &(if a.tapped {
                            mtg::TapState::Tapped
                        } else {
                            mtg::TapState::Untapped
                        } as i32),
                    ) =>
            {
                UiIntent::ChooseTappedState {
                    decision_id,
                    decision_revision,
                    tapped: a.tapped,
                }
            }
            (Kind::ChooseBasicLandType(land_type), Request::BasicLandType(r))
                if r.options.contains(&land_type) =>
            {
                UiIntent::ChooseBasicLandType {
                    decision_id,
                    decision_revision,
                    land_type,
                }
            }
            (Kind::ChooseDamageInterception(option_id), Request::DamageInterception(r))
                if r.options.iter().any(|o| o.option_id == option_id) =>
            {
                UiIntent::ChooseDamageInterception {
                    decision_id,
                    decision_revision,
                    option_id,
                }
            }
            (Kind::ChooseReplacement(option_id), Request::Replacement(r))
                if r.options.iter().any(|o| o.option_id == option_id) =>
            {
                UiIntent::ChooseReplacement {
                    decision_id,
                    decision_revision,
                    option_id,
                }
            }
            // Virtual payment parts belong only to search. Never stage partial
            // sources, sacrifices or floating mana through a public prompt.
            _ => return Err(INVALID),
        })
    }

    fn structured(&self, kind: Kind) -> Result<UiIntent, KernelError> {
        let decision_id = self.id;
        let decision_revision = self.revision;
        Ok(match (kind, self.request) {
            (Kind::ChooseTarget(target), Request::Targets(r)) => {
                let group = unique(r.groups.iter())?;
                self.targets(
                    r,
                    action::TargetGroupsAction {
                        groups: vec![action::TargetGroupSelection {
                            group: group.group_id.as_ref().ok_or(INVALID)?.value,
                            targets: vec![target],
                            divisions: Vec::new(),
                        }],
                    },
                )?
            }
            (Kind::ChooseTargets(groups), Request::Targets(r)) => self.targets(r, groups)?,
            (Kind::ChooseVariables(values), Request::Variables(r)) => {
                bounded(values.variables.len())?;
                let mut seen = BTreeSet::new();
                if values.variables.len() != r.variables.len()
                    || values.variables.iter().any(|v| {
                        !seen.insert(v.variable)
                            || !r.variables.iter().any(|c| {
                                c.variable.as_ref().is_some_and(|id| id.value == v.variable)
                                    && v.value >= c.minimum
                                    && v.value <= c.maximum
                            })
                    })
                {
                    return Err(INVALID);
                }
                UiIntent::ChooseVariables {
                    decision_id,
                    decision_revision,
                    variables: values
                        .variables
                        .into_iter()
                        .map(|v| VariableInput {
                            variable: v.variable,
                            value: v.value,
                        })
                        .collect(),
                }
            }
            (Kind::ChooseModes(values), Request::Modes(r)) => {
                bounded(values.modes.len())?;
                let count = u32::try_from(values.modes.len()).map_err(|_| INVALID)?;
                if count < r.minimum
                    || count > r.maximum
                    || values.modes.iter().any(|v| !r.modes.contains(v))
                    || !within_budget(r, &values.modes)
                    || (!r.allow_repetition
                        && values
                            .modes
                            .iter()
                            .enumerate()
                            .any(|(i, v)| values.modes[..i].contains(v)))
                {
                    return Err(INVALID);
                }
                UiIntent::ChooseModes {
                    decision_id,
                    decision_revision,
                    modes: values.modes,
                }
            }
            (Kind::SelectCards(values), Request::ObjectGroup(r)) => {
                bounded(values.cards.len())?;
                let count = u32::try_from(values.cards.len()).map_err(|_| INVALID)?;
                if count < r.minimum
                    || count > r.maximum
                    || !distinct_members(&values.cards, r.candidates.iter().map(|h| h.value))
                {
                    return Err(INVALID);
                }
                UiIntent::ChooseObjectGroup {
                    decision_id,
                    decision_revision,
                    objects: values.cards,
                }
            }
            (Kind::OrderTriggers(values), Request::TriggerOrder(r)) => {
                bounded(values.order.len())?;
                if values.order.len() != r.candidates.len()
                    || !distinct_members(&values.order, r.candidates.iter().map(|c| c.option_id))
                {
                    return Err(INVALID);
                }
                UiIntent::ChooseTriggerOrder {
                    decision_id,
                    decision_revision,
                    order: values.order,
                }
            }
            (Kind::ChooseDiscardPlacement(values), Request::DiscardPlacement(r)) => {
                bounded(values.cards.len())?;
                if !distinct_members(&values.cards, r.cards.iter().map(|h| h.value)) {
                    return Err(INVALID);
                }
                UiIntent::ChooseDiscardPlacement {
                    decision_id,
                    decision_revision,
                    library_top: values.cards,
                }
            }
            _ => return Err(INVALID),
        })
    }

    fn targets(
        &self,
        request: &mtg::TargetSelectionRequest,
        values: action::TargetGroupsAction,
    ) -> Result<UiIntent, KernelError> {
        bounded(
            values.groups.len() + values.groups.iter().map(|g| g.targets.len()).sum::<usize>(),
        )?;
        let mut seen = BTreeSet::new();
        if values.groups.len() != request.groups.len() {
            return Err(INVALID);
        }
        let groups =
            values
                .groups
                .into_iter()
                .map(|g| {
                    if !seen.insert(g.group) {
                        return Err(INVALID);
                    }
                    let offered =
                        unique(request.groups.iter().filter(|r| {
                            r.group_id.as_ref().is_some_and(|id| id.value == g.group)
                        }))?;
                    let count = u32::try_from(g.targets.len()).map_err(|_| INVALID)?;
                    if count < offered.minimum || count > offered.maximum {
                        return Err(INVALID);
                    }
                    match offered.division_total {
                        Some(total)
                            if g.divisions.len() == g.targets.len()
                                && g.divisions.iter().all(|part| *part > 0)
                                && g.divisions
                                    .iter()
                                    .try_fold(0_i64, |sum, part| sum.checked_add(*part))
                                    .is_some_and(|sum| {
                                        sum == total || offered.division_at_most && sum < total
                                    }) => {}
                        None if g.divisions.is_empty() => {}
                        _ => return Err(INVALID),
                    }
                    let mut selected = BTreeSet::new();
                    let targets = g
                        .targets
                        .into_iter()
                        .map(|t| {
                            let (target, key) = match t.kind.ok_or(INVALID)? {
                                action::simulation_target::Kind::Card(h) if h != 0 => {
                                    (TargetInput::Object(h), (1, h))
                                }
                                action::simulation_target::Kind::Player(p) if p != 0 => {
                                    (TargetInput::Player(p), (2, u64::from(p)))
                                }
                                _ => return Err(INVALID),
                            };
                            if (!offered.allow_repeated && !selected.insert(key))
                                || !offered.candidates.iter().any(|c| target_matches(c, key))
                            {
                                return Err(INVALID);
                            }
                            Ok(target)
                        })
                        .collect::<Result<_, _>>()?;
                    Ok(TargetGroupInput {
                        group_id: g.group,
                        targets,
                        divisions: g.divisions,
                    })
                })
                .collect::<Result<_, _>>()?;
        Ok(UiIntent::ChooseTargets {
            decision_id: self.id,
            decision_revision: self.revision,
            groups,
        })
    }

    fn semantic(&self, kind: Kind) -> Result<UiIntent, KernelError> {
        let decision_id = self.id;
        let decision_revision = self.revision;
        Ok(match (kind, self.request) {
            (Kind::ChooseManaAbility(a), Request::ManaAbility(r)) => {
                let offer = unique(r.sources.iter().filter(|s| payment::source_matches(s, &a)))?;
                UiIntent::ChooseManaAbility {
                    decision_id,
                    decision_revision,
                    offer_id: offer.offer_id.as_ref().ok_or(INVALID)?.value,
                }
            }
            (Kind::ChooseComponentDefinition(definition), Request::Component(r)) => {
                // Search treats copies of a definition as rules-equivalent.
                // Match its first-candidate policy within the already admitted
                // recipient ordinal domain, without reading a physical ID.
                let offer = r
                    .candidates
                    .iter()
                    .find(|c| c.definition.as_ref().is_some_and(|d| d.value == definition))
                    .ok_or(INVALID)?;
                if offer.choice_id == 0 || offer.component.is_some() {
                    return Err(INVALID);
                }
                UiIntent::ChooseComponent {
                    decision_id,
                    decision_revision,
                    component: offer.choice_id,
                }
            }
            (Kind::ChooseTextWord(a), Request::TextWordSubstitution(r)) => self.text_word(r, a)?,
            (Kind::ChooseScalar(value), Request::ValueChoice(r)) => self.scalar(r, value)?,
            (Kind::ChooseBoolean(value), Request::ValueChoice(r)) => self.scalar(
                r,
                mtg::DecisionValue {
                    kind: Some(mtg::decision_value::Kind::CardName(mtg::CardNameId {
                        value: if value {
                            vizier_protocol::BOOLEAN_TRUE_CARD_NAME
                        } else {
                            vizier_protocol::BOOLEAN_FALSE_CARD_NAME
                        },
                    })),
                },
            )?,
            _ => return Err(INVALID),
        })
    }

    fn scalar(
        &self,
        request: &mtg::ValueSelectionRequest,
        value: mtg::DecisionValue,
    ) -> Result<UiIntent, KernelError> {
        if !request.candidates.contains(&value) {
            return Err(INVALID);
        }
        let (domain, value) = crate::decision_value::domain_value(value).ok_or(INVALID)?;
        Ok(UiIntent::ChooseValue {
            decision_id: self.id,
            decision_revision: self.revision,
            domain: domain.into(),
            value,
        })
    }

    fn text_word(
        &self,
        request: &mtg::TextWordSubstitutionRequest,
        value: action::TextWordAction,
    ) -> Result<UiIntent, KernelError> {
        if request
            .target
            .as_ref()
            .is_none_or(|h| h.value != value.target)
        {
            return Err(INVALID);
        }
        let (domain, from, to, candidates) =
            match value.substitution.ok_or(INVALID)?.kind.ok_or(INVALID)? {
                mtg::text_word_substitution::Kind::BasicLandType(v) => (
                    mtg::TextWordDomain::BasicLandType,
                    v.from,
                    v.to,
                    &request.basic_land_type_options,
                ),
                mtg::text_word_substitution::Kind::Color(v) => (
                    mtg::TextWordDomain::Color,
                    v.from,
                    v.to,
                    &request.color_options,
                ),
            };
        let either = mtg::TextWordDomain::ColorOrBasicLandType as i32;
        if (request.domain != domain as i32 && request.domain != either)
            || from == to
            || !candidates.contains(&from)
            || !candidates.contains(&to)
        {
            return Err(INVALID);
        }
        Ok(UiIntent::ChooseTextWordSubstitution {
            decision_id: self.id,
            decision_revision: self.revision,
            domain: domain as i32,
            from,
            to,
        })
    }
}

fn distinct_members<T: Ord + Copy>(values: &[T], offered: impl Iterator<Item = T>) -> bool {
    let candidates = offered.collect::<BTreeSet<_>>();
    let mut seen = BTreeSet::new();
    values
        .iter()
        .all(|v| seen.insert(*v) && candidates.contains(v))
}

fn target_matches(target: &mtg::ViewerTarget, key: (u8, u64)) -> bool {
    match target.kind.as_ref() {
        Some(mtg::viewer_target::Kind::Object(h)) => key == (1, h.value),
        Some(mtg::viewer_target::Kind::Player(p)) => key == (2, u64::from(p.value)),
        _ => false,
    }
}

/// Whether the chosen modes are within the budget of the request.
fn within_budget(request: &mtg::ModeSelectionRequest, chosen: &[u32]) -> bool {
    request.budget.is_none_or(|budget| {
        chosen
            .iter()
            .try_fold(0_u32, |sum, mode| {
                let index = request.modes.iter().position(|value| value == mode)?;
                sum.checked_add(*request.weights.get(index)?)
            })
            .is_some_and(|sum| sum <= budget)
    })
}
