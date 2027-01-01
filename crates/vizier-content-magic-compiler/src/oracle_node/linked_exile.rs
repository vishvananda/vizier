//! CR 607.2a. A move into exile has no link unless an ability of this
//! face reads its arrivals. Link the declarations after frame lowering,
//! while each target, event and activation still has its own typed owner.

use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::{FaceRefusal, NodeAbility, NodeTriggered, acquired, activation, face_gates, trigger};
use crate::{AbilityZone, TriggerControllerScope, TriggerEventKind, TriggerStep, TriggerSubject};
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, LinkedExileProcedureKind, ValueType};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Release {
    Departure,
    Sacrifice,
    Hideaway,
}

/// The grammar's ExiledWith(Source) has no ordinal. Accumulate the unique
/// writer and reader across the face and fail closed on ambiguous links.
#[derive(Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts of one face are not mutually exclusive states"
)]
pub(crate) struct Face {
    ordinal: usize,
    writer: Option<usize>,
    hideaway: Option<usize>,
    reader: Option<(usize, Release)>,
    ambiguous: bool,
    /// An entry of the source writes the link.
    entry_writer: bool,
    owner_writer: Option<usize>,
    owner_reader: Option<usize>,
    /// A stored event predicate compares the subject to this source's record.
    comparison: bool,
    /// An ability of the face exiles by a cost or a replacement effect, which
    /// the engine's record of exiled cards does not take.
    unrecorded: bool,
}

impl Face {
    pub(super) fn at(self, ordinal: usize) -> Self {
        Self { ordinal, ..self }
    }

    /// Keep ordinary exiles ordinary until the return operand asks for a
    /// record. A competing move cannot supply or share the same link.
    pub(super) fn record_move(&mut self, eligible: bool, owner_writer: bool) {
        self.owner_writer = (owner_writer && !self.has_exile_move()).then_some(self.ordinal);
        if !eligible || self.writer.replace(self.ordinal).is_some() {
            self.ambiguous = true;
        }
    }

    pub(super) fn read_comparison(&mut self) {
        self.comparison = true;
    }

    pub(super) fn read_owner(&mut self) {
        if self.owner_reader.replace(self.ordinal).is_some() {
            self.owner_writer = None;
        }
    }

    pub(super) fn record_entry_writer(&mut self) {
        self.entry_writer = true;
    }

    pub(super) fn note_unrecorded_writer(&mut self, unrecorded: bool) {
        self.unrecorded = unrecorded;
    }

    pub(super) fn has_unrecorded_writer(self) -> bool {
        self.unrecorded
    }

    /// Whether the face's one entry exile can pair with a return as the
    /// source leaves the battlefield.
    pub(super) fn pairs_departure(self) -> bool {
        self.entry_writer && self.writer.is_some() && !self.ambiguous && self.reader.is_none()
    }

    /// Whether the face's one activated exile can pair with a return that
    /// follows a paid sacrifice of the source.
    pub(super) fn pairs_retention(self) -> bool {
        !self.entry_writer && self.writer.is_some() && !self.ambiguous && self.reader.is_none()
    }

    /// Whether a return to hand reads the hidden card of a hideaway.
    pub(super) fn pairs_hideaway(self) -> bool {
        self.hideaway.is_some() && self.writer.is_none() && !self.ambiguous && self.reader.is_none()
    }

    pub(super) fn record_hideaway(&mut self) {
        if self.hideaway.replace(self.ordinal).is_some() || self.writer.is_some() {
            self.ambiguous = true;
        }
    }

    pub(crate) fn has_exile_move(&self) -> bool {
        self.writer.is_some() || self.hideaway.is_some() || self.ambiguous
    }

    pub(super) fn paid_return(&self) -> bool {
        self.reader == Some((self.ordinal, Release::Sacrifice))
    }

