//! A public ballot is one ordered decision shared by the voters (CR 701).
//! Its captures are available only after all voters have answered.
use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::{operation, vocabulary, voting_choices};
use crate::compiler_voting::{self, VotingSelection};
use ir::{Ballot, ObjectFilter as Filter, PlayerRef::AbilityController, PlayerSet, VoteOption};
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, ActionSuspension, Capability, CaptureKind, CaptureSpec, DurationKind,
    IntegerComparison, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramAction, QueryKind,
    RegionKind, Register, SecretVoters, TALLIED_PLAYERS_CAPTURE, VOTE_FIRST_COUNT_CAPTURE,
    VOTE_FIRST_VOTERS_CAPTURE, VOTE_OBJECTS_CAPTURE, VOTE_OPTIONS_CAPTURE,
    VOTE_SECOND_COUNT_CAPTURE, VOTE_SECOND_VOTERS_CAPTURE, ValueType, VoteDomain,
};

#[derive(Debug)]
pub(super) struct Vote {
    pub domain: VoteDomain,
    pub stage: voting_choices::Stage,
    zone: Option<RegionKind>,
}

/// Whether the ballot of this program names players.
pub(super) fn names_players(scope: &Scope) -> bool {
    matches!(
        scope.vote.as_deref().map(|vote| &vote.domain),
        Some(VoteDomain::Players { .. })
    )
}

/// "The number of votes": of one option, or those that a player received.
pub(super) fn count(
    lowering: &mut Lowering,
    scope: &mut Scope,
    option: &VoteOption,
) -> Lowered<Register> {
    if let VoteOption::Player(player) = option
        && names_players(scope)
    {
        let player = super::players::lower_player(lowering, scope, player)?;
        return Ok(votes_of(scope, player));
    }
    tally(lowering, scope, option, None)
}

/// The votes that one player received: the list of the named players holds
/// them once for each vote.
fn votes_of(scope: &mut Scope, player: Register) -> Register {
    let named = load(scope, TALLIED_PLAYERS_CAPTURE, ValueType::PlayerSet);
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::PlayerCount,
        inputs: vec![player, named],
    });
    out
}

/// Whether the ballot of this program is over numbers.
pub(super) fn chooses_numbers(scope: &Scope) -> bool {
    matches!(
        scope.vote.as_deref().map(|vote| &vote.domain),
        Some(VoteDomain::Number { .. })
    )
}

