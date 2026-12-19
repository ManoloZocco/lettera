// Makes the pictures of README.md (English) and README.it.md (Italian) in
// .github/readme/<lang>/: the opening (the website's first lines above a
// window that writes a letter) and a film of each feature, the website's
// scene that shows it, each in the light and the dark scheme. All of them are
// animated WebP, recorded from the demo of the website in its own language
// (?lang=en for English), framed the way the website frames it.
//
//   npx vite build --mode demo     (once, after changing the app or the demo)
//   node scripts/readme/capture.mjs [en|it ...] [hero|<film> ...]
//
// Needs the site tools' playwright-core (`cd scripts/sito && bun install`),
// the system Chrome and img2webp (`brew install webp`).
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { preview } from "vite";
import { openDemo } from "../sito/lib.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const OUT = path.join(ROOT, ".github/readme");
const SCHEMES = ["light", "dark"];

/** What the opening says, in each language: the website's headline and lead. */
const COPY = {
  en: {
    title: "Write books, theses and&nbsp;articles.",
    second: "Without paying for three&nbsp;apps.",
    lead: "A free <mark>Markdown editor</mark> for macOS, Windows and&nbsp;Linux.",
  },
  it: {
    title: "Scrivi libri, tesi e&nbsp;articoli.",
    second: "Senza pagare tre&nbsp;app.",
    lead: "Un <mark>editor Markdown</mark> gratuito per macOS, Windows e&nbsp;Linux.",
  },
};

/**
 * Each picture: the demo scene it records, its frame and how it plays. The
 * opening is the website's own first screen, in real time. A film is the
 * website's window, as wide as on the website, with the fake pointer showing
 * where the scene clicks; it plays faster than the website's scenes, which
 * keep the pace of someone typing.
 */
const film = (scene, h, w = 920) => ({ scene, frame: { w, h, pad: "40px", zoom: 1.5 }, play: { hold: [900, 2500], speed: 1.5 } });
const PICTURES = {
  hero: { scene: "apertura", frame: { w: 888, h: 340, pad: "36px 56px 48px", zoom: 1.6, hero: true }, play: { hold: [700, 3500] } },
  format: film("forma", 470),
  // Taller: in Distraction-free the size panel sits in the corner, clear of the last lines.
  focus: film("focus", 700),
  thesaurus: film("sinonimi", 560),
  split: film("diviso", 600),
  history: film("libro", 660),
  formulas: film("formule", 560),
  ambient: film("atmosfera", 660),
  // Wider: with the sidebar open, the goal sits at the far end of the status bar.
  goals: film("ogni-giorno", 560, 1010),
};

/**
 * The demo in a window on the website's paper (colours from lettera-sito,
 * assets/style.css), with `hero` the website's first lines above it. The
 * whole stage is enlarged `zoom` times: the screencast records CSS pixels,
 * and a scaled layer is drawn at its final size, so the text stays sharp.
 */
