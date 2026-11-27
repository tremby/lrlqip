"use strict";

// Locates the prebuilt `lrlqip` binary for this platform.
//
// The binaries live in vendor/<platform>-<arch>/ and are built by
// scripts/build-binaries.mjs before the package is published. They are
// statically linked where the platform allows, so there is no separate glibc
// or musl variant on Linux.

const fs = require("node:fs");
const path = require("node:path");
const { selector, declarations } = require("./declarations.cjs");

/** Platforms with a bundled binary, as `${process.platform}-${process.arch}`. */
const supportedPlatforms = ["linux-x64", "linux-arm64", "darwin-x64", "darwin-arm64", "win32-x64"];

/** Binaries to try for a platform, best first. */
function candidates(platform, arch) {
	const key = `${platform}-${arch}`;
	// Windows on ARM runs x64 binaries under emulation.
	if (key === "win32-arm64") return [key, "win32-x64"];
	return [key];
}

/**
 * Absolute path of the `lrlqip` executable for this machine.
 * Set `LRLQIP_BINARY` to use a binary of your own instead.
 *
 * The `platform`, `arch`, `env` and `vendorDir` options exist for testing.
 *
 * @param {{ platform?: string, arch?: string, env?: NodeJS.ProcessEnv, vendorDir?: string }} [options]
 * @returns {string}
 */
function binaryPath({
	platform = process.platform,
	arch = process.arch,
	env = process.env,
	vendorDir = path.join(__dirname, "vendor"),
} = {}) {
	if (env.LRLQIP_BINARY) return env.LRLQIP_BINARY;

	const exe = platform === "win32" ? "lrlqip.exe" : "lrlqip";
	const tried = candidates(platform, arch);
	for (const key of tried) {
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
function makeExecutable(file, platform) {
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

module.exports = { binaryPath, supportedPlatforms, selector, declarations };
