// Drive the mock in an isolated headless Chromium over CDP; record proofs.
import { spawn } from "node:child_process";
import { readFileSync, writeFileSync, existsSync, mkdirSync } from "node:fs";

const [, , taskDir, outDir] = process.argv;
mkdirSync(outDir, { recursive: true });
const profile = "/tmp/claude-1000/sosmock/profile";
const env = { ...process.env }; delete env.DISPLAY; delete env.WAYLAND_DISPLAY;
const chrome = spawn("chromium", ["--headless=new", `--user-data-dir=${profile}`, "--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check", "--disable-gpu", "--hide-scrollbars", "--window-size=1920,1080", "about:blank"], { env, stdio: "ignore" });
writeFileSync("/tmp/claude-1000/sosmock/chrome.pid", String(chrome.pid));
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
async function open(p) { await S("Page.navigate", { url: "file://" + taskDir + "/" + p }); await new Promise(r => setTimeout(r, 1500)); }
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
const text = sel => ev(`(()=>{const e=document.querySelector(${JSON.stringify(sel)}); return e? e.innerText.replace(/\\s+/g,' ').trim() : null})()`);
const has = sel => ev(`!!document.querySelector(${JSON.stringify(sel)})`);
const drawer = () => ev(`document.getElementById('mockpanel').style.display='block'`);
const undrawer = () => ev(`document.getElementById('mockpanel').style.display='none'`);
const radio = (name, v) => click(`input[name=${name}][value=${v}]`);
const common = async page => {
  check(`${page}: font loaded`, await ev(`document.fonts.check('12px NovaIosevka')`));
  check(`${page}: no horizontal overflow at 1920`, await ev(`document.documentElement.scrollWidth<=1920`));
  check(`${page}: no shortcut gesture copy in screen`, !/double-click|shift\+click|dbl-click/i.test(await text("#screen")));
};
const st = () => ev(`(()=>{const m=__M(); return {scn:m.scn, credits:m.ship.credits, hold:{...m.ship.hold}, q:m.queue.map(e=>e.kind==='craft'?e.item+(e.owner?'@'+m.queue.find(j=>j.id===e.owner).code:'')+':'+e.done+'/'+e.n:e.code+':'+e.work+':'+(e.started?'run':waitOf(e))), lost:m.ship.sections.filter(x=>x.lost&&!x.removed).map(x=>x.code), removed:m.ship.sections.filter(x=>x.removed).map(x=>x.code), hp:Object.fromEntries(m.ship.sections.map(x=>[x.code,x.hp])), call:!!m.call}})()`);
const pick = code => click(`[data-testid=sect-${code}]`);
const btn = sel => ev(`(()=>{const b=document.querySelector(${JSON.stringify(sel)}); return b? {dis:b.disabled||b.classList.contains('dis'), title:b.title||''}:null})()`);
const actBtn = () => btn("[data-testid=act] [data-act]");
const remBtn = () => btn("[data-testid=act] [data-remove]");
const waitIn = sel => ev(`(()=>{const e=document.querySelector(${JSON.stringify(sel)}+' [data-wait]'); return e?e.dataset.wait:null})()`);
const fly = async n => { await drawer(); await click(`[data-fly='${n}']`); await undrawer(); };
try {
  // ================= B: Hull pane recovery
  await open("sos-recovery-led.html");
  await common("B");
  check("B ship view fills the main panel; no board, no damaged/missing list, no count summary", !(await has("#board")) && !/Damaged|Missing\s+\d|sections/.test(await text("#detail")) && (await ev(`document.querySelector('.hview').getBoundingClientRect().width`)) > 1400);
  const tones = await ev(`Object.fromEntries([...document.querySelectorAll('.sect')].map(e=>[e.dataset.pick,e.dataset.tone]))`);
  check("B tones: 100% green, under 100% yellow, 25% or less red, lost black", tones["HULL-1"] === "pristine" && tones["HULL-3"] === "damaged" && tones["CTRL-1"] === "damaged" && tones["PDC-1"] === "critical" && tones["DOCK-1"] === "missing" && tones["TRB-1"] === "missing", tones);
  check("B missing silhouettes fill black with a light outline", (await ev(`document.querySelector('[data-testid=sect-DOCK-1]').getAttribute('fill')`)) === "#000000");
  const dz = await text("[data-testid=distress]");
  check("B Distress: reasons, one total, full-width Call SOS; no missing list or bill lines", /^DISTRESS NO DRIVE NO PORT Total 1,115 cr Call SOS$/.test(dz), dz);
  check("B Call SOS spans the block", (await ev(`(()=>{const b=document.querySelector('[data-testid=call-sos]').getBoundingClientRect(), d=document.querySelector('[data-testid=distress]').getBoundingClientRect(); return b.width > d.width - 24})()`)));
  await hover("[data-testid=bill]");
  const hv = await text("[data-testid=hover]");
  check("B bill on hover: station, fee, three rebuilds, time", /Answers Kessler Yard Fee 200 cr Rebuild DOCK-1 412 cr Rebuild HULL-4 164 cr Rebuild TRB-1 339 cr Time 20 s/.test(hv) && await ev(`getComputedStyle(document.getElementById('hover')).display==='block'`), hv);
  await shot("b1-distress-hover");
  await hover("[data-testid=sect-HULL-1]");
  // DOCK-1: held, queued and uncraftable
  await pick("DOCK-1");
  const rc = await text("[data-testid=recipe]");
  const tiles = await ev(`Object.fromEntries([...document.querySelectorAll('[data-testid=recipe] .ins2 [data-part]')].map(e=>[e.dataset.part, e.className.replace('card','').trim()||'normal']))`);
  check("B DOCK-1 recipe tiles carry the required count only (x1, x2, x1)", rc === "Frame x1 Mechanism x2 Panel x1 80 cr DOCK-1 100%", rc);
  check("B DOCK-1 tiles: Frame held normal, Panel queued yellow, Mechanism uncraftable red", tiles.Frame === "normal" && tiles.Panel === "craftable" && tiles.Mechanism === "short", tiles);
  await hover("[data-testid=recipe] [data-part=Panel]");
  check("B hover on a short tile gives held and source", (await text("[data-testid=hover]")) === "Held 0 Queued 1", await text("[data-testid=hover]"));
  await hover("[data-testid=recipe] [data-part=Mechanism]");
  check("B hover on the red tile gives held and missing", (await text("[data-testid=hover]")) === "Held 0 Missing 2", await text("[data-testid=hover]"));
  await hover("[data-testid=sect-HULL-1]");
  const raw = await text("[data-testid=raw]");
  check("B DOCK-1 Raw: Iron plate missing 1, Graphite missing 1", /Iron plate 4 3 - 1/.test(raw) && /Graphite 2 1 - 1/.test(raw), raw);
  const r1 = await actBtn();
  check("B DOCK-1 Rebuild disabled; tooltip names the missing inputs", r1.dis && r1.title === "Missing: Iron plate, Graphite", r1);
  check("B detail order: action, recipe, Craft, Raw; queue at the foot", await ev(`(()=>{const p=document.querySelector('[data-testid=pick]'); const ids=[...p.querySelectorAll('[data-testid]')].map(e=>e.dataset.testid).filter(t=>['act','recipe','craft','raw'].includes(t)); const q=document.getElementById('queue').getBoundingClientRect(), d=document.getElementById('detail').getBoundingClientRect(); return ids.join()==='act,recipe,craft,raw' && q.top>=d.bottom-1})()`));
  await shot("b2-dock1-uncraftable");
  // CTRL-1: plates held, timed repair starts at once
  await pick("CTRL-1"); await click("[data-testid=act] [data-act]");
  let s = await st();
  check("B CTRL-1 Repair with a held plate starts at once (timed)", s.q.includes("CTRL-1:repair:run") && s.hold.HullPlate === 0, s.q);
  // TRB-1: held + queued + craft; only the deficit is queued
  await pick("TRB-1"); await click("[data-testid=act] [data-act]");
  s = await st();
  check("B TRB-1 Rebuild queues only the Nozzle deficit, behind the job; waits Parts", s.q.join() === "Panel:0/2,CTRL-1:repair:run,TRB-1:rebuild:Parts,Nozzle@TRB-1:0/1", s.q);
  check("B Nozzle inputs left the hold at queue time", s.hold.Ceramic === 0 && s.hold.Graphite === 0, s.hold);
  check("B TRB-1 detail: Parts chip, no second Rebuild (no double queue)", (await waitIn("[data-testid=act]")) === "Parts" && !(await has("[data-testid=act] [data-act]")));
  // HULL-4: Frame held, Panel already queued: nothing new to craft
  await pick("HULL-4"); await click("[data-testid=act] [data-act]");
  s = await st();
  check("B HULL-4 Rebuild counts the queued Panel: no new craft", s.q.join() === "Panel:0/2,CTRL-1:repair:run,TRB-1:rebuild:Parts,Nozzle@TRB-1:0/1,HULL-4:rebuild:Parts", s.q);
  // HULL-3: plates short, craftable
  await pick("HULL-3");
  const ht = await ev(`(()=>{const e=document.querySelector('[data-testid=recipe] [data-part=HullPlate]'); return [e.innerText.replace(/\\s+/g,' '), e.className]})()`);
  check("B HULL-3 repair tile: Hull plate x3, yellow (craftable shortage)", ht[0] === "Hull plate x3" && ht[1].includes("craftable"), ht);
  await shot("b3a-repair-tile");
  await click("[data-testid=act] [data-act]");
  s = await st();
  check("B HULL-3 Repair queues 3 Hull plates (the held plate went to CTRL-1)", s.q.slice(-2).join() === "HULL-3:repair:Parts,HullPlate@HULL-3:0/3" && s.hold.IronPlate === 0, s.q);
  await pick("PDC-1");
  const r2 = await actBtn();
  check("B PDC-1 (red) Repair disabled: no plates and no iron left", r2.dis && r2.title === "Missing: Iron plate", r2);
  await shot("b3-queued-jobs");
  await fly(10);
  s = await st();
  check("B 10 s: CTRL-1 repaired (green); the first Panel landed", s.hp["CTRL-1"] === 100 && !s.q.some(x => x.startsWith("CTRL-1")) && s.q[0] === "Panel:1/2", s);
  await fly(30);
  s = await st();
  check("B 40 s: crafts done; TRB-1 waits No mount, HULL-4 waits Dock, HULL-3 repair runs", s.q.join() === "TRB-1:rebuild:No mount,HULL-4:rebuild:Dock,HULL-3:repair:run", s.q);
  await pick("HULL-4");
  check("B HULL-4 detail shows Dock: parts held, no station", (await waitIn("[data-testid=act]")) === "Dock");
  await shot("b4-wait-dock");
  await drawer(); await radio("scn", "halden"); await undrawer();
  s = await st();
  check("B at Halden Rest: HULL-4 No service, TRB-1 No mount; nothing rebuilt", s.q.includes("HULL-4:rebuild:No service") && s.q.includes("TRB-1:rebuild:No mount") && s.lost.join() === "DOCK-1,HULL-4,TRB-1", s.q);
  await shot("b5-no-service");
  await drawer(); await radio("scn", "yard"); await undrawer();
  s = await st();
  check("B at Kessler Yard: HULL-4 then TRB-1 rebuild at once; 80 + 60 cr", s.lost.join() === "DOCK-1" && !s.q.some(x => x.includes("rebuild")) && s.credits === 1100, s);
  check("B docked: no Distress", !(await has("[data-testid=distress]")));
  await shot("b6-rebuilt-at-yard");
  // instant rebuild with held parts, no queue entry
  await drawer(); await radio("scn", "field"); await click("[data-reset='1']"); await undrawer();
  await fly(10); await fly(10);
  await drawer(); await radio("scn", "yard"); await undrawer();
  await pick("HULL-4"); await click("[data-testid=act] [data-act]");
  s = await st();
  check("B docked with parts held: Rebuild is instant, nothing queued", !s.lost.includes("HULL-4") && !s.q.some(x => x.startsWith("HULL-4")), s);
  // cancel a job: its crafts go, inputs come back
  await drawer(); await radio("scn", "field"); await click("[data-reset='1']"); await undrawer();
  await pick("TRB-1"); await click("[data-testid=act] [data-act]");
  const jid = await ev(`__M().queue.find(e=>e.kind==='job').id`);
  check("B a job's craft has no own Cancel", !(await has("[data-testid=queue-table] tr[style*='--d:1'] [data-cancel]")));
  await click(`[data-cancel='${jid}']`);
  s = await st();
  check("B Cancel TRB-1: its Nozzle craft goes; Ceramic 2 and Graphite 1 come back", s.q.join() === "Panel:0/2" && s.hold.Ceramic === 2 && s.hold.Graphite === 1, s);
  // Remove
  await pick("HULL-4");
  const rm = await remBtn();
  check("B HULL-4 Remove disabled while TRB-1 mounts on it (rule open)", rm.dis && rm.title === "TRB-1 mounts on it", rm);
  await shot("b7-remove-open");
  await pick("TRB-1"); await click("[data-testid=act] [data-remove]");
  s = await st();
  check("B Remove TRB-1: gone from the design, no refund", s.removed.join() === "TRB-1" && !(await has("[data-testid=sect-TRB-1]")) && s.credits === 1240 && s.hold.Frame === 2, s);
  check("B with no thruster in the design NO DRIVE clears; bill drops to DOCK-1 only", /^DISTRESS NO PORT Total 612 cr/.test(await text("[data-testid=distress]")), await text("[data-testid=distress]"));
  await pick("HULL-4");
  check("B HULL-4 Remove enabled once nothing mounts on it", !(await remBtn()).dis);
  // SOS
  await drawer(); await radio("scn", "field"); await click("[data-reset='1']"); await undrawer();
  await click("[data-testid=call-sos]");
  check("B SOS running: countdown and full-width Cancel SOS", /Kessler Yard 20 s Cancel SOS/.test(await text("[data-testid=distress]")));
  await fly(30);
  s = await st();
  check("B SOS answer: docked, nothing lost; two Panels landed in the call, so it paid 1,115 - 2 x 84 = 947", s.scn === "yard" && s.credits === 293 && s.lost.length === 0, s);
  await drawer(); await click("[data-reset='1']"); await radio("scn", "nostation"); await undrawer();
  check("B no station: NO STATION on a disabled Call SOS before any press; no total", (await text("[data-testid=sos-gate]")) === "NO STATION" && (await btn("[data-testid=call-sos]")).dis && !(await has("[data-testid=bill]")));
  await shot("b8-no-station");

  // ================= A: SOS on the HUD
  await open("sos-hud-led.html");
  await common("A");
  check("A no automatic broadcast option", !(await has("input[name=start]")));
  check("A Hit: no SOS cue yet; no lost-section notice line", !(await has("[data-testid=sos-obj]")) && (await text("[data-testid=notices]")) === "");
  await shot("a1-hit");
  await ev(`__mock.setStep(1)`);
  check("A Stranded: objective-style CALL SOS above the objective", (await text("[data-testid=objectives]")) === "Tab CALL SOS Deliver 6 Medkit to Halden Rest", await text("[data-testid=objectives]"));
  check("A Stranded: SOS mark on a threat-tone speed chip", (await text("[data-testid=sos-mark]")) === "SOS" && await ev(`document.querySelector('[data-testid=speed-chip]').classList.contains('threat')`));
  check("A no queue line or alert at the top", !(await has("[data-testid=hud-queue]")) && !(await has("#alert")));
  await shot("a2-stranded");
  await click("[data-testid=sos-obj]");
  check("A CALL SOS opens TAB Hull on the Distress block", (await ev(`__mock.step`)) === 2 && await ev(`document.getElementById('tab').style.display==='block'`) && /Total 1,115 cr/.test(await text("[data-testid=distress]")));
  await hover("[data-testid=bill]");
  check("A bill on hover in the pane", /Fee 200 cr/.test(await text("[data-testid=hover]")));
  await shot("a3-distress");
  await hover("[data-testid=sect-HULL-1]");
  await click("[data-testid=call-sos]");
  check("A Call SOS returns to flight; objective counts down; job ring", (await ev(`__mock.step`)) === 3 && /SOS KESSLER YARD 20 S/.test(await text("[data-testid=sos-obj]")) && await has("#speed .jobring"));
  await ev(`__mock.setStep(3)`); await shot("a4-calling");
  await ev(`__mock.setStep(4)`);
  check("A answered: current notice with the bill; DK; no SOS cue", (await text("[data-testid=notices]")) === "SOS ANSWERED: PAID 1,115 CR" && !(await has("[data-testid=sos-obj]")) && (await text("#speed .mark")) === "DK");
  await shot("a5-answered");
  await drawer(); await radio("out", "refused"); await undrawer();
  check("A refused: current notice; CALL SOS back", (await text("[data-testid=notices]")) === "SOS FAILED: NO ANSWER" && /CALL SOS/.test(await text("[data-testid=sos-obj]")));
  await drawer(); await radio("out", "nostation"); await undrawer();
  await ev(`__mock.setStep(1)`);
  check("A no station: objective says why before any press", (await text("[data-testid=sos-obj]")) === "Tab SOS NO STATION");
  await shot("a2c-no-station");
  await ev(`__mock.setStep(2)`);
  check("A no station: Distress has NO STATION on a disabled Call SOS", (await text("[data-testid=sos-gate]")) === "NO STATION");
  await drawer(); await radio("out", "answered"); await undrawer();
  await ev(`__mock.setStep(5)`);
  check("A Recovery after the answer: chain rebuilt, HULL-3 picked, Repair first", (await text("[data-testid=pick] .dhead")).startsWith("HULL-3") && await has("[data-testid=act] [data-act]"));
  await click("[data-testid=act] [data-act]");
  let a = await ev(`__M().queue.map(e=>e.kind==='craft'?e.item:e.code+':'+e.work).join()`);
  check("A Repair joins the one queue with its plate craft", a === "Panel,HULL-3:repair,HullPlate", a);
  await shot("a6-recovery");
  await drawer(); await click("[data-fly='10']"); await undrawer();
  check("A Flight: job ring on the speed chip; no queue line at the top", (await ev(`__mock.step`)) === 6 && await has("#speed .jobring") && !(await has("[data-testid=hud-queue]")));
  await shot("a7-flight");
} catch (e) { check("driver error: " + e.message, false); }
check("no page errors", pageErrs.length === 0, pageErrs);
writeFileSync(`${outDir}/results.txt`, results.join("\n") + `\n${results.length - fails}/${results.length} pass\n`);
console.log(results.join("\n")); console.log(`${results.length - fails}/${results.length} pass`);
ws.close(); process.kill(chrome.pid);
process.exit(fails ? 1 : 0);
