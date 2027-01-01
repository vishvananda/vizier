//! One public player link per printed face (CR 607). The note and the
//! reference lower independently. Only the completed face can pair them.
use super::NodeAbility;
use super::bindings::{Extent, Resolution, Scope};
use super::context::{AbilityOrigin, Lowered, Lowering, NodeCapability};
use crate::{AbilityZone, TriggerEventKind, TriggerSubject};
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Capability, Operation, QueryKind, Register, ValueType};

#[derive(Clone, Copy)]
pub(super) enum Role {
    Writer,
    Reader,
}

#[derive(Clone, Default)]
pub(crate) struct Face {
    writer: bool,
    reader: bool,
}

impl Face {
    pub(super) fn bind(&mut self, node: &NodeAbility, role: Role) -> bool {
        let NodeAbility::Triggered(triggered) = node else {
            return false;
        };
        let trigger = &triggered.trigger;
        let event = &trigger.spec;
        if !trigger.alternatives.is_empty()
            || event.event != TriggerEventKind::ZoneChange
            || event.subject != TriggerSubject::Source
            || triggered.body.modes.is_some()
        {
            return false;
        }
        let body = &triggered.body;
        match role {
            Role::Writer => {
                if self.writer
                    || event.to_zone != Some(AbilityZone::Battlefield)
                    || body.targets.len() != 1
                    || !body
                        .program
                        .required_capabilities
                        .contains(&Capability::CoreAction(ActionKind::RememberPlayer))
                {
                    return false;
                }
                self.writer = true;
            }
            Role::Reader => {
                if self.reader
                    || event.from_zone != Some(AbilityZone::Battlefield)
                    || !body.targets.is_empty()
                    || !body.program.operations.iter().any(|op| {
                        matches!(
                            op,
                            Operation::Query {
                                kind: QueryKind::RememberedPlayer,
                                ..
                            }
                        )
                    })
                {
                    return false;
                }
                self.reader = true;
            }
        }
        true
    }

    pub(crate) fn complete(&self) -> bool {
        self.writer == self.reader
    }
}

fn bind(lowering: &mut Lowering, scope: &Scope, player: &ir::PlayerRef, role: Role) -> Lowered<()> {
    if lowering.origin != AbilityOrigin::Printed
        || lowering.printed_face.is_none()
        || lowering.token_source
        || !scope.own_trigger
        || (scope.extent != Extent::Whole && !(scope.extent == Extent::Step && scope.whole_step))
        || scope.resolution != Resolution::Triggered
        || lowering.player_link.is_some()
    {
        return Err(lowering.refuse(
            "PlayerRef",
            player,
            NodeCapability::Binding("one player link on a printed trigger"),
        ));
    }
    lowering.player_link = Some(role);
    Ok(())
}

pub(super) fn note(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
) -> Lowered<()> {
    if !matches!(player, ir::PlayerRef::Target { .. }) || !scope.bindings.has_source() {
        return Err(lowering.refuse(
            "PlayerRef",
            player,
            NodeCapability::Binding("a public player target of the entering source"),
        ));
    }
    bind(lowering, scope, player, Role::Writer)?;
    let target = super::players::lower_player(lowering, scope, player)?;
    super::operation::apply(scope, ActionKind::RememberPlayer, vec![target], 1);
    Ok(())
}

pub(super) fn read(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
) -> Lowered<Register> {
    if !scope.bindings.source_departed() {
        return Err(lowering.refuse(
            "PlayerRef",
            player,
            NodeCapability::Binding("the departed source of a player link"),
        ));
    }
    bind(lowering, scope, player, Role::Reader)?;
    let out = scope.emitter.register(ValueType::Player);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::RememberedPlayer,
        inputs: Vec::new(),
    });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::{LinkInputs, lower_printed};
    use oracle_ir_grammar::model::ir;

    // The two quantities need not agree. Their binding is the player alone.
    fn pair() -> ir::Card {
        serde_json::from_str(r#"{"abilities":[{"args":{"announcement":{"modes":null,"targets":[{"chooser":null,"constraints":[],"count":{"Exactly":{"args":1,"kind":"Constant"}},"distribute":null,"filter":{"kind":"Any"},"kind":"Player","players":{"kind":"All"},"slot":0}]},"body":{"instructions":[{"args":{"operation":{"args":{"Player":{"args":{"index":0,"slot":0},"kind":"Target"}},"kind":"Note"},"result":4294967295},"kind":"Effect"},{"args":{"operation":{"args":{"amount":{"args":3,"kind":"Constant"},"players":{"args":{"args":{"index":0,"slot":0},"kind":"Target"},"kind":"One"}},"kind":"LoseLife"},"result":4294967294},"kind":"Effect"}]},"event":{"ZoneChange":{"from":null,"objects":{"args":{"kind":"Source"},"kind":"SameObject"},"to":"Battlefield"}},"intervening_if":null,"limits":{"per_turn":null,"total":null},"resolution_exception":null},"kind":"Triggered"},{"args":{"announcement":{"modes":null,"targets":[]},"body":{"instructions":[{"args":{"operation":{"args":{"amount":{"args":2,"kind":"Constant"},"players":{"args":{"args":"Remembered","kind":"Prior"},"kind":"One"}},"kind":"GainLife"},"result":4294967295},"kind":"Effect"}]},"event":{"Object":{"event":"LeavesBattlefield","objects":{"args":{"kind":"Source"},"kind":"SameObject"}}},"intervening_if":null,"limits":{"per_turn":null,"total":null},"resolution_exception":null},"kind":"Triggered"}],"characteristics":{"card_types":["Creature"],"color_indicator":[],"defense":null,"loyalty":null,"mana_cost":[{"Generic":4},{"Color":"Black"}],"power_toughness":[1,1],"subtypes":[],"supertypes":[]},"name":"Player Link","schema_version":248}"#).unwrap()
    }

    fn accepts(card: &ir::Card) -> bool {
        let mut links = LinkInputs::default();
        links.read_face(&card.abilities);
        card.abilities.iter().enumerate().all(|(ordinal, ability)| {
            lower_printed(ordinal, ability, card, None, None, &mut links).is_ok()
        }) && links.remembered_player.complete()
    }

    #[test]
    fn public_player_note_needs_one_writer_and_one_reader() {
        let mut card = pair();
        assert!(accepts(&card));
        for index in [0, 1] {
            let mut incomplete = card.clone();
            incomplete.abilities.remove(index);
            assert!(!accepts(&incomplete));
            let mut duplicate = card.clone();
            duplicate.abilities.push(card.abilities[index].clone());
            assert!(!accepts(&duplicate));
        }
        let ir::Ability::Triggered { body, .. } = &mut card.abilities[0] else {
            panic!("expected writer");
        };
        let ir::Instruction::Effect { operation, .. } = &mut body.instructions[0] else {
            panic!("expected note");
        };
        *operation = ir::Operation::Note(ir::NoteKind::Player(ir::PlayerRef::AbilityController));
        assert!(!accepts(&card));
    }

    #[test]
    fn remembered_player_requires_a_departure_of_the_source() {
        let mut card = pair();
        let ir::Ability::Triggered { event, .. } = &card.abilities[0] else {
            panic!("expected entry");
        };
        let entry = event.clone();
        let ir::Ability::Triggered { event, .. } = &mut card.abilities[1] else {
            panic!("expected departure");
        };
        *event = entry;
        assert!(!accepts(&card));
    }
}
