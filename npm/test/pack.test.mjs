// End to end: `npm pack`, install the tarball into a throwaway project,
// and use it the way a web developer would.
// Needs a binary for this machine in vendor/
// (`cargo build --release`, then copy target/release/lrlqip to npm/vendor/<platform>/);
// skips otherwise.

import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, before, describe, test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { deflateSync } from "node:zlib";
import * as sass from "sass";
import { compile } from "tailwindcss";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const hostKey = `${process.platform}-${process.arch}`;
const exe = process.platform === "win32" ? "lrlqip.exe" : "lrlqip";
const haveBinary = existsSync(join(root, "vendor", hostKey, exe));
const npm = process.platform === "win32" ? "npm.cmd" : "npm";

// ------------------------------------------------------------ PNG fixtures

const crcTable = Array.from({ length: 256 }, (_, n) => {
	let c = n;
	for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
	return c >>> 0;
});
function crc32(buffer) {
	let c = 0xffffffff;
	for (const byte of buffer) c = crcTable[(c ^ byte) & 0xff] ^ (c >>> 8);
	return (c ^ 0xffffffff) >>> 0;
}
function chunk(type, data) {
	const out = Buffer.alloc(12 + data.length);
	out.writeUInt32BE(data.length, 0);
	out.write(type, 4, "ascii");
	data.copy(out, 8);
	out.writeUInt32BE(crc32(out.subarray(4, 8 + data.length)), 8 + data.length);
	return out;
}
/** A w*h PNG; `pixel(x, y)` returns [r, g, b] or [r, g, b, a] (4 channels if any pixel has alpha). */
function png(w, h, pixel, channels) {
	const raw = Buffer.alloc(h * (1 + w * channels));
	for (let y = 0; y < h; y++) {
		raw[y * (1 + w * channels)] = 0;
		for (let x = 0; x < w; x++) {
			const p = pixel(x, y);
			for (let c = 0; c < channels; c++) raw[y * (1 + w * channels) + 1 + x * channels + c] = p[c] ?? 255;
		}
	}
	const header = Buffer.alloc(13);
	header.writeUInt32BE(w, 0);
	header.writeUInt32BE(h, 4);
	header[8] = 8;
	header[9] = channels === 4 ? 6 : 2;
	return Buffer.concat([
		Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
		chunk("IHDR", header),
		chunk("IDAT", deflateSync(raw)),
		chunk("IEND", Buffer.alloc(0)),
	]);
}

// -------------------------------------------------------------------- tests

