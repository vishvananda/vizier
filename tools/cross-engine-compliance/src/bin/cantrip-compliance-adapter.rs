use std::{
    collections::BTreeMap,
    io::{self, Read, Write},
    process::ExitCode,
};

use cantrip_engine::{
    Action, ActionKind, Answer, Frame, FrameKind, Game, Mana, ManaLasts, Obj, ObjectId, PlayerId,
    RequestKind, Setup, Step, Target, Zone, card, cards,
    pay::{PayPlan, auto_pay},
};
use vizier_compliance::{DEFAULT_PROFILE, ORACLE_RELEASE, RULES_RELEASE};
use vizier_compliance_core::batch::{AdapterResult, MAXIMUM_INPUT_BYTES, run_batch};
use vizier_magic::CardPack;
use vizier_protocol::vizier::test::compliance::v1 as proto;

#[path = "../cantrip_observation.rs"]
mod observation;

type Result<T> = std::result::Result<T, (u8, String)>;
const LIMIT: usize = 512;

fn unsupported(reason: impl Into<String>) -> (u8, String) {
    (3, reason.into())
}

fn invalid(reason: impl Into<String>) -> (u8, String) {
    (2, reason.into())
}

fn illegal(reason: impl Into<String>) -> (u8, String) {
    (1, reason.into())
}

#[path = "../cantrip_elaboration.rs"]
mod cantrip_elaboration;
#[path = "../scenario_pack.rs"]
mod scenario_pack;

fn main() -> ExitCode {
    match command() {
        Ok(code) => code.into(),
        Err((code, reason)) => {
            eprintln!("{reason}");
            code.into()
        }
    }
}

fn command() -> Result<u8> {
    let metadata = serde_json::json!({
        "engine": "cantrip-compliance-adapter",
        "protocol": 2,
        "batch": true,
        "grammar_versions": [3, 5],
        "default_profiles": [DEFAULT_PROFILE],
        "rules_release": RULES_RELEASE,
        "oracle_release": ORACLE_RELEASE,
        "capabilities": ["observation_text_v1", "oracle_id_v1"],
    })
    .to_string();
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let mut pack = None;
    let mut execute = |bytes: &[u8]| match run(bytes, &mut pack) {
        Ok(output) => AdapterResult {
            code: 0,
            output: output.into_bytes(),
        },
        Err((code, reason)) => AdapterResult {
            code,
            output: reason.into_bytes(),
        },
    };
    match args.as_slice() {
        [arg] if arg == "capabilities" => {
            println!("{metadata}");
            Ok(0)
        }
        [arg] if arg == "batch" => {
            run_batch(
                &mut io::stdin().lock(),
                &mut io::stdout().lock(),
                metadata.as_bytes(),
                execute,
            )
            .map_err(|error| (4, error.to_string()))?;
            Ok(0)
        }
        [arg] if arg == "run" => {
            let mut bytes = Vec::new();
            io::stdin()
                .take((MAXIMUM_INPUT_BYTES + 1) as u64)
                .read_to_end(&mut bytes)
                .map_err(|error| (4, error.to_string()))?;
            let result = execute(&bytes);
            io::stdout()
                .write_all(&result.output)
                .map_err(|error| (4, error.to_string()))?;
            Ok(result.code)
        }
        _ => Err(invalid(
            "usage: cantrip-compliance-adapter capabilities|run|batch",
        )),
    }
}

