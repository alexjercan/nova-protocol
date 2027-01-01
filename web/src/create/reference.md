# Modding reference

Use this reference to look up every event, filter, action, object kind, and expression node supported by the scenario engine. Each linked page provides field tables (types, defaults, and units), examples, and cross-references.

Follow [Create your first scenario](../author-a-scenario/) to build a playable scenario first, and [Publish a mod](../publish-a-mod/) to package and share it. Use this page when you need exact syntax and field details.

<a id="how-content-is-written"></a>
## Gameplay files and content files

All mod files use the `.nova` format. Write gameplay declarations in `*.nova` files: scenarios, sections, ships, stations, items, recipes, research, cargo, start roles, faction profiles, jobs, and encounters. Write presentations, styles, campaigns, lessons, UI themes, and music tracks in `*.content.nova` files. An unknown or misspelled field causes a load error in both.

<a id="nova-spelling"></a>
### `.nova` syntax

- A gameplay declaration uses `<kind> <namespace>/<name> { field = value ... }`, where your mod owns its namespace ([content files](../mod-files/#content-files)).
- Calls use snake_case: `set_ai_leash(ship = "picket")`, `prototype(id = "base/interceptor")`. Unit variants are bare identifiers (`victory`, `chapter`). Event handlers use `on OnStart { ... }`.
- Optional fields accept a bare value (`range = 600`) or `none`. Defaulted fields can be omitted.
- Records use `{ name = value }`, lists use `[a, b]`, vectors use `(x, y, z)`, durations include a unit (`12s`), and comments start with `//`.
- Asset paths require a scheme (see below).

- The tables on the reference pages show the type name of an event, filter, action, or object, such as `ObjectiveComplete`. In a handler, write the name of a filter or an action in snake_case, such as `objective_complete(id = "clear_lane")`. Event names keep their spelling, such as `OnStart`.

<a id="content-file-syntax"></a>
### `*.content.nova` syntax

- A declaration uses `<kind> { id = "...", field = value, ... }`. The id is a string field in the block. The kinds are listed in [Mod files](../mod-files/#content-files).
- Separate fields with commas, and write a duration as a number of seconds, such as `open_seconds = 0.25`.
- A value with several forms is a call in snake_case: `media = image(image = "...", alt = "...")`, `kind = hull(render_mesh = "...")`. A form without fields is a bare identifier, such as `tint = baked`.
- Positions are `(x, y, z)`, rotations are `(x, y, z, w)` quaternions, and colors are `srgba(red = .., green = .., blue = .., alpha = ..)` or `linear_rgba(...)`.

### Asset paths

Always include a scheme on asset paths: `self://` (your bundle), `dep://base/` (base game; see [base content catalog](../base-content/)), or `dep://<id>/` (a declared dependency).

## The reference pages

<div id="wiki-children"></div>

<a id="the-vocabulary-by-family"></a>
## Modding constructs by type

| family | constructs |
|---|---|
| Mod structure | [bundle and content files](../mod-files/), [`.nova` syntax](../nova-language/), [`item`, `recipe`, `hull_repair`, `world`](../items-recipes-rules/), [`job`, `encounter`](../jobs-encounters/), [`campaign`](../campaigns/), [`lesson`](../lessons/), [`Scenario`](../scenarios/), [`Section`](../sections/), [`.nova` pricing constants](../prices/), [`research`](../research/#the-research-declaration), [`Ship`](../ships/), [`StartRole`](../start-roles/), [`Station`](../stations/), [`style`](../styles/), [Faction palettes](../palettes/), [`ui_theme`](../ui-themes/), [Cargo](../cargo/), [`music_track`](../mod-files/#music-tracks), [`section_presentation`](../sections/#nova-sections), [`asteroid_presentation`](../objects/#asteroid), [`ship_presentation`, `station_presentation`](../ships/#the-presentation) |
| Handler fields | [`name`](../events/), [`once`](../scenarios/#once---a-beat-that-happens-one-time), [`filters`](../filters/), [`actions`](../actions/) |
| Events (73) | [`OnStart`](../events/#onstart), [`OnResume`](../events/#onresume), [`OnUpdate`](../events/#onupdate), [`OnTimerEnd`](../events/#ontimerend), [`OnActionRefused`](../events/#onactionrefused), [`OnCinematicFinished`](../events/#cinematic-endings), [`OnCinematicSkipped`](../events/#cinematic-endings), [`OnOutcome`](../events/#onoutcome), [`OnDefeated`](../events/#ondefeated), [`OnDamage`](../events/#ondamage), [`OnDestroyed`](../events/#ondestroyed), [`OnNeutralized`](../events/#onneutralized), [`OnPointDefenseBlocked`](../events/#onpointdefenseblocked), [`OnEnter`](../events/#onenter), [`OnExit`](../events/#onexit), [`OnGotoStart`](../events/#player-maneuver-completion), [`OnGotoComplete`](../events/#player-maneuver-completion), [`OnStopComplete`](../events/#player-maneuver-completion), [`OnAutopilotCanceled`](../events/#player-maneuver-completion), [`OnOrbitStart`](../events/#orbit-lifecycle), [`OnOrbitStable`](../events/#orbit-lifecycle), [`OnOrbitLap`](../events/#orbit-lifecycle), [`OnOrbitUnstable`](../events/#orbit-lifecycle), [`OnOrbitEnd`](../events/#orbit-lifecycle), [`OnTravelLockStart`](../events/#lock-lifecycle), [`OnTravelLockEnd`](../events/#lock-lifecycle), [`OnCombatLockStart`](../events/#lock-lifecycle), [`OnCombatLockEnd`](../events/#lock-lifecycle), [`OnDocked`](../events/#docking-lifecycle), [`OnUndocked`](../events/#docking-lifecycle), [`OnShipOrderComplete`](../events/#onshipordercomplete), [`OnShipOrderInterrupted`](../events/#onshiporderinterrupted), [`OnShipOrderResumed`](../events/#onshiporderresumed), [`OnShipOrderCanceled`](../events/#onshipordercanceled), [`OnShipOrderFailed`](../events/#onshiporderfailed), [`OnMined`](../events/#hold-events), [`OnMiningMissed`](../events/#hold-events), [`OnPickedUp`](../events/#hold-events), [`OnJettisoned`](../events/#hold-events), [`OnTraded`](../events/#hold-events), [`OnCreditsChanged`](../events/#hold-events), [`OnRepaired`](../events/#hold-events), [`OnItemUsed`](../events/#hold-events), [`OnRebuilt`](../events/#hold-events), [`OnAdded`](../events/#hold-events), [`OnEscortHired`](../events/#hold-events), [`OnStationBought`](../events/#hold-events), [`OnStripped`](../events/#hold-events), [`OnStored`](../events/#hold-events), [`OnWithdrawn`](../events/#hold-events), [`OnJobAccepted`](../events/#onjobaccepted), [`OnJobDone`](../events/#onjobdone), [`OnJobHandedIn`](../events/#onjobhandedin), [`OnJobDropped`](../events/#onjobdropped), [`OnGoalStepDone`](../events/#goal-events), [`OnGoalStepHandedIn`](../events/#goal-events), [`OnRelationChanged`](../events/#onrelationchanged), [`OnSectorEntered`](../events/#onsectorentered), [`OnMatchComplete`](../events/#player-maneuver-completion), [`OnComponentLock`](../events/#lock-lifecycle), [`OnHelmTaken`](../events/#docking-lifecycle), [`OnHelmReleased`](../events/#docking-lifecycle), [`OnTaken`](../events/#hold-events), [`OnGiven`](../events/#hold-events), [`OnCrafted`](../events/#hold-events), [`OnReloaded`](../events/#hold-events), [`OnSectionBound`](../events/#ship-and-station-events), [`OnControlSwitched`](../events/#ship-and-station-events), [`OnRefurbished`](../events/#ship-and-station-events), [`OnResearched`](../events/#ship-and-station-events), [`OnStationOrder`](../events/#ship-and-station-events), [`OnFleetOrder`](../events/#ship-and-station-events), [`OnInterfaceOpened`](../events/#oninterfaceopened) |
| Filters (6) | [`Entity`](../filters/#entity), [`Timer`](../filters/#timer), [`Cinematic`](../filters/#cinematic), [`ShipOrder`](../filters/#shiporder), [`Expression`](../filters/#expression), [`Conditional`](../filters/#conditional) (`Not` / `And` / `Or`) |
| Actions (70) | spawning: [`SpawnScenarioObject`](../actions/#spawnscenarioobject), [`SpawnStartRole`](../actions/#spawnstartrole), [`ScatterObjects`](../actions/#scatterobjects), [`SpawnCanister`](../actions/#spawncanister), [`DespawnScenarioObject`](../actions/#despawnscenarioobject), [`CreateScenarioArea`](../actions/#createscenarioarea) - mission: [`Objective`](../actions/#objective), [`ObjectiveComplete`](../actions/#objectivecomplete), [`ObjectiveMarkerAttach`](../actions/#objectivemarkerattach), [`ObjectiveMarkerDetach`](../actions/#objectivemarkerdetach), [`NarrativeCue`](../actions/#narrativecue), [`EndTalk`](../actions/#endtalk), [`HudReadout`](../actions/#hudreadout), [`SetRibbonKeys`](../actions/#setribbonkeys), [`HintEmphasisSet`](../actions/#hintemphasisset), [`HintEmphasisClear`](../actions/#hintemphasisclear) - sound: [`PlaySound`](../actions/#playsound), [`PlayMusic`](../actions/#playmusic), [`StopMusic`](../actions/#stopmusic) - pacing: [`Sequence`](../actions/#sequence), [`Cinematic`](../actions/#cinematic), [`PickOne`](../actions/#pickone), [`CancelCinematic`](../actions/#cancelcinematic), [`CinematicTitle`](../actions/#cinematictitle), [`ScreenEffect`](../actions/#screeneffect), [`ClearScreenEffect`](../actions/#clearscreeneffect) - flow: [`Outcome`](../actions/#outcome), [`NextScenario`](../actions/#nextscenario), [`BackdropDone`](../actions/#backdropdone) - ships: [`SetShipCapabilityStop`](../actions/#ship-capabilities), [`SetShipCapabilityGoto`](../actions/#ship-capabilities), [`SetShipCapabilityOrbit`](../actions/#ship-capabilities), [`SetShipCapabilityLock`](../actions/#ship-capabilities), [`SetShipCapabilityRcs`](../actions/#ship-capabilities), [`SetShipCapabilityPointDefense`](../actions/#ship-capabilities), [`SetAllegiance`](../actions/#setallegiance), [`SetInfiniteAmmo`](../actions/#setinfiniteammo), [`RefillAmmo`](../actions/#refillammo), [`ZeroShipMotion`](../actions/#zeroshipmotion), [`ShipScan`](../actions/#shipscan), [`DestroyShip`](../actions/#destroyship) - helm orders: [`MoveShipTo`](../actions/#moveshipto), [`ForceAlign`](../actions/#forcealign), [`StopShip`](../actions/#stopship), [`PatrolShip`](../actions/#patrolship), [`OrbitShip`](../actions/#orbitship), [`ClearShipOrder`](../actions/#clearshiporder) - forced fire: [`ForceRailgunFire`](../actions/#forcerailgunfire), [`ForceTorpedoFire`](../actions/#forcetorpedofire) - AI constraints: [`SetAILeash`](../actions/#setaileash), [`SetAIEngageRange`](../actions/#setaiengagerange), [`SetAIPointDefenseRange`](../actions/#setaipointdefenserange) - trade: [`GrantCredits`](../actions/#grantcredits), [`GiveItems`](../actions/#giveitems), [`TakeItems`](../actions/#takeitems), [`PostJob`](../actions/#postjob), [`SetStationPriceMultiplier`](../actions/#setstationpricemultiplier) - world state: [`SetRelation`](../actions/#setrelation), [`GrantResearch`](../actions/#grantresearch) - state: [`VariableSet`](../actions/#variableset), [`TimerStart`](../actions/#timerstart), [`TimerCancel`](../actions/#timercancel), [`DebugMessage`](../actions/#debugmessage) - view: [`SetCamera`](../actions/#setcamera), [`SetCameraAnchor`](../actions/#setcameraanchor), [`ReleaseCamera`](../actions/#releasecamera), [`Screenshot`](../actions/#screenshot), [`SetSkybox`](../actions/#setskybox) - control: [`SuspendPlayerControl`](../actions/#suspendplayercontrol), [`ResumePlayerControl`](../actions/#resumeplayercontrol) |
| Objects (7) | [`Anchor`](../objects/#anchor), [`Asteroid`](../objects/#asteroid), [`Planet`](../objects/#planet), [`Spaceship`](../objects/#spaceship), [`Station`](../objects/#station), [`Beacon`](../objects/#beacon), [`Light`](../objects/#light) (`Directional` / `Point`) |
| Damage effects (3) | [`cracks`, `sparks`, `plume`](../sections/#damage-effects). Set in the `damage_effects` field of a `section_presentation`. |
| Expression nodes (17) | Literals: [`Number`, `String`, `Boolean`](../expressions/#values-the-literal-types) - Factors: [`Literal`, `Name`, `Query`, `Parens`](../expressions/#factors-the-atoms), [`Event`](../expressions/#event-fields) - Terms: [`Factor`, `Multiply`, `Divide`](../expressions/#terms-multiply-divide) - Expressions: [`Term`, `Add`, `Subtract`](../expressions/#expressions-add-subtract-the-value-root) - Conditions: [`LessThan`, `GreaterThan`, `Equal`](../expressions/#conditions-the-boolean-root) |
| Base ids & assets | [section prototypes](../base-content/#section-prototypes), [scenario ids](../base-content/#scenario-ids), [ship ids](../ships/#base-ships), [start role ids](../start-roles/#base-start-roles), [style ids](../base-content/#skin-styles), [`dep://base/` assets](../base-content/#assets-what-depbase-can-reach) |

Search the sidebar for any construct name (such as `ScatterObjects` or `OnEnter`) to jump directly to its reference page.

<a id="every-construct-a-to-z"></a>
## Modding construct index A to Z

**A** - [`Add`](../expressions/#expressions-add-subtract-the-value-root) (expression node),
[`AI`](../objects/#the-controller) (ship controller),
[`Anchor`](../objects/#anchor) (object),
[`And`](../filters/#conditional) (filter combinator),
[`Asteroid`](../objects/#asteroid) (object),
[`asteroid_presentation`](../objects/#asteroid) (content item)

**B** - [`BackdropDone`](../actions/#backdropdone) (action),
[`Beacon`](../objects/#beacon) (object),
[`Boolean`](../expressions/#values-the-literal-types) (literal),
[`Box`](../actions/#scatterobjects) (scatter region)

**C** - [`campaign`](../campaigns/) (content item),
[`CancelCinematic`](../actions/#cancelcinematic) (action),
[`Cinematic`](../actions/#cinematic) (action),
[`Cinematic`](../filters/#cinematic) (filter),
[`CinematicTitle`](../actions/#cinematictitle) (action),
[`ClearScreenEffect`](../actions/#clearscreeneffect) (action),
[`ClearShipOrder`](../actions/#clearshiporder) (action),
[`Conditional`](../filters/#conditional) (filter),
[`cracks`](../sections/#damage-effects) (damage effect),
[`CreateScenarioArea`](../actions/#createscenarioarea) (action)

**D** - [`DebugMessage`](../actions/#debugmessage) (action),
[`DespawnScenarioObject`](../actions/#despawnscenarioobject) (action),
[`DestroyShip`](../actions/#destroyship) (action),
[`Directional`](../objects/#light) (light method),
[`Divide`](../expressions/#terms-multiply-divide) (expression node)

**E** - [`Entity`](../filters/#entity) (filter),
[`EndTalk`](../actions/#endtalk) (action),
[`Equal`](../expressions/#conditions-the-boolean-root) (condition),
[`Event`](../expressions/#event-fields) (expression node),
[`Expression`](../filters/#expression) (filter)

**F** - [`Factor`](../expressions/#terms-multiply-divide) (expression node),
[`ForceAlign`](../actions/#forcealign),
[`ForceRailgunFire`](../actions/#forcerailgunfire),
[`ForceTorpedoFire`](../actions/#forcetorpedofire) (actions)

**G** - [`GiveItems`](../actions/#giveitems),
[`GrantCredits`](../actions/#grantcredits),
[`GrantResearch`](../actions/#grantresearch) (actions),
[`GreaterThan`](../expressions/#conditions-the-boolean-root) (condition)

**H** - [`HintEmphasisClear`](../actions/#hintemphasisclear),
[`HintEmphasisSet`](../actions/#hintemphasisset),
[`HudReadout`](../actions/#hudreadout) (actions)

**I** - [`Inline`](../objects/#the-sections-list) (section source)

**K** - [`Keyboard` / `Mouse` / `Gamepad`](../objects/#the-controller) (input bindings)

**L** - [`LessThan`](../expressions/#conditions-the-boolean-root) (condition),
[`lesson`](../lessons/) (content item),
[`Light`](../objects/#light) (object),
[`Literal`](../expressions/#factors-the-atoms) (expression node)

**M** - [`MoveShipTo`](../actions/#moveshipto) (action),
[`Multiply`](../expressions/#terms-multiply-divide) (expression node),
[`music_track`](../mod-files/#music-tracks) (content item)

**N** - [`Name`](../expressions/#factors-the-atoms) (expression node),
[`NarrativeCue`](../actions/#narrativecue) (action),
[`NextScenario`](../actions/#nextscenario) (action),
[`non_combatant`](../objects/#the-controller) (AI controller field),
[`Not`](../filters/#conditional) (filter combinator),
[`Number`](../expressions/#values-the-literal-types) (literal)

**O** - [`Objective`](../actions/#objective),
[`ObjectiveComplete`](../actions/#objectivecomplete),
[`ObjectiveMarkerAttach`](../actions/#objectivemarkerattach),
[`ObjectiveMarkerDetach`](../actions/#objectivemarkerdetach) (actions),
[`OnActionRefused`](../events/#onactionrefused),
[`OnAdded`](../events/#hold-events),
[`OnAutopilotCanceled`](../events/#player-maneuver-completion),
[`OnCinematicFinished`](../events/#cinematic-endings),
[`OnCinematicSkipped`](../events/#cinematic-endings),
[`OnCombatLockEnd`](../events/#lock-lifecycle),
[`OnCombatLockStart`](../events/#lock-lifecycle),
[`OnComponentLock`](../events/#lock-lifecycle),
[`OnControlSwitched`](../events/#ship-and-station-events),
[`OnCrafted`](../events/#hold-events),
[`OnCreditsChanged`](../events/#hold-events),
[`OnDamage`](../events/#ondamage),
[`OnDefeated`](../events/#ondefeated),
[`OnDestroyed`](../events/#ondestroyed),
[`OnDocked`](../events/#docking-lifecycle),
[`OnEnter`](../events/#onenter),
[`OnEscortHired`](../events/#hold-events),
[`OnExit`](../events/#onexit),
[`OnFleetOrder`](../events/#ship-and-station-events),
[`OnGiven`](../events/#hold-events),
[`OnGoalStepDone`](../events/#goal-events),
[`OnGoalStepHandedIn`](../events/#goal-events),
[`OnGotoComplete`](../events/#player-maneuver-completion),
[`OnGotoStart`](../events/#player-maneuver-completion),
[`OnHelmReleased`](../events/#docking-lifecycle),
[`OnHelmTaken`](../events/#docking-lifecycle),
[`OnInterfaceOpened`](../events/#oninterfaceopened),
[`OnItemUsed`](../events/#hold-events),
[`OnJettisoned`](../events/#hold-events),
[`OnJobAccepted`](../events/#onjobaccepted),
[`OnJobDone`](../events/#onjobdone),
[`OnJobDropped`](../events/#onjobdropped),
[`OnJobHandedIn`](../events/#onjobhandedin),
[`OnMatchComplete`](../events/#player-maneuver-completion),
[`OnMined`](../events/#hold-events),
[`OnMiningMissed`](../events/#hold-events),
[`OnNeutralized`](../events/#onneutralized),
[`OnOrbitEnd`](../events/#orbit-lifecycle),
[`OnOrbitLap`](../events/#orbit-lifecycle),
[`OnOrbitStable`](../events/#orbit-lifecycle),
[`OnOrbitStart`](../events/#orbit-lifecycle),
[`OnOrbitUnstable`](../events/#orbit-lifecycle),
[`OnOutcome`](../events/#onoutcome),
[`OnPickedUp`](../events/#hold-events),
[`OnPointDefenseBlocked`](../events/#onpointdefenseblocked),
[`OnRebuilt`](../events/#hold-events),
[`OnRefurbished`](../events/#ship-and-station-events),
[`OnReloaded`](../events/#hold-events),
[`OnRepaired`](../events/#hold-events),
[`OnResearched`](../events/#ship-and-station-events),
[`OnResume`](../events/#onresume),
[`OnSectionBound`](../events/#ship-and-station-events),
[`OnSectorEntered`](../events/#onsectorentered),
[`OnShipOrderCanceled`](../events/#onshipordercanceled),
[`OnShipOrderComplete`](../events/#onshipordercomplete),
[`OnShipOrderFailed`](../events/#onshiporderfailed),
[`OnShipOrderInterrupted`](../events/#onshiporderinterrupted),
[`OnShipOrderResumed`](../events/#onshiporderresumed),
[`OnRelationChanged`](../events/#onrelationchanged),
[`OnStart`](../events/#onstart),
[`OnStationBought`](../events/#hold-events),
[`OnStationOrder`](../events/#ship-and-station-events),
[`OnStopComplete`](../events/#player-maneuver-completion),
[`OnStored`](../events/#hold-events),
[`OnStripped`](../events/#hold-events),
[`OnTaken`](../events/#hold-events),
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
[`PickOne`](../actions/#pickone) (action),
[`Planet`](../objects/#planet) (object),
[`Player`](../objects/#the-controller) (ship controller),
[`PlayMusic`](../actions/#playmusic) (action),
[`PlaySound`](../actions/#playsound) (action),
[`plume`](../sections/#damage-effects) (damage effect),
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
[`ScreenEffect`](../actions/#screeneffect) (action),
[`Screenshot`](../actions/#screenshot) (action),
[`Section`](../sections/) (content item),
[`section_presentation`](../sections/#nova-sections) (content item),
[`Sequence`](../actions/#sequence) (action),
[`SetAIEngageRange`](../actions/#setaiengagerange),
[`SetAILeash`](../actions/#setaileash),
[`SetAIPointDefenseRange`](../actions/#setaipointdefenserange) (actions),
[`SetAllegiance`](../actions/#setallegiance),
[`SetCamera`](../actions/#setcamera),
[`SetCameraAnchor`](../actions/#setcameraanchor),
[`SetInfiniteAmmo`](../actions/#setinfiniteammo) (action),
[`SetRibbonKeys`](../actions/#setribbonkeys) (action),
[`SetShipCapabilityGoto`](../actions/#ship-capabilities),
[`SetShipCapabilityLock`](../actions/#ship-capabilities),
[`SetShipCapabilityOrbit`](../actions/#ship-capabilities),
[`SetShipCapabilityPointDefense`](../actions/#ship-capabilities),
[`SetShipCapabilityRcs`](../actions/#ship-capabilities),
[`SetShipCapabilityStop`](../actions/#ship-capabilities) (actions),
[`SetSkybox`](../actions/#setskybox),
[`SetRelation`](../actions/#setrelation),
[`SetStationPriceMultiplier`](../actions/#setstationpricemultiplier) (action),
[`Ship`](../ships/) (content item),
[`ship_presentation`](../ships/#the-presentation) (content item),
[`ShipOrder`](../filters/#shiporder) (filter),
[`sparks`](../sections/#damage-effects) (damage effect),
[`SpawnCanister`](../actions/#spawncanister) (action),
[`SpawnScenarioObject`](../actions/#spawnscenarioobject) (action),
[`SpawnStartRole`](../actions/#spawnstartrole) (action),
[`Spaceship`](../objects/#spaceship) (object),
[`StartRole`](../start-roles/) (content item),
[`Station`](../stations/) (content item),
[`station_presentation`](../ships/#the-presentation) (content item),
[`Station`](../objects/#station) (object),
[`StopMusic`](../actions/#stopmusic) (action),
[`StopShip`](../actions/#stopship),
[`String`](../expressions/#values-the-literal-types) (literal),
[`style`](../styles/) (content item),
[`Subtract`](../expressions/#expressions-add-subtract-the-value-root) (expression node),
[`SuspendPlayerControl`](../actions/#suspendplayercontrol) (action)

**T** - [`TakeItems`](../actions/#takeitems) (action),
[`Term`](../expressions/#expressions-add-subtract-the-value-root) (expression node),
[`Timer`](../filters/#timer) (filter),
[`TimerCancel`](../actions/#timercancel),
[`TimerStart`](../actions/#timerstart) (actions),
[Cargo](../cargo/) (content item)

**U** - [`ui_theme`](../ui-themes/) (content item)

**V** - [`VariableSet`](../actions/#variableset) (action)

**Z** - [`ZeroShipMotion`](../actions/#zeroshipmotion) (action)

Use [queries and watched variables](../expressions/#queries-and-watched-variables) to read world state and keep scenario variables up to date.

<a id="extending-the-vocabulary"></a>
## Add scenario constructs in Rust

See the [developer book](../../dev/) for how to add a new event, filter, action, or object kind in Rust. Add its reference entry here in the same change.
