# Changelog

All notable changes to The Ledger campaign mod. Versions are the `meta.version`
in `the-ledger.bundle.nova`. The portal keeps every published version.

## 2.1.1

- **(breaking)** The mod manifest, campaign presentations, and balance acknowledgments use `.nova`.

## [Unreleased] - 2.1.0 preview

### Scenarios

- **(breaking)** Gameplay moves to `.nova` under the `the_ledger/` namespace:
  `the_ledger/ledger_01_drift_run`, `the_ledger/racer`. The platform and the
  raider hulls go inline in their spawns. Needs a base game that loads `.nova`.
- **(breaking)** Drift Run's gate cues name `category: CockpitTick, at: Ui` in
  place of `route` and `volume`. Needs a base game whose `PlaySound` takes a
  sound category.
- **(breaking)** Quote the item ids in ship stock: `inventory: {"PdcRound":
  2000}`. Needs a base game whose items are content; the bare key no longer
  loads.
- **(breaking)** Replace the old story and chapter ids with six replayable field
  trials: racing, arena combat, survey, patrol, convoy escort and assault. Add
  dense belts, planets and moving traffic. Tighten race gates to 50 m, sound
  each clearance, and stretch Freight Lane to 8 km with a seeded small-rock
  cluster, early hostiles and a wingman trailing the player.
- **(breaking)** The six trials drop the body `invulnerable` key, which base
  now refuses at load. Needs a base game where the body type decides: rocks
  break, planets do not.
- **(breaking)** Ships and rocks now require `initial_velocity` in m/s;
  asteroids drop `mass`. Move scattered rocks outside planet wells. Old 2.0.0
  content fails to load.
- **(breaking)** Every mod section now carries a `build` recipe from the base
  parts, so a station can rebuild it. Needs a base game that requires one.
- **(breaking)** Four research nodes open the 25 mod sections. Needs a base game
  that refuses a section no research node opens.

### Balance

- **(breaking)** Siege Line's torpedo pods move from the left trigger to the
  left bumper on a gamepad. Needs a base game where the left trigger only
  raises the weapons: base now refuses a section bound to it.
- Retune the same fleet with twice-1.x sections, protected player gun
  connections and mod-owned PDCs. Reduce platform durability, stage
  reinforcements, and remove gravity from cover rocks.
- **(breaking)** Drop the manual speed governor every player ship carried since
  1.0.0. Required: the base game has no manual speed cap any more, and a file
  still authoring `speed_cap` is refused at load. Expect a held burn to keep
  building speed; STOP is the way to shed it.
- **(breaking)** Player ships carry 2,000 PDC rounds; Siege Line's CargoB
  carries 1,000, a full hold. Needs a base game where a reload takes rounds
  from the hold. Raiders carry none, so their spent magazines stay empty.

## 1.28.0

- The mod now SHIPS the fleet it flies. The Racer, CargoB and CargoA parts,
  ships and GLB meshes moved out of the base game and into this bundle
  (`ledger_sections.content.ron`, `ledger_ships.content.ron`,
  `gltf/parts/`). Required: the base game is block-built now, so a campaign
  built on those prototypes would spawn gunless wrecks against a catalog that
  no longer holds them. Nothing about how the campaign PLAYS changes - the same
  craft, the same numbers, carried by the mod instead of borrowed from base.
- Every gun, sound and skybox is still base's, by `dep://base/`.

## 1.27.0

- The campaign is authored in METERS. Every distance and speed in the five
  chapters is ten times the number it was: the chapter-three channel's speed
  limit reads 80 m/s, the picket watch zones are 240 m across, the Auditor's
  torpedoes burst at 300 m. Required: the base game now reads a mod's distances
  and speeds as meters, so 1.26.0's numbers would fly this campaign at a tenth
  of its size - zones you cannot miss, torpedoes that burst in your face, a
  speed trip at walking pace. Nothing about how the campaign PLAYS changes; the
  same course, told in the units the game now prints.

## 1.26.0

- Chapter three rewritten onto `once` and `Sequence`: 27 handlers down to 20,
  and five latch variables gone. The chapter reads and plays as it did.

## 1.25.0

