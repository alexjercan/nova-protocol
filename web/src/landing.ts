// The landing page's scrolling and its hero-to-header morph.
//
// On the hero the site header has no bar. Its logo, Wiki and Play links stand in
// the hero instead, on the places of the `[data-fly-slot]` elements, and travel
// to their header places as the page scrolls to the first slide. The bar arrives
// at the end of that way. A desktop window also moves one slide per wheel, swipe
// or key gesture. With reduced motion nothing travels: the hero keeps its own
// links and the finished header appears near the first slide.

const clamp01 = (v: number): number => Math.min(1, Math.max(0, v));
const lerp = (a: number, b: number, t: number): number => a + (b - a) * t;

/** Scroll distance in px that still counts as standing on a slide. */
const TOLERANCE = 2;

/**
 * The slide a gesture at `y` goes to, or `null` when native scrolling owns it.
 * `stops` are the scroll positions of the slides, ascending, the hero first. A
 * slide taller than the `view` scrolls normally until its lower edge shows.
 */
export function slideTarget(
    stops: number[],
    y: number,
    direction: number,
    view: number
): number | null {
    if (direction < 0) {
        const above = stops.filter((stop) => stop < y - TOLERANCE);
        return above.length > 0 ? above[above.length - 1] : null;
    }
    const below = stops.find((stop) => stop > y + TOLERANCE);
    if (below === undefined || below - y > view + TOLERANCE) return null;
    return below;
}

/** A wheel event as the gesture filter sees it: its time and its size. */
export interface WheelSample {
    time: number;
    size: number;
}

/**
 * Whether a wheel event starts a new gesture. A trackpad swipe goes on sending
 * smaller and smaller events after the slide has moved; those must not move a
 * second one. `quietUntil` is the end of the pause after the last slide change.
 */
export function startsGesture(
    previous: WheelSample,
    current: WheelSample,
    quietUntil: number
): boolean {
    const rest = current.time - previous.time;
    if (rest >= 400) return true;
    // A slow page gets the last small events of a swipe far apart.
    if (current.size < 20) return false;
    if (rest >= 120) return true;
    return current.time >= quietUntil && current.size >= previous.size;
}

interface Box {
    x: number;
    y: number;
    width: number;
    height: number;
    font: number;
    spacing: number;
}

interface Flight {
    link: HTMLElement;
    gap: HTMLElement;
    from: Box;
    to: Box;
}

function boxOf(el: HTMLElement, scrolled: number): Box {
    const rect = el.getBoundingClientRect();
    const style = getComputedStyle(el);
    return {
        x: rect.left,
        y: rect.top + scrolled,
        width: rect.width,
        height: rect.height,
        font: parseFloat(style.fontSize),
        spacing: parseFloat(style.letterSpacing) || 0,
    };
}

function labelSpan(className: string, text: string): HTMLSpanElement {
    const span = document.createElement("span");
    span.className = className;
    span.textContent = text;
    return span;
}

function mustFind<T extends HTMLElement>(selector: string): T {
    const el = document.querySelector<T>(selector);
    if (!el) throw new Error(`landing page: ${selector} is missing`);
    return el;
}

