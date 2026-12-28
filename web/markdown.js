const fs = require("fs");
const path = require("path");
const HtmlWebpackPlugin = require("html-webpack-plugin");

// markdown-it and its plugins ship dual CJS/ESM; require() may hand back either
// the value or a { default } wrapper, so normalise.
const MarkdownIt = interop(require("markdown-it"));
const anchor = interop(require("markdown-it-anchor"));
const hljs = interop(require("highlight.js"));

function interop(m) {
    return m && m.__esModule && m.default ? m.default : m;
}

function escapeHtml(s) {
    return String(s)
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;");
}

// Semantic highlighter for ```ron fences. highlight.js has no RON grammar, so
// every RON snippet used to render as plain escaped text; this small tokenizer
// understands just enough of the real lexical shape to color it like an IDE
// would. Classes (styled in src/style.css):
// - ron-type:    PascalCase tagged type/variant names (Campaign, Some, None)
// - ron-key:     field keys - an ident directly followed by ":"
// - ron-string:  double-quoted strings, escapes included
// - ron-literal: numbers, true, false
// - ron-comment: // line and /* block */ comments
// - ron-punct:   structural punctuation, dimmed
// Everything is HTML-escaped; concatenating the span texts always reproduces
// the escaped source exactly (the tokenizer never drops or reorders input).
function highlightRon(code) {
    const span = (cls, text) =>
        `<span class="${cls}">${escapeHtml(text)}</span>`;
    const isIdentStart = (c) => /[A-Za-z_]/.test(c);
    const isIdent = (c) => /[A-Za-z0-9_]/.test(c);
    const n = code.length;
    let out = "";
    let i = 0;
    while (i < n) {
        const c = code[i];
        if (c === "/" && code[i + 1] === "/") {
            let j = code.indexOf("\n", i);
            if (j === -1) j = n;
            out += span("ron-comment", code.slice(i, j));
            i = j;
        } else if (c === "/" && code[i + 1] === "*") {
            let j = code.indexOf("*/", i + 2);
            j = j === -1 ? n : j + 2;
            out += span("ron-comment", code.slice(i, j));
            i = j;
        } else if (c === '"') {
            let j = i + 1;
            while (j < n && code[j] !== '"') {
                if (code[j] === "\\") j++;
                j++;
            }
            j = Math.min(j + 1, n);
            out += span("ron-string", code.slice(i, j));
            i = j;
        } else if (
            /\d/.test(c) ||
            (c === "-" && /[\d.]/.test(code[i + 1] || "")) ||
            (c === "." && /\d/.test(code[i + 1] || ""))
        ) {
            const m =
                /^-?(?:0x[0-9a-fA-F_]+|0b[01_]+|\d[\d_]*(?:\.\d*)?(?:[eE][+-]?\d+)?|\.\d+(?:[eE][+-]?\d+)?)/.exec(
                    code.slice(i)
                );
            out += span("ron-literal", m[0]);
            i += m[0].length;
        } else if (isIdentStart(c)) {
            let j = i + 1;
            while (j < n && isIdent(code[j])) j++;
            const word = code.slice(i, j);
            let k = j;
            while (k < n && (code[k] === " " || code[k] === "\t")) k++;
            let cls = null;
            if (code[k] === ":") cls = "ron-key";
            else if (word === "true" || word === "false") cls = "ron-literal";
            else if (/^[A-Z]/.test(word)) cls = "ron-type";
            out += cls ? span(cls, word) : escapeHtml(word);
            i = j;
        } else if (/[(){}[\]:,]/.test(c)) {
            let j = i + 1;
            while (j < n && /[(){}[\]:,]/.test(code[j])) j++;
            out += span("ron-punct", code.slice(i, j));
            i = j;
        } else {
            out += escapeHtml(c);
            i += 1;
        }
    }
    return out;
}

