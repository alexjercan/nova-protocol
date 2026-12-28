// Tests for the semantic .nova tokenizer in markdown.js (plain node, no tsc:
// markdown.js is CommonJS and the tokenizer has no DOM dependency).
const assert = require("assert");
const { highlightNova } = require("../markdown.js");

const escapeHtml = (s) =>
    s
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;");

// Concatenating the span texts must reproduce the escaped source exactly:
// the tokenizer never drops, reorders, or double-escapes input.
const roundTrips = (code) => {
    const out = highlightNova(code);
    assert.strictEqual(
        out.replace(/<span class="nova-[a-z]+">|<\/span>/g, ""),
        escapeHtml(code),
        `round trip failed for: ${code}`
    );
    return out;
};
const has = (out, cls, text) =>
    assert.ok(
        out.includes(`<span class="nova-${cls}">${text}</span>`),
        `no ${cls} ${text} in: ${out}`
    );

// A name before "=" is a key, also as a namespaced id; a call name is a type.
let out = roundTrips('kind = hull(render_mesh = "a.glb")\nbase/Frame = 1');
has(out, "key", "kind");
has(out, "type", "hull");
has(out, "key", "render_mesh");
has(out, "string", "&quot;a.glb&quot;");
has(out, "key", "base/Frame");

// Event names are types; a comparison is not a key; other names stay plain.
out = roundTrips("on OnStart { filter gate == 2 }");
has(out, "type", "OnStart");
assert.ok(!out.includes("nova-key"));

// Numbers keep their duration unit, and a range keeps both ends.
out = roundTrips("[-40.5, 1_000, 12s, 0.25, true, none, 1..4]");
for (const literal of [
    "-40.5",
    "1_000",
    "12s",
    "0.25",
    "true",
    "none",
    "1",
    "4",
]) {
    has(out, "literal", literal);
}

// Comments run to the end of the line, and strings shield them.
out = roundTrips("a = 1 // trailing\nb = 2");
has(out, "comment", "// trailing");
out = roundTrips("/* two\nlines */ b = 2");
has(out, "comment", "/* two\nlines */");
has(out, "key", "b");
out = roundTrips('cubemap = "dep://base/textures/sky.png"');
assert.ok(!out.includes("nova-comment"));

// Strings: escapes stay inside the token; HTML escapes exactly once.
out = roundTrips('text = "say \\"hi\\" to <b> & co"');
has(out, "string", "&quot;say \\&quot;hi\\&quot; to &lt;b&gt; &amp; co&quot;");

// Punctuation runs are dimmed as one token.
has(roundTrips("kind = hull()"), "punct", "()");

// An unterminated string consumes to the end without an error.
roundTrips('text = "unterminated');

console.log("nova.test.js: all assertions passed");
