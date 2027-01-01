# Jobs

<a id="jobs"></a>
## Available jobs

<!-- Pane: crates/nova_interface/src/jobs.rs and jobs/page.rs. Board and gate: crates/nova_gameplay/src/jobs.rs
     (`plan_job_hull_fit`, `station_job_offers`); starter board: crates/nova_world_base/src/jobs.rs
     (`post_station_boards`, `StarterBoardMarker`). -->

Every living generated station posts a board of three jobs based on the world seed, station, and your start role. Each board offer lasts 20 minutes of play (60 minutes for escort offers) before refreshing. Accepted jobs have no time limit. Handing in a job refreshes its board slot immediately. Two boards never offer the same wreck or target ship simultaneously.

| Job | What to do |
|---|---|
| `Bring 8 Iron ore` | Deliver the requested goods to the posting station (raw materials in lots of 4: 8 to 32 units). |
| `Recover 2 Hull plate from <wreck>` | Dock with the named wreck and collect the stack via **Take** or **Strip** (spawns a derelict 6 to 16 km out if none is nearby). |
| `Escort a hauler carrying 1,200 cr` | Meet the waiting hauler 2 km off the station (within 1 km while undocked) and escort it 12 to 16 km at 100 m/s past 1 to 3 raiders depending on station advancement. |
| `Answer a distress call` | Dock with a drifting neutral ship 6 to 16 km away. |
| `Neutralize <hull>` | Neutralize the named enemy ship (spawns a raider 8 to 16 km out if none is nearby). |
| `Rescue a stranded crew with 3 Medkit` | Dock with a drifting neutral ship 6 to 16 km away carrying the full requested stack (if short, the HUD shows `JOB-1: SHORT 2 MEDKIT` and the job stays open). |

Job rewards combine up to four components:

| Component | How it is calculated |
|---|---|
| **Base** | 0 cr for procurement, 100 cr for recovery, 200 cr for escort/distress/supply, 300 cr for bounty. Civilization advancement multiplies the base by up to 3. The posting fee adds 50 to 250 cr. |
| **Goods** | Procurement/supply pays 1.5x ask value of the goods; recovery pays 0.5x ask (up to 2,000 cr) and you keep the items; escort pays 25% of the hauler's cargo value. |
| **Range** | 30 cr per km to the job target (up to 3x at advanced stations). |
| **Threat** | 300 cr per planned enemy weapon (raider turrets for escorts, or live/planned weapons for bounties). |

## Assigned jobs and start role goals

The **Jobs** pane shows three tables: **Available** (distress calls first, then the docked station's board), **Assigned** (all accepted jobs from any station), and **Goal** (your start role's multi-step goal, `GOAL-1`, `GOAL-2`). Each row ends with up to three actions: **Map** (opens Sectors on the job's sector), the main action (**Accept**, the reward icon for **Hand in**, or a station locator icon), and **X** (discard/drop).

- Hover a disabled **Accept** to see hull requirements (`Needs a docking section`, `Needs a weapon section`, `Cargo too small: ...`, or `GONE`). Your starting station posts only jobs your current hull can accept.
- Hover a short procurement/supply **Progress** bar to see onboard recipes and charted stations that sell the item.
- Completed jobs show a green `Done` chip; once docked at the paying station (or anywhere for Goal steps), click the **Hand in** reward icon to collect your reward (stations pay even with 0 cr; `FULL` appears if your balance would overflow). Living generated stations regenerate credits over 30 minutes while unloaded (owned and scenario stations do not).
- Discarding a station board offer costs 100 cr and refreshes the slot immediately; dropping an accepted job is free (despawning spawned targets, with the slot waiting out its normal timer). Both require a second click to confirm (<kbd>Esc</kbd> or **Back** cancels).

In flight, accepted job targets wear a gold objective chip (`JOB-1 Answer 4.2 km`) that settles into a gold diamond with the range after 4 s (or pins to the screen edge off-screen). When work is done, a HUD notice reads `JOB-1 done: hand in at STN-1` and the chip moves to the hand-in station. Open World saves preserve accepted, ready, and completed jobs. A job is lost if its hauler is disabled/destroyed, its wreck/caller is destroyed before completion, or its posting station dies.

<a id="a-hail-job"></a>
## Distress calls

<!-- Row and gate: crates/nova_interface/src/jobs.rs
     (`update_jobs_pane`, `JOB_HAIL_DECLINE`, `hail_gate`). Offer, accept,
     hand-in and pay rules: crates/nova_gameplay/src/encounter.rs
     (`plan_hail_offer`, HAIL_OFFER_SECONDS 300) and
     crates/nova_gameplay/src/jobs.rs (`plan_hail_accept`,
     `plan_hail_hand_in`, `plan_hail_pay`). Notices:
     crates/nova_hud/src/hud_notice.rs `post_hail_notice`. -->

A stranded ship that sends you a [distress call](../../ships/#encounters) posts a 5-minute distress or supply offer at the top of **Available** (whether docked or in flight). Click **Accept** from anywhere (if your hull meets requirements), dock with the caller to accept automatically, or click **Decline** (X) for free.

Once accepted, the job moves to **Assigned** with **Map** and the **Drop** (X) button. Docking with the caller completes and pays the job immediately (`JOB-1 PAID 589 CR`). For a supply job, if you arrive short on goods, the job stays open and shows the **Hand in** reward icon while docked once you have the goods aboard. Destroying the caller fails the job.
