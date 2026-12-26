//! Interpret browser assertions whose vocabulary describes recipient-visible facts.
use super::{ComplianceError, Expectation, PlayerId, Result, Scenario, bot_id, step_name};
use vizier_magic::{
    CardPack, PlayerView, SemanticPendingSubject, VisibleActionKind, state::VariableId,
};

enum Observation<'a> {
    OpponentHand,
    HandTypeLine(&'a str),
    HandMorphActions(&'a str),
    TurnFaceUpActions,
    StackFaceDownName(&'a str),
    CumulativeManaActions(&'a str),
    ComparisonControlRules(&'a str),
    SourceRedirectRules(&'a str),
    SourceRedirectTarget,
    BattlefieldTypeLine { card: &'a str, own: bool },
    OwnActions,
    SelfPrevention { tooltip: bool },
    Stack,
    Over,
    AttackDeclaration,
    AttackLandCost,
    BlockDeclaration,
    BlockPayment { detail: bool },
    BlockTakeback,
    CombatControlFacts,
    MainPriority,
    BlockerPriority,
    ForcedBlock,
    OptionalUntap,
    Variable,
    Target,
    Division,
    DivisionDetail,
    PromptModes,
    ManaTriggerTitle,
    CasualtyVariableDetail,
    PrototypeMenu,
    ManaAssignmentMenu,
    GiftOffer { detail: bool },
    SpellCastingFacts { opponents: bool },
    DrawnCardLifeSettlement,
    AssistTitle,
    AssistDock,
    AssistDone,
    AssistCancel,
    Mana,
    SquadPayment,
    CounterCostTitle,
    CounterCostDetail,
    TextEdit { replacement: bool, detail: bool },
    RequiredManaAbility { detail: bool },
    DamageSource,
    DamageRedirection { detail: bool },
}

impl<'a> Observation<'a> {
    fn parse(check: &'a Expectation) -> Option<(PlayerId, Self)> {
        let (name, key) = check.key.strip_prefix("Client.")?.split_once('.')?;
        let kind = match key {
            "OpponentHand" => Self::OpponentHand,
            "Own" => Self::OwnActions,
            "Own.Tooltip" if check.value.contains(" prevent the next ") => {
                Self::SelfPrevention { tooltip: true }
            }
            "Facts"
                if check.value.contains(" prevent the next ")
                    && check.value.contains(" (on you)") =>
            {
                Self::SelfPrevention { tooltip: false }
            }
            "Stack" => Self::Stack,
            "Battlefield..Actions" => Self::TurnFaceUpActions,
            "Over" => Self::Over,
            key if key.starts_with("Hand.") && check.value.contains(" face down as a 2/2") => {
                Self::HandMorphActions(key.strip_prefix("Hand.")?.strip_suffix(".Actions")?)
            }
            key if key.starts_with("Stack.") && key.ends_with(".FaceDownName") => {
                Self::StackFaceDownName(key.strip_prefix("Stack.")?.strip_suffix(".FaceDownName")?)
            }
            "Prompt.Modes" => Self::PromptModes,
            "Mana" => Self::Mana,
            "Facts"
                if check
                    .value
                    .contains("You choose which creatures block this combat") =>
            {
                Self::CombatControlFacts
            }
            "Facts" | "OpponentFacts"
                if check.value.is_empty()
                    || check.value.ends_with(" can't cast spells this turn") =>
            {
                Self::SpellCastingFacts {
                    opponents: key == "OpponentFacts",
                }
            }
            "Prompt.Detail"
                if check.value.ends_with("sacrifice a land for each creature")
                    && check.value.contains(" can attack  ·  attacking Bot") =>
            {
                Self::AttackLandCost
            }
            "Prompt.Detail" if check.value.contains(" must block ") => Self::ForcedBlock,
            "Prompt.Detail"
                if check
                    .value
                    .starts_with("Creature to be dealt instead the next damage ") =>
            {
                Self::SourceRedirectTarget
            }
            "Prompt.Detail" if check.value.starts_with("They create a Treasure token ") => {
                Self::GiftOffer { detail: true }
            }
            "Menu" if check.value.contains(" prototyped as ") => Self::PrototypeMenu,
            "Menu" if check.value.starts_with("Spend {") => Self::ManaAssignmentMenu,
            "Prompt.Detail" if check.value.starts_with("X is the least power ") => {
                Self::CasualtyVariableDetail
            }
            "Dock" if check.value.contains("Ask for help") => Self::AssistDock,
            "Button.Done.Enabled" => Self::AssistDone,
            "Button.Cancel.Enabled" => Self::AssistCancel,
            "Prompt.Title" => match check.value.as_str() {
                value
                    if value.ends_with(": choose another player to help pay for it?")
                        || value.starts_with("Make mana for ")
                        || (value.starts_with("Help pay for ")
                            && value.ends_with(": make mana"))
                        || (value.starts_with("How much of the {")
                            && value.contains(" generic mana of ")) =>
                {
                    Self::AssistTitle
                }
                "Choose which type of mana to add" => Self::ManaTriggerTitle,
                "Declare attackers" => Self::AttackDeclaration,
                "Declare blockers" => Self::BlockDeclaration,
                value if value.starts_with("Pay {") && value.contains(" to block with ") => {
                    Self::BlockPayment { detail: false }
                }
                "Your first main phase" => Self::MainPriority,
                "Your declare blockers step" => Self::BlockerPriority,
                value if value.ends_with(": untap it during this untap step?") => {
                    Self::OptionalUntap
                }
                value if value.ends_with(": promise an opponent a Treasure?") => {
                    Self::GiftOffer { detail: false }
                }
                value if value.contains(" cards in your hand drawn this turn - ") => {
                    Self::DrawnCardLifeSettlement
                }
                value if value.ends_with(": have that damage dealt to you instead?") => {
                    Self::DamageRedirection { detail: false }
                }
                value if value.starts_with("Choose X for ") => Self::Variable,
                value if value.starts_with("Target for ") => Self::Target,
                value if value.starts_with("Divide ") && value.contains(" for ") => Self::Division,
                value if value.contains(": choose a ") && value.ends_with(" source of damage") => {
                    Self::DamageSource
                }
                value if value.starts_with("Pay squad for ") => Self::SquadPayment,
                value if value.starts_with("remove counters from ") => Self::CounterCostTitle,
                value if value.ends_with(": activate a mana ability") => {
                    Self::RequiredManaAbility { detail: false }
                }
                value
                    if value.ends_with(" word to replace")
                        || value.ends_with(" type to replace") =>
                {
                    Self::TextEdit {
                        replacement: false,
                        detail: false,
                    }
                }
                value
                    if value.ends_with(" word that replaces it")
                        || value.ends_with(" type that replaces it") =>
                {
                    Self::TextEdit {
                        replacement: true,
                        detail: false,
                    }
                }
                _ => return None,
            },
            "Prompt.Detail" if check.value.ends_with("Cancel declares blockers again") => {
                Self::BlockPayment { detail: true }
            }
            "Prompt.Detail" if check.value.starts_with("The blocks were taken back: ") => {
                Self::BlockTakeback
            }
            "Prompt.Detail"
                if check.value.starts_with("Click ")
                    && check.value.ends_with(" says to, so it can't be declined") =>
            {
                Self::RequiredManaAbility { detail: true }
            }
            "Prompt.Detail"
                if check.value == "Every instance of it in the target's text is replaced" =>
            {
                Self::TextEdit {
                    replacement: false,
                    detail: true,
                }
            }
            "Prompt.Detail"
                if check.value.starts_with("X = ") && check.value.contains(", so remove ") =>
            {
                Self::CounterCostDetail
            }
            "Prompt.Detail"
                if check.value.contains(" damage from ") && check.value.contains(" to your ") =>
            {
                Self::DamageRedirection { detail: true }
            }
            "Prompt.Detail" if check.value.contains(" damage divided as you choose ") => {
                Self::DivisionDetail
            }
            _ if check.value.contains(
                "that damage is dealt to target creature of an opponent's choice instead",
            ) =>
            {
                Self::SourceRedirectRules(key.strip_prefix("Battlefield.")?.strip_suffix(".Rules")?)
            }
            _ if check.value.contains(" control it for as long as ") => {
                Self::ComparisonControlRules(
                    key.strip_prefix("Battlefield.")?.strip_suffix(".Rules")?,
                )
            }
            _ if check
                .value
                .ends_with("(only for cumulative upkeep costs)...") =>
            {
                Self::CumulativeManaActions(
                    key.strip_prefix("Battlefield.")?.strip_suffix(".Actions")?,
                )
            }
            _ => {
                let card = key.strip_suffix(".TypeLine")?;
                if let Some(card) = card.strip_prefix("Hand.") {
                    Self::HandTypeLine(card)
                } else {
                    match card.split_once('.')? {
                        ("Battlefield", card) => Self::BattlefieldTypeLine { card, own: true },
                        ("OpponentBattlefield", card) => {
                            Self::BattlefieldTypeLine { card, own: false }
                        }
                        _ => return None,
                    }
                }
            }
        };
        Some((PlayerId(bot_id(name)? as u32), kind))
    }
}

pub(super) fn supports(expectation: &Expectation) -> bool {
    Observation::parse(expectation).is_some()
}

pub(super) fn observes_variable(expectation: &Expectation, subject: PlayerId) -> bool {
    matches!(Observation::parse(expectation), Some((viewer, Observation::Variable | Observation::CasualtyVariableDetail)) if viewer == subject)
}

pub(super) fn observes_assist_title(expectation: &Expectation, subject: PlayerId) -> bool {
    matches!(Observation::parse(expectation), Some((viewer, Observation::AssistTitle)) if viewer == subject)
}

pub(super) fn observes_modes(expectation: &Expectation, subject: PlayerId) -> bool {
    matches!(Observation::parse(expectation), Some((viewer, Observation::PromptModes)) if viewer == subject)
}

pub(super) fn observes_block_payment(expectation: &Expectation, subject: PlayerId) -> bool {
    matches!(Observation::parse(expectation), Some((viewer, Observation::BlockPayment { .. })) if viewer == subject)
}

pub(super) fn observes_blocker_priority(expectation: &Expectation, subject: PlayerId) -> bool {
    matches!(Observation::parse(expectation), Some((viewer, Observation::BlockerPriority)) if viewer == subject)
}

pub(super) fn read(scenario: &mut Scenario, expectation: &Expectation) -> Result<Option<String>> {
    let (player, observation) =
        Observation::parse(expectation).expect("validated client assertion");
    if let Observation::ManaAssignmentMenu = observation {
        return Ok(scenario
            .mana_assignment_menu
            .as_ref()
            .filter(|(authority, _)| *authority == player)
            .map(|(_, menu)| menu.clone()));
    }
    let declaring_attackers = matches!(
        observation,
        Observation::AttackDeclaration | Observation::AttackLandCost
    );
    if declaring_attackers
        || matches!(
            observation,
            Observation::OwnActions
                | Observation::TurnFaceUpActions
                | Observation::CounterCostTitle
                | Observation::CounterCostDetail
                | Observation::DamageRedirection { .. }
        )
    {
        finish_forced_priority(scenario, player, declaring_attackers)?;
    }
    if matches!(observation, Observation::AttackLandCost) {
        return super::combat::attack_land_cost_caption(scenario, player);
    }
    let pack = scenario.engine.card_pack().clone();
    let block_takeback = scenario.block_takeback;
    scenario.read_recipient(player, |recipient| {
        let view = recipient.view();
        let value = match observation {
            Observation::OpponentHand => {
                let mut names = recipient
                    .recipient()
                    .graph()
                    .visible_other_hands
                    .iter()
                    .map(|card| {
                        pack.name_for_definition(card.definition)
                            .ok_or_else(|| ComplianceError::fault("unknown disclosed hand card"))
                    })
                    .collect::<Result<Vec<_>>>()?;
                names.sort_unstable();
                if names.is_empty() && expectation.value == "(absent)" {
                    return Ok(None);
                }
                Some(names.join("; "))
            }
            Observation::HandTypeLine(card) => hand_type_line(recipient, &pack, card),
            Observation::HandMorphActions(card) => hand_morph_actions(recipient, &pack, card),
            Observation::TurnFaceUpActions => turn_face_up_actions(recipient, &pack),
            Observation::StackFaceDownName(card) => {
                let mut names = view.stack.iter().filter(|row| row.face_down)
                    .filter_map(|row| pack.name_for_definition(row.definition?))
                    .filter(|name| name.eq_ignore_ascii_case(card));
                names.next().filter(|_| names.next().is_none()).map(str::to_owned)
            }
            Observation::CumulativeManaActions(card) => super::payment::cumulative_mana_actions(recipient, &pack, card),
            Observation::BattlefieldTypeLine { card, own } => {
                battlefield_type_line(recipient, &pack, card, own)
            }
            Observation::OwnActions => Some(own_actions(recipient, &pack)),
            Observation::SelfPrevention { tooltip } => self_prevention_caption(recipient, &pack, tooltip),
            Observation::Stack => view
                .stack
                .iter()
                .rev()
                .map(|item| super::objects::stack_name(recipient, &pack, item))
                .collect::<Option<Vec<_>>>()
                .map(|names| names.join("; ")),
            Observation::Over => Some(view.terminal.is_some().to_string()),
            Observation::AttackLandCost => unreachable!("land cost quote handled above"),
            Observation::AttackDeclaration => view
                .actions
                .iter()
                .any(|action| action.kind == VisibleActionKind::DeclareAttackers)
                .then(|| "Declare attackers".to_owned()),
            Observation::BlockDeclaration => view.actions.iter()
                .any(|action| action.kind == VisibleActionKind::DeclareBlockers)
                .then(|| "Declare blockers".to_owned()),
            Observation::BlockPayment { detail } => super::combat::block_payment_caption(recipient, &pack, detail),
            Observation::BlockTakeback => block_takeback.and_then(|takeback| takeback.caption(view)),
            Observation::CombatControlFacts => combat_control_facts(recipient, &pack),
            Observation::MainPriority => {
                active_priority(recipient, "Main1").then(|| "Your first main phase".to_owned())
            }
            Observation::ForcedBlock => forced_block_caption(recipient, &pack),
            Observation::ComparisonControlRules(card) => comparison_control_rules(recipient, &pack, card),
            Observation::SourceRedirectRules(card) => source_redirect_rules(recipient, &pack, card),
            Observation::SourceRedirectTarget => source_redirect_target(recipient, &pack),
            Observation::OptionalUntap => {
                let pending = recipient.recipient().graph().pending_optional_untap.as_ref();
                pending.filter(|pending| pending.decision_player == player)
                    .and_then(|pending| battlefield_name(recipient, &pack, pending.target.0))
                    .map(|name| format!("{name}: untap it during this untap step?"))
            }
            Observation::BlockerPriority => active_priority(recipient, "Blockers")
                .then(|| "Your declare blockers step".to_owned()),
            Observation::Variable => view
                .variable
                .as_ref()
                .filter(|variable| variable.variables.iter().any(|var| var.id == VariableId(0)))
                .and_then(|_| variable_source_name(recipient, &pack))
                .map(|name| format!("Choose X for {name}")),
            Observation::CasualtyVariableDetail => casualty_variable_detail(recipient, &pack),
            Observation::PrototypeMenu => prototype_menu(recipient, &pack, None),
            Observation::ManaAssignmentMenu => unreachable!("a retained menu is read above"),
            Observation::GiftOffer { detail } => gift_offer(recipient, &pack, detail),
            Observation::SpellCastingFacts { opponents } => Some(spell_casting_facts(recipient, opponents)),
            Observation::DrawnCardLifeSettlement => drawn_card_life_prompt(recipient, &pack),
            Observation::AssistTitle | Observation::AssistDock | Observation::AssistDone
            | Observation::AssistCancel => assist_caption(recipient, &observation),
            Observation::Mana => mana_caption(recipient, &pack),
            Observation::Target => view
                .decision
                .as_ref()
                .and_then(|_| source_name(recipient, &pack))
                .map(|name| format!("Target for {name}")),
            Observation::Division => view
                .decision
                .as_ref()
                .and_then(|decision| {
                    decision
                        .groups
                        .iter()
                        .find_map(|group| group.division_total)
                })
                .zip(source_name(recipient, &pack))
                .map(|(amount, name)| format!("Divide {amount} for {name}")),
            Observation::DivisionDetail => {
                let group = view.decision.as_ref().and_then(|decision| match decision.groups.as_slice() {
                    [group] if group.minimum == 0 && group.maximum > 1 => Some(group),
                    _ => None,
                });
                group.and_then(|group| group.division_total)
                    .zip(source_name(recipient, &pack))
                    .map(|(amount, name)| format!(
                        "{name} deals {amount} damage divided as you choose among any number of targets.  \
                         ·  0 of {amount} assigned, among 0 targets  ·  or no target at all  \
                         ·  click a card to add one, or use its − and +"
                    ))
            }
            Observation::ManaTriggerTitle => view.mode.as_ref().and_then(|mode| {
                recipient.recipient().graph().pending_modes.as_ref()?
                    .mana_ability.as_ref()?.next_mana_trigger?;
                Some(mode.prompt.clone())
            }),
            Observation::PromptModes => view.mode.as_ref().and_then(|mode| {
                mode.modes.iter().map(|id| mode.labels.get(&id.0).map(String::as_str))
                    .collect::<Option<Vec<_>>>()
                    .map(|labels| labels.join("; "))
            }),
            Observation::DamageRedirection { detail } => redirection_caption(recipient, &pack, detail),
            Observation::DamageSource => view
                .object_choice
                .as_ref()
                .and_then(|choice| choice.prompt.strip_prefix("Choose a "))
                .and_then(|text| text.strip_suffix(" source of damage"))
                .zip(source_name(recipient, &pack))
                .map(|(quality, name)| format!("{name}: choose a {quality} source of damage")),
            Observation::RequiredManaAbility { detail } => {
                required_mana_prompt(recipient, &pack, detail)
            }
            Observation::TextEdit {
                replacement: false,
                detail,
            } => text_edit_prompt(recipient, &pack, false, detail),
            Observation::TextEdit {
                replacement: true, ..
            } => None,
            Observation::SquadPayment => {
                squad_payment_source(recipient, &pack).map(|name| format!("Pay squad for {name}?"))
            }
            Observation::CounterCostTitle | Observation::CounterCostDetail => {
                counter_cost_prompt(recipient, &pack, &observation)
            }
        };
        Ok(value)
    })?
}

fn assist_caption(recipient: &PlayerView, observation: &Observation<'_>) -> Option<String> {
    let payment = recipient.view().payment.as_ref()?;
    let pending = recipient.recipient().graph().pending_payment.as_ref()?;
    let invitation = !payment.assist_players.is_empty();
    let windows = pending.assist_mana_windows.as_ref();
    if !invitation && windows.is_none() {
        return None;
    }
    match observation {
        Observation::AssistTitle => Some(payment.prompt.clone()),
        Observation::AssistDock if invitation => Some(
            if payment.cancelable {
                "Ask for help; Pay it yourself; Cancel"
            } else {
                "Ask for help; Pay it yourself"
            }
            .to_owned(),
        ),
        Observation::AssistDone => Some(
            if windows.is_some_and(|window| window.caster.is_none()) {
                "true"
            } else {
                "absent"
            }
            .to_owned(),
        ),
        Observation::AssistCancel => {
            Some(if payment.cancelable { "true" } else { "absent" }.to_owned())
        }
        _ => None,
    }
}

// The Cantrip host automatically passes a response window with no useful
// offer. Settle just those passes, and leave a meaningful opponent window
// open even when the observer expects an action.
fn finish_forced_priority(
    scenario: &mut Scenario,
    viewer: PlayerId,
    declaring_attackers: bool,
) -> Result<()> {
    for _ in scenario.seats {
        let Some(holder) = scenario.read(viewer, |view| {
            let entering_combat = declaring_attackers
                && view.turn.active_player == Some(viewer)
                && view.turn.step == Some(vizier_magic::state::StepKind::BeginningOfCombat);
            (view.priority.stack_size != 0 || entering_combat)
                .then_some(view.priority.holder)
                .flatten()
                .filter(|holder| *holder != viewer)
        })?
        else {
            break;
        };
        let must_pass = scenario.read(holder, |view| {
            !view.priority.has_useful_actions
                && view
                    .actions
                    .iter()
                    .any(|offer| offer.kind == VisibleActionKind::PassPriority)
        })?;
        if !must_pass {
            break;
        }
        scenario.commit(holder, vizier_magic::MagicCommand::PassPriority)?;
    }
    Ok(())
}

fn active_priority(recipient: &PlayerView, step: &str) -> bool {
    let view = recipient.view();
    view.turn.active_player == Some(view.viewer)
        && view.priority.holder == Some(view.viewer)
        && step_name(&view.turn) == step
        && super::choices::decision_shape(view).is_none()
}

fn source_name<'a>(recipient: &PlayerView, pack: &'a CardPack) -> Option<&'a str> {
    pack.name_for_definition(recipient.view().decision_source.as_ref()?.definition)
}

fn required_mana_prompt(recipient: &PlayerView, pack: &CardPack, detail: bool) -> Option<String> {
    let decision = recipient.view().mana_ability.as_ref()?;
    let name = source_name(recipient, pack)?;
    if !detail {
        return Some(format!("{name}: activate a mana ability"));
    }
    let mut names = Vec::new();
    for offer in &decision.sources {
        let reference = vizier_magic::SemanticObjectReference::Present(
            vizier_magic::AnalysisHandle(offer.source?),
        );
        let source = super::objects::semantic_source_name(recipient, pack, reference)?;
        if !names.contains(&source) {
            names.push(source);
        }
    }
    let which = match names.as_slice() {
        [] => return None,
        [only] => (*only).to_owned(),
        _ => format!("one of {}", names.join(", ")),
    };
    Some(format!(
        "Click {which}  ·  {name} says to, so it can't be declined"
    ))
}

fn text_edit_prompt(
    recipient: &PlayerView,
    pack: &CardPack,
    replacement: bool,
    detail: bool,
) -> Option<String> {
    use vizier_content_magic::TextWordDomain;

    let decision = recipient.view().text_word.as_ref()?;
    if detail {
        return Some("Every instance of it in the target's text is replaced".to_owned());
    }
    let source = source_name(recipient, pack)?;
    let word = match decision.domain {
        TextWordDomain::Color => "color word",
        TextWordDomain::BasicLandType => "basic land type",
        TextWordDomain::ColorOrBasicLandType => "color word or basic land type",
    };
    let phase = if replacement {
        "that replaces it"
    } else {
        "to replace"
    };
    Some(format!("{source}: choose the {word} {phase}"))
}

/// Vizier applies the requested word pair atomically. The adapter can
/// observe the second leg only after entering a valid first word.
pub(super) fn check_text_edit_replacement(
    scenario: &mut Scenario,
    expectation: &Expectation,
    actor: PlayerId,
) -> Result<bool> {
    if !matches!(Observation::parse(expectation),
        Some((viewer, Observation::TextEdit { replacement: true, .. })) if viewer == actor)
    {
        return Ok(false);
    }
    let pack = scenario.engine.card_pack().clone();
    let actual = scenario
        .read_recipient(actor, |recipient| {
            text_edit_prompt(recipient, &pack, true, false)
        })?
        .ok_or_else(|| ComplianceError::invalid("no live replacement-word decision"))?;
    if (actual == expectation.value) == expectation.negated {
        return Err(ComplianceError::invalid(format!(
            "expected {expectation}, observed {actual:?}"
        )));
    }
    Ok(true)
}

fn squad_payment_source<'a>(recipient: &PlayerView, pack: &'a CardPack) -> Option<&'a str> {
    use vizier_content_magic::TriggerCapture;

    let [ability] = recipient
        .view()
        .payment
        .as_ref()?
        .replicate_available
        .as_slice()
    else {
        return None;
    };
    let [TriggerCapture::SquadPayments(_)] = pack
        .catalog()
        .ability(*ability)?
        .trigger
        .as_ref()?
        .captures
        .as_slice()
    else {
        return None;
    };
    let graph = recipient.recipient().graph();
    let SemanticPendingSubject::Cast(source) = graph.pending_payment.as_ref()?.subject else {
        return None;
    };
    let card = graph
        .recipient_hand
        .iter()
        .find(|card| card.handle == source)?;
    pack.name_for_definition(card.definition)
}

fn counter_cost_prompt(
    recipient: &PlayerView,
    pack: &CardPack,
    observation: &Observation<'_>,
) -> Option<String> {
    use vizier_magic::SemanticObjectReference;

    let (_, variable, kind) = super::payment::optional_source_counter_payment(recipient, pack)?;
    let graph = recipient.recipient().graph();
    let SemanticPendingSubject::ResolutionAbility(source) =
        graph.pending_variables.as_ref()?.subject
    else {
        return None;
    };
    let name = source_name(recipient, pack).or_else(|| {
        super::objects::semantic_source_name(
            recipient,
            pack,
            SemanticObjectReference::Present(source),
        )
    })?;
    if matches!(observation, Observation::CounterCostTitle) {
        return Some(format!("remove counters from {name}?"));
    }

    // An unanswered optional count starts at its minimum. The subsequent
    // PayCost(X: ...) action sets the elected value and pays it.
    let amount = variable.minimum.get();
    let counter = kind.source_name();
    let plural = if amount == 1 { "" } else { "s" };
    Some(format!(
        "X = {amount}, so remove {amount} {counter} counter{plural} from {name}  ·  − and + change X"
    ))
}

fn gift_offer(recipient: &PlayerView, pack: &CardPack, detail: bool) -> Option<String> {
    let graph = recipient.recipient().graph();
    let pending = graph.pending_targets.as_ref()?;
    if pending.purpose != vizier_magic::SemanticTargetChoicePurpose::Gift {
        return None;
    }
    let SemanticPendingSubject::Cast(handle) = pending.subject else {
        return None;
    };
    let card = graph
        .recipient_hand
        .iter()
        .find(|card| card.handle == handle)?
        .definition;
    if pack.default_face(card)?.gift != Some(vizier_content_magic::GiftKind::Treasure) {
        return None;
    }
    if detail {
        Some("They create a Treasure token before the spell's other effects, and the card does more if you do".to_owned())
    } else {
        Some(format!(
            "{}: promise an opponent a Treasure?",
            pack.name_for_definition(card)?
        ))
    }
}

fn spell_casting_facts(recipient: &PlayerView, opponents: bool) -> String {
    use vizier_magic::state::{EffectKind, RuleQueryKind, RuleTag};
    let graph = recipient.recipient().graph();
    if graph.effects.iter().any(|effect| {
        matches!(
            &effect.kind, EffectKind::Query(rule)
                if rule.kind == RuleQueryKind::Restriction && rule.query == RuleTag(66)
        )
    }) {
        let subject = if opponents { "They" } else { "You" };
        format!("{subject} can't cast spells this turn")
    } else {
        String::new()
    }
}

fn battlefield_name<'a>(
    recipient: &PlayerView,
    pack: &'a CardPack,
    handle: u64,
) -> Option<std::borrow::Cow<'a, str>> {
    let object = recipient
        .view()
        .battlefield
        .iter()
        .find(|object| object.handle == handle)?;
    super::permanent_name(recipient, pack, object)
}

