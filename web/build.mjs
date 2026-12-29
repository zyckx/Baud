import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

process.chdir(fileURLToPath(new URL("../", import.meta.url)));
const target = "wasm32-unknown-unknown";
const profile = process.argv.includes("--debug") ? "dev" : "web";
const output = "dist/web";
const run = (command, args) => execFileSync(command, args, { stdio: "inherit" });

run("cargo", ["build", "--locked", "--target", target, "--profile", profile]);
const wasm = join(process.env.CARGO_TARGET_DIR || "target", target,
  profile === "dev" ? "debug" : "web", "serial-gpui.wasm");
mkdirSync(output, { recursive: true });
run("wasm-bindgen", ["--target", "web", "--out-dir", output, "--out-name", "serial",
  "--no-typescript", "--remove-name-section", "--remove-producers-section", wasm]);
for (const file of ["index.html", "mark.svg"]) copyFileSync("web/" + file, join(output, file));
for (const file of ["LICENSE", "THIRD_PARTY_LICENSES.txt"]) copyFileSync(file, join(output, file));
for (const file of ["OFL.txt", "OFL-Noto.txt"]) copyFileSync("assets/fonts/" + file, join(output, file));
copyFileSync("assets/LICENSE-LUCIDE.txt", join(output, "LICENSE-LUCIDE.txt"));