export function initLanding(): void {
    const root = document.documentElement;
    const header = mustFind(".site-header");
    const features = mustFind("#features");
    const brand = mustFind(".site-header__brand");
    const wiki = mustFind('.site-nav a[href$="/wiki/"]');
    const play = mustFind(".site-nav a.is-cta");
    const slots = {
        brand: mustFind('[data-fly-slot="brand"]'),
        wiki: mustFind('[data-fly-slot="wiki"]'),
        play: mustFind('[data-fly-slot="play"]'),
    };
    const pairs: [HTMLElement, HTMLElement][] = [
        [brand, slots.brand],
        [wiki, slots.wiki],
        [play, slots.play],
    ];
    const reduced = window.matchMedia("(prefers-reduced-motion: reduce)");

    // The travelling links carry both texts. "How to play" fades into "Wiki";
    // "Play in browser" loses its tail and stays "Play".
    const wikiName = wiki.textContent?.trim() ?? "";
    const guideName = slots.wiki.textContent?.trim() ?? "";
    const guideLabel = labelSpan("fly-from", guideName);
    guideLabel.setAttribute("aria-hidden", "true");
    wiki.replaceChildren(guideLabel, labelSpan("fly-to", wikiName));
    wiki.classList.add("flies--wiki");
    const playName = play.textContent?.trim() ?? "";
    const playLong = slots.play.textContent?.trim() ?? "";
    const playLabel = labelSpan("fly-label", playName);
    playLabel.append(labelSpan("fly-tail", playLong.slice(playName.length)));
    play.replaceChildren(playLabel);

    let stops: number[] = [0, 1];
    let flights: Flight[] = [];

    const draw = (): void => {
        const p = clamp01(window.scrollY / stops[1]);
        const bar = reduced.matches
            ? Number(p >= 0.6)
            : clamp01((p - 0.62) / 0.38);
        root.style.setProperty("--p", reduced.matches ? "0" : p.toFixed(4));
        root.style.setProperty("--bar", bar.toFixed(4));
        header.classList.toggle("is-away", bar === 0);
        root.classList.toggle("is-past-hero", !reduced.matches && p >= 0.25);
        if (flights.length > 0 && p < 0.5)
            wiki.setAttribute("aria-label", guideName);
        else wiki.removeAttribute("aria-label");
        for (const { link, from, to } of flights) {
            const at = (key: keyof Box): string =>
                `${lerp(from[key], to[key], p)}px`;
            link.style.left = at("x");
            link.style.top = at("y");
            link.style.width = at("width");
            link.style.height = at("height");
            link.style.fontSize = at("font");
            link.style.letterSpacing = at("spacing");
        }
        // The Play tip (webgpu.ts) opens above the link while it is low.
        const top = flights.length > 0 ? play.getBoundingClientRect().top : 0;
        play.classList.toggle("is-low", top > window.innerHeight / 2);
        root.style.setProperty("--play-top", `${top}px`);
    };

    const measure = (): void => {
        for (const { link, gap } of flights) {
            gap.remove();
            link.classList.remove("is-placed");
            link.removeAttribute("style");
        }
        const scrolled = window.scrollY;
        const end = root.scrollHeight - window.innerHeight;
        const headerHeight = header.offsetHeight;
        const slides = document.querySelectorAll(".landing-screen");
        stops = [0];
        slides.forEach((slide) => {
            const top = slide.getBoundingClientRect().top + scrolled;
            stops.push(Math.min(end, Math.round(top - headerHeight)));
        });
        root.classList.toggle("is-morph", !reduced.matches);
        flights = reduced.matches
            ? []
            : pairs.map(([link, slot]) => ({
                  link,
                  gap: labelSpan("fly-gap", ""),
                  from: boxOf(slot, scrolled),
                  to: boxOf(link, 0),
              }));
        for (const { link, gap, to } of flights) {
            gap.style.width = `${to.width}px`;
            gap.style.height = `${to.height}px`;
            link.before(gap);
            link.classList.add("is-placed");
        }
        draw();
    };

    // ---- one gesture, one slide ----
    let frame = 0;
    let quietUntil = 0;
    let previous: WheelSample = { time: -Infinity, size: 0 };
    const paged = (): boolean =>
        !reduced.matches &&
        window.innerWidth > 900 &&
        window.innerHeight >= 640;
    const stop = (): void => {
        cancelAnimationFrame(frame);
        frame = 0;
    };
    const jump = (top: number): void =>
        window.scrollTo({ top, behavior: "instant" });
    const glide = (to: number): void => {
        stop();
        const from = window.scrollY;
        if (Math.abs(from - to) < 1) return;
        if (reduced.matches) {
            jump(to);
            return;
        }
        const start = performance.now();
        // The morph needs a little longer to read than a plain slide change.
        const duration = Math.min(from, to) < stops[1] - TOLERANCE ? 850 : 650;
        const step = (now: number): void => {
            const t = clamp01((now - start) / duration);
            const eased =
                t < 0.5 ? 4 * t * t * t : 1 - Math.pow(2 - 2 * t, 3) / 2;
            jump(lerp(from, to, eased));
            if (t < 1) {
                frame = requestAnimationFrame(step);
            } else {
                frame = 0;
                quietUntil = now + 250;
            }
        };
        frame = requestAnimationFrame(step);
    };

    window.addEventListener(
        "wheel",
        (event) => {
            if (!paged() || event.ctrlKey || event.deltaY === 0) return;
            // The event's own time: a busy page handles events late, and that
            // delay must not look like a rest between two swipes.
            const current: WheelSample = {
                time: event.timeStamp,
                size: Math.abs(event.deltaY),
            };
            const fresh = startsGesture(previous, current, quietUntil);
            previous = current;
            if (frame !== 0) {
                event.preventDefault();
                return;
            }
            const target = slideTarget(
                stops,
                window.scrollY,
                event.deltaY,
                window.innerHeight
            );
            if (target === null) return;
            event.preventDefault();
            if (fresh) glide(target);
        },
        { passive: false }
    );
    window.addEventListener("keydown", (event) => {
        if (!paged() || event.altKey || event.ctrlKey || event.metaKey) return;
        const onControl = (event.target as Element).closest("a, button, video");
        if (event.key === " " && onControl) return;
        const directions: Partial<Record<string, number>> = {
            ArrowDown: 1,
            PageDown: 1,
            ArrowUp: -1,
            PageUp: -1,
            " ": event.shiftKey ? -1 : 1,
        };
        const direction = directions[event.key];
        if (direction === undefined) return;
        if (frame !== 0) {
            event.preventDefault();
            return;
        }
        const target = slideTarget(
            stops,
            window.scrollY,
            direction,
            window.innerHeight
        );
        if (target === null) return;
        event.preventDefault();
        glide(target);
    });
    // A press or a finger on the page takes over from a running glide.
    window.addEventListener("pointerdown", stop);

    mustFind(".hero__scroll").addEventListener("click", (event) => {
        event.preventDefault();
        glide(stops[1]);
        features.tabIndex = -1;
        features.focus({ preventScroll: true });
    });
    // site.ts already keeps this click from reloading the page.
    brand.addEventListener("click", () => glide(0));

    window.addEventListener("scroll", draw, { passive: true });
    window.addEventListener("resize", measure);
    window.addEventListener("load", measure);
    reduced.addEventListener("change", measure);
    void document.fonts.ready.then(measure);
    measure();
}
