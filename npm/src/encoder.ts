// The encoder side of the package: finding the native `lrlqip` binary.
// This is Node only and is built as CommonJS (see scripts/build.mjs);
// the decoder, which can end up in browser bundles, lives in its own module.

import { spawn } from "node:child_process";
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

// ---- running the binary ----

interface Finished {
	status: number | null;
	stdout: string;
	stderr: string;
}

/**
 * Run the binary with arguments, and optionally bytes on stdin.
 * Only rejects if it can't be run at all.
 */
function run(args: string[], input?: Uint8Array): Promise<Finished> {
	return new Promise((resolve, reject) => {
		let child;
		try {
			child = spawn(binaryPath(), args, { windowsHide: true, stdio: ["pipe", "pipe", "pipe"] });
		} catch (error) {
			reject(error);
			return;
		}
		const stdout: Buffer[] = [];
		const stderr: Buffer[] = [];
		child.stdout.on("data", (chunk: Buffer) => stdout.push(chunk));
		child.stderr.on("data", (chunk: Buffer) => stderr.push(chunk));
		// The binary may exit before reading all of its input; the exit status says what happened.
		child.stdin.on("error", () => {});
		child.on("error", reject);
		child.on("close", (status) => {
			resolve({
				status,
				stdout: Buffer.concat(stdout).toString("utf8"),
				stderr: Buffer.concat(stderr).toString("utf8"),
			});
		});
		child.stdin.end(input);
	});
}

/** A path as a command line argument: never an option, and never the stdin marker. */
function pathArgument(path: string): string {
	return path === "-" ? "./-" : path;
}

function failure(result: Finished): Error {
	const message = result.stderr.trim() || `lrlqip exited with status ${result.status}`;
	return new Error(message);
}

export interface EncodeOptions {
	/**
	 * Composite images with transparency onto this colour instead of refusing them.
	 * A hex colour such as `"#fff"` or `"#1a2b3c"`, or `"black"` or `"white"`.
	 */
	background?: string;
}

function backgroundArguments(background: string | undefined): string[] {
	return background === undefined ? [] : [`--background=${background}`];
}

/**
 * The integer for the `--lqip` custom property of one image.
 *
 * A string is the path of an image file; bytes are the contents of one.
 * Jpeg, PNG, WebP, Gif and Jpeg XL are supported.
 *
 * Resolves to `null` if the image has transparent pixels and no `background` was given,
 * since the scheme can't represent them.
 * Rejects if the image can't be read or decoded.
 *
 * This starts a process per call.
 * For many images use {@link encodeMany}.
 */
export async function encode(
	input: string | Uint8Array,
	{ background }: EncodeOptions = {},
): Promise<number | null> {
	const args = backgroundArguments(background);
	const result = typeof input === "string"
		? await run([...args, "--", pathArgument(input)])
		: await run([...args, "-"], input);
	if (result.status === 2) return null;
	if (result.status !== 0) throw failure(result);
	const value = Number(result.stdout.trim());
	if (!Number.isInteger(value))
		throw new Error(`unexpected output from lrlqip: ${result.stdout.trim()}`);
	return value;
}

export interface EncodeManyOptions extends EncodeOptions {
	/**
	 * Remove this many leading path segments from the keys.
	 * The root of an absolute path doesn't count as a segment.
	 */
	strip?: number;
	/** Add this to the start of every key, after `strip`, exactly as given. */
	prefix?: string;
	/** How many images to process at once; the default is the number of cores. */
	jobs?: number;
}

/**
 * The integers for many images, by path.
 *
 * Inputs are image files and directories,
 * which are searched recursively for Jpeg, PNG, WebP, Gif and Jpeg XL files
 * (skipping names that start with a dot).
 * The keys of the result are the paths with duplicate slashes and `.` segments removed
 * and `/` as the separator, less any `strip` leading segments,
 * and with any `prefix` added.
 * Images with transparent pixels have no entry, unless `background` is given.
 *
 * Rejects, with no partial result, if any image can't be read or decoded,
 * or if the inputs are invalid (a missing path, two files with the same key).
 */
export async function encodeMany(
	inputs: readonly string[],
	{ strip, prefix, jobs, background }: EncodeManyOptions = {},
): Promise<Record<string, number>> {
	if (inputs.length === 0) return {};
	const args = ["-q", "-f", "json", ...backgroundArguments(background)];
	if (strip !== undefined) {
		if (!Number.isInteger(strip) || strip < 0)
			throw new RangeError("strip must be a non-negative integer");
		args.push("--strip", String(strip));
	}
	if (prefix !== undefined) args.push(`--prefix=${prefix}`);
	if (jobs !== undefined) {
		if (!Number.isInteger(jobs) || jobs < 1)
			throw new RangeError("jobs must be a positive integer");
		args.push("--jobs", String(jobs));
	}
	args.push("--", ...inputs.map(pathArgument));

	const result = await run(args);
	if (result.status !== 0) throw failure(result);
	const parsed: unknown = JSON.parse(result.stdout);
	if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed))
		throw new Error("unexpected output from lrlqip");
	return parsed as Record<string, number>;
}
