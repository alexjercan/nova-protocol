// A draft news post must never publish by accident: the site-only build the
// Pages deploy runs emits no draft post, route or card, and refuses the
// `--env drafts` opt-in. The fixture plants a canary draft beside the real
// ones, so the check holds while no real draft exists.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { execFileSync } = require("node:child_process");
const web = path.resolve(__dirname, "..");
const temporary = fs.mkdtempSync(path.join(os.tmpdir(), "news-drafts-"));
const fixture = path.join(temporary, "web");
const CANARY = "NEWS_DRAFT_CANARY";
const walk = (directory) =>
    fs
        .readdirSync(directory, { withFileTypes: true })
        .flatMap((p) =>
            p.isDirectory()
                ? walk(path.join(directory, p.name))
                : [path.join(directory, p.name)]
        );
/** Replace the one `from` in the fixture file `name`, or fail. */
const plant = (name, from, to) => {
    const file = path.join(fixture, name);
    const text = fs.readFileSync(file, "utf8");
    assert.equal(text.split(from).length, 2, `${name}: one ${from}`);
    fs.writeFileSync(
        file,
        text.replace(from, () => to)
    );
};
const siteBuild = (...extra) =>
    execFileSync(
        process.execPath,
        [
            path.join(web, "node_modules/webpack-cli/bin/cli.js"),
            "--config",
            "webpack.config.js",
            "--env",
            "target=site",
            "--mode",
            "production",
            ...extra,
        ],
        { cwd: fixture, stdio: "pipe", encoding: "utf8", maxBuffer: 8e6 }
    );
try {
    fs.cpSync(web, fixture, {
        recursive: true,
        filter: (source) => {
            const relative = path.relative(web, source).split(path.sep);
            if (
                [
                    "node_modules",
                    "dist",
                    "dist-story",
                    ".cache",
                    ".test-out",
                    "tests",
                ].includes(relative[0])
            )
                return false;
            // Keep src/assets slim: only what style.css resolves through
            // webpack has to exist for the build under test.
            if (
                relative[0] === "src" &&
                relative[1] === "assets" &&
                relative.length > 2
            )
                return (
                    relative[2] === "promptfont.woff2" ||
                    relative[2] === "platforms"
                );
            return true;
        },
    });
    fs.symlinkSync(
        path.join(web, "node_modules"),
        path.join(fixture, "node_modules"),
        "dir"
    );
    fs.mkdirSync(path.join(temporary, "assets/input-prompts"), {
        recursive: true,
    });
    fs.writeFileSync(
        path.join(temporary, "assets/input-prompts/fixture.svg"),
        '<svg xmlns="http://www.w3.org/2000/svg"/>'
    );
    fs.mkdirSync(path.join(temporary, "assets/base/portraits"), {
        recursive: true,
    });
    fs.writeFileSync(
        path.join(temporary, "assets/base/portraits/range-control.png"),
        "fixture"
    );
    // The canary's media, by the frozen news names, beside a shipped name.
    const media = ["news-999-lead.png", "thumb-news-9.9.9.png"];
    fs.mkdirSync(path.join(fixture, "src/assets/loops"), { recursive: true });
    for (const name of [...media, "news-0180-kept.png"])
        fs.writeFileSync(path.join(fixture, "src/assets", name), CANARY);
    fs.writeFileSync(
        path.join(fixture, "src/assets/loops/news-999-loop.webm"),
        CANARY
    );
    fs.writeFileSync(
        path.join(fixture, "src/news/9.9.9.md"),
        `# ${CANARY}\n\n${CANARY}\n`
    );
    plant(
        "webpack.config.js",
        "const NEWS_POSTS = [",
        `const NEWS_POSTS = [{ slug: "9.9.9", version: "v9.9.9", draft: true, description: "${CANARY}" },`
    );
    plant(
        "src/news.html",
        '<ul class="post-grid">',
        `<ul class="post-grid">
        <% if (htmlWebpackPlugin.options.newsDrafts) { %>
        <li><a href="<%= htmlWebpackPlugin.options.basePath %>news/9.9.9/">${CANARY}</a></li>
        <% } %>`
    );
    const config = require(path.join(fixture, "webpack.config.js"));
    const drafts = config.NEWS_POSTS.filter((p) => p.draft).map((p) => p.slug);
    assert.ok(drafts.includes("9.9.9"), "the canary is a draft");

    siteBuild();
    const site = path.join(fixture, "dist");
    const index = fs.readFileSync(path.join(site, "news/index.html"), "utf8");
    assert.ok(index.includes("post-card"), "the news index has its cards");
    for (const slug of drafts) {
        assert.ok(!fs.existsSync(path.join(site, "news", slug)), slug);
        assert.ok(!index.includes(`news/${slug}/`), `${slug} card`);
    }
    for (const file of walk(site).filter((p) => /\.(html|js)$/.test(p)))
        assert.ok(!fs.readFileSync(file, "utf8").includes(CANARY), file);
    for (const name of [...media, "loops/news-999-loop.webm"])
        assert.ok(!fs.existsSync(path.join(site, "assets", name)), name);
    assert.ok(
        fs.existsSync(path.join(site, "assets/news-0180-kept.png")),
        "a published post's media still ships"
    );

    assert.throws(
        () => siteBuild("--env", "drafts"),
        (error) => /Draft news builds only/.test(error.stderr + error.stdout)
    );
    void assert.rejects(
        config({ target: "site", drafts: true }, { mode: "production" }),
        /Draft news builds only/
    );
    console.log(
        "Site-only builds emit no draft news post, route, card or media, and refuse --env drafts."
    );
} finally {
    fs.rmSync(temporary, { recursive: true, force: true });
}
