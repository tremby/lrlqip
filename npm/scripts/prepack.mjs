#!/usr/bin/env node
// Runs on `npm pack` and `npm publish` (npm's `prepack` hook).
// It makes the package directory complete and refuses to continue if it is not:
//
// 1. the npm version matches the crate version in ../Cargo.toml
// 2. the CSS-derived files are regenerated from ../lqip-decoder.css,
//    and the Typescript is compiled into dist/ (see build.mjs)
// 3. LICENCE and THIRD-PARTY-NOTICES.md are copied in
//    (the notices must travel with the stylesheet and the encoder)
// 4. every supported platform has an executable binary in vendor/
//
// Set LRLQIP_ALLOW_PARTIAL=1 to package with some binaries missing,
// for local experiments. Never do that for a real publish.

import { copyFileSync, existsSync, readFileSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "./build.mjs";
import { identify, readTargets } from "./targets.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const npmRoot = join(here, "..");
const repoRoot = join(npmRoot, "..");
const targets = readTargets();
const problems = [];

// 1. versions
const npmVersion = JSON.parse(readFileSync(join(npmRoot, "package.json"), "utf8")).version;
const cargoToml = readFileSync(join(repoRoot, "Cargo.toml"), "utf8");
const cargoVersion = /^\[package\][^[]*?^version\s*=\s*"([^"]+)"/ms.exec(cargoToml)?.[1];
if (!cargoVersion)
	problems.push("could not read the version from Cargo.toml");
else if (cargoVersion !== npmVersion)
	problems.push(`npm/package.json is ${npmVersion} but Cargo.toml is ${cargoVersion}; bump both together`);

// 2. generated files
build();

// 3. license files
for (const file of ["LICENCE", "THIRD-PARTY-NOTICES.md"])
	copyFileSync(join(repoRoot, file), join(npmRoot, file));

// 4. binaries
const missing = [];
for (const [key, target] of Object.entries(targets)) {
	const file = join(npmRoot, "vendor", key, target.exe);
	if (!existsSync(file)) {
		missing.push(key);
		continue;
	}
	const found = identify(readFileSync(file));
	if (found.format !== target.format || found.machine !== target.machine)
		problems.push(`vendor/${key}/${target.exe} is ${found.format}/${found.machine}, expected ${target.format}/${target.machine}`);
	if (target.exe === "lrlqip" && !(statSync(file).mode & 0o111))
		problems.push(`vendor/${key}/${target.exe} is not executable`);
}
if (missing.length) {
	const message = `no binary for: ${missing.join(", ")} (run scripts/build-release.sh from the repository root)`;
	if (process.env.LRLQIP_ALLOW_PARTIAL === "1")
		console.warn(`prepack: WARNING ${message}`);
	else
		problems.push(message);
}

if (problems.length) {
	console.error(`prepack: refusing to package:\n  - ${problems.join("\n  - ")}`);
	process.exit(1);
}
console.log(`prepack: ok (${npmVersion})`);
