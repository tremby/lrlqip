"use strict";

// Tailwind 4 plugin: adds the LQIP decoder to the base layer.
//
//   @plugin "lrlqip/tailwind";                        /* the default selector */
//   @plugin "lrlqip/tailwind" { selector: ".lqip"; }  /* your own selector */
//
// The element still needs the value as an inline custom property:
//   <img class="lqip" style="--lqip:-92437" ...>

const plugin = require("tailwindcss/plugin");
const { selector: defaultSelector, declarations } = require("./dist/cjs/decoder.js");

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
