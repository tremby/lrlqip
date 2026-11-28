// The encoder side of the package: finding the native `lrlqip` binary.
// This is Node only and is built as CommonJS (see scripts/build.mjs);
// the decoder, which can end up in browser bundles, lives in its own module.

import * as fs from "node:fs";
import * as path from "node:path";

/** Platforms with a bundled binary, as `${process.platform}-${process.arch}`. */
export const supportedPlatforms = ["linux-x64", "linux-arm64", "darwin-x64", "darwin-arm64", "win32-x64"] as const;

/** Binaries to try for a platform, best first. */
function candidates(platform: string, arch: string): string[] {
	const key = `${platform}-${arch}`;
	// Windows on ARM runs x64 binaries under emulation.
	if (key === "win32-arm64") return [key, "win32-x64"];
	return [key];
}

export interface BinaryPathOptions {
	platform?: string;
	arch?: string;
	env?: NodeJS.ProcessEnv;
	vendorDir?: string;
}

/**
 * Absolute path of the `lrlqip` executable for this machine.
 * Set `LRLQIP_BINARY` to use a binary of your own instead.
 *
 * The options exist for testing.
 */
export function binaryPath({
	platform = process.platform,
	arch = process.arch,
	env = process.env,
	// This file is dist/cjs/encoder.js
	vendorDir = path.join(__dirname, "..", "..", "vendor"),
}: BinaryPathOptions = {}): string {
	if (env.LRLQIP_BINARY) return env.LRLQIP_BINARY;

	const exe = platform === "win32" ? "lrlqip.exe" : "lrlqip";
	for (const key of candidates(platform, arch)) {
		const file = path.join(vendorDir, key, exe);
		if (fs.existsSync(file)) {
			makeExecutable(file, platform);
			return file;
		}
	}
	throw new Error(
		`no lrlqip binary for ${platform}-${arch} (supported: ${supportedPlatforms.join(", ")}). ` +
			`Build one from source with \`cargo build --release\` and point LRLQIP_BINARY at it.`,
	);
}

/** Some package managers and extractors drop the executable bit; put it back. */
function makeExecutable(file: string, platform: string): void {
	if (platform === "win32") return;
	try {
		fs.accessSync(file, fs.constants.X_OK);
	} catch {
		try {
			fs.chmodSync(file, 0o755);
		} catch {
			// Read-only install location: let the spawn report the real problem.
		}
	}
}
