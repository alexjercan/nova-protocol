// The dev server behind `npm run serve`. Webpack watches page sources, styles
// and scripts by itself, but it reads its config only once, and the config
// decides which pages exist (docs-manifest.js, NEWS_POSTS, the story episodes).
// This starts the server again, on the same port, when a file behind the config
// changes. The open tab connects again and reloads.
//
//     npm run serve                        # with drafts
//     npm run serve -- --mode production   # without drafts
const crypto = require("node:crypto");
const fs = require("node:fs");
const path = require("node:path");
const { parseArgs } = require("node:util");
const getPort = require("get-port");
const webpack = require("webpack");
const WebpackDevServer = require("webpack-dev-server");

const CONFIG = path.join(__dirname, "webpack.config.js");
const { mode } = parseArgs({ options: { mode: { type: "string" } } }).values;

let server;
let restarting = Promise.resolve();
let timer;
/** The content of every local module behind the config, as last loaded. */
const loaded = new Map();
const watched = new Set();

const digest = (file) =>
    fs.existsSync(file)
        ? crypto.createHash("sha1").update(fs.readFileSync(file)).digest("hex")
        : null;

const localModules = () =>
    Object.keys(require.cache).filter(
        (file) =>
            file.startsWith(__dirname + path.sep) &&
            !file.includes(`${path.sep}node_modules${path.sep}`) &&
            file !== __filename
    );

/** Watch folders, not files: many editors save by replacing the file. */
function watchModules() {
    for (const file of [CONFIG, ...localModules()]) {
        loaded.set(file, digest(file));
        const directory = path.dirname(file);
        if (watched.has(directory)) continue;
        watched.add(directory);
        fs.watch(directory, (_event, name) => {
            const changed = name && path.join(directory, name);
            if (loaded.has(changed) && loaded.get(changed) !== digest(changed))
                restart(path.relative(__dirname, changed));
        });
    }
}

async function start() {
    for (const file of localModules()) delete require.cache[file];
    let config;
    try {
        config = await require(CONFIG)(
            {
                WEBPACK_SERVE: true,
                restart: () => restart("the list of story episodes"),
            },
            { mode }
        );
    } finally {
        // Also after a failed load, so that the repair is seen.
        watchModules();
    }
    if (mode) config.mode = mode;
    // The new config is good, so the old server can go.
    await server?.stop();
    server = new WebpackDevServer(config.devServer, webpack(config));
    await server.start();
    // The server reloads the tab for a changed asset, but not for a new one.
    for (const watcher of server.staticWatchers)
        watcher.on("add", (file) =>
            server.sendMessage(
                server.webSocketServer.clients,
                "static-changed",
                file
            )
        );
}

function restart(reason) {
    clearTimeout(timer);
    timer = setTimeout(() => {
        restarting = restarting.then(async () => {
            console.log(`>> ${reason} changed, starting the dev server again`);
            try {
                await start();
            } catch (error) {
                console.error(error);
                console.error(">> the old pages stay up until this is fixed");
            }
        });
    }, 200);
}

for (const signal of ["SIGINT", "SIGTERM"])
    process.on(signal, () => process.exit());

void (async () => {
    // One port for the whole run, so that the open tab finds it again.
    process.env.NOVA_UI_PORT ||= String(
        await getPort.default({ port: getPort.portNumbers(7000, 7999) })
    );
    await start();
})().catch((error) => {
    console.error(error);
    process.exit(1);
});
