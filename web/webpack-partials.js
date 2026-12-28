const fs = require("fs");
const path = require("path");

// Injects shared header/footer partials into each generated page, replacing the
// <%= basePath %> placeholder so links resolve under the deploy subpath, and
// <%= assetPath %> with the folder this build puts its assets in. A page
// opts in by including <div id="header"></div> / <div id="footer"></div>.
//
// Webpack knows nothing about the partials or about files that a page reads
// itself, so `sources` lists those files. Each one is watched, and its content
// goes into the compilation hash: the dev client reloads only on a new hash.
// `revision` goes into the hash too, for a server that starts again.
class HtmlPartialsPlugin {
    constructor(options) {
        this.options = options || {};
    }

    apply(compiler) {
        const sources = [
            path.join(__dirname, "src/_header.html"),
            path.join(__dirname, "src/_footer.html"),
            ...(this.options.sources ?? []),
        ];
        compiler.hooks.thisCompilation.tap(
            "HtmlPartialsPlugin",
            (compilation) => {
                compilation.fileDependencies.addAll(sources);
                compilation.hooks.fullHash.tap("HtmlPartialsPlugin", (hash) => {
                    hash.update(String(this.options.revision));
                    for (const file of sources)
                        if (fs.existsSync(file))
                            hash.update(file).update(fs.readFileSync(file));
                });
            }
        );
        compiler.hooks.compilation.tap("HtmlPartialsPlugin", (compilation) => {
            const HtmlWebpackPlugin = require("html-webpack-plugin");
            const hooks = HtmlWebpackPlugin.getHooks(compilation);

            hooks.beforeEmit.tapAsync(
                "HtmlPartialsPlugin",
                (data, callback) => {
                    const basePath =
                        data.plugin.options.basePath ||
                        this.options.basePath ||
                        "/";

                    const headerPath = path.join(__dirname, "src/_header.html");
                    const footerPath = path.join(__dirname, "src/_footer.html");

                    let header = fs.existsSync(headerPath)
                        ? fs.readFileSync(headerPath, "utf8")
                        : "";
                    let footer = fs.existsSync(footerPath)
                        ? fs.readFileSync(footerPath, "utf8")
                        : "";

                    header = header
                        .replace(/<%=\s*basePath\s*%>/g, basePath)
                        .replace(
                            /<%=\s*assetPath\s*%>/g,
                            this.options.assetPath
                        );
                    footer = footer.replace(/<%=\s*basePath\s*%>/g, basePath);

                    data.html = data.html
                        .replace('<div id="header"></div>', header)
                        .replace('<div id="footer"></div>', footer);

                    // Markdown doc pages (see markdown.js / wikiDocPage) carry
                    // their rendered body on the plugin's `docBody` option (a
                    // function when it is rendered per compile) and
                    // inject it here, after templating, so lodash never runs over
                    // the code samples. The function form of replace() keeps `$`
                    // sequences in the body (RON/Rust) from being treated as
                    // replacement patterns.
                    const option = data.plugin.options.docBody;
                    const docBody =
                        typeof option === "function" ? option() : option;
                    if (docBody) {
                        data.html = data.html.replace(
                            '<div id="doc-body"></div>',
                            () => docBody
                        );
                    }

                    callback(null, data);
                }
            );
        });
    }
}

module.exports = HtmlPartialsPlugin;
