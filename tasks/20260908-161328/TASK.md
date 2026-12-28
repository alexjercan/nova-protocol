# Write the shared season-one story

- STATUS: CLOSED
- PRIORITY: 0
- TAGS: backlog,story,comic,moveto

## Goal

Write the complete first-season story for Nova Protocol's mainline campaign and
comic, from the approved opening through the season ending. Develop the causal
sequence, character decisions, scenes, and dialogue as one shared continuity,
not a separate novel. Keep this request and its follow-up work in this task.

The user accepted the four-page visual direction and Baikal card placement.
Story writing is now the main work; more illustration trials are not a
prerequisite. Episode one, **A useful job**, is complete and approved. The wider
season story is not yet complete or approved, so this task remains OPEN.

This development work does not gate a game release. Comic publication uses its
independent immutable `comic-*` tags, and unreleased season writing stays private.

Moved 2026-09-18 from v0.14.0 to the backlog by owner decision. Episode one and
the playable first chapter are enough for the initial game release; completing
the wider season remains separate work.

Confirmed backburner on 2026-09-21 by owner decision: this task stays OPEN on
the backlog at priority 0 and is NOT on the v0.15.0 board (epic
`20260921-231507`). It is not blocked and not cut - it is simply not scheduled,
and it does not gate any v0.15.0 work.

## Maintained sources

- [Shared season-one production outline](../../web/src/lore/seasons/season-1.md).
- [Lore ownership and publication rules](../../web/src/lore/README.md).
- [Public encyclopedia source](../../web/src/lore/index.md).
- [Reusable illustration library](../../scripts/nova_illustration/README.md).

Keep approved world facts and shared continuity in those sources. Maintained
scripts and art belong under `web/src/comics/`. Keep experiments, reviews, and
proof here, not a second maintained story specification.

## Authoring and reader groundwork

The user approved organizing `/story/` as a series landing, season contents,
and episode reader. Comic publication is separate from campaign availability;
unreleased scripts stay private. A normal episode targets 12-16 landscape
pages, with room for a longer opening that completes the rescue and homecoming.

The user accepted the eighteen-page opening arc, with clarity and staging
revisions. The opening is in 2078. Page 2 introduces Samir checking residential
supplies while Leila examines the pump; the original dialogue and coffee/window
beats remain. Leila inspects the replacement in person at Aquila. The funding
refusal is simpler, and the docked evacuation is staged in freefall. Gantry's
before/after introduction and first departure remain; timing stays qualitative.
The user accepted the revised opening, Gantry's intact/stranded model, and
Nadia/Owen/Ivo as working likenesses. They then chose the pressurized,
non-rotating transfer hall for Aquila: handholds, restrained cargo, exterior
berths, and a freight lock feeding Kaveri's external cradle. Pages 5-7 now have
private artwork. That script review included seven illustrated pages, with
pages 8-18 still scripted. The user accepted these pages and chose the real
website reader as the working preview, with a featured current season and
ordered episode lists. Maintained page/script sources now live under
`web/src/comics/season-1/episode-1/`. At that stage, normal local serving included
the draft and deployable builds excluded it. The user requested this single
source home and removal of the demo. Task-local page boards and their `.txt` source
snapshots are frozen evidence, not parallel readers. The wider season and its
critical choices are incomplete.

The approved authoring refactor gives every page a TS script and leaves Python
with named panel artwork only. The shared engine owns composition, lettering,
transcripts, and exports. Panels and Transcript now use compact toolbar buttons
and modals; the user removed Layout checks UI. All seven page exports remain
pixel-identical to the accepted reader output. No server was started.

The user clarified the browsing hierarchy: Story lists seasons only, and each
season opens a separate episode list. There are no duplicate reading shortcuts
or repeated season covers. Story returns to the library; the reader returns to
its episode list through the season title. This replaces the grouped-library
iteration. [Season browser review](SEASON-BROWSER-REVIEW.md) records the checks.

