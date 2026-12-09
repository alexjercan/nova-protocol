// Drive the mock in an isolated headless Chromium over CDP; record proofs.
import { spawn } from "node:child_process";
import { readFileSync, writeFileSync, existsSync, mkdirSync } from "node:fs";

const [, , htmlPath, outDir] = process.argv;
mkdirSync(outDir, { recursive: true });
const profile = "/tmp/claude-1000/invmock/profile";
const env = { ...process.env }; delete env.DISPLAY; delete env.WAYLAND_DISPLAY;
const chrome = spawn("chromium", ["--headless=new", `--user-data-dir=${profile}`, "--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check", "--disable-gpu", "--hide-scrollbars", "--window-size=1920,1080", "about:blank"], { env, stdio: "ignore" });
writeFileSync("/tmp/claude-1000/invmock/chrome.pid", String(chrome.pid));
const portFile = `${profile}/DevToolsActivePort`;
for (let i = 0; i < 100 && !existsSync(portFile); i++) await new Promise(r => setTimeout(r, 100));
await new Promise(r => setTimeout(r, 200));
const [port, path] = readFileSync(portFile, "utf8").trim().split("\n");
const ws = new WebSocket(`ws://127.0.0.1:${port}${path}`);
await new Promise(r => ws.addEventListener("open", r, { once: true }));
let id = 0; const pending = new Map();
const pageErrs = [];
ws.addEventListener("message", e => { const m = JSON.parse(e.data); if (m.method === "Runtime.exceptionThrown") pageErrs.push(m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text); if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id); } });
const send = (method, params = {}, sessionId) => new Promise((res, rej) => { const i = ++id; pending.set(i, m => m.error ? rej(new Error(method + ": " + JSON.stringify(m.error))) : res(m.result)); ws.send(JSON.stringify({ id: i, method, params, sessionId })); });
const { targetId } = await send("Target.createTarget", { url: "about:blank" });
const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
const S = (m, p) => send(m, p, sessionId);
await S("Page.enable"); await S("Runtime.enable");
await S("Emulation.setDeviceMetricsOverride", { width: 1920, height: 1080, deviceScaleFactor: 1, mobile: false });
await S("Page.navigate", { url: "file://" + htmlPath });
await new Promise(r => setTimeout(r, 1500));
const ev = async expr => { const r = await S("Runtime.evaluate", { expression: expr, returnByValue: true, awaitPromise: true }); if (r.exceptionDetails) throw new Error(JSON.stringify(r.exceptionDetails)); return r.result.value; };
const sleep = ms => new Promise(r => setTimeout(r, ms));
const center = async sel => ev(`(()=>{const e=document.querySelector(${JSON.stringify(sel)}); if(!e) return null; const b=e.getBoundingClientRect(); return [b.left+Math.min(60,b.width/2), b.top+b.height/2];})()`);
async function mouse(type, x, y, extra = {}) { await S("Input.dispatchMouseEvent", { type, x, y, button: "left", ...extra }); }
async function hover(sel) { const c = await center(sel); if (!c) throw new Error("no " + sel); await mouse("mouseMoved", c[0], c[1], { button: "none" }); await sleep(80); }
async function click(sel, { shift = false, count = 1 } = {}) {
  const c = await center(sel); if (!c) throw new Error("no " + sel);
  const modifiers = shift ? 8 : 0;
  await mouse("mouseMoved", c[0], c[1], { button: "none", modifiers });
  for (let k = 1; k <= count; k++) { await mouse("mousePressed", c[0], c[1], { clickCount: k, modifiers }); await mouse("mouseReleased", c[0], c[1], { clickCount: k, modifiers }); await sleep(60); }
  await sleep(120);
}
async function shot(name) { const { data } = await S("Page.captureScreenshot", { format: "png", clip: { x: 0, y: 0, width: 1920, height: 1080, scale: 1 } }); writeFileSync(`${outDir}/${name}.png`, Buffer.from(data, "base64")); }
const results = []; let fails = 0;
function check(name, ok, got) { results.push(`${ok ? "PASS" : "FAIL"} ${name}${got !== undefined ? "  got=" + JSON.stringify(got) : ""}`); if (!ok) fails++; }
const st = () => ev(`(()=>{const s=__S(); return {hold:{...s.ship.hold}, credits:s.credits, q:s.queue.map(q=>q.recipe+':'+q.done+'/'+q.batches+':'+q.prog.toFixed(1)), sel:s.sel, scn:s.scenario, km:{...s.kessler.market}, hh:{...s.halden.hold}}})()`);
const text = sel => ev(`(()=>{const e=document.querySelector(${JSON.stringify(sel)}); return e? e.innerText : null})()`);
const row = (side, id) => `.row[data-side="${side}"][data-id="${id}"]`;
const countOf = async (side, id) => text(`${row(side, id)} [data-testid=count]`);