const framePage = ({ lang, w, h, pad, zoom, hero }) => `<!doctype html><html lang="${lang}"><meta charset="utf-8"><style>
  :root { --paper: #f7f2ea; --raised: #fffcf7; --text: #2a2520; --muted: #615a52; --mark: #f3dfa6;
    --shadow: 0 1px 2px rgba(42,37,32,.05), 0 8px 24px rgba(42,37,32,.08), 0 32px 64px rgba(42,37,32,.08); }
  @media (prefers-color-scheme: dark) {
    :root { --paper: #1c1b1a; --raised: #252422; --text: rgba(255,255,245,.92); --muted: #b0aaa2; --mark: #5b4a1c;
      --shadow: 0 1px 2px rgba(0,0,0,.3), 0 12px 32px rgba(0,0,0,.35), 0 40px 80px rgba(0,0,0,.3); }
  }
  @font-face { font-family: Literata; src: url(/fonts/literata/Literata-Variable.woff2) format("woff2"); font-weight: 200 900; }
  html, body { margin: 0; background: var(--paper); color: var(--text); -webkit-font-smoothing: antialiased; }
  .stage { width: max-content; padding: ${pad}; transform: scale(${zoom}); transform-origin: 0 0; }
  header { display: flex; align-items: center; gap: 12px; font: 600 23px/1 Literata, serif; letter-spacing: -0.01em; }
  header img { width: 36px; height: 36px; border-radius: 8px; }
  h1 { margin: 52px 0 0; font: 500 70px/1.02 Literata, serif; letter-spacing: -0.03em; text-wrap: balance; max-width: 15ch; }
  h1 span { display: block; margin-top: 0.3em; font-size: 0.58em; line-height: 1.1; letter-spacing: -0.02em; }
  .lead { margin: 26px 0 44px; font: 400 22px/1.55 Literata, serif; color: var(--muted); }
  mark { background: var(--mark); color: var(--text); padding: 0 0.12em; }
  .window { width: ${w}px; height: ${h}px; border-radius: 12px; overflow: hidden; background: var(--raised); box-shadow: var(--shadow); }
  iframe { display: block; width: 100%; height: 100%; border: 0; }
</style>
<div class="stage">${hero ? `<header><img src="/__readme/icon.png" alt="">Lettera</header>
<h1>${COPY[lang].title} <span>${COPY[lang].second}</span></h1>
<p class="lead">${COPY[lang].lead}</p>` : ""}
<div class="window"><iframe src="/?lang=${lang}"></iframe></div></div>
${hero ? `<script>
  // The opening writes by itself: the fake pointer of the website's story stays out.
  const demo = document.querySelector("iframe");
  demo.addEventListener("load", () => {
    const style = demo.contentDocument.createElement("style");
    style.textContent = "[data-demo-ghost] { display: none !important; }";
    demo.contentDocument.head.append(style);
  });
</script>` : ""}</html>`;

/** Opens the framed demo with the page as large as the enlarged stage. */
async function openFrame(base, scheme, frame) {
  const opened = await openDemo(`${base}__readme/frame`, {
    frame: "iframe",
    colorScheme: scheme,
    locale: frame.lang === "en" ? "en-US" : "it-IT",
    width: 2000,
    height: 2000,
    scale: 1,
    waitUntil: "load",
    before: async (page) => {
      await page.route("**/__readme/frame", (r) => r.fulfill({ contentType: "text/html", body: framePage(frame) }));
      await page.route("**/__readme/icon.png", (r) => r.fulfill({ path: path.join(ROOT, "src-tauri/icons/icon.png") }));
    },
  });
  const { page } = opened;
  // fonts.ready does not wait for a face nothing has asked for yet: ask first,
  // or the stage is measured with the fallback serif and comes out shorter.
  await page.evaluate(() => Promise.all(["500 70px Literata", "600 23px Literata", "400 22px Literata"].map((f) => document.fonts.load(f))));
  const [w, h] = await page.evaluate(() => [document.querySelector(".stage").offsetWidth, document.querySelector(".stage").offsetHeight]);
  await page.setViewportSize({ width: Math.ceil(w * frame.zoom), height: Math.ceil(h * frame.zoom) });
  return opened;
}

const pngSize = (png) => ({ width: png.readUInt32BE(16), height: png.readUInt32BE(20) });

/**
 * Records `scene` frame by frame, from the moment the app is set for it to
 * its end. It plays once off camera first, so fonts, sounds and documents
 * are ready and the film shows the scene, not the loading.
 */