fn run(bytes: &[u8], pack: &mut Option<CardPack>) -> Result<String> {
    if bytes.len() > MAXIMUM_INPUT_BYTES {
        return Err(invalid("fixture exceeds the input byte limit"));
    }
    let source = std::str::from_utf8(bytes).map_err(|error| invalid(error.to_string()))?;
    let mut input = vizier_compliance::parse_input(source, "<stdin>").map_err(fixture_error)?;
    validate(&input)?;
    let input = if input
        .header
        .as_ref()
        .is_some_and(|header| header.language_version == 5)
    {
        cantrip_elaboration::resolve_ids(&mut input).map_err(fixture_error)?;
        vizier_compliance::elaborate_input_with_catalog(input, &cantrip_elaboration::CantripCatalog)
            .map_err(fixture_error)?
    } else {
        let pack = match pack {
            Some(pack) => pack,
            None => pack.insert(scenario_pack::load().map_err(fixture_error)?),
        };
        resolve_card_names(&mut input, pack)?;
        check_cards(&input, pack)?;
        vizier_compliance::elaborate_input(input, pack).map_err(fixture_error)?
    };
    let mut fixture = Fixture::new(&input)?;
    let initial_turn = fixture.game.state.turn.number;
    let declared_mana = input
        .state
        .iter()
        .flat_map(|state| &state.mana_pools)
        .flat_map(|pool| &pool.units)
        .any(|unit| unit.expires() == proto::ManaExpiry::Never);
    for action in &input.actions {
        fixture.execute(action)?;
        // Cantrip has no mana that lasts indefinitely. Within this main
        // phase, ordinary floating mana behaves identically to fixture mana.
        if declared_mana
            && (fixture.game.state.turn.number != initial_turn
                || fixture.game.state.turn.step() != Step::PrecombatMain)
        {
            return Err(unsupported(
                "declared fixture mana crossing a phase boundary",
            ));
        }
    }
    observation::observe(
        &fixture,
        input.state.expect("elaborated state"),
        input.actions.len(),
    )
}

fn resolve_card_names(input: &mut proto::ComplianceInput, pack: &CardPack) -> Result<()> {
    use proto::{
        action::Kind::Cast,
        definition_ref::Kind::{OracleId, OracleName},
        object_source_ref::Kind::Definition,
    };

    fn resolve(reference: &mut proto::DefinitionRef, pack: &CardPack) -> Result<()> {
        if let Some(OracleId(oracle_id)) = &reference.kind {
            if !vizier_compliance::is_published_oracle_id(oracle_id) {
                return Err(invalid(format!(
                    "Oracle ID {oracle_id} is absent from the pinned catalog"
                )));
            }
            let name = pack
                .id_for_oracle(oracle_id)
                .and_then(|definition| pack.name_for_definition(definition))
                .ok_or_else(|| {
                    unsupported(format!("no catalog entry for Oracle ID {oracle_id}"))
                })?;
            reference.kind = Some(OracleName(name.to_owned()));
        }
        Ok(())
    }

    if let Some(state) = &mut input.state {
        for object in &mut state.objects {
            if let Some(reference) = &mut object.definition {
                resolve(reference, pack)?;
            }
        }
    }
    for action in &mut input.actions {
        if let Some(Cast(cast)) = &mut action.kind
            && let Some(Definition(reference)) =
                cast.source.as_mut().and_then(|source| source.kind.as_mut())
        {
            resolve(reference, pack)?;
        }
    }
    Ok(())
}

fn check_cards(input: &proto::ComplianceInput, pack: &CardPack) -> Result<()> {
    let objects = input
        .state
        .iter()
        .flat_map(|state| &state.objects)
        .filter_map(|object| object.definition.as_ref());
    let casts = input.actions.iter().filter_map(|action| {
        let Some(proto::action::Kind::Cast(cast)) = &action.kind else {
            return None;
        };
        match cast.source.as_ref()?.kind.as_ref()? {
            proto::object_source_ref::Kind::Definition(definition) => Some(definition),
            proto::object_source_ref::Kind::Object(_) => None,
        }
    });
    for definition in objects.chain(casts) {
        let Some(proto::definition_ref::Kind::OracleName(name)) = &definition.kind else {
            return Err(unsupported("fixture definitions must name printed cards"));
        };
        if card(name).is_none() {
            return Err(unsupported(format!("Cantrip has no card {name:?}")));
        }
        if pack.id_for_name(name).is_none() {
            return Err(unsupported(format!("Vizier has no admitted card {name:?}")));
        }
    }
    Ok(())
}

