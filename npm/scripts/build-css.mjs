#!/usr/bin/env node
// Generates the CSS-derived files in the package root
// from the repository's canonical stylesheet (../lqip-decoder.css),
// which is also what the Rust contract test (tests/css_contract.rs) checks against the encoder.
//
//   decoder/decoder.css  the stylesheet, verbatim
//   decoder/sass.scss    Sass mixins wrapping the same declarations
//   src/decoder.ts      { selector, declarations } for JS consumers, as Typescript
//                       (compiled by build.mjs; used by the Tailwind plugin)
//
// Nothing here is edited by hand; change ../lqip-decoder.css and re-run.

import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..");
const source = join(root, "..", "lqip-decoder.css");

/**
 * Split the stylesheet's single rule into selector and declarations.
 * Throws if the stylesheet stops having the shape the generators rely on,
 * so a change upstream fails loudly instead of producing a subtly wrong mixin.
 */
export function parse(css) {
	const noComments = css.replace(/\/\*[\s\S]*?\*\//g, "");
	const open = noComments.indexOf("{");
	const close = noComments.lastIndexOf("}");
	if (open < 0 || close < open) throw new Error("no rule found");
	const selector = noComments.slice(0, open).trim().replace(/\s+/g, " ");
	const body = noComments.slice(open + 1, close);
	if (/[{}]/.test(body)) throw new Error("expected exactly one flat rule");
	if (noComments.slice(close + 1).trim()) throw new Error("content after the rule");
	// Characters that Sass would treat specially inside a mixin body.
	if (/#\{|[$@]/.test(body)) throw new Error("body contains Sass-significant characters");

	// Split on ';' outside parentheses.
	const declarations = [];
	let depth = 0;
	let current = "";
	for (const ch of body) {
		if (ch === "(") depth++;
		else if (ch === ")") depth--;
		if (ch === ";" && depth === 0) {
			declarations.push(current);
			current = "";
		} else current += ch;
	}
	if (current.trim()) throw new Error("declaration without terminating ';'");
	if (depth !== 0) throw new Error("unbalanced parentheses");

	const seen = new Set();
	const out = declarations.map((d) => {
		const colon = d.indexOf(":");
		const prop = d.slice(0, colon).trim();
		const value = d.slice(colon + 1).trim().replace(/\s+/g, " ");
		if (colon < 0 || !prop || !value) throw new Error(`bad declaration: ${d.trim()}`);
		if (seen.has(prop)) throw new Error(`duplicate property ${prop}`); // object keys would collapse
		seen.add(prop);
		return [prop, value];
	});
	return { selector, body, declarations: out };
}

export function scss({ selector, body }) {
	// Single-quoted so the selector's own double quotes survive.
	const quoted = `'${selector.replace(/\\/g, "\\\\").replace(/'/g, "\\'")}'`;
	return `// sass.scss: GENERATED from lqip-decoder.css by scripts/build-css.mjs. Do not edit.
//
// Requires Dart Sass >= 1.69 (older versions reject relative colour syntax).
//
//   @use "lrlqip/decoder/sass" as lqip;
//
//   // The default selector
//   // (lazy-loaded images carrying --lqip, plus a force mechanism):
//   @include lqip.rule;
//
//   // Your selector:
//   @include lqip.rule(".thumbnail");
//
//   // Or inside a rule of your own:
//   .thumbnail { @include lqip.decoder; }
//
//   // Change the default selector for the whole module:
//   @use "lrlqip/decoder/sass" as lqip with ($selector: ".lqip");
//
// The element still needs the value as an inline custom property:
//   <img style="--lqip:-92437" ...>

/// Selector used by \`rule\` when none is given.
$selector: ${quoted} !default;

/// The decoder declarations, to be included inside a rule.
@mixin decoder {${body}}

/// A rule applying the decoder to \`$selector\`.
@mixin rule($selector: $selector) {
	#{$selector} {
		@include decoder;
	}
}
`;
}

export function ts({ selector, declarations }) {
	return `// GENERATED from lqip-decoder.css by scripts/build-css.mjs. Do not edit.

/** The default selector. */
export const selector = ${JSON.stringify(selector)};

/** The declarations of the decoder rule as a { property: value } object. */
export const declarations = ${JSON.stringify(Object.fromEntries(declarations), null, "\t")} as const;
`;
}

export function build() {
	const css = readFileSync(source, "utf8");
	const parsed = parse(css);
	mkdirSync(join(root, "decoder"), { recursive: true });
	writeFileSync(join(root, "decoder", "decoder.css"), css);
	writeFileSync(join(root, "decoder", "sass.scss"), scss(parsed));
	mkdirSync(join(root, "src"), { recursive: true });
	writeFileSync(join(root, "src", "decoder.ts"), ts(parsed));
	return parsed;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
	const { declarations } = build();
	console.log(`build-css: ${declarations.length} declarations`);
}
