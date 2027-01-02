/** Run with node web/generate-wiki-data.mjs. Use --check to detect stale tables. */
import { readFileSync, writeFileSync } from "node:fs";
import { researchTreeLayout } from "./research-tree-layout.mjs";

const root = new URL("../", import.meta.url);
const read = (path) => readFileSync(new URL(path, root), "utf8");
const base = (family) => read(`assets/base/${family}/base.nova`);

function required(match, context) {
    if (!match) throw new Error(`Missing or unsupported ${context}`);
    return match;
}

// Generated base .nova uses unindented declaration headers and closing braces.
// The indented members are read only by the catalog that owns their schema.
function declarations(source, keyword) {
    const pattern = new RegExp(
        `^${keyword} ([^\\s]+) \\{\\n([\\s\\S]*?)^\\}\\s*$`,
        "gm"
    );
    const records = new Map(
        [...source.matchAll(pattern)].map(([, id, body]) => [id, body])
    );
    const headers = [...source.matchAll(new RegExp(`^${keyword} `, "gm"))];
    if (!records.size || records.size !== headers.length)
        throw new Error(`Incomplete or duplicate ${keyword} declarations`);
    return records;
}

function field(body, key) {
    return required(
        body.match(new RegExp(`^ +${key} = ([^\\n]+)`, "m")),
        key
    )[1].replace(/,$/, "");
}