try {
  check("font loaded", await ev(`document.fonts.check('12px NovaIosevka')`));
  check("no horizontal overflow at 1920", await ev(`document.documentElement.scrollWidth<=1920`));
  let s0 = await st();
  check("initial: one Inventory tab, no Items/Craft switch", (await ev(`[...document.querySelectorAll('#main .btn')].filter(b=>/^(Items|Craft)$/.test(b.innerText.trim())).length`)) === 0);
  const widths = await ev(`['col-own','col-target','col-craft'].map(i=>Math.round(document.getElementById(i).getBoundingClientRect().width))`);
  check("three equal columns", widths[0] === widths[1] && widths[1] === widths[2], widths);
  check("initial detail = hold summary", (await ev(`document.getElementById('detail').dataset.mode`)) === "hold");
  check("initial site chip SHIP", (await text("[data-testid=site-chip]")) === "SHIP");
  check("initial queue shows 3 steps", (await ev(`document.querySelectorAll('#queue .qrow').length`)) === 3);
  check("own row shows name + xN only", (await text(row("own", "HullPlate"))).replace(/\s+/g, " ").trim() === "Hull plate x10", await text(row("own", "HullPlate")));
  await shot("01-initial-remote");

  await hover(row("own", "HullPlate"));
  const h1 = await text("[data-testid=hover]");
  check("own hover: Weight 100 kg, Value 300 cr", /Weight\s*100 kg/.test(h1) && /Value\s*300 cr/.test(h1), h1);
  await shot("02-hover-own");

  await click(row("own", "HullPlate"));
  check("click own row -> own detail", (await ev(`document.getElementById('detail').dataset.mode`)) === "own");
  check("undocked own verb = Jettison", (await text("[data-testid=verb]")) === "Jettison");
  await sleep(600);
  await click(row("own", "HullPlate"), { count: 2 });
  s0 = await st();
  check("double-click own row does not move items", s0.hold.HullPlate === 10, s0.hold.HullPlate);
  check("double-click leaves own row selected", s0.sel && s0.sel.id === "HullPlate");
  await shot("03-own-selected-jettison");
  await click("#rows-own", {}); // lands under the rows: center x, mid height of the empty list area
  check("click under rows clears the pick", (await ev(`document.getElementById('detail').dataset.mode`)) === "hold");

  await click(row("target", "Medkit"));
  check("read-only target row: no verb", (await ev(`!document.querySelector('[data-testid=verb]')`)));
  check("read-only target detail: no explanatory copy", !/reads only|not docked/i.test(await text("[data-testid=detail]")), await text("[data-testid=detail]"));
  check("READ ONLY chip kept", (await text("#target-right")) === "READ ONLY", await text("#target-right"));
  check("craft column head has no shortcut copy", (await text("#craft-right")) === "", await text("#craft-right"));
  await click(row("target", "Medkit"), { count: 2 });
  check("double-click target row does not move items", (await st()).hh.Medkit === 19);

  await hover(row("craft", "base/ceramic"));
  const h2 = await text("[data-testid=hover]");
  check("craft hover: no shortcut copy", !/click/i.test(h2), h2);
  check("craft hover: recipe, time, tier, cost", /Stone ore x2/.test(h2) && /Water x1/.test(h2) && /Time\s*8 s/.test(h2) && /T1/.test(h2) && /Cost/.test(h2), h2);
  await shot("04-hover-craft");

  await click(row("craft", "base/ceramic"));
  check("click craft row -> craft detail", (await ev(`document.getElementById('detail').dataset.mode`)) === "craft");
  const raw = await text("[data-testid=raw]");
  check("craft detail has RAW table and chain", /Need/.test(raw) && (await ev(`document.querySelectorAll('[data-testid=chain] .step').length`)) >= 1, raw);
  check("craft detail has Craft button", (await text("[data-testid=craft-button]")) === "Craft");
  const cerBefore = await countOf("craft", "base/ceramic");
  await shot("05-craft-selected");

  const q0 = (await st()).q.length, stone0 = (await st()).hold.StoneOre;
  await click(row("craft", "base/ceramic"), { count: 2 });
  let s1 = await st();
  check("double-click craft queues one Ceramic chain", s1.q.length > q0 && s1.q.some(q => q.startsWith("base/ceramic:0/1")), s1.q);
  check("double-click craft takes inputs (Stone ore -2)", s1.hold.StoneOre === stone0 - 2, [stone0, s1.hold.StoneOre]);
  check("craftable count drops after queue", (await countOf("craft", "base/ceramic")) !== cerBefore, [cerBefore, await countOf("craft", "base/ceramic")]);

  const waterMax = await countOf("craft", "base/water");
  await click(row("craft", "base/water"), { shift: true });
  s1 = await st();
  check("shift+click queues max Water", s1.q.some(q => q === `base/water:0/${waterMax.slice(1)}:0.0`), [waterMax, s1.q]);
  check("after max, Water reads x0", (await countOf("craft", "base/water")) === "x0");
  await shot("06-queued");

  const q1 = (await st()).q.length;
  await click(row("craft", "base/water"), { count: 2 });
  check("double-click x0 craft row refuses (queue unchanged)", (await st()).q.length === q1);
  await click(row("craft", "base/water"), { shift: true });
  check("shift+click x0 craft row refuses", (await st()).q.length === q1);

  const p0 = (await st()).q[0];
  await click("#mockbtn"); await click("[data-testid=fly]");
  check("Fly 5 s advances the shared queue", (await st()).q[0] !== p0, [p0, (await st()).q[0]]);
  await shot("07-mock-drawer-fly");
  await click("#mockbtn");

  // trader
  await click("#mockbtn"); await click('input[value=trader]'); await click("#mockbtn");
  check("trader: site chip STATION T2", (await text("[data-testid=site-chip]")) === "STATION T2");
  check("trader: station recipe Steel listed", !!(await ev(`document.querySelector('${row("craft", "base/steel")}')`)));
  await click(row("own", "HullPlate"));
  check("trader: own verb Sell", (await text("[data-testid=verb]")) === "Sell");
  const c0 = (await st()).credits, hp0 = (await st()).hold.HullPlate;
  await shot("08-trader-sell");
  await click("[data-testid=verb]");
  const s2 = await st();
  check("Sell moves 1 and pays", s2.hold.HullPlate === hp0 - 1 && s2.credits > c0, [hp0, s2.hold.HullPlate, c0, s2.credits]);
  await hover(row("target", "StoneOre"));
  const h3 = await text("[data-testid=hover]");
  check("trader target hover: Weight, Price, vs Ref", /Weight\s*1,200 kg/.test(h3) && /Price\s*4 cr/.test(h3) && /vs Ref/.test(h3), h3);
  await click(row("target", "StoneOre"));
  check("trader: target verb Buy", (await text("[data-testid=verb]")) === "Buy");
  await shot("09-trader-buy");
  await click(row("craft", "base/steel"));
  check("trader: craft RAW shows Buy column", /Buy/.test(await text("[data-testid=raw]")));
  await shot("10-trader-craft-steel");

  // owned
  await click("#mockbtn"); await click('input[value=owned]'); await click("#mockbtn");
  await click(row("own", "Panel"));
  check("owned: own verb Give", (await text("[data-testid=verb]")) === "Give");
  await click(row("target", "Medkit"));
  check("owned: target verb Take", (await text("[data-testid=verb]")) === "Take");
  await shot("11-owned-take");

  // none
  await click("#mockbtn"); await click('input[value=none]'); await click("#mockbtn");
  check("no target: empty state shown", !!(await ev(`document.querySelector('[data-testid=no-target]')`)));
  check("no target: empty state is concise", (await text("[data-testid=no-target]")) === "No target.", await text("[data-testid=no-target]"));
  check("queue has no clock explanation", !/clock held/i.test(await text("[data-testid=queue]")), await text("[data-testid=queue]"));
  check("no target: craft still listed", (await ev(`document.querySelectorAll('#rows-craft .row').length`)) > 0);
  check("no target: queue still shown", (await ev(`document.querySelectorAll('#queue .qrow').length`)) > 0);
  await click(row("own", "PdcRound"));
  check("no target: own verb Jettison", (await text("[data-testid=verb]")) === "Jettison");
  const pdcW = await ev(`[...document.querySelectorAll('#detail .kvrow')].map(r=>r.innerText.replace(/\\s+/g,' ')).find(t=>t.startsWith('Each'))`);
  check("sub-kg mass shows decimals (PDC Each 0.2 kg)", pdcW === "Each 0.2 kg", pdcW);
  await shot("12-no-target");
  const pdc0 = (await st()).hold.PdcRound;
  await click("[data-testid=verb]");
  check("no target: Jettison moves 1 off the ship", (await st()).hold.PdcRound === pdc0 - 1, [pdc0, (await st()).hold.PdcRound]);

  // filter
  await click('[data-filter="Material"]');
  const cats = await ev(`[...document.querySelectorAll('#cols .row')].map(r=>r.dataset.side+':'+r.dataset.id)`);
  check("filter applies to all three lists", cats.every(c => /craft:base\/(ceramic|graphite|iron_plate|water|silicon)$|:(Water|Graphite|IronPlate|Ceramic|Silicon|Steel|CarbonFibre)$/.test(c)), cats);
  await shot("13-filter-material");
  check("no shortcut or explanatory copy anywhere in game screen", !/Dbl-click|Double-click|Shift\+click|reads only|clock held|offer Jettison/i.test(await ev(`[...document.querySelectorAll('#screen > :not(#mockpanel):not(#mockbtn)')].map(e=>e.innerText).join(' ')`)));
  const errs = pageErrs;
  check("no page errors", errs.length === 0, errs);
} catch (e) { results.push("ERROR " + e.stack); fails++; }
writeFileSync(`${outDir}/results.txt`, results.join("\n") + `\n${fails ? "FAILED " + fails : "ALL PASS"}\n`);
console.log(results.join("\n")); console.log(fails ? `FAILED ${fails}` : "ALL PASS");
ws.close(); process.kill(chrome.pid, "SIGTERM");