pub(crate) fn controller_ordered_ballot(instruction: &ir::Instruction) -> Option<&Ballot> {
    let ir::Instruction::ForEachPlayer {
        players: PlayerSet::All,
        binding,
        starting_with: Some(AbilityController),
        in_chosen_direction: false,
        body,
    } = instruction
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Vote {
                    actor: PlayerSet::One(ir::PlayerRef::Bound(voter)),
                    ballot,
                    secret: false,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (voter.0 == binding.0).then_some(ballot)
}

/// "Each player secretly votes for ...": the ballot, and whether only the
/// opponents of the controller vote.
pub(super) fn secret_ballot(instruction: &ir::Instruction) -> Option<(&Ballot, bool)> {
    let ir::Instruction::ForEachPlayer {
        players,
        binding,
        starting_with: None,
        in_chosen_direction: false,
        body,
    } = instruction
    else {
        return None;
    };
    let opponents_only = matches!(players, PlayerSet::OpponentsOf(AbilityController));
    if !(opponents_only || matches!(players, PlayerSet::All)) {
        return None;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Vote {
                    actor: PlayerSet::One(ir::PlayerRef::Bound(voter)),
                    ballot,
                    secret: true,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (voter.0 == binding.0).then_some((ballot, opponents_only))
}

/// "Then those votes are revealed": a secret vote shows its answers with the
/// last one, so the instruction adds nothing to the program.
pub(super) fn reveals(scope: &Scope, operation: &ir::Operation) -> bool {
    let domain = scope.vote.as_deref().map(|vote| &vote.domain);
    matches!(
        operation,
        ir::Operation::RevealChoices {
            kind: ir::ValueKind::Word
        }
    ) && matches!(domain, Some(VoteDomain::Secret { .. }))
        || matches!(
            operation,
            ir::Operation::RevealChoices {
                kind: ir::ValueKind::Number
            }
        ) && chooses_numbers(scope)
        || matches!(
            operation,
            ir::Operation::RevealChoices {
                kind: ir::ValueKind::Player
            }
        ) && names_players(scope)
        || matches!(
            operation,
            ir::Operation::RevealChoices {
                kind: ir::ValueKind::Object
            }
        ) && matches!(
            domain,
            Some(VoteDomain::SecretObjects { .. } | VoteDomain::Chosen { .. })
        )
}

pub(super) fn card_type(filter: &Filter) -> Option<crate::PermanentType> {
    let Filter::CardType(kind) = filter else {
        return None;
    };
    vocabulary::permanent_type(kind)
}

/// Only the domain grants permission to inspect candidates.
pub(crate) fn candidates(ballot: &Ballot) -> Option<VotingSelection> {
    if let Ballot::Objects(set) = ballot
        && let Some(Filter::AllOf(parts)) = set.battlefield_filter()
        && let [Filter::Not(excluded), Filter::ControlledBy(players)]
        | [Filter::ControlledBy(players), Filter::Not(excluded)] = parts.as_slice()
        && matches!(players, PlayerSet::OthersThan(AbilityController))
    {
        return Some(VotingSelection {
            region: RegionKind::Battlefield,
            types: Vec::new(),
            excluded: vec![card_type(excluded)?],
            not_controller: true,
        });
    }
    if let Ballot::Objects(set) = ballot
        && let Some(filter @ Filter::CardType(_)) = set.battlefield_filter()
    {
        return Some(VotingSelection {
            region: RegionKind::Battlefield,
            types: vec![card_type(filter)?],
            excluded: Vec::new(),
            not_controller: false,
        });
    }
    if let Ballot::GraveyardCards(Filter::AllOf(parts)) = ballot
        && let [Filter::AnyOf(types), Filter::InZone(zone)]
        | [Filter::InZone(zone), Filter::AnyOf(types)] = parts.as_slice()
        && matches!(
            zone,
            ir::ZoneScope::Players {
                players: PlayerSet::One(AbilityController),
                zone: ir::EventZone::Graveyard
            }
        )
        && !types.is_empty()
    {
        return Some(VotingSelection {
            region: RegionKind::Graveyard,
            types: types.iter().map(card_type).collect::<Option<Vec<_>>>()?,
            excluded: Vec::new(),
            not_controller: false,
        });
    }
    None
}

pub(crate) fn colors(colors: &[ir::ManaColor]) -> Option<VoteDomain> {
    let mut mask = 0;
    for color in colors {
        let bit = vocabulary::fixed_color(color)?.runtime_bit();
        if bit == 0 || mask & bit != 0 {
            return None;
        }
        mask |= bit;
    }
    (mask != 0).then_some(VoteDomain::Colors(mask))
}

fn domain(ballot: &Ballot) -> Option<(VoteDomain, Option<VotingSelection>)> {
    match ballot {
        Ballot::Words(words) if words.len() == 2 => {
            let named = VoteDomain::Named(words.iter().map(|s| s.to_ascii_lowercase()).collect());
            named.is_valid().then_some((named, None))
        }
        Ballot::Objects(_) | Ballot::GraveyardCards(_) => {
            Some((VoteDomain::Objects, Some(candidates(ballot)?)))
        }
        // Only a secret ballot may be left empty.
        Ballot::UpToOne(set) => Some((
            VoteDomain::SecretObjects { up_to_one: true },
            Some(candidates(&Ballot::Objects(set.clone()))?),
        )),
        Ballot::Colors(options) => Some((colors(options)?, None)),
        Ballot::Players(PlayerSet::All) => Some((VoteDomain::Players { others_only: false }, None)),
        // The voter is the only player that a ballot can bind.
        Ballot::Players(PlayerSet::OthersThan(ir::PlayerRef::Bound(_))) => {
            Some((VoteDomain::Players { others_only: true }, None))
        }
        Ballot::Players(_) | Ballot::Words(_) => None,
    }
}

/// A secret choice of objects or numbers opens its program. A ballot that the
/// grammar names can follow other instructions: the resolution keeps them as
/// its committed prefix.
fn opening_gap(scope: &Scope, domain: Option<&VoteDomain>) -> Option<&'static str> {
    // "You and target opponent" announce that one target and no other.
    let pair = matches!(
        domain,
        Some(
            VoteDomain::Number {
                voters: SecretVoters::ControllerAndTarget,
                ..
            } | VoteDomain::Chosen {
                voters: SecretVoters::ControllerAndTarget,
                ..
            }
        )
    );
    if scope.extent != Extent::Step || domain.is_some() && !scope.emitter.body_is_empty() {
        Some("no vote after another instruction of the program")
    } else if pair && !scope.bindings.single_player_target() {
        Some("no choice of the controller and one target player beside other targets")
    } else if domain.is_some() && !pair && scope.bindings.announces() {
        Some("no vote in a resolution with targets")
    } else if scope.vote.is_some() {
        Some("no second vote in one program")
    } else if !(matches!(scope.resolution, Resolution::Spell | Resolution::Triggered)
        || scope.source_entry
        || pair)
    {
        Some("no vote while an activated ability resolves")
    } else {
        None
    }
}

/// What the engine lacks for a ballot that has no domain here.
fn domain_gap(ballot: &Ballot) -> &'static str {
    match ballot {
        Ballot::Players(_) => "no vote for a player",
        Ballot::UpToOne(_) => "no ballot that a voter may leave empty",
        Ballot::Words(_) => "no tally of more than two words",
        Ballot::Objects(_) | Ballot::GraveyardCards(_) => "no ballot over these objects",
        Ballot::Colors(_) => "no ballot over these colors",
    }
}

/// `secret` is a hidden ballot, and whether only opponents cast it.
pub(super) fn begin(
    lowering: &mut Lowering,
    scope: &mut Scope,
    ballot: &Ballot,
    secret: Option<bool>,
) -> Lowered<()> {
    if let Some(gap) = opening_gap(scope, None) {
        return Err(lowering.refuse("Ballot", ballot, NodeCapability::Engine(gap)));
    }
    let (domain, selection) = domain(ballot)
        // A public vote for a player has no tally yet.
        .filter(|(domain, _)| {
            secret.is_some()
                || !matches!(
                    domain,
                    VoteDomain::Players { .. } | VoteDomain::SecretObjects { .. }
                )
        })
        .ok_or_else(|| {
            lowering.refuse("Ballot", ballot, NodeCapability::Engine(domain_gap(ballot)))
        })?;
    let domain = match (secret, domain) {
        (None, domain)
        | (Some(false), domain @ (VoteDomain::Players { .. } | VoteDomain::SecretObjects { .. })) => {
            domain
        }
        (Some(opponents_only), VoteDomain::Named(names)) => VoteDomain::Secret {
            names,
            opponents_only,
        },
        (Some(false), VoteDomain::Objects) => VoteDomain::SecretObjects { up_to_one: false },
        (
            Some(_),
            VoteDomain::Objects
            | VoteDomain::SecretObjects { .. }
            | VoteDomain::Colors(_)
            | VoteDomain::Secret { .. }
            | VoteDomain::Number { .. }
            | VoteDomain::Players { .. }
            | VoteDomain::Chosen { .. },
        ) => {
            let gap = NodeCapability::Engine("no hidden ballot before the votes are revealed");
            return Err(lowering.refuse("Ballot", ballot, gap));
        }
    };
    conduct(lowering, scope, ("Ballot", ballot), domain, selection, None)
}

/// The secret choice of an object by each of its choosers, which the engine
/// asks as a ballot over the objects of `set`.
pub(super) fn begin_choices(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    domain: VoteDomain,
    set: &ir::ObjectSet,
) -> Lowered<()> {
    if let Some(gap) = opening_gap(scope, Some(&domain)) {
        return Err(lowering.refuse("Instruction", instruction, NodeCapability::Engine(gap)));
    }
    let (set, _) = super::objects::lower_objects(lowering, scope, set)?.into_set(scope);
    scope
        .emitter
        .capture(capture(VOTE_OBJECTS_CAPTURE, ValueType::ObjectSet));
    conduct(
        lowering,
        scope,
        ("Instruction", instruction),
        domain,
        None,
        Some(set),
    )
}

/// The secret choice of a number, which the engine asks as a ballot over
/// numbers.
pub(super) fn begin_numbers(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    domain: VoteDomain,
) -> Lowered<()> {
    if let Some(gap) = opening_gap(scope, Some(&domain)) {
        return Err(lowering.refuse("Instruction", instruction, NodeCapability::Engine(gap)));
    }
    conduct(
        lowering,
        scope,
        ("Instruction", instruction),
        domain,
        None,
        None,
    )
}

/// Ask every voter, after the candidates of an object ballot are read.
fn conduct<T: serde::Serialize>(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (kind, node): (&'static str, &T),
    domain: VoteDomain,
    selection: Option<VotingSelection>,
    chosen_from: Option<Register>,
) -> Lowered<()> {
    let source = if scope.source_entry || scope.resolution == Resolution::Triggered {
        scope.source_object().ok_or_else(|| {
            lowering.refuse(
                kind,
                node,
                NodeCapability::Engine("no vote from an ability without a source object"),
            )
        })?
    } else {
        scope.emitter.parameter(ValueType::Object)
    };
    let controller = scope.controller();
    scope.ability();
    let objects = if let Some(set) = chosen_from {
        set
    } else if let Some(filter) = &selection {
        let mut ops = Vec::new();
        let result = compiler_voting::select(
            filter,
            controller,
            |ty| scope.emitter.register(ty),
            &mut ops,
        );
        scope.emitter.require(Capability::RegionQuery);
        for op in ops {
            scope.emitter.push(op);
        }
        scope
            .emitter
            .capture(capture(VOTE_OBJECTS_CAPTURE, ValueType::ObjectSet));
        result
    } else {
        let out = scope.emitter.register(ValueType::ObjectSet);
        scope
            .emitter
            .push(Operation::AsObjectSet { out, input: source });
        out
    };
    let options = scope.emitter.register(ValueType::VoteDomain);
    scope.emitter.push(Operation::ConstVoteDomain {
        out: options,
        value: domain.clone(),
    });
    operation::apply(
        scope,
        ActionKind::ConductVote,
        vec![controller, objects, options],
        MAXIMUM_BOUNDED_ITEMS,
    );
    scope.vote = Some(Box::new(Vote {
        domain,
        stage: voting_choices::Stage::Open,
        zone: selection.map(|s| s.region),
    }));
    Ok(())
}

fn capture(tag: u16, value_type: ValueType) -> CaptureSpec {
    CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type,
    }
}

fn load(scope: &mut Scope, tag: u16, ty: ValueType) -> Register {
    scope.emitter.capture(capture(tag, ty));
    let out = scope.emitter.register(ty);
    scope.emitter.push(Operation::LoadCapture {
        out,
        capture_tag: tag,
    });
    out
}

impl Vote {
    pub(super) fn index(&self, option: &VoteOption) -> Option<usize> {
        let (VoteDomain::Named(names) | VoteDomain::Secret { names, .. }, VoteOption::Word(word)) =
            (&self.domain, option)
        else {
            return None;
        };
        names
            .iter()
            .position(|name| name.eq_ignore_ascii_case(word))
    }
}

/// The reads of the ballot besides its numbers: whether an option has a vote,
/// whether each vote is for it, and whether the member that a test binds
/// voted for it (rule 701.38).
pub(super) fn condition(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Lowered<Register>> {
    scope.vote.as_ref()?;
    if let Some(chose) = super::secret_number::condition(scope, condition) {
        return Some(Ok(chose));
    }
    if let ir::Condition::PlayerState {
        player: ir::PlayerRef::Bound(binding),
        state: ir::PlayerState::ReceivedAVote,
    } = condition
        && names_players(scope)
    {
        let member = scope
            .loop_player
            .filter(|(bound, _)| *bound == binding.0)?
            .1;
        let named = load(scope, TALLIED_PLAYERS_CAPTURE, ValueType::PlayerSet);
        let out = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::PlayerInSet,
            inputs: vec![member, named],
        });
        return Some(Ok(out));
    }
    if let ir::Condition::Voted(option) = condition {
        return Some(got_a_vote(lowering, scope, option));
    }
    if let ir::Condition::AllVotedFor(option) = condition {
        // "Each opponent chose silence" asks the players who are still there:
        // none of them chose the other option (rule 800.4a).
        let voters = [VOTE_FIRST_VOTERS_CAPTURE, VOTE_SECOND_VOTERS_CAPTURE];
        return Some(
            named_index(lowering, scope, option)
                .map(|index| super::condition_leaf::nobody(scope, voters[1 - index])),
        );
    }
    let ir::Condition::VotedFor {
        player: ir::PlayerRef::Bound(binding),
        option,
    } = condition
    else {
        return None;
    };
    let member = scope
        .loop_player
        .filter(|(bound, _)| *bound == binding.0)?
        .1;
    Some(voted(lowering, scope, option, member))
}