fn fixture_error(error: vizier_compliance::ComplianceError) -> (u8, String) {
    use vizier_compliance::ComplianceErrorKind;
    let code = match error.kind() {
        ComplianceErrorKind::RecipientRejected => 1,
        ComplianceErrorKind::Unsupported => 3,
        ComplianceErrorKind::EngineFault => 4,
        _ => 2,
    };
    (code, error.to_string())
}

fn validate(input: &proto::ComplianceInput) -> Result<()> {
    let header = input
        .header
        .as_ref()
        .ok_or_else(|| invalid("missing header"))?;
    if header.language_version == 5 && header.oracle_release != ORACLE_RELEASE {
        return Err(invalid("wrong Oracle release for an Oracle ID fixture"));
    }
    if header.format.is_some() || header.tags.iter().any(|tag| tag.starts_with("boundary:")) {
        return Err(unsupported("custom formats and recipient-boundary cases"));
    }
    if !input.definitions.is_empty() {
        return Err(unsupported("fixture-local definitions"));
    }
    let state = input
        .state
        .as_ref()
        .ok_or_else(|| invalid("missing state"))?;
    if state
        != &(proto::StateDescriptor {
            players: state.players.clone(),
            objects: state.objects.clone(),
            mana_pools: state.mana_pools.clone(),
            turn: state.turn.clone(),
            priority: state.priority.clone(),
            ..Default::default()
        })
    {
        return Err(unsupported(
            "fixture setup outside players, objects, turn, priority and mana",
        ));
    }
    if state
        .objects
        .iter()
        .any(|object| object.alias.starts_with("fixture_mana_source_"))
    {
        return Err(invalid("reserved fixture mana-source alias"));
    }
    for action in &input.actions {
        player(action.actor.as_deref().unwrap_or_default())?;
        match action.kind.as_ref() {
            Some(proto::action::Kind::Cast(cast)) => {
                if matches!(
                    cast.source.as_ref().and_then(|source| source.kind.as_ref()),
                    Some(proto::object_source_ref::Kind::Object(alias)) if alias.ends_with("#back")
                ) {
                    return Err(unsupported("back-face casts"));
                }
                if let Some(choices) = &cast.choices
                    && (choices
                        != &(proto::ChoiceSet {
                            target_groups: choices.target_groups.clone(),
                            ..Default::default()
                        })
                        || choices.target_groups.len() > 1
                        || choices.target_groups.iter().any(|group| {
                            group.occurrence != 1
                                || group.targets.len() != 1
                                || !group.divisions.is_empty()
                                || !matches!(
                                    group.targets[0].kind,
                                    Some(
                                        proto::target_ref::Kind::Player(_)
                                            | proto::target_ref::Kind::Object(_)
                                    )
                                )
                        }))
                {
                    return Err(unsupported("cast choices beyond one target"));
                }
            }
            Some(proto::action::Kind::Play(play)) if !play.object.ends_with("#back") => {}
            Some(proto::action::Kind::PassPriority(_)) => {}
            _ => {
                return Err(unsupported(
                    "action outside cast, play land and pass priority",
                ));
            }
        }
    }
    Ok(())
}

fn player(label: &str) -> Result<PlayerId> {
    match label {
        "A" => Ok(PlayerId(0)),
        "B" => Ok(PlayerId(1)),
        _ => Err(unsupported(format!(
            "player {label:?} outside two seats A and B"
        ))),
    }
}

fn label(player: PlayerId) -> &'static str {
    ["A", "B"][usize::from(player.0)]
}

struct Fixture {
    game: Game,
    aliases: BTreeMap<String, ObjectId>,
}

