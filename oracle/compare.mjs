// Compare lrlqip with the original encoder on a set of images.
// See README.md in this directory.

import { execFile } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdtemp, readdir, readFile, realpath, rm, stat } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs, promisify } from "node:util";

const usage = `usage: node compare.mjs [--originals] [--html PATH] [--lrlqip PATH] IMAGE_OR_DIRECTORY...
  --originals    also compare using the original files, not only lossless copies
  --html PATH    also write a page showing any mismatched placeholders
  --lrlqip PATH  the binary to test (default: build this repository's, and use that)`;

// What lrlqip looks for in directories, less Jpeg XL, which sharp can't read
const extensions = new Set([".jpg", ".jpeg", ".png", ".webp", ".gif"]);

const run = promisify(execFile);
const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

function die(message) {
	process.stderr.write(`${message}\n`);
	process.exit(2);
}

function parseCommandLine() {
	try {
		return parseArgs({
			allowPositionals: true,
			options: {
				originals: { type: "boolean", default: false },
				html: { type: "string" },
				lrlqip: { type: "string" },
				help: { type: "boolean", short: "h", default: false },
			},
		});
	} catch (error) {
		die(`${error.message}\n${usage}`);
	}
}

const { values: options, positionals: inputs } = parseCommandLine();
if (options.help) {
	process.stdout.write(`${usage}\n`);
	process.exit(0);
}
if (inputs.length === 0) die(usage);
if (!existsSync(new URL("upstream/lqip/lqip.mjs", import.meta.url))) {
	die("the original encoder is missing; run `npm run fetch` first");
}

const { default: sharp } = await import("sharp");
const { applyElementLQIP } = await import("./upstream/lqip/lqip.mjs");
const { thumbnail, writeReport } = await import("./report.mjs");

// The original logs its working for every image.
console.log = () => {};
const print = (line = "") => process.stdout.write(`${line}\n`);

let skipped = 0;

// Named files are taken whatever their extension; directories are searched.
async function findImages(input, named = true, seen = new Set()) {
	const info = await stat(input);
	if (!info.isDirectory()) {
		const extension = path.extname(input).toLowerCase();
		if (named || extensions.has(extension)) return [input];
		if (extension === ".jxl") skipped += 1;
		return [];
	}
	const real = await realpath(input);
	if (seen.has(real)) return [];
	seen.add(real);
	const found = [];
	for (const name of (await readdir(input)).sort()) {
		if (name.startsWith(".")) continue;
		found.push(...(await findImages(path.join(input, name), false, seen)));
	}
	return found;
}

async function findBinary() {
	if (options.lrlqip) return path.resolve(options.lrlqip);
	process.stderr.write("building lrlqip...\n");
	const { stdout } = await run(
		"cargo",
		["build", "--release", "--locked", "-p", "lrlqip", "--message-format=json"],
		{ cwd: repo, maxBuffer: 64 * 1024 * 1024 },
	);
	const built = stdout
		.split("\n")
		.filter(Boolean)
		.map((line) => JSON.parse(line))
		.find((message) => message.executable && message.target.name === "lrlqip");
	return built.executable;
}

// Both encoders give an integer, or "transparent" for an image they refuse.
async function ours(binary, file) {
	try {
		const { stdout } = await run(binary, ["--", file]);
		return Number(stdout.trim());
	} catch (error) {
		if (error.code === 2) return "transparent";
		throw new Error(`lrlqip: ${error.stderr?.trim() || error.message}`);
	}
}

async function theirs(file) {
	// Just enough of an HTML element for the original to write its result to
	const attributes = new Map();
	const element = {
		tagName: "img",
		getAttribute: (name) => attributes.get(name) ?? null,
		hasAttribute: (name) => attributes.has(name),
		setAttribute: (name, value) => attributes.set(name, value),
	};
	await applyElementLQIP(await readFile(file), element, false);
	const style = element.getAttribute("style");
	return style === null ? "transparent" : Number(style.replace("--lqip:", ""));
}

