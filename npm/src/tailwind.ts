// Tailwind 4 plugin: adds the LQIP decoder to the base layer.
//
//   @plugin "lrlqip/decoder/tailwind";                        /* the default selector */
//   @plugin "lrlqip/decoder/tailwind" { selector: ".lqip"; }  /* your own selector */
//
// The element still needs the value as an inline custom property:
//   <img class="lqip" style="--lqip:-92437" ...>

import type createPlugin from "tailwindcss/plugin";
import { declarations, selector as defaultSelector } from "./decoder.js";

// Tailwind's types describe a default export,
// but at runtime the CommonJS entry point is the function itself.
// Importing it the usual way would look for `.default` and fail.
const plugin = require("tailwindcss/plugin") as typeof createPlugin;

interface Options {
	/** The selector the decoder rule applies to. */
	selector?: string;
}

const lqip: ReturnType<typeof createPlugin.withOptions<Options>> = plugin.withOptions<Options>(
	(options = {}) =>
		({ addBase }) => {
			const selector = options.selector ?? defaultSelector;
			if (typeof selector !== "string" || !selector.trim()) {
				throw new Error("lrlqip/decoder/tailwind: `selector` must be a non-empty string");
			}
			addBase({ [selector]: declarations });
		},
);

export = lqip;