fn forced_block_caption(recipient: &PlayerView, pack: &CardPack) -> Option<String> {
    let choice = recipient
        .view()
        .actions
        .iter()
        .find(|offer| offer.kind == VisibleActionKind::DeclareBlockers)?
        .preview
        .as_ref()?;
    let mut forced = choice.blocks.iter().filter(|row| row.required_count > 0);
    let blocker = forced.next()?;
    let [group] = blocker.groups.as_slice() else {
        return None;
    };
    // A single required group and a single attacker give an unambiguous
    // requirement. A joint restriction can have several valid assignments.
    if forced.next().is_some() || group.members.as_slice() != [group.attacker] {
        return None;
    }
    let blocker = battlefield_name(recipient, pack, blocker.blocker)?;
    let attacker = battlefield_name(recipient, pack, group.attacker)?;
    Some(format!("{blocker} must block {attacker}"))
}

fn combat_control_facts(recipient: &PlayerView, pack: &CardPack) -> Option<String> {
    use vizier_magic::state::{Duration, EffectKind, RuleQueryKind, RuleTag, TypedValue};
    use vizier_rules::{ActionKind, Capability};

    let graph = recipient.recipient().graph();
    graph.combat.as_ref()?;
    let in_combat = |effect: &vizier_magic::SemanticEffectState| matches!(effect.duration, Duration::UntilEndOfCombat(turn) if turn.turn == graph.turn.turn);
    let block = graph.effects.iter().rev().find(|effect| {
        in_combat(effect)
            && matches!(&effect.kind, EffectKind::Query(query)
                if query.kind == RuleQueryKind::Permission && query.query == RuleTag(57))
    })?;
    if block.captured.as_slice() != [TypedValue::Player(graph.viewer)] {
        return None;
    }
    let turn_trigger = graph.effects.iter().any(|effect| {
        in_combat(effect) && effect.source == block.source
            && matches!(&effect.kind, EffectKind::DelayedTrigger(delay)
                if delay.event_kind == RuleTag(603_016)
                    && pack.catalog().ability(delay.ability)
                        .and_then(|ability| pack.catalog().program(ability.programs.resolution?))
                        .is_some_and(|program| program.required_capabilities.contains(&Capability::CoreAction(ActionKind::ChangeCombatMembership))))
    });
    if !turn_trigger {
        return None;
    }
    let name = super::objects::effect_source_name(recipient, pack, block.id)?;
    Some(format!(
        "{name}: You choose which creatures block this combat and how those creatures block; {name}: Whenever a creature attacks and isn't blocked this combat, untap it and remove it from combat"
    ))
}