impl Fixture {
    fn new(input: &proto::ComplianceInput) -> Result<Self> {
        let state = input
            .state
            .as_ref()
            .ok_or_else(|| invalid("missing completed state"))?;
        let turn = state
            .turn
            .as_ref()
            .ok_or_else(|| invalid("missing completed turn"))?;
        let priority = state
            .priority
            .as_ref()
            .ok_or_else(|| invalid("missing completed priority"))?;
        let number =
            u32::try_from(turn.number).map_err(|_| unsupported("turn outside Cantrip range"))?;
        let active = player(&turn.active_player)?;
        let holder = player(priority.holder.as_deref().unwrap_or_default())?;
        if number == 0
            || turn.phase() != proto::Phase::PrecombatMain
            || turn.step() != proto::Step::None
            || turn.cleanup_iteration != 0
            || !turn.skipped.is_empty()
            || !turn.upcoming_players.is_empty()
            || !priority.available
            || !priority.passed.is_empty()
            || priority
                .started_with
                .as_deref()
                .is_some_and(|starter| starter != label(holder))
        {
            return Err(unsupported(
                "requires a precombat main fixture with a fresh priority round",
            ));
        }
        if state.players.len() != 2 {
            return Err(unsupported("two-player fixtures only"));
        }
        // A zero-card scenario deal would try to draw seven cards before the fixture exists.
        // Start with zero opening cards and install the fixture at the specified priority boundary.
        let mut game = Game::new(
            cards(),
            &Setup {
                decks: vec![Vec::new(), Vec::new()],
                seed: input
                    .header
                    .as_ref()
                    .and_then(|header| header.seed)
                    .unwrap_or(1),
                variant: vec![
                    cantrip_engine::SeatVariant {
                        starting_hand_size: Some(0),
                        ..Default::default()
                    };
                    2
                ],
                ..Default::default()
            },
        );
        game.state.update_turn(|value| {
            value.number = number;
            value.active = active;
            value.priority = holder;
            value.set_step(Step::PrecombatMain);
            value.began = true;
        });
        for descriptor in &state.players {
            let seat = player(&descriptor.player)?;
            if !descriptor.counters.is_empty()
                || !descriptor.designations.is_empty()
                || !descriptor.outside_game.is_empty()
                || descriptor.companion.is_some()
                || !descriptor.outside_game_definitions.is_empty()
                || descriptor.companion_definition.is_some()
                || !matches!(
                    descriptor.participation(),
                    proto::Participation::Unspecified | proto::Participation::Playing
                )
                || !(descriptor.decision_authority.is_empty()
                    || descriptor.decision_authority == descriptor.player)
                || descriptor
                    .turn_usage
                    .as_ref()
                    .is_some_and(|usage| usage != &proto::TurnUsage::default())
                || descriptor.companion_deck_minimum != 0
            {
                return Err(unsupported("player fixture fields beyond life"));
            }
            let life = i32::try_from(descriptor.life)
                .map_err(|_| unsupported("life outside Cantrip range"))?;
            game.state.update_player(seat, |p| {
                p.life = life;
                p.starting_hand_size = 7;
            });
        }
        let mut aliases = BTreeMap::new();
        for object in &state.objects {
            let Some(proto::definition_ref::Kind::OracleName(name)) = object
                .definition
                .as_ref()
                .and_then(|value| value.kind.as_ref())
            else {
                return Err(unsupported("fixture objects must name printed cards"));
            };
            let definition =
                card(name).ok_or_else(|| unsupported(format!("Cantrip has no card {name:?}")))?;
            let owner = player(&object.owner)?;
            let controller = player(&object.controller)?;
            let region = object
                .zone
                .as_ref()
                .ok_or_else(|| invalid("object has no zone"))?;
            let zone = match region.kind() {
                proto::ZoneKind::Battlefield => Zone::BATTLEFIELD,
                proto::ZoneKind::Hand => Zone::hand(owner),
                proto::ZoneKind::Library => Zone::library(owner),
                proto::ZoneKind::Graveyard => Zone::graveyard(owner),
                proto::ZoneKind::Exile => Zone::exile(owner),
                proto::ZoneKind::Command
                    if object.alias.starts_with("fixture_mana_source_")
                        && cards().get(definition).supertypes.basic =>
                {
                    Zone::COMMAND
                }
                other => return Err(unsupported(format!("fixture zone {other:?}"))),
            };
            if region
                .player
                .as_deref()
                .is_some_and(|value| value != label(owner))
                || region.team.is_some()
                || region.extension_key.is_some()
                || object.face.as_ref().is_some_and(|face| {
                    face.face != "front" || face.face_down || face.orientation != "normal"
                })
                || object.phased_out
                || !object.counters.is_empty()
                || object.commander.is_some()
                || !matches!(
                    object.role(),
                    proto::ObjectRole::ZoneCard | proto::ObjectRole::Permanent
                )
                || ((zone == Zone::BATTLEFIELD) != (object.role() == proto::ObjectRole::Permanent))
                || (zone != Zone::BATTLEFIELD
                    && (controller != owner || object.tapped || object.damage != 0))
            {
                return Err(unsupported(format!("fixture state of ${}", object.alias)));
            }
            let mut value = Obj::new(definition, owner, zone);
            value.controller = controller;
            value.tapped = object.tapped;
            value.damage = u32::try_from(object.damage).map_err(|_| invalid("invalid damage"))?;
            value.controlled_since = match object.controlled_since {
                -1 => 0,
                value => u32::try_from(value)
                    .map_err(|_| unsupported("fixture controlled_since out of range"))?,
            };
            let id = game.state.push_obj(value);
            game.state.give_new_timestamp(id);
            game.state.zone_push(zone, id);
            if aliases.insert(object.alias.clone(), id).is_some() {
                return Err(invalid(format!("duplicate alias ${}", object.alias)));
            }
        }
        for descriptor in &state.zones {
            let Some(region) = &descriptor.zone else {
                continue;
            };
            if !matches!(
                region.kind(),
                proto::ZoneKind::Library | proto::ZoneKind::Graveyard
            ) {
                continue;
            }
            let order = match region.kind() {
                proto::ZoneKind::Library => descriptor.objects.iter().rev().collect::<Vec<_>>(),
                proto::ZoneKind::Graveyard => descriptor.objects.iter().collect::<Vec<_>>(),
                _ => unreachable!("ordered fixture zones"),
            };
            for alias in order {
                let id = *aliases
                    .get(alias)
                    .ok_or_else(|| invalid("unbound ordered zone alias"))?;
                let zone = game.state.obj(id).zone;
                game.state.zone_remove(zone, id);
                game.state.zone_push(zone, id);
            }
        }
        for pool in &state.mana_pools {
            let seat = player(&pool.player)?;
            for unit in &pool.units {
                let kind = match unit.kind() {
                    proto::ManaKind::White => Mana::W,
                    proto::ManaKind::Blue => Mana::U,
                    proto::ManaKind::Black => Mana::B,
                    proto::ManaKind::Red => Mana::R,
                    proto::ManaKind::Green => Mana::G,
                    proto::ManaKind::Colorless => Mana::C,
                    other => return Err(unsupported(format!("mana kind {other:?}"))),
                };
                if !unit.restrictions.is_empty()
                    || !unit.riders.is_empty()
                    || !matches!(
                        unit.expires(),
                        proto::ManaExpiry::Step | proto::ManaExpiry::Never
                    )
                {
                    return Err(unsupported("restricted, riding or extended-duration mana"));
                }
                let amount =
                    u32::try_from(unit.amount).map_err(|_| invalid("invalid mana amount"))?;
                let source = unit
                    .source
                    .as_ref()
                    .and_then(|alias| aliases.get(alias))
                    .copied()
                    .ok_or_else(|| invalid("unknown mana source"))?;
                game.state
                    .add_mana(seat, kind, amount, source, None, ManaLasts::Step, unit.snow);
            }
        }
        game.state.frame_push(Frame::new(FrameKind::Priority));
        game.run();
        Ok(Self { game, aliases })
    }

