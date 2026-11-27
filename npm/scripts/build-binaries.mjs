#!/usr/bin/env node
// Builds the native `lrlqip` binaries into vendor/<platform>-<arch>/ so that
// `npm pack` / `npm publish` can ship them. Runs locally; nothing is
// downloaded or uploaded.
//
//   node scripts/build-binaries.mjs                 all supported platforms
//   node scripts/build-binaries.mjs --targets linux-x64,darwin-arm64
//   node scripts/build-binaries.mjs --host          just this machine, plain `cargo build`
//   node scripts/build-binaries.mjs --tool cargo    use `cargo build --target` instead of zigbuild
//
// The crate has only pure-Rust dependencies, so every target can be built
// from one machine by letting Zig act as the linker (cargo-zigbuild).
// Prerequisites for the default mode:
//
//   * cargo-zigbuild  (`cargo install cargo-zigbuild --locked`)
//   * zig             (https://ziglang.org/download/, or `pip install ziglang`)
//   * the Rust standard library for each target
//                     (`rustup target add <triple>`; the script prints the missing ones)

import { spawnSync } from "node:child_process";
import { chmodSync, copyFileSync, existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const npmRoot = join(here, "..");
const repoRoot = join(npmRoot, "..");
const targets = JSON.parse(readFileSync(join(here, "targets.json"), "utf8"));
const hostKey = `${process.platform}-${process.arch}`;

// ---------------------------------------------------------------- arguments

function parseArgs(argv) {
	const options = { host: false, tool: "zigbuild", keys: Object.keys(targets) };
	for (let i = 0; i < argv.length; i++) {
		const arg = argv[i];
		if (arg === "--host") options.host = true;
		else if (arg === "--tool") options.tool = argv[++i];
		else if (arg === "--targets") options.keys = (argv[++i] ?? "").split(",").filter(Boolean);
		else if (arg === "-h" || arg === "--help") {
			console.log(readFileSync(fileURLToPath(import.meta.url), "utf8").split("\n").slice(1, 18).map((l) => l.replace(/^\/\/ ?/, "")).join("\n"));
			process.exit(0);
		} else fail(`unknown argument: ${arg}`);
	}
	if (!["zigbuild", "cargo"].includes(options.tool)) fail("--tool must be zigbuild or cargo");
	if (options.host) {
		if (!targets[hostKey]) fail(`this machine (${hostKey}) is not a supported platform: ${Object.keys(targets).join(", ")}`);
		options.keys = [hostKey];
	}
	for (const key of options.keys) if (!targets[key]) fail(`unknown platform ${key} (known: ${Object.keys(targets).join(", ")})`);
	return options;
}

function fail(message) {
	console.error(`build-binaries: ${message}`);
	process.exit(1);
}

// ------------------------------------------------------------------- helpers

function run(command, args, options = {}) {
	return spawnSync(command, args, { encoding: "utf8", cwd: repoRoot, ...options });
}

function succeeds(command, args) {
	const result = run(command, args, { stdio: "ignore" });
	return !result.error && result.status === 0;
}

/** How to invoke zig: on PATH, or installed from PyPI (`pip install ziglang`). */
export function findZig() {
	for (const command of [["zig"], ["python3", "-m", "ziglang"], ["python", "-m", "ziglang"]]) {
		if (succeeds(command[0], [...command.slice(1), "version"])) return command;
	}
	return null;
}

/**
 * Zig's bundled mingw-w64 has no import library for `synchronization`, which
 * Rust's standard library links on x86_64-pc-windows-gnu (thread parking uses
 * WaitOnAddress). Without it the link fails with "unable to find dynamic
 * system library "synchronization"". Generate a stand-in with `zig dlltool`;
 * the functions live in the api-ms-win-core-synch API set, as they do in
 * mingw-w64's own synchronization.def.
 */
export function windowsSynchronizationStub(zig, targetDir, machine) {
	const dlltoolMachines = { x86_64: "i386:x86-64", aarch64: "arm64" };
	const dir = join(targetDir, "lrlqip-winlibs", machine);
	mkdirSync(dir, { recursive: true });
	const def = join(dir, "synchronization.def");
	writeFileSync(def, "LIBRARY api-ms-win-core-synch-l1-2-0\nEXPORTS\nWaitOnAddress\nWakeByAddressAll\nWakeByAddressSingle\n");
	const result = run(zig[0], [...zig.slice(1), "dlltool", "-m", dlltoolMachines[machine], "-d", def, "-l", join(dir, "libsynchronization.a")]);
	if (result.status !== 0) fail(`zig dlltool failed to make the synchronization import library:\n${result.stderr}`);
	return dir;
}

/**
 * An environment that adds `-L native=<dir>` to the rustc flags, keeping any
 * flags already set in RUSTFLAGS / CARGO_ENCODED_RUSTFLAGS. (Flags from
 * .cargo/config files are not merged: setting either variable replaces them.)
 */
export function withLibraryDir(env, dir) {
	const existing = env.CARGO_ENCODED_RUSTFLAGS !== undefined
		? env.CARGO_ENCODED_RUSTFLAGS.split("\x1f").filter(Boolean)
		: (env.RUSTFLAGS ?? "").split(/\s+/).filter(Boolean);
	const { RUSTFLAGS, ...rest } = env;
	return { ...rest, CARGO_ENCODED_RUSTFLAGS: [...existing, "-L", `native=${dir}`].join("\x1f") };
}

/** What kind of executable is this, from its header bytes? */
export function identify(buffer) {
	if (buffer.length >= 20 && buffer.readUInt32BE(0) === 0x7f454c46) {
		const machines = { 0x3e: "x86_64", 0xb7: "aarch64" };
		return { format: "elf", machine: machines[buffer.readUInt16LE(18)] };
	}
	if (buffer.length >= 8 && buffer.readUInt32LE(0) === 0xfeedfacf) {
		const machines = { 0x01000007: "x86_64", 0x0100000c: "aarch64" };
		return { format: "macho", machine: machines[buffer.readUInt32LE(4)] };
	}
	if (buffer.length >= 0x40 && buffer.readUInt16LE(0) === 0x5a4d) {
		const pe = buffer.readUInt32LE(0x3c);
		if (buffer.length >= pe + 6 && buffer.readUInt32LE(pe) === 0x00004550) {
			const machines = { 0x8664: "x86_64", 0xaa64: "aarch64" };
			return { format: "pe", machine: machines[buffer.readUInt16LE(pe + 4)] };
		}
	}
	return { format: "unknown", machine: undefined };
}

function targetDirectory() {
	const result = run("cargo", ["metadata", "--format-version", "1", "--no-deps"], { maxBuffer: 64 << 20 });
	if (result.status !== 0) fail(`cargo metadata failed:\n${result.stderr}`);
	return JSON.parse(result.stdout).target_directory;
}

// ----------------------------------------------------------------- preflight

function preflight({ host, tool, keys }) {
	const problems = [];
	if (!succeeds("cargo", ["--version"])) problems.push("cargo not found on PATH");
	if (!host) {
		if (tool === "zigbuild") {
			if (!succeeds("cargo", ["zigbuild", "--help"])) problems.push("cargo-zigbuild not found: cargo install cargo-zigbuild --locked");
			// cargo-zigbuild also finds zig installed from PyPI as `python3 -m ziglang`.
			if (!findZig()) problems.push("zig not found on PATH: https://ziglang.org/download/ (or: pip install ziglang)");
		}
		for (const key of keys) {
			const triple = targets[key].rust;
			const libdir = run("rustc", ["--print", "target-libdir", "--target", triple]);
			if (libdir.status !== 0 || !existsSync(libdir.stdout.trim())) {
				problems.push(`Rust standard library for ${triple} is not installed: rustup target add ${triple}`);
			}
		}
	}
	if (problems.length) fail(`cannot build yet:\n  - ${problems.join("\n  - ")}`);
}

// --------------------------------------------------------------------- build

function build(key, { host, tool }, targetDir) {
	const target = targets[key];
	let args, produced;
	if (host) {
		args = ["build", "--release"];
		produced = join(targetDir, "release", target.exe);
	} else {
		args = [tool === "zigbuild" ? "zigbuild" : "build", "--release", "--target", target.rust];
		produced = join(targetDir, target.rust, "release", target.exe);
	}
	console.log(`\n==> ${key}: cargo ${args.join(" ")}`);
	let env = process.env;
	if (!host && tool === "zigbuild" && target.rust.includes("windows-gnu")) {
		env = withLibraryDir(env, windowsSynchronizationStub(findZig(), targetDir, target.machine));
	}
	const result = run("cargo", args, { stdio: "inherit", env });
	if (result.status !== 0) fail(`${key}: cargo failed`);
	if (!existsSync(produced)) fail(`${key}: expected output ${produced} is missing`);

	const found = identify(readFileSync(produced));
	if (found.format !== target.format || found.machine !== target.machine) {
		fail(`${key}: ${produced} is ${found.format}/${found.machine}, expected ${target.format}/${target.machine}`);
	}

	const destDir = join(npmRoot, "vendor", key);
	const dest = join(destDir, target.exe);
	mkdirSync(destDir, { recursive: true });
	copyFileSync(produced, dest);
	chmodSync(dest, 0o755);

	// Only a binary for this very machine can be run here.
	if (key === hostKey) {
		const smoke = run(dest, ["--help"]);
		if (smoke.status !== 0 || !smoke.stdout.includes("usage:")) fail(`${key}: built binary failed its --help smoke test`);
		console.log(`    smoke test passed`);
	} else {
		console.log(`    not run here (different platform); header check passed`);
	}
	console.log(`    -> vendor/${key}/${target.exe} (${(statSync(dest).size / 1024).toFixed(0)} KiB)`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
	const options = parseArgs(process.argv.slice(2));
	preflight(options);
	const targetDir = targetDirectory();
	for (const key of options.keys) build(key, options, targetDir);
	console.log(`\nbuilt: ${options.keys.join(", ")}`);
}
