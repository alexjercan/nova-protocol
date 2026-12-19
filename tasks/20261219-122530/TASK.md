# Let unlocked manual PDC fire ignore aim alignment

- STATUS: CLOSED
- PRIORITY: 50
- TAGS: v0.19.0

## Requested behavior

With no combat lock, a player who raises the guns and holds fire can shoot from the PDC turret's actual muzzle direction while the turret slews. Camera aim moving ahead of the turret must not suppress a manual shot. Do not snap the turret or redirect projectiles toward the crosshair.

## Scope

Remove only the muzzle-to-aim alignment gate for unlocked player manual PDC fire. Keep safety, deployment, cadence, ammo and any mount or ownership restrictions. Keep combat-locked and Flight Computer fire behavior unchanged. This is separate from the [fast-approach investigation](../20261209-233547/TASK.md).

## Done when

In a controlled fixture with guns raised, no combat lock and a rapid camera turn, held fire produces real muzzle-attributed shots before the turret catches up. Shots leave along the actual muzzle; locked and computer fire still wait for alignment. Safety, stow and empty-ammo cases still refuse. Verify visible behavior with an isolated, silent capture.

## Result

The fixture went from zero to two off-axis manual `RoundFired` events. Locked and Flight Computer controls still fired one aligned round each and no off-axis rounds. Safety, stow, deployment, empty ammo, released trigger, stale Flight Computer trigger, non-player, and missing authority controls did not fire. The silent capture shows visible rounds leaving the barrel off the crosshair.

Evidence: `/tmp/nova-manual-pdc.f3JAywKA/fixture.rs`, `baseline.log`, `after.log`, and `slew-contact-sheet.png`.