/// Whether the option got a vote.
fn got_a_vote(
    lowering: &mut Lowering,
    scope: &mut Scope,
    option: &VoteOption,
) -> Lowered<Register> {
    let index = named_index(lowering, scope, option)?;
    let tags = [VOTE_FIRST_COUNT_CAPTURE, VOTE_SECOND_COUNT_CAPTURE];
    let count = load(scope, tags[index], ValueType::Int);
    let one = scope.emitter.constant(1);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        left: count,
        right: one,
        comparison: IntegerComparison::GreaterThanOrEqual,
    });
    Ok(out)
}

fn voted(
    lowering: &mut Lowering,
    scope: &mut Scope,
    option: &VoteOption,
    member: Register,
) -> Lowered<Register> {
    let index = named_index(lowering, scope, option)?;
    let tags = [VOTE_FIRST_VOTERS_CAPTURE, VOTE_SECOND_VOTERS_CAPTURE];
    let voters = load(scope, tags[index], ValueType::PlayerSet);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::PlayerInSet,
        inputs: vec![member, voters],
    });
    Ok(out)
}

fn named_index(lowering: &mut Lowering, scope: &Scope, option: &VoteOption) -> Lowered<usize> {
    scope
        .vote
        .as_ref()
        .and_then(|vote| vote.index(option))
        // The capture holds the counts of two options.
        .filter(|index| *index < 2)
        .ok_or_else(|| {
            let gap = if matches!(option, VoteOption::Player(_)) {
                "no vote for a player"
            } else if scope.vote.is_some() {
                "no tally of this option"
            } else {
                "no vote in this program"
            };
            lowering.refuse("VoteOption", option, NodeCapability::Engine(gap))
        })
}

