// A long code sample gets a fixed height and a line that says how much is below.
// Other samples stay as they are, and without JavaScript every sample shows in
// full.

// Below this height a sample shows whole: a box that hides three lines costs the
// reader more than it saves.
const FULL_HEIGHT_PX = 700;

export function initCodeBoxes(): void {
    document
        .querySelectorAll<HTMLElement>(
            ".wiki__body pre:not(.mermaid, .widget pre)"
        )
        .forEach(initCodeBox);
}

function initCodeBox(pre: HTMLElement): void {
    const code = pre.querySelector("code");
    if (!code) return;
    const lines = (code.textContent ?? "").trimEnd().split("\n").length;

    const box = document.createElement("div");
    box.className = "code-box";
    const cue = document.createElement("p");
    cue.className = "code-box__cue";
    pre.before(box);
    box.append(pre, cue);

    const update = (): void => {
        const long = code.offsetHeight > FULL_HEIGHT_PX;
        box.classList.toggle("is-long", long);
        const atEnd = pre.scrollTop + pre.clientHeight >= pre.scrollHeight - 4;
        cue.hidden = !long;
        cue.textContent = atEnd
            ? "End of the sample"
            : `${lines} lines. Scroll for the rest`;
        // The arrow keys scroll a box only while it has the focus.
        if (long) pre.tabIndex = 0;
        else pre.removeAttribute("tabindex");
    };
    pre.addEventListener("scroll", update, { passive: true });
    // Also covers a late font and a sample inside a closed fold.
    new ResizeObserver(update).observe(code);
    update();
}
