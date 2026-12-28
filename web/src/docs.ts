import "./style.css";
import "./lore.css";
import { initSite } from "./site";
import { initWidgets } from "./widgets";
import { initCodeBoxes } from "./code-box";
import { initGuide } from "./guide";
import { initItemCatalog } from "./item-catalog";
import { initResearchTree } from "./research-tree";
import { initTableFilters } from "./table-filter";
import { DOC_SECTIONS, DocPage, DocSection } from "./docs-manifest";

initSite();

// The doc chrome for /wiki/, /create/, and /lore/ is rendered here from
// the manifest in docs-manifest.js, so the sidebar, search, tag chips,
// and see-also all stay in sync with the generated pages. Each page
// supplies placeholder elements by id; we only fill the ones present, so the
// section indexes and sub-pages share this one script. Everything is scoped to
// the CURRENT section: each sidebar lists only its own section's pages.

// basePath is not available to bundled JS, so read it off the header brand link
// the same way site.ts does (works at "/" locally and "/nova-protocol/" on
// project pages).
function basePath(): string {
    const brand = document.querySelector<HTMLAnchorElement>(
        ".site-header__brand"
    );
    if (!brand) return "/";
    return new URL(brand.href).pathname.replace(/\/*$/, "/");
}

// Resolve the first URL segment against the registered doc sections.
function currentSection(base: string): DocSection | null {
    const path = window.location.pathname;
    const rel = path.startsWith(base) ? path.slice(base.length) : path;
    const root = rel.split("/").filter(Boolean)[0];
    return DOC_SECTIONS.find((s) => s.root === root) ?? null;
}

function currentSlug(base: string, section: DocSection): string | null {
    const path = window.location.pathname;
    const rel = path.startsWith(base) ? path.slice(base.length) : path;
    const segs = rel.split("/").filter(Boolean);
    // /wiki/<slug>/ -> slug (multi-segment for child pages, e.g.
    // /wiki/sections/hull/ -> "sections/hull"); the section root itself
    // (/wiki/, /create/) -> null (the index / landing).
    return segs[0] === section.root && segs[1] ? segs.slice(1).join("/") : null;
}

function el<K extends keyof HTMLElementTagNameMap>(
    tag: K,
    className?: string,
    text?: string
): HTMLElementTagNameMap[K] {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
}

function pageUrl(base: string, section: DocSection, slug: string): string {
    return `${base}${section.root}/${slug}/`;
}

function bySlug(section: DocSection, slug: string): DocPage | undefined {
    return section.pages.find((p) => p.slug === slug);
}

function haystack(p: DocPage): string {
    return [p.title, p.summary, p.tags.join(" "), p.headings.join(" ")]
        .join(" ")
        .toLowerCase();
}

// ---- sidebar + search -----------------------------------------------------

// True when `slug` is the active page or one of its ancestors - the active
// trail. Drives both the active highlight and which subtrees stay expanded.
function onActiveTrail(
    section: DocSection,
    active: string | null,
    slug: string
): boolean {
    let page = active ? bySlug(section, active) : undefined;
    while (page) {
        if (page.slug === slug) return true;
        page = page.parent ? bySlug(section, page.parent) : undefined;
    }
    return false;
}

// One sidebar entry. Coming-soon pages have no HTML yet, so they render as a
// non-navigable span (a link would 404) - still searchable. A parent counts as
// active when the current page is one of its children, except in a flat sidebar.
function makeNavLink(
    p: DocPage,
    base: string,
    section: DocSection,
    active: string | null
): HTMLElement {
    const soon = !!p.comingSoon;
    const link = el(soon ? "span" : "a", "wiki-nav__link", p.title);
    if (!soon)
        (link as HTMLAnchorElement).href = pageUrl(base, section, p.slug);
    link.dataset.search = haystack(p);
    if (
        section.flatSidebar
            ? active === p.slug
            : onActiveTrail(section, active, p.slug)
    ) {
        link.classList.add("is-active");
        if (active === p.slug) link.setAttribute("aria-current", "page");
    }
    if (soon) {
        link.classList.add("is-soon");
        link.appendChild(el("span", "wiki-nav__soon", "soon"));
    }
    return link;
}

// The h2 topics of the open guide page, read from the rendered article so they
// cannot drift from it. `data-nav` is a heading's short name (markdown.js).
function topicLinks(): HTMLElement[] {
    const headings =
        document.querySelectorAll<HTMLElement>(".wiki__body h2[id]");
    return Array.from(headings, (h) => {
        const link = el(
            "a",
            "wiki-nav__link wiki-nav__child",
            h.dataset.nav ?? h.textContent ?? ""
        );
        link.href = `#${h.id}`;
        link.dataset.search =
            `${link.textContent} ${h.textContent}`.toLowerCase();
        return link;
    });
}

function renderSidebar(
    nav: HTMLElement,
    base: string,
    section: DocSection,
    active: string | null
): void {
    // On a narrow screen the list folds behind this button (style.css shows it
    // there), so the article starts on the first screen.
    const fold = el("button", "wiki-nav__fold");
    fold.type = "button";
    fold.setAttribute("aria-expanded", "false");
    const page = active ? bySlug(section, active) : undefined;
    fold.appendChild(el("span", undefined, page?.title ?? section.homeLabel));
    const foldState = el("span", undefined, "All pages +");
    fold.appendChild(foldState);
    const setOpen = (open: boolean): void => {
        nav.classList.toggle("is-open", open);
        fold.setAttribute("aria-expanded", String(open));
        foldState.textContent = open ? "Close -" : "All pages +";
    };
    fold.addEventListener("click", () =>
        setOpen(!nav.classList.contains("is-open"))
    );
    // A topic link stays on this page, so nothing else closes the list.
    nav.addEventListener("click", (e) => {
        if ((e.target as Element).closest("a")) setOpen(false);
    });
    nav.appendChild(fold);

    const search = el("input", "wiki-search");
    search.type = "search";
    search.placeholder = section.searchPlaceholder;
    search.setAttribute("aria-label", section.searchPlaceholder);
    nav.appendChild(search);

    const home = el("a", "wiki-nav__home", section.homeLabel);
    home.href = `${base}${section.root}/`;
    if (active === null) {
        home.classList.add("is-active");
        home.setAttribute("aria-current", "page");
    }
    nav.appendChild(home);

    const groups: { heading: HTMLElement; items: HTMLElement[] }[] = [];

    for (const category of section.categories) {
        const pages = section.pages.filter((p) => p.category === category);
        if (pages.length === 0) continue;

        const group = el("div", "wiki-nav__group");
        const heading = el("p", "wiki-nav__cat", category);
        group.appendChild(heading);

        const items: HTMLElement[] = [];
        const appendPage = (
            page: DocPage,
            host: HTMLElement,
            depth: number
        ): void => {
            const link = makeNavLink(page, base, section, active);
            if (depth > 0) link.classList.add("wiki-nav__child");
            host.appendChild(link);
            items.push(link);

            const children = section.flatSidebar
                ? []
                : pages.filter((c) => c.parent === page.slug);
            const topics =
                page.guide && page.slug === active ? topicLinks() : [];
            if (children.length + topics.length === 0) return;
            // A subtree is expanded while the reader is inside it (on the
            // parent or one of its descendants) and collapses everywhere else
            // to keep the tree shallow. Children stay in the DOM so an active
            // search (is-searching on the nav) can still reveal matches.
            const sub = el("div", "wiki-nav__sub");
            if (!onActiveTrail(section, active, page.slug))
                sub.classList.add("is-collapsed");
            children.forEach((child) => appendPage(child, sub, depth + 1));
            topics.forEach((topic) => {
                sub.appendChild(topic);
                items.push(topic);
            });
            host.appendChild(sub);
        };
        pages
            .filter((page) => section.flatSidebar || !page.parent)
            .forEach((page) => appendPage(page, group, 0));
        nav.appendChild(group);
        groups.push({ heading, items });
    }

    if (section.links) {
        const group = el("div", "wiki-nav__group");
        const heading = el("p", "wiki-nav__cat", section.links.category);
        group.appendChild(heading);
        const items = section.links.items.map((item) => {
            const link = el("a", "wiki-nav__link", item.title);
            link.href = base + item.path;
            link.dataset.search = `${item.title} ${item.tagline}`.toLowerCase();
            group.appendChild(link);
            return link;
        });
        nav.appendChild(group);
        groups.push({ heading, items });
    }

    const empty = el("p", "wiki-nav__empty", "No pages match.");
    empty.hidden = true;
    nav.appendChild(empty);

    const filter = (): void => {
        const q = search.value.trim().toLowerCase();
        const terms = q.split(/\s+/).filter(Boolean);
        // While a query is live, collapsed subtrees open (CSS keys on this
        // class) so a match inside one is never invisible.
        nav.classList.toggle("is-searching", terms.length > 0);
        let anyVisible = false;
        for (const { heading, items } of groups) {
            let groupVisible = false;
            for (const link of items) {
                const hay = link.dataset.search ?? "";
                const match =
                    terms.length === 0 || terms.every((t) => hay.includes(t));
                link.hidden = !match;
                if (match) groupVisible = true;
            }
            heading.hidden = !groupVisible;
            if (groupVisible) anyVisible = true;
        }
        empty.hidden = anyVisible;
    };
    search.addEventListener("input", filter);
}

// ---- current-page tag chips ----------------------------------------------

function renderTags(container: HTMLElement, page: DocPage): void {
    if (page.tags.length === 0) return;
    for (const tag of page.tags) {
        const chip = el("span", "wiki-tag", tag);
        container.appendChild(chip);
    }
}

// ---- see also -------------------------------------------------------------

function renderSeeAlso(
    container: HTMLElement,
    base: string,
    section: DocSection,
    page: DocPage
): void {
    const seen = new Set<string>([page.slug]);
    const picks: DocPage[] = [];

    const add = (slug: string): void => {
        if (seen.has(slug)) return;
        const p = bySlug(section, slug);
        // Only suggest pages you can actually open.
        if (!p || p.comingSoon) return;
        seen.add(slug);
        picks.push(p);
    };

    // Explicit related first, then pages that share a tag, capped.
    page.related.forEach(add);
    for (const other of section.pages) {
        if (picks.length >= 5) break;
        if (other.tags.some((t) => page.tags.includes(t))) add(other.slug);
    }
    if (picks.length === 0) return;

    const heading = el("h2", "wiki-seealso__title", "See also");
    container.appendChild(heading);
    const list = el("ul", "wiki-seealso__list");
    for (const p of picks.slice(0, 5)) {
        const li = el("li");
        const link = el("a", undefined, p.title);
        link.href = pageUrl(base, section, p.slug);
        li.appendChild(link);
        li.appendChild(
            el("span", "wiki-seealso__sum", ` - ${p.tagline ?? p.summary}`)
        );
        list.appendChild(li);
    }
    container.appendChild(list);
}

// ---- parent overview: child grid ------------------------------------------

// The hatched frame that stands in for a page's icon until the asset is
// captured; the real icon is dropped in on top only once it has loaded, so a
// not-yet-captured icon that 404s never flashes a broken-image glyph.
function iconFrame(base: string, page: DocPage): HTMLElement {
    const icon = el("span", "wiki-child__icon");
    if (!page.icon) return icon;
    icon.title = page.icon;
    const img = new Image();
    img.alt = page.title;
    img.decoding = "async";
    img.style.width = "100%";
    img.style.height = "100%";
    img.style.objectFit = "contain";
    img.onload = (): void => {
        icon.appendChild(img);
    };
    img.src = base + page.icon;
    return icon;
}

// Renders a parent page's children as an icon+title grid (e.g. the five ship
// sections on the "Ship sections" page). The icon is a placeholder frame naming
// the asset to capture, until the real icon exists.
function renderChildrenGrid(
    container: HTMLElement,
    base: string,
    section: DocSection,
    parentSlug: string
): void {
    const kids = section.pages.filter((p) => p.parent === parentSlug);
    if (kids.length === 0) return;

    const grid = el("div", "wiki-children");
    for (const c of kids) {
        const card = el("a", "wiki-child");
        card.href = pageUrl(base, section, c.slug);

        card.appendChild(iconFrame(base, c));

        const body = el("span", "wiki-child__body");
        body.appendChild(el("span", "wiki-child__title", c.title));
        body.appendChild(el("span", "wiki-child__sum", c.tagline ?? c.summary));
        card.appendChild(body);

        grid.appendChild(card);
    }
    container.appendChild(grid);
}

// ---- mermaid diagrams -----------------------------------------------------

// Doc pages (rendered from markdown) may hold ```mermaid blocks, which
// markdown.js emits as <pre class="mermaid">. Mermaid needs the DOM, so it runs
// client-side here - and only when a diagram is present, so its (large) bundle is
// dynamically imported and never weighs on a page without one. Themed to the
// site palette so diagrams match the sharp house style.
async function initMermaid(): Promise<void> {
    const blocks = document.querySelectorAll<HTMLElement>(".mermaid");
    if (blocks.length === 0) return;
    try {
        const { default: mermaid } = await import("mermaid");
        const css = getComputedStyle(document.documentElement);
        const v = (name: string, fallback: string): string =>
            css.getPropertyValue(name).trim() || fallback;
        mermaid.initialize({
            startOnLoad: false,
            securityLevel: "strict",
            theme: "dark",
            fontFamily: v("--font-mono", "monospace"),
            themeVariables: {
                // Phosphor skin: a diagram is drawn ON the screen, so its nodes
                // are green-tinted fills, not case-coloured boxes. Mermaid
                // derives further shades from these by colour maths, which
                // needs OPAQUE input - so these are the `--fill*` tints already
                // composited over the recess, not the rgba() tokens themselves.
                background: v("--screen-0", "#001304"),
                primaryColor: "#0c1f13",
                primaryBorderColor: v("--phosphor-dim", "#19a64f"),
                primaryTextColor: v("--text", "#b9ffc9"),
                lineColor: v("--phosphor-dim", "#19a64f"),
                secondaryColor: "#14301c",
                tertiaryColor: "#1d4526",
                // The `dark` base theme resolves flowchart node fill/stroke
                // from these, NOT from primaryColor, so setting only the
                // primaries above leaves the nodes grey.
                mainBkg: "#0c1f13",
                nodeBorder: v("--phosphor-dim", "#19a64f"),
                clusterBkg: "#04140a",
                clusterBorder: v("--phosphor-muted", "#0d6e35"),
                textColor: v("--text", "#b9ffc9"),
                nodeTextColor: v("--text", "#b9ffc9"),
                edgeLabelBackground: "#04140a",
            },
        });
        await mermaid.run({ querySelector: ".mermaid" });
    } catch {
        // If the mermaid chunk fails to load or a diagram fails to parse, reveal
        // the raw source instead of leaving it invisible (the CSS hides the
        // pre until it is processed). Mark every still-unprocessed block.
        blocks.forEach((b) => {
            if (b.dataset.processed !== "true")
                b.classList.add("mermaid--failed");
        });
    }
}

// ---- the target of the address --------------------------------------------

function hashTarget(): HTMLElement | null {
    try {
        return document.getElementById(
            decodeURIComponent(window.location.hash.slice(1))
        );
    } catch {
        return null;
    }
}

// Doc pages fold long detail into <details class="explain"> blocks (closed by
// default). A deep link or a search anchor must never land on hidden content:
// when the URL hash targets an element inside a closed fold, open the fold
// (nested folds included) and re-scroll, since the browser's own jump hit a
// hidden element. Runs at the start and on every hashchange.
function revealHashTarget(): void {
    const target = hashTarget();
    if (!target) return;
    let fold = target.closest<HTMLDetailsElement>("details.explain");
    let opened = false;
    while (fold) {
        if (!fold.open) {
            fold.open = true;
            opened = true;
        }
        fold =
            fold.parentElement?.closest<HTMLDetailsElement>(
                "details.explain"
            ) ?? null;
    }
    if (opened) target.scrollIntoView();
}

const SETTLE_MS = 2000;

// Web fonts, pictures, videos and diagrams change the height of the text above
// the target while the page loads, and a smooth scroll goes to the place the
// target had when the scroll began. So the first jump is instant, and it is
// repeated each time the page changes its height, until the page has settled. A
// reload, Back and a reader who already scrolls keep their place.
function landOnHashTarget(): void {
    const root = document.documentElement;
    root.style.scrollBehavior = "auto";
    revealHashTarget();

    const [navigation] = performance.getEntriesByType(
        "navigation"
    ) as PerformanceNavigationTiming[];
    const settled = new AbortController();
    const { signal } = settled;
    const land = new ResizeObserver(() => {
        const target = hashTarget();
        // The item list and the Research tree scroll to their own targets.
        if (!target?.closest(".item-catalog, .research-tree"))
            target?.scrollIntoView();
    });
    signal.addEventListener("abort", () => {
        land.disconnect();
        root.style.scrollBehavior = "";
    });
    if (navigation?.type === "navigate") land.observe(document.body);
    for (const input of ["wheel", "touchstart", "pointerdown", "keydown"])
        window.addEventListener(input, () => settled.abort(), {
            passive: true,
            signal,
        });
    const settle = (): void => {
        setTimeout(() => settled.abort(), SETTLE_MS);
    };
    if (document.readyState === "complete") settle();
    else window.addEventListener("load", settle, { once: true });
}

// ---- moved anchors --------------------------------------------------------

// A section that became its own page keeps its old address: the anchor in the
// URL picks the page (`moved` in the manifest) and goes along. Replace, so Back
// does not return here and jump forward again.
function followMovedAnchor(
    base: string,
    section: DocSection,
    page: DocPage
): void {
    const anchor = window.location.hash.slice(1);
    for (const [slug, anchors] of Object.entries(page.moved ?? {})) {
        if (anchors.includes(anchor)) {
            window.location.replace(
                `${pageUrl(base, section, slug)}#${anchor}`
            );
            return;
        }
    }
}

// ---- drawer scroll persistence --------------------------------------------

// Each doc page is a full document, so the sidebar (#wiki-nav - its own
// overflow-y scroll container) re-renders at scrollTop 0 on every navigation and
// refresh. Persist its scroll position in sessionStorage (per-tab; survives
// same-tab navigations and reloads, clears on tab close) so the reader keeps
// their place. One key per section: the drawer is identical on every page of a
// section but differs between /wiki/ and /create/. Storage access is guarded
// for private mode / disabled storage, and on mobile the nav is not a scroll
// container so scrollTop stays 0 (a harmless no-op).
function persistNavScroll(nav: HTMLElement, section: DocSection): void {
    const key = `${section.root}-nav-scroll`;
    const read = (): string | null => {
        try {
            return sessionStorage.getItem(key);
        } catch {
            return null;
        }
    };
    const write = (v: number): void => {
        try {
            sessionStorage.setItem(key, String(v));
        } catch {
            // storage unavailable; scroll simply will not persist.
        }
    };

    const saved = read();
    if (saved !== null) nav.scrollTop = Number(saved) || 0;
    // A reader who came from the index or a link may be further down the list
    // than the saved place: keep the open page in view.
    const current = nav.querySelector<HTMLElement>("[aria-current]");
    if (current) {
        const row = current.getBoundingClientRect();
        const box = nav.getBoundingClientRect();
        if (row.top < box.top || row.bottom > box.bottom)
            nav.scrollTop += row.top - box.top - box.height / 3;
    }

    let queued = 0;
    nav.addEventListener("scroll", () => {
        if (queued) return;
        queued = requestAnimationFrame(() => {
            queued = 0;
            write(nav.scrollTop);
        });
    });
    // A navigation can fire between throttled saves; capture the final position.
    window.addEventListener("pagehide", () => write(nav.scrollTop));
}

// ---- boot -----------------------------------------------------------------

const base = basePath();
const section = currentSection(base);

void initMermaid();
// Interactive widgets declared in the rendered markdown (data-widget blocks).
initWidgets();
// How to Play's own two widgets (data-guide blocks), and the filter chips of a
// long reference table (table-filter blocks).
initGuide(base);
initTableFilters();
initItemCatalog();
initResearchTree();
initCodeBoxes();
// Deep links into folded prose open the fold they land in.
landOnHashTarget();
window.addEventListener("hashchange", revealHashTarget);

if (section) {
    const slug = currentSlug(base, section);

    const nav = document.getElementById("wiki-nav");
    if (nav) {
        renderSidebar(nav, base, section, slug);
        persistNavScroll(nav, section);
    }

    if (slug) {
        const page = bySlug(section, slug);
        if (page) {
            const follow = (): void => followMovedAnchor(base, section, page);
            follow();
            window.addEventListener("hashchange", follow);
            const tagHost = document.getElementById("wiki-tags");
            if (tagHost) renderTags(tagHost, page);
            const seeAlsoHost = document.getElementById("wiki-seealso");
            if (seeAlsoHost) renderSeeAlso(seeAlsoHost, base, section, page);
        }
        // Overview pages (parents) render their children as a grid.
        const childrenHost = document.getElementById("wiki-children");
        if (childrenHost) renderChildrenGrid(childrenHost, base, section, slug);
    }
}
