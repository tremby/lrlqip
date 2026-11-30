import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { compile } from "tailwindcss";
import { build, parse } from "../scripts/build-css.mjs";

const require = createRequire(import.meta.url);
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const want = build(); // regenerates the files the plugin reads

const norm = (s) => s.replace(/\s+/g, " ").replace(/\s*([(),/{};:])\s*/g, "$1").trim();
const normalized = (declarations) => declarations.map(([p, v]) => [p, norm(v)]);

/**
 * The rule in `css` whose selector is `selector`, parsed.
 * Compared with whitespace normalized: Tailwind pretty-prints and may re-space selectors.
 */
function ruleFor(css, selector) {
	for (let open = css.indexOf("{"); open >= 0; open = css.indexOf("{", open + 1)) {
		const start = Math.max(css.lastIndexOf("{", open - 1), css.lastIndexOf("}", open - 1), css.lastIndexOf(";", open - 1)) + 1;
		if (norm(css.slice(start, open)) !== norm(selector)) continue;
		let depth = 0;
		for (let end = open; end < css.length; end++) {
			if (css[end] === "{") depth++;
			else if (css[end] === "}" && --depth === 0) return parse(css.slice(start, end + 1));
		}
	}
	assert.fail(`no rule with selector ${selector}\n${css.slice(0, 600)}`);
}

async function compileWith(css) {
	const compiler = await compile(css, {
		base: root,
		// Resolve the plugin to this checkout instead of an installed package.
		loadModule: async (id, base) => {
			if (id !== "lrlqip/decoder/tailwind") throw new Error(`unexpected module ${id}`);
			return { path: join(root, "dist", "cjs", "tailwind.js"), base, module: require("../dist/cjs/tailwind.js") };
		},
	});
	return compiler.build([]);
}

test("default selector, with all declarations, in the base layer", async () => {
	const css = await compileWith('@plugin "lrlqip/decoder/tailwind";');
	assert.match(css, /@layer base/);
	const got = ruleFor(css, want.selector);
	assert.deepEqual(normalized(got.declarations), normalized(want.declarations));
});

test("the selector option replaces the selector", async () => {
	const css = await compileWith('@plugin "lrlqip/decoder/tailwind" { selector: ".lqip"; }');
	const got = ruleFor(css, ".lqip");
	assert.deepEqual(normalized(got.declarations), normalized(want.declarations));
	assert.ok(!css.includes("force-lqip"), "the default selector must not also be emitted");
});

test("an empty selector option is rejected", () => {
	const handler = require("../dist/cjs/tailwind.js")({ selector: "  " }).handler;
	assert.throws(() => handler({ addBase() {} }), /non-empty string/);
});