const name = (body) => JSON.parse(field(body, "name"));
const short = (id) => id.replace(/^base\//, "");
const words = (value) => value.replaceAll("_", " ");
const title = (value) => value[0].toUpperCase() + words(value.slice(1));
const cell = (value) => String(value).replaceAll("|", "\\|");

function table(headers, rows, filter) {
    const row = (cells) => `| ${cells.map(cell).join(" | ")} |`;
    const markup = [
        row(headers),
        row(headers.map(() => "---")),
        ...rows.map(({ cells }) => row(cells)),
    ].join("\n");
    if (!filter) return markup;
    return [
        `<div class="table-filter" data-filter="${filter}" data-filter-hide>`,
        "",
        markup,
        "",
        "</div>",
    ].join("\n");
}

function entries(body, pattern, context) {
    return body
        .trim()
        .split("\n")
        .filter((line) => line.trim())
        .map((line) =>
            required(line.trim().match(pattern), `${context}: ${line}`)
        );
}

function block(body, key) {
    return required(
        body.match(new RegExp(`^  ${key} \\{\\n([\\s\\S]*?)^  \\}`, "m")),
        key
    )[1];
}

const items = declarations(base("items"), "item");
const sections = declarations(base("sections"), "section");
const recipes = declarations(base("recipes"), "recipe");
const research = declarations(base("research"), "research");
const itemName = (id) => name(required(items.get(id), id));
const sectionName = (id) => name(required(sections.get(id), id));

const outputs = new Map(
    [...recipes].map(([id, body]) => [
        id,
        entries(block(body, "outputs"), /^(item|section) (\S+) = (\d+)$/, id),
    ])
);
// A section that no recipe makes: a broken part, or a part of a prop.
const buildable = new Set(
    [...outputs.values()]
        .flat()
        .filter(([, kind]) => kind === "section")
        .map(([, , id]) => id)
);
const repeatRates = new Map(
    [...research]
        .filter(([, body]) => /^  repeats = true$/m.test(body))
        .map(([id, body]) => [
            id,
            Number(
                required(
                    field(body, "repeat_scale").match(
                        /^1 \+ ([\d.]+) \* level$/
                    ),
                    id
                )[1]
            ),
        ])
);
const rates = [...new Set(repeatRates.values())];
const repeatExplanation =
    rates.length === 1
        ? `Each level after level 1 adds ${rates[0] * 100}% of the level 1 cost for each pack type. The game rounds each pack quantity up and keeps the same time per pack. For example, research that costs 30 packs at level 1 costs ${[0, 1, 2].map((level) => Math.ceil(30 * (1 + rates[0] * level))).join(", ")} packs across the first three levels.`
        : "Each infinite research lists how much of its level 1 cost it adds per level. The game rounds each pack quantity up and keeps the same time per pack.";

const kinds = {
    hull: "Hull",
    controller: "Controller",
    thruster: "Thruster",
    turret: "Turret",
    torpedo: "Torpedo bay",
    railgun: "Railgun",
    docking: "Docking",
    cargo_intake: "Cargo intake",
    mining: "Mining beam",
};
function signature(kind, id, body) {
    const get = (key) => field(body, key);
    switch (kind) {
        case "hull":
            return buildable.has(id) ? "Structure" : "Not buildable";
        case "controller":
            return `${get("torque")} torque`;
        case "thruster":
            return `${get("magnitude")} thrust`;
        case "turret": {
            const rates = [...get("muzzles").matchAll(/rpm = (\d+)/g)].map(
                (match) => `${Number(match[1]) / 60}/s`
            );
            required(rates.length, "muzzle rate");
            return `${get("damage")} ${get("damage_type")} per hit; ${rates.join(" + ")}`;
        }
        case "torpedo":
            return `${get("blast_damage")} blast / ${get("blast_radius_m")} m; ${get("acceleration_mps2")} m/s² acceleration`;
        case "railgun":
            return `${get("damage")} pierce / ${get("power")} power; ${get("charge")} charge`;
        case "docking":
            return `${get("capture_radius_m")} m gap / ${get("capture_angle_deg")}° / ${get("max_speed_mps")} m/s`;
        case "cargo_intake":
            return `${get("reach_m")} m pull / ${get("capture_gap_m")} m capture`;
        case "mining":
            return `${get("range_m")} m; one pulse per ${get("pulse_interval")}`;
        default:
            throw new Error(`Unknown section kind ${kind}`);
    }
}
const sectionRows = [...sections]
    .map(([id, body]) => {
        const kind = required(field(body, "kind").match(/^(\w+)\(/), id)[1];
        const dimensions = required(
            field(body, "collider").match(/^cuboid\((.*)\)$/),
            id
        )[1].split(", ");
        const mass = dimensions.reduce(
            (product, side) => product * Number(side),
            Number(field(body, "density"))
        );
        return {
            group: kind,
            cells: [
                name(body),
                required(kinds[kind], kind),
                field(body, "integrity"),
                `${dimensions.join(" × ")} / ${mass} t`,
                signature(kind, id, body),
            ],
        };
    })
    .sort(
        (a, b) =>
            Object.keys(kinds).indexOf(a.group) -
            Object.keys(kinds).indexOf(b.group)
    );

const rocks = base("asteroids");
const rockCargo = declarations(rocks, "cargo");
const rockYields = new Map(
    [
        ...rocks.matchAll(
            /filter asteroid\(id = ([^)]+)\)\n\s*spawn_canister\(cargo = ([^)]+)\)/g
        ),
    ].map(([, rock, cargo]) => [rock, cargo])
);
const bundle = read("assets/base/base.bundle.nova");
const beltWeights = new Map(
    [
        ...bundle.matchAll(
            /design\s*=\s*"(base\/[^"]+)"[^}]+?belt_weight\s*=\s*(\d+)/g
        ),
    ].map(([, id, weight]) => [id, weight])
);
const asteroidRows = [...declarations(rocks, "asteroid")].map(([id, body]) => {
    const cargo = rockYields.get(id);
    return {
        cells: [
            title(short(id)),
            title(field(body, "kind")),
            cargo
                ? [
                      ...required(rockCargo.get(cargo), cargo).matchAll(
                          /item = (\S+), qty = (\d+)/g
                      ),
                  ]
                      .map(([, item, qty]) => `${qty} × ${itemName(item)}`)
                      .join("; ")
                : "None",
            beltWeights.get(id) ?? "Outside pool",
        ],
    };
});

const repairs = base("repairs");
const plate = required(
    declarations(repairs, "hull_repair").get("*"),
    "default hull repair"
);
const [, kit, quantity, health, duration] = required(
    repairs.match(
        /consume_item\(([^,]+), (\d+)\)\n\s*repair_section\(target = most_damaged, health = (\d+), duration = ([\d.]+s)\)/
    ),
    "repair kit rule"
);
const repairRows = [
    {
        cells: [
            "Hull repair",
            `1 × ${itemName(field(plate, "item"))}`,
            field(plate, "health"),
            field(plate, "duration"),
        ],
    },
    {
        cells: [
            "Inventory repair",
            `${quantity} × ${itemName(kit)}`,
            health,
            duration,
        ],
    },
];

