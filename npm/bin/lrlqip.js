#!/usr/bin/env node
"use strict";

// Thin launcher for the native binary. Arguments, stdin, stdout, stderr and
// the exit status all pass straight through, so the CLI behaves exactly like
// the Rust one (including exit status 2 for images with transparency).

const { spawnSync } = require("node:child_process");
const { binaryPath } = require("../index.js");

let binary;
try {
	binary = binaryPath();
} catch (error) {
	console.error(`lrlqip: ${error.message}`);
	process.exit(1);
}

const result = spawnSync(binary, process.argv.slice(2), { stdio: "inherit", windowsHide: true });

if (result.error) {
	console.error(`lrlqip: could not run ${binary}: ${result.error.message}`);
	process.exit(1);
}
if (result.signal) {
	// Die from the same signal so shells see the same thing.
	process.kill(process.pid, result.signal);
}
process.exit(result.status ?? 1);