/// With two words the tie policy determines which comparison is needed.
pub(super) fn tally(
    lowering: &mut Lowering,
    scope: &mut Scope,
    option: &VoteOption,
    ties: Option<bool>,
) -> Lowered<Register> {
    let index = named_index(lowering, scope, option)?;
    let tags = [VOTE_FIRST_COUNT_CAPTURE, VOTE_SECOND_COUNT_CAPTURE];
    let left = load(scope, tags[index], ValueType::Int);
    let Some(ties) = ties else {
        return Ok(left);
    };
    let right = load(scope, tags[1 - index], ValueType::Int);
    let out = scope.emitter.register(ValueType::Bool);
    let comparison = if ties {
        IntegerComparison::GreaterThanOrEqual
    } else {
        IntegerComparison::GreaterThan
    };
    scope.emitter.push(Operation::CompareInt {
        out,
        left,
        right,
        comparison,
    });
    Ok(out)
}

/// "If no creature got votes": no voter named an object. An object that was
/// named and is gone still got its votes.
pub(super) fn no_votes(scope: &mut Scope) -> Option<Register> {
    if !matches!(
        scope.vote.as_deref().map(|vote| &vote.domain),
        Some(VoteDomain::SecretObjects { .. })
    ) {
        return None;
    }
    let cast = load(scope, VOTE_FIRST_COUNT_CAPTURE, ValueType::Int);
    let zero = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::ConstInt {
        out: zero,
        value: 0,
    });
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out,
        left: cast,
        right: zero,
        comparison: IntegerComparison::Equal,
    });
    Some(out)
}

