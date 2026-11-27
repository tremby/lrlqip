"use strict";

// Tailwind 4 plugin: adds the LQIP decoder to the base layer
// (where the original author's stylesheet lives too).
//
//   @plugin "lrlqip/tailwind";                           /* the author's selector */
//   @plugin "lrlqip/tailwind" { selector: ".lqip"; }     /* your own */
//
// The element still needs the value as an inline custom property:
//   <img class="lqip" style="--lqip:-92437" ...>

const plugin = require("tailwindcss/plugin");
const { selector: defaultSelector, declarations } = require("./declarations.cjs");

module.exports = plugin.withOptions(
	(options = {}) =>
		({ addBase }) => {
			const selector = options.selector ?? defaultSelector;
			if (typeof selector !== "string" || !selector.trim()) {
				throw new Error("lrlqip/tailwind: `selector` must be a non-empty string");
			}
			addBase({ [selector]: declarations });
		},
);