    fn object(&self, name: &str) -> Result<ObjectId> {
        let mut id = *self
            .aliases
            .get(name)
            .ok_or_else(|| invalid(format!("unknown alias ${name}")))?;
        while let Some(next) = self.game.state.obj(id).became {
            id = next;
        }
        Ok(id)
    }

    fn target(&self, target: &proto::TargetRef) -> Result<Target> {
        match &target.kind {
            Some(proto::target_ref::Kind::Player(target)) => Ok(Target::Player(player(target)?)),
            Some(proto::target_ref::Kind::Object(alias)) => Ok(Target::Object(self.object(alias)?)),
            _ => Err(unsupported("target beyond a player or object")),
        }
    }

    fn execute(&mut self, action: &proto::Action) -> Result<()> {
        let actor = player(action.actor.as_deref().unwrap_or_default())?;
        match action
            .kind
            .as_ref()
            .ok_or_else(|| invalid("missing action kind"))?
        {
            proto::action::Kind::PassPriority(_) => self.pass(actor),
            proto::action::Kind::Play(play) => {
                let object = self.object(&play.object)?;
                self.act(actor, ActionKind::PlayLand, object, None)
            }
            proto::action::Kind::Cast(cast) => {
                let Some(proto::object_source_ref::Kind::Object(alias)) =
                    cast.source.as_ref().and_then(|value| value.kind.as_ref())
                else {
                    return Err(unsupported("cast source was not resolved to an object"));
                };
                let object = self.object(alias)?;
                let target = cast
                    .choices
                    .as_ref()
                    .and_then(|choices| choices.target_groups.first())
                    .map(|group| self.target(&group.targets[0]))
                    .transpose()?;
                self.act(actor, ActionKind::CastSpell, object, target)?;
                self.complete_cast()?;
                if let Some(name) = &cast.alias {
                    if self.aliases.get(name).is_some_and(|id| *id != object) {
                        return Err(invalid(format!("duplicate cast alias ${name}")));
                    }
                    self.aliases.insert(name.clone(), object);
                }
                if !cast.hold {
                    self.settle()?;
                }
                Ok(())
            }
            _ => Err(unsupported("unhandled action")),
        }
    }