- Every gun in the campaign is now the base game's shared PDC turret. The base
  game pruned its turret catalog to the two point-defense mounts, so the
  per-craft prototypes this mod named (`cargoa_turret_*`, `cargob_turret_*`,
  their `_light` variants, and the Magpie base's `better_turret_section`) no
  longer exist. Required: a mod naming a deleted prototype fails the reference
  lint and its ships spawn gunless.
- Expect the wave-one Magpies and the chapter-three pickets to hit HARDER. Their
  `_light` guns were a quarter of the fire rate and a fifth of the per-hit
  damage; there is one turret in the catalog now, so they carry the same gun the
  Kestrel does. What still marks them as scavenger grade is the mount, which
  dies in a short burst. The heavies, the Auditor and the raid gunship are
  unchanged - they already carried the full-grade gun.
- The Magpie base's two station turrets moved a quarter cell down onto their
  arm tips, and the CargoB gunships' mounts stand upright on their pod
  shoulders instead of lying on their sides. Required: the shared PDC bolts down
  by its base plate alone, so a mount's seat and roll follow the face it stands
  on.

## 1.24.0

- The mod declares its own balance acknowledgments in `balance_acks.ron`, beside
  the manifest. The Auditor's close-spawn exception moved out of the engine
  repository and into this bundle, where its author owns it. Required: the
  linter now resolves acks from the bundle it lints.

## 1.23.0

- The whole campaign is flown on real ammunition. Every chapter dropped the
  `infinite_ammo` grant, so the Kestrel's PDCs hold 500 rounds and take 3 s to
  reload, and the raid gunship's torpedo bays hold six and regrow one every
  4 s. Required: unlimited fire is a debug-only cheat the shipped game ignores,
  so a chapter authoring it was already lying about how it played. Expect to
  pick targets between reloads rather than hold the trigger; sustained turret
  output is ~62% of the burst rate.

## 1.22.0

- Re-casts the armed ships onto the CargoA corvette, following the base game's
  hull roles: the Racer is now the unarmed civilian hull and CargoA carries the
  PDC turrets. The Kestrel, the Magpies, and Vesh's escort wing all fly the
  corvette; grades are unchanged (the wave-one mooks and the chapter-three
  pickets keep their `_light` guns, the heavies keep the full ones). The
  unarmed Dray Mule and the Sixpence scout stay CargoA freighters, which also
  settles Sixpence's hull across chapters one and two, and the Auditor and the
  Kestrel's Due stay CargoB gunships.
- Retires the "guns and thrusters gone" defeat copy: neutralization is
  weapons OR flight computer now, and thrusters play no part in it.

## 1.21.0

- Migrates every Racer, CargoA, and CargoB ship from removed coordinate-named
  cube sections to semantic base-game parts and section IDs.

## 1.20.0

- Declares typed watches for scenario elapsed time and the chapter-three
  player-ship speed gates. Required by the read-only scenario query format;
  implicit engine-owned variables no longer exist.

## 1.19.0

- Shared ship-outcome handlers now use the exact-once `OnDefeated` event instead
  of duplicating `OnDestroyed` and `OnNeutralized` handlers. Detailed branches
  remain separate where destruction and a persistent wreck have different
  story text or outcomes.

## 1.18.0

- Migrated chapter three's Magpie provocation handlers to the new one-shot
  `OnCombatLockStart` event. Required by Nova Protocol's edge-triggered lock
  lifecycle format; the removed `OnCombatLock` name no longer parses.

## 1.17.0

- Every chapter ships its OWN picker thumbnail instead of borrowing base's
  asteroid texture, so the Scenarios picker tells the six chapters apart.
  Placeholder art for now: real art overwrites the same paths.

## 1.16.0

- The Raid's planetoid wells are authored by MASS, matching the base game's new
  gravity rules: one number now sets both how hard a well pulls and how far it
  reaches. The three approach wells pull exactly as hard as they did but reach
  about a third as far, which is the direction 1.12.0 was already going - they
  are scenery you brush past on the way in, and now they stop tugging sooner.
  Required: the old `surface_gravity` field no longer exists, and a copy still
  authoring it would fly an approach with no wells at all.

## 1.14.0

- Combat-dead ships now count correctly across the campaign. If an armed
  Magpie, the Auditor, the Nest, or the player loses all working weapons and
  thrusters before the hull is fully destroyed, the same win or retry path fires
  as the corresponding destruction path.

## 1.12.0

- The Raid gravity, round two. The planetoid wells are now tiny and sit only in
  the early approach, so they are gentle scenery the player brushes on the way
  in - nothing gets thrown around. The Magpie base no longer tries (and fails) to
  station-keep with thrusters: it is a fixed emplacement now, parked well clear of
  any well, so it simply holds its post and its turrets keep firing. The four
  fighters are pulled in tight around the base, away from the wells, so they stop
  falling into the gravity. (Proper gravity-aware AI - so the wells can grow back
  - is separate future work.)

## 1.11.0

- The Raid (chapter five) tuning from the first playtest: the planetoids' pull
  is much gentler now, so the small ships handle the field instead of getting
  dragged around, and the Magpie base holds its post - it gained station-keeping
  RCS thrusters and a tight tether so it no longer drifts off in the gravity. The
  base also carries a lighter turret load. Torpedoes now fire on the R key
  (freeing the mouse). (The chapter is also temporarily visible in the Scenarios
  picker for testing; it will go back to fight-only before release.)

## 1.10.0

- A reward finale: THE RAID (chapter five). Win the chapter-four fight - break
  the Auditor gunship on the SELL path - and the campaign no longer just ends.
  Your payday buys a gunship, and for the first time in the whole story you fly
  a capital ship with torpedoes (guns on the left mouse, torpedo tubes on the
  right). With two of Vesh's wing flying escort, you raid the Magpies' forward
  base among the asteroids and planetoids: a real multi-section station and four
  fighters to break. Crack the base and clear its defenders to close the account
  for good. The BURN (no-fight) ending is unchanged - it stays terminal, so the
  raid is the reward for choosing to fight.

## 1.9.0

- Chapter three overspeed now gives you a real reaction window before it wakes
  the pickets. The first breach over 80 m/s still warns instantly (harmless).
  But the SECOND strike no longer catches you the instant you cross the line: a
  fresh breach after slowing starts a 3.5-second countdown, Vesh shouts the
  last-chance warning, and the Magpies only wake if you HOLD the burn past the
  window. Ease back under the rearm band in time and the countdown cancels - the
  run stays dark and a later breach simply starts a fresh window. The trip is
  now a sustained mistake, not a twitch of the throttle.

## 1.8.0

- Chapter three stealth gains a fifth way to blow the run: burning too hot.
  Running over 80 m/s through the channel is noise the pickets hear. It is
  warn-then-trip - the first time you push past 80, Vesh calls it and tells you
  to throttle down (the pickets stay asleep); if you slow back under 70 and then
  gun it again, that fresh breach wakes both Magpies, same as tripping a watch
  zone or painting one. A single continuous burn only ever earns the one
  warning, so an accidental nudge over the line will not end the run. The
  channel now rewards a genuinely slow, dark approach, not just a wide berth
  around the watch bubbles.

## 1.7.0

- Chapter three is now a real stealth run. The two channel Magpies no longer
  spawn hostile on the NAV-2 trigger: they are present from the first frame
  as NEUTRAL pickets patrolling the open flanks of the debris pinch, and
  they only wake - both flipping hostile at once (`SetAllegiance`) - if the
  player provokes them by entering one of the two picket-watch detection
  zones (radius 240 m, centred 550 m off the lane on each flank) or by
  red-locking either picket. The pinch gap is the one lane the watch does
  not cover: thread it slow and you slip past; swing wide around the wrecks
  and you are seen. Reaching the yard undetected earns Vesh's "nothing on
  their scopes" payoff line with the Victory a beat behind it and the
  pickets still asleep; waking them is the same fight (and the same win at
  the yard) as before. Comms retuned to read true on both paths: the
  briefing calls out the pickets, the pinch warning sells the blind spot,
  and the mid-run breather reports whether the flanks are still cold.

## 1.6.0

- Pacing pass across the chapters: each opens with a clock-paced briefing
  conversation, the first objective lazy-posts only once the briefing hands
  off (no objective shares a frame with a conversation), and comms beats
  land a beat apart (announce -> arrive -> confirm -> breathe) with `dwell`
  holds so lines are readable. Chapter two and the burn ending defer their
  Victory overlay a beat behind the win comms line.
- Chapter three deepened: a clock-paced opening act, per-gate breathers along
  the corridor, and a NEW debris-pinch hazard between NAV-1 and NAV-2 - two
  invulnerable boulders tighten the lane to a threadable gap, a piloting test
  that makes the debris load-bearing (the NAV-2 Magpie ambush still stands,
  and both stay optional to a careful pilot).
- Chapter four endings now diverge, not just in flavor: SELL docks the box
  and the sale calls the Auditor down (now telegraphed - a warning line and
  an 8s engage grace so the gunship reads before it is lethal) for a payday
  at a price; BURN torches the box so nothing is left to collect and the
  Auditor never comes - no fight, but no payout either. Each path reaches its
  own terminal Victory. Dead burn-path Auditor handler and its stale lint ack
  removed.
- Per-chapter skybox identity: chapters pick a deliberate starting cubemap,
  and `SetSkybox` accents mark key beats - the chapter-one crate reveal, the
  chapter-three pinch, and the chapter-four sell path. Chapter two and the
  burn path keep their sky unchanged by design.

## 1.5.0

- Re-skin onto the base-game racer/cargo prototypes now that ships are reusable
  prototypes shared by mods and menus.
- Promote `craft_cargoa` to a base prototype; use it for neutral ships.

## 1.4.0 - The beat-sheet pass

- Pacing rework across all chapters: announce, breathe, arrive.
- Auditor bay side-mounted; content lint catches section overlaps.
- Auditor gains a light gun; balance-audit acknowledgments added to tooling.
- Salvage pickup is now crate content (the `WorldSfx` bank is gone); the
  thruster's engine hum is a per-handle section sound.

## 1.3.0 - Chapter 2 difficulty rework

- Chapter two split into two fair acts across two scenario files (claim
  jumpers, then the heavies) so a death retries the current act, not the whole
  chapter. Breaking wave one is a checkpoint.

## 1.2.0

- Reference base art via `self://` + `dep://base` after base art moved under
  `assets/base/`; declare `base` as a dependency.
- Per-target impact and destroy sounds for sections, asteroids, and torpedoes.

## 1.1.0

- Fix chapter one: unbury the quota crates from the wreck asteroids.

## 1.0.0

- First release: the four-chapter alt storyline campaign on the mod portal.
  Five scenario files (chapter two plays in two acts), chained with
  `NextScenario`; chapter one is the picker entry, later chapters hidden and
  reached by playing. Hand-written RON on base-game assets and section
  prototypes, using only shipped scenario vocabulary.