describe("packed and installed", { skip: !haveBinary && `no vendor/${hostKey} binary; run cargo build --release and copy target/release/lrlqip there` }, () => {
	let dir, project, pkg, files, requireFromProject;

	before(() => {
		dir = mkdtempSync(join(tmpdir(), "lrlqip-pack-"));
		const packed = execFileSync(npm, ["pack", "--json", "--pack-destination", dir], {
			cwd: root,
			encoding: "utf8",
			env: { ...process.env, LRLQIP_ALLOW_PARTIAL: "1" },
			shell: process.platform === "win32",
		});
		const info = JSON.parse(packed.slice(packed.indexOf("[")))[0];
		files = info.files.map((f) => f.path);
		project = join(dir, "project");
		mkdirSync(project);
		writeFileSync(join(project, "package.json"), '{"name":"consumer","private":true}');
		execFileSync(npm, ["install", "--no-audit", "--no-fund", "--ignore-scripts", join(dir, info.filename)], {
			cwd: project,
			stdio: "pipe",
			shell: process.platform === "win32",
		});
		pkg = join(project, "node_modules", "lrlqip");
		requireFromProject = createRequire(join(project, "x.js"));
	});
	after(() => dir && rmSync(dir, { recursive: true, force: true }));

	const cli = (...args) => spawnSync(process.execPath, [join(pkg, "bin", "lrlqip.js"), ...args], { encoding: "utf8", cwd: project });

	test("the tarball contains what it should and nothing else", () => {
		for (const wanted of [
			"package.json",
			"dist/cjs/tailwind.js",
			"dist/cjs/tailwind.d.ts",
			"dist/cjs/encoder.js",
			"dist/cjs/encoder.d.ts",
			"dist/cjs/decoder.js",
			"dist/cjs/decoder.d.ts",
			"dist/esm/encoder.js",
			"dist/esm/encoder.d.ts",
			"dist/esm/decoder.js",
			"dist/esm/decoder.d.ts",
			"decoder/decoder.css",
			"decoder/sass.scss",
			"LICENCE",
			"THIRD-PARTY-NOTICES.md",
			"bin/lrlqip.js",
			`vendor/${hostKey}/${exe}`,
		]) {
			assert.ok(files.includes(wanted), `missing ${wanted}; got ${files.join(", ")}`);
		}
		for (const path of files) assert.ok(!/^(scripts|test|src|node_modules)\//.test(path), `should not ship ${path}`);
	});

	test("the shipped stylesheet is the repository's, verbatim", () => {
		assert.equal(readFileSync(join(pkg, "decoder", "decoder.css"), "utf8"), readFileSync(join(root, "..", "lqip-decoder.css"), "utf8"));
	});

	test("every documented import path resolves", () => {
		for (const path of [
			"lrlqip/encoder",
			"lrlqip/decoder",
			"lrlqip/decoder/decoder.css",
			"lrlqip/decoder/sass",
			"lrlqip/decoder/sass.scss",
			"lrlqip/decoder/tailwind",
			"lrlqip/package.json",
		]) {
			assert.ok(requireFromProject.resolve(path), path);
		}
		for (const path of ["lrlqip/scripts/build-css.mjs", "lrlqip/lqip-decoder.css", "lrlqip/mixins", "lrlqip/tailwind"]) {
			assert.throws(() => requireFromProject.resolve(path), path);
		}
	});

	test("every file the exports map points at is in the package", () => {
		const targets = [];
		const walk = (value) => (typeof value === "string" ? targets.push(value) : Object.values(value).forEach(walk));
		const manifest = JSON.parse(readFileSync(join(pkg, "package.json"), "utf8"));
		walk(manifest.exports);
		for (const target of targets) assert.ok(existsSync(join(pkg, target)), `${target} is exported but missing`);
	});

	test("the stylesheet counts as a side effect, so bundlers keep a bare import of it", () => {
		const { sideEffects } = JSON.parse(readFileSync(join(pkg, "package.json"), "utf8"));
		assert.ok(Array.isArray(sideEffects) && sideEffects.includes("*.css"), JSON.stringify(sideEffects));
	});

	test("there is no root export, so importing the package never loads both halves", () => {
		assert.throws(() => requireFromProject.resolve("lrlqip"));
	});

	/** Run a module of `source` in the project and return what it printed as Json. */
	const runModule = (name, source) => {
		const file = join(project, name);
		writeFileSync(file, source);
		const result = spawnSync(process.execPath, [file], { encoding: "utf8", cwd: project });
		assert.equal(result.status, 0, result.stderr);
		return JSON.parse(result.stdout);
	};

	test("the encoder and decoder can be imported as ES modules", () => {
		const got = runModule(
			"esm.mjs",
			`import { binaryPath } from "lrlqip/encoder";
			import { selector, declarations } from "lrlqip/decoder";
			import { existsSync } from "node:fs";
			console.log(JSON.stringify({ exists: existsSync(binaryPath()), selector, count: Object.keys(declarations).length }));`,
		);
		assert.deepEqual(got.exists, true);
		assert.equal(typeof got.selector, "string");
		assert.equal(got.count, 22);
	});

	test("the encoder and decoder can be required as CommonJS", () => {
		const got = runModule(
			"cjs.cjs",
			`const { binaryPath } = require("lrlqip/encoder");
			const { selector, declarations } = require("lrlqip/decoder");
			console.log(JSON.stringify({ exists: require("node:fs").existsSync(binaryPath()), selector, count: Object.keys(declarations).length }));`,
		);
		assert.deepEqual(got.exists, true);
		assert.equal(typeof got.selector, "string");
		assert.equal(got.count, 22);
	});

	describe("cli", () => {
		const image = png(40, 30, (x, y) => [x * 6, y * 8, 128], 3);
		const direct = (args, options = {}) => spawnSync(join(root, "vendor", hostKey, exe), args, { encoding: "utf8", ...options });

		test("prints the same integer as the Rust binary", () => {
			const file = join(dir, "photo.png");
			writeFileSync(file, image);
			const viaNode = cli(file);
			assert.equal(viaNode.status, 0, viaNode.stderr);
			assert.match(viaNode.stdout, /^-?\d+\n$/);
			assert.equal(viaNode.stdout, direct([file]).stdout);
			const value = Number(viaNode.stdout);
			assert.ok(value >= -(2 ** 19) && value < 2 ** 19);
		});

		test("reads stdin with `-`", () => {
			const file = join(dir, "photo.png");
			writeFileSync(file, image);
			const piped = spawnSync(process.execPath, [join(pkg, "bin", "lrlqip.js"), "-"], { input: image, encoding: "utf8" });
			assert.equal(piped.status, 0, piped.stderr);
			assert.equal(piped.stdout, direct([file]).stdout);
		});

		test("exit status 2 and nothing on stdout for an image with transparency", () => {
			const file = join(dir, "see-through.png");
			writeFileSync(file, png(8, 8, (x) => [200, 10, 10, x < 4 ? 0 : 255], 4));
			const result = cli(file);
			assert.equal(result.status, 2);
			assert.equal(result.stdout, "");
			assert.match(result.stderr, /transparen/i);
		});

		test("exit status 1 for a missing file, with the message passed through", () => {
			const result = cli(join(dir, "nope.png"));
			assert.equal(result.status, 1);
			assert.match(result.stderr, /nope\.png/);
		});

		test("--help works and exits 0", () => {
			const result = cli("--help");
			assert.equal(result.status, 0);
			assert.match(result.stdout, /Usage: lrlqip/);
		});

		describe("several images", () => {
			let work;
			before(() => {
				work = join(dir, "several");
				mkdirSync(join(work, "imgs", "sub"), { recursive: true });
				writeFileSync(join(work, "imgs", "a.png"), image);
				writeFileSync(join(work, "imgs", "sub", "b.png"), png(40, 30, (x, y) => [y * 8, 200 - x * 4, x * 2], 3));
				writeFileSync(join(work, "imgs", "clear.png"), png(8, 8, (x) => [200, 10, 10, x < 4 ? 0 : 255], 4));
			});
			const inWork = (...args) => spawnSync(process.execPath, [join(pkg, "bin", "lrlqip.js"), ...args], { encoding: "utf8", cwd: work });
			const single = (file) => Number(direct([join(work, file)]).stdout);

			test("a directory with --format prints keyed results, like the Rust binary", () => {
				const result = inWork("-f", "tsv", "imgs");
				assert.equal(result.status, 0, result.stderr);
				assert.equal(result.stdout, direct(["-f", "tsv", "imgs"], { cwd: work }).stdout);
				assert.equal(result.stdout, `imgs/a.png\t${single("imgs/a.png")}\nimgs/sub/b.png\t${single("imgs/sub/b.png")}\n`);
				assert.match(result.stderr, /2 computed, 0 skipped, 1 transparent, 0 failed/);
			});

			test("several inputs without a format or datafile is an error", () => {
				const result = inWork("imgs/a.png", "imgs/sub/b.png");
				assert.equal(result.status, 1);
				assert.equal(result.stdout, "");
				assert.match(result.stderr, /--format/);
			});

			test("a datafile is written, then reused", () => {
				const first = inWork("--strip", "1", "-d", "lqip.json", "imgs");
				assert.equal(first.status, 0, first.stderr);
				assert.equal(first.stdout, "");
				const data = JSON.parse(readFileSync(join(work, "lqip.json"), "utf8"));
				assert.deepEqual(Object.keys(data), ["a.png", "sub/b.png"]);
				assert.equal(data["a.png"].lqip, single("imgs/a.png"));
				assert.match(data["a.png"].hash, /^[0-9a-f]{64}$/);
				assert.equal(typeof data["a.png"].version, "number");

				const before = readFileSync(join(work, "lqip.json"), "utf8");
				const second = inWork("--strip", "1", "-d", "lqip.json", "imgs");
				assert.equal(second.status, 0, second.stderr);
				assert.match(second.stderr, /0 computed, 2 skipped/);
				assert.equal(readFileSync(join(work, "lqip.json"), "utf8"), before);
			});
		});

		test("an unsupported platform fails with a clear message and exit 1", () => {
			const result = spawnSync(
				process.execPath,
				["-e", `Object.defineProperty(process,"platform",{value:"plan9"});process.argv=[process.argv[0],"x"];require(${JSON.stringify(join(pkg, "bin", "lrlqip.js"))})`],
				{ encoding: "utf8" },
			);
			assert.equal(result.status, 1);
			assert.match(result.stderr, /no lrlqip binary for plan9/);
		});

		test("the installed .bin link runs", { skip: process.platform === "win32" }, () => {
			const file = join(dir, "photo.png");
			writeFileSync(file, image);
			const result = spawnSync(join(project, "node_modules", ".bin", "lrlqip"), [file], { encoding: "utf8" });
			assert.equal(result.status, 0, result.stderr);
			assert.equal(result.stdout, direct([file]).stdout);
		});
	});

	describe("javascript api", () => {
		const image = png(40, 30, (x, y) => [x * 6, y * 8, 128], 3);
		const other = png(40, 30, (x, y) => [y * 8, 200 - x * 4, x * 2], 3);
		const clear = png(8, 8, () => [200, 10, 10, 40], 4);
		const direct = (file, ...args) => Number(spawnSync(join(root, "vendor", hostKey, exe), [...args, file], { encoding: "utf8" }).stdout);
		let work;

		before(() => {
			work = join(dir, "api");
			for (const [file, bytes] of [
				["imgs/a.png", image],
				["imgs/sub/b.png", other],
				["imgs/clear.png", clear],
				["-x.png", image],
				["broken/bad.png", Buffer.from("this is not an image")],
				["dup/a.png", other],
			]) {
				mkdirSync(dirname(join(work, file)), { recursive: true });
				writeFileSync(join(work, file), bytes);
			}
		});

		/** Run `body` (async code using `encoder`) as an ES module and as CommonJS, check they agree, return what it printed. */
		const api = (body) => {
			const wrap = (head) => `${head}\nprocess.chdir(${JSON.stringify(work)});\n(async () => {\n${body}\n})().catch((e) => { console.error(e); process.exit(1); });`;
			const esm = runModule("api.mjs", wrap('import * as encoder from "lrlqip/encoder";\nimport { readFileSync } from "node:fs";'));
			const cjs = runModule("api.cjs", wrap('const encoder = require("lrlqip/encoder");\nconst { readFileSync } = require("node:fs");'));
			assert.deepEqual(cjs, esm);
			return esm;
		};
		const a = () => direct(join(work, "imgs/a.png"));
		const b = () => direct(join(work, "imgs/sub/b.png"));

		test("encode takes a path or bytes and gives the integer the CLI prints", () => {
			const got = api(`console.log(JSON.stringify({
				path: await encoder.encode("imgs/a.png"),
				bytes: await encoder.encode(readFileSync("imgs/a.png")),
				view: await encoder.encode(new Uint8Array(readFileSync("imgs/sub/b.png"))),
			}));`);
			assert.deepEqual(got, { path: a(), bytes: a(), view: b() });
		});

		test("encode resolves to null for a transparent image", () => {
			const got = api(`console.log(JSON.stringify({
				path: await encoder.encode("imgs/clear.png"),
				bytes: await encoder.encode(readFileSync("imgs/clear.png")),
			}));`);
			assert.deepEqual(got, { path: null, bytes: null });
		});

		test("encode composites a transparent image onto a background", () => {
			const got = api(`console.log(JSON.stringify({
				path: await encoder.encode("imgs/clear.png", { background: "#fff" }),
				bytes: await encoder.encode(readFileSync("imgs/clear.png"), { background: "fff" }),
				named: await encoder.encode("imgs/clear.png", { background: "white" }),
				opaque: await encoder.encode("imgs/a.png", { background: "#000" }),
				bad: await encoder.encode("imgs/a.png", { background: "red" }).catch((e) => e.message),
			}));`);
			const white = direct(join(work, "imgs/clear.png"), "-b", "fff");
			assert.ok(Number.isInteger(white));
			assert.deepEqual(got, { path: white, bytes: white, named: white, opaque: a(), bad: got.bad });
			assert.match(got.bad, /hex colour/);
		});

		test("encode rejects, with the reason, when the image can't be read or decoded", () => {
			const got = api(`const fail = (p) => p.then(() => "resolved", (e) => e.message);
				console.log(JSON.stringify({
					missing: await fail(encoder.encode("no-such.png")),
					junk: await fail(encoder.encode(readFileSync("broken/bad.png"))),
				}));`);
			assert.match(got.missing, /no-such\.png/);
			assert.notEqual(got.junk, "resolved");
			assert.ok(got.junk.length > 0);
		});

		test("a path that starts with a dash is a path, not an option", () => {
			const got = api(`console.log(JSON.stringify([await encoder.encode("-x.png"), await encoder.encode("./-x.png")]));`);
			assert.deepEqual(got, [a(), a()]);
		});

		test("encodeMany gives integers by key, without transparent images", () => {
			const got = api(`console.log(JSON.stringify(await encoder.encodeMany(["imgs"])));`);
			assert.deepEqual(got, { "imgs/a.png": a(), "imgs/sub/b.png": b() });
		});

		test("encodeMany takes strip, prefix, and jobs, files as well as directories, and a dash-named file", () => {
			const got = api(`console.log(JSON.stringify([
				await encoder.encodeMany(["imgs"], { strip: 1, jobs: 2 }),
				await encoder.encodeMany(["imgs/a.png"], { strip: 1, prefix: "-/" }),
				await encoder.encodeMany(["-x.png", "imgs/a.png"]),
				await encoder.encodeMany([]),
			]));`);
			assert.deepEqual(got, [
				{ "a.png": a(), "sub/b.png": b() },
				{ "-/a.png": a() },
				{ "-x.png": a(), "imgs/a.png": a() },
				{},
			]);
		});

		test("encodeMany includes transparent images given a background", () => {
			const got = api(`console.log(JSON.stringify(await encoder.encodeMany(["imgs"], { background: "#fff" })));`);
			const white = direct(join(work, "imgs/clear.png"), "-b", "fff");
			assert.deepEqual(got, { "imgs/a.png": a(), "imgs/clear.png": white, "imgs/sub/b.png": b() });
		});

		test("encodeMany rejects, with no partial result, on a failed image or an invalid request", () => {
			const got = api(`const fail = (p) => p.then(() => "resolved", (e) => e.name + ": " + e.message);
				console.log(JSON.stringify({
					corrupt: await fail(encoder.encodeMany(["imgs", "broken"])),
					missing: await fail(encoder.encodeMany(["imgs", "nope"])),
					duplicate: await fail(encoder.encodeMany(["imgs/a.png", "dup/a.png"], { strip: 1 })),
					strip: await fail(encoder.encodeMany(["imgs"], { strip: -1 })),
					jobs: await fail(encoder.encodeMany(["imgs"], { jobs: 0 })),
				}));`);
			assert.match(got.corrupt, /bad\.png/);
			assert.match(got.missing, /nope/);
			assert.match(got.duplicate, /a\.png/);
			assert.match(got.strip, /^RangeError/);
			assert.match(got.jobs, /^RangeError/);
		});

		test("the types work for ES modules and CommonJS consumers", () => {
			const consumer = `
				import { encode, encodeMany, binaryPath } from "lrlqip/encoder";
				import { selector, declarations } from "lrlqip/decoder";

				const one: Promise<number | null> = encode("a.png");
				const bytes: Promise<number | null> = encode(new Uint8Array(0));
				const many: Promise<Record<string, number>> = encodeMany(["img"], { strip: 1, prefix: "/", jobs: 2, background: "#fff" });
				const flat: Promise<number | null> = encode("a.png", { background: "#fff" });
				const path: string = binaryPath();
				const sel: string = selector;
				const first: "mod(round(down, calc((var(--lqip) + 524288) / 262144)), 4)" = declarations["--lqip-ca"];

				// @ts-expect-error a number isn't an image
				encode(5);
				// @ts-expect-error no such option
				encodeMany(["img"], { nope: 1 });
				// @ts-expect-error the decoder doesn't have the encoder's functions
				import { encode as nope } from "lrlqip/decoder";
				// @ts-expect-error the declarations are read-only
				declarations["--lqip-ca"] = "x";

				// @ts-expect-error the background is a string
				encode("a.png", { background: 0xffffff });

				export { one, bytes, many, flat, path, sel, first };
			`;
			writeFileSync(join(project, "check.mts"), consumer);
			writeFileSync(join(project, "check.cts"), consumer);
			writeFileSync(
				join(project, "tsconfig.json"),
				JSON.stringify({
					compilerOptions: {
						module: "node16",
						moduleResolution: "node16",
						target: "es2022",
						strict: true,
						noEmit: true,
						skipLibCheck: true,
						types: ["node"],
						typeRoots: [join(root, "node_modules", "@types")],
					},
					include: ["check.mts", "check.cts"],
				}),
			);
			const tsc = join(root, "node_modules", "typescript", "bin", "tsc");
			const result = spawnSync(process.execPath, [tsc, "-p", "."], { encoding: "utf8", cwd: project });
			assert.equal(result.status, 0, result.stdout + result.stderr);
		});
	});

	describe("sass", () => {
		const check = (css, selector) => {
			assert.ok(css.includes(selector), `expected selector ${selector}`);
			assert.match(css, /--lqip-ca: mod\(round\(down,/);
			assert.match(css, /rgb\(from var\(--lqip-ca-clr\) r g b ?\/ ?50%\)/);
		};

		test("via the pkg: importer", () => {
			const { css } = sass.compileString('@use "pkg:lrlqip/decoder/sass" as lqip; @include lqip.rule(".lqip");', {
				importers: [new sass.NodePackageImporter(project)],
			});
			check(css, ".lqip {");
		});

		for (const specifier of ["lrlqip/decoder/sass", "lrlqip/decoder/sass.scss"]) {
			test(`via a load path on node_modules, as ${specifier}`, () => {
				const { css } = sass.compileString(`@use "${specifier}" as lqip; @include lqip.rule;`, {
					loadPaths: [join(project, "node_modules")],
				});
				check(css, "force-lqip");
			});
		}
	});

	test("tailwind 4 loads the plugin from the installed package", async () => {
		mkdirSync(join(project, "node_modules"), { recursive: true });
		const tailwindLink = join(project, "node_modules", "tailwindcss");
		if (!existsSync(tailwindLink)) symlinkSync(join(root, "node_modules", "tailwindcss"), tailwindLink, "dir");
		const compiler = await compile('@plugin "lrlqip/decoder/tailwind" { selector: ".lqip"; }', {
			base: project,
			loadModule: async (id, base) => {
				const path = requireFromProject.resolve(id);
				return { path, base, module: requireFromProject(id) };
			},
		});
		const css = compiler.build([]);
		assert.match(css, /\.lqip \{/);
		assert.match(css, /--lqip-ca: mod\(round\(down,/);
	});
});
