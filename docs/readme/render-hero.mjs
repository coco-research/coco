#!/usr/bin/env node
// Render docs/readme/hero-dark.png from docs/asset-counts.json in the v1.5.0 dark hero look
// and write docs/readme/hero-counts.json for tests/check-hero-banner.py.
// Node >= 22. Built-in fetch, crypto, and WebSocket only. No Playwright, no Puppeteer, no npm deps.

import { spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { mkdtempSync, rmSync, readFileSync, writeFileSync, existsSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const WIDTH = 1600
const HEIGHT = 900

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
const outPng = path.join(here, 'hero-dark.png')
const outMeta = path.join(here, 'hero-counts.json')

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
const personas = Number(countsData.personas.total)
const skills = Number(countsData.skills.total)
const commands = Number(countsData.commands.customer_facing)
if (!Number.isInteger(personas) || !Number.isInteger(skills) || !Number.isInteger(commands)) {
  console.error('Invalid counts in ' + countsPath)
  process.exit(1)
}
const countsLine = `${personas} PERSONAS | ${skills} SKILLS | ${commands} COMMANDS`

function buildHtml() {
  // Visual layout calibrated to the v1.5.0 1600x900 black-ground hero (two-arc COCO mark,
  // geometric wordmark, tracked subtitle, accent rule, live counts row, quiet footer).
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  html, body {
    width: ${WIDTH}px;
    height: ${HEIGHT}px;
    background: #000000;
    overflow: hidden;
    -webkit-font-smoothing: antialiased;
    text-rendering: geometricPrecision;
  }
  .stage {
    width: ${WIDTH}px;
    height: ${HEIGHT}px;
    background: #000000;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    font-family: "SF Pro Display", -apple-system, "Helvetica Neue", Helvetica, Arial, sans-serif;
  }
  .mark {
    width: 296px;
    height: 248px;
    margin-bottom: 24px;
    display: block;
  }
  .wordmark {
    color: #FFFFFF;
    font-size: 92px;
    font-weight: 700;
    letter-spacing: 0.09em;
    line-height: 1;
    padding-left: 0.09em;
    margin-bottom: 22px;
  }
  .subtitle {
    color: #D4D8DF;
    font-size: 21px;
    font-weight: 600;
    letter-spacing: 0.28em;
    line-height: 1;
    padding-left: 0.28em;
    margin-bottom: 30px;
  }
  .rule {
    width: 48px;
    height: 3px;
    border-radius: 2px;
    background: #1E5A8A;
    margin-bottom: 34px;
  }
  .counts {
    display: flex;
    align-items: baseline;
    justify-content: center;
    gap: 28px;
    font-family: "SF Mono", "Menlo", "Monaco", "Consolas", monospace;
    font-size: 21px;
    letter-spacing: 0.14em;
    line-height: 1;
    margin-bottom: 24px;
  }
  .counts .num {
    color: #FFFFFF;
    font-weight: 700;
  }
  .counts .lbl {
    color: #B4BAC4;
    font-weight: 400;
  }
  .counts .sep {
    color: #3A3F47;
    font-weight: 300;
  }
  .tagline {
    color: #5C626B;
    font-family: "SF Mono", "Menlo", "Monaco", "Consolas", monospace;
    font-size: 16px;
    font-weight: 400;
    letter-spacing: 0.22em;
    line-height: 1;
    padding-left: 0.22em;
  }
</style>
</head>
<body>
  <div class="stage">
    <svg class="mark" viewBox="108 134 296 248" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
      <defs>
        <linearGradient id="intelligence" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stop-color="#C2A8FF"/>
          <stop offset="50%" stop-color="#7FB8FF"/>
          <stop offset="100%" stop-color="#A6F0CD"/>
        </linearGradient>
      </defs>
      <path d="M 232 158 A 100 100 0 1 0 232 358"
            stroke="#FFFFFF" stroke-width="24" stroke-linecap="round" fill="none"/>
      <path d="M 280 158 A 100 100 0 1 1 280 358"
            stroke="url(#intelligence)" stroke-width="24" stroke-linecap="round" fill="none"/>
    </svg>
    <div class="wordmark">COCO</div>
    <div class="subtitle">SUPER INTELLIGENCE</div>
    <div class="rule"></div>
    <div class="counts">
      <span><span class="num">${personas}</span> <span class="lbl">PERSONAS</span></span>
      <span class="sep">|</span>
      <span><span class="num">${skills}</span> <span class="lbl">SKILLS</span></span>
      <span class="sep">|</span>
      <span><span class="num">${commands}</span> <span class="lbl">COMMANDS</span></span>
    </div>
    <div class="tagline">LOCAL. OPEN-CORE. NO TELEMETRY.</div>
  </div>
</body>
</html>
`
}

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

try {
  userDataDir = mkdtempSync(path.join(tmpdir(), 'coco-hero-render-'))
  const htmlFile = path.join(userDataDir, 'hero.html')
  writeFileSync(htmlFile, buildHtml(), 'utf8')

  chrome = spawn(CHROME, [
    '--headless=new',
    '--remote-debugging-port=0',
    '--user-data-dir=' + userDataDir,
    '--no-first-run',
    '--hide-scrollbars',
    '--force-color-profile=srgb',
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
  await cdp(sock, 'Emulation.setDeviceMetricsOverride', {
    width: WIDTH,
    height: HEIGHT,
    deviceScaleFactor: 1,
    mobile: false,
  })
  const fileUrl = pathToFileURL(htmlFile).href
  await cdp(sock, 'Page.navigate', { url: fileUrl })

  let ready = false
  const readyExpr = `location.href === ${JSON.stringify(fileUrl)} && document.readyState === "complete" && !!document.querySelector(".counts .num")`
  for (let i = 0; i < 50; i++) {
    try {
      if (await evaluate(sock, readyExpr)) { ready = true; break }
    } catch { /* context swapped on nav */ }
    await sleep(100)
  }
  if (!ready) throw new Error('Hero page did not finish loading')

  await evaluate(sock, 'document.fonts.ready.then(() => true)', true)
  await evaluate(sock, 'new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))', true)

  const shot = await cdp(sock, 'Page.captureScreenshot', {
    format: 'png',
    clip: { x: 0, y: 0, width: WIDTH, height: HEIGHT, scale: 1 },
    captureBeyondViewport: false,
  })
  if (!shot.data) throw new Error('Empty screenshot')

  const pngBuf = Buffer.from(shot.data, 'base64')
  const sha256 = createHash('sha256').update(pngBuf).digest('hex')
  writeFileSync(outPng, pngBuf)

  const meta = {
    schema: 1,
    image: 'docs/readme/hero-dark.png',
    width: WIDTH,
    height: HEIGHT,
    sha256,
    counts: { personas, skills, commands },
    text: countsLine,
  }
  writeFileSync(outMeta, JSON.stringify(meta, null, 2) + '\n', 'utf8')
  console.log(`${outPng} (${WIDTH}x${HEIGHT}, sha256=${sha256.slice(0, 12)}, "${countsLine}")`)

  sock.close()
} catch (err) {
  console.error(err && err.stack ? err.stack : err)
  process.exitCode = 1
} finally {
  stopChrome('SIGTERM')
  await sleep(400)
  cleanup()
}
