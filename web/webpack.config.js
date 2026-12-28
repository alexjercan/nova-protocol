const fs = require("fs");
const path = require("path");
const HtmlWebpackPlugin = require("html-webpack-plugin");
const HtmlPartialsPlugin = require("./webpack-partials");
const CopyPlugin = require("copy-webpack-plugin");
const {
    comicIndexPage,
    comicSeasonPage,
    comicReaderPage,
    comicRoutes,
} = require("./comic-build");
const getPort = require("get-port");

// PUBLIC_PATH should be "/" for local dev (default) or "/nova-protocol/" for the
// GitHub project-pages deploy, so asset URLs and inter-page links resolve under
// the subpath. The Bevy game is published as a sibling of these pages at
// `<PUBLIC_PATH>play/` (built separately by Trunk); the "Play" links point there.
const publicPath = process.env.PUBLIC_PATH || "/";
const { storyBuild } = require("./story-build");

// One HtmlWebpackPlugin per page. `filename` with a trailing `index.html` gives
// clean directory URLs (/news/, /wiki/, ...). `basePath` is read by the
// template (for direct <%= htmlWebpackPlugin.options.basePath %> interpolation)
// and by HtmlPartialsPlugin (for the shared header/footer links).
const page = (chunk, template, filename, options = {}) =>
    new HtmlWebpackPlugin({
        template,
        filename,
        chunks: [chunk],
        basePath: publicPath,
        ...options,
    });

// Every wiki, creator, and lore page comes from src/docs-manifest.js -
// the ONE list that also drives the browser chrome (sidebar, search, tags,
// see-also in src/docs.ts) and the wiki index rows. Adding a page = its markdown file
// plus one manifest entry; the generated page, crumb, TOC, meta description
// and dev-server rewrite all derive from that entry, so the page list and the
// chrome can no longer drift apart.
//
// The manifest is validated here at config time so a broken entry fails the
// build loudly instead of silently dropping a page from the sidebar.
const validateSection = (section) => {
    const slugs = new Set(section.pages.map((p) => p.slug));
    for (const p of section.pages) {
        const where = `${section.root}/${p.slug}`;
        // docs.ts reads all of these on every page of the section, so one gap
        // breaks the whole sidebar.
        for (const field of ["title", "summary", "tags", "related", "headings"])
            if (p[field] === undefined)
                throw new Error(`docs-manifest: ${where} has no ${field}`);
        if (!section.categories.includes(p.category)) {
            throw new Error(
                `docs-manifest: ${where} has unknown category "${p.category}"`
            );
        }
        if (!section.landing && !p.parent && !p.tagline) {
            throw new Error(
                `docs-manifest: ${where} needs a tagline for its index row`
            );
        }
        if (p.parent && !slugs.has(p.parent)) {
            throw new Error(
                `docs-manifest: ${where} has unknown parent "${p.parent}"`
            );
        }
        for (const to of Object.keys(p.moved ?? {})) {
            if (!slugs.has(to)) {
                throw new Error(
                    `docs-manifest: ${where} moves anchors to unknown slug "${to}"`
                );
            }
        }
        for (const r of p.related) {
            if (!slugs.has(r)) {
                throw new Error(
                    `docs-manifest: ${where} relates to unknown slug "${r}"`
                );
            }
        }
    }
};
const sectionDocPages = (section) => {
    const { docPage } = require("./markdown");
    validateSection(section);
    const bySlug = new Map(section.pages.map((p) => [p.slug, p]));
    const guides = section.pages.filter((p) => p.guide);
    const pages = section.pages
        .filter((p) => !p.comingSoon)
        .map((p) => {
            const parent = p.parent ? bySlug.get(p.parent) : undefined;
            return docPage({
                section,
                slug: p.slug,
                mdPath: `${section.mdDir}/${p.md}`,
                title: p.title,
                description: p.summary,
                crumbParent: parent && {
                    slug: parent.slug,
                    title: parent.title,
                },
                crumbCategory: section.crumbCategory ? p.category : undefined,
                toc: p.toc,
                guideNext: p.guide
                    ? (guides[guides.indexOf(p) + 1] ?? null)
                    : undefined,
                publicPath,
            });
        });
    if (section.landing) {
        pages.push(
            docPage({
                section,
                mdPath: `${section.mdDir}/${section.landing.md}`,
                title: section.landing.title,
                description: section.landing.description,
                landing: true,
                publicPath,
            })
        );
    }
    return pages;
};

