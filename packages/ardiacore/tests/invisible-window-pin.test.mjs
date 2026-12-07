import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, relative } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const repo = fileURLToPath(new URL("../../../", import.meta.url));
const core = join(repo, "engine/ardiacore/src/ardia/core");
const read = (path) => readFileSync(path, "utf8");
const pin = read(join(core, "ac_invisible_window.mm"));
const pictureInPicture = read(join(core, "ac_picture_in_picture.mm"));
const clang =
  process.platform === "darwin" ? ["clang++"].find((name) => spawnSync(name, ["--version"]).status === 0) : undefined;

const objectiveCSources = (dir) =>
  readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return objectiveCSources(path);
    return /\.(mm|m|h)$/.test(entry.name) ? [path] : [];
  });

const registrations = (source, verb) =>
  [...source.matchAll(new RegExp(`${verb}:[^\\]]*?forKeyPath:\\s*(@"[^"]*"|[^\\s\\]]+)`, "g"))].map((match) => match[1]);

test("closing a pinned window unregisters its alphaValue observer", { skip: !clang && "macOS with clang++ is required" }, () => {
  const scratch = mkdtempSync(join(tmpdir(), "ardia-invisible-window-pin-"));
  try {
    const binary = join(scratch, "invisible-window-pin");
    const compiled = spawnSync(
      clang,
      [
        "-std=c++20", "-fobjc-arc", "-Wall", "-Wextra", "-Wno-unused-parameter", "-Werror",
        "-fsanitize=undefined,address", "-g",
        "-I", join(repo, "engine/ardiacore/src"),
        join(core, "ac_invisible_window.mm"),
        fileURLToPath(new URL("./invisible-window-pin.test.mm", import.meta.url)),
        "-framework", "AppKit",
        "-o", binary,
      ],
      { encoding: "utf8", timeout: 180_000 },
    );
    assert.equal(compiled.status, 0, compiled.stderr);
    const ran = spawnSync(binary, [], { encoding: "utf8", timeout: 60_000 });
    assert.equal(ran.status, 0, ran.stdout + ran.stderr);
    assert.match(ran.stdout, /invisible window pin scenarios passed/);
    assert.doesNotMatch(ran.stderr, /key value observers were still registered/);
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
});

test("Picture in Picture hides windows through the pin that unregisters on close", () => {
  assert.match(pictureInPicture, /#include "ardia\/core\/ac_invisible_window\.h"/);
  assert.doesNotMatch(pictureInPicture, /ACInvisibleWindowPin|forKeyPath:/);
  assert.match(pin, /name:NSWindowWillCloseNotification/);
  assert.match(pin, /\[window removeObserver:self forKeyPath:@"alphaValue" context:kInvisibleAlphaContext\]/);
  assert.match(pin, /- \(void\)dealloc \{\n\s+\[self detach\];/);
  assert.match(read(join(core, "BUILD.gn")), /"ac_invisible_window\.h",\n\s+"ac_invisible_window\.mm",/);
});

test("every KVO registration in the engine has a removal for the same key path in its file", () => {
  const unmatched = objectiveCSources(join(repo, "engine")).flatMap((path) => {
    const source = read(path);
    const removed = new Set(registrations(source, "removeObserver"));
    return registrations(source, "addObserver")
      .filter((keyPath) => !removed.has(keyPath))
      .map((keyPath) => `${relative(repo, path)} ${keyPath}`);
  });
  assert.deepEqual(unmatched, []);
});
