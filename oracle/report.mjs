// The HTML page showing mismatches side by side. It is self-contained.

import { readFile, writeFile } from "node:fs/promises";
import sharp from "sharp";

// The longer side of each picture, in pixels
const size = 320;

const escape = (text) =>
	String(text).replace(/[&<>"]/g, (character) => `&#${character.charCodeAt(0)};`);

// A small copy of an image, upright, as a data URL
export async function thumbnail(file) {
	const { data, info } = await sharp(file)
		.rotate()
		.resize(size, size, { fit: "inside" })
		.webp({ quality: 90 })
		.toBuffer({ resolveWithObject: true });
	const url = `data:image/webp;base64,${data.toString("base64")}`;
	return { url, width: info.width, height: info.height };
}

function placeholder(label, value, { width, height }) {
	const box = typeof value === "number"
		? `<div class="force-lqip" style="--lqip:${value}; width: ${width}px; height: ${height}px"></div>`
		: `<div class="refused" style="width: ${width}px; height: ${height}px">${escape(value)}</div>`;
	return `<figure>${box}<figcaption>${label}: ${escape(value)}</figcaption></figure>`;
}

function section({ file, subject, notes, actual, expected, picture }) {
	const { url, width, height } = picture;
	return `<section>
<h2>${escape(file)}</h2>
<p>${escape([subject, ...notes].join("; "))}</p>
<div class="row">
<figure><img src="${url}" width="${width}" height="${height}" alt=""><figcaption>Image</figcaption></figure>
${placeholder("lrlqip", actual, picture)}
${placeholder("Original", expected, picture)}
</div>
</section>`;
}

export async function writeReport(destination, mismatches, summary) {
	const decoder = await readFile(new URL("../lqip-decoder.css", import.meta.url), "utf8");
	await writeFile(destination, `<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<title>lrlqip mismatches</title>
<style>
${decoder}
:root { color-scheme: light dark; font-family: system-ui, sans-serif; }
h2 { font-size: 1rem; margin-bottom: 0; overflow-wrap: anywhere; }
.row { display: flex; flex-wrap: wrap; gap: 1rem; }
figure { margin: 0; }
img { display: block; }
.refused { display: grid; place-items: center; outline: 1px dashed; }
</style>
<h1>Mismatches</h1>
<p>${summary.map(escape).join("<br>\n")}</p>
${mismatches.map(section).join("\n") || "<p>None.</p>"}
</html>
`);
}
