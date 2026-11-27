import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "../scripts/build-css.mjs";
import { findZig, identify, windowsSynchronizationStub, withLibraryDir } from "../scripts/build-binaries.mjs";

build(); // index.js loads the generated declarations.cjs
const require = createRequire(import.meta.url);
const { binaryPath, supportedPlatforms } = require("../index.js");
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const targets = JSON.parse(readFileSync(join(root, "scripts", "targets.json"), "utf8"));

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

test("supportedPlatforms matches scripts/targets.json", () => {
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
	if (!existsSync(file)) return t.skip(`no vendor/${key} binary; run npm run build:binaries -- --host`);
	const found = identify(readFileSync(file));
	assert.equal(found.format, targets[key].format);
	assert.equal(found.machine, targets[key].machine);
});

// ------------------------------------------------- windows-gnu via zig

test("withLibraryDir adds a library path and keeps the flags already set", () => {
	const flags = (env) => env.CARGO_ENCODED_RUSTFLAGS.split("\x1f");
	assert.deepEqual(flags(withLibraryDir({}, "/x y")), ["-L", "native=/x y"]);
	assert.deepEqual(flags(withLibraryDir({ RUSTFLAGS: "-C target-cpu=native  -D warnings" }, "/d")), ["-C", "target-cpu=native", "-D", "warnings", "-L", "native=/d"]);
	assert.deepEqual(flags(withLibraryDir({ CARGO_ENCODED_RUSTFLAGS: "-C\x1fopt-level=3" }, "/d")), ["-C", "opt-level=3", "-L", "native=/d"]);
	const merged = withLibraryDir({ RUSTFLAGS: "-D warnings", PATH: "/bin" }, "/d");
	assert.equal(merged.RUSTFLAGS, undefined, "RUSTFLAGS would otherwise take precedence over the encoded form");
	assert.equal(merged.PATH, "/bin");
});

test("zig can link the Windows std's `synchronization` library once we provide it", (t) => {
	// Regression: zig's bundled mingw lacks this import library, so linking
	// x86_64-pc-windows-gnu failed with "unable to find dynamic system library".
	const zig = findZig();
	if (!zig) return t.skip("zig not installed");
	const dir = mkdtempSync(join(tmp, "win-"));
	const source = join(dir, "use.c");
	writeFileSync(source, "#include <windows.h>\nint main(void){LONG v=0,c=1;WakeByAddressSingle(&v);WaitOnAddress(&v,&c,sizeof v,0);return 0;}\n");
	const link = (...extra) =>
		spawnSync(zig[0], [...zig.slice(1), "cc", "-target", "x86_64-windows-gnu", source, ...extra, "-lsynchronization", "-o", join(dir, "use.exe")], { encoding: "utf8" });

	assert.notEqual(link().status, 0, "control: without the stub, the link is expected to fail");

	const stubDir = windowsSynchronizationStub(zig, dir, "x86_64");
	assert.match(readFileSync(join(stubDir, "libsynchronization.a"), "latin1"), /^!<arch>\n/);
	const linked = link("-L", stubDir);
	assert.equal(linked.status, 0, linked.stderr);
	assert.deepEqual(identify(readFileSync(join(dir, "use.exe"))), { format: "pe", machine: "x86_64" });
	assert.ok(readFileSync(join(dir, "use.exe")).includes("api-ms-win-core-synch-l1-2-0"));
});