- [Maintained episode-one script](../../web/src/comics/season-1/episode-1/episode.ts).
- [TS/panel refactor and modal review](DSL-REVIEW.md).
- [Real-reader authoring workflow](../../web/src/comics/README.md),
  [initial reader review](READER-REVIEW.md), and
  [source consolidation review](SOURCE-REVIEW.md).
- [Frozen complete script review](episode-1/index.html), from before the
  real-reader migration.
- [Episode and archive review](EPISODE-REVIEW.md).
- [Approved feedback and revised-opening review](EPISODE-FEEDBACK.md).
- [Gantry and crew design board](gantry-study/index.html) and
  [art review](GANTRY-REVIEW.md).
- [Aquila pages 5-7](aquila-pages/index.html) and [batch review](AQUILA-REVIEW.md).

## Accepted illustrations: pages 8-10

The next three script pages now have draft artwork: the distress call, rescue
assessment, and funding refusal. All action and dialogue remain unchanged.
That batch brought the episode to ten illustrated pages out of eighteen.
The first seven page exports remain pixel-identical. The spare stays outside the
pressure window, the timing display shows only arrival order, and Daniel is
heard over comms without a new likeness. [Distress review](DISTRESS-REVIEW.md)
records the source, browser, layout, and publication-isolation checks. The user
accepted these pages and requested their commit, followed by the next pages.
The episode and wider season remain unfinished.

## Accepted direction: pages 11-12

Pages 8-10 were committed as `88a7445b4`, with full website CI passing. The next
two pages now show Kaveri's coast, the stranded hull, exterior port inspection,
and receiving preparations. The episode is twelve of eighteen pages illustrated;
all action and dialogue remain unchanged. The first ten page exports are exact.
[Intercept review](INTERCEPT-REVIEW.md) records the checks and page-13 decision.

The user approved the direction and chose the short rigid sealed connector.

## Docking illustration: page 13

Page 13 now shows the held approach, Leila and Tomas's checks, and the joined
collars. One opposed-heading arrangement supplies both exterior views. Shared
hulls, damage, and secured cargo are unchanged. Geometry checks cover hull
separation through closure and a hollow sleeve clear of the surrounding plating.
They are drawing checks, not engineering approval or a docking standard.

That batch brought the episode to thirteen illustrated pages. Spoken dialogue
is exact; the page-13 action records the approved connector choice. All first
twelve page exports are pixel-identical. [Docking review](DOCKING-REVIEW.md)
records the source, geometry, reader, and draft-isolation checks. The user then
approved continuing with the padded stretcher and straps.

## Transfer illustrations: pages 14-15

The new pages show the supported transfer, Samir's secured handover, Nadia's
last crossing, closing checks, and quiet separation. Rina and Ivo keep their
frame grips while Samir closes two temporary receiving clamps. New shared
body and arm poses retain the original frontal identities; the scene owns the
stretcher and equipment. No exact injury or medical capability is selected.

That batch brought the episode to fifteen illustrated pages. Dialogue remains
730 spoken words; panel 14a records the approved support equipment. The first
thirteen page exports are pixel-identical. [Transfer review](TRANSFER-REVIEW.md)
records source, illustration, reader, and draft-isolation checks. The user then
requested the next pages, carrying these poses into the return.

## Final illustrations: pages 16-18

The final three pages show the survivors' distinct reactions, practical Baikal
welcome, covered replacement in processing, later return to service, and the
recoverable penalty. Owen stays supported. Ebro still waits for the delayed load.
The last page returns to the same window and borrowed mug, without a new threat
or a claim that rescue alone destroys Clearwell.

All eighteen pages are now illustrated: fifty panels and 730 spoken words. The
new batch changes no action, dialogue, or purpose. The first fifteen page exports
remain pixel-identical, including the extracted receiving-clamp helper's output.
[Homecoming review](HOMECOMING-REVIEW.md) records the illustration, source, reader,
and fully-illustrated-draft exclusion checks.

That batch completed the artwork and left the episode awaiting final review.
The user then accepted the complete episode and requested task completion,
removal of its draft mentions, and a source commit.