    pub(crate) fn bind(
        self,
        lowered: &mut [NodeAbility],
        imprint: Option<acquired::Link>,
    ) -> Result<Option<acquired::Link>, FaceRefusal> {
        // A comparison uses the ordinary record of actual arrivals (607.2a).
        // Check the whole face here, including writers after the reader.
        if self.comparison
            && (self.writer.is_none()
                || self.ambiguous
                || self.unrecorded
                || self.hideaway.is_some()
                || self.reader.is_some()
                || self.owner_reader.is_some()
                || imprint.is_some())
        {
            return Err(FaceRefusal::LinkedExile);
        }
        if let Some(reader) = self.owner_reader {
            let writer = self.owner_writer.ok_or(FaceRefusal::LinkedExile)?;
            if self.reader.is_some()
                || self.hideaway.is_some()
                || self.unrecorded
                || imprint.is_some()
                || writer >= reader
                || !matches!(lowered.get(writer), Some(NodeAbility::Triggered(entry))
                    if zone_trigger(entry, true) && entry.body.targets.len() == 1)
                || !matches!(lowered.get(reader), Some(NodeAbility::Triggered(leave))
                    if zone_trigger(leave, false) && leave.body.targets.is_empty())
            {
                return Err(FaceRefusal::LinkedExile);
            }
            // The ordinary move records only actual arrivals. No return
            // action or persistent scheduled effect is needed.
            return Ok(None);
        }
        let Some((reader, release)) = self.reader else {
            return if let Some(writer) = self.hideaway {
                if self.ambiguous || self.writer.is_some() || imprint.is_some() {
                    Err(FaceRefusal::LinkedExile)
                } else {
                    Ok(Some(acquired::Link::writer_only(writer)))
                }
            } else {
                Ok(imprint)
            };
        };
        let writer = if release == Release::Hideaway {
            self.hideaway
        } else {
            self.writer
        }
        .ok_or(FaceRefusal::LinkedExile)?;
        if self.hideaway.is_some() && self.writer.is_some() {
            return Err(FaceRefusal::LinkedExile);
        }
        if self.ambiguous || imprint.is_some() || writer >= reader {
            return Err(FaceRefusal::LinkedExile);
        }
        let Some(NodeAbility::Triggered(returning)) = lowered.get(reader) else {
            return Err(FaceRefusal::LinkedExile);
        };
        if !release.accepts(returning) {
            return Err(FaceRefusal::LinkedExile);
        }
        match release {
            Release::Hideaway => Ok(Some(acquired::Link::new(writer, reader))),
            Release::Departure => {
                let NodeAbility::Triggered(entry) = &mut lowered[writer] else {
                    return Err(FaceRefusal::LinkedExile);
                };
                if !zone_trigger(entry, true)
                    || entry.body.targets.len() != 1
                    || !face_gates::only_moves_one_object(&entry.body.program)
                {
                    return Err(FaceRefusal::LinkedExile);
                }
                // The exiler's definition ID and the source incarnation own
                // this link. An entry that resolves after the leave event
                // still exiles its target (unlike a "while" duration).
                entry.body.program = vizier_content_magic::linked_target_exile_program::entry();
                Ok(Some(acquired::Link::new(writer, reader)))
            }
            Release::Sacrifice => {
                let NodeAbility::Activated(activated) = &mut lowered[writer] else {
                    return Err(FaceRefusal::LinkedExile);
                };
                // Repeated activations append to the source's retained
                // collection. Only the paid upkeep return reads that marker.
                let mut expected = activation::empty();
                expected.taps_source = true;
                expected
                    .mana_cost
                    .clone_from(&activated.activation.mana_cost);
                if activated.activation != expected
                    || activated.equip
                    || activated.keyword.is_some()
                    || activated.mana_ability
                    || activated.body.modes.is_some()
                    || activated.body.targets.len() != 1
                    || !face_gates::only_moves_one_object(&activated.body.program)
                {
                    return Err(FaceRefusal::LinkedExile);
                }
                activated.body.program = crate::compiler_linked_exile::program(
                    crate::EffectRecipient::Target,
                    LinkedExileProcedureKind::RetainTarget,
                    crate::AbilityKind::Activated,
                )
                .ok_or(FaceRefusal::LinkedExile)?;
                Ok(None)
            }
        }
    }
}