fn source_redirect_target(recipient: &PlayerView, pack: &CardPack) -> Option<String> {
    use vizier_content_magic::TargetChooser;
    use vizier_magic::{SemanticPendingSubject, VisiblePermanentDefinition, VisibleTarget};
    use vizier_rules::{ActionKind, Capability};

    let view = recipient.view();
    let pending = recipient.recipient().graph().pending_targets.as_ref()?;
    let SemanticPendingSubject::ActivatedAbility {
        source,
        ability_ordinal,
    } = pending.subject
    else {
        return None;
    };
    let source = view.battlefield.iter().find(|row| row.handle == source.0)?;
    let VisiblePermanentDefinition::Card(card) = source.definition else {
        return None;
    };
    let ability = pack
        .abilities(card)
        .into_iter()
        .find(|ability| ability.ordinal == ability_ordinal)?;
    let program = pack.catalog().program(ability.programs.resolution?)?;
    if !program
        .required_capabilities
        .contains(&Capability::CoreAction(
            ActionKind::CreateChosenSourceDamageRedirection,
        ))
        || !matches!(ability.targets.as_slice(), [group] if group.chooser == TargetChooser::OpponentChosenByAbilityController)
        || source.controller == view.viewer
    {
        return None;
    }
    let decision = view.decision.as_ref()?;
    let [group] = decision.groups.as_slice() else {
        return None;
    };
    if decision.authority != view.viewer
        || group.maximum != 1
        || !group
            .candidates
            .iter()
            .all(|entry| matches!(entry, VisibleTarget::Handle(_)))
    {
        return None;
    }
    let count = group.candidates.len();
    Some(format!(
        "Creature to be dealt instead the next damage to the activating player from a source they choose  ·  {count} possible targets"
    ))
}