const commandSource = read("crates/nova_command/src/commands.rs");
const commands = [
    ...commandSource.matchAll(
        /^        usage:\s*("(?:\\.|[^"\\])*"),\s*summary:\s*("(?:\\.|[^"\\])*"),\s*class: CommandClass::(\w+),/gm
    ),
].map(([, usage, summary, category]) => ({
    usage: JSON.parse(usage),
    summary: JSON.parse(summary),
    category,
}));
if (
    commands.length !==
        [...commandSource.matchAll(/^        usage:/gm)].length ||
    new Set(commands.map(({ usage }) => usage)).size !== commands.length
)
    throw new Error("Incomplete or duplicate command specifications");

const check = process.argv.includes("--check");
const changed = new Map();
function update(page, blocks) {
    const path = `web/src/wiki/${page}.md`;
    const old = read(path);
    let next = old;
    for (const [region, content] of Object.entries(blocks)) {
        const pattern = new RegExp(
            `(<!-- wiki-data:${region} -->\\n)[\\s\\S]*?(\\n<!-- /wiki-data:${region} -->)`
        );
        required(next.match(pattern), `${page}/${region} markers`);
        next = next.replace(
            pattern,
            (_, open, close) =>
                open +
                "<!-- Generated by web/generate-wiki-data.mjs -->\n\n" +
                content +
                close
        );
    }
    if (next !== old) changed.set(path, next);
}

update("research", { repeat: repeatExplanation });
update("sections", {
    variants: table(
        [
            "Variant",
            "Section",
            "Integrity",
            "Size in cells / mass",
            "Main stats",
        ],
        sectionRows,
        "Section"
    ),
});

// The item catalog of /wiki/items/. Every entry is a <details>, so it opens
// without JavaScript; src/item-catalog.ts shows the open one beside the list.
// The markup has no empty line, because markdown ends an HTML block there.
const itemCategories = {
    raw: "Raw",
    material: "Material",
    repair: "Repair",
    medical: "Medical",
    parts: "Parts",
    ammo: "Ammo",
    food: "Food",
    contraband: "Contraband",
    research: "Research",
};
// Links to the old Crafting page redirect to Items with these anchors.
const craftingAnchors = {
    material: "materials",
    repair: "supply",
    parts: "parts",
    research: "research",
};
const sectionIcons = {
    hull: "hull",
    controller: "controller",
    thruster: "thruster",
    turret: "weapon",
    torpedo: "weapon",
    railgun: "weapon",
    docking: "docking",
    cargo_intake: "cargo",
    mining: "mining",
};
const html = (value) =>
    String(value)
        .replaceAll("&", "&amp;")
        .replaceAll("<", "&lt;")
        .replaceAll('"', "&quot;");
const slug = (id) =>
    short(id)
        .replace(/(?<=[a-z])(?=[A-Z])/g, "-")
        .replaceAll("_", "-")
        .toLowerCase();
const icon = (symbol, tone = symbol) =>
    `<svg class="game-icon is-${tone}" width="16" height="16" aria-hidden="true"><use href="../../assets/icons/game.svg#${symbol}"/></svg>`;