/// The entry trigger can be a "may": its controller then declines the whole
/// exile as it resolves (rule 603.5). The return is always mandatory.
fn zone_trigger(ability: &NodeTriggered, entry: bool) -> bool {
    let mut spec = trigger::spec(TriggerEventKind::ZoneChange, TriggerSubject::Source);
    spec.from_zone = (!entry).then_some(AbilityZone::Battlefield);
    spec.to_zone = entry.then_some(AbilityZone::Battlefield);
    let mut expected = super::NodeTrigger::single(spec, entry);
    expected.optional_resolution = entry && ability.trigger.optional_resolution;
    ability.trigger == expected
        && ability.zones.is_none()
        && ability.condition.is_none()
        && (entry || !ability.body.optional_resolution)
        && ability.body.modes.is_none()
}

impl Release {
    fn accepts(self, reader: &NodeTriggered) -> bool {
        if !reader.body.targets.is_empty() {
            return false;
        }
        match self {
            Self::Hideaway => {
                zone_trigger(reader, false)
                    && vizier_content_magic::decode_hideaway(&reader.body.program)
                        == Some((vizier_rules::HideawayProcedureKind::ReturnToHand, 0))
            }
            Self::Departure => {
                zone_trigger(reader, false)
                    && reader.body.program == vizier_content_magic::champion_program::leave()
            }
            Self::Sacrifice => {
                let mut spec = trigger::spec(TriggerEventKind::StepOrPhase, TriggerSubject::Any);
                spec.step = Some(TriggerStep::Upkeep);
                spec.controller_scope = TriggerControllerScope::SourceController;
                reader.trigger == super::NodeTrigger::single(spec, true)
                    && reader.condition.is_none()
                    && reader.zones.is_none()
                    && reader.body.optional_resolution
                    && reader.body.modes.is_none()
                    && reader.body.program
                        == crate::compiler_linked_exile::source_optional_sacrifice_and_return_program()
            }
        }
    }
}

/// Emit the deployed procedure with the controller and its typed mode/count.
pub(super) fn hideaway_program(
    kind: vizier_rules::HideawayProcedureKind,
    count: u16,
) -> vizier_rules::Program {
    let mut scope = Scope::default();
    let controller = scope.controller();
    let mode = scope.emitter.constant(i64::from(kind.tag()));
    let amount = scope.emitter.constant(i64::from(count));
    super::operation::apply(
        &mut scope,
        ActionKind::Hideaway,
        vec![controller, mode, amount],
        count.max(1),
    );
    scope
        .emitter
        .finish(vizier_rules::ProgramKind::TriggerResolution)
}

pub(super) fn return_to_hand(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Lowered<()> {
    if scope.resolution != Resolution::Triggered
        || scope.extent != Extent::Whole
        || scope.bindings.announces()
        || scope.optional_resolution
        || !scope.bindings.source_departed()
        || lowering.exile.reader.is_some()
        || !scope.emitter.body_is_empty()
    {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Binding("hideaway return"),
        ));
    }
    let player = scope.controller();
    let mode = scope.emitter.constant(i64::from(
        vizier_rules::HideawayProcedureKind::ReturnToHand.tag(),
    ));
    let amount = scope.emitter.constant(0);
    super::operation::apply(scope, ActionKind::Hideaway, vec![player, mode, amount], 1);
    lowering.exile.reader = Some((lowering.exile.ordinal, Release::Hideaway));
    Ok(())
}