// News: markdown under `src/news/<version>.md`, rendered at build time (see
// markdown.js newsPostPage/newsPostShell) into the standalone news article shell
// and served at `/news/<version>/`. News merges the old devlog and release-notes
// sections: ONE post per FEATURE release, newest first. Patch releases are NOT
// given their own post - they fold into their parent feature post's "Point
// releases" section (the terse root CHANGELOG.md keeps every version). Posts
// share the `news` chunk; the news INDEX (news.html) stays hand-authored HTML.
// To add a release: drop `src/news/<version>.md` and add an entry here (newest
// first). `slug` is the version and doubles as the URL segment; date/version
// fill the meta line; description is the head meta; the title comes from the H1.
//
// A post under review carries `draft: true` and no `date`; its meta line reads
// DRAFT. Like a draft comic (story-build.js), a draft post, its route and its
// card in news.html exist only while serving or in a complete-site build that
// opts in with `--env drafts`. A site-only build (`build:site`, the Pages
// deploy) refuses the opt-in, so a draft cannot publish by accident.
const NEWS_POSTS = [
    {
        slug: "0.19.0",
        version: "v0.19.0",
        date: "2026-12-22",
        description:
            "Nova Protocol v0.19.0: ore refined into plate on board, a research tree of your own, stations you buy or claim and run with slots and workers, encounters and repairs on long flights, and the .nova content language.",
    },
    {
        slug: "0.18.0",
        version: "v0.18.0",
        date: "2026-11-15",
        description:
            "Nova Protocol v0.18.0: stations that refine ore, second-tier sections, supply jobs, contraband and lawful stations, a contextual key row, gamepad docking, an audible docking clamp, and scenario job events and actions.",
    },
    {
        slug: "0.17.0",
        version: "v0.17.0",
        date: "2026-11-09",
        description:
            "Nova Protocol v0.17.0: traders that visit stations and post jobs, GOTO around obstacles, roll and MATCH, readable torpedoes, and a mod editor with a hub, asset tiles, block events, theme picker and packaging.",
    },
    {
        slug: "0.16.0",
        version: "v0.16.0",
        date: "2026-10-28",
        description:
            "Nova Protocol v0.16.0: start roles, stations, jobs, a market, civilization stances, a chart that remembers, and a world that saves itself.",
    },
    {
        slug: "0.15.0",
        version: "v0.15.0",
        date: "2026-10-06",
        description:
            "Nova Protocol v0.15.0: a seeded open world streamed around the ship, generated civilizations and their ships, a hold with ammunition, repair plates and credits, a mining beam and cargo intake, docked helm and trade, an RCS magazine, gravity on every body, and a themed TAB interface.",
    },
    {
        slug: "0.14.0",
        version: "v0.14.0",
        date: "2026-09-19",
        description:
            "Nova Protocol v0.14.0: Newtonian manual flight, hull-scale AI and combat, physical docking, the first chapter of Season 1, a 62-lesson training handbook, ship designs with typed section patches, mod-authored UI themes, adaptive cameras and HUD, and destruction that matches the size of the ship.",
    },
    {
        slug: "0.13.0",
        version: "v0.13.0",
        date: "2026-09-09",
        description:
            "Nova Protocol v0.13.0: a spinal railgun the ship has to aim, every section an authored machine - a PDC that stows, a bay with a muzzle iris - a block fleet the game generates from a grammar, planets by type and seed, asteroids by material, the first audio pass with positional sound, everything authored in meters, Basic Training as the new first hour, a command shell on the ship computer, cinematics and helm orders for scenarios, and an agent bench that seats a language model at the stick.",
    },
    {
        slug: "0.12.0",
        version: "v0.12.0",
        date: "2026-08-31",
        description:
            "Nova Protocol v0.12.0: the editor holds a whole mission - ships, range and script under one scene tree, every node opened by a reflected Inspector, handlers and expressions authored in the panel - and saves it as an ordinary mod. Every key and pad button rebinds from a real Settings panel and the change reaches the flight rig on the spot. Combat learns it happens in a vacuum: torpedoes are dropped inert and lit clear of the hull, a muzzle flash is a ball of burning gas measured in metres, and a detonation lights the hulls around it.",
    },
    {
        slug: "0.11.0",
        version: "v0.11.0",
        date: "2026-08-22",
        description:
            "Nova Protocol v0.11.0: ships wear damage and tear into drifting wrecks, Kinetic and Pierce rounds travel differently, point defence answers weaving torpedoes per mount, derived skins give hulls four authored identities, the editor becomes visual, and gun rounds leave the rigid-body simulation.",
    },
    {
        slug: "0.10.0",
        version: "v0.10.0",
        date: "2026-08-13",
        description:
            "Nova Protocol v0.10.0: Nova gains predicate-driven automation and proof-bearing reports, semantic Racer and cargo-ship parts with explicit structural mates, typed scenario queries and exact lifecycle events, authored lighting and mass-based gravity, reproducible screenshots, and a clearer workspace architecture.",
    },
    {
        slug: "0.9.0",
        version: "v0.9.0",
        date: "2026-08-01",
        description:
            "Nova Protocol v0.9.0: the cockpit becomes a real NOVA OS ship computer, with a CRT terminal drawer, command output, shell input, app takeover surfaces, scanlines, bloom, sound, power controls and a full phosphor HUD language. Combat reads faster with allegiance markers, neutralized ships, contextual chips and clearer lock decay; scenarios browse by campaign headers; the website adopts the same phosphor skin; assets preload with credited fonts, key glyphs and UI sounds; and nova_probe runs are now profile-sandboxed.",
    },
    {
        slug: "0.8.0",
        version: "v0.8.0",
        date: "2026-07-23",
        description:
            "Nova Protocol v0.8.0: the base campaign is finished and finds its voice - two new chapters (Lifeline's convoy defense and the Final Tally gravity-well finale) close the arc, and the whole mainline briefs you over the comms and breathes between beats. The Ledger story mod (now 1.12.0) grows a real stealth run, a forking finale, and a fifth reward chapter you fly a torpedo-armed gunship into; Gauntlet becomes a time-trial on the new HudReadout action; and the dev tooling grows the nova_probe run-harness that verifies an autopilot playthrough is still correct, a unified content lint with per-mod reports, and an ephemeral docs model.",
    },
    {
        slug: "0.7.0",
        version: "v0.7.0",
        date: "2026-07-18",
        description:
            "Nova Protocol v0.7.0: scenarios can declare victory or defeat with a real outcome frame, a second base-campaign chapter (Broadside) and a four-chapter campaign mod (The Ledger) on the portal, smarter fights (cover, auto-reload ammo, earned locks, multi-barrel turrets), RCS docking thrusters, a real Settings menu, and arbitrary joint-tree turrets plus self:// / dep:// asset schemes for modders.",
    },
    {
        slug: "0.6.0",
        version: "v0.6.0",
        date: "2026-07-16",
        description:
            "Nova Protocol v0.6.0: a static mod portal and an in-game Explore online tab install, update and uninstall mods over the wire on native and web, mod dependencies resolve end to end, a main-menu Scenarios picker, and particles return to the web build on WebGPU.",
    },
    {
        slug: "0.5.0",
        version: "v0.5.0",
        date: "2026-07-13",
        description:
            "Nova Protocol v0.5.0: deliberate CTRL-to-sweep radar locking with a live target viewfinder and kill cam, the Shakedown Run tutorial, typed damage against per-section resistances, a main menu and pause screen, and a landing site on the web (with the v0.5.1 and v0.5.2 point releases).",
    },
    {
        slug: "0.4.0",
        version: "v0.4.0",
        date: "2026-07-10",
        description:
            "Nova Protocol v0.4.0: proportionally-navigated guided torpedoes, a full targeting arc with per-section fine-lock, turret auto-aim with true intercept lead, a faction model, an AI combat wave with a behavior state machine, a center-of-mass flight-assist overhaul, and the first audio and combat juice (with the v0.4.1 point release).",
    },
    {
        slug: "0.3.0",
        version: "v0.3.0",
        date: "2025-11-29",
        description:
            "Nova Protocol v0.3.0: OnEnter/OnExit zone events for richer scenarios, the torpedo bay section with area-of-effect blast damage, a per-section health system, and sharper directional and thruster shaders (with the v0.3.1 Bevy 0.19 point release).",
    },
    {
        slug: "0.2.0",
        version: "v0.2.0",
        date: "2025-11-08",
        description:
            "Nova Protocol v0.2.0: a data-driven game-events and queue system, the first scenario and modding capabilities, and procedurally generated asteroids with dynamic destruction (with a video devlog and the v0.2.1 point release).",
    },
    {
        slug: "0.1.0",
        version: "v0.1.0",
        date: "2025-10-21",
        description:
            "Nova Protocol v0.1.0, the first release: thruster-driven modular ships, PD-controlled mouse steering, turrets that shoot, and a health system that shatters sections into chunks. Includes the very first video devlog.",
    },
];
for (const p of NEWS_POSTS) {
    if (p.draft === true ? p.date !== undefined : !p.date)
        throw new Error(
            `NEWS_POSTS: ${p.slug} needs a date or \`draft: true\`, not both`
        );
}
/** The posts a build emits: drafts only when `drafts` is on. */
const newsPosts = (drafts) => NEWS_POSTS.filter((p) => drafts || !p.draft);
/**
 * The asset globs of every draft post a build leaves out, by the frozen news
 * names: its stills and loops (`news-<slug digits>-*`) and its card thumbnail.
 * A build without drafts copies none of a draft's media.
 */
