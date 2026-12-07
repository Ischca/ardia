import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import vm from "node:vm";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const header = read("../src/ardia/win/page_theme_script.h");
const themeScript = header.slice(header.indexOf('R"JS(') + 5, header.indexOf(')JS"'));
const macScript = read("../../../../crates/ardia-engine/src/page_script.js");
const linkSession = read("../src/ardia/win/page_links_session.cc");
const linkHeard = read("../src/ardia/win/page_links.cc");

function element(tag, style = {}, parent = null) {
  const attributes = {};
  return {
    nodeName: tag.toUpperCase(),
    style: {},
    _style: { backgroundColor: "rgba(0, 0, 0, 0)", position: "static", colorScheme: "normal", ...style },
    parentElement: parent,
    getAttribute: (name) => attributes[name] ?? null,
    setAttribute: (name, value) => {
      attributes[name] = String(value);
    },
    appendChild() {},
    remove() {},
  };
}

function run({ top = true, protocol = "https:", metas = [], headerColor = null, bodyColor = "rgb(255, 255, 255)", times = 1 } = {}) {
  const sent = [];
  const documentElement = element("html");
  const body = element("body", { backgroundColor: bodyColor }, documentElement);
  const head = element("head", {}, documentElement);
  const bar = headerColor ? element("header", { backgroundColor: headerColor, position: "sticky" }, body) : null;
  const metaNodes = metas.map(({ content, media }) => {
    const meta = element("meta");
    meta.setAttribute("name", "theme-color");
    meta.setAttribute("content", content);
    if (media) meta.setAttribute("media", media);
    return meta;
  });
  const probes = [];
  const document = {
    readyState: "complete",
    documentElement,
    body,
    head,
    scrollingElement: documentElement,
    querySelectorAll: () => metaNodes,
    elementFromPoint: () => bar ?? body,
    addEventListener() {},
    createElement: (tag) => {
      const probe = element(tag);
      probes.push(probe);
      return probe;
    },
  };
  const window = {};
  const sandbox = {
    window,
    document,
    location: { protocol },
    innerWidth: 1280,
    scrollY: 0,
    JSON,
    Math,
    Number,
    parseInt,
    parseFloat,
    MutationObserver: class {
      observe() {}
    },
    matchMedia: () => ({ matches: false, addEventListener() {}, removeEventListener() {} }),
    getComputedStyle: (el) => (probes.includes(el) ? { color: el.style.color } : el._style),
    requestAnimationFrame() {},
    setTimeout: () => 0,
    clearTimeout() {},
    addEventListener() {},
    ardiaPeekSend: (payload) => sent.push(JSON.parse(payload)),
  };
  sandbox.globalThis = sandbox;
  Object.assign(window, sandbox);
  window.top = top ? window : {};
  sandbox.window = window;
  vm.createContext(sandbox);
  window.scrollY = 0;
  for (let i = 0; i < times; i++) vm.runInContext(themeScript, sandbox);
  return sent.filter((m) => m.kind === "theme").map((m) => m.data);
}

test("a page without a theme-color meta sends its pinned header's color", () => {
  assert.deepEqual(run({ headerColor: "rgb(26, 43, 60)" }), [{ color: "#1A2B3C", source: "header" }]);
});

test("a page with neither a meta nor a header sends its background", () => {
  assert.deepEqual(run({ bodyColor: "rgb(30, 90, 60)" }), [{ color: "#1E5A3C", source: "background" }]);
});

test("a dark theme-color meta is sent as the page's color", () => {
  assert.deepEqual(run({ metas: [{ content: "rgb(16, 32, 48)" }] }), [{ color: "#102030", source: "meta" }]);
});

test("a light meta on a dark page gives way to the page, as on the Mac", () => {
  assert.deepEqual(
    run({ metas: [{ content: "rgb(255, 255, 255)" }], bodyColor: "rgb(18, 18, 18)" }),
    [{ color: "#121212", source: "background" }],
  );
});

test("subframes and pages off the web send nothing, and a re-run page installs once", () => {
  assert.deepEqual(run({ top: false, headerColor: "rgb(1, 2, 3)" }), []);
  assert.deepEqual(run({ protocol: "chrome:", headerColor: "rgb(1, 2, 3)" }), []);
  assert.equal(run({ headerColor: "rgb(1, 2, 3)", times: 2 }).length, 1);
});

test("the link session installs the theme sampler and hands its samples to the tab", () => {
  assert.match(linkSession, /kLinkScript\) \+ "\\n" \+ kThemeScript/);
  assert.match(linkHeard, /\*kind == "theme" && frame->IsInPrimaryMainFrame\(\)/);
  assert.match(linkHeard, /SetSampledTheme\(/);
});

const SHARED = [
  "parse",
  "hex",
  "metaColor",
  "backgroundOf",
  "pageBackground",
  "blend",
  "headerColor",
  "fromHex",
  "relativeLuminance",
  "clearlyLight",
  "takesLightInk",
  "reportTheme",
  "themeTouched",
  "LINEAR_SRGB_FROM",
];

const definition = (source, name) => {
  const start = source.indexOf(`\n  const ${name} = `);
  assert.ok(start >= 0, `${name} is defined`);
  const rest = source.slice(start + 1);
  const end = rest.slice(1).search(/\n  (const|let|if|for|addEventListener|document|matchMedia) /);
  return rest.slice(0, end < 0 ? undefined : end + 1).trim();
};

test("the Windows sampler picks colours exactly as the Mac page script does", () => {
  for (const name of SHARED) {
    assert.equal(definition(themeScript, name), definition(macScript, name), `${name} matches the Mac page script`);
  }
});