pub(super) fn winners(scope: &mut Scope, objects: &ir::ObjectSet) -> Option<Register> {
    if chosen(scope, objects) {
        return Some(load(scope, VOTE_OBJECTS_CAPTURE, ValueType::ObjectSet));
    }
    let zone = scope.vote.as_ref()?.zone?;
    let ir::ObjectSet::Zone {
        scope: region,
        kind,
        filter: Filter::State(ir::ObjectState::MostVotes),
    } = objects
    else {
        return None;
    };
    if !matches!(
        (zone, region, kind),
        (
            RegionKind::Battlefield,
            ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            ir::ObjectKind::Permanent
        ) | (
            RegionKind::Graveyard,
            ir::ZoneScope::Players {
                players: PlayerSet::All,
                zone: ir::EventZone::Graveyard
            },
            ir::ObjectKind::Card
        )
    ) {
        return None;
    }
    Some(load(scope, VOTE_OBJECTS_CAPTURE, ValueType::ObjectSet))
}

/// "Each creature chosen this way" after a secret choice of objects.
fn chosen(scope: &Scope, objects: &ir::ObjectSet) -> bool {
    matches!(
        scope.vote.as_deref().map(|vote| &vote.domain),
        Some(VoteDomain::Chosen { .. })
    ) && matches!(
        objects,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: Filter::InSet(set),
        } if matches!(
            set.as_ref(),
            ir::ObjectSet::Earlier {
                what: ir::EarlierObjects::Selected,
                by: None
            }
        )
    )
}