const draftMedia = (drafts) =>
    NEWS_POSTS.filter((p) => p.draft && !drafts).flatMap((p) => [
        `**/news-${p.slug.replace(/\./g, "")}-*`,
        `**/thumb-news-${p.slug}.png`,
    ]);
/**
 * The loop manifest without the rows and group note of every draft post a
 * build leaves out, so a build without drafts does not name a draft's media.
 */
const loopManifest = (drafts) => (content) => {
    const prefixes = NEWS_POSTS.filter((p) => p.draft && !drafts).map(
        (p) => `news-${p.slug.replace(/\./g, "")}-`
    );
    return content
        .toString()
        .split("\n")
        .filter(
            (line) =>
                !prefixes.some(
                    (prefix) =>
                        line.startsWith(prefix) ||
                        line.startsWith(`# ${prefix.slice(0, -1)} group`)
                )
        )
        .join("\n");
};
const newsPage = (p) =>
    require("./markdown").newsPostPage({
        ...p,
        mdPath: `src/news/${p.slug}.md`,
        publicPath,
    });

// Retired entry pages and merged news URLs emit a tiny meta-refresh + canonical
// page (no chunks, no header/footer) so old links and bookmarks keep resolving.
// The script runs first and carries the #anchor over; the refresh is for readers
// without JavaScript.
// News patch versions fold into their parent feature post.
const redirectHtml = (to) =>
    `<!doctype html>
<html lang="en">
    <head>
        <meta charset="UTF-8" />
        <script>
            location.replace("${to}" + location.hash);
        </script>
        <meta http-equiv="refresh" content="0; url=${to}" />
        <link rel="canonical" href="${to}" />
        <title>Moved</title>
    </head>
    <body>
        <p>This page moved to <a href="${to}">${to}</a>.</p>
    </body>
</html>`;
const REDIRECTS = [
    ["wiki/getting-started", "wiki/how-to-play/start-here"],
    ["wiki/crafting", "wiki/items"],
    ["lore/setting", "lore"],
    ["lore/contents", "lore"],
    ["lore/places/junction", "lore/places/aquila"],
    ["lore/places/clearwell", "lore/places/baikal"],
    ["blog", "news"],
    ["changelog", "news"],
    ["blog/devlog-1-modular-ships-and-first-combat", "news/0.1.0"],
    ["blog/devlog-2-objectives-enemy-ai-and-asteroids", "news/0.2.0"],
    ["blog/devlog-3-zones-torpedoes-and-blast-damage", "news/0.3.0"],
    ["blog/devlog-4-guided-torpedoes-targeting-and-enemy-ai", "news/0.4.0"],
    ["blog/devlog-5-radar-locking-shakedown-and-the-web", "news/0.5.0"],
    ["changelog/0.1.0", "news/0.1.0"],
    ["changelog/0.2.0", "news/0.2.0"],
    ["changelog/0.2.1", "news/0.2.0"],
    ["changelog/0.3.0", "news/0.3.0"],
    ["changelog/0.3.1", "news/0.3.0"],
    ["changelog/0.4.0", "news/0.4.0"],
    ["changelog/0.4.1", "news/0.4.0"],
    ["changelog/0.5.0", "news/0.5.0"],
    ["changelog/0.5.1", "news/0.5.0"],
    ["changelog/0.5.2", "news/0.5.0"],
    ["changelog/0.6.0", "news/0.6.0"],
    // v0.13.0 shipped these three as authored content. v0.14.0 moved impact
    // audio and WFC input into the engine and folded a narrative channel into
    // the cue's own accent, so the pages are gone rather than renamed; each
    // lands on the page that now covers what it used to.
    ["create/impacts", "create/mod-files"],
    ["create/channels", "create/actions"],
    ["create/grammars", "create/mod-files"],
];
const redirectPage = ([from, to]) =>
    new HtmlWebpackPlugin({
        filename: `${from}/index.html`,
        chunks: [],
        inject: false,
        templateContent: redirectHtml(publicPath + to + "/"),
    });