fn source_redirect_rules(recipient: &PlayerView, pack: &CardPack, card: &str) -> Option<String> {
    use vizier_magic::{
        AnalysisHandle, SemanticObjectReference,
        state::{
            CHOSEN_SOURCE_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE, Duration, EffectKind, TypedValue,
        },
    };

    let spec = super::ObjectSpec::parse(card);
    let objects =
        super::matching_permanents(recipient, pack, spec.name, Some(recipient.view().viewer))
            .collect::<Vec<_>>();
    let object = super::pick(&objects, spec.copy)?;
    let reference = SemanticObjectReference::Present(AnalysisHandle(object.handle));
    let graph = recipient.recipient().graph();
    let effect = graph.effects.iter().find(|effect| {
        matches!(&effect.kind, EffectKind::Replacement(replacement)
            if replacement.predicate == Some(CHOSEN_SOURCE_DAMAGE_REDIRECTION_TO_TARGET_PREDICATE)
                && replacement.remaining.is_some_and(|remaining| remaining.get() == 1))
            && matches!(effect.duration, Duration::UntilEndOfTurn(_))
            && matches!(effect.captured.as_slice(),
                [TypedValue::Player(_), TypedValue::Object(source), TypedValue::Object(target)]
                    if *source == reference || *target == reference)
    })?;
    let source = super::objects::effect_source_name(recipient, pack, effect.id)?;
    Some(format!(
        "The next time a source of your choice would deal damage to you this turn, that damage is dealt to target creature of an opponent's choice instead ({source})."
    ))
}

