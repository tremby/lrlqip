import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import * as sass from "sass";
import { build, parse } from "../scripts/build-css.mjs";

const require = createRequire(import.meta.url);
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const canonical = readFileSync(join(root, "..", "lqip-decoder.css"), "utf8");
const parsed = build(); // regenerate, so the checks below can't be run against stale files

/** Whitespace-insensitive form, for comparing declarations that tools reformat. */
const norm = (s) => s.replace(/\s+/g, " ").replace(/\s*([(),/{};:])\s*/g, "$1").trim();

/** Compile a Sass snippet and return its CSS. */
function compile(source) {
	return sass.compileString(source, { style: "expanded", loadPaths: [root] }).css;
}

test("the package's stylesheet is the canonical one, verbatim", () => {
	assert.equal(readFileSync(join(root, "decoder", "decoder.css"), "utf8"), canonical);
});

test("parse finds the 22 declarations and the original selector", () => {
	assert.equal(parsed.declarations.length, 22);
	assert.equal(parsed.selector, '[style*="--lqip:"]:where([loading=lazy],[preload=none],.force-lqip)');
	assert.deepEqual(parsed.declarations.slice(0, 2).map(([p]) => p), ["--lqip-ca", "--lqip-cb"]);
	assert.equal(parsed.declarations.at(-1)[0], "background-image");
});

test("parse refuses a stylesheet shape the generators cannot handle", () => {
	const ok = "a { --x: 1; --y: 2; }";
	assert.doesNotThrow(() => parse(ok));
	assert.throws(() => parse("a { --x: 1; } b { --y: 2; }"), /one flat rule|content after/);
	assert.throws(() => parse("a { --x: 1; --x: 2; }"), /duplicate/);
	assert.throws(() => parse("a { --x: $y; }"), /Sass-significant/);
	assert.throws(() => parse("a { --x: #{y}; }"), /flat rule/);
	assert.throws(() => parse("a { --x: 1 }"), /terminating/);
	assert.throws(() => parse("a { --x: ; }"), /bad declaration/);
	assert.throws(() => parse("no rule here"), /no rule/);
});

test("the built decoder modules carry the same selector and declarations, in CJS and ESM", async () => {
	const esm = await import("../dist/esm/decoder.js");
	for (const mod of [require("../dist/cjs/decoder.js"), esm]) {
		assert.equal(mod.selector, parsed.selector);
		assert.deepEqual(Object.entries(mod.declarations), parsed.declarations);
	}
});

test("the decoder modules import nothing, so they are safe in a browser bundle", () => {
	for (const file of ["cjs", "esm"]) {
		const code = readFileSync(join(root, "dist", file, "decoder.js"), "utf8");
		assert.ok(!/\brequire\(|^\s*import\s/m.test(code), `${file}/decoder.js has an import`);
	}
});

test("sass: `rule` with no argument reproduces the full stylesheet", () => {
	const css = compile(`@use "decoder/sass" as lqip; @include lqip.rule;`);
	const got = parse(css);
	// Sass re-serialises selector lists as "a, b"; only whitespace may differ.
	assert.equal(norm(got.selector), norm(parsed.selector), "the selector must survive Sass quoting");
	assert.deepEqual(got.declarations.map(([p, v]) => [p, norm(v)]), parsed.declarations.map(([p, v]) => [p, norm(v)]));
});

test("sass: `rule` takes your own selector", () => {
	const css = compile(`@use "decoder/sass" as lqip; @include lqip.rule(".thumbnail, .hero img");`);
	const got = parse(css);
	assert.equal(got.selector, ".thumbnail, .hero img");
	assert.equal(got.declarations.length, parsed.declarations.length);
});

test("sass: `decoder` works inside a rule of your own", () => {
	const css = compile(`@use "decoder/sass" as lqip; .a { color: red; @include lqip.decoder; }`);
	assert.match(css, /^\.a \{\s+color: red;/);
	assert.match(css, /--lqip-ca: mod\(round\(down, calc\(\(var\(--lqip\) \+ 524288\) \/ 262144\)\), 4\);/);
	assert.match(css, /background-image: radial-gradient\(/);
});

test("sass: the default selector can be configured when the module is loaded", () => {
	const css = compile(`@use "decoder/sass" as lqip with ($selector: ".lqip"); @include lqip.rule;`);
	assert.equal(parse(css).selector, ".lqip");
});

test("sass: loading the module on its own emits no CSS", () => {
	assert.equal(compile(`@use "decoder/sass" as lqip;`).trim(), "");
});

test("sass: the mixin body is the stylesheet's body, token for token", () => {
	const css = compile(`@use "decoder/sass" as lqip; .x { @include lqip.decoder; }`);
	const body = (s) => norm(s.slice(s.indexOf("{") + 1, s.lastIndexOf("}")));
	assert.equal(body(css), body(canonical.slice(canonical.indexOf("[style*="))));
});
