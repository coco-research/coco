#!/usr/bin/env node
// Render the Coco Super Intelligence README visual suite (count-free and
// version-free) and write docs/readme/hero-counts.json for
// tests/check-hero-banner.py.
//
// Outputs:
//   - docs/readme/hero-dark.png          (1600x620)
//   - docs/readme/hero-light.png         (1600x620)
//   - docs/readme/local-first-dark.png   (1600x380)
//   - docs/readme/local-first-light.png  (1600x380)
//   - docs/readme/board-strip-dark.png   (1600x540)
//   - docs/readme/board-strip-light.png  (1600x540)
//   - docs/readme/social-preview.png     (1280x640, generated unless --readme-only)
//
// Flags:
//   --readme-only  Skip docs/readme/social-preview.png
//   --dump-text    Print JSON map of visible painted text for each visual and exit
//
// Node >= 22. Built-in fetch, crypto, and WebSocket only. Zero npm dependencies.

import { spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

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
const outMeta = path.join(here, 'hero-counts.json')
const readmeOnly = process.argv.includes('--readme-only')
const dumpText = process.argv.includes('--dump-text')

const HERO_HEADLINE = 'Summon an advisory board of expert personas.'
const HERO_ALT =
  'Coco Super Intelligence: summon an advisory board of expert personas inside your AI coding tool'

const DEPT_META = [
  { key: 'engineering', short: 'ENG', name: 'Engineering', prefix: '/SI-Eng-*', focus: 'Architecture · Cloud · Systems · SRE', active: true },
  { key: 'ai', short: 'AI', name: 'AI Research', prefix: '/SI-AI-*', focus: 'Models · Alignment · Agents · Evals', active: true },
  { key: 'product-design', short: 'PD', name: 'Product & Design', prefix: '/SI-PD-*', focus: 'Strategy · Systems · UX · Growth', active: true },
  { key: 'finance', short: 'FIN', name: 'Finance', prefix: '/SI-Fin-*', focus: 'Valuation · Macro · Capital · FP&A', active: true },
  { key: 'trading', short: 'TRD', name: 'Trading', prefix: '/SI-Trade-*', focus: 'Quant · Microstructure · Risk', active: false },
  { key: 'climate-energy', short: 'CLM', name: 'Climate & Energy', prefix: '/SI-Climate-*', focus: 'Grid · Carbon · Clean-Tech Policy', active: false },
  { key: 'legal-ip', short: 'LGL', name: 'Legal & IP', prefix: '/SI-Legal-*', focus: 'Patents · Privacy · Antitrust', active: false },
  { key: 'risk-compliance', short: 'GRC', name: 'Risk & Compliance', prefix: '/SI-GRC-*', focus: 'Privacy · Audits · Security', active: false },
  { key: 'strategy', short: 'STR', name: 'Strategy', prefix: '/SI-Strat-*', focus: 'Platform Economics · Business Models', active: true },
  { key: 'data-analytics', short: 'DAT', name: 'Data & Analytics', prefix: '/SI-Data-*', focus: 'Pipelines · Experimentation · BI', active: false },
  { key: 'healthcare-life-sciences', short: 'HLT', name: 'Healthcare & Bio', prefix: '/SI-Health-*', focus: 'Genomics · Trials · Health Policy', active: false },
  { key: 'education-edtech', short: 'EDU', name: 'Education & EdTech', prefix: '/SI-Edu-*', focus: 'Learning Science · Curriculum', active: false },
  { key: 'gtm', short: 'GTM', name: 'Sales & GTM', prefix: '/SI-GTM-*', focus: 'PMF · Sales Ops · Positioning', active: true },
]

// Embed vendored SIL OFL variable fonts directly as base64 data URIs so rendering is
// local, instant, and deterministic.
function fontDataUri(filename) {
  const fp = path.join(repoRoot, 'assets', 'vendor', 'fonts', filename)
  if (!existsSync(fp)) return ''
  return 'data:font/woff2;base64,' + readFileSync(fp).toString('base64')
}

const ARCHIVO_URI = fontDataUri('archivo-latin-wdth-normal.woff2')
const MARTIAN_URI = fontDataUri('martian-mono-latin-wdth-normal.woff2')

const FONTS_CSS = `
${ARCHIVO_URI ? `@font-face { font-family: 'Archivo'; font-style: normal; font-weight: 100 900; font-stretch: 62% 125%; src: url('${ARCHIVO_URI}') format('woff2'); }` : ''}
${MARTIAN_URI ? `@font-face { font-family: 'Martian Mono'; font-style: normal; font-weight: 100 800; font-stretch: 75% 112%; src: url('${MARTIAN_URI}') format('woff2'); }` : ''}
`

const PALETTES = {
  dark: {
    paper: '#03050b',
    surface: '#090e1d',
    raised: '#0e152b',
    ink: '#eceae4',
    ink2: '#b8b7b0',
    ink3: '#7e8496',
    line: 'rgba(150, 178, 255, 0.16)',
    lineStrong: 'rgba(150, 178, 255, 0.30)',
    gridDot: 'rgba(150, 178, 255, 0.11)',
    blue: '#2f4bff',
    blueText: '#8fa2ff',
    blueSoft: 'rgba(47, 75, 255, 0.16)',
    blueBorder: 'rgba(143, 162, 255, 0.38)',
    green: '#3fd98a',
    greenSoft: 'rgba(63, 217, 138, 0.14)',
    greenBorder: 'rgba(63, 217, 138, 0.38)',
    amber: '#ffb44a',
    amberSoft: 'rgba(255, 180, 74, 0.14)',
    amberBorder: 'rgba(255, 180, 74, 0.38)',
    markStroke: '#eceae4',
    barTrack: 'rgba(150, 178, 255, 0.12)',
    outerBorder: 'rgba(150, 178, 255, 0.22)',
  },
  light: {
    paper: '#f3f2ee',
    surface: '#ffffff',
    raised: '#faf9f5',
    ink: '#0b0c10',
    ink2: '#3b3d44',
    ink3: '#616570',
    line: 'rgba(11, 12, 16, 0.12)',
    lineStrong: 'rgba(11, 12, 16, 0.24)',
    gridDot: 'rgba(11, 12, 16, 0.08)',
    blue: '#1234ff',
    blueText: '#1234ff',
    blueSoft: 'rgba(18, 52, 255, 0.08)',
    blueBorder: 'rgba(18, 52, 255, 0.26)',
    green: '#0b7a45',
    greenSoft: 'rgba(11, 122, 69, 0.09)',
    greenBorder: 'rgba(11, 122, 69, 0.28)',
    amber: '#a35600',
    amberSoft: 'rgba(163, 86, 0, 0.09)',
    amberBorder: 'rgba(163, 86, 0, 0.28)',
    markStroke: '#0b0c10',
    barTrack: 'rgba(11, 12, 16, 0.09)',
    outerBorder: 'rgba(11, 12, 16, 0.16)',
  },
}

function baseCss(width, height, theme) {
  const c = PALETTES[theme]
  return `
${FONTS_CSS}
* { box-sizing: border-box; margin: 0; padding: 0; }
html, body {
  width: ${width}px;
  height: ${height}px;
  overflow: hidden;
  background: ${c.paper};
  color: ${c.ink};
  font-family: 'Archivo', -apple-system, 'Helvetica Neue', Arial, sans-serif;
  -webkit-font-smoothing: antialiased;
  text-rendering: geometricPrecision;
}
.mono {
  font-family: 'Martian Mono', 'SF Mono', Menlo, Consolas, monospace;
}
.frame {
  position: relative;
  width: ${width}px;
  height: ${height}px;
  background: ${c.paper};
  border: 1px solid ${c.outerBorder};
  overflow: hidden;
}
.dot-grid {
  position: absolute;
  inset: 0;
  background-image: radial-gradient(${c.gridDot} 1px, transparent 1px);
  background-size: 24px 24px;
  pointer-events: none;
}
`
}

function cocoMarkSvg(theme, size = 34) {
  const c = PALETTES[theme]
  return `<svg width="${size}" height="${Math.round(size * 0.84)}" viewBox="108 134 296 248" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
    <defs>
      <linearGradient id="cocoArc-${theme}" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0%" stop-color="${c.blue}"/>
        <stop offset="55%" stop-color="${c.blueText}"/>
        <stop offset="100%" stop-color="${c.green}"/>
      </linearGradient>
    </defs>
    <path d="M 232 158 A 100 100 0 1 0 232 358" stroke="${c.markStroke}" stroke-width="26" stroke-linecap="round" fill="none"/>
    <path d="M 280 158 A 100 100 0 1 1 280 358" stroke="url(#cocoArc-${theme})" stroke-width="26" stroke-linecap="round" fill="none"/>
  </svg>`
}

function buildConvergenceSvg(theme, width = 620, height = 420) {
  const c = PALETTES[theme]
  const vw = 620
  const vh = 420
  const topY = 44
  const botY = vh - 24
  const stepY = (botY - topY) / (DEPT_META.length - 1)
  const leftX = 112
  const midX = 358
  const midY = (topY + botY) / 2
  const outX = 548

  const paths = []
  const nodes = []
  const labels = []

  DEPT_META.forEach((d, idx) => {
    const y = topY + idx * stepY
    const isAct = d.active
    const r = isAct ? 5.6 : 4.2
    const ctrl1X = leftX + 106
    const ctrl2X = midX - 94
    const stroke = isAct ? c.blueText : c.line
    const sw = isAct ? 1.85 : 1.0
    const op = isAct ? 0.88 : 0.72

    paths.push(
      `<path d="M ${leftX} ${y.toFixed(1)} C ${ctrl1X} ${y.toFixed(1)}, ${ctrl2X} ${midY.toFixed(1)}, ${midX - 52} ${midY.toFixed(1)}" fill="none" stroke="${stroke}" stroke-width="${sw}" stroke-opacity="${op}"/>`
    )
    nodes.push(
      `<circle cx="${leftX}" cy="${y.toFixed(1)}" r="${r.toFixed(1)}" fill="${isAct ? c.blue : c.surface}" stroke="${isAct ? c.blueText : c.lineStrong}" stroke-width="${isAct ? 1.6 : 1.2}"/>`
    )
    labels.push(
      `<text x="${leftX - 14}" y="${(y + 3.5).toFixed(1)}" text-anchor="end" font-family="'Martian Mono', monospace" font-size="10.5" font-weight="${isAct ? 600 : 400}" fill="${isAct ? c.ink : c.ink3}">${d.short}</text>`
    )
  })

  const conflictArcs = `
    <path d="M ${midX - 30} ${midY - 38} Q ${midX + 6} ${midY - 64} ${midX + 34} ${midY - 28}" fill="none" stroke="${c.amber}" stroke-width="1.6" stroke-dasharray="4 3"/>
    <path d="M ${midX - 30} ${midY + 38} Q ${midX + 6} ${midY + 64} ${midX + 34} ${midY + 28}" fill="none" stroke="${c.amber}" stroke-width="1.6" stroke-dasharray="4 3"/>
    <circle cx="${midX - 30}" cy="${midY - 38}" r="4.5" fill="${c.amber}"/>
    <circle cx="${midX + 34}" cy="${midY - 28}" r="4.5" fill="${c.blueText}"/>
    <circle cx="${midX - 30}" cy="${midY + 38}" r="4.5" fill="${c.blueText}"/>
    <circle cx="${midX + 34}" cy="${midY + 28}" r="4.5" fill="${c.amber}"/>
  `

  return `<svg width="${width}" height="${height}" viewBox="0 0 ${vw} ${vh}" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
    <line x1="${leftX}" y1="26" x2="${leftX}" y2="${vh - 10}" stroke="${c.line}" stroke-width="1" stroke-dasharray="2 5"/>
    <line x1="${midX}" y1="26" x2="${midX}" y2="${vh - 10}" stroke="${c.line}" stroke-width="1" stroke-dasharray="2 5"/>
    <line x1="${midX + 54}" y1="${midY}" x2="${outX - 28}" y2="${midY}" stroke="${c.green}" stroke-width="2"/>
    <path d="M ${midX + 46} ${midY + 26} C ${midX + 94} ${midY + 56}, ${outX - 72} ${midY + 72}, ${outX - 18} ${midY + 72}" fill="none" stroke="${c.amber}" stroke-width="1.5" stroke-dasharray="4 4"/>

    ${paths.join('\n')}
    ${nodes.join('\n')}
    ${labels.join('\n')}

    <circle cx="${midX}" cy="${midY}" r="74" fill="${c.surface}" stroke="${c.lineStrong}" stroke-width="1.2"/>
    <circle cx="${midX}" cy="${midY}" r="54" fill="${c.raised}" stroke="${c.blueBorder}" stroke-width="1.6"/>
    ${conflictArcs}
    <text x="${midX}" y="${midY - 6}" text-anchor="middle" font-family="'Martian Mono', monospace" font-size="11" font-weight="700" fill="${c.ink}">ROUTED SEATS</text>
    <text x="${midX}" y="${midY + 12}" text-anchor="middle" font-family="'Martian Mono', monospace" font-size="9.5" fill="${c.blueText}">--DEBATE</text>

    <circle cx="${outX}" cy="${midY}" r="26" fill="${c.greenSoft}" stroke="${c.green}" stroke-width="2"/>
    <circle cx="${outX}" cy="${midY}" r="8" fill="${c.green}"/>
    <text x="${outX}" y="${midY - 38}" text-anchor="middle" font-family="'Martian Mono', monospace" font-size="10.5" font-weight="700" fill="${c.green}">VERDICT</text>
    <text x="${outX}" y="${midY + 42}" text-anchor="middle" font-family="'Martian Mono', monospace" font-size="9" fill="${c.ink2}">CITED STANCES</text>

    <circle cx="${outX - 10}" cy="${midY + 72}" r="5.5" fill="${c.amber}"/>
    <text x="${outX - 10}" y="${midY + 92}" text-anchor="middle" font-family="'Martian Mono', monospace" font-size="9.5" font-weight="600" fill="${c.amber}">NAMED DISSENT</text>

    <text x="${leftX}" y="14" text-anchor="end" font-family="'Martian Mono', monospace" font-size="9.5" letter-spacing="1.1" fill="${c.ink3}">DEPARTMENTS</text>
    <text x="${midX}" y="14" text-anchor="middle" font-family="'Martian Mono', monospace" font-size="9.5" letter-spacing="1.1" fill="${c.ink3}">CONFLICT ROUTING</text>
    <text x="${outX}" y="14" text-anchor="middle" font-family="'Martian Mono', monospace" font-size="9.5" letter-spacing="1.1" fill="${c.ink3}">DECISION</text>
  </svg>`
}

function buildHeroHtml(theme) {
  const c = PALETTES[theme]
  const W = 1600
  const H = 620
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<style>
${baseCss(W, H, theme)}
.hero-inner {
  position: relative;
  z-index: 1;
  width: 100%;
  height: 100%;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
}
.hero-main {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 40px 56px 24px 56px;
  flex: 1;
  gap: 24px;
}
.left {
  width: 850px;
  display: flex;
  flex-direction: column;
  gap: 20px;
}
.brand-row {
  display: flex;
  align-items: center;
  gap: 14px;
}
.brand-name {
  font-size: 13px;
  font-weight: 700;
  letter-spacing: 0.16em;
  text-transform: uppercase;
  color: ${c.ink};
}
.pill {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding: 5px 12px;
  border: 1px solid ${c.lineStrong};
  background: ${c.surface};
  font-size: 11px;
  letter-spacing: 0.08em;
  color: ${c.ink2};
}
.pill-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: ${c.blue};
}
h1 {
  font-size: 62px;
  font-weight: 700;
  line-height: 1.04;
  letter-spacing: -0.032em;
  color: ${c.ink};
}
h1 .accent {
  color: ${c.blueText};
}
.sub {
  font-size: 20px;
  line-height: 1.48;
  color: ${c.ink2};
  max-width: 760px;
  font-weight: 400;
}
.cmd-row {
  display: flex;
  align-items: center;
  gap: 16px;
  margin-top: 4px;
}
.cmd-box {
  display: inline-flex;
  align-items: center;
  gap: 10px;
  padding: 12px 20px;
  background: ${c.surface};
  border: 1px solid ${c.blueBorder};
  font-size: 16px;
  font-weight: 600;
  color: ${c.ink};
}
.cmd-prompt {
  color: ${c.blueText};
}
.cmd-meta {
  font-size: 12px;
  color: ${c.ink3};
  letter-spacing: 0.06em;
}
.right {
  width: 620px;
  display: flex;
  align-items: center;
  justify-content: flex-end;
}
.pillars {
  display: grid;
  grid-template-columns: repeat(4, 1fr);
  border-top: 1px solid ${c.line};
  background: ${c.surface};
}
.p-cell {
  padding: 16px 28px;
  border-right: 1px solid ${c.line};
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.p-cell:last-child { border-right: none; }
.p-kicker {
  font-size: 10px;
  font-weight: 600;
  letter-spacing: 0.14em;
  color: ${c.blueText};
}
.p-title {
  font-size: 19px;
  font-weight: 700;
  letter-spacing: -0.015em;
  color: ${c.ink};
}
.p-sub {
  font-size: 11px;
  color: ${c.ink3};
  letter-spacing: 0.02em;
}
</style>
</head>
<body>
  <div class="frame" data-ready="1">
    <div class="dot-grid"></div>
    <div class="hero-inner">
      <div class="hero-main">
        <div class="left">
          <div class="brand-row">
            ${cocoMarkSvg(theme, 34)}
            <span class="brand-name mono">COCO SUPER INTELLIGENCE</span>
            <span class="pill mono"><span class="pill-dot"></span>APACHE-2.0 CORE · LOCAL STATE</span>
          </div>
          <h1>Summon an advisory board<br>of <span class="accent">expert personas.</span></h1>
          <p class="sub">Conflict-routed expert debate with cited stances and named dissent, inside your coding agent.</p>
          <div class="cmd-row">
            <div class="cmd-box mono"><span class="cmd-prompt">$</span> npx cocosuperintelligence</div>
            <div class="cmd-meta mono">FILES STAY ON YOUR MACHINE · APACHE-2.0 CORE</div>
          </div>
        </div>
        <div class="right">
          ${buildConvergenceSvg(theme, 620, 420)}
        </div>
      </div>
      <div class="pillars">
        <div class="p-cell">
          <div class="p-kicker mono">SUPER INTELLIGENCE</div>
          <div class="p-title">Advisory Board</div>
          <div class="p-sub mono">Conflict-routed debate · cited stances</div>
        </div>
        <div class="p-cell">
          <div class="p-kicker mono">WORKFLOWS</div>
          <div class="p-title">Agent Skills</div>
          <div class="p-sub mono">Structured procedures · checks &amp; templates</div>
        </div>
        <div class="p-cell">
          <div class="p-kicker mono">EXECUTION</div>
          <div class="p-title">Slash Commands</div>
          <div class="p-sub mono">/team pipelines · generated /SI-* panels</div>
        </div>
        <div class="p-cell">
          <div class="p-kicker mono">INTEGRATION</div>
          <div class="p-title">Coding Tools</div>
          <div class="p-sub mono">Install adapters · local stdio MCP</div>
        </div>
      </div>
    </div>
  </div>
</body>
</html>`
}

function buildLoopHtml(theme) {
  const c = PALETTES[theme]
  const W = 1600
  const H = 380
  const steps = [
    {
      tag: 'INSTALL ONCE',
      accent: c.blueText,
      accentBg: c.blueSoft,
      accentBorder: c.blueBorder,
      cmd: '$ npx cocosuperintelligence',
      title: 'Wire into the coding tool you already use',
      body: 'Clones the latest pinned release with dry-run plans, flock locking, rollback on error, and backups. Ships native install adapters plus a local stdio MCP server.',
      foot: 'DRY-RUN PLANS · MANIFEST UNINSTALL',
    },
    {
      tag: 'CONVENE THE BOARD',
      accent: c.amber,
      accentBg: c.amberSoft,
      accentBorder: c.amberBorder,
      cmd: '/SI-Decide --debate "REST -&gt; GraphQL?"',
      title: 'Route a conflict-balanced expert panel',
      body: 'Stage A embeds your prompt locally with keyword fallback across departments and cells. Stage B seats opposing personas along declared conflict pairs to surface cited stances and named dissent.',
      foot: 'CONFLICT-PAIR ROUNDS · INLINE [EXTRAPOLATED] FLAG',
    },
    {
      tag: 'SHIP &amp; PERSIST',
      accent: c.green,
      accentBg: c.greenSoft,
      accentBorder: c.greenBorder,
      cmd: '/team:ship  ·  /gsd-execute-phase',
      title: 'Execute with gates that survive /clear',
      body: 'Hand the verdict to layered /team squads (plan approval, mechanical verification gates, clean-checkout checks), GSD phases (.planning/), Brain &amp; M0 local SQLite, and .goal.md — all on your disk.',
      foot: 'LOCAL SQLITE MEMORY · GATED PIPELINES',
    },
  ]

  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<style>
${baseCss(W, H, theme)}
.wrap {
  position: relative;
  z-index: 1;
  width: 100%;
  height: 100%;
  padding: 28px 36px;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
}
.hdr {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding-bottom: 14px;
  border-bottom: 1px solid ${c.line};
}
.hdr-left {
  font-size: 12px;
  font-weight: 700;
  letter-spacing: 0.16em;
  color: ${c.ink};
}
.hdr-right {
  font-size: 11px;
  letter-spacing: 0.10em;
  color: ${c.ink3};
}
.cards {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 20px;
  flex: 1;
  margin-top: 18px;
}
.card {
  background: ${c.surface};
  border: 1px solid ${c.lineStrong};
  padding: 22px 24px 18px 24px;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
}
.c-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 12px;
}
.c-step {
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.14em;
  padding: 4px 10px;
}
.c-cmd {
  font-size: 12.5px;
  font-weight: 600;
  color: ${c.ink};
  background: ${c.raised};
  border: 1px solid ${c.line};
  padding: 8px 12px;
  margin-bottom: 12px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.c-title {
  font-size: 20px;
  font-weight: 700;
  letter-spacing: -0.02em;
  color: ${c.ink};
  margin-bottom: 8px;
}
.c-body {
  font-size: 13.5px;
  line-height: 1.50;
  color: ${c.ink2};
}
.c-foot {
  margin-top: 14px;
  padding-top: 10px;
  border-top: 1px solid ${c.line};
  font-size: 10px;
  letter-spacing: 0.09em;
  color: ${c.ink3};
}
</style>
</head>
<body>
  <div class="frame" data-ready="1">
    <div class="dot-grid"></div>
    <div class="wrap">
      <div class="hdr">
        <div class="hdr-left mono">FROM HARD QUESTION TO GATED DELIVERY — ON YOUR MACHINE</div>
        <div class="hdr-right mono">LOCAL FILES &amp; STATE · YOUR AGENT KEEPS ITS OWN MODEL PROVIDER</div>
      </div>
      <div class="cards">
        ${steps.map((s) => `
          <div class="card">
            <div>
              <div class="c-top">
                <span class="c-step mono" style="color:${s.accent};background:${s.accentBg};border:1px solid ${s.accentBorder};">${s.tag}</span>
              </div>
              <div class="c-cmd mono">${s.cmd}</div>
              <div class="c-title">${s.title}</div>
              <div class="c-body">${s.body}</div>
            </div>
            <div class="c-foot mono">${s.foot}</div>
          </div>
        `).join('')}
      </div>
    </div>
  </div>
</body>
</html>`
}

function buildBoardGridHtml(theme) {
  const c = PALETTES[theme]
  const W = 1600
  const H = 540
  const row1 = DEPT_META.slice(0, 5)
  const row2 = DEPT_META.slice(5, 9)
  const row3 = DEPT_META.slice(9, 13)

  function renderTile(d) {
    return `
      <div class="tile">
        <div class="tile-head">
          <span class="tile-prefix mono">${d.prefix}</span>
          <span class="tile-code mono">${d.short}</span>
        </div>
        <div class="tile-name">${d.name}</div>
        <div class="tile-focus">${d.focus}</div>
        <div class="tile-rule${d.active ? ' active' : ''}"></div>
      </div>
    `
  }

  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<style>
${baseCss(W, H, theme)}
.wrap {
  position: relative;
  z-index: 1;
  width: 100%;
  height: 100%;
  padding: 26px 34px 20px 34px;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
}
.hdr {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  padding-bottom: 14px;
  border-bottom: 1px solid ${c.line};
}
.hdr-title {
  display: flex;
  align-items: baseline;
  gap: 16px;
}
.hdr-main {
  font-size: 20px;
  font-weight: 700;
  letter-spacing: -0.02em;
  color: ${c.ink};
}
.hdr-sub {
  font-size: 12px;
  font-weight: 700;
  letter-spacing: 0.12em;
  color: ${c.blueText};
}
.hdr-right {
  font-size: 11px;
  letter-spacing: 0.08em;
  color: ${c.ink3};
}
.rows {
  display: flex;
  flex-direction: column;
  gap: 12px;
  flex: 1;
  margin: 16px 0 12px 0;
}
.row-5 {
  display: grid;
  grid-template-columns: repeat(5, 1fr);
  gap: 12px;
  flex: 1;
}
.row-4 {
  display: grid;
  grid-template-columns: repeat(4, 1fr);
  gap: 12px;
  flex: 1;
}
.tile {
  background: ${c.surface};
  border: 1px solid ${c.lineStrong};
  padding: 14px 16px 12px 16px;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
}
.tile-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 4px;
}
.tile-prefix {
  font-size: 10.5px;
  font-weight: 600;
  color: ${c.blueText};
}
.tile-code {
  font-size: 9.5px;
  color: ${c.ink3};
  letter-spacing: 0.08em;
}
.tile-name {
  font-size: 17px;
  font-weight: 700;
  letter-spacing: -0.015em;
  color: ${c.ink};
}
.tile-focus {
  font-size: 11.5px;
  color: ${c.ink2};
  margin-top: 4px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.tile-rule {
  margin-top: 10px;
  width: 100%;
  height: 2px;
  background: ${c.barTrack};
}
.tile-rule.active {
  background: ${c.blueBorder};
}
.ftr {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 10.5px;
  letter-spacing: 0.06em;
  color: ${c.ink3};
}
</style>
</head>
<body>
  <div class="frame" data-ready="1">
    <div class="dot-grid"></div>
    <div class="wrap">
      <div class="hdr">
        <div class="hdr-title">
          <span class="hdr-main">The Super Intelligence Advisory Board</span>
          <span class="hdr-sub mono">SPECIALIST DEPARTMENTS · EXPERTISE CELLS</span>
        </div>
        <div class="hdr-right mono">GENERATED /SI-* COMMANDS · LOCAL EMBED + KEYWORD FALLBACK</div>
      </div>
      <div class="rows">
        <div class="row-5">${row1.map(renderTile).join('')}</div>
        <div class="row-4">${row2.map(renderTile).join('')}</div>
        <div class="row-4">${row3.map(renderTile).join('')}</div>
      </div>
      <div class="ftr mono">
        <span>MODELED ON PUBLIC WRITING · NOT INDIVIDUAL VIEWS OR ENDORSEMENT</span>
        <span>DOMAIN FIT · CELL COVERAGE · PRODUCTIVE CONFLICT</span>
      </div>
    </div>
  </div>
</body>
</html>`
}

function buildSocialPreviewHtml() {
  const theme = 'dark'
  const c = PALETTES[theme]
  const W = 1280
  const H = 640
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<style>
${baseCss(W, H, theme)}
.og-inner {
  position: relative;
  z-index: 1;
  width: 100%;
  height: 100%;
  padding: 52px 60px 44px 60px;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
}
.og-main {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 24px;
  flex: 1;
}
.og-left {
  width: 610px;
  display: flex;
  flex-direction: column;
  gap: 20px;
}
.og-brand {
  display: flex;
  align-items: center;
  gap: 14px;
}
.og-eyebrow {
  font-size: 13px;
  font-weight: 700;
  letter-spacing: 0.16em;
  color: ${c.ink2};
}
.og-title {
  font-size: 54px;
  font-weight: 700;
  line-height: 1.05;
  letter-spacing: -0.032em;
  color: ${c.ink};
}
.og-title .accent { color: ${c.blueText}; }
.og-sub {
  font-size: 18px;
  line-height: 1.48;
  color: ${c.ink2};
  max-width: 580px;
}
.og-cmd {
  display: inline-flex;
  align-items: center;
  gap: 10px;
  padding: 12px 18px;
  background: ${c.surface};
  border: 1px solid ${c.blueBorder};
  font-size: 15.5px;
  font-weight: 600;
  color: ${c.ink};
  align-self: flex-start;
}
.og-right {
  width: 520px;
  display: flex;
  align-items: center;
  justify-content: flex-end;
}
.og-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding-top: 20px;
  border-top: 1px solid ${c.line};
  font-size: 13px;
  letter-spacing: 0.10em;
  color: ${c.ink2};
}
.og-foot strong { color: ${c.ink}; }
.og-foot .sep { color: ${c.lineStrong}; margin: 0 12px; }
</style>
</head>
<body>
  <div class="frame" data-ready="1">
    <div class="dot-grid"></div>
    <div class="og-inner">
      <div class="og-main">
        <div class="og-left">
          <div class="og-brand">
            ${cocoMarkSvg('dark', 36)}
            <span class="og-eyebrow mono">COCO RESEARCH · COCO SUPER INTELLIGENCE</span>
          </div>
          <div class="og-title">Summon an advisory<br>board of <span class="accent">expert<br>personas.</span></div>
          <div class="og-sub">Agent skills, slash commands, and conflict-routed expert panels inside the AI coding tool you already run.</div>
          <div class="og-cmd mono"><span style="color:${c.blueText}">$</span> npx cocosuperintelligence</div>
        </div>
        <div class="og-right">
          ${buildConvergenceSvg('dark', 520, 352)}
        </div>
      </div>
      <div class="og-foot mono">
        <div><strong>ADVISORY BOARD</strong><span class="sep">|</span><strong>AGENT SKILLS</strong><span class="sep">|</span><strong>SLASH COMMANDS</strong><span class="sep">|</span><strong>LOCAL MCP</strong></div>
        <div style="color:${c.blueText}">APACHE-2.0 CORE · LOCAL STATE</div>
      </div>
    </div>
  </div>
</body>
</html>`
}

const JOBS = [
  { id: 'hero-dark', rel: 'docs/readme/hero-dark.png', width: 1600, height: 620, html: () => buildHeroHtml('dark') },
  { id: 'hero-light', rel: 'docs/readme/hero-light.png', width: 1600, height: 620, html: () => buildHeroHtml('light') },
  { id: 'local-first-dark', rel: 'docs/readme/local-first-dark.png', width: 1600, height: 380, html: () => buildLoopHtml('dark') },
  { id: 'local-first-light', rel: 'docs/readme/local-first-light.png', width: 1600, height: 380, html: () => buildLoopHtml('light') },
  { id: 'board-strip-dark', rel: 'docs/readme/board-strip-dark.png', width: 1600, height: 540, html: () => buildBoardGridHtml('dark') },
  { id: 'board-strip-light', rel: 'docs/readme/board-strip-light.png', width: 1600, height: 540, html: () => buildBoardGridHtml('light') },
]
if (!readmeOnly) {
  JOBS.push({
    id: 'social-preview',
    rel: 'docs/readme/social-preview.png',
    width: 1280,
    height: 640,
    html: () => buildSocialPreviewHtml(),
    auxiliary: true,
  })
}

function extractVisibleText(html) {
  const bodyMatch = html.match(/<body[^>]*>([\s\S]*?)<\/body>/i)
  const body = bodyMatch ? bodyMatch[1] : html
  const stripped = body
    .replace(/<style[\s\S]*?<\/style>/gi, ' ')
    .replace(/<script[\s\S]*?<\/script>/gi, ' ')
    .replace(/<!--[\s\S]*?-->/g, ' ')
    .replace(/<br\s*\/?>/gi, ' ')
    .replace(/<[^>]+>/g, '\n')
    .replace(/&amp;/g, '&')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&nbsp;/g, ' ')
  return stripped
    .split(/\n+/)
    .map((s) => s.replace(/\s+/g, ' ').trim())
    .filter(Boolean)
}

