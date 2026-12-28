const fs = require("node:fs");
const path = require("node:path");
const { compileComics, SOURCE_ROOT } = require("./comic-sources");

function files(directory) {
    return fs
        .readdirSync(directory, { withFileTypes: true })
        .flatMap((entry) => {
            const file = path.join(directory, entry.name);
            if (entry.name === "__pycache__") return [];
            return entry.isDirectory() ? files(file) : [file];
        });
}

/** Build one selected catalog; normal serving includes drafts, ordinary builds never do. */
function storyBuild({ serving, mode, outputPath }) {
    if (serving && outputPath)
        throw new Error(
            "The development server owns its isolated output directory"
        );
    const includeDrafts = serving && mode !== "production";
    const cache = path.join(
        __dirname,
        ".cache/story",
        includeDrafts ? "development" : "release"
    );
    const generated = path.join(cache, "generated");
    let current;
    function generate() {
        current = compileComics({ output: generated, includeDrafts });
    }
    generate();
    const sources = [
        SOURCE_ROOT,
        path.resolve(__dirname, "../scripts/nova_illustration"),
        path.join(__dirname, "build-comics.py"),
        path.join(__dirname, "read-comic-script.js"),
    ];
    const isSource = (file) =>
        sources.some(
            (source) => file === source || file.startsWith(source + path.sep)
        );
    let stale = false;
    let failure;
    return {
        site: path.join(__dirname, ".cache/story/development/site"),
        comics: () => current.comics,
        plugin: {
            apply(compiler) {
                // Drawing the comics is most of the time of a rebuild, so a
                // watching server does it only for a change in their sources.
                compiler.hooks.watchRun.tap("StoryBuild", () => {
                    stale ||= [
                        ...(compiler.modifiedFiles ?? []),
                        ...(compiler.removedFiles ?? []),
                    ].some(isSource);
                    if (!stale) return;
                    try {
                        generate();
                        stale = false;
                        failure = undefined;
                    } catch (error) {
                        // An error thrown here would end the watching.
                        failure = error;
                    }
                });
                compiler.hooks.thisCompilation.tap(
                    "StoryBuild",
                    (compilation) => {
                        if (failure) compilation.errors.push(failure);
                        compilation.hooks.fullHash.tap("StoryBuild", (hash) => {
                            hash.update(JSON.stringify(current.comics));
                            for (const [name, file] of current.assets)
                                hash.update(name).update(fs.readFileSync(file));
                        });
                        compilation.hooks.processAssets.tap(
                            {
                                name: "StoryBuild",
                                stage: compiler.webpack.Compilation
                                    .PROCESS_ASSETS_STAGE_ADDITIONAL,
                            },
                            () => {
                                for (const [name, file] of current.assets) {
                                    compilation.emitAsset(
                                        name,
                                        new compiler.webpack.sources.RawSource(
                                            fs.readFileSync(file)
                                        )
                                    );
                                    compilation.fileDependencies.add(file);
                                }
                            }
                        );
                        for (const source of sources) {
                            if (!fs.statSync(source).isDirectory()) {
                                compilation.fileDependencies.add(source);
                                continue;
                            }
                            compilation.contextDependencies.add(source);
                            for (const file of files(source))
                                compilation.fileDependencies.add(file);
                        }
                    }
                );
            },
        },
    };
}
module.exports = { storyBuild };