fn comparison_control_rules(recipient: &PlayerView, pack: &CardPack, card: &str) -> Option<String> {
    use vizier_content_magic::{ReminderPolicy, RulesTextRenderer};
    use vizier_magic::{
        AnalysisHandle, SemanticObjectReference,
        state::{ContinuousLayer, Duration, EffectKind, TypedValue},
    };
    use vizier_rules::{
        DurationCharacteristic::Power, DurationComparison::LessThanOrEqual, DurationCondition,
        DurationObject,
    };

    let viewer = recipient.view().viewer;
    let graph = recipient.recipient().graph();
    let spec = super::ObjectSpec::parse(card);
    let objects =
        super::matching_permanents(recipient, pack, spec.name, Some(viewer)).collect::<Vec<_>>();
    let target = super::pick(&objects, spec.copy)?;
    let reference = SemanticObjectReference::Present(AnalysisHandle(target.handle));
    let current = super::facts::semantic_permanent(recipient, target)?;
    if !current.text_substitutions.is_empty() {
        return None;
    }
    let controller = graph.effects.iter().find_map(|effect| {
        let Duration::WhileSourceRemainsTapped {
            source: SemanticObjectReference::Present(source),
            tap_state_epoch,
        } = effect.duration
        else {
            return None;
        };
        let EffectKind::Continuous(continuous) = &effect.kind else {
            return None;
        };
        let [part] = continuous.parts.as_slice() else {
            return None;
        };
        if part.layer != ContinuousLayer::Control
            || part.captures(&effect.captured)
                != Some(&[TypedValue::Object(reference), TypedValue::Player(viewer)])
            || continuous.duration_conditions.as_slice()
                != [
                    DurationCondition::ObjectIsTapped {
                        object: DurationObject::Source,
                    },
                    DurationCondition::CompareCharacteristics {
                        left_object: DurationObject::Affected,
                        left: Power,
                        comparison: LessThanOrEqual,
                        right_object: DurationObject::Source,
                        right: Power,
                    },
                ]
        {
            return None;
        }
        let source_state = graph
            .battlefield
            .iter()
            .find(|row| row.handle == source)?
            .permanent
            .as_ref()?;
        let row = recipient
            .view()
            .battlefield
            .iter()
            .find(|row| row.handle == source.0)?;
        (row.tapped
            && source_state.tap_state_epoch == tap_state_epoch
            && target.power? <= row.power?)
            .then_some(row.handle)
    })?;
    let source = battlefield_name(recipient, pack, controller)?;
    let catalog = pack.catalog();
    let report = RulesTextRenderer::new(catalog, ReminderPolicy::None).render_current(
        current.name,
        current.abilities.as_slice(),
        current.keywords.as_slice(),
        &[],
    );
    if !report.is_complete() {
        return None;
    }
    let rules = report.plain_text(catalog).ok()?.replace('\n', " / ");
    Some(format!(
        "{rules} / You control it for as long as {source} remains tapped and its power remains less than or equal to {source}'s power ({source})."
    ))
}