const sectionKind = (id) =>
    required(field(sections.get(id), "kind").match(/^(\w+)\(/), id)[1];
// Each research pack has its own color.
const packIds = [
    "base/ResearchPack",
    "base/AdvancedResearchPack",
    "base/ExpertResearchPack",
];
const catalog = new Map();
for (const [id, body] of items) {
    const category = field(body, "category");
    const price = field(body, "target_price_cr");
    catalog.set(id, {
        type: "item",
        group: category,
        label: required(itemCategories[category], category),
        symbol: category,
        tone: packIds.includes(id) ? slug(id) : category,
        name: name(body),
        about: JSON.parse(field(body, "description")),
        price,
        facts: [
            ["Weight", `${Number(field(body, "mass_g")) / 1000} kg`],
            ["Base price", `${price} cr`],
        ],
    });
}
for (const [id, body] of sections) {
    const kind = sectionKind(id);
    const mass = required(
        field(body, "collider").match(/^cuboid\((.*)\)$/),
        id
    )[1]
        .split(", ")
        .reduce(
            (product, side) => product * Number(side),
            Number(field(body, "density"))
        );
    catalog.set(id, {
        type: "section",
        group: kind,
        label: required(kinds[kind], kind),
        symbol: required(sectionIcons[kind], kind),
        name: name(body),
        about: JSON.parse(field(body, "description")),
        facts: [
            ["Integrity", field(body, "integrity")],
            ["Weight", `${Number(mass.toFixed(3))} t`],
        ],
    });
}
for (const [id, body] of recipes) {
    const [[, type, output, count], ...others] = outputs.get(id);
    const entry = required(catalog.get(output), output);
    if (others.length || entry.recipe || entry.type !== type)
        throw new Error(`The item catalog shows one recipe per item: ${id}`);
    entry.recipe = {
        count,
        inputs: entries(block(body, "inputs"), /^(\S+) = (\d+)$/, id).map(
            ([, input, quantity]) => ({ id: input, quantity })
        ),
        time:
            type === "section"
                ? "When placed"
                : field(body, "duration").replace(/s$/, " s"),
        research: [...research]
            .filter(([, node]) => node.includes(`unlock_recipe(${id})`))
            .map(([node]) => node),
    };
}
const slugs = new Set([...catalog.keys()].map(slug));
if (slugs.size !== catalog.size) throw new Error("Two items share one address");

function catalogCard(id, entry) {
    const link = (target, text) =>
        `<a href="#${slug(target)}">${icon(catalog.get(target).symbol, catalog.get(target).tone)}<span>${text}</span></a>`;
    const lines = [
        `<div class="item-card__head">${icon(entry.symbol, entry.tone)}<strong>${html(entry.name)}</strong><span class="is-${entry.symbol}">${entry.label}</span></div>`,
        `<p>${html(entry.about)}</p>`,
        `<dl>${entry.facts.map(([key, value]) => `<div><dt>${key}</dt><dd>${value}</dd></div>`).join("")}</dl>`,
    ];
    if (entry.recipe) {
        const { inputs, time, count, research: unlocks } = entry.recipe;
        lines.push(
            '<p class="item-card__label">Recipe</p>',
            '<div class="item-card__recipe">',
            `<div>${inputs.map((input) => link(input.id, `${input.quantity} × ${html(required(catalog.get(input.id), input.id).name)}`)).join("")}</div>`,
            `<span class="item-card__time"><span>${time}</span></span>`,
            `<span class="item-card__out">${icon(entry.symbol, entry.tone)}<span>${count} × ${html(entry.name)}</span></span>`,
            "</div>"
        );
        if (unlocks.length)
            lines.push(
                `<dl><div><dt>Unlocked by research</dt><dd>${unlocks.map((unlock) => `<a href="../research-nodes/#${slug(unlock)}">${html(name(research.get(unlock)))}</a>`).join(" or ")}</dd></div></dl>`
            );
    }
    const uses = [...catalog].filter(([, user]) =>
        user.recipe?.inputs.some((input) => input.id === id)
    );
    if (uses.length) {
        const links = uses
            .filter(([, user]) => user.type === "item")
            .map(([user, { name: label }]) => link(user, html(label)));
        const count = uses.length - links.length;
        if (count)
            links.push(
                `<a href="#ship-sections">${icon("hull")}<span>${count} ship section${count > 1 ? "s" : ""}</span></a>`
            );
        lines.push(
            '<p class="item-card__label">Used in</p>',
            `<div class="item-card__uses">${links.join("")}</div>`
        );
    }
    return lines.join("\n");
}
function catalogGroup(type, group, label, level) {
    const members = [...catalog].filter(
        ([, entry]) =>
            entry.type === type &&
            entry.group === group &&
            (type === "item" || entry.recipe)
    );
    required(members.length, `${label} entries`);
    const symbol = members[0][1].symbol;
    const oldAnchor = type === "item" && craftingAnchors[group];
    const anchor = oldAnchor ? `<a id="${oldAnchor}"></a>` : "";
    return [
        `<section class="item-group" data-filter="${type === "item" ? label : "Ship sections"}">`,
        `<h${level} id="category-${group.replaceAll("_", "-")}">${icon(symbol)}${label}${anchor}</h${level}>`,
        "<ul>",
        ...members.map(([id, entry]) =>
            [
                `<li><details class="item-row" id="${slug(id)}">`,
                `<summary>${icon(entry.symbol, entry.tone)}<span>${html(entry.name)}</span>${entry.price ? `<span class="item-row__price">${entry.price} cr</span>` : ""}</summary>`,
                `<div class="item-card">`,
                catalogCard(id, entry),
                "</div></details></li>",
            ].join("\n")
        ),
        "</ul>",
        "</section>",
    ].join("\n");
}
update("items", {
    catalog: [
        '<div class="item-catalog">',
        '<div class="item-catalog__list">',
        ...Object.entries(itemCategories).map(([group, label]) =>
            catalogGroup("item", group, label, 2)
        ),
        '<section class="item-sections">',
        '<h2 id="ship-sections">Ship sections<a id="what-sections-take"></a></h2>',
        '<p>These are the parts you need to attach a section to your ship in the <a href="../interface/hull/#adding-a-section">Hull</a> tab. The parts are used when you place the section, so the recipe has no crafting time.</p>',
        ...Object.entries(kinds).map(([group, label]) =>
            catalogGroup("section", group, label, 3)
        ),
        "</section>",
        "</div>",
        "</div>",
    ].join("\n"),
});
// The Research tree of /wiki/research-nodes/. src/research-tree.ts shows the
// details of one research beside the tree. The lines stay hidden without
// JavaScript, because the page then has no styles. No line is empty, because
// markdown ends an HTML block there.
const packIcon = (id) => icon("research", slug(id));
const list = (body, key) =>
    body
        .match(new RegExp(`^  ${key} = \\[(.*)\\]$`, "m"))?.[1]
        .split(", ")
        .filter(Boolean) ?? [];
// `GameRecipes::item_complexity`: the shortest route from raw items.
const complexity = new Map();
const itemRecipes = [...catalog]
    .filter(([, entry]) => entry.type === "item" && entry.recipe)
    .map(([id, entry]) => [id, entry.recipe.inputs.map((input) => input.id)]);
for (let changed = true; changed;) {
    changed = false;
    for (const [id, inputs] of itemRecipes) {
        const known = inputs.every(
            (input) => complexity.has(input) || !catalog.get(input).recipe
        );
        const depth =
            1 +
            Math.max(0, ...inputs.map((input) => complexity.get(input) ?? 0));
        if (!known || depth >= (complexity.get(id) ?? Infinity)) continue;
        complexity.set(id, depth);
        changed = true;
    }
}

const researchSource = read("crates/nova_gameplay/src/research.rs");
const floorOf = (stat) =>
    100 +
    Number(
        required(
            required(
                researchSource.match(/fn floor_percent[\s\S]*?\n    }\n/),
                "floor_percent"
            )[0].match(new RegExp(`Self::${stat}\\b[^=]*=> Some\\((-\\d+)\\)`)),
            `${stat} floor`
        )[1]
    );