    fn act(
        &mut self,
        actor: PlayerId,
        kind: ActionKind,
        object: ObjectId,
        target: Option<Target>,
    ) -> Result<()> {
        let request = self
            .game
            .pending()
            .ok_or_else(|| illegal("game has no pending priority"))?;
        let RequestKind::Priority { options } = &request.kind else {
            return Err(unsupported("action encountered a nonpriority decision"));
        };
        let option = options
            .iter()
            .find(|option| {
                option.source == Some(object)
                    && option.kind == kind
                    && option.index == 0
                    && option.granted_by.is_none()
                    && option.paid_by.is_none()
            })
            .ok_or_else(|| {
                illegal(format!(
                    "{kind:?} for {} was not offered",
                    self.game.name(object)
                ))
            })?;
        if target.is_none() && option.targets_required > 0 {
            return Err(unsupported("cast needs an explicit target"));
        }
        let mut action = Action::of(option);
        action.targets.extend(target);
        self.answer(actor, Answer::Act(action))
    }

    fn answer(&mut self, actor: PlayerId, answer: Answer) -> Result<()> {
        let request = self
            .game
            .pending()
            .ok_or_else(|| illegal("game has no pending decision"))?;
        self.game
            .answer(request.id, actor, answer)
            .map_err(|error| illegal(format!("{error:?}")))
    }