## Episode-one completion

- [x] Complete and approve all eighteen pages, fifty panels, and 730 spoken words.
- [x] Replace the private page heading/footer with the season, episode, and title.
- [x] Mark the episode `released` so normal released-only builds include it and
  the reader, library, and episode list no longer show draft labels.
- [x] Keep panel art, action, dialogue, and composition exact during finalization.
- [x] Verify full website CI, illustration continuity, released root/prefix
  readers, exports, and unchanged panels after the framing-text substitutions.

[Completion review](COMPLETION-REVIEW.md) records the final build and browser
checks for the requested commit. The seven whole-season writing checks below
remain open; completing this episode does not complete the campaign or season.
No push, comic tag, or live deployment is authorized by this request.

## Comic publishing follow-up

The user approved independent `comic-*` releases. Comic-only builds own
`/story/`; full-site publishing preserves that directory. Both publishers use
one lock and exact source commits. The first rollout needs an empty-library
bootstrap before legacy root-level reader files can be removed. No release tag
or live deployment was created. [Deployment review](DEPLOYMENT-REVIEW.md) records
the build, publisher, and browser checks. Episode one is now selected by
released-only builds; live publication remains a separate step. The empty-library
bootstrap must use an earlier reviewed commit with no released episodes, not
the completed-episode commit.

## Writing plan

1. Develop the existing season progression into a complete causal outline.
   Connect its major turns through motivations, decisions, and consequences.
   Review unresolved choices instead of silently treating proposals as canon.
2. Break the whole season into scenes. Give each scene a viewpoint, active
   people and ships, purpose, decision or change, and consequence for the next
   scene. Propose episode and mission boundaries after the sequence works.
3. Draft scene action and dialogue for the comic. Show professional judgment,
   distinct voices, and relationships without lore lectures or crew roll calls.
   Keep scripts with the comic sources, proof with this task, and approved shared
   events in the production outline; do not maintain competing story accounts.
4. Develop the corresponding campaign story brief. Map the same events to
   whole-ship objectives and narrative cues. Identify interaction needs without
   claiming that unverified mechanics are implemented.
5. Review continuity, character arcs, setups and payoffs, ship whereabouts,
   travel and rescue logic, and the credibility of the ending. Resolve only the
   dates, locations, biographies, and technical details the story needs.

## Story constraints

- Comic and campaign share major events, decisions, and outcomes. The player
  operates the whole ship; comic interiors do not imply on-foot gameplay.
- The opening follows Kaveri's competent civilian crew through useful work and
  a costly noncombat rescue. Keep the approved sequence in the production
  outline. No opening combat, pirate cutaway, or pursuit is added.
- Establish recurring people, ships, and communities through work and
  dependencies before loss. Name deliberately authored ships. Hull loss and
  crew survival are separate decisions.
- Preserve the distinction between approved direction and open choices in the
  production outline. Do not invent completeness or technical specifications.
- The historical four-page study stops at departure from Baikal. That was not
  an episode boundary or an implementation of a campaign mission.

## Visual baseline and later work

- Keep the accepted frontal heads, close framing, body staging, light shadows,
  fine linework, and game-inspired industrial plating. The rejected angled
  faces are not the default for later drafts.
- Comic art uses broader color with green accents. Lore uses the color-only
  green treatment. Shared sources own recurring characters, ships, locations,
  and the palette; incidental props stay local.
- Baikal's orientation card belongs on its first exterior picture. Kaveri's
  stays at the move aboard. The approved year is 2078 on Earth's calendar;
  day, month, and precise orbital relationships remain open.
- The user accepted the page-1 expression trial and requested its commit.
  Rina uses an amused expression and Jonah a wry half-smile for the coffee
  exchange. Original defaults and other appearances are unchanged.
  Further expression work is not a prerequisite for writing the season.
- Visual acceptance does not establish dimensions, capacity, physical livery,
  ages, biographies, or final character likenesses.

## Artifacts