async function record(base, lang, scheme, { scene, frame }) {
  const { browser, page, play, problems } = await openFrame(base, scheme, { ...frame, lang });
  const act = async () => {
    if (!(await play(scene))) throw new Error(`La scena ${scene} non è finita`);
  };
  await act();
  const client = await page.context().newCDPSession(page);
  // Headless Chrome's screencast leaves out a strip at the foot of the page
  // (its simulated window frame, 87 pixels here): one frame measures it, and
  // the page grows by as much.
  const { width, height } = page.viewportSize();
  const probe = new Promise((resolve) => client.once("Page.screencastFrame", ({ data, sessionId }) => {
    client.send("Page.screencastFrameAck", { sessionId }).catch(() => {});
    resolve(pngSize(Buffer.from(data, "base64")).height);
  }));
  await client.send("Page.startScreencast", { format: "png", everyNthFrame: 1 });
  const missing = height - (await probe);
  await client.send("Page.stopScreencast");
  if (missing > 0) await page.setViewportSize({ width, height: height + missing });
  await page.waitForTimeout(300);

  const frames = [];
  client.on("Page.screencastFrame", ({ data, metadata, sessionId }) => {
    frames.push({ png: Buffer.from(data, "base64"), t: metadata.timestamp });
    client.send("Page.screencastFrameAck", { sessionId }).catch(() => {});
  });
  await client.send("Page.startScreencast", { format: "png", everyNthFrame: 1 });
  await page.waitForTimeout(300);
  await act();
  // When the app was set for this take: the demo says «via», and the page notes the time.
  const start = await page.evaluate((n) => window.__messaggi.findLast((m) => m?.lettera === "via" && m.nome === n).at / 1000, scene);
  await page.waitForTimeout(400);
  await client.send("Page.stopScreencast");
  await browser.close();
  if (problems.length) throw new Error(problems.join("\n"));
  // From the first screen of the scene: the one painted once it was set.
  frames.splice(0, Math.max(0, frames.findIndex((f) => f.t >= start)));
  const shot = pngSize(frames[0].png);
  if (shot.width !== width || shot.height !== height) {
    throw new Error(`Fotogrammi di ${shot.width}×${shot.height} invece di ${width}×${height}: lo screencast taglia la pagina`);
  }
  return frames;
}

/**
 * Writes `frames` as an animated WebP that loops: a beat on the first frame,
 * the frame times as recorded, `speed` times faster, and the last frame held.
 * At most about 16 frames a second: a scene's typing changes the screen at
 * every paint, and more frames would only weigh more.
 */
function encode(frames, file, { hold: [first, last], speed = 1 }) {
  const kept = [];
  for (const f of frames) if (!kept.length || (f.t - kept.at(-1).t) / speed >= 0.06) kept.push(f);
  if (kept.at(-1) !== frames.at(-1)) kept.push(frames.at(-1));
  const tmp = mkdtempSync(path.join(tmpdir(), "lettera-readme-"));
  const args = ["-loop", "0", "-lossy", "-q", "72", "-m", "4", "-mixed"];
  kept.forEach((f, i) => {
    const png = path.join(tmp, `${String(i).padStart(4, "0")}.png`);
    writeFileSync(png, f.png);
    const next = kept[i + 1];
    const gap = next ? Math.round(((next.t - f.t) * 1000) / speed) : 0;
    const ms = i === 0 ? Math.max(first, gap) : next ? Math.max(20, gap) : last;
    args.push("-d", String(ms), png);
  });
  execFileSync("img2webp", [...args, "-o", file]);
  rmSync(tmp, { recursive: true });
  return kept.length;
}

// Languages and pictures, in any order; none of either means all of them.
const args = process.argv.slice(2);
const langs = args.filter((a) => a in COPY);
const asked = args.filter((a) => !(a in COPY));
const unknown = asked.filter((a) => !(a in PICTURES));
if (unknown.length) throw new Error(`Immagini sconosciute: ${unknown.join(", ")}`);

if (!existsSync(path.join(ROOT, "dist-prova/index.html"))) throw new Error("Manca dist-prova: npx vite build --mode demo");
const server = await preview({ root: ROOT, mode: "demo", preview: { port: 0, open: false }, logLevel: "silent" });
const base = server.resolvedUrls.local[0];
try {
  for (const lang of langs.length ? langs : Object.keys(COPY)) {
    const dir = path.join(OUT, lang);
    mkdirSync(dir, { recursive: true });
    for (const scheme of SCHEMES) {
      for (const name of asked.length ? asked : Object.keys(PICTURES)) {
        const file = path.join(dir, `${name}-${scheme}.webp`);
        const picture = PICTURES[name];
        const count = encode(await record(base, lang, scheme, picture), file, picture.play);
        console.log(`  ✓ ${path.relative(ROOT, file)} (${count} fotogrammi)`);
      }
    }
  }
} finally {
  await server.close();
}
