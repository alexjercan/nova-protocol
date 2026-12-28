use bevy::prelude::*;
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::SectionClass;
use nova_input::prelude::{
    captured_binds, rebind_verdict, ActionContext, InputBindings, InputSource, InputSources,
    RebindSurface, RebindVerdict,
};
use nova_ship::prelude::*;

use super::{HullRuntime, REBIND_IN_USE, REBIND_RESERVED};

/// What flying the ship already spends `source` on, read off the LIVE table -
/// a player who rebinds the main drive frees Space for a section, and one who
/// moves a verb ONTO a section's key is refused here.
fn reserved_conflict(bindings: &InputBindings, source: InputSource) -> Option<String> {
    bindings
        .holder_in(ActionContext::Flight, source)
        .map(|action| format!("flight control: {}", action.label))
}

/// The binding a section of `class` rebinds from: its own, or an empty one
/// when it is of `kind` and carries none.
fn or_unbound(
    class: Option<SectionClass>,
    binding: Option<&[InputSource]>,
    kind: SectionClass,
) -> Option<&[InputSource]> {
    binding.or((class == Some(kind)).then_some(&[]))
}

#[expect(
    clippy::type_complexity,
    reason = "one filtered query over the rebind rows"
)]
pub(crate) fn apply_hull_rebind(
    sources: InputSources,
    keys: Res<ButtonInput<KeyCode>>,
    bindings: Res<InputBindings>,
    mut runtime: ResMut<HullRuntime>,
    mut commands: Commands,
    targets: Query<(
        Entity,
        &ChildOf,
        &EntityId,
        Option<&SectionClass>,
        Option<&SpaceshipThrusterInputBinding>,
        Option<&SpaceshipTurretInputBinding>,
        Option<&SpaceshipTorpedoInputBinding>,
        Option<&SpaceshipRailgunInputBinding>,
        Option<&SpaceshipMiningInputBinding>,
    )>,
    mut changed: MessageWriter<SectionInputBindingChanged>,
) {
    if runtime.rebind_swallow && sources.all_released() {
        runtime.rebind_swallow = false;
    }
    let Some(target) = runtime.rebinding else {
        return;
    };
    if keys.just_pressed(KeyCode::Escape) {
        runtime.rebinding = None;
        runtime.rebind_refused = None;
        runtime.rebind_awaiting_release = false;
        runtime.rebind_swallow = true;
        // The prompt going is the cancel's only sign.
        return;
    }
    // Wait for a CLEAN frame, not merely the next one. This capture is armed by
    // a click on the panel button or by a key, and one frame's grace let the
    // arming press itself through whenever it was still held.
    if runtime.rebind_awaiting_release {
        if sources.all_released() {
            runtime.rebind_awaiting_release = false;
        }
        return;
    }
    // Backspace takes a thruster's own key away, so the main drive fires it
    // again. Every other section binds Backspace like any key.
    if keys.just_pressed(KeyCode::Backspace) {
        if let Ok((_, parent, id, Some(SectionClass::Thruster), ..)) = targets.get(target) {
            commands
                .entity(target)
                .remove::<SpaceshipThrusterInputBinding>();
            changed.write(SectionInputBindingChanged {
                spaceship: parent.parent(),
                section: target,
                section_id: id.0.clone(),
                bindings: Vec::new(),
            });
            runtime.rebinding = None;
            runtime.rebind_refused = None;
            runtime.rebind_swallow = true;
            return;
        }
    }
    // The shared capture, not a hand-rolled one: `ButtonInput` iterates a
    // `HashSet`, so picking the FIRST just-pressed key bound either of two keys
    // pressed on one frame, run to run. The desk wins a frame both devices
    // press on.
    let Some(source) = sources.captured_desk().or_else(|| sources.captured_pad()) else {
        return;
    };
    let Ok((_, parent, id, class, thruster, turret, torpedo, railgun, mining)) =
        targets.get(target)
    else {
        runtime.rebinding = None;
        return;
    };
    let ship = parent.parent();
    // A source flying the ship already spends: `RebindSurface::HullPanel` is
    // where this panel's refusal stands against the editor's deliberate
    // warn-instead-of-refuse. The capture stays armed under the refusal's tag.
    let held_by = reserved_conflict(&bindings, source);
    let in_use = held_by.is_some();
    let verdict = rebind_verdict(RebindSurface::HullPanel, source, held_by);
    if let RebindVerdict::Refuse(_) = verdict {
        runtime.rebind_refused = Some(if in_use {
            REBIND_IN_USE
        } else {
            REBIND_RESERVED
        });
        return;
    }
    // Each mining section deploys on its own key, so a key another emitter on
    // this ship holds would deploy both on one press. The lint and the spawn
    // refuse the same. Other section kinds may still share a key on purpose.
    // A weapon, emitter or thruster the ship never mapped has no binding
    // component; it takes the kind's, empty, so the capture gives it its
    // first key. A thruster's own key takes it off the main drive.
    let class = class.copied();
    let mining = or_unbound(
        class,
        mining.map(|binding| binding.0.as_slice()),
        SectionClass::Mining,
    );
    if mining.is_some() {
        let other = targets
            .iter()
            .find(|(entity, other_parent, .., other_mining)| {
                *entity != target
                    && other_parent.parent() == ship
                    && other_mining.is_some_and(|binding| binding.0.contains(&source))
            });
        if other.is_some() {
            runtime.rebind_refused = Some(REBIND_IN_USE);
            return;
        }
    }

    // The captured source replaces the half of its own device and the other
    // half is kept: a key says nothing about the controller trigger the same
    // section is also on, and a pad button says nothing about the key.
    let rebound = |current: &[InputSource]| captured_binds(current, source);
    let binds = if let Some(thruster) = or_unbound(
        class,
        thruster.map(|binding| binding.0.as_slice()),
        SectionClass::Thruster,
    ) {
        let binds = rebound(thruster);
        commands
            .entity(target)
            .insert(SpaceshipThrusterInputBinding(binds.clone()));
        binds
    } else if let Some(turret) = or_unbound(
        class,
        turret.map(|binding| binding.0.as_slice()),
        SectionClass::Turret,
    ) {
        let binds = rebound(turret);
        commands
            .entity(target)
            .insert(SpaceshipTurretInputBinding(binds.clone()));
        binds
    } else if let Some(torpedo) = or_unbound(
        class,
        torpedo.map(|binding| binding.0.as_slice()),
        SectionClass::Torpedo,
    ) {
        let binds = rebound(torpedo);
        commands
            .entity(target)
            .insert(SpaceshipTorpedoInputBinding(binds.clone()));
        binds
    } else if let Some(railgun) = or_unbound(
        class,
        railgun.map(|binding| binding.0.as_slice()),
        SectionClass::Railgun,
    ) {
        let binds = rebound(railgun);
        commands
            .entity(target)
            .insert(SpaceshipRailgunInputBinding(binds.clone()));
        binds
    } else if let Some(mining) = mining {
        let binds = rebound(mining);
        commands
            .entity(target)
            .insert(SpaceshipMiningInputBinding(binds.clone()));
        binds
    } else {
        runtime.rebinding = None;
        return;
    };
    changed.write(SectionInputBindingChanged {
        spaceship: ship,
        section: target,
        section_id: id.0.clone(),
        bindings: binds,
    });
    runtime.rebinding = None;
    runtime.rebind_refused = None;
    runtime.rebind_swallow = true;
}
