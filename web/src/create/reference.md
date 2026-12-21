# Modding reference

The complete catalog of the authoring vocabulary: every event, filter,
action, object kind and expression node the scenario engine understands, each
with its field table (types, defaults, units), a copyable snippet and its
cross-references. Everything the base game ships is written in this
vocabulary; anything it does, your content can do.

**Learning rather than looking up?** Follow
[Create your first scenario](../author-a-scenario/) and
[Publish a mod](../publish-a-mod/) first. Return here when you want the complete
format for campaigns, scenarios, sections, ships, styles, or more advanced
mission logic.

## How content is written

Gameplay - scenarios, sections, ships, stations, items and the rest - is
written in `.nova` files. Presentation, styles, campaigns, lessons and UI
themes stay in `*.content.ron` files. Both readers are STRICT: an unknown or
misspelled field is a hard error, not a silent default.

### `.nova` spelling

- A declaration is `<kind> <namespace>/<name> { field = value ... }`, and
  your mod owns the namespace of its ids
  ([content files](../mod-files/#content-files)).
- Constructs are snake-case calls: `set_ai_leash(ship = "picket")`,
  `prototype(id = "base/interceptor")`. A unit variant is a bare identifier
  (`victory`, `chapter`). A handler is `on OnStart { ... }`.
- An optional field takes its value as written (`range = 600`), or `none`.
  Omitting a defaulted field is always legal.
- Records are `{ name = value }`, lists `[a, b]`, vectors `(x, y, z)`.
  A duration field takes a unit: `12s`. Comments start with `//`.
- Asset paths are SCHEMED strings (see below).

### RON spelling

The rules behind every RON presentation, style, campaign and lesson snippet:

- Constructs are newtype enum variants: `Name((field: value, ...))` - double
  parens, even for one field. A few inner enums use single parens with named
  fields (`Light(Directional(...))`, `Box(min: .., max: ..)`).
- `Option` fields keep their variant: `Some(12.0)`, never a bare value.
  Omitting a defaulted field is always legal.
- Tuples: positions are `(x, y, z)`, rotations `(x, y, z, w)` quaternions;
  colors are tagged - `Srgba((red: .., green: .., blue: .., alpha: ..))`.

### Asset paths

Asset paths are SCHEMED strings, never bare: `self://` (your bundle),
`dep://base/` (base game - see the [base content catalog](../base-content/)),
`dep://<id>/` (a declared dependency).

## The reference pages

<div id="wiki-children"></div>

## The vocabulary by family

| family | constructs |
|---|---|
| Mod structure | [bundle and content files](../mod-files/), [`Campaign`](../campaigns/), [`Lesson`](../lessons/), [`Scenario`](../scenarios/), [`Section`](../sections/), [`.nova` pricing constants](../prices/), [`research`](../research/#the-research-declaration), [`Ship`](../ships/), [`StartRole`](../start-roles/), [`Station`](../stations/), [`Style`](../styles/), [Cargo](../cargo/) |
| Handler fields | [`name`](../events/), [`once`](../scenarios/#once---a-beat-that-happens-one-time), [`filters`](../filters/), [`actions`](../actions/) |
| Events (53) | [`OnStart`](../events/#onstart), [`OnResume`](../events/#onresume), [`OnUpdate`](../events/#onupdate), [`OnTimerEnd`](../events/#ontimerend), [`OnActionRefused`](../events/#onactionrefused), [`OnCinematicFinished`](../events/#cinematic-endings), [`OnCinematicSkipped`](../events/#cinematic-endings), [`OnDefeated`](../events/#ondefeated), [`OnDestroyed`](../events/#ondestroyed), [`OnNeutralized`](../events/#onneutralized), [`OnEnter`](../events/#onenter), [`OnExit`](../events/#onexit), [`OnGotoComplete`](../events/#player-maneuver-completion), [`OnStopComplete`](../events/#player-maneuver-completion), [`OnOrbitStart`](../events/#orbit-lifecycle), [`OnOrbitStable`](../events/#orbit-lifecycle), [`OnOrbitLap`](../events/#orbit-lifecycle), [`OnOrbitUnstable`](../events/#orbit-lifecycle), [`OnOrbitEnd`](../events/#orbit-lifecycle), [`OnTravelLockStart`](../events/#lock-lifecycle), [`OnTravelLockEnd`](../events/#lock-lifecycle), [`OnCombatLockStart`](../events/#lock-lifecycle), [`OnCombatLockEnd`](../events/#lock-lifecycle), [`OnDocked`](../events/#docking-lifecycle), [`OnUndocked`](../events/#docking-lifecycle), [`OnShipOrderComplete`](../events/#onshipordercomplete), [`OnShipOrderInterrupted`](../events/#onshiporderinterrupted), [`OnShipOrderResumed`](../events/#onshiporderresumed), [`OnShipOrderCanceled`](../events/#onshipordercanceled), [`OnShipOrderFailed`](../events/#onshiporderfailed), [`OnMined`](../events/#hold-events), [`OnPickedUp`](../events/#hold-events), [`OnJettisoned`](../events/#hold-events), [`OnTraded`](../events/#hold-events), [`OnCreditsChanged`](../events/#hold-events), [`OnRepaired`](../events/#hold-events), [`OnItemUsed`](../events/#hold-events), [`OnRebuilt`](../events/#hold-events), [`OnAdded`](../events/#hold-events), [`OnEscortHired`](../events/#hold-events), [`OnStationBought`](../events/#hold-events), [`OnStripped`](../events/#hold-events), [`OnStored`](../events/#hold-events), [`OnWithdrawn`](../events/#hold-events), [`OnJobAccepted`](../events/#onjobaccepted), [`OnJobDone`](../events/#onjobdone), [`OnJobHandedIn`](../events/#onjobhandedin), [`OnJobDropped`](../events/#onjobdropped), [`OnGoalStepDone`](../events/#goal-events), [`OnGoalStepHandedIn`](../events/#goal-events), [`OnRelationChanged`](../events/#onrelationchanged), [`OnSectorEntered`](../events/#onsectorentered), [`OnInterfaceOpened`](../events/#oninterfaceopened) |
| Filters (6) | [`Entity`](../filters/#entity), [`Timer`](../filters/#timer), [`Cinematic`](../filters/#cinematic), [`ShipOrder`](../filters/#shiporder), [`Expression`](../filters/#expression), [`Conditional`](../filters/#conditional) (`Not` / `And` / `Or`) |
| Actions (59) | spawning: [`SpawnScenarioObject`](../actions/#spawnscenarioobject), [`SpawnStartRole`](../actions/#spawnstartrole), [`ScatterObjects`](../actions/#scatterobjects), [`DespawnScenarioObject`](../actions/#despawnscenarioobject), [`CreateScenarioArea`](../actions/#createscenarioarea) - mission: [`Objective`](../actions/#objective), [`ObjectiveComplete`](../actions/#objectivecomplete), [`ObjectiveMarkerAttach`](../actions/#objectivemarkerattach), [`ObjectiveMarkerDetach`](../actions/#objectivemarkerdetach), [`NarrativeCue`](../actions/#narrativecue), [`HudReadout`](../actions/#hudreadout), [`ObjectiveChipHold`](../actions/#objectivechiphold), [`HintEmphasisSet`](../actions/#hintemphasisset), [`HintEmphasisClear`](../actions/#hintemphasisclear) - sound: [`PlaySound`](../actions/#playsound) - pacing: [`Sequence`](../actions/#sequence), [`Cinematic`](../actions/#cinematic), [`CancelCinematic`](../actions/#cancelcinematic), [`CinematicTitle`](../actions/#cinematictitle) - flow: [`Outcome`](../actions/#outcome), [`NextScenario`](../actions/#nextscenario), [`BackdropDone`](../actions/#backdropdone) - ships: [`SetShipCapabilityStop`](../actions/#ship-capabilities), [`SetShipCapabilityGoto`](../actions/#ship-capabilities), [`SetShipCapabilityOrbit`](../actions/#ship-capabilities), [`SetShipCapabilityLock`](../actions/#ship-capabilities), [`SetShipCapabilityRcs`](../actions/#ship-capabilities), [`SetShipCapabilityPointDefense`](../actions/#ship-capabilities), [`SetAllegiance`](../actions/#setallegiance), [`SetInfiniteAmmo`](../actions/#setinfiniteammo), [`RefillAmmo`](../actions/#refillammo), [`ZeroShipMotion`](../actions/#zeroshipmotion) - helm orders: [`MoveShipTo`](../actions/#moveshipto), [`ForceAlign`](../actions/#forcealign), [`StopShip`](../actions/#stopship), [`PatrolShip`](../actions/#patrolship), [`OrbitShip`](../actions/#orbitship), [`ClearShipOrder`](../actions/#clearshiporder) - forced fire: [`ForceRailgunFire`](../actions/#forcerailgunfire), [`ForceTorpedoFire`](../actions/#forcetorpedofire) - AI constraints: [`SetAILeash`](../actions/#setaileash), [`SetAIEngageRange`](../actions/#setaiengagerange), [`SetAIPointDefenseRange`](../actions/#setaipointdefenserange) - trade: [`GrantCredits`](../actions/#grantcredits), [`GiveItems`](../actions/#giveitems), [`TakeItems`](../actions/#takeitems), [`PostJob`](../actions/#postjob) - world state: [`SetRelation`](../actions/#setrelation) - state: [`VariableSet`](../actions/#variableset), [`TimerStart`](../actions/#timerstart), [`TimerCancel`](../actions/#timercancel), [`DebugMessage`](../actions/#debugmessage) - view: [`SetCamera`](../actions/#setcamera), [`SetCameraAnchor`](../actions/#setcameraanchor), [`ReleaseCamera`](../actions/#releasecamera), [`Screenshot`](../actions/#screenshot), [`SetSkybox`](../actions/#setskybox) - control: [`SuspendPlayerControl`](../actions/#suspendplayercontrol), [`ResumePlayerControl`](../actions/#resumeplayercontrol) |
| Objects (7) | [`Anchor`](../objects/#anchor), [`Asteroid`](../objects/#asteroid), [`Planet`](../objects/#planet), [`Spaceship`](../objects/#spaceship), [`Station`](../objects/#station), [`Beacon`](../objects/#beacon), [`Light`](../objects/#light) (`Directional` / `Point`) |
| Damage effects (3) | [`Cracks`, `Sparks`, `Plume`](../sections/#damage-effects) - the looks a section wears as it is damaged, authored in `base.damage_effects` |
| Expression nodes (16) | values: [`Number`, `String`, `Boolean`](../expressions/#values-the-literal-types) - atoms: [`Literal`, `Name`, `Query`, `Parens`](../expressions/#factors-the-atoms) - terms: [`Factor`, `Multiply`, `Divide`](../expressions/#terms-multiply-divide) - expressions: [`Term`, `Add`, `Subtract`](../expressions/#expressions-add-subtract-the-value-root) - conditions: [`LessThan`, `GreaterThan`, `Equal`](../expressions/#conditions-the-boolean-root) |
| Base ids & assets | [section prototypes](../base-content/#section-prototypes), [scenario ids](../base-content/#scenario-ids), [ship ids](../ships/#base-ships), [start role ids](../start-roles/#base-start-roles), [style ids](../base-content/#skin-styles), [`dep://base/` assets](../base-content/#assets-what-depbase-can-reach) |

The wiki search (sidebar) indexes every construct name, so typing
`ScatterObjects` or `OnEnter` up there jumps straight to the right page.

## Every construct, A to Z

**A** - [`Add`](../expressions/#expressions-add-subtract-the-value-root) (expression node),
[`AI`](../objects/#the-controller) (ship controller),
[`Anchor`](../objects/#anchor) (object),
[`And`](../filters/#conditional) (filter combinator),
[`Asteroid`](../objects/#asteroid) (object)

**B** - [`Beacon`](../objects/#beacon) (object),
[`Boolean`](../expressions/#values-the-literal-types) (literal),
[`Box`](../actions/#scatterobjects) (scatter region)

**C** - [`Campaign`](../campaigns/) (content item),
[`CancelCinematic`](../actions/#cancelcinematic) (action),
[`Cinematic`](../actions/#cinematic) (action),
[`Cinematic`](../filters/#cinematic) (filter),
[`CinematicTitle`](../actions/#cinematictitle) (action),
[`ClearShipOrder`](../actions/#clearshiporder) (action),
[`Conditional`](../filters/#conditional) (filter),
[`Cracks`](../sections/#damage-effects) (damage effect),
[`CreateScenarioArea`](../actions/#createscenarioarea) (action)

**D** - [`DebugMessage`](../actions/#debugmessage) (action),
[`DespawnScenarioObject`](../actions/#despawnscenarioobject) (action),
[`Directional`](../objects/#light) (light method),
[`Divide`](../expressions/#terms-multiply-divide) (expression node)

**E** - [`Entity`](../filters/#entity) (filter),
[`Equal`](../expressions/#conditions-the-boolean-root) (condition),
[`Expression`](../filters/#expression) (filter)

**F** - [`Factor`](../expressions/#terms-multiply-divide) (expression node),
[`ForceAlign`](../actions/#forcealign),
[`ForceRailgunFire`](../actions/#forcerailgunfire),
[`ForceTorpedoFire`](../actions/#forcetorpedofire) (actions)

**G** - [`GiveItems`](../actions/#giveitems),
[`GrantCredits`](../actions/#grantcredits) (actions),
[`GreaterThan`](../expressions/#conditions-the-boolean-root) (condition)

**H** - [`HintEmphasisClear`](../actions/#hintemphasisclear),
[`HintEmphasisSet`](../actions/#hintemphasisset),
[`HudReadout`](../actions/#hudreadout) (actions)

**I** - [`Inline`](../objects/#the-sections-list) (section source)

**K** - [`Keyboard` / `Mouse` / `Gamepad`](../objects/#the-controller) (input bindings)

**L** - [`LessThan`](../expressions/#conditions-the-boolean-root) (condition),
[`Lesson`](../lessons/) (content item),
[`Light`](../objects/#light) (object),
[`Literal`](../expressions/#factors-the-atoms) (expression node)

**M** - [`MoveShipTo`](../actions/#moveshipto) (action),
[`Multiply`](../expressions/#terms-multiply-divide) (expression node)

**N** - [`Name`](../expressions/#factors-the-atoms) (expression node),
[`NarrativeCue`](../actions/#narrativecue) (action),
[`NextScenario`](../actions/#nextscenario) (action),
[`non_combatant`](../objects/#the-controller) (AI controller field),
[`Not`](../filters/#conditional) (filter combinator),
[`Number`](../expressions/#values-the-literal-types) (literal)

**O** - [`Objective`](../actions/#objective),
[`ObjectiveChipHold`](../actions/#objectivechiphold),
[`ObjectiveComplete`](../actions/#objectivecomplete),
[`ObjectiveMarkerAttach`](../actions/#objectivemarkerattach),
[`ObjectiveMarkerDetach`](../actions/#objectivemarkerdetach) (actions),
[`OnActionRefused`](../events/#onactionrefused),
[`OnAdded`](../events/#hold-events),
[`OnCinematicFinished`](../events/#cinematic-endings),
[`OnCinematicSkipped`](../events/#cinematic-endings),
[`OnCombatLockEnd`](../events/#lock-lifecycle),
[`OnCombatLockStart`](../events/#lock-lifecycle),
[`OnCreditsChanged`](../events/#hold-events),
[`OnDefeated`](../events/#ondefeated),
[`OnDestroyed`](../events/#ondestroyed),
[`OnDocked`](../events/#docking-lifecycle),
[`OnEnter`](../events/#onenter),
[`OnEscortHired`](../events/#hold-events),
[`OnExit`](../events/#onexit),
[`OnGotoComplete`](../events/#player-maneuver-completion),
[`OnInterfaceOpened`](../events/#oninterfaceopened),
[`OnJettisoned`](../events/#hold-events),
[`OnJobAccepted`](../events/#onjobaccepted),
[`OnJobDone`](../events/#onjobdone),
[`OnJobDropped`](../events/#onjobdropped),
[`OnJobHandedIn`](../events/#onjobhandedin),
[`OnMined`](../events/#hold-events),
[`OnNeutralized`](../events/#onneutralized),
[`OnOrbitEnd`](../events/#orbit-lifecycle),
[`OnOrbitLap`](../events/#orbit-lifecycle),
[`OnOrbitStable`](../events/#orbit-lifecycle),
[`OnOrbitStart`](../events/#orbit-lifecycle),
[`OnOrbitUnstable`](../events/#orbit-lifecycle),
[`OnPickedUp`](../events/#hold-events),
[`OnRebuilt`](../events/#hold-events),
[`OnRepaired`](../events/#hold-events),
[`OnResume`](../events/#onresume),
[`OnSectorEntered`](../events/#onsectorentered),
[`OnShipOrderCanceled`](../events/#onshipordercanceled),
[`OnShipOrderComplete`](../events/#onshipordercomplete),
[`OnShipOrderFailed`](../events/#onshiporderfailed),
[`OnShipOrderInterrupted`](../events/#onshiporderinterrupted),
[`OnShipOrderResumed`](../events/#onshiporderresumed),
[`OnRelationChanged`](../events/#onrelationchanged),
[`OnStart`](../events/#onstart),
[`OnStationBought`](../events/#hold-events),
[`OnStopComplete`](../events/#player-maneuver-completion),
[`OnStored`](../events/#hold-events),
[`OnStripped`](../events/#hold-events),
[`OnTimerEnd`](../events/#ontimerend),
[`OnTraded`](../events/#hold-events),
[`OnTravelLockEnd`](../events/#lock-lifecycle),
[`OnTravelLockStart`](../events/#lock-lifecycle),
[`OnUndocked`](../events/#docking-lifecycle),
[`OnUpdate`](../events/#onupdate),
[`OnWithdrawn`](../events/#hold-events) (events),
[`once`](../scenarios/#once---a-beat-that-happens-one-time) (handler field),
[`OrbitShip`](../actions/#orbitship) (action),
[`Or`](../filters/#conditional) (filter combinator),
[`order_interruption`](../objects/#the-controller) (AI controller field),
[`Outcome`](../actions/#outcome) (action)

**P** - [`Parens`](../expressions/#factors-the-atoms) (expression node),
[`PatrolShip`](../actions/#patrolship) (action),
[`Planet`](../objects/#planet) (object),
[`Player`](../objects/#the-controller) (ship controller),
[`PlaySound`](../actions/#playsound) (action),
[`Plume`](../sections/#damage-effects) (damage effect),
[`Point`](../objects/#light) (light method),
[`PostJob`](../actions/#postjob) (action),
[`Prototype`](../objects/#the-sections-list) (section source)

**Q** - [`Query`](../expressions/#factors-the-atoms) (expression node)

**R** - [`RefillAmmo`](../actions/#refillammo) (action),
[`ReleaseCamera`](../actions/#releasecamera) (action),
[`research`](../research/#the-research-declaration) (declaration),
[`ResumePlayerControl`](../actions/#resumeplayercontrol) (action),
[`Ring`](../actions/#scatterobjects) (scatter region)

**S** - [`ScatterObjects`](../actions/#scatterobjects) (action),
[`Scenario`](../scenarios/) (content item),
[`Screenshot`](../actions/#screenshot) (action),
[`Section`](../sections/) (content item),
[`Sequence`](../actions/#sequence) (action),
[`SetAIEngageRange`](../actions/#setaiengagerange),
[`SetAILeash`](../actions/#setaileash),
[`SetAIPointDefenseRange`](../actions/#setaipointdefenserange) (actions),
[`SetAllegiance`](../actions/#setallegiance),
[`SetCamera`](../actions/#setcamera),
[`SetCameraAnchor`](../actions/#setcameraanchor),
[`SetInfiniteAmmo`](../actions/#setinfiniteammo) (action),
[`SetShipCapabilityGoto`](../actions/#ship-capabilities),
[`SetShipCapabilityLock`](../actions/#ship-capabilities),
[`SetShipCapabilityOrbit`](../actions/#ship-capabilities),
[`SetShipCapabilityPointDefense`](../actions/#ship-capabilities),
[`SetShipCapabilityRcs`](../actions/#ship-capabilities),
[`SetShipCapabilityStop`](../actions/#ship-capabilities) (actions),
[`SetSkybox`](../actions/#setskybox),
[`SetRelation`](../actions/#setrelation),
[`Ship`](../ships/) (content item),
[`ShipOrder`](../filters/#shiporder) (filter),
[`Sparks`](../sections/#damage-effects) (damage effect),
[`SpawnScenarioObject`](../actions/#spawnscenarioobject) (actions),
[`Spaceship`](../objects/#spaceship) (object),
[`StartRole`](../start-roles/) (content item),
[`Station`](../stations/) (content item),
[`Station`](../objects/#station) (object),
[`StopShip`](../actions/#stopship),
[`String`](../expressions/#values-the-literal-types) (literal),
[`Style`](../styles/) (content item),
[`Subtract`](../expressions/#expressions-add-subtract-the-value-root) (expression node),
[`SuspendPlayerControl`](../actions/#suspendplayercontrol) (action)

**T** - [`TakeItems`](../actions/#takeitems) (action),
[`Term`](../expressions/#expressions-add-subtract-the-value-root) (expression node),
[`Timer`](../filters/#timer) (filter),
[`TimerCancel`](../actions/#timercancel),
[`TimerStart`](../actions/#timerstart) (actions),
[Cargo](../cargo/) (content item)

**V** - [`VariableSet`](../actions/#variableset) (action)

**Z** - [`ZeroShipMotion`](../actions/#zeroshipmotion) (action)

Typed queries and their auto-updating watched variables also belong to the
vocabulary:
[queries and watched variables](../expressions/#queries-and-watched-variables).

## Extending the vocabulary

A construct that does not exist here cannot be authored - adding an
event, filter, action or object kind is a small Rust change, covered in the
[developer book](../../dev/). If you add one, its entry lands on these pages
in the same task.