if (dumpText) {
  const out = {}
  for (const job of JOBS) {
    out[job.rel] = extractVisibleText(job.html())
  }
  console.log(JSON.stringify(out, null, 2))
  process.exit(0)
}

const candidates = chromeCandidates()
const CHROME = candidates.find((p) => existsSync(p))
if (!CHROME) {
  const looked = candidates.length ? candidates.join(', ') : process.platform
  console.error('Chrome not found. Set CHROME_PATH to the browser binary. Looked for: ' + looked)
  process.exit(1)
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

  const assetRecords = {}
  const auxRecords = {}
  for (const job of JOBS) {
    const htmlFile = path.join(userDataDir, `${job.id}.html`)
    writeFileSync(htmlFile, job.html(), 'utf8')

    await cdp(sock, 'Emulation.setDeviceMetricsOverride', {
      width: job.width,
      height: job.height,
      deviceScaleFactor: 1,
      mobile: false,
    })
    const fileUrl = pathToFileURL(htmlFile).href
    await cdp(sock, 'Page.navigate', { url: fileUrl })

    let ready = false
    const readyExpr = `location.href === ${JSON.stringify(fileUrl)} && document.readyState === "complete" && !!document.querySelector('[data-ready="1"]')`
    for (let i = 0; i < 50; i++) {
      try {
        if (await evaluate(sock, readyExpr)) { ready = true; break }
      } catch { /* context swapped on nav */ }
      await sleep(100)
    }
    if (!ready) throw new Error(`Page did not finish loading for ${job.id}`)

    await evaluate(sock, 'document.fonts.ready.then(() => true)', true)
    await evaluate(sock, 'new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))', true)

    const shot = await cdp(sock, 'Page.captureScreenshot', {
      format: 'png',
      clip: { x: 0, y: 0, width: job.width, height: job.height, scale: 1 },
      captureBeyondViewport: false,
    })
    if (!shot.data) throw new Error('Empty screenshot for ' + job.id)

    const pngBuf = Buffer.from(shot.data, 'base64')
    const sha256 = createHash('sha256').update(pngBuf).digest('hex')
    const outPath = path.join(repoRoot, job.rel)
    mkdirSync(path.dirname(outPath), { recursive: true })
    writeFileSync(outPath, pngBuf)
    const rec = { width: job.width, height: job.height, sha256 }
    if (job.auxiliary) auxRecords[job.rel] = rec
    else assetRecords[job.rel] = rec
    console.log(`${job.rel} (${job.width}x${job.height}, sha256=${sha256.slice(0, 12)})`)
  }

  const heroDark = assetRecords['docs/readme/hero-dark.png']
  const meta = {
    schema: 3,
    image: 'docs/readme/hero-dark.png',
    width: heroDark.width,
    height: heroDark.height,
    sha256: heroDark.sha256,
    headline: HERO_HEADLINE,
    alt: HERO_ALT,
    policy: {
      counts_in_images: false,
      version_in_images: false,
    },
    assets: assetRecords,
    ...(Object.keys(auxRecords).length ? { auxiliary_assets: auxRecords } : {}),
  }
  writeFileSync(outMeta, JSON.stringify(meta, null, 2) + '\n', 'utf8')
  console.log(`docs/readme/hero-counts.json ("${HERO_HEADLINE}")`)

  sock.close()
} catch (err) {
  console.error(err && err.stack ? err.stack : err)
  process.exitCode = 1
} finally {
  stopChrome('SIGTERM')
  await sleep(400)
  cleanup()
}