const statNames = {
    research_time: "Research time",
    storage_cap: "Storage cap",
    rail_recoil: "Rail recoil",
    rail_reload: "Rail reload",
};
const craftStats = {
    craft_time: ["crafting", "CraftTime"],
    ammo_time: ["ammo crafting", "AmmoTime"],
};
// The effect rows of the game (`ResearchView::effect`): icon, text and kind.
function researchEffect(line) {
    const [, effect, args] = required(
        line.match(/^(\w+)\((.+)\),$/),
        "research effect"
    );
    const bonus = (text, kind = "Bonus") => [icon("bonus"), text, kind];
    if (effect === "unlock_recipe") {
        const [[, type, id]] = required(outputs.get(args), args);
        const entry = required(catalog.get(id), id);
        return [
            icon(entry.symbol, entry.tone),
            `<a href="../items/#${slug(id)}">${html(entry.name)}</a>`,
            type === "item" ? "Recipe" : "Section",
        ];
    }
    if (effect === "salvage_recovery")
        return bonus(
            `Strip recovers ${args} of the parts it would lose`,
            "Salvage"
        );
    const [stat, amount] = args.split(", ");
    const [craft, floor] = craftStats[stat] ?? [];
    const label = craft ?? required(statNames[stat], stat);
    if (effect === "mod_stat")
        return bonus(
            craft
                ? `${amount.replace("-", "")} faster ${craft}`
                : `${label} ${amount.startsWith("-") ? "" : "+"}${amount.replace("%", " %")}`
        );
    if (effect === "approach_stat")
        return bonus(
            craft
                ? `Each level closes ${amount} of the gap to ${floorOf(floor)}% of base ${craft} time`
                : `${label} closes ${amount} of the gap to its floor per level`
        );
    throw new Error(`Unknown research effect ${effect}`);
}