// The packed fields, to show how two integers differ
function fields(value) {
	if (typeof value !== "number") return value;
	const bits = value + 2 ** 19;
	const cells = [18, 16, 14, 12, 10, 8].map((shift) => (bits >> shift) & 3);
	return `${value} (cells ${cells.join("")}, ll ${(bits >> 6) & 3}, ` +
		`aaa ${(bits >> 3) & 7}, bbb ${bits & 7})`;
}

// Write the pixels as an 8-bit RGB or RGBA PNG,
// with Exif orientation applied (the original ignores it, and lrlqip applies it)
// and any colour profile converted to sRGB by sharp.
async function losslessCopy(file, destination) {
	await sharp(file).rotate().toColourspace("srgb").png().toFile(destination);
}

const files = [];
for (const input of inputs) {
	try {
		files.push(...(await findImages(input)));
	} catch (error) {
		die(error.message);
	}
}
if (files.length === 0) die("no images found");

const binary = await findBinary();
const temporary = await mkdtemp(path.join(tmpdir(), "lrlqip-oracle-"));

const groups = new Map();
function tally(group, matched) {
	const counts = groups.get(group) ?? { matched: 0, total: 0 };
	counts.total += 1;
	if (matched) counts.matched += 1;
	groups.set(group, counts);
}

let failed = false;
let errors = 0;
const mismatches = [];
try {
	for (const [index, file] of files.entries()) {
		try {
			const metadata = await sharp(file).metadata();
			const profile = metadata.icc !== undefined;
			// A known difference: lrlqip doesn't reproduce libvips's upscaling.
			const tiny = metadata.width < 3 || metadata.height < 2;
			const notes = [];
			if (profile) notes.push("has a colour profile");
			if (tiny) notes.push("smaller than 3x2");
			if ((metadata.orientation ?? 1) !== 1) notes.push(`Exif orientation ${metadata.orientation}`);

			const copy = path.join(temporary, `${index}.png`);
			await losslessCopy(file, copy);
			const subjects = [["lossless copies", copy]];
			if (options.originals) subjects.push(["original files", path.resolve(file)]);

			for (const [subject, subjectFile] of subjects) {
				const [actual, expected] = await Promise.all([
					ours(binary, subjectFile),
					theirs(subjectFile),
				]);
				const matched = actual === expected;
				// Only lossless copies of images of a normal size
				// are expected to match without exception.
				// Their profiles have already been applied, by sharp, for both encoders,
				// so only the originals say anything about how the two treat profiles.
				let group = subject;
				if (tiny) group += ", smaller than 3x2";
				else if (subject === "original files" && profile) group += ", with a colour profile";
				tally(group, matched);
				if (matched) continue;
				if (subject === "lossless copies" && !tiny) failed = true;
				print(`mismatch (${subject}): ${file}${notes.length ? ` [${notes.join("; ")}]` : ""}`);
				print(`  lrlqip:   ${fields(actual)}`);
				print(`  original: ${fields(expected)}`);
				if (options.html !== undefined) {
					const picture = await thumbnail(subjectFile);
					mismatches.push({ file, subject, notes, actual, expected, picture });
				}
			}
		} catch (error) {
			errors += 1;
			print(`error: ${file}: ${error.message}`);
		}
	}
} finally {
	await rm(temporary, { recursive: true, force: true });
}

const summary = [...groups]
	.sort()
	.map(([group, { matched, total }]) => `${group}: ${matched}/${total} match`);
if (skipped > 0) summary.push(`skipped, being Jpeg XL: ${skipped}`);
if (errors > 0) summary.push(`errors: ${errors}`);
for (const line of summary) print(line);
process.exitCode = errors > 0 ? 2 : failed ? 1 : 0;

if (options.html !== undefined) {
	try {
		await writeReport(options.html, mismatches, summary);
		print(`wrote ${options.html}`);
	} catch (error) {
		die(error.message);
	}
}