pub(super) fn protect(scope: &mut Scope, operation: &ir::Operation) -> bool {
    if !matches!(
        scope.vote.as_deref().map(|v| &v.domain),
        Some(VoteDomain::Colors(_))
    ) || !scope.source_entry
    {
        return false;
    }
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
        changes,
        duration: ir::Duration::Indefinite,
        evaluation: ir::EffectEvaluation::Snapshot,
    } = operation
    else {
        return false;
    };
    let [ir::Change::GrantKeyword(ir::Keyword::Protection(quality))] = changes.as_slice() else {
        return false;
    };
    if !matches!(quality.as_ref(), ir::Protection::EachWinningColor) || !scope.final_step {
        return false;
    }
    let Some(source) = scope.source_object() else {
        return false;
    };
    scope
        .emitter
        .capture(capture(VOTE_OPTIONS_CAPTURE, ValueType::Int));
    scope.emitter.capture(CaptureSpec {
        tag: 0,
        kind: CaptureKind::SourceAtCreation,
        value_type: ValueType::Object,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: 0,
        value: source,
    });
    let out = scope.emitter.register(ValueType::Duration);
    scope.emitter.push(Operation::ConstDuration {
        out,
        value: DurationKind::Permanent,
    });
    let ability = scope.ability();
    operation::apply(
        scope,
        ActionKind::CreateContinuousEffect,
        vec![ability, out],
        1,
    );
    scope
        .continuous
        .push(compiler_voting::protection_contribution());
    true
}

