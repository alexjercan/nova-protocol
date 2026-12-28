// The Research tree of the game, for /wiki/research-nodes/: a port of
// `TreeLayout` in crates/nova_interface/src/research/tree.rs. The same places
// and needs give the same chips and lines. Change both together.
const CHIP_W = 220;
const CHIP_H = 38;
const COLUMN_GAP = 28;
const ROW_GAP = 12;
const HEAD_H = 32;
const LINK_W = 2;
const NAME_ROW_MIDDLE = 15;
const LINE_PITCH = 6;
const PORT_MARGIN = 3;
const EXIT_PITCH = 8;
const EXIT_MARGIN = 8;
const LANE_MARGIN = 3;
const CLEARANCE = 5;
const MIN_STEP = 6;
const GAP_LANES = 6;
const TURN_COST = 0.3;
const CROWD_COST = 100;
const SHARE_COST = 1000;
const EPSILON = 1e-6;

const columnX = (column) => column * (CHIP_W + COLUMN_GAP);
const gapX = (column) => columnX(column) + CHIP_W;
const count = (list, test) => list.filter(test).length;
const range = (from, to) =>
    Array.from({ length: Math.max(0, to - from) }, (_, i) => from + i);

/**
 * @param places `{ node, band, depth }` in authored order.
 * @param needs the needs of a node, by its id.
 */
export function researchTreeLayout(places, needs) {
    const key = ({ band, depth }) => band * 1000 + depth;
    const columns = [...new Set(places.map(key))].sort((a, b) => a - b);
    const members = columns.map((column) =>
        places.filter((place) => key(place) === column)
    );
    const tallest = Math.max(...members.map((column) => column.length));
    const pitch = CHIP_H + ROW_GAP;
    const chips = members.flatMap((column, index) =>
        column.map(({ node, band }, row) => ({
            node,
            band,
            column: index,
            x: columnX(index),
            y: HEAD_H + ((tallest - column.length) / 2 + row) * pitch,
        }))
    );
    // In authored order within a column, which the order of the lines follows.
    const ends = chips.flatMap((node) =>
        needs(node.node)
            .map((id) => ({ need: chips.find((c) => c.node === id), node }))
            .filter(({ need }) => need && need.column < node.column)
    );
    const height = HEAD_H + tallest * pitch - ROW_GAP;
    const links = route(chips, ends, columns.length, height).map(
        (points, index) => ({
            need: ends[index].need.node,
            node: ends[index].node.node,
            runs: runs(points),
        })
    );
    const heads = [];
    for (const [index, [{ band }]] of members.entries()) {
        const last = heads.at(-1);
        if (last?.band === band) last.width = gapX(index) - last.x;
        else heads.push({ band, x: columnX(index), width: CHIP_W });
    }
    return {
        width: columnX(columns.length) - COLUMN_GAP,
        height: Math.max(
            height,
            ...links.flatMap((link) => link.runs.map((run) => run.y + run.h))
        ),
        heads,
        chips,
        links,
    };
}

// The heights of the ports on an edge of the chip whose top is `top`.
function ports(amount, top) {
    if (amount === 1) return [top + NAME_ROW_MIDDLE];
    const pitch = Math.min(
        LINE_PITCH,
        (CHIP_H - 2 * PORT_MARGIN) / (amount - 1)
    );
    return range(0, amount).map(
        (index) => top + CHIP_H / 2 + (index - (amount - 1) / 2) * pitch
    );
}

// Whether a port may move to `to`: it stays on the edge, in order, and clear.
const fits = (top, others, from, to) =>
    to >= top + PORT_MARGIN &&
    to <= top + CHIP_H - PORT_MARGIN &&
    others.every(
        (other) =>
            Math.abs(other - to) >= LINK_W + 1 && other < from === other < to
    );

const low = (turn) => Math.min(turn.from, turn.to);
const high = (turn) => Math.max(turn.from, turn.to);
const near = (a, b) =>
    low(a) < high(b) + LINK_W + 1 && low(b) < high(a) + LINK_W + 1;

// The crossings of two turns while the lane of `a` is left of the lane of `b`.
function costLeftOf(a, b) {
    let cost = 0;
    if (low(b) < a.to && a.to < high(b)) cost += 1;
    if (low(a) < b.from && b.from < high(a)) cost += 1;
    if (Math.abs(a.to - b.from) < LINK_W + 1) cost += SHARE_COST;
    return cost;
}