// Build-time markdown -> HTML for the registered doc sections.
// Rendering happens here in Node (the webpack config calls docPage at
// configure time), so there is no runtime markdown cost and a no-JS / SEO
// reader still gets the full article - the same "content in HTML, chrome via
// JS" split the hand-authored pages use.
//
// - A fenced ```mermaid block becomes a <pre class="mermaid"> holding the escaped
//   diagram source; docs.ts renders it client-side (mermaid needs the DOM). A
//   ```ron fence goes through highlightRon above (highlight.js has no RON). Every
//   other fence is highlighted with highlight.js into <pre><code class="hljs ...">.
// - markdown-it-anchor gives every h2/h3 a slug id, so headings deep-link and the
//   manifest's `headings` search terms line up with real anchors.
// - html: true passes raw inline HTML through untouched - the escape hatch for a
//   custom widget or embed inside a doc.
const md = new MarkdownIt({
    html: true,
    linkify: true,
    typographer: false,
    highlight(code, lang) {
        if (lang === "mermaid") {
            return `<pre class="mermaid">${md.utils.escapeHtml(code)}</pre>`;
        }
        if (lang === "ron") {
            return `<pre><code class="hljs language-ron">${highlightRon(code)}</code></pre>`;
        }
        const language = lang && hljs.getLanguage(lang) ? lang : null;
        const body = language
            ? hljs.highlight(code, { language, ignoreIllegals: true }).value
            : md.utils.escapeHtml(code);
        const cls = language ? ` language-${language}` : "";
        // Returning a string that starts with "<pre" tells markdown-it's fence
        // renderer to emit it verbatim (no extra <pre><code> wrapping).
        return `<pre><code class="hljs${cls}">${body}</code></pre>`;
    },
});

// Wrap every markdown table in a horizontal scroll box, so a table wider than
// a narrow viewport scrolls inside its box instead of widening the document.
// Raw HTML <table> blocks bypass these rules and stay unwrapped.
md.renderer.rules.table_open = (tokens, idx, options, env, self) =>
    `<div class="table-scroll">\n${self.renderToken(tokens, idx, options)}`;
md.renderer.rules.table_close = (tokens, idx, options, env, self) =>
    `${self.renderToken(tokens, idx, options)}</div>\n`;

// A heading may carry a short name for the sidebar: `## What can I press?
// {nav="The keys"}`. The marker leaves the text and becomes a data attribute,
// which docs.ts reads for the topics of an open guide page.
md.core.ruler.before("inline", "heading_nav", (state) => {
    state.tokens.forEach((open, i) => {
        if (open.type !== "heading_open") return;
        const inline = state.tokens[i + 1];
        const marker = /\s*\{nav="([^"]+)"\}\s*$/.exec(inline.content);
        if (!marker) return;
        inline.content = inline.content.slice(0, marker.index);
        open.attrSet("data-nav", marker[1]);
    });
});

// Every body cell names its column, because the wiki turns a table into stacked
// rows on a phone, where no header row is left (`data-label` in style.css). The
// inner span keeps a cell with mixed content in one grid column there.
md.core.ruler.push("cell_labels", (state) => {
    let labels = [];
    let column = 0;
    state.tokens.forEach((t, i) => {
        if (t.type === "table_open") labels = [];
        else if (t.type === "tr_open") column = 0;
        else if (t.type === "th_open")
            labels.push(plainText(state.tokens[i + 1]));
        else if (t.type === "td_open")
            t.attrSet("data-label", labels[column++] ?? "");
    });
});
md.renderer.rules.td_open = (tokens, idx, options, env, self) =>
    `${self.renderToken(tokens, idx, options)}<span class="cell">`;
md.renderer.rules.td_close = (tokens, idx, options, env, self) =>
    `</span>${self.renderToken(tokens, idx, options)}`;

// The words of an inline token, without its markup.
function plainText(inline) {
    return (inline.children ?? [])
        .filter((t) => t.type === "text" || t.type === "code_inline")
        .map((t) => t.content)
        .join("");
}

md.use(anchor, {
    level: [2, 3],
    slugify: (s) =>
        s
            .toLowerCase()
            .trim()
            .replace(/[^\w\s-]/g, "")
            .replace(/\s+/g, "-"),
});

