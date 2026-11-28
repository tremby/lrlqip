import assert from "node:assert/strict";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "../scripts/build-css.mjs";
import { identify, readTargets } from "../scripts/targets.mjs";

build(); // index.js loads the generated declarations.cjs
const require = createRequire(import.meta.url);
const { binaryPath, supportedPlatforms } = require("../index.js");
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const targets = readTargets();

const tmp = mkdtempSync(join(tmpdir(), "lrlqip-vendor-"));
after(() => rmSync(tmp, { recursive: true, force: true }));

function fakeVendor(...keys) {
	const dir = mkdtempSync(join(tmp, "v-"));
	for (const key of keys) {
		const exe = key.startsWith("win32") ? "lrlqip.exe" : "lrlqip";
		mkdirSync(join(dir, key), { recursive: true });
		writeFileSync(join(dir, key, exe), "fake");
		chmodSync(join(dir, key, exe), 0o755);
	}
	return dir;
}

test("supportedPlatforms matches scripts/targets.txt", () => {
	assert.deepEqual([...supportedPlatforms].sort(), Object.keys(targets).sort());
});

test("each platform resolves to its own binary", () => {
	const vendorDir = fakeVendor(...supportedPlatforms);
	for (const key of supportedPlatforms) {
		const [platform, arch] = key.split("-");
		const exe = platform === "win32" ? "lrlqip.exe" : "lrlqip";
		assert.equal(binaryPath({ platform, arch, env: {}, vendorDir }), join(vendorDir, key, exe));
	}
});

test("windows on arm64 falls back to the x64 binary, but prefers its own", () => {
	const only64 = fakeVendor("win32-x64");
	assert.equal(binaryPath({ platform: "win32", arch: "arm64", env: {}, vendorDir: only64 }), join(only64, "win32-x64", "lrlqip.exe"));
	const both = fakeVendor("win32-x64", "win32-arm64");
	assert.equal(binaryPath({ platform: "win32", arch: "arm64", env: {}, vendorDir: both }), join(both, "win32-arm64", "lrlqip.exe"));
});

test("an unsupported platform gets an explanation, not a stack trace from spawn", () => {
	const vendorDir = fakeVendor(...supportedPlatforms);
	assert.throws(
		() => binaryPath({ platform: "freebsd", arch: "x64", env: {}, vendorDir }),
		(error) => /no lrlqip binary for freebsd-x64/.test(error.message) && /LRLQIP_BINARY/.test(error.message) && /linux-x64/.test(error.message),
	);
});

test("a supported platform whose binary was not built is reported the same way", () => {
	const vendorDir = fakeVendor("linux-x64");
	assert.throws(() => binaryPath({ platform: "darwin", arch: "arm64", env: {}, vendorDir }), /no lrlqip binary for darwin-arm64/);
});

test("LRLQIP_BINARY overrides everything, even on an unsupported platform", () => {
	assert.equal(binaryPath({ platform: "freebsd", arch: "x64", env: { LRLQIP_BINARY: "/opt/lrlqip" }, vendorDir: tmp }), "/opt/lrlqip");
});

test("a binary that lost its executable bit gets it back", { skip: process.platform === "win32" }, () => {
	const vendorDir = fakeVendor("linux-x64");
	const file = join(vendorDir, "linux-x64", "lrlqip");
	chmodSync(file, 0o644);
	assert.equal(statSync(file).mode & 0o111, 0);
	binaryPath({ platform: "linux", arch: "x64", env: {}, vendorDir });
	assert.notEqual(statSync(file).mode & 0o111, 0);
});

test("identify reads the architecture from ELF, Mach-O and PE headers", () => {
	const elf = (machine) => {
		const b = Buffer.alloc(64);
		b.writeUInt32BE(0x7f454c46, 0);
		b.writeUInt16LE(machine, 18);
		return b;
	};
	const macho = (cpu) => {
		const b = Buffer.alloc(32);
		b.writeUInt32LE(0xfeedfacf, 0);
		b.writeUInt32LE(cpu, 4);
		return b;
	};
	const pe = (machine) => {
		const b = Buffer.alloc(0x100);
		b.writeUInt16LE(0x5a4d, 0);
		b.writeUInt32LE(0x80, 0x3c);
		b.writeUInt32LE(0x00004550, 0x80);
		b.writeUInt16LE(machine, 0x84);
		return b;
	};
	assert.deepEqual(identify(elf(0x3e)), { format: "elf", machine: "x86_64" });
	assert.deepEqual(identify(elf(0xb7)), { format: "elf", machine: "aarch64" });
	assert.deepEqual(identify(macho(0x01000007)), { format: "macho", machine: "x86_64" });
	assert.deepEqual(identify(macho(0x0100000c)), { format: "macho", machine: "aarch64" });
	assert.deepEqual(identify(pe(0x8664)), { format: "pe", machine: "x86_64" });
	assert.deepEqual(identify(pe(0xaa64)), { format: "pe", machine: "aarch64" });
	assert.equal(identify(Buffer.from("#!/bin/sh\n")).format, "unknown");
	assert.equal(identify(Buffer.alloc(0)).format, "unknown");
});

test("identify agrees with the real binary built for this machine, if there is one", (t) => {
	const key = `${process.platform}-${process.arch}`;
	const file = join(root, "vendor", key, targets[key]?.exe ?? "lrlqip");
	if (!existsSync(file)) return t.skip(`no vendor/${key} binary; run cargo build --release and copy target/release/lrlqip there`);
	const found = identify(readFileSync(file));
	assert.equal(found.format, targets[key].format);
	assert.equal(found.machine, targets[key].machine);
});

test("readTargets parses the table, ignoring comments and blank lines", () => {
	const file = join(tmp, "table.txt");
	writeFileSync(file, "# comment\n\nx86_64-unknown-linux-musl   linux-x64   lrlqip   elf   x86_64\n  # indented comment\naarch64-apple-darwin darwin-arm64 lrlqip macho aarch64\n");
	assert.deepEqual(readTargets(file), {
		"linux-x64": { rust: "x86_64-unknown-linux-musl", exe: "lrlqip", format: "elf", machine: "x86_64" },
		"darwin-arm64": { rust: "aarch64-apple-darwin", exe: "lrlqip", format: "macho", machine: "aarch64" },
	});
	writeFileSync(file, "too few columns\n");
	assert.throws(() => readTargets(file), /bad row/);
});

test("the real table has the five platforms and each row's format matches its OS", () => {
	assert.deepEqual(Object.keys(targets), ["linux-x64", "linux-arm64", "darwin-x64", "darwin-arm64", "win32-x64"]);
	for (const [key, target] of Object.entries(targets)) {
		const os = key.split("-")[0];
		assert.equal(target.format, { linux: "elf", darwin: "macho", win32: "pe" }[os], key);
		assert.equal(target.exe, os === "win32" ? "lrlqip.exe" : "lrlqip", key);
	}
});