const nodes = new Map(
    [...research].map(([id, body]) => {
        const cost = entries(
            block(body, "cost"),
            /^(\d+) x (\S+) duration ([\d.]+)s$/,
            id
        ).map(([, count, pack, duration]) => {
            if (!packIds.includes(pack))
                throw new Error(`Unknown research pack ${pack}`);
            return { count: Number(count), pack, duration: Number(duration) };
        });
        return [
            id,
            {
                name: name(body),
                about: JSON.parse(field(body, "description")),
                needs: list(body, "needs"),
                cost,
                band: Math.max(
                    0,
                    ...cost.map(({ pack }) => complexity.get(pack) ?? 0)
                ),
                pack: cost
                    .map(({ pack }) => pack)
                    .sort((a, b) => packIds.indexOf(b) - packIds.indexOf(a))[0],
                effects: required(
                    body.match(/^  effects = \[\n([\s\S]*?)^  \]/m),
                    id
                )[1]
                    .trim()
                    .split("\n")
                    .map((line) => researchEffect(line.trim())),
            },
        ];
    })
);
const depthOf = (id) =>
    Math.max(
        0,
        ...required(nodes.get(id), id).needs.map((need) => depthOf(need) + 1)
    );
const tree = researchTreeLayout(
    [...nodes].map(([node, { band }]) => ({
        node,
        band,
        depth: depthOf(node),
    })),
    (id) => nodes.get(id).needs
);

function clock(seconds) {
    const parts = [
        Math.floor(seconds / 3600),
        Math.floor(seconds / 60) % 60,
        seconds % 60,
    ];
    if (!parts[0]) parts.shift();
    return parts
        .map((part, index) => (index ? String(part).padStart(2, "0") : part))
        .join(":");
}
// Pack types run in parallel (`PlayerResearch::settle`).
const researchTime = (cost, scale = 1) =>
    clock(
        Math.max(
            ...cost.map(
                ({ count, duration }) => Math.ceil(count * scale) * duration
            )
        )
    );
