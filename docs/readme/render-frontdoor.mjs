#!/usr/bin/env node
// Render the README front-door images (hero + board exhibit, light and dark) in the Signal
// Color look from docs/asset-counts.json, and write docs/readme/frontdoor-counts.json for
// tests/check-frontdoor-images.py.
// Node >= 22. Built-in fetch, crypto, and WebSocket only. No Playwright, no Puppeteer, no npm deps.
// Same Chrome DevTools Protocol approach as render-hero.mjs.

import { spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { mkdtempSync, rmSync, readFileSync, writeFileSync, existsSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const WIDTH = 1600
const HERO_HEIGHT = 880

function chromeCandidates() {
  if (process.env.CHROME_PATH) return [process.env.CHROME_PATH]
  if (process.platform === 'darwin') {
    return ['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome']
  }
  if (process.platform === 'linux') {
    return ['/usr/bin/google-chrome', '/usr/bin/chromium', '/usr/bin/chromium-browser']
  }
  if (process.platform === 'win32') {
    const programFiles = process.env.ProgramFiles || 'C:\\Program Files'
    return [path.join(programFiles, 'Google', 'Chrome', 'Application', 'chrome.exe')]
  }
  return []
}

const here = path.dirname(fileURLToPath(import.meta.url))
const repoRoot = path.resolve(here, '..', '..')
const countsPath = path.join(repoRoot, 'docs', 'asset-counts.json')
const siDir = path.join(repoRoot, 'systems', 'superintelligence')
const outMeta = path.join(here, 'frontdoor-counts.json')
const fontUrl = (name) => pathToFileURL(path.join(here, 'fonts', name)).href

const candidates = chromeCandidates()
const CHROME = candidates.find((p) => existsSync(p))
if (!CHROME) {
  const looked = candidates.length ? candidates.join(', ') : process.platform
  console.error('Chrome not found. Set CHROME_PATH to the browser binary. Looked for: ' + looked)
  process.exit(1)
}
if (!existsSync(countsPath)) {
  console.error('Missing ' + countsPath)
  process.exit(1)
}

const countsData = JSON.parse(readFileSync(countsPath, 'utf8'))
const counts = {
  personas: Number(countsData.personas.total),
  departments: Number(countsData.departments.total),
  skills: Number(countsData.skills.total),
  commands: Number(countsData.commands.customer_facing),
  agents: Number(countsData.agents.total),
  by_department: Object.fromEntries(
    Object.entries(countsData.personas.by_department).map(([k, v]) => [k, Number(v)]),
  ),
}
const allNumbers = [
  counts.personas, counts.departments, counts.skills, counts.commands, counts.agents,
  ...Object.values(counts.by_department),
]
if (!allNumbers.every(Number.isInteger)) {
  console.error('Invalid counts in ' + countsPath)
  process.exit(1)
}

// One line per department, shortened from the team's own registry description
// (systems/superintelligence/<dept>/registry.json). Trading's team description is
// boilerplate, so its line is drawn from its cell descriptions instead.
const SUMMARIES = {
  'ai': 'Language models, RAG, fine-tuning, alignment, evaluation and serving',
  'climate-energy': 'Clean energy, power grids, storage, decarbonization, carbon markets',
  'data-analytics': 'A/B experiments, causal inference, metrics, pipelines, data quality',
  'education-edtech': 'Learning science, pedagogy, curriculum, tutoring software, upskilling',
  'engineering': 'Backend architecture, migrations, concurrency, latency, cloud security',
  'finance': 'FP&A, runway and burn, unit economics, valuation and financing',
  'gtm': 'Demand generation, ICP, sales discovery, pricing, retention',
  'healthcare-life-sciences': 'Patient safety, clinical trials, drug discovery, medical devices',
  'legal-ip': 'Patents, trademarks, open-source licenses, contracts, privacy law',
  'product-design': 'UX design, usability studies, accessibility, onboarding, UI states',
  'risk-compliance': 'Audit readiness, privacy assessments, vendor risk, AML/KYC',
  'strategy': 'Competitive advantage, positioning, expansion, channels, M&A focus',
  'trading': 'Macro, quant, derivatives, rates, crypto, execution and market risk',
}

const departments = Object.entries(counts.by_department).map(([id, n]) => {
  const regPath = path.join(siDir, id, 'registry.json')
  if (!existsSync(regPath)) throw new Error('Missing registry for department ' + id + ': ' + regPath)
  if (!SUMMARIES[id]) throw new Error('No summary for department ' + id + '; add one to SUMMARIES')
  const reg = JSON.parse(readFileSync(regPath, 'utf8'))
  if (typeof reg.team_name !== 'string' || !reg.team_name) {
    throw new Error('Invalid or missing team_name for department ' + id + ': ' + regPath)
  }
  const name = reg.team_name.replace(/ Super Intelligence Team$/, '')
  return { id, n, name, summary: SUMMARIES[id] }
}).sort((a, b) => b.n - a.n || a.name.localeCompare(b.name))

// How a panel forms. Sources: systems/superintelligence/README.md:33,54,
// META-ORCHESTRATOR-DESIGN.md:18,49, scripts/build_meta_commands.py:89-90.
const PANEL_STEPS = [
  'A local router ranks the 1 to 4 departments a question touches.',
  'Seats are split by relevance, inside a hard band of 16 to 32 personas.',
  'With --debate, panelists answer their conflict pairs for up to 4 rounds.',
  'Every line is attributed to a persona and their department.',
]

const THEMES = {
  light: {
    paper: '#FFFFFF', ink: '#0B0B0B', ink2: '#3C3C37', ink3: '#5F5F58',
    rule: '#0B0B0B', hairline: '#E4E3DE', blue: '#1234FF',
  },
  dark: {
    paper: '#0E0E0D', ink: '#ECEAE4', ink2: '#C1C0B9', ink3: '#929089',
    rule: '#ECEAE4', hairline: '#2A2A27', blue: '#2F4BFF',
  },
}

const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')

function baseCss(t, height) {
  return `
  @font-face {
    font-family: "Schibsted Grotesk";
    src: url("${fontUrl('schibsted-grotesk-latin-wght-normal.woff2')}") format("woff2");
    font-weight: 400 900;
    font-style: normal;
  }
  @font-face {
    font-family: "Geist Mono";
    src: url("${fontUrl('geist-mono-latin-wght-normal.woff2')}") format("woff2");
    font-weight: 100 900;
    font-style: normal;
  }
  :root {
    --paper: ${t.paper}; --ink: ${t.ink}; --ink-2: ${t.ink2}; --ink-3: ${t.ink3};
    --rule: ${t.rule}; --hairline: ${t.hairline}; --blue: ${t.blue};
  }
  * { box-sizing: border-box; margin: 0; padding: 0; }
  html, body {
    width: ${WIDTH}px;
    ${height ? `height: ${height}px; overflow: hidden;` : ''}
    background: var(--paper);
    color: var(--ink);
    -webkit-font-smoothing: antialiased;
    text-rendering: geometricPrecision;
    font-family: "Schibsted Grotesk", sans-serif;
    font-kerning: normal;
  }
  .mono { font-family: "Geist Mono", monospace; }
  .label {
    font-family: "Geist Mono", monospace;
    text-transform: uppercase;
    letter-spacing: 0.1em;
    font-weight: 500;
  }
  .num { font-variant-numeric: tabular-nums; }
  `
}

function mark(size) {
  const w = Math.round((size * 296) / 248)
  return `<svg width="${w}" height="${size}" viewBox="108 134 296 248" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
      <path d="M 232 158 A 100 100 0 1 0 232 358" stroke="var(--ink)" stroke-width="26" stroke-linecap="round" fill="none"/>
      <path d="M 280 158 A 100 100 0 1 1 280 358" stroke="var(--blue)" stroke-width="26" stroke-linecap="round" fill="none"/>
    </svg>`
}

function heroHtml(t) {
  const tiles = [
    [counts.personas, 'Personas'],
    [counts.departments, 'Departments'],
    [counts.skills, 'Skills'],
    [counts.commands, 'Commands'],
    [counts.agents, 'Agents'],
  ]
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<style>
  ${baseCss(t, HERO_HEIGHT)}
  .stage {
    width: ${WIDTH}px; height: ${HERO_HEIGHT}px;
    padding: 72px 88px 64px;
    display: flex; flex-direction: column;
  }
  .upper { display: grid; grid-template-columns: minmax(0, 1fr) 470px; column-gap: 56px; }
  .brand { display: flex; align-items: center; gap: 18px; }
  .brand .label { font-size: 20px; letter-spacing: 0.12em; color: var(--ink); }
  h1 {
    margin-top: 64px;
    font-size: 70px; font-weight: 650; line-height: 1.02; letter-spacing: -0.035em;
  }
  h1 span { display: block; white-space: nowrap; }
  .sub {
    margin-top: 32px; max-width: 820px;
    font-size: 27px; line-height: 1.38; color: var(--ink-2); letter-spacing: -0.005em;
  }
  .card {
    border: 1px solid var(--rule); border-radius: 14px;
    padding: 24px 28px 22px;
  }
  .card .cmd { font-size: 20px; font-weight: 600; color: var(--ink); }
  .card .q { margin-top: 12px; font-size: 23px; font-weight: 600; line-height: 1.24; letter-spacing: -0.015em; }
  .card .meta { margin-top: 14px; font-size: 18px; color: var(--ink-2); }
  .card hr { border: 0; border-top: 1px solid var(--hairline); margin: 18px 0 16px; }
  .card .vlabel { font-size: 17px; color: var(--ink-3); }
  .card .verdict { margin-top: 6px; font-size: 38px; font-weight: 700; line-height: 1; letter-spacing: -0.025em; }
  .card .line { margin-top: 12px; font-size: 20px; line-height: 1.35; color: var(--ink-2); }
  .card .line b { color: var(--ink); font-weight: 650; }
  .card .fn { font-size: 17px; line-height: 1.35; color: var(--ink-3); letter-spacing: 0.01em; }
  .band {
    margin-top: auto;
    border-top: 2px solid var(--rule);
    display: grid; grid-template-columns: repeat(5, 1fr);
  }
  .kn { padding: 24px 0 0 28px; border-left: 1px solid var(--hairline); }
  .kn:first-child { padding-left: 0; border-left: 0; }
  .kn .n { font-size: 58px; font-weight: 650; line-height: 1; letter-spacing: -0.03em; }
  .kn .label { margin-top: 12px; font-size: 18px; color: var(--ink-3); }
  .foot { margin-top: 26px; font-size: 20px; color: var(--ink-3); }
</style>
</head>
<body>
  <div class="stage">
    <div class="upper">
      <div>
        <div class="brand">${mark(44)}<span class="label">COCO SUPER INTELLIGENCE</span></div>
        <h1 data-fit><span>Your next hard call,</span><span>argued by a panel.</span></h1>
        <p class="sub">Ask inside your coding agent. A panel routed from ${counts.departments} departments debates it and returns one recommendation with named dissent.</p>
      </div>
      <div class="card">
        <div class="cmd mono">/SI-Decide</div>
        <div class="q">Should a 10-person startup move its public REST API to GraphQL this quarter?</div>
        <div class="meta mono">16 seated · 5 departments · 3 rounds</div>
        <hr>
        <div class="vlabel label">Verdict</div>
        <div class="verdict">CONDITIONAL NO</div>
        <div class="line"><b>Consensus:</b> do not migrate. Do not sunset REST.</div>
        <div class="line"><b>Named dissent:</b> Product-led-growth lead, Enterprise architect.</div>
        <hr>
        <div class="fn mono">Real run, 30 Sep 2026 · trimmed · roles as archetypes</div>
      </div>
    </div>
    <div class="band">
      ${tiles.map(([n, l]) => `<div class="kn"><div class="n num">${n}</div><div class="label">${l}</div></div>`).join('\n      ')}
    </div>
    <div class="foot mono">Files and state stay on your machine. Your agent keeps its own model provider.</div>
  </div>
</body>
</html>
`
}

function boardHtml(t) {
  const tiles = departments.map((d) => `<div class="tile">
        <div class="n num">${d.n}</div>
        <div class="name">${esc(d.name)}</div>
        <div class="d">${esc(d.summary)}</div>
      </div>`)
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<style>
  ${baseCss(t, 0)}
  .stage { width: ${WIDTH}px; padding: 72px 88px 80px; }
  h2 { font-size: 46px; font-weight: 650; line-height: 1.05; letter-spacing: -0.035em; }
  .sub { margin-top: 14px; font-size: 20px; color: var(--ink-2); }
  .rule { border-top: 2px solid var(--rule); margin: 30px 0 24px; }
  .grid { display: grid; grid-template-columns: repeat(4, 1fr); gap: 16px; }
  .tile { border: 1px solid var(--hairline); border-radius: 14px; padding: 22px 24px 24px; }
  .tile .n { font-size: 48px; font-weight: 650; line-height: 1; letter-spacing: -0.03em; }
  .tile .name { margin-top: 12px; font-size: 26px; font-weight: 600; line-height: 1.15; letter-spacing: -0.02em; }
  .tile .d { margin-top: 8px; font-size: 19px; line-height: 1.36; color: var(--ink-2); }
  .wide { grid-column: span 3; }
  .wide .label { font-size: 18px; color: var(--ink-3); }
  .steps { margin-top: 16px; display: grid; grid-template-columns: 1fr 1fr; gap: 14px 40px; list-style: none; }
  .steps li { display: flex; gap: 14px; font-size: 21px; line-height: 1.34; color: var(--ink); }
  .steps .i { font-family: "Geist Mono", monospace; font-size: 18px; line-height: 1.55; color: var(--ink-3); }
</style>
</head>
<body>
  <div class="stage">
    <h2><span class="num">${counts.personas}</span> personas in <span class="num">${counts.departments}</span> departments</h2>
    <div class="sub mono">A question seats a routed panel drawn from the departments it touches.</div>
    <div class="rule"></div>
    <div class="grid">
      ${tiles.join('\n      ')}
      <div class="tile wide">
        <div class="label">How a panel forms</div>
        <ol class="steps">
          ${PANEL_STEPS.map((s, i) => `<li><span class="i">0${i + 1}</span><span>${esc(s)}</span></li>`).join('\n          ')}
        </ol>
      </div>
    </div>
  </div>
</body>
</html>
`
}

const JOBS = [
  { file: 'frontdoor-hero-light.png', html: () => heroHtml(THEMES.light), height: HERO_HEIGHT },
  { file: 'frontdoor-hero-dark.png', html: () => heroHtml(THEMES.dark), height: HERO_HEIGHT },
  { file: 'frontdoor-board-light.png', html: () => boardHtml(THEMES.light), height: 0 },
  { file: 'frontdoor-board-dark.png', html: () => boardHtml(THEMES.dark), height: 0 },
]

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
let chrome
let userDataDir
let chromeLog = ''
let cleaned = false

function stopChrome(signal) {
  try { if (chrome) chrome.kill(signal) } catch { /* already gone */ }
}
function cleanup() {
  if (cleaned) return
  cleaned = true
  stopChrome('SIGKILL')
  if (!userDataDir) return
  try { rmSync(userDataDir, { recursive: true, force: true }) } catch { /* already gone */ }
}
process.on('exit', cleanup)
process.on('SIGINT', () => { cleanup(); process.exit(1) })
process.on('SIGTERM', () => { cleanup(); process.exit(1) })

let id = 0
const wait = new Map()

function cdp(sock, method, params = {}) {
  return new Promise((resolve, reject) => {
    const msgId = ++id
    const timer = setTimeout(() => {
      wait.delete(msgId)
      reject(new Error('CDP timeout: ' + method))
    }, 15000)
    wait.set(msgId, {
      resolve: (value) => { clearTimeout(timer); resolve(value) },
      reject: (err) => { clearTimeout(timer); reject(err) },
    })
    sock.send(JSON.stringify({ id: msgId, method, params }))
  })
}

async function evaluate(sock, expression, awaitPromise = false) {
  const res = await cdp(sock, 'Runtime.evaluate', {
    expression,
    returnByValue: true,
    awaitPromise,
  })
  if (res.exceptionDetails) {
    const details = res.exceptionDetails
    const text = details.exception?.description || details.text || 'evaluate failed'
    throw new Error(text)
  }
  return res.result ? res.result.value : undefined
}

async function debugPort() {
  const file = path.join(userDataDir, 'DevToolsActivePort')
  const deadline = Date.now() + 10000
  while (Date.now() < deadline) {
    try {
      const line = readFileSync(file, 'utf8').split(/\r?\n/, 1)[0].trim()
      if (/^\d+$/.test(line) && line !== '0') return line
    } catch { /* not written yet */ }
    if (chrome.exitCode !== null) break
    await sleep(100)
  }
  throw new Error('Chrome did not write DevToolsActivePort within 10s.' + (chromeLog ? '\n' + chromeLog : ''))
}

async function renderJob(sock, job) {
  const htmlFile = path.join(userDataDir, job.file.replace(/\.png$/, '.html'))
  writeFileSync(htmlFile, job.html(), 'utf8')
  await cdp(sock, 'Emulation.setDeviceMetricsOverride', {
    width: WIDTH, height: job.height || 1000, deviceScaleFactor: 1, mobile: false,
  })
  const fileUrl = pathToFileURL(htmlFile).href
  await cdp(sock, 'Page.navigate', { url: fileUrl })

  let ready = false
  const readyExpr = `location.href === ${JSON.stringify(fileUrl)} && document.readyState === "complete" && !!document.querySelector(".stage")`
  for (let i = 0; i < 50; i++) {
    try {
      if (await evaluate(sock, readyExpr)) { ready = true; break }
    } catch { /* context swapped on nav */ }
    await sleep(100)
  }
  if (!ready) throw new Error(job.file + ': page did not finish loading')

  // Both faces must really load from docs/readme/fonts; a silent fallback would change the output per machine.
  const fontState = await evaluate(sock, `Promise.all([
      document.fonts.load('650 40px "Schibsted Grotesk"'),
      document.fonts.load('500 20px "Geist Mono"'),
    ]).then(() => document.fonts.ready).then(() => [...document.fonts].map((f) => f.family + ':' + f.status))`, true)
  if (fontState.length !== 2 || !fontState.every((s) => s.endsWith(':loaded'))) {
    throw new Error(job.file + ': fonts did not load from docs/readme/fonts: ' + fontState.join(', '))
  }
  await evaluate(sock, 'new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))', true)

  const overflow = await evaluate(sock, `[...document.querySelectorAll('[data-fit]')]
      .filter((e) => e.scrollWidth > e.clientWidth).length + (document.documentElement.scrollWidth > ${WIDTH} ? 1 : 0)`)
  if (overflow) throw new Error(job.file + ': content overflows its box')

  let height = job.height
  if (!height) {
    height = await evaluate(sock, 'Math.ceil(document.querySelector(".stage").getBoundingClientRect().height)')
    await cdp(sock, 'Emulation.setDeviceMetricsOverride', {
      width: WIDTH, height, deviceScaleFactor: 1, mobile: false,
    })
    await evaluate(sock, 'new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))', true)
  }

  const shot = await cdp(sock, 'Page.captureScreenshot', {
    format: 'png',
    clip: { x: 0, y: 0, width: WIDTH, height, scale: 1 },
    captureBeyondViewport: false,
  })
  if (!shot.data) throw new Error(job.file + ': empty screenshot')
  const pngBuf = Buffer.from(shot.data, 'base64')
  writeFileSync(path.join(here, job.file), pngBuf)
  const sha256 = createHash('sha256').update(pngBuf).digest('hex')
  console.log(`docs/readme/${job.file} (${WIDTH}x${height}, sha256=${sha256})`)
  return { file: 'docs/readme/' + job.file, width: WIDTH, height, sha256 }
}

try {
  userDataDir = mkdtempSync(path.join(tmpdir(), 'coco-frontdoor-render-'))

  chrome = spawn(CHROME, [
    '--headless=new',
    '--remote-debugging-port=0',
    '--user-data-dir=' + userDataDir,
    '--no-first-run',
    '--hide-scrollbars',
    '--force-color-profile=srgb',
    '--font-render-hinting=none',
    'about:blank',
  ], { stdio: ['ignore', 'ignore', 'pipe'] })
  chrome.stderr.on('data', (buf) => {
    chromeLog = (chromeLog + buf.toString()).slice(-2000)
  })

  const port = await debugPort()
  let ws
  for (let i = 0; i < 40 && !ws; i++) {
    if (chrome.exitCode !== null) break
    try {
      const list = await (await fetch('http://127.0.0.1:' + port + '/json/list')).json()
      const page = list.find((x) => x.type === 'page' && x.webSocketDebuggerUrl)
      ws = page && page.webSocketDebuggerUrl
    } catch { /* debugger not up yet */ }
    if (!ws) await sleep(250)
  }
  if (!ws) throw new Error('Chrome debugger did not open on port ' + port)

  const sock = new WebSocket(ws)
  sock.onmessage = (m) => {
    const d = JSON.parse(m.data)
    if (d.id && wait.has(d.id)) {
      const pending = wait.get(d.id)
      wait.delete(d.id)
      if (d.error) pending.reject(new Error(d.error.message || JSON.stringify(d.error)))
      else pending.resolve(d.result || {})
    }
  }
  await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error('WebSocket timeout')), 10000)
    sock.onopen = () => { clearTimeout(timer); resolve() }
    sock.onerror = () => { clearTimeout(timer); reject(new Error('WebSocket failed')) }
  })

  await cdp(sock, 'Page.enable')
  await cdp(sock, 'Runtime.enable')

  const images = []
  for (const job of JOBS) images.push(await renderJob(sock, job))

  const meta = { schema: 1, counts, images }
  writeFileSync(outMeta, JSON.stringify(meta, null, 2) + '\n', 'utf8')
  console.log('docs/readme/frontdoor-counts.json written')

  sock.close()
} catch (err) {
  console.error(err && err.stack ? err.stack : err)
  process.exitCode = 1
} finally {
  stopChrome('SIGTERM')
  await sleep(400)
  cleanup()
}