// Render a markdown file to { html, title, headings }. The leading H1 is pulled
// out and returned as the title (the doc shell renders it, so the body starts at
// the first real section) - keeping the crumb/h1/tags order identical to the
// hand-authored wiki pages. `headings` is the list of h2/h3 sections (with the
// markdown-it-anchor slug id and plain text), used to build the news TOC
// sidebar; other shells ignore it.
function renderMarkdownFile(mdPath) {
    const src = fs.readFileSync(mdPath, "utf8");
    const env = {};
    const tokens = md.parse(src, env);

    let title = "";
    const i = tokens.findIndex(
        (t) => t.type === "heading_open" && t.tag === "h1"
    );
    if (i !== -1) {
        const inline = tokens[i + 1];
        if (inline && inline.type === "inline") title = inline.content;
        tokens.splice(i, 3); // heading_open, inline, heading_close
    }

    // Collect h2/h3 headings for a table of contents. markdown-it-anchor has
    // already set each heading_open token's `id` attr (it runs during parse),
    // so the ids line up with the real in-page anchors. Strip inline markdown
    // markers from the display text (headings are plain, but be safe).
    const headings = [];
    for (let j = 0; j < tokens.length; j++) {
        const t = tokens[j];
        if (t.type === "heading_open" && (t.tag === "h2" || t.tag === "h3")) {
            const inline = tokens[j + 1];
            const raw =
                inline && inline.type === "inline" ? inline.content : "";
            const text = raw.replace(/[*_`]/g, "").trim();
            const id = t.attrGet("id");
            if (id && text) headings.push({ level: t.tag, id, text });
        }
    }

    const html = md.renderer.render(tokens, md.options, env);
    return { html, title, headings };
}

function escapeAttr(s) {
    return String(s)
        .replace(/&/g, "&amp;")
        .replace(/"/g, "&quot;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;");
}

// A MediaWiki-style "Contents" box for reference pages, built at build time
// from the same h2/h3 list markdown-it-anchor produced - so the links can never
// drift from the real in-page anchors. h3s nest under their h2 as a sub-list.
function tocBox(headings) {
    if (!headings || headings.length === 0) return "";
    const items = [];
    let open = false;
    for (const h of headings) {
        const link = `<a href="#${escapeAttr(h.id)}">${escapeAttr(h.text)}</a>`;
        if (h.level === "h2") {
            if (open) items.push("</ol></li>");
            items.push(`<li>${link}`);
            open = true;
            items.push("<ol>");
        } else if (open) {
            items.push(`<li>${link}</li>`);
        } else {
            // An h3 before any h2 still gets a top-level row.
            items.push(`<li>${link}`);
            open = true;
            items.push("<ol>");
        }
    }
    if (open) items.push("</ol></li>");
    return `<nav class="wiki-toc" aria-label="Contents">
                        <p class="wiki-toc__title">Contents</p>
                        <ol>${items.join("")}</ol>
                    </nav>`;
}

// The page shell for a markdown doc: the same chrome as a hand-authored doc
// page (header/footer placeholders, the manifest-driven #wiki-nav aside, the
// crumb/h1/#wiki-tags, and #wiki-seealso), with a #doc-body placeholder the
// partials plugin fills with the rendered markdown after templating - so lodash
// never runs over code samples. Unlike a `template` FILE, a templateContent
// STRING is not run through lodash, so basePath is inlined here at config time
// (publicPath is already known) rather than left as a <%= %> token.
// opts: { section, description, crumbParent: { slug, title }, crumbCategory,
// toc: headings, guideNext, landing }. `section` ({ root, title, titleSuffix }) picks the crumb root and
// <title> suffix, so all doc sections share this one shell. A
// description is rendered as the page meta; a crumbParent renders a two-level
// crumb ("Create / <parent> / <title>") for child pages, and a crumbCategory
// names the sidebar group there ("Wiki / <category> / <title>"); toc renders the
// contents box above the body (the reference pages opt in); guideNext ends a
// guide page with a link to the next one ({ slug, title }, null on the last);
// landing renders the
// section root page itself, so the crumb (which would just self-link) is
// omitted.
function docShell(title, basePath, opts = {}) {
    const t = escapeAttr(title);
    const b = escapeAttr(basePath);
    const section = opts.section;
    const root = escapeAttr(section.root);
    const sectionTitle = escapeAttr(section.title);
    const desc = opts.description
        ? `\n        <meta name="description" content="${escapeAttr(
              opts.description
          )}" />`
        : "";
    const parent = opts.crumbParent;
    const crumb = parent
        ? `<a href="${b}${root}/">${sectionTitle}</a>
                        / <a href="${b}${root}/${escapeAttr(parent.slug)}/">${escapeAttr(
                            parent.title
                        )}</a>
                        / ${t}`
        : `<a href="${b}${root}/">${sectionTitle}</a>
                        ${opts.crumbCategory ? `/ ${escapeAttr(opts.crumbCategory)} ` : ""}/ ${t}`;
    const next = opts.guideNext;
    const guideFoot =
        next === undefined
            ? ""
            : `<p class="guide-next">
                        ${
                            next
                                ? `<a class="btn btn--primary" href="${b}${root}/${escapeAttr(next.slug)}/">Next: ${escapeAttr(next.title)}</a>`
                                : ""
                        }
                        <a class="btn" href="${b}${root}/">${sectionTitle} index</a>
                    </p>`;
    const crumbBlock = opts.landing
        ? ""
        : `<p class="wiki__crumb">
                        ${crumb}
                    </p>
                    `;
    const htmlTitle = opts.landing
        ? `${t} - Nova Protocol`
        : `${t} - ${escapeAttr(section.titleSuffix)}`;
    return `<!doctype html>
<html lang="en">
    <head>
        <meta charset="UTF-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1.0" />
        <title>${htmlTitle}</title>${desc}
        <link rel="icon" href="${b}favicon.svg" />
    </head>
    <body>
        <div id="header"></div>
        <main>
            <div class="wiki">
                <aside
                    class="wiki__nav"
                    id="wiki-nav"
                    aria-label="${sectionTitle} navigation"
                ></aside>
                <article class="wiki__body prose" data-doc-section="${root}">
                    ${crumbBlock}<h1>${t}</h1>
                    <div class="wiki__tags" id="wiki-tags"></div>
                    ${opts.toc ? tocBox(opts.toc) : ""}
                    <div id="doc-body"></div>
                    ${guideFoot}
                    <div id="wiki-seealso"></div>
                </article>
            </div>
        </main>
        <div id="footer"></div>
    </body>
</html>`;
}

// Build one HtmlWebpackPlugin for a markdown file. The file is read again on
// every compile, so an edit shows while serving. `render` turns the rendered
// markdown into the page shell and the body; HtmlPartialsPlugin watches
// `source` and puts `docBody()` into the #doc-body placeholder at beforeEmit
// (see webpack-partials.js).
function markdownPage({ filename, chunk, mdPath, publicPath, render }) {
    const source = path.resolve(__dirname, mdPath);
    let body;
    return new HtmlWebpackPlugin({
        filename,
        chunks: [chunk],
        basePath: publicPath,
        cache: false,
        source,
        docBody: () => body,
        templateContent: () => {
            const page = render(renderMarkdownFile(source));
            body = page.body;
            return page.shell;
        },
    });
}

// Build the page of a registered markdown doc. Shares the `docs` chunk so the sidebar/search/
// tags/see-also all render from the manifest. `description` sets the page
// meta; `crumbParent` renders a child crumb and `crumbCategory` a group crumb;
// `toc: true` renders the auto contents box; `guideNext` (page or null) ends a
// guide page; `landing: true` emits the page at the section root itself.
function docPage({
    section,
    slug,
    mdPath,
    title,
    description,
    crumbParent,
    crumbCategory,
    toc,
    guideNext,
    landing,
    publicPath,
}) {
    const filename = landing
        ? `${section.root}/index.html`
        : `${section.root}/${slug}/index.html`;
    return markdownPage({
        filename,
        chunk: "docs",
        mdPath,
        publicPath,
        render: ({ html, title: h1, headings }) => {
            // A guide page opens with its lead line, then the contents box.
            const guide = guideNext !== undefined;
            const lead = /<p class="guide-lead">[\s\S]*?<\/p>/;
            if (guide && !lead.test(html))
                throw new Error(
                    `${mdPath}: a guide page starts with a guide-lead`
                );
            return {
                body: guide
                    ? html.replace(lead, (p) => p + tocBox(headings))
                    : html,
                shell: docShell(title || h1, publicPath, {
                    section,
                    description,
                    crumbParent,
                    crumbCategory,
                    toc: toc ? headings : undefined,
                    guideNext,
                    landing,
                }),
            };
        },
    });
}

// The index of a section without a landing page: one row per top-level page
// under its category, then the section's links. Built here, not in the browser,
// so the index also reads without JavaScript.
function indexRows(section, basePath) {
    const group = (category, rows) =>
        `<section class="wiki-rows">
                        <h2>${escapeHtml(category)}</h2>
                        <ul>${rows
                            .map(
                                (r) =>
                                    `<li><a href="${escapeAttr(basePath + r.path)}"><b>${escapeHtml(r.title)}</b><span>${escapeHtml(r.tagline)}</span></a></li>`
                            )
                            .join("")}</ul>
                    </section>`;
    const groups = section.categories.map((category) =>
        group(
            category,
            section.pages
                .filter(
                    (p) => p.category === category && !p.parent && !p.comingSoon
                )
                .map((p) => ({ ...p, path: `${section.root}/${p.slug}/` }))
        )
    );
    if (section.links)
        groups.push(group(section.links.category, section.links.items));
    return groups.join("\n");
}

// The page shell for a NEWS post - the merged devlog + release-notes page. One
// post per feature release: a standalone `.prose` article carrying the
// narrative intro, the structured "what's new" highlights, any breaking-changes
// callout, an optional in-body video companion, and a folded-in "Point releases"
// section for that cycle's patches. The footer carries both the Discussions
// prompt (from the old blog shell) and the pointer to the terse, exhaustive
// CHANGELOG.md (from the old changelog shell) - News is the story, CHANGELOG.md
// is the complete machine reference. basePath is inlined at config time.
function newsPostShell(title, basePath, opts = {}) {
    const t = escapeAttr(title);
    const b = escapeAttr(basePath);
    const desc = opts.description
        ? `\n        <meta name="description" content="${escapeAttr(
              opts.description
          )}" />`
        : "";
    // A draft reads DRAFT where a released post reads its date, and asks
    // search engines to skip it. A post with neither omits the field.
    const dateField = opts.draft
        ? "&nbsp;//&nbsp; DRAFT "
        : opts.date
          ? `&nbsp;//&nbsp; ${escapeAttr(opts.date)} `
          : "";
    const robots = opts.draft
        ? `\n        <meta name="robots" content="noindex" />`
        : "";
    const version = escapeAttr(opts.version || "");
    // A sticky section TOC built at build time from the post's h2/h3 headings,
    // so it works with no JS and is SEO-visible; news.ts adds scroll-spy on top.
    // h3s indent under their h2. Rendered only when the post has sections.
    const headings = opts.headings || [];
    const toc = headings.length
        ? `<nav class="news__toc" aria-label="On this page">
                    <p class="news__toc-title">On this page</p>
                    ${headings
                        .map(
                            (h) =>
                                `<a href="#${escapeAttr(h.id)}" class="news__toc-link${
                                    h.level === "h3"
                                        ? " news__toc-link--sub"
                                        : ""
                                }">${escapeAttr(h.text)}</a>`
                        )
                        .join("\n                    ")}
                </nav>`
        : "";
    const layoutOpen = headings.length
        ? `<div class="news">
                ${toc}
                <article class="prose news__body">`
        : `<article class="prose">`;
    const layoutClose = headings.length
        ? `</article>
            </div>`
        : `</article>`;
    return `<!doctype html>