pub(super) fn finish(
    lowering: &mut Lowering,
    body: &ir::Program,
    vote: Vote,
    program: &mut Program,
) -> Lowered<()> {
    if !matches!(vote.stage, voting_choices::Stage::Open) {
        return voting_choices::finish(lowering, body, vote, program);
    }
    // A vote is the sole suspension. Its continuation may perform ordinary
    // proposals and actions but cannot request any other decision.
    let invocations = vizier_rules::inspect_invocations(program);
    if invocations.actions.iter().all(|a| {
        a.kind == ActionKind::ConductVote
            || matches!(
                a.kind.invocation_suspension(a.integer_inputs.len()),
                ActionSuspension::Never
            )
    }) && !program.operations.iter().any(super::frame::has_choice)
        && !program.captures.is_empty()
    {
        return Ok(());
    }
    // A later choice waits like each other choice of a sequence.
    if vizier_rules::choice_prefix::staged_sequence(program) {
        return Ok(());
    }
    Err(lowering.refuse(
        "Program",
        body,
        NodeCapability::Engine("voting continuation"),
    ))
}

#[test]
fn vote_counts_are_bound_to_the_declared_options() {
    assert!(domain(&Ballot::Words(vec!["Yes".into(), "YES".into()])).is_none());
    assert!(domain(&Ballot::Words(vec!["Only".into()])).is_none());
    let mut scope = Scope::default();
    let word = |text: &str| VoteOption::Word(text.into());
    let mut lowering = Lowering::default();
    assert!(tally(&mut lowering, &mut scope, &word("time"), None).is_err());
    scope.vote = Some(Box::new(Vote {
        domain: VoteDomain::Named(vec!["time".into(), "money".into()]),
        zone: None,
        stage: voting_choices::Stage::Open,
    }));
    assert!(tally(&mut lowering, &mut scope, &word("other"), None).is_err());
    let result = tally(&mut lowering, &mut scope, &word("MONEY"), None).unwrap();
    let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
    assert!(
        matches!(program.operations.as_slice(),[Operation::LoadCapture{out,capture_tag:VOTE_SECOND_COUNT_CAPTURE},Operation::Return] if *out==result)
    );
}

#[test]
fn public_ballots_and_their_consumers_use_node_programs() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let mut refused = Vec::new();
    let mut checked = 0;
    for line in crate::published_test_sources::supported_source()
        .lines()
        .filter(|line| line.contains("each player votes for"))
    {
        let source: crate::CardSource = serde_json::from_str(line).unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        if path != super::CompilePath::Node {
            refused.push((
                source.name.clone(),
                compiler
                    .audit_nodes(&source)
                    .unwrap()
                    .into_iter()
                    .flat_map(|a| a.refusals)
                    .collect::<Vec<_>>(),
            ));
            continue;
        }
        let card = result.unwrap();
        // Other abilities can stand before or after the ballot, and a trigger
        // with two events gives one ability with the ballot for each.
        let mut ballots = 0;
        for ability in &card.abilities {
            let votes = ability
                .program
                .operations
                .iter()
                .filter(|operation| {
                    matches!(
                        operation,
                        Operation::ApplyAction {
                            kind: ActionKind::ConductVote,
                            ..
                        }
                    )
                })
                .count();
            if votes > 0 {
                assert_eq!(votes, 1, "{}", source.name);
                assert!(ability.spec.effects.is_empty(), "{}", source.name);
                // A ballot has no target. Another instruction of the same
                // text can have one.
                assert!(
                    ability.spec.targets.is_empty() || line.contains("arget player"),
                    "{}",
                    source.name
                );
                ballots += 1;
            }
        }
        assert!(ballots > 0, "{}", source.name);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        checked += 1;
    }
    assert!(refused.is_empty(), "{refused:?}");
    assert!(checked >= 9, "{checked}");
}
