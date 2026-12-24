//! Magic supplies sacrifice eligibility; the kernel owns group consumption.
use crate::game::command::{InitialMutation, InitialPlan};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{CauseRef, ObjectReference, RulesSource, TargetRef, ZoneChangeRequest};
use vizier_content_magic::DevourQuality;
use vizier_core::{ObjectId, PlayerId};

struct Rules<'a> {
    engine: &'a MagicEngine,
    player: PlayerId,
    /// What the devour ability sacrifices (rule 702.82a).
    quality: DevourQuality,
}
impl vizier_engine::object_cost::ObjectCostRules for Rules<'_> {
    type Choice = ObjectId;
    type Object = ObjectId;
    type Paid = ZoneChangeRequest;
    type Error = EngineFault;
    fn resolve(&self, choice: &ObjectId) -> Result<ObjectId, EngineFault> {
        self.engine
            .state
            .objects()
            .get(*choice)
            .map(|_| *choice)
            .ok_or(EngineFault::InvalidInFlightChoices)
    }
    fn eligible(&self, object: &ObjectId) -> Result<(), EngineFault> {
        if self.engine.controller(*object) != Some(self.player)
            || !super::has_quality(self.engine, *object, self.quality)
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        crate::game::sacrifice::request(self.engine.rules_query(), &TargetRef::Object(*object))?
            .ok_or(EngineFault::InvalidInFlightChoices)
            .map(|_| ())
    }
    fn repeated(&self) -> EngineFault {
        EngineFault::InvalidInFlightChoices
    }
    fn pay(&mut self, object: &ObjectId) -> Result<ZoneChangeRequest, EngineFault> {
        crate::game::sacrifice::request(self.engine.rules_query(), &TargetRef::Object(*object))?
            .ok_or(EngineFault::InvalidInFlightChoices)
    }
}

pub(super) fn requests(
    engine: &MagicEngine,
    player: PlayerId,
    quality: DevourQuality,
    objects: &[ObjectId],
) -> Result<Vec<ZoneChangeRequest>, EngineFault> {
    let mut rules = Rules {
        engine,
        player,
        quality,
    };
    vizier_engine::object_cost::execute(&mut rules, objects)
}

pub(in crate::game) fn preview(
    engine: &MagicEngine,
    object: ObjectId,
    requests: &[ZoneChangeRequest],
) -> Result<Option<MagicEngine>, EngineFault> {
    if requests.is_empty() {
        return Ok(None);
    }
    let mut view = engine.clone();
    let (state, _) = engine.preview_initial_mutations(
        &engine.state,
        RulesSource::Object(ObjectReference::Live(object)),
        CauseRef::Command(vizier_core::ClientCommandId(0)),
        vec![
            InitialMutation::Events(vec![crate::game::resolve::start_resolving(engine, object)]),
            InitialMutation::ZoneChanges(requests.to_vec()),
        ],
    )?;
    view.state = state;
    Ok(Some(view))
}

pub(in crate::game) struct Entry {
    pub object: ObjectId,
    pub successor: ObjectId,
    pub mutations: Vec<crate::state::MagicEventKind>,
    pub attacking: Option<crate::state::AttackingEntry>,
    pub sacrifices: Vec<ZoneChangeRequest>,
    pub reveals: Vec<ObjectId>,
}

pub(in crate::game) fn commit(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    mut entry: Entry,
) -> MagicOutcome {
    if entry.sacrifices.is_empty() && entry.reveals.is_empty() {
        return crate::game::sneak::commit_entry(
            engine,
            meta,
            entry.object,
            entry.successor,
            entry.mutations,
            entry.attacking,
        );
    }
    let source = RulesSource::Object(ObjectReference::Live(entry.object));
    let priority = engine.priority_starter();
    let start = entry.mutations.remove(0);
    let split = entry
        .mutations
        .iter()
        .position(|event| matches!(event, crate::state::MagicEventKind::ZoneChanged(_)))
        .expect("entry zone batch");
    let after = entry.mutations.split_off(split + 1);
    let mut mutations = vec![
        InitialMutation::Events(vec![start]),
        InitialMutation::Events(entry.mutations),
    ];
    if !entry.sacrifices.is_empty() {
        mutations.insert(1, InitialMutation::ZoneChanges(entry.sacrifices));
    }
    mutations.splice(1..1, entry.reveals.into_iter().map(InitialMutation::Reveal));
    if let Some(attacking) = entry.attacking {
        mutations.push(InitialMutation::EnterAttacking {
            target: entry.successor,
            entry: attacking,
        });
    }
    mutations.push(InitialMutation::Events(after));
    engine.commit_prepared_initial(
        meta,
        source,
        InitialPlan {
            lifelink: Vec::new(),
            mutations,
            mana_activations: Vec::new(),
        },
        Some(priority),
    )
}