fn drawn_card_life_prompt(recipient: &PlayerView, pack: &CardPack) -> Option<String> {
    use vizier_rules::{ActionKind, Operation};
    let graph = recipient.recipient().graph();
    let pending = graph.pending_object_group.as_ref()?;
    let id = super::choices::resolving_trigger_ability(recipient, Some(pending.subject))?;
    let program = pack
        .catalog()
        .program(pack.catalog().ability(id)?.programs.resolution?)?;
    let [
        Operation::ConstInt { out: draw, .. },
        Operation::ConstInt {
            out: choose,
            value: count,
        },
        Operation::ConstInt {
            out: life,
            value: amount,
        },
        Operation::ApplyAction {
            kind: ActionKind::ThisTurnDrawnCardsLifeSettlement,
            inputs,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if !matches!(inputs.as_slice(), [_, draws, cards, price] if draws == draw && cards == choose && price == life)
    {
        return None;
    }
    let name = source_name(recipient, pack)?;
    Some(format!(
        "{name}: choose {count} cards in your hand drawn this turn - for each, pay {amount} life or put it on top of your library"
    ))
}

fn mana_caption(recipient: &PlayerView, pack: &CardPack) -> Option<String> {
    use std::collections::BTreeMap;
    use vizier_content_magic::ManaSpendRestrictionDefinition as Restriction;
    let graph = recipient.recipient().graph();
    let player = graph
        .players
        .iter()
        .find(|player| player.id == graph.viewer)?;
    if player.unlimited_mana {
        return None;
    }
    let mut counts = BTreeMap::<_, i64>::new();
    let mut linked = BTreeMap::<_, i64>::new();
    for unit in &player.mana {
        if let Some(restriction) = &unit.cast_only {
            let name = super::objects::semantic_source_name(recipient, pack, restriction.spell?)?;
            *linked.entry((name, unit.kind)).or_default() += unit.amount.get();
            continue;
        }
        let restriction = match unit.restrictions.as_slice() {
            [] => "",
            [restriction] if restriction.definition() == Some(Restriction::cumulative_upkeep()) => {
                " (cumulative upkeep)"
            }
            _ => return None,
        };
        *counts.entry((unit.kind, restriction)).or_default() += unit.amount.get();
    }
    let mut labels = Vec::new();
    for (kind, name, _) in super::MANA_KINDS {
        labels.extend(
            counts
                .iter()
                .filter(|((entry_kind, _), _)| *entry_kind == kind)
                .map(|((_, restriction), count)| format!("{count} {name}{restriction}")),
        );
    }
    for ((card, kind), count) in linked {
        let (_, kind, _) = super::MANA_KINDS
            .iter()
            .find(|(entry, _, _)| *entry == kind)?;
        labels.push(format!("{count} {kind} (only {card})"));
    }
    Some(labels.join("; "))
}

fn redirection_caption(recipient: &PlayerView, pack: &CardPack, detail: bool) -> Option<String> {
    use vizier_magic::{
        DamageInterceptionKind, SemanticDamageOrderSubject, SemanticObjectReference,
        SemanticReferenceTarget,
    };

    let view = recipient.view();
    let graph = recipient.recipient().graph();
    let pending = graph.pending_damage_order.as_ref()?;
    let SemanticDamageOrderSubject::Spell(spell) = pending.subject else {
        return None;
    };
    let SemanticReferenceTarget::Object(SemanticObjectReference::Present(affected)) =
        pending.affected
    else {
        return None;
    };
    let amount = pending.incoming_spell_damage?;
    let redirect = view
        .damage_order
        .as_ref()?
        .options
        .iter()
        .find(|option| option.kind == DamageInterceptionKind::Redirection)?;
    let effect = pack.name_for_definition(redirect.source_definition?)?;
    if !detail {
        return Some(format!("{effect}: have that damage dealt to you instead?"));
    }
    let stack = view.stack.iter().find(|row| row.handle == spell.0)?;
    let source = super::objects::stack_name(recipient, pack, stack)?;
    let target = view
        .battlefield
        .iter()
        .find(|row| row.handle == affected.0)?;
    let card = super::objects::permanent_name(recipient, pack, target)?;
    let holder = if target.controller == view.viewer {
        "your"
    } else {
        "your opponent's"
    };
    Some(format!("{amount} damage from {source} to {holder} {card}"))
}

fn printed_cost(pack: &CardPack, cost: vizier_content_magic::CostExprId) -> Option<String> {
    Some(
        pack.catalog()
            .cost(cost)?
            .symbols
            .iter()
            .map(vizier_content_magic::mana_symbol_text)
            .collect::<String>(),
    )
}

fn casualty_variable_detail(recipient: &PlayerView, pack: &CardPack) -> Option<String> {
    let graph = recipient.recipient().graph();
    let pending = graph.pending_variables.as_ref()?;
    let SemanticPendingSubject::Cast(source) = pending.subject else {
        return None;
    };
    let card = graph
        .recipient_hand
        .iter()
        .find(|card| card.handle == source)?;
    let face = pack.default_face(card.definition)?;
    if !pending
        .variables
        .iter()
        .any(|variable| variable.id == VariableId(0))
        || !pending
            .announcement
            .choices
            .as_ref()?
            .casualty_paid
            .is_paid()
        || !pack.abilities(card.definition).iter().any(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                matches!(
                trigger.intervening_condition.as_ref(),
                Some(vizier_content_magic::TriggerConditionDefinition::SourceCasualtyVariablePaid)
            )
            })
        })
    {
        return None;
    }
    let cost = printed_cost(pack, face.mana_cost)?;
    Some(format!(
        "X is the least power of the creature you sacrifice  ·  {cost} in all  ·  targets and paying come next"
    ))
}

