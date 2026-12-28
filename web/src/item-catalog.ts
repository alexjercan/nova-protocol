// The item list of /wiki/items/. generate-wiki-data.mjs writes every item as a
// <details> that holds its card, and that is the whole page without JavaScript.
// Here a wide screen shows the card of the selected item in a panel that stays
// beside the list. On a phone the card opens under its row.

const WIDE = "(min-width: 641px)";

export function initItemCatalog(): void {
    const host = document.querySelector<HTMLElement>(".item-catalog");
    if (host) initCatalog(host);
}

function initCatalog(host: HTMLElement): void {
    const rows = Array.from(
        host.querySelectorAll<HTMLDetailsElement>(".item-row")
    );
    const cards = new Map(
        rows.map((row) => [row, row.querySelector<HTMLElement>(".item-card")])
    );
    const groups = Array.from(
        host.querySelectorAll<HTMLElement>(".item-group")
    );
    const sections = host.querySelector<HTMLElement>(".item-sections");
    const wide = window.matchMedia(WIDE);
    const isShown = (row: HTMLElement): boolean => !row.closest("[hidden]");

    const panel = document.createElement("section");
    panel.className = "item-panel";
    panel.id = "item-panel";
    panel.setAttribute("aria-label", "Selected item");
    host.append(panel);
    host.classList.add("has-panel");

    let selected: HTMLDetailsElement | null = null;
    // The selected card goes to the panel or back under its row.
    const place = (): void => {
        for (const [row, card] of cards) {
            row.open = row === selected;
            if (row === selected && wide.matches) panel.replaceChildren(card);
            else if (card.parentElement !== row) row.append(card);
        }
        panel.hidden = !wide.matches;
        panel.scrollTop = 0;
        // A panel that scrolls must take the focus for the arrow keys.
        if (panel.scrollHeight > panel.clientHeight) panel.tabIndex = 0;
        else panel.removeAttribute("tabindex");
    };
    const select = (row: HTMLDetailsElement | null): void => {
        selected = row;
        place();
    };
    // Near the start and the end of the list the panel is partly off the screen.
    const showPanel = (): void => {
        if (!wide.matches || !selected) return;
        const top = parseFloat(getComputedStyle(panel).top);
        const box = panel.getBoundingClientRect();
        const above = box.top - top;
        const below = box.bottom - (window.innerHeight - 16);
        if (above < 0) window.scrollBy({ top: above });
        else if (below > 0) window.scrollBy({ top: Math.min(above, below) });
    };
    // The address must name the selected item. A link to the address that is
    // already there sends no hashchange event.
    const selectByHand = (row: HTMLDetailsElement | null): void => {
        select(row);
        const { pathname, search } = window.location;
        history.replaceState(
            history.state,
            "",
            row ? `#${row.id}` : pathname + search
        );
    };

    for (const row of rows) {
        const summary = row.querySelector("summary");
        summary.setAttribute("aria-controls", panel.id);
        summary.addEventListener("click", (event) => {
            event.preventDefault();
            selectByHand(row === selected && !wide.matches ? null : row);
            showPanel();
        });
        summary.addEventListener("keydown", (event) => {
            const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
            if (!step || !wide.matches) return;
            event.preventDefault();
            const shown = rows.filter(isShown);
            const next = shown[shown.indexOf(row) + step];
            if (!next) return;
            selectByHand(next);
            next.querySelector("summary").focus();
            showPanel();
        });
        // The browser's own page search opens the row it finds text in.
        row.addEventListener("toggle", () => {
            if (row.open && row !== selected) selectByHand(row);
        });
    }

    const { tools, reset } = initTools(groups, rows, () => {
        for (const group of groups)
            group.hidden = !rows.some(
                (row) => group.contains(row) && !row.closest("li").hidden
            );
        sections.hidden = !groups.some(
            (group) => sections.contains(group) && !group.hidden
        );
        if (!selected || isShown(selected)) return;
        const first = wide.matches ? rows.find(isShown) : null;
        // With no result, the panel keeps the last item.
        if (first !== undefined) selectByHand(first);
    });
    host.prepend(tools);

    // An address such as /wiki/items/#steel selects the item.
    const followHash = (): boolean => {
        const id = window.location.hash.slice(1);
        const target = id ? document.getElementById(id) : null;
        if (!target || !host.contains(target)) return false;
        if (!isShown(target)) reset();
        const row = rows.find((r) => r === target);
        if (row) select(row);
        target.scrollIntoView({ behavior: "instant" });
        if (row) showPanel();
        return row !== undefined;
    };
    window.addEventListener("hashchange", followHash);
    wide.addEventListener("change", () => {
        if (!selected && wide.matches) selected = rows.find(isShown) ?? null;
        place();
    });
    if (!followHash()) select(wide.matches ? rows[0] : null);
    // The browser scrolls to the address again when the page has loaded.
    window.addEventListener("load", () => setTimeout(followHash), {
        once: true,
    });
}

// The search box and the category buttons above the list.
function initTools(
    groups: HTMLElement[],
    rows: HTMLElement[],
    onFilter: () => void
): { tools: HTMLElement; reset: () => void } {
    const tools = document.createElement("div");
    tools.className = "item-tools";
    const search = document.createElement("input");
    search.type = "search";
    search.placeholder = "Find an item...";
    search.setAttribute("aria-label", "Find an item");
    const bar = document.createElement("div");
    bar.className = "item-tools__chips";
    bar.setAttribute("role", "group");
    bar.setAttribute("aria-label", "Category");
    const count = document.createElement("p");
    count.className = "item-tools__count";
    count.setAttribute("role", "status");
    tools.append(search, bar, count);

    let category = "";
    const chips = new Map<string, HTMLButtonElement>();
    const apply = (): void => {
        const text = search.value.trim().toLowerCase();
        let results = 0;
        for (const row of rows) {
            const name = row.querySelector("summary > span").textContent;
            const group = groups.find((g) => g.contains(row));
            const match =
                (!category || group.dataset.filter === category) &&
                name.toLowerCase().includes(text);
            row.closest("li").hidden = !match;
            if (match) results++;
        }
        if (!results) count.textContent = "No item or section has this name.";
        else if (text || category)
            count.textContent = `${results} ${results === 1 ? "result" : "results"}`;
        else count.textContent = "";
        for (const [value, chip] of chips) {
            chip.classList.toggle("is-on", value === category);
            chip.setAttribute("aria-pressed", String(value === category));
        }
        onFilter();
    };
    const addChip = (value: string, icon?: Element | null): void => {
        const chip = document.createElement("button");
        chip.type = "button";
        chip.className = "widget__btn";
        if (icon) chip.append(icon.cloneNode(true));
        chip.append(value || "All");
        chip.addEventListener("click", () => {
            category = value;
            apply();
        });
        chips.set(value, chip);
        bar.append(chip);
    };
    addChip("");
    for (const group of groups) {
        const value = group.dataset.filter;
        if (!chips.has(value)) addChip(value, group.querySelector("svg"));
    }
    chips.get("").classList.add("is-on");
    chips.get("").setAttribute("aria-pressed", "true");
    search.addEventListener("input", apply);
    const reset = (): void => {
        search.value = "";
        category = "";
        apply();
    };
    return { tools, reset };
}
