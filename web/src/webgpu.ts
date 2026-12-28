// Landing-page handling of the Play links in a browser without WebGPU.
//
// The in-browser game runs on bevy's WebGPU backend, so a browser without it
// cannot launch the game. build/web/webgpu-check.js is the authoritative gate on
// /play/ and also covers deep links. Here every Play link on the landing page is
// disabled instead, and says why on hover, focus or tap. A browser with WebGPU
// gets no extra markup at all.
//
// `"gpu" in navigator` is the feature test (the TS lib has no `navigator.gpu`
// type and the site pulls in no @webgpu/types, so the property is checked by
// name rather than accessed).

const REASON =
    "Your browser cannot run the game: it has no WebGPU. Try Chrome, Edge, Safari on macOS or iOS 26, or Firefox on Windows. Or download the native build.";

export function disablePlayWithoutWebGpu(): void {
    if ("gpu" in navigator) return;

    const links = document.querySelectorAll<HTMLAnchorElement>(
        ".site-nav a.is-cta, .hero__cta .btn--primary"
    );
    const tips: HTMLElement[] = [];
    links.forEach((link, index) => {
        const tip = document.createElement("span");
        tip.className = "play-tip";
        tip.id = `play-tip-${index}`;
        tip.setAttribute("role", "tooltip");
        tip.textContent = REASON;
        tip.hidden = true;
        link.after(tip);
        tips.push(tip);

        link.setAttribute("aria-disabled", "true");
        link.setAttribute("aria-describedby", tip.id);

        const show = (): void => {
            tips.forEach((other) => (other.hidden = other !== tip));
        };
        link.addEventListener("mouseenter", show);
        link.addEventListener("focus", show);
        link.addEventListener("click", (event) => {
            event.preventDefault();
            show();
        });
        link.addEventListener("mouseleave", () => {
            tip.hidden = document.activeElement !== link;
        });
        link.addEventListener("blur", () => (tip.hidden = true));
    });

    const hideAll = (): void => tips.forEach((tip) => (tip.hidden = true));
    document.addEventListener("keydown", (event) => {
        if (event.key === "Escape") hideAll();
    });
    // A tap beside the link does not move focus on every touch browser.
    document.addEventListener("pointerdown", (event) => {
        const target = event.target as Element | null;
        if (!target?.closest("[aria-disabled='true']")) hideAll();
    });
}