// Dev-server port. `scripts/serve-web.sh` allocates all three preview ports up
// front (site, game, portal) and passes them down as NOVA_UI_PORT/GAME_DEV_URL/
// MODS_DEV_URL, because the proxies below have to know where the other two
// servers landed. A bare `npm run serve` gets no such env, so it picks its own
// free port in 7000-7999 - several worktrees can then serve at once without
// fighting over a fixed port. There is no hardcoded fallback on purpose: a busy
// fallback port fails later and more confusingly than failing here.
const resolveUiPort = async () => {
    const preset = process.env.NOVA_UI_PORT;
    if (preset) {
        const port = Number(preset);
        if (!Number.isInteger(port) || port < 1 || port > 65535) {
            throw new Error(`NOVA_UI_PORT is not a valid port: ${preset}`);
        }
        return port;
    }
    return getPort.default({ port: getPort.portNumbers(7000, 7999) });
};

module.exports = async (env, argv) => {
    const target = env?.target ?? "all";
    if (!["all", "story", "site"].includes(target))
        throw new Error(`Unknown website build target: ${target}`);
    const DOC_SECTIONS =
        target === "story" ? [] : require("./src/docs-manifest").DOC_SECTIONS;
    const serving = env?.WEBPACK_SERVE === true;
    if (serving && target !== "all")
        throw new Error("Use normal serving to review the complete website");
    const uiPort = serving ? await resolveUiPort() : undefined;
    if (env?.drafts && target !== "all")
        throw new Error(
            "Draft news builds only with the complete website, never a site-only or comic-only build"
        );
    const newsDrafts =
        (serving && argv.mode !== "production") || env?.drafts === true;
    const NEWS = newsPosts(newsDrafts);
    const story =
        target === "site"
            ? null
            : storyBuild({
                  serving,
                  mode: argv.mode,
                  outputPath: argv.outputPath,
              });
    const COMICS = story ? story.comics() : [];
    const catalog = () => {
        const current = story ? story.comics() : [];
        if (
            JSON.stringify(comicRoutes(current).sort()) !==
            JSON.stringify(comicRoutes(COMICS).sort())
        ) {
            // serve.js passes `restart`; a plain `webpack serve` has none.
            env?.restart?.();
            throw new Error(
                "Story episode or collection routes changed; the dev server must start again"
            );
        }
        return current;
    };
    const storyPages = (
        story
            ? [
                  (all) => comicIndexPage(all, publicPath),
                  ...COMICS.flatMap((comic) => [
                      (all) =>
                          comicSeasonPage(
                              all.find((c) => c.path === comic.path),
                              publicPath
                          ),
                      ...comic.episodes.map((episode) => (all) => {
                          const current = all.find(
                              (c) => c.path === comic.path
                          );
                          return comicReaderPage(
                              current,
                              current.episodes.find((e) => e.id === episode.id),
                              publicPath,
                              all
                          );
                      }),
                  ]),
              ]
            : []
    ).map(
        (render) =>
            new HtmlWebpackPlugin({
                ...render(COMICS).userOptions,
                cache: false,
                templateContent: () =>
                    render(catalog()).userOptions.templateContent,
            })
    );

    const markdownPages =
        target === "story"
            ? []
            : [...DOC_SECTIONS.flatMap(sectionDocPages), ...NEWS.map(newsPage)];
    // While serving, src/assets comes from disk (devServer.static), so a new or
    // changed picture shows at once. A server without drafts copies the assets
    // like a build does, because it must leave out the media of a draft.
    const liveAssets = serving && newsDrafts;

    return {
        entry: {
            ...(target === "story"
                ? {}
                : {
                      index: "./src/index.ts",
                      docs: "./src/docs.ts",
                      news: "./src/news.ts",
                      support: "./src/style.css",
                  }),
            ...(story
                ? {
                      story: {
                          import: "./src/story.ts",
                          filename: "story/reader.js",
                      },
                  }
                : {}),
        },
        output: {
            path: serving
                ? story.site
                : path.resolve(
                      __dirname,
                      target === "story" ? "dist-story" : "dist"
                  ),
            filename: "[name].js",
            assetModuleFilename:
                target === "story"
                    ? "story/assets/[name][ext]"
                    : "assets/[name][ext]",
            clean: true,
            publicPath: publicPath,
        },
        plugins: [
            ...(story
                ? [
                      story.plugin,
                      ...storyPages,
                      new CopyPlugin({
                          patterns: [
                              {
                                  from: "src/favicon.svg",
                                  to: "story/favicon.svg",
                              },
                          ],
                      }),
                  ]
                : []),
            ...(target === "story"
                ? [
                      // The header logo. This build deploys on its own.
                      new CopyPlugin({
                          patterns: [
                              {
                                  from: "src/assets/landing/logo.webp",
                                  to: "story/assets/landing/logo.webp",
                              },
                          ],
                      }),
                  ]
                : [
                      page("index", "src/index.html", "index.html"),
                      page("support", "src/support.html", "support/index.html"),
                      page("docs", "src/wiki.html", "wiki/index.html", {
                          docBody: require("./markdown").indexRows(
                              DOC_SECTIONS.find((s) => s.root === "wiki"),
                              publicPath
                          ),
                      }),
                      page("news", "src/news.html", "news/index.html", {
                          newsDrafts,
                      }),
                      ...markdownPages,
                      ...REDIRECTS.map(redirectPage),
                      new CopyPlugin({
                          patterns: [
                              ...(liveAssets
                                  ? []
                                  : [
                                        {
                                            from: "src/assets",
                                            to: "assets",
                                            globOptions: {
                                                ignore: [
                                                    ...draftMedia(newsDrafts),
                                                    "**/loops/manifest.txt",
                                                ],
                                            },
                                        },
                                        {
                                            from: "src/assets/loops/manifest.txt",
                                            to: "assets/loops/manifest.txt",
                                            transform: loopManifest(newsDrafts),
                                            // The comic deployment test builds a
                                            // tree that carries no loops, like
                                            // the glob above.
                                            noErrorOnMissing: true,
                                        },
                                    ]),
                              { from: "src/favicon.svg", to: "favicon.svg" },
                              // The speaker of the guide's message box widget
                              // (src/guide.ts), straight from the game.
                              {
                                  from: "../assets/base/portraits/range-control.png",
                                  to: "assets/portraits/range-control.png",
                              },
                              // Easter egg: the self-contained UI-rework PoCs live in
                              // `web/design/` (their source of truth). Copy them verbatim into
                              // the build at secret, unlinked routes rather than committing a
                              // second copy under `src/`. The 5x brand-click (src/site.ts) opens
                              // `/nova-menu/`; New Game -> `/nova-hud/`; the HUD's NOVA OS button
                              // -> `/nova-os/`. The menu + CRT PoCs have no relative asset refs
                              // and render as-is under any publicPath; the HUD PoC references the
                              // input-prompt key glyphs, which live in the game asset tree
                              // (`assets/input-prompts/`), so that folder is copied alongside.
                              {
                                  from: "design/nova_ui_rework_poc.html",
                                  to: "nova-menu/index.html",
                              },
                              {
                                  from: "design/hud_rework_poc.html",
                                  to: "nova-hud/index.html",
                              },
                              {
                                  from: "../assets/input-prompts",
                                  to: "nova-hud/assets/input-prompts",
                              },
                              {
                                  from: "design/nova_os_terminal_poc.html",
                                  to: "nova-os/index.html",
                              },
                          ],
                      }),
                  ]),
            new HtmlPartialsPlugin({
                basePath: publicPath,
                assetPath:
                    publicPath +
                    (target === "story" ? "story/assets/" : "assets/"),
                sources: [
                    // The HtmlWebpackPlugin templates: webpack watches them, but
                    // an edit alone does not change the compilation hash.
                    ...(target === "story"
                        ? []
                        : ["index", "support", "wiki", "news"].map((name) =>
                              path.join(__dirname, "src", `${name}.html`)
                          )),
                    ...markdownPages.map((p) => p.userOptions.source),
                ],
                revision: serving ? Date.now() : "",
            }),
        ],
        resolve: {
            extensions: [".ts", ".tsx", ".js"],
        },
        module: {
            rules: [
                {
                    test: /\.tsx?$/,
                    use: {
                        loader: "ts-loader",
                        options: {
                            onlyCompileBundledFiles: target === "story",
                        },
                    },
                    exclude: /node_modules/,
                },
                {
                    test: /\.css$/i,
                    use: ["style-loader", "css-loader", "postcss-loader"],
                },
            ],
        },
        mode: "development",
        devServer: {
            host: "127.0.0.1",
            // No hot module replacement: a hot client asks only for changed
            // modules and does not reload for a page whose HTML changed, and
            // most edits here are HTML and Markdown.
            hot: false,
            liveReload: true,
            headers: { "Cache-Control": "no-store" },
            // The developer book is a sibling build (mdbook, repo-root book/)
            // served under /dev/ like the deploy. Static entries resolve before
            // historyApiFallback, so book files never fall through to the SPA
            // fallback. Guarded: a bare `npm run serve` without a book build
            // still starts; `scripts/serve-web.sh` builds and watches it.
            static: [
                ...(serving ? [] : [path.join(__dirname, "dist")]),
                ...(liveAssets
                    ? [
                          {
                              directory: path.join(__dirname, "src/assets"),
                              publicPath: "/assets",
                              watch: true,
                          },
                      ]
                    : []),
                ...(fs.existsSync(path.join(__dirname, "..", "book"))
                    ? [
                          {
                              directory: path.join(__dirname, "..", "book"),
                              publicPath: "/dev",
                          },
                      ]
                    : []),
            ],
            port: uiPort,
            // Two proxies reproduce the published sibling layout (site at /,
            // game at /play/, portal at /mods/) on this one origin. Both are
            // registered before historyApiFallback, so neither path can fall
            // through to the SPA fallback and answer with landing-page HTML.
            //
            // /play -> a running `trunk serve` (the Bevy WASM game). Without it
            // the Play button lands on the landing page again. The game uses
            // relative asset URLs, so stripping the /play prefix is all it
            // needs; `ws: true` carries Trunk's autoreload socket.
            //
            // /mods -> a running `scripts/serve-mods.sh` (the generated static
            // portal). The wasm build derives its portal base from
            // window.location - at /play/ it steps out and fetches <origin>/mods
            // - so the Explore tab hits THIS server, not trunk's. Serving it
            // here keeps it same-origin, with no `?portal=` override and no CORS.
            //
            // `scripts/serve-web.sh` sets both targets. The defaults only cover
            // a hand-started stack: trunk's own [serve] port, and a portal
            // pinned with `NOVA_MODS_PORT=9000 scripts/serve-mods.sh`.
            proxy: [
                {
                    context: ["/play"],
                    target: process.env.GAME_DEV_URL || "http://localhost:8080",
                    pathRewrite: { "^/play": "" },
                    changeOrigin: true,
                    ws: true,
                },
                {
                    context: ["/mods"],
                    target: process.env.MODS_DEV_URL || "http://localhost:9000",
                    changeOrigin: true,
                },
            ],
            historyApiFallback: {
                rewrites: [
                    { from: /^\/support\/?$/, to: "/support/index.html" },
                    // Easter-egg routes: resolve /nova-menu, /nova-hud and /nova-os
                    // (with or without a trailing slash) to the copied PoCs during
                    // `webpack serve`. Order before the broader rewrites below.
                    { from: /^\/nova-menu/, to: "/nova-menu/index.html" },
                    { from: /^\/nova-hud/, to: "/nova-hud/index.html" },
                    { from: /^\/nova-os/, to: "/nova-os/index.html" },
                    // Retired pages: before the doc sections, whose root
                    // fallback would answer a retired wiki URL with the index.
                    ...REDIRECTS.map(([from]) => ({
                        from: new RegExp(
                            "^/" + from.replace(/[.]/g, "\\$&") + "/?$"
                        ),
                        to: "/" + from + "/index.html",
                    })),
                    // Doc pages, deepest slugs first so the more specific path
                    // wins (/wiki/sections/hull before /wiki/sections), then the
                    // section root as the fallback.
                    ...DOC_SECTIONS.flatMap((section) => [
                        ...section.pages
                            .filter((p) => !p.comingSoon)
                            .map(({ slug }) => ({
                                from: new RegExp(
                                    `^/${section.root}/${slug}(?:/|$)`
                                ),
                                to: `/${section.root}/` + slug + "/index.html",
                                depth: slug.split("/").length,
                            }))
                            .sort((a, b) => b.depth - a.depth)
                            .map(({ from, to }) => ({ from, to })),
                        {
                            from: new RegExp(`^/${section.root}`),
                            to: `/${section.root}/index.html`,
                        },
                    ]),
                    ...NEWS.map(({ slug }) => ({
                        from: new RegExp("^/news/" + slug),
                        to: "/news/" + slug + "/index.html",
                    })),
                    { from: /^\/news/, to: "/news/index.html" },
                    ...comicRoutes(COMICS).map((route) => ({
                        from: new RegExp(`^/${route}(?:/|$)`),
                        to: `/${route}/index.html`,
                    })),
                    { from: /^\/story/, to: "/story/index.html" },
                    // Any other sub-path of a retired section goes to its stub.
                    { from: /^\/blog/, to: "/blog/index.html" },
                    { from: /^\/changelog/, to: "/changelog/index.html" },
                ],
            },
        },
        watchOptions: {
            ignored: ["**/node_modules/**", "**/dist/**"],
        },
    };
};
module.exports.NEWS_POSTS = NEWS_POSTS;