fn prototype_menu(recipient: &PlayerView, pack: &CardPack, source: Option<u64>) -> Option<String> {
    use vizier_content_magic::NumberExpr;
    let view = recipient.view();
    let mut options = recipient
        .recipient()
        .graph()
        .recipient_hand
        .iter()
        .filter_map(|card| {
            if source.is_some_and(|source| source != card.handle.0) {
                return None;
            }
            let face = vizier_content_magic::prototype_face(pack.catalog(), card.definition)?;
            let offered = |kind| {
                view.actions
                    .iter()
                    .any(|offer| offer.source == Some(card.handle.0) && offer.kind == kind)
            };
            if !offered(VisibleActionKind::CastSpell) || !offered(VisibleActionKind::PlayBackFace) {
                return None;
            }
            let (NumberExpr::Constant(power), NumberExpr::Constant(toughness)) =
                (face.power.as_ref()?, face.toughness.as_ref()?)
            else {
                return None;
            };
            let name = pack.name_for_definition(card.definition)?;
            let cost = printed_cost(pack, face.mana_cost)?;
            Some(format!(
                "Cast {name}; Cast {name} prototyped as a {power}/{toughness} for {cost}"
            ))
        });
    let menu = options.next()?;
    options.next().is_none().then_some(menu)
}

pub(super) fn check_prototype_menu(
    scenario: &mut Scenario,
    expectation: &Expectation,
    actor: PlayerId,
    source: u64,
) -> Result<bool> {
    if !matches!(Observation::parse(expectation),
        Some((viewer, Observation::PrototypeMenu)) if viewer == actor)
    {
        return Ok(false);
    }
    let pack = scenario.engine.card_pack().clone();
    let actual = scenario.read_recipient(actor, |recipient| {
        prototype_menu(recipient, &pack, Some(source))
    })?;
    let agrees = actual.as_deref() == Some(expectation.value.as_str());
    if agrees == expectation.negated {
        return Err(ComplianceError::invalid(format!(
            "expected {expectation}, observed {actual:?}"
        )));
    }
    Ok(true)
}

fn variable_source_name<'a>(recipient: &PlayerView, pack: &'a CardPack) -> Option<&'a str> {
    source_name(recipient, pack).or_else(|| {
        let graph = recipient.recipient().graph();
        let SemanticPendingSubject::Cast(source) = graph.pending_variables.as_ref()?.subject else {
            return None;
        };
        let card = graph
            .recipient_hand
            .iter()
            .find(|card| card.handle == source)?;
        pack.name_for_definition(card.definition)
    })
}

fn self_prevention_caption(
    recipient: &PlayerView,
    pack: &CardPack,
    tooltip: bool,
) -> Option<String> {
    use vizier_magic::state::{Duration, EffectKind, RuleQueryKind, RuleTag, TypedValue};
    let view = recipient.view();
    let graph = recipient.recipient().graph();
    let mut captions = Vec::new();
    for effect in &graph.effects {
        let EffectKind::Query(query) = &effect.kind else {
            continue;
        };
        let [
            TypedValue::Player(player),
            TypedValue::Integer(cost),
            TypedValue::Integer(amount),
        ] = effect.captured.as_slice()
        else {
            continue;
        };
        if query.kind != RuleQueryKind::Permission
            || query.query != RuleTag(116_002)
            || effect.controller != Some(view.viewer)
            || *player != view.viewer
            || !matches!(&effect.duration, Duration::UntilEndOfTurn(_))
            || tooltip
                && !view.actions.iter().any(|action| {
                    action.kind == VisibleActionKind::TakeSpecialAction
                        && action.effect_handle == Some(effect.id)
                })
        {
            continue;
        }
        let source = super::objects::effect_source_name(recipient, pack, effect.id)?;
        let price = cost.get();
        let damage = amount.get();
        let permission = format!(
            "{source}: Until end of turn, you may pay {{{price}}} any time you could cast an instant. If you do, prevent the next {damage} damage that would be dealt to that permanent or player this turn (on you)"
        );
        if tooltip {
            captions.push(format!("{permission}."));
            continue;
        }
        captions.push(permission);
        for shield in &graph.effects {
            if let EffectKind::Prevention(prevention) = &shield.kind
                && shield.source == effect.source
                && shield.program == effect.program
                && shield.captured.as_slice() == [TypedValue::Player(*player)]
                && shield.duration == effect.duration
            {
                captions.push(format!(
                    "Prevent the next {} damage that would be dealt to you this turn ({source})",
                    prevention.shield.get(),
                ));
            }
        }
    }
    (!captions.is_empty()).then(|| captions.join("; "))
}