// The x of each turn in the gap that starts at `left`: the order with the
// fewest crossings, packed into the fewest lanes.
function lanes(turns, left) {
    const total = (order) =>
        order.reduce(
            (sum, a, index) =>
                order
                    .slice(index + 1)
                    .reduce((part, b) => part + costLeftOf(a, b), sum),
            0
        );
    let order = [];
    for (const turn of [...turns].sort((a, b) => low(a) - low(b))) {
        const trials = range(0, order.length + 1).map((at) =>
            order.toSpliced(at, 0, turn)
        );
        const costs = trials.map(total);
        order = trials[costs.indexOf(Math.min(...costs))];
    }
    for (let swapped = true; swapped;) {
        swapped = false;
        for (let i = 0; i + 1 < order.length; i++) {
            const [a, b] = [order[i], order[i + 1]];
            if (costLeftOf(b, a) >= costLeftOf(a, b)) continue;
            [order[i], order[i + 1]] = [b, a];
            swapped = true;
        }
    }
    const lane = new Map();
    for (const [index, turn] of order.entries()) {
        const touching = order.slice(0, index).filter((o) => near(o, turn));
        let at = Math.max(
            0,
            ...touching
                .filter((o) => costLeftOf(o, turn) !== costLeftOf(turn, o))
                .map((o) => lane.get(o) + 1)
        );
        while (touching.some((o) => lane.get(o) === at)) at++;
        lane.set(turn, at);
    }
    const last = Math.max(0, ...lane.values());
    const first = left + LANE_MARGIN + LINK_W / 2;
    const end = left + COLUMN_GAP - LANE_MARGIN - LINK_W / 2;
    const pitch = last ? Math.min(LINE_PITCH, (end - first) / last) : 0;
    return turns.map(
        (turn) => (first + end) / 2 + (lane.get(turn) - last / 2) * pitch
    );
}

