use std::{fs, path::Path, process::ExitCode};

use cantrip_script::{
    Expectation, GameScript, known_bug,
    parse::{
        ActionStep, HandoverStep, ScriptStep, ScriptVerb, TurnStep, WaitStep, ZoneKind, bot_id,
        split_copy,
    },
};
use vizier_compliance::{
    ComplianceError, ComplianceErrorKind, MAXIMUM_INPUT_BYTES, PlayerViewSession,
};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic::{
    AbilityActivation, ActionOffer, CardPack, HandSizeSetup, MagicCommand, MagicEngine,
    MagicOutcome, MagicView, ManaAbilityActivation, VisibleActionKind, VisibleTurn,
    state::{ManaKind, PhaseKind, PlayerTopology, SeatId, StepKind, TopologyDescriptor},
};

#[path = "../scenario_audit.rs"]
mod audit;
#[path = "../scenario_choices.rs"]
mod choices;
#[path = "../scenario_client.rs"]
mod client;
#[path = "../scenario_combat.rs"]
mod combat;
#[path = "../scenario_facts.rs"]
mod facts;
#[path = "../scenario_floating_assignment.rs"]
mod floating_assignment;
#[path = "../scenario_objects.rs"]
mod objects;
#[path = "../scenario_payment.rs"]
mod payment;
#[path = "../scenario_randomness.rs"]
mod randomness;
#[path = "../scenario_refusals.rs"]
mod refusals;
#[path = "../scenario_execution.rs"]
mod scenario_execution;
#[path = "../scenario_transcript.rs"]
mod transcript;

use objects::{
    DeckNames, ObjectSpec, card_handles, matching_permanents, permanent_name, select_target,
    stack_name,
};

type Result<T> = std::result::Result<T, ComplianceError>;
const SCENARIO_MATCH: MatchId = MatchId(*b"cantrip-scenario");
const FIRST: PlayerId = PlayerId(1);
const SEATS: [PlayerId; 4] = [FIRST, PlayerId(2), PlayerId(3), PlayerId(4)];
const MAX_ADVANCE: usize = 512;

#[path = "../scenario_pack.rs"]
mod scenario_pack;