    fn complete_cast(&mut self) -> Result<()> {
        let mut plan = PayPlan::new(None, Default::default());
        for _ in 0..LIMIT {
            let Some(request) = self.game.pending() else {
                break;
            };
            let answer = match &request.kind {
                RequestKind::Priority { .. } => break,
                RequestKind::PayCosts {
                    announcing: false, ..
                } => auto_pay(&self.game, request, &mut plan)
                    .map_err(unsupported)?
                    .ok_or_else(|| {
                        unsupported("payment needs sources outside the fixture's floating mana")
                    })?,
                _ => return Err(unsupported("cast opened an unsupported decision")),
            };
            self.answer(request.player, answer)?;
        }
        if !self.game.is_over()
            && !matches!(
                self.game.pending().map(|req| &req.kind),
                Some(RequestKind::Priority { .. })
            )
        {
            return Err((4, "cast exceeded the decision limit".into()));
        }
        Ok(())
    }

    fn pass(&mut self, actor: PlayerId) -> Result<()> {
        if !matches!(
            self.game.pending().map(|req| &req.kind),
            Some(RequestKind::Priority { .. })
        ) {
            return Err(unsupported("pass outside a priority boundary"));
        }
        self.answer(actor, Answer::Pass)
    }

    fn settle(&mut self) -> Result<()> {
        for _ in 0..LIMIT {
            if self.game.state.stack.is_empty() || self.game.is_over() {
                return Ok(());
            }
            let actor = self
                .game
                .pending()
                .ok_or_else(|| (4, "stack has no decision".into()))?
                .player;
            self.pass(actor)?;
        }
        Err((4, "stack exceeded the automatic pass limit".into()))
    }
}

#[cfg(test)]
mod oracle_catalog_tests {
    use super::*;

    const BOLT: &str =
        include_str!("../../../../compliance/cases/foundation/01-life/bolt-damages-player.mtg");
    const BOLT_ID: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
    const BEARS_ID: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

    fn bears_source() -> String {
        BOLT.replace(
            &format!("cast oracle \"{BOLT_ID}\" as $bolt targeting A"),
            &format!("cast oracle \"{BEARS_ID}\" as $bolt"),
        )
    }

