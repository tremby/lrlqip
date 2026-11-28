// The release platform table (../../scripts/targets.txt)
// and an executable header check,
// shared by prepack and the tests.
// The binaries themselves are built by ../../scripts/build-release.sh.

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));

/** The table as { "linux-x64": { rust, exe, format, machine }, … }. */
export function readTargets(file = join(here, "..", "..", "scripts", "targets.txt")) {
	const targets = {};
	for (const line of readFileSync(file, "utf8").split("\n")) {
		if (/^\s*(#|$)/.test(line)) continue;
		const [rust, key, exe, format, machine] = line.trim().split(/\s+/);
		if (!machine) throw new Error(`bad row in ${file}: ${line}`);
		targets[key] = { rust, exe, format, machine };
	}
	return targets;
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