function researchCost(id, { cost }) {
    if (!cost.length)
        return "<p>You have this research from the start. It needs no research packs.</p>";
    const packLink = (pack, text) =>
        `${packIcon(pack)}<a href="../items/#${slug(pack)}">${text}</a>`;
    const rate = repeatRates.get(id);
    if (rate === undefined)
        return [
            `<ul class="research-node__packs">${cost.map(({ count, pack }) => `<li>${packIcon(pack)}<span><b>${count}</b> × <a href="../items/#${slug(pack)}">${html(itemName(pack))}</a></span></li>`).join("")}</ul>`,
            `<dl><dt>Research time</dt><dd>${researchTime(cost)}</dd></dl>`,
        ].join("\n");
    const levels = [0, 1, 2].map((level) => 1 + rate * level);
    const cells = (values) =>
        values.map((value) => `<td>${value}</td>`).join("");
    return [
        "<table>",
        "<thead><tr><th>Level</th><th>1</th><th>2</th><th>3</th></tr></thead>",
        "<tbody>",
        ...cost.map(
            ({ count, pack }) =>
                `<tr><th>${packLink(pack, html(itemName(pack).replace(/ ?research pack$/i, "") || "Research"))}</th>${cells(levels.map((scale) => Math.ceil(count * scale)))}</tr>`
        ),
        `<tr><th>Research time</th>${cells(levels.map((scale) => researchTime(cost, scale)))}</tr>`,
        "</tbody></table>",
        `<p>You can repeat this research. Each level costs more: level 2 costs ${rate * 100}% more than level 1, and level 3 costs ${rate === 0.5 ? "twice as much as" : `${rate * 200}% more than`} level 1.</p>`,
    ].join("\n");
}
function researchDetails(id) {
    const node = nodes.get(id);
    const links = (ids, kind) =>
        `<ul class="research-node__links">${ids.map((other) => `<li><a class="${kind}" href="#${slug(other)}">${html(nodes.get(other).name)}</a></li>`).join("")}</ul>`;
    const leads = tree.links
        .filter(({ need }) => need === id)
        .map((link) => link.node);
    const inOrder = tree.chips
        .map((chip) => chip.node)
        .filter((other) => leads.includes(other));
    return [
        `<section class="research-node" id="${slug(id)}">`,
        `<div class="research-node__head"><h2>${html(node.name)}</h2><span>Complexity ${node.band}</span></div>`,
        `<p>${html(node.about)}</p>`,
        "<h3>Research</h3>",
        researchCost(id, node),
        "<h3>Effects</h3>",
        `<ul class="research-node__effects">${node.effects.map(([symbol, text, kind]) => `<li>${symbol}<span>${text}</span> <small>${kind}</small></li>`).join("")}</ul>`,
        "<h3>Prerequisites</h3>",
        node.needs.length ? links(node.needs, "is-need") : "<p>None</p>",
        ...(inOrder.length
            ? ["<h3>Leads to</h3>", links(inOrder, "is-lead")]
            : []),
        "</section>",
    ].join("\n");
}
const px = (value) => Number(value.toFixed(2));
update("research-nodes", {
    tree: [
        `<ul class="research-key">${packIds.map((pack) => `<li>${packIcon(pack)}${html(itemName(pack))}</li>`).join("")}<li class="is-need">Prerequisite</li><li class="is-lead">Leads to</li></ul>`,
        '<div class="research-tree">',
        '<div class="research-tree__view" role="group" aria-label="Research tree">',
        `<div class="research-tree__canvas">`,
        `<div hidden class="research-tree__lines">${tree.heads.map(({ band, x, width }) => `<p style="left:${x}px;width:${width}px"><span>Complexity ${band}</span></p>`).join("")}<svg width="${px(tree.width)}" height="${px(tree.height)}" aria-hidden="true">`,
        ...tree.links.map(
            ({ need, node, runs }) =>
                `<path data-need="${slug(need)}" data-node="${slug(node)}" d="${runs.map(({ x, y, w, h }) => `M${px(x)} ${px(y)}h${px(w)}v${px(h)}h${px(-w)}z`).join("")}"/>`
        ),
        "</svg></div>",
        "<ul>",
        ...tree.chips.map(({ node: id, x, y }) => {
            const { name: label, pack } = nodes.get(id);
            return `<li><a class="research-chip" href="#${slug(id)}" style="left:${x}px;top:${y}px"><span>${html(label)}</span>${pack ? packIcon(pack) : ""}</a></li>`;
        }),
        "</ul></div></div>",
        '<div class="research-tree__details">',
        ...tree.chips.map((chip) => researchDetails(chip.node)),
        "</div></div>",
    ].join("\n"),
});
update("asteroids", {
    asteroids: table(
        ["Asteroid", "Material", "Ore / corner", "Editor weight"],
        asteroidRows
    ),
});
const shipIntegrity = read("crates/nova_ship/src/sections/integrity.rs");
const collapse = Number(
    required(
        shipIntegrity.match(
            /DEFAULT_STRUCTURAL_COLLAPSE_THRESHOLD: f32 = ([\d.]+);/
        ),
        "collapse threshold"
    )[1]
);
update("health-repair", {
    collapse: `By default, a ship collapses when its total hull HP drops to ${collapse * 100}% or less of its recorded maximum. Surviving sections then break off one after another.`,
    repairs: table(
        ["Action", "Consumes", "HP restored", "Game time"],
        repairRows
    ),
});