<html lang="en">
    <head>
        <meta charset="UTF-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1.0" />
        <title>${t} - Nova Protocol</title>${desc}${robots}
        <link rel="icon" href="${b}favicon.svg" />
    </head>
    <body>
        <div id="header"></div>
        <main>
            ${layoutOpen}
                <p class="prose__meta">
                    <a href="${b}news/">&larr; News</a>
                    ${dateField}&nbsp;//&nbsp; ${version}
                </p>
                <h1>${t}</h1>
                <div id="doc-body"></div>
                <footer class="post-footer">
                    <p class="post-footer__discuss">
                        Got a reaction, a question, or a ship you want to show
                        off?
                        <a
                            href="https://github.com/alexjercan/nova-protocol/discussions"
                            target="_blank"
                            rel="noopener"
                            >Talk about this release on GitHub Discussions</a
                        >.
                    </p>
                    <p class="post-footer__discuss">
                        Want the terse, complete list for every version
                        (patch releases included)?
                        <a
                            href="https://github.com/alexjercan/nova-protocol/blob/master/CHANGELOG.md"
                            target="_blank"
                            rel="noopener"
                            >Read CHANGELOG.md on GitHub</a
                        >.
                    </p>
                    <p class="post-footer__nav">
                        <a href="${b}news/">&larr; All news</a>
                    </p>
                </footer>
            ${layoutClose}
        </main>
        <div id="footer"></div>
    </body>
</html>`;
}

// Build one HtmlWebpackPlugin for a markdown news post, served at
// `/news/<slug>/` on the `news` chunk. `date` (or `draft`) and `version` fill
// the meta line; `description` the head meta. The page title comes from the
// markdown H1.
function newsPostPage({
    slug,
    mdPath,
    title,
    date,
    draft,
    version,
    description,
    publicPath,
}) {
    return markdownPage({
        filename: `news/${slug}/index.html`,
        chunk: "news",
        mdPath,
        publicPath,
        render: ({ html, title: h1, headings }) => ({
            body: html,
            shell: newsPostShell(title || h1, publicPath, {
                date,
                draft,
                version,
                description,
                headings,
            }),
        }),
    });
}

module.exports = {
    renderMarkdownFile,
    docPage,
    indexRows,
    newsPostPage,
    highlightRon,
};
