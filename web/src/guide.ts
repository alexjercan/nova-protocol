// The two small widgets of How to Play. A guide page places one with
// `<div data-guide="ruler"></div>`; the words beside it carry the same facts, so
// a reader without JavaScript misses only the toy.
type Mount = (host: HTMLElement, base: string) => void;

const GUIDES: Record<string, Mount> = {
    ruler: mountRuler,
    message: mountMessage,
};

export function initGuide(base: string): void {
    document.querySelectorAll<HTMLElement>("[data-guide]").forEach((host) => {
        const mount = GUIDES[host.dataset.guide ?? ""];
        if (mount) mount(host, base);
        else console.error(`guide: unknown "${host.dataset.guide}"`);
    });
}

function part<T extends HTMLElement>(host: HTMLElement, name: string): T {
    return host.querySelector<T>(`[data-part="${name}"]`);
}

// One block of a ship is 10 m; the pass time is at a steady 30 m/s.
const BLOCK_M = 10;
const PASS_SPEED = 30;

function mountRuler(host: HTMLElement): void {
    host.classList.add("widget");
    host.innerHTML = `
        <span class="widget__tag">Ruler</span>
        <p class="widget__title">Ship length in blocks and meters</p>
        <div class="widget__plot"><div class="guide-blocks" data-part="blocks" aria-hidden="true"></div></div>
        <div class="widget__controls"><label class="widget__control">
            <span>Length: <span class="widget__value" data-part="count"></span></span>
            <input class="widget__slider" data-part="slider" type="range" min="1" max="24" value="8" aria-label="Ship length in blocks" />
        </label></div>
        <div class="widget__stats">
            <span>Length <b data-part="meters"></b></span>
            <span>Time to pass at ${PASS_SPEED} m/s <b data-part="time"></b></span>
        </div>`;
    const slider = part<HTMLInputElement>(host, "slider");
    const draw = (): void => {
        const n = Number(slider.value);
        part(host, "blocks").innerHTML = "<i></i>".repeat(n);
        part(host, "count").textContent =
            `${n} ${n === 1 ? "block" : "blocks"}`;
        part(host, "meters").textContent = `${n * BLOCK_M} m`;
        part(host, "time").textContent =
            `${((n * BLOCK_M) / PASS_SPEED).toFixed(1)} s`;
    };
    slider.addEventListener("input", draw);
    draw();
}

const MESSAGES = [
    "Incoming radio messages appear in this box.",
    "The next message appears automatically after a short reading pause.",
    "Press Enter to skip the wait and show the next message.",
];
// The game's own pace (nova_hud comms_panel.rs): a base and a time per word, but
// never less than the minimum. Letters type out at a fixed rate.
const READ_BASE_S = 2.2;
const READ_WORD_S = 0.38;
const READ_MIN_S = 4;
const LETTERS_PER_S = 45;

function mountMessage(host: HTMLElement, base: string): void {
    host.classList.add("guide-message");
    host.innerHTML = `
        <img src="${base}assets/portraits/range-control.png" alt="The face of Range Control" />
        <div>
            <p class="guide-message__who">RANGE CONTROL</p>
            <p class="guide-message__text" data-part="text"></p>
            <div class="guide-message__foot">
                <span class="guide-message__bar"><i data-part="bar"></i></span>
                <span data-part="more"></span>
                <button type="button" class="guide-message__next"><kbd>Enter</kbd> <span data-part="label"></span></button>
            </div>
        </div>`;
    const text = part(host, "text");
    const bar = part(host, "bar");
    const still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    let running = false;
    let index = 0;
    let letters = 0;
    let elapsed = 0;
    let last = 0;

    const labels = (): void => {
        const left = MESSAGES.length - 1 - index;
        part(host, "more").textContent = running && left ? `${left} MORE` : "";
        part(host, "label").textContent = running ? "NEXT" : "PLAY";
    };
    const start = (i: number): void => {
        index = i;
        elapsed = 0;
        letters = still ? MESSAGES[i].length : 0;
        text.textContent = MESSAGES[i].slice(0, letters);
        labels();
    };
    const stop = (): void => {
        running = false;
        index = 0;
        text.textContent = MESSAGES[0];
        bar.style.width = "100%";
        labels();
    };
    const advance = (): void => {
        if (index < MESSAGES.length - 1) start(index + 1);
        else stop();
    };
    const tick = (now: number): void => {
        if (!running) return;
        const dt = Math.min(0.1, (now - last) / 1000);
        last = now;
        const message = MESSAGES[index];
        letters = Math.min(message.length, letters + dt * LETTERS_PER_S);
        text.textContent = message.slice(0, Math.floor(letters));
        elapsed += dt;
        const words = message.split(" ").length;
        const total = Math.max(READ_MIN_S, READ_BASE_S + READ_WORD_S * words);
        bar.style.width = `${Math.max(0, 100 - (elapsed / total) * 100)}%`;
        if (elapsed >= total) advance();
        requestAnimationFrame(tick);
    };
    host.querySelector("button")?.addEventListener("click", () => {
        if (!running) {
            running = true;
            last = performance.now();
            start(0);
            requestAnimationFrame(tick);
        } else if (letters < MESSAGES[index].length) {
            // The first press completes the message, the next one moves on.
            letters = MESSAGES[index].length;
        } else advance();
    });
    stop();
}