const world = read("crates/nova_world_base/src/lib.rs");
const clusters = read("crates/nova_world_base/src/clusters.rs");
const civilizations = read("crates/nova_world_base/src/civilizations.rs");
const meters = (source, key) => {
    const value = required(
        source.match(new RegExp(`\\b${key}: Meters = Meters\\(([\\d_.]+)\\);`)),
        key
    )[1];
    return Number(value.replaceAll("_", ""));
};
const radiusBand = (key) => {
    const [, min, max] = required(
        clusters.match(
            new RegExp(
                `\\b${key}: \\(Meters, Meters\\) = \\(Meters\\(([\\d_.]+)\\), Meters\\(([\\d_.]+)\\)\\);`
            )
        ),
        key
    );
    return `${min.replaceAll("_", ",").replace(/\.0$/, "")}–${max.replaceAll("_", ",").replace(/\.0$/, "")} m`;
};
const windowRadius = Number(
    required(
        world.match(/OPEN_WORLD_ACTIVE_RADIUS: i32 = (\d+);/),
        "active radius"
    )[1]
);
update("world-generation", {
    geometry: table(
        ["Measure", "Base value"],
        [
            {
                cells: [
                    "Sector edge",
                    `${meters(world, "OPEN_WORLD_SECTOR_EDGE") / 1000} km`,
                ],
            },
            {
                cells: [
                    "Loaded sectors around your ship",
                    `${(2 * windowRadius + 1) ** 3} sectors (${windowRadius} sectors in each direction)`,
                ],
            },
            {
                cells: [
                    "Cluster grid spacing",
                    `${meters(clusters, "CLUSTER_LATTICE") / 1000} km`,
                ],
            },
            { cells: ["Typical asteroid radius", radiusBand("ROCK_RADIUS")] },
            {
                cells: [
                    "Typical planet radius",
                    radiusBand("PLANETOID_RADIUS"),
                ],
            },
            {
                cells: [
                    "Planet gravity range (sphere of influence)",
                    `${required(clusters.match(/PLANETOID_SOI_REACH: f32 = ([\d.]+);/), "gravity reach")[1]} × planet radius`,
                ],
            },
            {
                cells: [
                    "Civilization grid spacing",
                    `${meters(civilizations, "CIVILIZATION_LATTICE") / 1000} km`,
                ],
            },
            {
                cells: [
                    "Civilization influence range",
                    `${meters(civilizations, "INFLUENCE_REACH") / 1000} km`,
                ],
            },
        ]
    ),
});

const existingCommands = read("web/src/wiki/commands.md");
const commandRegions = [
    ...existingCommands.matchAll(
        /<!-- wiki-data:(?:normal|actions|cheats) -->([\s\S]*?)<!-- \/wiki-data:\w+ -->/g
    ),
];
const notes = new Map(
    commandRegions
        .flatMap(([, region]) => [
            ...region.matchAll(/^\| `([^`]+)` \| (.*) \|$/gm),
        ])
        .map(([, usage, note]) => [usage.replaceAll("\\|", "|"), note])
);
const cheats = commands.filter(({ category }) => category === "Cheat");
const commandTable = (rows) =>
    [
        "| Command | Description |",
        "| --- | --- |",
        ...rows.map(
            ({ usage, summary }) =>
                `| \`${usage.replaceAll("|", "\\|")}\` | ${notes.get(usage) ?? summary.replaceAll("|", "\\|")} |`
        ),
    ].join("\n");
update("commands", {
    count: `The console has ${commands.length} commands, including ${cheats.length} cheats.`,
    normal: commandTable(
        commands.filter(
            ({ category }) => category !== "Cheat" && category !== "Action"
        )
    ),
    actions: commandTable(
        commands.filter(({ category }) => category === "Action")
    ),
    cheats: commandTable(cheats),
});
for (const [path, content] of changed) {
    if (check) console.error(`Stale: ${path}`);
    else writeFileSync(new URL(path, root), content);
}
if (check && changed.size) process.exitCode = 1;