/// Only a source's last-known departure identity or the successful payment
/// of that very source can read the retained cards. Neither consumer uses a
/// live scan of exile.
pub(super) fn return_cards(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Binding("linked exile return"),
        )
    };
    if scope.resolution != Resolution::Triggered
        || scope.extent != Extent::Whole
        || scope.bindings.announces()
        || scope.optional_resolution
        || lowering.exile.reader.is_some()
    {
        return Err(refuse(lowering));
    }
    let release = if scope.paid_source_sacrifice {
        let source = scope.controlled_source().ok_or_else(|| refuse(lowering))?;
        let kind = scope.emitter.constant(i64::from(
            LinkedExileProcedureKind::SacrificeSourceAndReturn.tag(),
        ));
        super::operation::apply(scope, ActionKind::ManageLinkedExile, vec![source, kind], 1);
        Release::Sacrifice
    } else if scope.bindings.source_departed() {
        scope.emitter.target(ValueType::Target);
        if !scope
            .emitter
            .emit_sole_program(vizier_content_magic::champion_program::leave())
        {
            return Err(refuse(lowering));
        }
        Release::Departure
    } else {
        return Err(refuse(lowering));
    };
    lowering.exile.reader = Some((lowering.exile.ordinal, release));
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::oracle_node::{CompilePath, tests::probe_source};

    const ENTRY: &str = "When this enchantment enters, exile target creature.";
    const LEAVE: &str = "When this enchantment leaves the battlefield, return the exiled card to the battlefield under its owner's control.";

    #[test]
    fn watcher_hideaway_compiles_linked_typed_programs() {
        use vizier_rules::HideawayProcedureKind;

        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = serde_json::from_value(serde_json::json!({
            "oracle_id":"277aafa6-4270-4d24-a888-cf9e8e635d4b",
            "name":"Watcher for Tomorrow", "layout":"normal", "mana_cost":"{1}{U}",
            "type_line":"Creature — Human Wizard", "power":"2", "toughness":"1",
            "keywords":["Hideaway"],
            "oracle_text":"Hideaway 4 (When this creature enters, look at the top four cards of your library, exile one face down, then put the rest on the bottom in a random order.)\nThis creature enters tapped.\nWhen this creature leaves the battlefield, put the exiled card into its owner's hand."
        })).unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let entry = &card.abilities[0];
        let leave = card.abilities.last().unwrap();
        assert_eq!(
            vizier_content_magic::decode_hideaway(&entry.program),
            Some((HideawayProcedureKind::Inspect, 4))
        );
        assert_eq!(
            vizier_content_magic::decode_hideaway(&leave.program),
            Some((HideawayProcedureKind::ReturnToHand, 0))
        );
        assert_eq!(entry.link.unwrap().role, crate::AbilityLinkRole::Exiler);
        assert_eq!(
            leave.link.unwrap().role,
            crate::AbilityLinkRole::LinkedReference
        );
        assert_eq!(entry.link.unwrap().group, entry.ordinal);
        assert_eq!(entry.link.unwrap().group, leave.link.unwrap().group);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn hideaway_without_a_printed_reader_keeps_its_exiler_link() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000de01", "name":"Generic Hidden Cache",
            "layout":"normal", "type_line":"Artifact", "oracle_text":"Hideaway 4",
            "keywords":["Hideaway"]
        }))
        .unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let [entry] = card.abilities.as_slice() else {
            panic!("one entry trigger")
        };
        assert_eq!(
            vizier_content_magic::decode_hideaway(&entry.program),
            Some((vizier_rules::HideawayProcedureKind::Inspect, 4))
        );
        assert_eq!(entry.link.unwrap().role, crate::AbilityLinkRole::Exiler);
        assert_eq!(entry.link.unwrap().group, entry.ordinal);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn hideaway_return_requires_departure_and_unambiguous_writer() {
        use super::{Face, return_to_hand};
        use crate::oracle_node::{
            bindings::{Bindings, Extent, Resolution, Scope},
            context::Lowering,
        };
        use oracle_ir_grammar::model::ir;

        let objects: ir::ObjectSet = serde_json::from_value(serde_json::json!({
            "kind":"Zone", "args":{"scope":{"Shared":"Exile"}, "kind":"Card",
                "filter":{"kind":"ExiledWith","args":{"kind":"Source"}}}
        }))
        .unwrap();
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            extent: Extent::Whole,
            ..Scope::default()
        };
        assert!(return_to_hand(&mut Lowering::default(), &mut scope, &objects).is_err());
        scope.bindings = Bindings::with_departed_source();
        let mut lowering = Lowering::default();
        return_to_hand(&mut lowering, &mut scope, &objects).unwrap();
        assert!(lowering.exile.bind(&mut [], None).is_err());
        let mut ambiguous = Face::default().at(0);
        ambiguous.record_hideaway();
        ambiguous.record_hideaway();
        assert!(ambiguous.bind(&mut [], None).is_err());
    }

    #[test]
    fn hideaway_mechanic_checks_its_typed_amount_and_extra_operands() {
        use crate::oracle_node::{context::Lowering, mechanic::Parameters, mechanic_trigger};
        use oracle_ir_grammar::model::ir;

        let ability: ir::Ability = serde_json::from_value(serde_json::json!({
            "kind":"Mechanic", "args":{"mechanic":"Hideaway", "cost":null,
                "amount":{"kind":"Constant","args":4}, "filter":null}
        }))
        .unwrap();
        for value in [-1, 65536] {
            let amount = ir::Expr::Constant(value);
            let result = mechanic_trigger::lower(
                &mut Lowering::default(),
                &ability,
                ir::Mechanic::Hideaway,
                Parameters {
                    cost: None,
                    amount: Some(&amount),
                    filter: None,
                },
            )
            .unwrap();
            assert!(result.is_err());
        }
        let amount = ir::Expr::Constant(4);
        let filter = ir::ObjectFilter::Any;
        let result = mechanic_trigger::lower(
            &mut Lowering::default(),
            &ability,
            ir::Mechanic::Hideaway,
            Parameters {
                cost: None,
                amount: Some(&amount),
                filter: Some(&filter),
            },
        )
        .unwrap();
        assert!(result.is_err());
    }

    #[test]
    fn linked_exile_retains_the_exiler_ordinal_and_separate_triggers() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for (kind, target) in [
            ("Creature", "another target creature"),
            ("Enchantment", "target creature"),
            ("Enchantment", "another target nonland permanent"),
            ("Creature", "target land"),
        ] {
            let text = format!(
                "When this {kind} enters, exile {target}.\nWhen this {kind} leaves the battlefield, return the exiled card to the battlefield under its owner's control.",
                kind = kind.to_ascii_lowercase(),
            );
            let source = serde_json::from_value(serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000e607",
                "name": "Linked Probe", "layout": "normal", "mana_cost": "{2}",
                "type_line": kind, "power": "2", "toughness": "2", "oracle_text": text,
            }))
            .unwrap();
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
            let card = result.unwrap();
            let [entry, leave] = card.abilities.as_slice() else {
                panic!("two separately printed triggers")
            };
            assert_eq!(
                entry.program,
                vizier_content_magic::linked_target_exile_program::entry()
            );
            assert_eq!(
                leave.program,
                vizier_content_magic::champion_program::leave()
            );
            assert_eq!(entry.spec.targets.len(), 1);
            assert!(leave.spec.targets.is_empty());
            assert_eq!(entry.link.unwrap().group, entry.ordinal);
            assert_eq!(entry.link.unwrap().role, crate::AbilityLinkRole::Exiler);
            assert_eq!(leave.link.unwrap().group, entry.ordinal);
            assert_eq!(
                leave.link.unwrap().role,
                crate::AbilityLinkRole::LinkedReference
            );
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert_eq!(report.plain_text(&catalog).unwrap(), text);
        }
    }

    /// A pair that no procedure fits reads the engine's record of the cards
    /// that the source exiled (rule 607.2a).
    #[test]
    fn unpaired_returns_read_the_record_of_the_source() {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for text in [
            LEAVE.to_owned(),
            // Two entries write the link, so no one pair owns the return.
            format!(
                "{ENTRY}\n{}\n{LEAVE}",
                ENTRY.replace("target creature", "target artifact")
            ),
            format!("{LEAVE}\n{ENTRY}"),
            format!("{{T}}: Exile target creature.\n{LEAVE}"),
            format!("{ENTRY}\n{}", LEAVE.replace("its owner's", "your")),
        ] {
            let source = probe_source("Enchantment", &text);
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
            let card = result.unwrap();
            let leave = card
                .abilities
                .iter()
                .find(|ability| vizier_content_magic::reads_exile_record(&ability.program))
                .unwrap_or_else(|| panic!("a record reader: {text}"));
            assert!(leave.spec.targets.is_empty());
            assert!(card.abilities.iter().all(|ability| ability.link.is_none()));
        }

        let (path, result) =
            compiler.compile_with_path(&probe_source("Enchantment", ENTRY), &rules);
        assert_eq!(path, CompilePath::Node);
        let card = result.unwrap();
        assert!(card.abilities[0].link.is_none());
        assert_ne!(
            card.abilities[0].program,
            vizier_content_magic::linked_target_exile_program::entry()
        );
    }
}
