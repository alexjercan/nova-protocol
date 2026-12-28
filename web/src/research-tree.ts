// The Research tree of /wiki/research-nodes/. generate-wiki-data.mjs writes the
// chips, the lines and the details of every research, and without JavaScript
// that is a list of links to the details. Here the reader selects one research:
// a wide screen shows its details beside the tree, a small one in a sheet at the
// bottom of the window.

const SMALL = "(max-width: 1100px)";
const FIRST = "electronics";
const PAN_THRESHOLD = 5;

export function initResearchTree(): void {
    const host = document.querySelector<HTMLElement>(".research-tree");
    if (host) initTree(host);
}

function initTree(host: HTMLElement): void {
    const view = host.querySelector<HTMLElement>(".research-tree__view");
    const details = host.querySelector<HTMLElement>(".research-tree__details");
    const lines = host.querySelector<HTMLElement>(".research-tree__lines");
    const paths = Array.from(lines.querySelectorAll("path"));
    const nodes = Array.from(
        details.querySelectorAll<HTMLElement>(".research-node")
    );
    const chips = new Map(
        Array.from(
            view.querySelectorAll<HTMLAnchorElement>(".research-chip"),
            (chip) => [chip.hash.slice(1), chip]
        )
    );
    const small = window.matchMedia(SMALL);
    const calm = window.matchMedia("(prefers-reduced-motion: reduce)");
    const isOpen = (): boolean => host.classList.contains("is-open");
    let current = "";

    lines.hidden = false;
    const closeButton = document.createElement("button");
    closeButton.type = "button";
    closeButton.className = "research-tree__close";
    closeButton.setAttribute("aria-label", "Close");
    closeButton.textContent = "\u00d7";
    details.prepend(closeButton);

    // Scrolls the tree and the page until the chip is in view.
    const reveal = (chip: HTMLElement, smooth: boolean): void => {
        const box = view.getBoundingClientRect();
        const at = chip.getBoundingClientRect();
        const margin = Math.min(40, (box.width - at.width) / 2);
        const before = at.left - box.left - margin;
        const after = at.right - box.right + margin;
        // To a fixed place: the last scroll can still run, and a relative one
        // would add to its end.
        const left =
            view.scrollLeft + (before < 0 ? before : Math.max(0, after));
        const behavior = smooth && !calm.matches ? "smooth" : "instant";
        view.scrollTo({ left, behavior });
        const top =
            at.top -
            document.querySelector(".site-header").getBoundingClientRect()
                .bottom -
            8;
        const end =
            small.matches && isOpen()
                ? details.getBoundingClientRect().top
                : window.innerHeight;
        const bottom = at.bottom - end + 8;
        if (top < 0) window.scrollBy({ top, behavior: "instant" });
        else if (bottom > 0)
            window.scrollBy({ top: bottom, behavior: "instant" });
    };

    const select = (id: string): void => {
        current = id;
        const lit = new Map<Element, string>();
        for (const path of paths) {
            const { need, node } = path.dataset;
            if (node === id) {
                lit.set(path, "is-need").set(chips.get(need), "is-need");
                // A lit line stays whole where lines cross.
                path.parentElement.append(path);
            } else if (need === id) {
                lit.set(path, "is-lead").set(chips.get(node), "is-lead");
                path.parentElement.append(path);
            }
        }
        for (const element of [...paths, ...chips.values()]) {
            const kind = lit.get(element);
            element.classList.toggle("is-need", kind === "is-need");
            element.classList.toggle("is-lead", kind === "is-lead");
        }
        for (const [key, chip] of chips) {
            chip.tabIndex = key === id ? 0 : -1;
            if (key === id) chip.setAttribute("aria-current", "true");
            else chip.removeAttribute("aria-current");
        }
        for (const node of nodes) node.hidden = node.id !== id;
        details.scrollTop = 0;
        // Details that scroll must take the focus for the arrow keys.
        if (details.scrollHeight > details.clientHeight) details.tabIndex = 0;
        else details.removeAttribute("tabindex");
    };
    const selectByHand = (id: string, open = true): void => {
        if (open) host.classList.add("is-open");
        select(id);
        reveal(chips.get(id), true);
        history.replaceState(history.state, "", `#${id}`);
    };
    const close = (): void => {
        const hadFocus = details.contains(document.activeElement);
        host.classList.remove("is-open");
        if (hadFocus) chips.get(current).focus({ preventScroll: true });
    };

    // Drag to pan, as in the game. The release of a pan selects nothing.
    let pan: { x: number; left: number } | null = null;
    let panned = false;
    view.addEventListener("pointerdown", (event) => {
        panned = false;
        // A finger scrolls the tree without help.
        if (event.pointerType !== "mouse" || event.button) return;
        pan = { x: event.clientX, left: view.scrollLeft };
    });
    window.addEventListener("pointermove", (event) => {
        if (!pan) return;
        const distance = event.clientX - pan.x;
        if (!panned && Math.abs(distance) < PAN_THRESHOLD) return;
        panned = true;
        view.classList.add("is-panning");
        view.scrollLeft = pan.left - distance;
    });
    const endPan = (): void => {
        pan = null;
        view.classList.remove("is-panning");
    };
    window.addEventListener("pointerup", endPan);
    window.addEventListener("pointercancel", endPan);
    view.addEventListener("dragstart", (event) => event.preventDefault());

    const plainClick = (event: MouseEvent): boolean =>
        !event.ctrlKey && !event.metaKey && !event.shiftKey;
    for (const [id, chip] of chips)
        chip.addEventListener("click", (event) => {
            if (!plainClick(event)) return;
            event.preventDefault();
            if (panned) panned = false;
            else selectByHand(id);
        });
    details.addEventListener("click", (event) => {
        const link = (event.target as Element).closest<HTMLAnchorElement>(
            ".research-node__links a"
        );
        if (!link || !plainClick(event)) return;
        event.preventDefault();
        const id = link.hash.slice(1);
        selectByHand(id);
        chips.get(id).focus({ preventScroll: true });
    });
    closeButton.addEventListener("click", close);
    document.addEventListener("keydown", (event) => {
        if (event.key === "Escape" && small.matches && isOpen()) close();
    });
    // An arrow key goes to the nearest research in that direction.
    view.addEventListener("keydown", (event) => {
        const step = {
            ArrowLeft: [-1, 0],
            ArrowRight: [1, 0],
            ArrowUp: [0, -1],
            ArrowDown: [0, 1],
        }[event.key];
        if (!step || event.ctrlKey || event.altKey || event.metaKey) return;
        event.preventDefault();
        const from = chips.get(current);
        let next = "";
        let least = Infinity;
        for (const [id, chip] of chips) {
            const x = chip.offsetLeft - from.offsetLeft;
            const y = chip.offsetTop - from.offsetTop;
            const ahead = step[0] ? x * step[0] > 0 : !x && y * step[1] > 0;
            const distance = Math.abs(x) * 10 + Math.abs(y);
            if (!ahead || distance >= least) continue;
            least = distance;
            next = id;
        }
        if (!next) return;
        selectByHand(next, false);
        chips.get(next).focus({ preventScroll: true });
    });

    // An address such as /wiki/research-nodes/#electronics selects the research.
    const followHash = (): boolean => {
        const id = window.location.hash.slice(1);
        if (!chips.has(id)) return false;
        host.classList.add("is-open");
        select(id);
        host.scrollIntoView({ behavior: "instant" });
        reveal(chips.get(id), false);
        return true;
    };
    window.addEventListener("hashchange", followHash);
    if (!followHash()) select(FIRST);
    // The browser scrolls to the address again when the page has loaded.
    window.addEventListener("load", () => setTimeout(followHash), {
        once: true,
    });
}