fn own_actions(recipient: &PlayerView, pack: &CardPack) -> String {
    use vizier_magic::state::{EffectKind, RuleQueryKind, RuleTag, TypedValue};
    let view = recipient.view();
    let graph = recipient.recipient().graph();
    view.actions
        .iter()
        .filter_map(|offer| {
            if offer.kind != VisibleActionKind::TakeSpecialAction {
                return None;
            }
            let handle = offer.effect_handle?;
            let effect = graph.effects.iter().find(|effect| effect.id == handle)?;
            let EffectKind::Query(query) = &effect.kind else {
                return None;
            };
            if query.kind != RuleQueryKind::Permission || effect.controller != Some(view.viewer) {
                return None;
            }
            let source = super::objects::effect_source_name(recipient, pack, handle)?;
            let cost = match (query.query, effect.captured.as_slice()) {
                (
                    RuleTag(116_003),
                    [
                        TypedValue::Integer(life),
                        TypedValue::Integer(_),
                        TypedValue::Integer(_),
                    ],
                ) => {
                    format!("{} life", life.get())
                }
                (RuleTag(116_002), [_, TypedValue::Integer(mana), TypedValue::Integer(_)]) => {
                    format!("{{{}}}", mana.get())
                }
                _ => return None,
            };
            Some(format!("{source} · {cost}"))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn morph_cost(
    pack: &CardPack,
    offer: &vizier_magic::ActionOffer,
) -> Option<(&'static str, String)> {
    let catalog = pack.catalog();
    let ability = catalog.ability(offer.ability_definition?)?;
    let kind = catalog.registries.mechanics.get(ability.mechanic)?;
    let form = match kind.external_id.as_str() {
        "morph" => "Morph",
        "megamorph" => "Megamorph",
        "disguise" => "Disguise",
        _ => return None,
    };
    Some((
        form,
        printed_cost(pack, ability.activation.as_ref()?.mana_cost?)?,
    ))
}

fn hand_morph_actions(recipient: &PlayerView, pack: &CardPack, name: &str) -> Option<String> {
    let view = recipient.view();
    let card = view
        .players
        .iter()
        .find(|row| row.id == view.viewer)?
        .hand
        .iter()
        .find(|row| {
            pack.name_for_definition(row.definition)
                .is_some_and(|printed| printed.eq_ignore_ascii_case(name))
        })?;
    let name = pack.name_for_definition(card.definition)?;
    let mut labels = Vec::new();
    for offer in view
        .actions
        .iter()
        .filter(|offer| offer.source == Some(card.handle))
    {
        if offer.kind == VisibleActionKind::ActivateAbility && offer.label == "Cast face down" {
            let (keyword, cost) = morph_cost(pack, offer)?;
            let ward = if keyword == "Disguise" {
                " with ward {2}"
            } else {
                ""
            };
            labels.push(format!(
                "Cast {name} face down as a 2/2{ward} for {{3}} — {keyword} {cost}"
            ));
        } else {
            labels.push(offer.label.clone());
        }
    }
    Some(labels.join("; "))
}

fn turn_face_up_actions(recipient: &PlayerView, pack: &CardPack) -> Option<String> {
    let view = recipient.view();
    let mut rows = view
        .battlefield
        .iter()
        .filter(|row| row.face_down && row.controller == view.viewer);
    let row = rows.next().filter(|_| rows.next().is_none())?;
    let mut labels = Vec::new();
    for offer in view
        .actions
        .iter()
        .filter(|offer| offer.source == Some(row.handle))
    {
        if let Some((keyword, cost)) = morph_cost(pack, offer) {
            labels.push(format!("Turn face up — {keyword} {cost}"));
        } else {
            labels.push(offer.label.clone());
        }
    }
    Some(labels.join("; "))
}

fn hand_type_line(recipient: &PlayerView, pack: &CardPack, name: &str) -> Option<String> {
    let view = recipient.view();
    let card = view
        .players
        .iter()
        .find(|row| row.id == view.viewer)?
        .hand
        .iter()
        .find(|card| {
            pack.name_for_definition(card.definition)
                .is_some_and(|printed| printed.eq_ignore_ascii_case(name))
        })?;
    let face = pack.default_face(card.definition)?;
    let keywords = &pack.catalog().registries.keywords;
    let changeling = face.keywords.iter().any(|id| {
        keywords
            .get(*id)
            .is_some_and(|entry| entry.external_id.eq_ignore_ascii_case("Changeling"))
    });
    type_line(pack, &face.type_line, Some(&face.type_line), changeling)
}

fn battlefield_type_line(
    recipient: &PlayerView,
    pack: &CardPack,
    card: &str,
    own: bool,
) -> Option<String> {
    let spec = super::ObjectSpec::parse(card);
    let objects = super::matching_permanents(recipient, pack, spec.name, spec.holder)
        .filter(|object| (object.controller == recipient.view().viewer) == own)
        .collect::<Vec<_>>();
    let object = super::pick(&objects, spec.copy)?;
    let line = &super::facts::semantic_permanent(recipient, object)?.type_line;
    type_line(
        pack,
        line,
        super::facts::permanent_printed_type_line(pack, object),
        super::facts::has_every_creature_type(pack, line),
    )
}

fn type_line(
    pack: &CardPack,
    line: &vizier_content_magic::TypeLine,
    printed: Option<&vizier_content_magic::TypeLine>,
    every_creature_type: bool,
) -> Option<String> {
    let registries = &pack.catalog().registries;
    let supertypes = line
        .supertypes
        .iter()
        .map(|id| {
            registries
                .supertypes
                .get(*id)
                .map(|entry| entry.external_id.as_str())
        })
        .collect::<Option<Vec<_>>>()?;
    let types = super::facts::card_type_names(pack, line, printed)?;
    let mut subtypes = Vec::new();
    for id in line.subtypes.iter() {
        let name = registries.subtypes.get(*id)?.external_id.as_str();
        if !every_creature_type
            || !vizier_content_magic::is_creature_subtype(name)
            || printed.is_some_and(|line| line.subtypes.as_slice().contains(id))
        {
            subtypes.push(name);
        }
    }
    let mut display = supertypes
        .into_iter()
        .chain(types)
        .collect::<Vec<_>>()
        .join(" ");
    if !subtypes.is_empty() {
        display.push_str(" - ");
        display.push_str(&subtypes.join(" "));
    }
    if every_creature_type {
        if subtypes.is_empty() {
            display.push_str(" - every creature type");
        } else {
            display.push_str(", every creature type");
        }
    }
    Some(display)
}
