//! An attached land is the locked subject of every contribution.
//! A granted ability binds the animated host as its own source.
use super::{
    NodeAbility, NodeActivated, NodeBody, activation, attachment,
    context::{Lowered, Lowering, NodeCapability},
    group::{GroupKind, NodeGroup, PartRole, part},
};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
) -> Option<Lowered<NodeAbility>> {
    let ir::Ability::Activated {
        origin: origin @ ir::ActivationOrigin::Ordinary,
        announcement,
        body,
        cost,
        limits,
    } = ability
    else {
        return None;
    };
    // Only the animation of a basic land is read here.
    if !matches!(
        lowering.enchanted_land,
        Some(super::aura_return::EnchantedLand::Basic(_))
    ) {
        return None;
    }
    if !announcement.targets.is_empty() || announcement.modes.is_some() {
        return None;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::CreateContinuousEffect {
                    source: ir::ObjectRef::Source,
                    affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(host)),
                    changes,
                    duration: ir::Duration::EndOfTurn,
                    evaluation: ir::EffectEvaluation::Snapshot,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !super::shared_objects::is_host(host) {
        return None;
    }
    let [
        ir::Change::SetBasePowerToughness {
            power: Some(ir::Expr::Constant(power)),
            toughness: Some(ir::Expr::Constant(toughness)),
        },
        ir::Change::Colors {
            mode: ir::ChangeMode::Set,
            colors,
        },
        ir::Change::Subtypes(ir::SubtypeEdit::Add(types)),
        ir::Change::AddCardType(CardType::Creature),
        extra @ ..,
    ] = changes.as_slice()
    else {
        return None;
    };
    let ([color], [kind]) = (colors.as_slice(), types.as_slice()) else {
        return None;
    };
    let subtype = super::vocabulary::creature_type_name(kind)?;
    let color = match super::vocabulary::color(lowering, color) {
        Ok(color) => color?,
        Err(err) => return Some(Err(err)),
    };
    let (keyword, grant) = match extra {
        [] => (None, None),
        [ir::Change::GrantKeyword(keyword)] => match super::keyword::marker(lowering, keyword) {
            Ok(keyword) => (Some(keyword), None),
            Err(err) => return Some(Err(err)),
        },
        [ir::Change::GrantAbility(granted)]
            if matches!(
                granted.as_ref(),
                ir::Ability::Activated { .. } | ir::Ability::Triggered { .. }
            ) =>
        {
            (None, Some(granted.as_ref()))
        }
        _ => return None,
    };
    let resolution = if grant.is_some() {
        crate::compiler_continuous_effect::characteristic_program(
            crate::EffectRecipient::AttachedObject,
            vizier_rules::DurationKind::UntilEndOfTurn,
            None,
            Some((*power, *toughness)),
            Some(color),
        )?
    } else {
        vizier_content_magic::attached_land_animation::program(*power, *toughness, color, keyword)
    };
    let mut body = NodeBody::from_program(resolution);
    body.uses_attached_object = true;
    body.continuous =
        crate::compiler_continuous_effect::attached_animation::contributions_for(subtype, keyword)?;
    body.keywords.extend(keyword);
    let activation = match activation::lower_activation(lowering, origin, cost, limits) {
        Ok(activation) => activation,
        Err(err) => return Some(Err(err)),
    };
    let printed = NodeAbility::Activated(NodeActivated {
        activation,
        body,
        mana_ability: false,
        keyword: None,
        equip: false,
    });
    Some(group(lowering, printed, grant))
}

fn group(
    lowering: &mut Lowering,
    printed: NodeAbility,
    grant: Option<&ir::Ability>,
) -> Lowered<NodeAbility> {
    let parts = if let Some(granted) = grant {
        let land = lowering.enchanted_land.take();
        let host = lowering.host.take();
        let creature = std::mem::replace(&mut lowering.source_creature, true);
        let damage = damage_controller(granted);
        let companion = attachment::lower_granted(lowering, damage.as_ref().unwrap_or(granted));
        lowering.enchanted_land = land;
        lowering.host = host;
        lowering.source_creature = creature;
        let mut primary = part(printed, PartRole::IndependentGrant(3));
        primary.mechanic_id = Some("continuous.attached_land_animation");
        let companion = companion?.ability;
        // The companion is one internal ability. A keyword that also
        // creates a delayed ability needs a second ordinal and a link.
        if matches!(&companion, NodeAbility::Group(group) if group.parts.len() != 1) {
            return Err(lowering.refuse(
                "Ability",
                granted,
                NodeCapability::Slot("granted delayed ability"),
            ));
        }
        vec![primary, part(companion, PartRole::Internal)]
    } else {
        let mut primary = part(printed, PartRole::Printed);
        primary.mechanic_id = Some("continuous.attached_object_animation");
        vec![primary]
    };
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Conditional,
        keyword: "",
        listed: false,
        declaration: None,
        catalog: None,
        parts,
    })))
}
/// The host is the source of its granted trigger. Its controller at
/// the damage event controls that trigger (603.3a), even if a different
/// player controls the Aura or the host later changes controllers.
fn damage_controller(granted: &ir::Ability) -> Option<ir::Ability> {
    let ir::Ability::Triggered {
        event:
            ir::EventSpec::Damage(ir::DamageEvent {
                source_kind: ir::ObjectKind::Permanent,
                sources: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
                recipients: ir::DamageRecipients::Any,
                kind: ir::DamageKind::Any,
                grouping: ir::DamageGrouping::Source,
                subject: ir::DamageSubject::Source,
            }),
        ..
    } = granted
    else {
        return None;
    };
    let mut ability = granted.clone();
    let ir::Ability::Triggered { body, .. } = &mut ability else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::GainLife {
                    players: ir::PlayerSet::One(player),
                    amount: ir::Expr::EventAmount,
                },
            ..
        },
    ] = body.instructions.as_mut_slice()
    else {
        return None;
    };
    if !matches!(player,ir::PlayerRef::ControllerOf(object) if matches!(object.as_ref(),ir::ObjectRef::Source))
    {
        return None;
    }
    *player = ir::PlayerRef::AbilityController;
    Some(ability)
}