// The points of each link, from its need to its node. No two share a run.
function route(chips, ends, columns, height) {
    const middle = (chip) => chip.y + CHIP_H / 2;
    // Per gap, the heights that each routed link comes in and leaves at.
    const spans = range(0, columns).map(() => []);
    // The routed horizontal runs: height, left, right.
    const tracks = [];
    const links = ends.map(({ need, node }) => ({
        need,
        node,
        from: need.column,
        to: node.column,
    }));

    // A need alone in its column reaches the nodes above and below it from its
    // top and bottom edge.
    const exits = Math.floor((CHIP_W - EXIT_MARGIN) / EXIT_PITCH);
    for (const chip of chips) {
        const outs = links.filter((link) => link.need === chip);
        if (count(chips, (c) => c.column === chip.column) === 1) {
            const next = outs.filter((link) => link.to === chip.column + 1);
            const up = next
                .filter((link) => link.node.y + CHIP_H < chip.y)
                .sort((a, b) => a.node.y - b.node.y);
            const down = next
                .filter((link) => link.node.y > chip.y + CHIP_H)
                .sort((a, b) => b.node.y - a.node.y);
            for (const [y, all] of [
                [chip.y, up],
                [chip.y + CHIP_H, down],
            ]) {
                const side = all.slice(0, exits);
                for (const [index, link] of side.entries())
                    link.exit = {
                        x:
                            chip.x +
                            CHIP_W -
                            EXIT_MARGIN -
                            (side.length - 1 - index) * EXIT_PITCH,
                        y,
                    };
            }
        }
        // Ports in the order of the chips at the other end.
        const right = outs
            .filter((link) => !link.exit)
            .sort((a, b) => middle(a.node) - middle(b.node) || a.to - b.to);
        for (const [index, y] of ports(right.length, chip.y).entries())
            right[index].out = y;
        const ins = links
            .filter((link) => link.node === chip)
            .sort((a, b) => middle(a.need) - middle(b.need) || b.from - a.from);
        for (const [index, y] of ports(ins.length, chip.y).entries())
            ins[index].into = y;
    }
    // A very short step reads as a kink: move one port to the other's height.
    for (const link of links) {
        const off = Math.abs(link.out - link.into);
        if (link.exit || off === 0 || off >= MIN_STEP) continue;
        const others = links.filter((other) => other !== link);
        const into = others
            .filter((other) => other.node === link.node)
            .map((other) => other.into);
        const out = others
            .filter((other) => other.need === link.need && !other.exit)
            .map((other) => other.out);
        if (fits(link.node.y, into, link.into, link.out)) link.into = link.out;
        else if (fits(link.need.y, out, link.out, link.into))
            link.out = link.into;
    }
    for (const { from, to, exit, out, into } of links) {
        if (exit) {
            spans[from].push([into, into]);
            tracks.push([into, exit.x, columnX(to)]);
        } else if (to === from + 1) spans[from].push([out, into]);
    }

    const blocked = (y, from, to) =>
        chips.some(
            (chip) =>
                chip.column >= from &&
                chip.column < to &&
                chip.y - CLEARANCE < y &&
                y < chip.y + CHIP_H + CLEARANCE
        );
    const crossings = (y, from, to) =>
        count(
            spans.slice(from, Math.max(from, to)).flat(),
            ([a, b]) => Math.min(a, b) < y && y < Math.max(a, b)
        );
    const turnCost = (gap, from, to) => {
        const [bottom, top] = [Math.min(from, to), Math.max(from, to)];
        if (top - bottom < EPSILON) return 0;
        let cost = TURN_COST;
        let depth = 1;
        for (const [a, b] of spans[gap]) {
            const [least, most] = [Math.min(a, b), Math.max(a, b)];
            for (const y of [a, b]) if (bottom < y && y < top) cost += 0.5;
            if (least < to && to < most) cost += 0.5;
            if (least < top + LINK_W + 1 && bottom - LINK_W - 1 < most) depth++;
        }
        return depth > GAP_LANES ? cost + CROWD_COST : cost;
    };
    const nearPort = (y, gaps) =>
        gaps.some((gap) =>
            spans[gap].flat().some((port) => Math.abs(y - port) < LINK_W + 1)
        );
    const clashes = (y, left, right) =>
        tracks.some(
            ([at, from, to]) =>
                Math.abs(y - at) < LINK_W + 1 && left < to && from < right
        );
    const heights = range(HEAD_H, Math.floor(height + ROW_GAP));

    // A link that skips columns turns in one gap, or steps through a free
    // height between two turns. The cheapest route wins, short links first.
    const skips = links
        .filter(({ from, to }) => to > from + 1)
        .sort((a, b) => a.to - a.from - (b.to - b.from));
    for (const link of skips) {
        const { from, to, out, into } = link;
        const cost = (first, y, second) => {
            const base =
                crossings(out, from + 1, first) +
                crossings(into, second + 1, to) +
                0.001 * (Math.abs(y - out) + Math.abs(y - into));
            if (first === second) return base + turnCost(first, out, into);
            const offs = [Math.abs(y - out), Math.abs(y - into)];
            if (
                offs.some((off) => off > 0 && off < MIN_STEP) ||
                blocked(y, first + 1, second + 1) ||
                (offs.every((off) => off > 0) &&
                    nearPort(y, [first, second])) ||
                clashes(y, gapX(first), gapX(second) + COLUMN_GAP)
            )
                return Infinity;
            return (
                base +
                turnCost(first, out, y) +
                crossings(y, first + 1, second) +
                turnCost(second, y, into)
            );
        };
        let best = { cost: Infinity, first: from, y: into, second: from };
        for (const first of range(from, to)) {
            if (blocked(out, from + 1, first + 1)) break;
            for (const second of range(first, to)) {
                if (blocked(into, second + 1, to)) continue;
                for (const y of first === second ? [out] : heights) {
                    const price = cost(first, y, second);
                    if (price < best.cost - EPSILON)
                        best = { cost: price, first, y, second };
                }
            }
        }
        const { first, second } = best;
        const y = first === second ? into : best.y;
        link.step = { first, y, second };
        spans[first].push([out, y]);
        if (first !== second) spans[second].push([y, into]);
        for (const gap of range(from + 1, first)) spans[gap].push([out, out]);
        for (const gap of range(first + 1, second)) spans[gap].push([y, y]);
        for (const gap of range(second + 1, to)) spans[gap].push([into, into]);
        tracks.push(
            [out, gapX(from), gapX(first) + COLUMN_GAP],
            [y, gapX(first), gapX(second) + COLUMN_GAP],
            [into, gapX(second), columnX(to)]
        );
    }

    // The turns of each gap, then their lanes.
    const turns = range(0, columns).map(() => []);
    for (const link of links) {
        const turn = (gap, slot, from, to) => {
            if (Math.abs(from - to) > EPSILON)
                turns[gap].push({ link, slot, from, to });
        };
        link.lane = [];
        if (link.exit) continue;
        const { first, y, second } = link.step ?? {
            first: link.from,
            y: link.into,
            second: link.from,
        };
        link.y = y;
        turn(first, 0, link.out, y);
        if (first !== second) turn(second, 1, y, link.into);
    }
    for (const [gap, all] of turns.entries())
        for (const [index, x] of lanes(all, gapX(gap)).entries())
            all[index].link.lane[all[index].slot] = x;

    return links.map(({ need, node, exit, out, into, y, lane: [a, b] }) => {
        const points = exit
            ? [exit, { x: exit.x, y: into }]
            : [{ x: need.x + CHIP_W, y: out }];
        if (a !== undefined) points.push({ x: a, y: out }, { x: a, y });
        if (b !== undefined) points.push({ x: b, y }, { x: b, y: into });
        return straighten([...points, { x: node.x, y: into }]);
    });
}

// The points without repeats and without a middle point on a straight run.
function straighten(points) {
    const kept = [];
    for (const point of points) {
        const [before, last] = [kept.at(-2), kept.at(-1)];
        if (last?.x === point.x && last.y === point.y) continue;
        if (
            before &&
            ((before.x === last.x && last.x === point.x) ||
                (before.y === last.y && last.y === point.y))
        )
            kept.pop();
        kept.push(point);
    }
    return kept;
}

// The rectangles that draw the path. Two runs meet square at a corner.
function runs(points) {
    const half = LINK_W / 2;
    return points.slice(1).map((to, index) => {
        const from = points[index];
        const across = from.y === to.y;
        const [a, b] = across ? [from.x, to.x] : [from.y, to.y];
        const step = Math.sign(b - a) * half;
        const start = index > 0 ? a - step : a;
        const end = index < points.length - 2 ? b + step : b;
        const [least, length] = [Math.min(start, end), Math.abs(end - start)];
        return across
            ? { x: least, y: from.y - half, w: length, h: LINK_W }
            : { x: from.x - half, y: least, w: LINK_W, h: length };
    });
}