fn main() -> ExitCode {
    match run() {
        Ok(status) => status.into(),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<u8> {
    let mut arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if let [flag, path] = arguments.as_slice()
        && flag == "--prepare-base"
    {
        let published = vizier_content_magic::content_parts::supported_playtest_pack();
        vizier_compliance::check_published_oracle_pack(&published)?;
        copy_pack(&published, Path::new(path))
            .map_err(|error| ComplianceError::io("prepare the published Oracle cardpack", error))?;
        return Ok(0);
    }
    let oracle_pack = if let Some(index) = arguments.iter().position(|arg| arg == "--oracle-pack") {
        if arguments.len() <= index + 1 || arguments[index + 1] == "--json" {
            return Err(ComplianceError::invalid("--oracle-pack requires a path"));
        }
        arguments.remove(index);
        Some(arguments.remove(index))
    } else {
        None
    };
    let json = arguments.first().is_some_and(|arg| arg == "--json");
    let paths = &arguments[usize::from(json)..];
    if paths.is_empty() {
        return Err(ComplianceError::invalid(
            "usage: vizier-cantrip-scenarios [--json] [--oracle-pack PACK] FILE.cantrip [FILE.cantrip ...]",
        ));
    }
    let mut pack = oracle_pack
        .as_deref()
        .map(Path::new)
        .map(load_candidate_pack)
        .transpose()?
        .map(ScenarioCatalog::new);
    let mut passed = 0;
    let mut failed = 0;
    let mut skipped = 0;
    for path in paths {
        let path = Path::new(path);
        transcript::begin(path);
        let (status, diagnostic) = match run_file(path, &mut pack) {
            Ok(()) => {
                passed += 1;
                ("PASS", None)
            }
            Err(error) if error.kind() == ComplianceErrorKind::Unsupported => {
                skipped += 1;
                ("SKIP", Some(error.to_string()))
            }
            Err(error) => {
                failed += 1;
                ("FAIL", Some(error.to_string()))
            }
        };
        if json {
            println!(
                "{}",
                serde_json::json!({
                    "path": path.to_string_lossy(), "status": status, "diagnostic": diagnostic,
                })
            );
        } else if let Some(diagnostic) = diagnostic {
            println!("{status} {}: {diagnostic}", path.display());
        } else {
            println!("{status} {}", path.display());
        }
    }
    if !json {
        println!("{passed} passed; {failed} failed; {skipped} unsupported");
    }
    Ok(if failed != 0 {
        1
    } else if passed == 0 {
        3
    } else {
        0
    })
}

/// Copies a pack, a single artifact or a release directory, to a new path.
fn copy_pack(source: &Path, target: &Path) -> std::io::Result<()> {
    if !source.is_dir() {
        use std::io::Write;
        let bytes = fs::read(source)?;
        return fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(target)?
            .write_all(&bytes);
    }
    fs::create_dir(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let copy = target.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_pack(&entry.path(), &copy)?;
        } else {
            fs::copy(entry.path(), copy)?;
        }
    }
    Ok(())
}

/// Admit an explicit candidate for direct Cantrip replay using the pinned grammar.
fn load_candidate_pack(path: &Path) -> Result<CardPack> {
    vizier_compliance::check_published_oracle_pack(path)?;
    CardPack::load(path, None).map_err(|error| {
        ComplianceError::fault(format!("admit the candidate Oracle cardpack: {error}"))
    })
}

struct ScenarioCatalog {
    pack: CardPack,
    names: DeckNames,
}

impl ScenarioCatalog {
    fn new(pack: CardPack) -> Self {
        let names = DeckNames::new(&pack);
        Self { pack, names }
    }
}

fn run_file(path: &Path, catalog: &mut Option<ScenarioCatalog>) -> Result<()> {
    use std::io::Read;
    let mut text = String::new();
    fs::File::open(path)
        .and_then(|file| {
            file.take((MAXIMUM_INPUT_BYTES + 1) as u64)
                .read_to_string(&mut text)
        })
        .map_err(|error| ComplianceError::invalid(error.to_string()))?;
    if text.len() > MAXIMUM_INPUT_BYTES {
        return Err(ComplianceError::invalid("scenario exceeds the input limit"));
    }
    if let Some(reason) = known_bug(&text) {
        return Err(ComplianceError::unsupported(format!(
            "Cantrip known bug: {reason}"
        )));
    }
    let mut script = GameScript::parse(&text, &path.display().to_string())
        .map_err(|error| ComplianceError::invalid(error.to_string()))?;
    let catalog = match catalog {
        Some(catalog) => catalog,
        None => catalog.insert(ScenarioCatalog::new(scenario_pack::load()?)),
    };
    bind_named_adventures(&mut script, catalog);
    validate(&script)?;
    let starting_chooser = starting_chooser(&script)?;
    let initial_seat = if starting_chooser.is_some() {
        FIRST
    } else {
        starting_seat(&script)?
    };
    let chance = randomness::ChanceFixture::prepare(&script)?;
    let mut game = Scenario::new(
        &script,
        catalog,
        chance.seed(),
        initial_seat,
        starting_chooser,
    )?;
    let mut cursor = usize::from(script.opening && starting_chooser.is_none());
    while let Some(step) = script.steps.get(cursor) {
        transcript::record(&mut game, step.text());
        let result = match step {
            ScriptStep::Wait(wait) => game.wait(wait, &script.steps[cursor + 1..]).map(|()| 0),
            ScriptStep::Action(step) if step.refused => {
                payment::check_refused_variable(&mut game, step).map(|()| 0)
            }
            ScriptStep::Action(step)
                if matches!(
                    step.verb,
                    ScriptVerb::Colors
                        | ScriptVerb::Modes
                        | ScriptVerb::Target
                        | ScriptVerb::Divide
                        | ScriptVerb::Accept
                        | ScriptVerb::Decline
                        | ScriptVerb::PayCost
                ) =>
            {
                game.choose(PlayerId(step.bot as u32), step, &script.steps[cursor + 1..])
            }
            ScriptStep::Action(step)
                if matches!(step.verb, ScriptVerb::PlayFirst | ScriptVerb::DrawFirst) =>
            {
                game.commit(
                    PlayerId(step.bot as u32),
                    MagicCommand::ChooseStartingPlayer {
                        on_play: step.verb == ScriptVerb::PlayFirst,
                    },
                )
                .map(|()| 0)
            }
            ScriptStep::Action(step)
                if matches!(step.verb, ScriptVerb::Keep | ScriptVerb::Mulligan) =>
            {
                game.opening_choice(step, script.steps.get(cursor + 1))
            }
            ScriptStep::Action(step) => game.action(step, &script.steps[cursor + 1..]),
            ScriptStep::Refused { action, .. } => {
                refusals::check(&mut game, action, script.steps.get(cursor + 1)).map(|()| 0)
            }
            ScriptStep::Handover(handover) => game.handover(handover).map(|()| 0),
            ScriptStep::Check { expectation, .. } => game.check(expectation).map(|()| 0),
        };
        let result = result.and_then(|extra| {
            let announced = match step {
                ScriptStep::Action(action)
                    if matches!(action.verb, ScriptVerb::Cast | ScriptVerb::Activate) =>
                {
                    Some(action)
                }
                _ => None,
            };
            let paid = payment::finish(&mut game, &script.steps[cursor + extra + 1..], announced)?;
            mana_undo::finish(&mut game)?;
            Ok(extra + paid)
        });
        let consumed = result.map_err(|error| line_error(step.line(), error))?;
        cursor += consumed + 1;
    }
    // Cantrip keeps passing once all lines are consumed until the stack is clear.
    if !matches!(script.steps.last(), Some(ScriptStep::Handover(_))) {
        game.until(|view| {
            view.terminal.is_some() || (view.stack.is_empty() && view.priority.holder.is_some())
        })?;
    }
    transcript::record(&mut game, "final");
    chance.check(&game.engine)?;
    for expectation in &script.expectations {
        game.check(expectation)
            .map_err(|error| line_error(expectation.line, error))?;
    }
    Ok(())
}

fn line_error(line: usize, error: ComplianceError) -> ComplianceError {
    let message = format!("line {line}: {error}");
    match error.kind() {
        ComplianceErrorKind::Unsupported => ComplianceError::unsupported(message),
        ComplianceErrorKind::EngineFault | ComplianceErrorKind::Io => {
            ComplianceError::fault(message)
        }
        ComplianceErrorKind::Invalid | ComplianceErrorKind::RecipientRejected => {
            ComplianceError::invalid(message)
        }
    }
}

fn bind_named_adventures(script: &mut GameScript, catalog: &ScenarioCatalog) {
    for step in &mut script.steps {
        let ScriptStep::Action(action) = step else {
            continue;
        };
        if action.verb != ScriptVerb::Cast || action.zone != Some(ZoneKind::Hand) {
            continue;
        }
        let Some(argument) = action.arguments.iter_mut().find(|argument| {
            argument
                .key
                .as_deref()
                .is_some_and(|key| key.eq_ignore_ascii_case("Ability"))
        }) else {
            continue;
        };
        let Some(card) = action.card.as_deref().and_then(|name| {
            let definition = catalog.names.definition(&catalog.pack, name)?;
            catalog.pack.catalog().card(definition)
        }) else {
            continue;
        };
        if card.layout == vizier_content_magic::Layout::Adventure
            && card
                .faces
                .get(1)
                .and_then(|face| objects::face_name(&catalog.pack, *face))
                .is_some_and(|name| name.eq_ignore_ascii_case(&argument.value))
        {
            argument.value = "Adventure".to_owned();
        }
    }
}

fn validate(script: &GameScript) -> Result<()> {
    let seat_count = script.decks.len();
    let has_seat = |bot| (1..=seat_count as i32).contains(&bot);
    if !(2..=SEATS.len()).contains(&seat_count)
        || script.decks.iter().any(|deck| deck.is_empty())
        || script
            .sideboards
            .iter()
            .enumerate()
            .any(|(seat, sideboard)| {
                !sideboard.is_empty() && (seat >= seat_count || script.opening)
            })
        || !script.basic_lands_outside.is_empty()
        || script.companions.iter().any(Option::is_some)
        || script.minimum_deck_size.is_some()
        || script.commanders.iter().enumerate().any(|(seat, cards)| {
            !cards.is_empty()
                && (!script.commander
                    || seat >= seat_count
                    || cards.len() > 2
                    || cards.iter().any(|entry| entry.copies != 1))
        })
        || script.commander
            && (script.opening || script.sideboards.iter().any(|board| !board.is_empty()))
        || !script.shuffles.is_empty()
        || script
            .life
            .iter()
            .any(|&(seat, life)| seat >= seat_count || life <= 0)
        || script.variant.len() > seat_count
        || script.variant.iter().any(|variant| {
            variant.starting_life.is_some_and(|life| life <= 0)
                || variant
                    .maximum_hand_size
                    .is_some_and(|size| u16::try_from(size).is_err())
        })
        || !script.variant.is_empty() && script.sideboards.iter().any(|board| !board.is_empty())
        || script.event_limit.is_some()
    {
        return Err(ComplianceError::unsupported(
            "scenario setup beyond supported ordered decks",
        ));
    }
    for (seat, deck) in script.decks.iter().enumerate() {
        let opening_size = script
            .variant
            .get(seat)
            .and_then(|variant| variant.starting_hand_size)
            .map_or(7, usize::from);
        let mut size = 0;
        for entry in deck {
            let Some(id) = cantrip_engine::card(&entry.card) else {
                return Err(ComplianceError::unsupported(format!(
                    "Cantrip has no card {:?}",
                    entry.card
                )));
            };
            if size < opening_size
                && cantrip_engine::cards()
                    .get(id)
                    .opening_hand
                    .is_some_and(|action| action.exile_from_hand != 0 || action.counter.is_some())
            {
                return Err(ComplianceError::unsupported(
                    "opening-hand action needs an extra cost or counter",
                ));
            }
            size += entry.copies.min(MAXIMUM_INPUT_BYTES);
        }
        if !(opening_size..=1000).contains(&size) {
            return Err(ComplianceError::unsupported(
                "deck size is outside the supported starting hand and 1000-card limit",
            ));
        }
    }
    for step in script.steps.iter().skip(usize::from(script.opening)) {
        match step {
            ScriptStep::Wait(wait) if has_seat(wait.bot) => {}
            ScriptStep::Refused { action, .. }
                if has_seat(action.bot) && refusals::supports(action) => {}
            ScriptStep::Handover(handover)
                if (handover.bot == 0 || has_seat(handover.bot))
                    && handover.verb.is_some_and(choices::supports_handover) => {}
            ScriptStep::Check { .. } => {}
            ScriptStep::Action(step) if has_seat(step.bot) => validate_action(step)?,
            _ => {
                return Err(ComplianceError::unsupported(format!(
                    "line {} uses an unsupported scenario instruction",
                    step.line()
                )));
            }
        }
    }
    if script.expectations.is_empty()
        && !script
            .steps
            .iter()
            .any(|step| matches!(step, ScriptStep::Check { .. }))
    {
        return Err(ComplianceError::unsupported(
            "scenario has no state assertion",
        ));
    }
    Ok(())
}

fn starting_chooser(script: &GameScript) -> Result<Option<PlayerId>> {
    if !script.opening
        || script.decks.len() != 2
        || script.sideboards.iter().any(|board| !board.is_empty())
    {
        return Ok(None);
    }
    let chooser = PlayerId(script.chooser as u32);
    if !SEATS[..script.decks.len()].contains(&chooser) {
        return Err(ComplianceError::invalid(
            "the designated starting-player chooser is outside the game",
        ));
    }
    match script.steps.first() {
        Some(ScriptStep::Action(step))
            if step.bot as u32 == chooser.0
                && matches!(step.verb, ScriptVerb::PlayFirst | ScriptVerb::DrawFirst)
                && step.arguments.is_empty() =>
        {
            Ok(Some(chooser))
        }
        Some(ScriptStep::Handover(step))
            if (step.bot == 0 || step.bot as u32 == chooser.0)
                && matches!(
                    step.verb,
                    Some(ScriptVerb::PlayFirst | ScriptVerb::DrawFirst)
                ) =>
        {
            Ok(Some(chooser))
        }
        _ => Ok(None),
    }
}

fn starting_seat(script: &GameScript) -> Result<PlayerId> {
    if !script.opening {
        return Ok(FIRST);
    }
    let chooser = match script.steps.first() {
        Some(ScriptStep::Action(step))
            if matches!(step.verb, ScriptVerb::PlayFirst | ScriptVerb::DrawFirst)
                && step.bot == script.chooser
                && step.bot >= 1
                && step.bot as usize <= script.decks.len()
                && step.arguments.is_empty() =>
        {
            step
        }
        _ => {
            return Err(ComplianceError::unsupported(
                "opening needs an explicit choice of who starts",
            ));
        }
    };
    let seat = chooser.bot as usize - 1;
    let first = if chooser.verb == ScriptVerb::DrawFirst {
        (seat + 1) % script.decks.len()
    } else {
        seat
    };
    Ok(SEATS[first])
}

fn validate_action(step: &ActionStep) -> Result<()> {
    let ordinary_target =
        step.positional().count() + usize::from(step.named("Target").is_some()) <= 1;
    let supported = match step.verb {
        ScriptVerb::Pass
        | ScriptVerb::Concede
        | ScriptVerb::Keep
        | ScriptVerb::Mulligan
        | ScriptVerb::Undo => step.arguments.is_empty(),
        ScriptVerb::Play => valid_land_play(step),
        ScriptVerb::Foretell | ScriptVerb::Suspend => {
            step.zone == Some(ZoneKind::Hand) && step.arguments.is_empty()
        }
        ScriptVerb::Cast => {
            cast_kind(step).is_some()
                && payment::supports_inline(step)
                && ordinary_target
                && step.arguments.iter().all(|argument| {
                    matches!(
                        argument.key.as_deref(),
                        None | Some(
                            "Target"
                                | "X"
                                | "Ability"
                                | "Sacrifice"
                                | "Spend"
                                | "Kicked"
                                | "Convoke"
                                | "Delve"
                        )
                    )
                })
                && step
                    .named("X")
                    .is_none_or(|value| value.parse::<u32>().is_ok())
        }
        ScriptVerb::Activate if step.zone.is_none() => {
            step.card.is_some() && step.arguments.is_empty()
        }
        ScriptVerb::Activate => {
            matches!(
                step.zone,
                Some(ZoneKind::Battlefield | ZoneKind::Hand | ZoneKind::Graveyard)
            ) && payment::supports_inline(step)
                && ordinary_target
                && step.arguments.iter().all(|argument| {
                    matches!(
                        argument.key.as_deref(),
                        None | Some(
                            "Target"
                                | "Ability"
                                | "Color"
                                | "Colors"
                                | "X"
                                | "Sacrifice"
                                | "Spend"
                                | "Convoke"
                                | "Tap"
                        )
                    )
                })
                && step
                    .named("Color")
                    .is_none_or(|color| mana_kind(color).is_some())
                && step.named("Colors").is_none_or(|colors| {
                    step.named("Color").is_none() && choices::parse_mana_bundle(colors).is_some()
                })
                && step
                    .named("X")
                    .is_none_or(|value| value.parse::<u32>().is_ok())
                && step.named("Ability").is_none_or(|ability| {
                    ability.strip_prefix('#').is_none_or(|ordinal| {
                        ordinal.parse::<u32>().is_ok_and(|ordinal| ordinal > 0)
                    })
                })
        }
        ScriptVerb::Attack => {
            step.arguments.iter().all(|argument| argument.key.is_none())
                || step.named("Alone") == Some("yes")
                    && step.positional().count() == 1
                    && step.arguments.len() == 2
        }
        ScriptVerb::Block => {
            step.arguments.iter().all(|argument| argument.key.is_none())
                || step.named("Count") == Some("0") && step.arguments.len() == 1
        }
        ScriptVerb::Modes
        | ScriptVerb::Triggers
        | ScriptVerb::Target
        | ScriptVerb::Choose
        | ScriptVerb::Search
        | ScriptVerb::Arrange
        | ScriptVerb::Divide
        | ScriptVerb::AssignDamage
        | ScriptVerb::Discard => step.arguments.iter().all(|argument| argument.key.is_none()),
        ScriptVerb::Accept | ScriptVerb::Decline => step.arguments.is_empty(),
        ScriptVerb::PayCost => payment::supports(step),
        ScriptVerb::Cancel => step.arguments.is_empty(),
        ScriptVerb::Colors => {
            !step.arguments.is_empty()
                && step
                    .arguments
                    .iter()
                    .all(|argument| argument.key.is_none() && mana_kind(&argument.value).is_some())
        }
        ScriptVerb::Name | ScriptVerb::Number | ScriptVerb::ChoosePlayer | ScriptVerb::Replace => {
            step.arguments.len() == 1 && step.positional().count() == 1
        }
        _ => false,
    };
    let submitted_refusal = step.refused
        && step.verb == ScriptVerb::PayCost
        && step.arguments.len() == 1
        && step.named("X").is_some_and(|x| x.parse::<u32>().is_ok());
    if supported && (!step.refused || submitted_refusal) && step.copy != Some(0) {
        Ok(())
    } else {
        Err(ComplianceError::unsupported(format!(
            "line {}: {}",
            step.line, step.text
        )))
    }
}

#[path = "../scenario_mana_undo.rs"]
mod mana_undo;

struct Scenario {
    engine: MagicEngine,
    clients: PlayerViewSession,
    seats: &'static [PlayerId],
    payment_draft: Option<payment::Draft>,
    mana_assignment_menu: Option<(PlayerId, String)>,
    failed_controlled_payment: Option<payment::FailedControlledPayment>,
    block_takeback: Option<combat::BlockTakeback>,
    life_election: Option<payment::LifeElection>,
    ordered_payment: Option<payment::OrderedPayment>,
    mana_undo: Option<mana_undo::Journal>,
}

fn variable_continuation(step: &ActionStep, next: Option<&ScriptStep>) -> bool {
    match next {
        Some(ScriptStep::Action(next)) => {
            next.bot == step.bot && next.verb == ScriptVerb::PayCost && next.named("X").is_some()
        }
        Some(ScriptStep::Refused { action, .. }) => {
            action.bot == step.bot
                && action.verb == step.verb
                && action.card == step.card
                && action.zone == step.zone
                && action.copy == step.copy
                && action.named("Ability") == step.named("Ability")
                && action.named("X").is_some()
        }
        _ => false,
    }
}

fn offered(view: &MagicView, kind: VisibleActionKind, source: Option<u64>) -> bool {
    view.actions
        .iter()
        .any(|offer| offer.kind == kind && offer.source == source)
}

fn committed(outcome: MagicOutcome) -> Result<()> {
    match outcome {
        MagicOutcome::Committed(_) => Ok(()),
        MagicOutcome::Rejected(reason) => Err(ComplianceError::invalid(format!(
            "Vizier rejected action: {reason:?}"
        ))),
        MagicOutcome::Faulted(fault) => Err(ComplianceError::fault(format!(
            "Vizier engine fault: {fault:?}"
        ))),
        other => Err(ComplianceError::unsupported(format!(
            "unsupported Vizier continuation: {other:?}"
        ))),
    }
}

fn pick<T>(values: &[T], copy: Option<usize>) -> Option<&T> {
    match copy {
        Some(copy) => values.get(copy.checked_sub(1)?),
        None => values.first(),
    }
}

const MANA_KINDS: [(ManaKind, &str, &str); 6] = [
    (ManaKind::White, "White", "W"),
    (ManaKind::Blue, "Blue", "U"),
    (ManaKind::Black, "Black", "B"),
    (ManaKind::Red, "Red", "R"),
    (ManaKind::Green, "Green", "G"),
    (ManaKind::Colorless, "Colorless", "C"),
];

fn mana_kind(text: &str) -> Option<ManaKind> {
    MANA_KINDS
        .iter()
        .find(|(_, name, symbol)| {
            text.eq_ignore_ascii_case(name) || text.eq_ignore_ascii_case(symbol)
        })
        .map(|&(kind, _, _)| kind)
}

fn mana_offer_adds(offer: &ActionOffer, color: ManaKind) -> bool {
    if offer.kind != VisibleActionKind::ActivateManaAbility {
        return false;
    }
    // The label shows actual production after replacement effects. The
    // command's mana_kind describes a choice and can be absent for fixed mana.
    MANA_KINDS
        .iter()
        .any(|&(kind, _, symbol)| kind == color && offer.label.contains(&format!("{{{symbol}}}")))
}

fn mana_symbol(text: &str) -> Option<ManaKind> {
    mana_kind(text.strip_prefix('{')?.strip_suffix('}')?)
}

fn mana_choices_match(ability: &str, offered: impl Iterator<Item = ManaKind>) -> bool {
    use std::collections::BTreeSet;
    let options = offered.collect::<BTreeSet<_>>();
    if ability == "any color" {
        return MANA_KINDS
            .iter()
            .filter(|(kind, _, _)| *kind != ManaKind::Colorless)
            .all(|(kind, _, _)| options.contains(kind));
    }
    let Some(wanted) = ability
        .strip_prefix("add ")
        .unwrap_or(ability)
        .split(" or ")
        .map(mana_symbol)
        .collect::<Option<BTreeSet<_>>>()
    else {
        return false;
    };
    wanted.len() > 1 && wanted == options
}

fn cast_kind(step: &ActionStep) -> Option<VisibleActionKind> {
    use VisibleActionKind as K;
    let form = step.named("Ability").map(str::to_ascii_lowercase);
    match (step.zone?, form.as_deref()) {
        (
            ZoneKind::Hand
            | ZoneKind::Graveyard
            | ZoneKind::Exile
            | ZoneKind::Library
            | ZoneKind::Command,
            None,
        )
        | (ZoneKind::Hand, Some("adventure"))
        | (
            ZoneKind::Graveyard,
            Some("flashback" | "harmonize" | "escape" | "graveyard" | "mutate"),
        )
        | (ZoneKind::Exile, Some("cast from exile" | "foretell")) => Some(K::CastSpell),
        (ZoneKind::Hand | ZoneKind::Graveyard, Some(_)) if named_split_face(step).is_some() => {
            Some(K::CastSpell)
        }
        (ZoneKind::Hand, Some(form)) if choices::alternative_cost_label(form).is_some() => {
            Some(K::CastSpell)
        }
        (ZoneKind::Hand, Some("morph" | "megamorph" | "disguise")) => Some(K::ActivateAbility),
        (ZoneKind::Graveyard, Some("disturb"))
        | (ZoneKind::Hand, Some("prototype" | "back face")) => Some(K::PlayBackFace),
        _ => None,
    }
}

fn named_split_face(step: &ActionStep) -> Option<&str> {
    let face = step.named("Ability")?;
    let name = step.card.as_deref()?;
    let (left, right) = name.split_once(" // ")?;
    if face.eq_ignore_ascii_case("Fuse") {
        return Some(name);
    }
    (face.eq_ignore_ascii_case(left) || face.eq_ignore_ascii_case(right)).then_some(face)
}

fn script_activation_ordinal(
    pack: &CardPack,
    ordinal: u32,
    definition: Option<vizier_content_magic::AbilityDefId>,
) -> Option<u32> {
    let catalog = pack.catalog();
    let Some(definition) = definition
        .and_then(|id| catalog.ability(id))
        .filter(|ability| {
            ability.kind == vizier_content_magic::AbilityKind::Activated
                && ability.ordinal == ordinal
        })
    else {
        return Some(ordinal);
    };
    let vizier_content_magic::AbilityOwner::Face(face) = definition.owner else {
        return Some(ordinal);
    };
    // Cantrip stores an intrinsic tapped-entry rule outside the face's
    // numbered abilities. Translate its index while binding Vizier's offer.
    let omitted = catalog
        .face(face)?
        .abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .filter(|ability| {
            ability.ordinal < ordinal
                && vizier_content_magic::decode_enters_tapped(catalog, ability)
        })
        .count();
    ordinal.checked_sub(u32::try_from(omitted).ok()?)
}

fn ability_matches(
    view: &MagicView,
    pack: &CardPack,
    offer: &ActionOffer,
    step: &ActionStep,
) -> bool {
    use VisibleActionKind as K;
    if matches!(step.verb, ScriptVerb::Foretell | ScriptVerb::Suspend) {
        return offer.label.eq_ignore_ascii_case(step.verb.name());
    }
    let Some(ability) = step.named("Ability") else {
        return true;
    };
    let ability = ability.to_ascii_lowercase();
    if let Some(ordinal) = ability.strip_prefix('#') {
        return ordinal
            .parse::<u32>()
            .ok()
            .and_then(|ordinal| ordinal.checked_sub(1))
            .is_some_and(|ordinal| {
                let offered = if step.verb == ScriptVerb::Activate {
                    offer.ability_ordinal.and_then(|ordinal| {
                        script_activation_ordinal(pack, ordinal, offer.ability_definition)
                    })
                } else {
                    offer.ability_ordinal
                };
                offered == Some(ordinal)
            });
    }
    if step.verb == ScriptVerb::Cast {
        let Some(source) = offer.source else {
            return false;
        };
        let source = view
            .players
            .iter()
            .flat_map(|player| &player.hand)
            .chain(view.zones.iter().flat_map(|zone| &zone.cards))
            .find(|card| card.handle == source);
        return match ability.as_str() {
            "morph" | "megamorph" | "disguise" => {
                offer.kind == K::ActivateAbility
                    && offer.label == "Cast face down"
                    && source.is_some_and(|card| {
                        pack.catalog()
                            .registries
                            .mechanics
                            .id_for(&ability)
                            .is_some_and(|mechanic| {
                                pack.abilities(card.definition)
                                    .iter()
                                    .any(|def| def.mechanic == mechanic)
                            })
                    })
            }
            "adventure" => {
                offer.kind == K::CastSpell
                    && source.is_some_and(|card| {
                        pack.catalog().card(card.definition).is_some_and(|card| {
                            card.layout == vizier_content_magic::Layout::Adventure
                        })
                    })
            }
            "graveyard" => {
                offer.kind == K::CastSpell
                    && source.is_some_and(|source| {
                        view.zones.iter().any(|zone| {
                            zone.kind == vizier_magic::state::ZoneKind::Graveyard
                                && zone.cards.iter().any(|card| card.handle == source.handle)
                        })
                    })
            }
            "flashback" => {
                offer.kind == K::CastSpell
                    && source.is_some_and(|card| {
                        pack.default_face(card.definition)
                            .is_some_and(|face| face.flashback_cost.is_some())
                    })
            }
            "harmonize" | "freerunning" => {
                offer.kind == K::CastSpell
                    && source.is_some_and(|card| {
                        pack.default_face(card.definition).is_some_and(|face| {
                            if ability == "harmonize" {
                                face.harmonize_cost.is_some()
                            } else {
                                face.freerunning_cost.is_some()
                            }
                        })
                    })
            }
            "escape" => {
                offer.kind == K::CastSpell
                    && source.is_some_and(|card| {
                        pack.default_face(card.definition)
                            .is_some_and(|face| face.escape.is_some())
                    })
            }
            "disturb" => {
                offer.kind == K::PlayBackFace
                    && source.is_some_and(|card| pack.has_keyword(card.definition, "Disturb"))
            }
            "prototype" => offer.kind == K::PlayBackFace && offer.label == "Cast prototype",
            "back face" => offer.kind == K::PlayBackFace && offer.label == "Cast back face",
            "foretell" => {
                offer.kind == K::CastSpell
                    && source.is_some_and(|card| {
                        pack.catalog()
                            .registries
                            .mechanics
                            .id_for("foretell")
                            .is_some_and(|mechanic| {
                                pack.abilities(card.definition)
                                    .iter()
                                    .any(|def| def.mechanic == mechanic)
                            })
                    })
            }
            "cast from exile" => offer.kind == K::CastSpell,
            "evoke" | "sneak" => {
                offer.kind == K::CastSpell
                    && source.is_some_and(|card| {
                        pack.default_face(card.definition).is_some_and(|face| {
                            if ability == "evoke" {
                                face.evoke_cost.is_some()
                            } else {
                                face.sneak_cost.is_some()
                            }
                        })
                    })
            }
            "mutate" => {
                offer.kind == K::CastSpell
                    && source.is_some_and(|card| {
                        pack.default_face(card.definition)
                            .and_then(|face| face.mutate)
                            .is_some_and(|mutate| {
                                step.zone != Some(ZoneKind::Graveyard) || mutate.from_graveyard
                            })
                    })
            }
            "dash" | "surge" | "warp" | "web-slinging" => {
                offer.kind == K::CastSpell
                    && source.is_some_and(|card| {
                        pack.catalog()
                            .registries
                            .mechanics
                            .id_for(&ability)
                            .is_some_and(|mechanic| {
                                pack.abilities(card.definition)
                                    .iter()
                                    .any(|def| def.mechanic == mechanic)
                            })
                    })
            }
            _ if named_split_face(step).is_some() => {
                offer.kind == K::CastSpell
                    && source.is_some_and(|card| {
                        pack.catalog()
                            .card(card.definition)
                            .is_some_and(|card| card.layout == vizier_content_magic::Layout::Split)
                            && (ability != "fuse" || pack.has_keyword(card.definition, "Fuse"))
                    })
            }
            _ => false,
        };
    }
    if offer.kind == K::ActivateManaAbility
        && (mana_symbol(&ability).is_some_and(|color| {
            view.actions.iter().any(|candidate| {
                candidate.source == offer.source
                    && candidate.ability_ordinal == offer.ability_ordinal
                    && mana_offer_adds(candidate, color)
            })
        }) || mana_choices_match(
            &ability,
            view.actions
                .iter()
                .filter(|candidate| {
                    candidate.kind == K::ActivateManaAbility
                        && candidate.source == offer.source
                        && candidate.ability_ordinal == offer.ability_ordinal
                })
                .filter_map(|candidate| candidate.mana_kind?.kind()),
        ))
    {
        return true;
    }
    if offer.kind == K::ActivateManaAbility
        && let Some(removal) = offer
            .ability_definition
            .and_then(|id| pack.catalog().ability(id))
            .and_then(|definition| definition.activation.as_ref()?.source_counter_cost)
    {
        let counter = removal.counter.source_name();
        let cost = if removal.count == 1 {
            format!(
                "Remove {}{counter} counter",
                removal.counter.source_article()
            )
        } else {
            format!("Remove {} {counter} counters", removal.count)
        };
        if cost.to_ascii_lowercase().contains(&ability) {
            return true;
        }
    }
    if offer.kind == K::ActivateManaAbility
        && let Some(definition) = offer
            .ability_definition
            .and_then(|id| pack.catalog().ability(id))
        && let Some(cost) = definition.activation.as_ref()
    {
        let requested = if let Some(effect) = ability.strip_prefix("{t}:") {
            (cost.taps_source
                && cost.mana_cost.is_none()
                && cost.dynamic_mana_cost.is_none()
                && cost.source_counter_cost.is_none()
                && !cost.source_disposition.leaves_battlefield()
                && definition.additional_costs.is_empty())
            .then_some(effect.trim())
        } else {
            Some(ability.as_str())
        };
        if let Some(requested) = requested {
            let production = offer.label.to_ascii_lowercase();
            if production.starts_with(requested)
                || matches!(requested, "add one mana" | "add one mana of any color")
                    && production
                        .strip_prefix("add ")
                        .and_then(mana_symbol)
                        .is_some()
                    && cost
                        .mana_kind_choices
                        .iter()
                        .filter(|&&kind| kind != vizier_content_magic::ManaKind::Colorless)
                        .collect::<std::collections::BTreeSet<_>>()
                        .len()
                        == 5
            {
                return true;
            }
        }
    }
    if offer.label == "Turn face up" {
        let printed = offer
            .source
            .and_then(|handle| {
                view.battlefield
                    .iter()
                    .find(|row| row.handle == handle && row.face_down)
            })
            .and_then(|row| match row.definition {
                vizier_magic::VisiblePermanentDefinition::Card(card) => Some(card),
                vizier_magic::VisiblePermanentDefinition::Token(_)
                | vizier_magic::VisiblePermanentDefinition::FaceDown => None,
            });
        if let Some(card) = printed {
            let morph = ["Morph", "Megamorph", "Disguise"]
                .into_iter()
                .any(|keyword| pack.has_keyword(card, keyword));
            return match ability.as_str() {
                "mana cost" => offer.ability_ordinal == Some(if morph { u32::MAX } else { 0 }),
                "morph cost" | "megamorph cost" | "disguise cost" => {
                    morph && offer.ability_ordinal != Some(u32::MAX)
                }
                _ => offer.label.to_lowercase().contains(&ability),
            };
        }
    }
    offer.label.to_lowercase().contains(&ability)
        || matches!(offer.kind, K::ActivateAbility | K::ActivateManaAbility)
            && offer
                .ability_definition
                .and_then(|definition| choices::ability_text(pack, definition))
                .is_some_and(|printed| printed.to_lowercase().contains(&ability))
}

fn valid_land_play(step: &ActionStep) -> bool {
    matches!(
        step.zone,
        Some(ZoneKind::Hand | ZoneKind::Graveyard | ZoneKind::Exile | ZoneKind::Library)
    ) && (step.arguments.is_empty()
        || (step.arguments.len() == 1
            && step
                .named("Ability")
                .is_some_and(|form| form == "#1" || form.eq_ignore_ascii_case("back face"))))
}

fn land_play_offer(
    view: &MagicView,
    pack: &CardPack,
    offer: &ActionOffer,
    step: &ActionStep,
) -> bool {
    let front = offer.kind == VisibleActionKind::PlayLand;
    if let Some(form) = step.named("Ability") {
        if form == "#1" {
            return front;
        }
    } else if front {
        return true;
    }
    if offer.kind != VisibleActionKind::PlayBackFace {
        return false;
    }
    let visible = view
        .players
        .iter()
        .flat_map(|player| &player.hand)
        .chain(view.zones.iter().flat_map(|zone| &zone.cards));
    visible
        .filter(|card| Some(card.handle) == offer.source)
        .filter_map(|card| pack.catalog().card(card.definition))
        .any(|card| {
            card.layout == vizier_content_magic::Layout::ModalDfc
                && matches!(card.faces.as_slice(), [_, back] if pack.is_land_face(*back))
        })
}

fn select_action(
    recipient: &vizier_magic::PlayerView,
    pack: &CardPack,
    actor: PlayerId,
    step: &ActionStep,
    kind: VisibleActionKind,
) -> Result<Option<ActionOffer>> {
    use VisibleActionKind as K;
    let view = recipient.view();
    let sources: Vec<_> = if step.zone.is_none() {
        vec![None]
    } else {
        objects::action_source_handles(recipient, pack, actor, step)
            .into_iter()
            .map(Some)
            .collect()
    };
    let target = step.named("Target").or_else(|| step.positional().next());
    let color = step.named("Color").and_then(mana_kind);
    let bundle = step.named("Colors").is_some();
    for source in sources {
        let mut matches = Vec::new();
        for offer in view.actions.iter().filter(|offer| offer.source == source) {
            if step.verb == ScriptVerb::Play {
                if !land_play_offer(view, pack, offer, step) {
                    continue;
                }
            } else if offer.kind != kind
                && !(kind == K::ActivateManaAbility
                    && color.is_none()
                    && offer.kind == K::ActivateAbility)
            {
                continue;
            }
            if bundle && offer.kind != K::ActivateAbility
                || color.is_some_and(|color| !mana_offer_adds(offer, color))
                || (step.verb != ScriptVerb::Play && !ability_matches(view, pack, offer, step))
            {
                continue;
            }
            if named_split_face(step).is_none()
                && let Some(spec) = target
                && let Some(preview) = &offer.preview
                && let [group] = preview.targets.as_slice()
                && !group.candidates.is_empty()
                && select_target(recipient, pack, Some(spec), &group.candidates)?.is_none()
            {
                // Cantrip waits for an action with the requested target, not
                // merely the first priority window in which the spell is castable.
                continue;
            }
            matches.push(offer);
        }
        // An explicit mana offer and its interactive counterpart can name the same ability.
        if kind == K::ActivateManaAbility
            && !bundle
            && matches
                .iter()
                .any(|offer| offer.kind == K::ActivateManaAbility)
        {
            matches.retain(|offer| {
                offer.kind != K::ActivateAbility
                    || !view.actions.iter().any(|mana| {
                        mana.source == offer.source
                            && mana.ability_ordinal == offer.ability_ordinal
                            && mana.kind == K::ActivateManaAbility
                    })
            });
        }
        if step.verb == ScriptVerb::Play
            && step.named("Ability").is_none()
            && let Some(front) = matches.iter().find(|offer| offer.kind == K::PlayLand)
        {
            return Ok(Some((**front).clone()));
        }
        match matches.as_slice() {
            [] => {}
            [offer] => return Ok(Some((*offer).clone())),
            [first, rest @ ..]
                if first.kind == K::ActivateAbility
                    && first.ability_definition.is_some()
                    && rest.iter().all(|offer| {
                        offer.kind == first.kind
                            && offer.ability_definition == first.ability_definition
                    }) =>
            {
                // Same definition, different occurrences. Cantrip likewise
                // uses the first offered occurrence of an unqualified ability.
                return Ok(Some((*first).clone()));
            }
            [first, rest @ ..]
                if kind == K::ActivateManaAbility
                    && first.label == "Add no mana"
                    && rest.iter().all(|offer| {
                        offer.kind == K::ActivateManaAbility
                            && offer.ability_ordinal == first.ability_ordinal
                            && offer.label == first.label
                    }) =>
            {
                // The native offers are the same ability and its legal
                // output is empty for every represented color.
                return Ok(Some((*first).clone()));
            }
            _ => {
                return Err(ComplianceError::unsupported(
                    "multiple action offers need an explicit choice",
                ));
            }
        }
    }
    Ok(None)
}

fn step_name(turn: &VisibleTurn) -> &'static str {
    match turn.step {
        Some(StepKind::Untap) => "Untap",
        Some(StepKind::Upkeep) => "Upkeep",
        Some(StepKind::Draw) => "Draw",
        Some(StepKind::BeginningOfCombat) => "BeginCombat",
        Some(StepKind::DeclareAttackers) => "Attackers",
        Some(StepKind::DeclareBlockers) => "Blockers",
        Some(StepKind::FirstStrikeCombatDamage | StepKind::CombatDamage) => "Damage",
        Some(StepKind::EndOfCombat) => "EndCombat",
        Some(StepKind::End) => "End",
        Some(StepKind::Cleanup) => "Cleanup",
        None if turn.phase == PhaseKind::PrecombatMain => "Main1",
        None if turn.phase == PhaseKind::PostcombatMain => "Main2",
        _ => "",
    }
}