    #[test]
    fn inferred_mana_matches_native_without_loading_native_pack() {
        let mut pack = None;
        let observation = run(BOLT.as_bytes(), &mut pack).expect("Cantrip inferred Bolt");
        assert!(pack.is_none(), "version 5 must not load the native pack");
        assert!(observation.lines().any(|line| line == "A.life = 17;"));

        let native_pack = scenario_pack::load().unwrap();
        let parsed = vizier_compliance::parse_input(BOLT, "bolt").unwrap();
        let native = vizier_compliance::elaborate_input(parsed.clone(), &native_pack).unwrap();
        let mut independent = parsed;
        cantrip_elaboration::resolve_ids(&mut independent).unwrap();
        let independent = vizier_compliance::elaborate_input_with_catalog(
            independent,
            &cantrip_elaboration::CantripCatalog,
        )
        .unwrap();
        let native_state = native.state.unwrap();
        let independent_state = independent.state.unwrap();
        assert_eq!(native_state.mana_pools, independent_state.mana_pools);
        let defaults = |state: &proto::StateDescriptor| {
            state
                .objects
                .iter()
                .filter(|object| object.alias.starts_with("default_mana_source_"))
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(defaults(&native_state), defaults(&independent_state));
    }

    #[test]
    fn repeated_symbols_preserve_native_default_sources() {
        let source = BOLT.replace(BOLT_ID, "cc187110-1148-4090-bbb8-e205694a39f5");
        let parsed = vizier_compliance::parse_input(&source, "counterspell-cost").unwrap();
        let native =
            vizier_compliance::elaborate_input(parsed.clone(), &scenario_pack::load().unwrap())
                .unwrap();
        let mut independent = parsed;
        cantrip_elaboration::resolve_ids(&mut independent).unwrap();
        let independent = vizier_compliance::elaborate_input_with_catalog(
            independent,
            &cantrip_elaboration::CantripCatalog,
        )
        .unwrap();
        let native_state = native.state.unwrap();
        let independent_state = independent.state.unwrap();
        assert_eq!(native_state.mana_pools, independent_state.mana_pools);
        let defaults = |state: &proto::StateDescriptor| {
            state
                .objects
                .iter()
                .filter(|object| object.alias.starts_with("default_mana_source_"))
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(defaults(&native_state), defaults(&independent_state));
        assert_eq!(defaults(&native_state).len(), 2);
    }

    #[test]
    fn cantrip_card_missing_from_native_pack_can_be_cast() {
        const SOUL_SCAR: &str = "009240f3-b7f8-4cbe-a3e9-974da66fb62c";
        assert!(
            scenario_pack::load()
                .unwrap()
                .id_for_oracle(SOUL_SCAR)
                .is_none()
        );
        let source = BOLT.replace(
            &format!("cast oracle \"{BOLT_ID}\" as $bolt targeting A"),
            &format!("cast oracle \"{SOUL_SCAR}\" as $mage"),
        );
        let mut pack = None;
        let observation = run(source.as_bytes(), &mut pack).expect("Cantrip-only card");
        assert!(pack.is_none());
        assert!(
            observation.contains("$mage.zone = battlefield;"),
            "{observation}"
        );
    }

    #[test]
    fn explicit_mana_bypasses_limited_inference() {
        let source = bears_source();
        let mut pack = None;
        assert_eq!(run(source.as_bytes(), &mut pack).unwrap_err().0, 3);
        let explicit = source.replace(
            "player A { life = 20; }",
            "player A { life = 20; } mana B = { colorless: 1, green: 1 };",
        );
        let observation = run(explicit.as_bytes(), &mut pack).expect("explicit mana");
        assert!(observation.contains("legal;"));
        let bolt = BOLT.replace(
            "player A { life = 20; }",
            "player A { life = 20; } mana B = { red: 1 };",
        );
        let bolt_observation = run(bolt.as_bytes(), &mut pack).expect("explicit Bolt mana");
        assert!(bolt_observation.contains("A.life = 17;"));
        assert!(pack.is_none());
    }

    #[test]
    fn unknown_real_missing_and_name_collision_remain_distinct() {
        let mut pack = None;
        let malformed = BOLT.replace(BOLT_ID, "bad");
        assert_eq!(run(malformed.as_bytes(), &mut pack).unwrap_err().0, 2);
        let unknown = BOLT.replace(BOLT_ID, "00000000-0000-4000-8000-000000000000");
        assert_eq!(run(unknown.as_bytes(), &mut pack).unwrap_err().0, 2);
        let missing = BOLT.replace(BOLT_ID, "00037840-6089-42ec-8c5c-281f9f474504");
        assert_eq!(run(missing.as_bytes(), &mut pack).unwrap_err().0, 3);
        let collision = BOLT.replace(BOLT_ID, "0e99efaf-6402-44c5-ae8b-1f5bb1b68333");
        assert_eq!(run(collision.as_bytes(), &mut pack).unwrap_err().0, 3);
        let cost_collision = BOLT.replace(BOLT_ID, "191634b4-42e5-499f-a1a8-1d0407626be8");
        assert_eq!(run(cost_collision.as_bytes(), &mut pack).unwrap_err().0, 3);
        assert!(pack.is_none());
    }

    #[test]
    fn legacy_fixture_still_uses_native_pack() {
        let source = BOLT
            .replace("compliance = 5;", "compliance = 3;")
            .replace(&format!("oracle \"{BOLT_ID}\""), "\"Lightning Bolt\"");
        let mut pack = None;
        let observation = run(source.as_bytes(), &mut pack).expect("legacy Bolt");
        assert!(observation.contains("A.life = 17;"));
        assert!(pack.is_some());
    }
}