- [Working opening PoC](comic-opening-poc/index.html).
- [PoC scope and regeneration](comic-opening-poc/README.md).
- [Clean-line style trial](clean-line-study/index.html), with shared-source ships
  and a Lore colors preview.
- [Style, library, palette, and reference review](STYLE-REVIEW.md).
- [Expression comparisons](expression-study/README.md) and
  [expression trial review](EXPRESSION-REVIEW.md).
- [Review and verification record](REVIEW.md).
- [Requested commits](COMMIT-REVIEW.md) and [four-page restyle review](RESTYLE-REVIEW.md).
- [Frozen previous four-page version](proof/before-clean-line-opening/index.html).
- `proof/` holds inspected images and verification evidence, including the
  visual baseline before the dialogue/card revision.

The generator and its generated HTML/SVGs move together. Later artifacts for
this story work stay in this task. Do not move unrelated design studies:
`nova_ui_rework_poc.html`, `hud_rework_poc.html`, and
`nova_os_terminal_poc.html` are live website build inputs.

## Scope and constraints

1. The user approved the complete opening episode and requested its source
   commit with draft labels removed. Its metadata selects it for released-only
   builds. No live publishing, game release, or mission implementation is
   authorized.
2. Preserve the accepted studies, comparison copies, and evidence. New
   verification scripts and reviews stay with this task. Keep generated art
   and its sources together.
3. Keep the production outline unpublished. Public subject histories follow
   released comic or campaign events, with spoiler scope and release links.
4. Do not edit wiki pages, gameplay code, unrelated media, or other tasks.
   Writing a campaign brief does not authorize implementing its mechanics.
   No automatic publication or release is implied.
5. Durable documentation must not link to task artifacts. Use an active
   `TODO(<task-id>)` where a work pointer is useful, not a replacement task URL.

## Writing acceptance

- [ ] Complete and review the whole-season causal outline in the maintained source.
- [ ] Draft the season's scene sequence and propose episode/mission boundaries.
- [ ] Draft and review scene action and dialogue with distinct character voices.
- [ ] Prepare a campaign story brief that preserves the same major events and outcomes.
- [ ] Check character arcs, setups/payoffs, logistics, ship continuity, and the ending.
- [ ] Resolve story-critical open choices; keep unnecessary detail explicitly open.
- [ ] Obtain approval of the complete season story and record decisions in the
  maintained production outline without creating a separate novel.

## Completed visual groundwork

- [x] Store the opening PoC source and generated artifacts under this task.
- [x] Preserve the user's approved visual baseline as task evidence.
- [x] Expand the opening dialogue and review its lettering and reading order.
- [x] Add Baikal and Kaveri cards without inventing a moon or calendar year.
- [x] Verify regeneration, local preview, source links, and publication isolation.
- [x] Obtain feedback on the revised dialogue and title-card treatment.
- [x] Create a three-shot clean-line trial without replacing the earlier pages.
- [x] Use shared ship/portrait sources, palette constants, and color-only schemes.
- [x] Add explicit Kaveri/Ebro design proposals and Elena's portrait to lore.
- [x] Obtain feedback on the clean-line trial and shared ship forms.
- [x] Review restored frontal faces and revised industrial plating in the same shots.
  The user accepted this pass as the working visual direction.
- [x] Commit the reviewed library, lore, shared story, drafts, and evidence.
- [x] Apply the accepted style to the four pages; preserve the prior version.
- [x] Check unchanged dialogue/cards, regeneration, rendered pages, and isolation.
- [x] Obtain feedback on the restyled four-page staging.
- [x] Put Baikal's unchanged card on the first exterior picture and review it.
- [x] Add reusable Rina/Jonah expressions and obtain approval of the page-1 trial.

## Intake

This task was requested after review of the four-page PoC. The visual work and
shared outline already existed; this task collects their continuing development
rather than claiming they were created during task intake. The initial PoC was
verified before intake, but each changed version needs its own checks.

Intake revision: `e3291f373a65a6da81786e749f8c56193956abfa`.
