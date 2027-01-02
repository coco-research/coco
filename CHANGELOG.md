# Changelog

Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) · Versioning: [Semantic Versioning](https://semver.org/spec/v2.0.0.html)

---

## [2.12.0](https://github.com/coco-research/coco/compare/v2.11.0...v2.12.0) (2027-01-02)


### Features

* **core:** add strict bounded RFC 8259 JSON parser and control-char escaping ([#743](https://github.com/coco-research/coco/issues/743)) ([a9a1663](https://github.com/coco-research/coco/commit/a9a16636f6fe019d2767ea0ee52b7fd10fcdca9d))
* **skill-tools:** add pr-split core parser, classifiers, and graph ordering ([#735](https://github.com/coco-research/coco/issues/735)) ([b8b5bfe](https://github.com/coco-research/coco/commit/b8b5bfe6d4e1e9477adb6eded6380f42ecfc3a19))
* **skill-tools:** add review-pin core SHA-256, git helpers, and compute_pin ([#736](https://github.com/coco-research/coco/issues/736)) ([d317866](https://github.com/coco-research/coco/commit/d317866333e3c74895e0192126390d7915151202))


### Bug Fixes

* **bash32:** count only real codex/install.sh calls and update bash 3.2 task row ([#738](https://github.com/coco-research/coco/issues/738)) ([3c8b9db](https://github.com/coco-research/coco/commit/3c8b9dbf74c6e82c94c2641be70b09c90fe6462e))
* **skills:** flatten first-party block-scalar descriptions and guard frontmatter ([#741](https://github.com/coco-research/coco/issues/741)) ([70fb1ba](https://github.com/coco-research/coco/commit/70fb1babe6eb5b906535c8bea403a1a54c591c7c))
* **skills:** halt round and turn on non-retryable proposer exit code 4 ([#742](https://github.com/coco-research/coco/issues/742)) ([669f538](https://github.com/coco-research/coco/commit/669f53897820872bfaac58332fa0a3fced3b3b37))

## [2.11.0](https://github.com/coco-research/coco/compare/v2.10.2...v2.11.0) (2026-12-27)


### Features

* **skill-tools:** add publish-safety-check views and built-in detectors ([#731](https://github.com/coco-research/coco/issues/731)) ([ce9c222](https://github.com/coco-research/coco/commit/ce9c22279828161464650122cd1e0d1954e64fa6))


### Bug Fixes

* **codex:** paste every line of every rule into AGENTS.md ([#730](https://github.com/coco-research/coco/issues/730)) ([4562d94](https://github.com/coco-research/coco/commit/4562d9423fc5c53628c34e9ddebc306cdfca8781))
* **dates:** enforce 12-month window for unindented recent_signal_12mo lists ([#722](https://github.com/coco-research/coco/issues/722)) ([0e4f6a1](https://github.com/coco-research/coco/commit/0e4f6a1c57bc48f98187c86b9874211226e534f7))
* **vendor-check:** disable auto maintenance/gc and kill fetch process group on timeout ([#715](https://github.com/coco-research/coco/issues/715)) ([b1a7ffc](https://github.com/coco-research/coco/commit/b1a7ffc79c19e27f9d2a866ae49cb7518ffd08e6))
* **zed:** install the rules and skills where Zed reads them ([#726](https://github.com/coco-research/coco/issues/726)) ([993d7cf](https://github.com/coco-research/coco/commit/993d7cf29679cad5443098dee57b561d816e96aa)), refs [#227](https://github.com/coco-research/coco/issues/227)

## [2.10.2](https://github.com/coco-research/coco/compare/v2.10.1...v2.10.2) (2026-12-26)


### Bug Fixes

* **codex:** Codex, Aider and generic installs failed on the bash that ships with macOS since 2.10.0, now fixed, thanks to the contributor of [#725](https://github.com/coco-research/coco/pull/725) ([7b2e35a](https://github.com/coco-research/coco/commit/7b2e35acceaa092ecb285f672c4a8087224007f5))
* **counts:** Keep the README architecture diagram skill and command counts in sync with `docs/asset-counts.json`, fixing 239 to 240 skills ([#724](https://github.com/coco-research/coco/pull/724)) ([7fd14bf](https://github.com/coco-research/coco/commit/7fd14bfa79fae128980db25901b7a1fe757b5b2c))
* **tests:** Fail `check-registry-files.py` when no departments are checked or a department is missing from the registry ([#706](https://github.com/coco-research/coco/pull/706)) ([5de6f62](https://github.com/coco-research/coco/commit/5de6f62ad17fb657faf770e90ae459d14ec34662))


### Features

* **rust:** Add the initial Rust workspace (`coco-core`, `coco-skill-tools wcag-contrast`) and Rust CI workflow ([#716](https://github.com/coco-research/coco/pull/716)) ([161b188](https://github.com/coco-research/coco/commit/161b18896d16ed2a7fb8016822d817b473e99562))


### CI

* **npm:** Publish via npm Trusted Publishing (OIDC) with provenance and manual token fallback ([#713](https://github.com/coco-research/coco/pull/713)) ([5f671f9](https://github.com/coco-research/coco/commit/5f671f929662f5da77eecc34806193d611c0b7b1))
* **release-please:** Bump `googleapis/release-please-action` from 5.0.0 to 5.0.3 ([#719](https://github.com/coco-research/coco/pull/719)) ([17d54ad](https://github.com/coco-research/coco/commit/17d54ad4c6b09e6cd51693889146040cd9afaa43))

## [2.10.1](https://github.com/coco-research/coco/compare/v2.10.0...v2.10.1) (2026-12-14)


### Bug Fixes

* **adapters:** skip agents/THIRD-PARTY.md when linking agents ([#702](https://github.com/coco-research/coco/issues/702)) ([5184164](https://github.com/coco-research/coco/commit/518416464fa1f3bc02b6b3c64895119d3376a69b))

## [2.10.0](https://github.com/coco-research/coco/compare/v2.9.0...v2.10.0) (2026-12-14)


### Features

* **skills:** add impeccable SKILL.md and vendor-lock rule (h) ([#700](https://github.com/coco-research/coco/issues/700)) ([ddce39c](https://github.com/coco-research/coco/commit/ddce39c0bd95437f9f56e012aed5632696b42a9d))


### Bug Fixes

* **personas:** correct two persona summaries and one source link ([#696](https://github.com/coco-research/coco/issues/696)) ([c153e07](https://github.com/coco-research/coco/commit/c153e07547210aac662ee606b0823005efa46da6))
* **si:** give a whitespace-only voice_style an empty excerpt instead of stopping the build ([#538](https://github.com/coco-research/coco/issues/538)) ([#650](https://github.com/coco-research/coco/issues/650)) ([420ec57](https://github.com/coco-research/coco/commit/420ec570e4ec95d63822bdfa6aba531f3796b7eb))
* **si:** point the ai registry at superintelligence/ai/ research and cell paths ([#537](https://github.com/coco-research/coco/issues/537)) ([#651](https://github.com/coco-research/coco/issues/651)) ([2cf1e89](https://github.com/coco-research/coco/commit/2cf1e89e91ddcf28bc090350bd91f2f37d80be78))
* **si:** skip a persona with no slug instead of stopping the registry build ([#539](https://github.com/coco-research/coco/issues/539)) ([#649](https://github.com/coco-research/coco/issues/649)) ([f445642](https://github.com/coco-research/coco/commit/f44564283cd1ce15e07b30b727c77749e84799f7))

## [2.9.0](https://github.com/coco-research/coco/compare/v2.8.0...v2.9.0) (2026-12-13)


### Features

* **personas:** own pages can't carry authorship, credit or a dated title ([#686](https://github.com/coco-research/coco/issues/686)) ([0008702](https://github.com/coco-research/coco/commit/0008702e5cc0e2ae96fcc93d529cb4241dcdb2eb))


### Bug Fixes

* **personas:** tighten own-page CV, URL, extension and segment-boundary checks ([#691](https://github.com/coco-research/coco/issues/691)) ([39eb82c](https://github.com/coco-research/coco/commit/39eb82c3b298c3c857a8cbf91244698394a4c61e))

## [2.8.0](https://github.com/coco-research/coco/compare/v2.7.0...v2.8.0) (2026-12-11)


### Features

* **personas:** add 50 researched Super Intelligence personas (batch 1: 48 active, 2 held across climate-energy, data-analytics, education-edtech, engineering, gtm, healthcare-life-sciences, legal-ip, strategy, trading) ([#674](https://github.com/coco-research/coco/issues/674)) ([4c7cdb9](https://github.com/coco-research/coco/commit/4c7cdb901052d1ed523388aa96959ed862e24f97))
* **personas:** add 25 researched Super Intelligence personas (batch 2: 24 active, 1 held across climate-energy, data-analytics, education-edtech, finance, healthcare-life-sciences, legal-ip, product-design, risk-compliance, strategy, trading) ([#675](https://github.com/coco-research/coco/issues/675)) ([797da83](https://github.com/coco-research/coco/commit/797da833c0cff867f22f41092205b0e5eefd6713))
* **personas:** add pinned-date checks to the persona batch gate ([#670](https://github.com/coco-research/coco/issues/670)) ([9c98559](https://github.com/coco-research/coco/commit/9c9855980cfd8ecd1276ead3f4dfd6b147852bd6))
* **personas:** check carried evidence spans in the persona batch gate ([#677](https://github.com/coco-research/coco/issues/677)) ([7359e52](https://github.com/coco-research/coco/commit/7359e5268326a98555f6f60a60c37e96a65842c0))
* **personas:** tighten the dated-title rule in the carry check ([#678](https://github.com/coco-research/coco/issues/678)) ([e217fd2](https://github.com/coco-research/coco/commit/e217fd24267da15e22c15497ecff89a51511536f))


### Bug Fixes

* **counts:** skip status: held personas in build-index counts ([#665](https://github.com/coco-research/coco/issues/665)) ([9382df2](https://github.com/coco-research/coco/commit/9382df2c9ce7c91c903ed4817cd3acb1cedb2f0e))
* **personas:** drop claims their source quotes do not carry ([#679](https://github.com/coco-research/coco/issues/679)) ([d4bfb3d](https://github.com/coco-research/coco/commit/d4bfb3d48a6342c2b5fd02abdef4d48ab2b9a997))
* **personas:** hold toby-mao until its authorship claim is sourced ([#682](https://github.com/coco-research/coco/issues/682)) ([656f968](https://github.com/coco-research/coco/commit/656f96845e1cbc9686a731af588ef81ed2df3c91))
* **personas:** print four names the way their sources print them ([#681](https://github.com/coco-research/coco/issues/681)) ([f47fca5](https://github.com/coco-research/coco/commit/f47fca52ffa03fec69b0bca8efe11c617636bdb0))
* **registry:** regenerate three team registries after the persona drops ([#680](https://github.com/coco-research/coco/issues/680)) ([78fa6c5](https://github.com/coco-research/coco/commit/78fa6c5c00d422ce18bd1040220e5b8f87d9ec26))

## [2.7.0](https://github.com/coco-research/coco/compare/v2.6.0...v2.7.0) (2026-12-08)


### Features

* **connect:** add checked dates and generated README Works-with table ([#661](https://github.com/coco-research/coco/issues/661)) ([f856f1c](https://github.com/coco-research/coco/commit/f856f1c08c4175cd17c362bd7c83bc59a9fdb0f2))

## [2.6.0](https://github.com/coco-research/coco/compare/v2.5.0...v2.6.0) (2026-12-06)


### Features

* **install:** add opt-in --agents-skills shared skill linker ([#494](https://github.com/coco-research/coco/issues/494)) ([6b24548](https://github.com/coco-research/coco/commit/6b24548df75cd98033bc759326a5f71db2052b4d))
* **personas:** add five climate and energy personas ([#638](https://github.com/coco-research/coco/issues/638)) ([65e4e13](https://github.com/coco-research/coco/commit/65e4e138d00368b5121acc3bf1b1b217a121f9c4))
* **personas:** add five healthcare and life sciences personas ([#633](https://github.com/coco-research/coco/issues/633)) ([0d0fad8](https://github.com/coco-research/coco/commit/0d0fad8e24553e0aff3b0306b28e65d8771047d5))
* **personas:** add four climate and energy personas ([#641](https://github.com/coco-research/coco/issues/641)) ([f5b5f5a](https://github.com/coco-research/coco/commit/f5b5f5aa64b9a21e0a1335628e0fe78a1a886d67))
* **personas:** add four legal and IP personas ([#646](https://github.com/coco-research/coco/issues/646)) ([f7feb25](https://github.com/coco-research/coco/commit/f7feb2544b059ba75c1cb278beb014226a1c041e))
* **personas:** add four personas across engineering, data and strategy ([#645](https://github.com/coco-research/coco/issues/645)) ([6c0e8fd](https://github.com/coco-research/coco/commit/6c0e8fd3648fc8f9a168ca0390f5b404f77a8105))
* **personas:** release four held legal and IP personas ([#644](https://github.com/coco-research/coco/issues/644)) ([4e739c0](https://github.com/coco-research/coco/commit/4e739c0e9a1b29af0b74011fc2a4708c6418f49a))
* **personas:** require the opt-out list and test it ([#622](https://github.com/coco-research/coco/issues/622)) ([2e64e44](https://github.com/coco-research/coco/commit/2e64e44a840b71e953eb14ecb6532018897eafc8))
* **scripts:** add persona evidence tools (fetch, evidence, quotes, urls) ([#631](https://github.com/coco-research/coco/issues/631)) ([9ed53f8](https://github.com/coco-research/coco/commit/9ed53f8f80367a4daf19088dc68bafce0a1f2f3e))
* **si:** add four Education & EdTech personas ([#635](https://github.com/coco-research/coco/issues/635)) ([d17a28e](https://github.com/coco-research/coco/commit/d17a28eaddf73b3d0f483585731de884f1259e41))
* **skills:** vendor Ponytail skills with MIT attribution and NOTICE ([#632](https://github.com/coco-research/coco/issues/632)) ([7fecf28](https://github.com/coco-research/coco/commit/7fecf288200be14b389a7e858341c526d843fff7))
* **skills:** vendor two spec-driven development skills with MIT attribution ([#619](https://github.com/coco-research/coco/issues/619)) ([57a3c13](https://github.com/coco-research/coco/commit/57a3c1316f80851a521702128531587da7d112c3))


### Bug Fixes

* **counts:** sync-counts.py writes skill totals and the skills badge from the count files ([#627](https://github.com/coco-research/coco/issues/627)) ([333bcde](https://github.com/coco-research/coco/commit/333bcde485f102ce5a33773dc9f4e26d2b3713f7))
* **personas:** label the example transcripts in ai personas ([#565](https://github.com/coco-research/coco/issues/565)) ([82e17ce](https://github.com/coco-research/coco/commit/82e17ce90e5b66ba5bc5d50b11a62d11b8f3186d))
* **personas:** label the example transcripts in engineering personas ([#564](https://github.com/coco-research/coco/issues/564)) ([de35431](https://github.com/coco-research/coco/commit/de35431b69db86a364b6f7e7bad0d2d39b4024ab))
* **personas:** label the example transcripts in product-design personas ([#563](https://github.com/coco-research/coco/issues/563)) ([40ec98f](https://github.com/coco-research/coco/commit/40ec98f2fa36a62875f86907650736c1fefeb1c6))
* **personas:** remove a template age band from one persona ([#642](https://github.com/coco-research/coco/issues/642)) ([1b0aa18](https://github.com/coco-research/coco/commit/1b0aa18cf82e0dc2ed5b354fe65878caa67e9cca))
* **personas:** remove leftover unsupported sentence from james-popham ([#636](https://github.com/coco-research/coco/issues/636)) ([e19f81e](https://github.com/coco-research/coco/commit/e19f81e1f5b589b1f0a7b437c8f78849e85ffa21))
* **personas:** remove spans that rested on removed death years ([#639](https://github.com/coco-research/coco/issues/639)) ([dfe919a](https://github.com/coco-research/coco/commit/dfe919ab2d65eec86983e6f01e26e93270832505))
* **personas:** remove template age bands from 79 personas ([#640](https://github.com/coco-research/coco/issues/640)) ([60e7873](https://github.com/coco-research/coco/commit/60e78736e73b9ddc8e088cf681ab07266197445c))
* **personas:** remove unsupported birth and death years from three personas ([#637](https://github.com/coco-research/coco/issues/637)) ([8f62f9f](https://github.com/coco-research/coco/commit/8f62f9f0f4d9f921f16257aa01161a327e6fb14c))
* **personas:** remove unsupported lines from six education personas ([#634](https://github.com/coco-research/coco/issues/634)) ([8e8b464](https://github.com/coco-research/coco/commit/8e8b4646421defa63eb86fa8f01cf8c2090c43b2))
* **personas:** replace named company references in 21 files ([#643](https://github.com/coco-research/coco/issues/643)) ([f3a4a3e](https://github.com/coco-research/coco/commit/f3a4a3ea7b0ab81e0e298ea04fdf27e547b28c69))
* **personas:** trim unsupported claims from the Tim Koller persona ([#647](https://github.com/coco-research/coco/issues/647)) ([0a2f523](https://github.com/coco-research/coco/commit/0a2f5230582fdbc47440549747f737cc55f253aa))
* **release:** rebuild the release PR on every push to main ([#657](https://github.com/coco-research/coco/issues/657)) ([1338967](https://github.com/coco-research/coco/commit/133896759cf3e5f3f82e255237eef6d8b51b9c28))
* **si:** held personas never route; check-registry-files enforces it for every team ([#628](https://github.com/coco-research/coco/issues/628)) ([#630](https://github.com/coco-research/coco/issues/630)) ([1ec6004](https://github.com/coco-research/coco/commit/1ec6004c9eeb825cbd0d35b0cb85e9d986b218f6))

## [2.5.0](https://github.com/coco-research/coco/compare/v2.4.0...v2.5.0) (2026-11-29)


### Features

* **site:** add shared navigation and product page stylesheets ([#584](https://github.com/coco-research/coco/issues/584)) ([8caf304](https://github.com/coco-research/coco/commit/8caf304a0a31118b20ffc719e3b0157eb7e988e5))


### Bug Fixes

* **claude-code:** do not link non-agent markdown files into ~/.claude/agents ([#545](https://github.com/coco-research/coco/issues/545)) ([39c72ac](https://github.com/coco-research/coco/commit/39c72aca9bfdd395dbe0d10068540bb9f3cf6a40)), closes [#530](https://github.com/coco-research/coco/issues/530)
* **site:** refresh /coco to 2.4.0 and add /voice page ([#581](https://github.com/coco-research/coco/issues/581)) ([88730aa](https://github.com/coco-research/coco/commit/88730aa7e34188d895ddac1f91e6a418ecf56467))
* **site:** unify lab stage chips and /lab/ stage key under STAGES table ([#610](https://github.com/coco-research/coco/issues/610)) ([dd5db46](https://github.com/coco-research/coco/commit/dd5db4685bb7b93d8344523ff0026dffc48186e9))

## [2.4.0](https://github.com/coco-research/coco/compare/v2.3.0...v2.4.0) (2026-11-26)


### Features

* **checker:** enforce persona source and held-status validation rules ([#560](https://github.com/coco-research/coco/issues/560)) ([aaf3b84](https://github.com/coco-research/coco/commit/aaf3b845bd0f7f21503759a4105a9014821fe53e))


### Bug Fixes

* **m0:** accept only a loopback M0_BASE_URL in the m0 MCP bridge; refresh the m0 skill docs ([#566](https://github.com/coco-research/coco/issues/566)) ([a5e8081](https://github.com/coco-research/coco/commit/a5e8081be608db458b3cb75a1a52d1b05094b75a))
* **personas:** update 5 verified legal-ip profiles and remove 2 retired entries ([#559](https://github.com/coco-research/coco/issues/559)) ([e891039](https://github.com/coco-research/coco/commit/e89103937d9b5cd96694f8704af1aa516e138b3d))

## [2.3.0](https://github.com/coco-research/coco/compare/v2.2.0...v2.3.0) (2026-11-26)


### Features

* **personas:** check-personas rules (i)-(k), --all and a hardened --links ([#536](https://github.com/coco-research/coco/issues/536)) ([cb50e47](https://github.com/coco-research/coco/commit/cb50e479ef6618ce174ec291acd975612b4fc35f))
* **personas:** held personas may have empty lists and skip the registry ([#553](https://github.com/coco-research/coco/issues/553)) ([251600a](https://github.com/coco-research/coco/commit/251600ab07c9d6a715beec2b8d0e377a8d8e9a39))


### Bug Fixes

* **evals:** treat a timed-out Ollama probe as not available ([#543](https://github.com/coco-research/coco/issues/543)) ([b915ee1](https://github.com/coco-research/coco/commit/b915ee1125800f3b141b6a13e199d7b2e82dac50))
* **healthcare:** rename the uzeyn-damania persona to zubin-damania ([#542](https://github.com/coco-research/coco/issues/542)) ([7b1f682](https://github.com/coco-research/coco/commit/7b1f6829b00ef1231ac2307fa74d530ce69dc21e)), closes [#466](https://github.com/coco-research/coco/issues/466)
* **registry:** ai, engineering, product-design generators match their registries, no registry change ([#534](https://github.com/coco-research/coco/issues/534)) ([921f459](https://github.com/coco-research/coco/commit/921f459d106976b485eb60789469e0bce56cf468))
* **registry:** own generators for climate-energy and education-edtech, no registry change ([#532](https://github.com/coco-research/coco/issues/532)) ([1f3b47f](https://github.com/coco-research/coco/commit/1f3b47fe225fe6b9468722fe2a479456579dba83))
* **registry:** own generators for healthcare-life-sciences and legal-ip, no registry change ([#533](https://github.com/coco-research/coco/issues/533)) ([859ca25](https://github.com/coco-research/coco/commit/859ca25ade9fa49f6eadb8af7cb7c2b0d89c6938))
* **registry:** regenerate ai, engineering, finance and data-analytics registries ([#558](https://github.com/coco-research/coco/issues/558)) ([f1097cc](https://github.com/coco-research/coco/commit/f1097ccfe9866a58c89238d0366d07c6f75595c5))
* **registry:** six team generators match their registries, no registry change ([#535](https://github.com/coco-research/coco/issues/535)) ([e63fbd8](https://github.com/coco-research/coco/commit/e63fbd815e02b3db53de700146db180b0b75e761))

## [2.2.0](https://github.com/coco-research/coco/compare/v2.1.0...v2.2.0) (2026-11-21)


### Features

* **agents:** vendor sre-engineer and llm-architect from VoltAgent (part 2 of 2) ([#523](https://github.com/coco-research/coco/issues/523)) ([de261a2](https://github.com/coco-research/coco/commit/de261a2c3121a8f6a74bbf30dc11f16c55fc9973))
* **skills:** add the context-degradation example script (part 2 of 4) ([#524](https://github.com/coco-research/coco/issues/524)) ([2dae95b](https://github.com/coco-research/coco/commit/2dae95b11453a8b697ab69489be8ed01ff40229f))
* **skills:** add the memory-systems example script (part 4 of 4) ([#527](https://github.com/coco-research/coco/issues/527)) ([ff2ef9a](https://github.com/coco-research/coco/commit/ff2ef9a8c67ca999aaac3d692c5e5fc3fae41d3b))
* **skills:** vendor the memory-systems skill (part 3 of 4) ([#526](https://github.com/coco-research/coco/issues/526)) ([bda4adf](https://github.com/coco-research/coco/commit/bda4adf943a4175e221d7008319b8b19109fe039))

## [2.1.0](https://github.com/coco-research/coco/compare/v2.0.0...v2.1.0) (2026-11-20)


### Features

* **agents:** vendor three VoltAgent specialist agents (part 1 of 2) ([#511](https://github.com/coco-research/coco/issues/511)) ([a56c7c9](https://github.com/coco-research/coco/commit/a56c7c9ef852330ed13e86ed0586acb97fea4f94))
* **commands:** /coco improve runs one scored skill improvement round ([#500](https://github.com/coco-research/coco/issues/500)) ([031f359](https://github.com/coco-research/coco/commit/031f3590391b0de50b46d5c0098b7a0e9af84155))
* **skills:** impeccable document, optimize and overdrive references (part 2 of 2 of [#499](https://github.com/coco-research/coco/issues/499)) ([#520](https://github.com/coco-research/coco/issues/520)) ([d424a38](https://github.com/coco-research/coco/commit/d424a38f39edbcc31f669d37f404282ea624e33d))
* **skills:** impeccable licence, notice and first references (part 1 of 2) ([#512](https://github.com/coco-research/coco/issues/512)) ([6ea7fb9](https://github.com/coco-research/coco/commit/6ea7fb91d470f36a4b1883a05ff08478e490a6ab))
* **skills:** vendor the context-degradation skill (part 1 of 4) ([#514](https://github.com/coco-research/coco/issues/514)) ([31e2bca](https://github.com/coco-research/coco/commit/31e2bca619fe65702262837b32ae6c1aa7c6d86a))


### Bug Fixes

* **formula:** point Homebrew at the v2.0.0 tarball ([#517](https://github.com/coco-research/coco/issues/517)) ([c95b31f](https://github.com/coco-research/coco/commit/c95b31f0843c702892eece1da8ff9bbfa7151e62))
* **install:** no python3 prints only the clean error line ([#515](https://github.com/coco-research/coco/issues/515)) ([b949ac7](https://github.com/coco-research/coco/commit/b949ac71f882697fe9deea401faa54f97e8bc8c0))

## [2.0.0](https://github.com/coco-research/coco/compare/v1.10.0...v2.0.0) (2026-11-20)


### Features

* **adapters:** wire Coco MCP server into Kiro and Cline with config merger ([#486](https://github.com/coco-research/coco/issues/486)) ([3f82752](https://github.com/coco-research/coco/commit/3f82752aea81e59b7d7c105eb70892e608e53f1b))
* **agents:** vendor Addy Osmani test-engineer and web-performance-auditor agents ([#501](https://github.com/coco-research/coco/issues/501)) ([6e58485](https://github.com/coco-research/coco/commit/6e58485f65e134c4bdc1489fc5dbd7ff37e17edf))
* **brand:** apply Coco Research pure-orb favicons, light/dark banners, and CLI TTY header ([#492](https://github.com/coco-research/coco/issues/492)) ([d2d6bf8](https://github.com/coco-research/coco/commit/d2d6bf80a8504fc89165c02ea615f5f9a0f29f96))
* **cli:** add coco connect harness MCP configurator across 19 tools ([#485](https://github.com/coco-research/coco/issues/485)) ([159ba63](https://github.com/coco-research/coco/commit/159ba639a590677ed24314030d703430e20c4acb))
* **counts:** sync every published count from one file, and gate it in CI ([#509](https://github.com/coco-research/coco/issues/509)) ([142b3cd](https://github.com/coco-research/coco/commit/142b3cd6e9a96400151604c82ff3546efed31e2d))
* **evals:** add unattended RSI turn runner across pilot skills ([#479](https://github.com/coco-research/coco/issues/479)) ([4f01247](https://github.com/coco-research/coco/commit/4f01247b1fd1dc86dcd9abb25069cbca563d7353))
* **evals:** OpenAI-compatible executor path for skill evals ([#460](https://github.com/coco-research/coco/issues/460)) ([cd89f01](https://github.com/coco-research/coco/commit/cd89f013b617f7eea982a9bbc60e992974fda2aa))
* **evals:** rule-check graders for brainstorming, api-design-principles, writing-skills ([#468](https://github.com/coco-research/coco/issues/468)) ([c7711bd](https://github.com/coco-research/coco/commit/c7711bd437831d516d44359c228ede2dc41e6f60))
* **evals:** rule-check graders for systematic-debugging, test-driven-development, verification-before-completion ([#467](https://github.com/coco-research/coco/issues/467)) ([f573f02](https://github.com/coco-research/coco/commit/f573f02997d6cd8e14069717b26bb09138ec2c22))
* **install:** --workflow links coco-gate and the workflow hooks, and prints the hook lines ([#403](https://github.com/coco-research/coco/issues/403)) ([95b3ddc](https://github.com/coco-research/coco/commit/95b3ddceb8ee8e96d9cf81f2e2ce3856ff89a600))
* **install:** --workflow-only, and --uninstall --workflow-only removes only those pieces ([#410](https://github.com/coco-research/coco/issues/410)) ([6887a18](https://github.com/coco-research/coco/commit/6887a181b164fadf97d19d6db33f408b34f9854f))
* **mcp:** add coco_persona, coco_board, and Superintelligence MCP prompts ([#477](https://github.com/coco-research/coco/issues/477)) ([4131607](https://github.com/coco-research/coco/commit/4131607d4f17574daaa89b9f9ab53f674f8e8d0b))
* **mcp:** add read-only stdio MCP server for skills, commands, and agents ([#476](https://github.com/coco-research/coco/issues/476)) ([262ad84](https://github.com/coco-research/coco/commit/262ad8495dac71b5d0570d3ec3deca7bedaacb95))
* **personas:** offline persona checker with planted-defect fixtures ([#465](https://github.com/coco-research/coco/issues/465)) ([f4ca699](https://github.com/coco-research/coco/commit/f4ca6991acf4a2cad1d933a44820a3c6fc836cdd))
* **skills:** update humanizer to v3.1.0 ([#475](https://github.com/coco-research/coco/issues/475)) ([c37022c](https://github.com/coco-research/coco/commit/c37022ce2988d60251b149094a456edebcf0ba01))
* **vendor:** detect upstream drift for vendored items (report only) ([#462](https://github.com/coco-research/coco/issues/462)) ([f665ab1](https://github.com/coco-research/coco/commit/f665ab16865783632ce8039d35968fb596479cc2))
* **vendor:** lock vendored items to their licence files and upstream refs ([#461](https://github.com/coco-research/coco/issues/461)) ([add0110](https://github.com/coco-research/coco/commit/add0110e5ab9afde47da6d5824a83096ea0ae108))
* **workflow:** Claude Code hooks that hold code edits until the plan is signed ([#396](https://github.com/coco-research/coco/issues/396)) ([4f4d8e8](https://github.com/coco-research/coco/commit/4f4d8e83cfaa8b748bc904138bd858342c89809b))
* **workflow:** coco-gate githook install|remove, the git warning per repo, chain or skip, never overwrite ([#404](https://github.com/coco-research/coco/issues/404)) ([e389259](https://github.com/coco-research/coco/commit/e38925921b0cd97829410926c8db0b87d77797da))
* **workflow:** warn-only pre-commit hook and the show check ([#397](https://github.com/coco-research/coco/issues/397)) ([4305232](https://github.com/coco-research/coco/commit/43052320c191cf8ca071df3a46751f5faf868a99))


### Bug Fixes

* **aider:** AGENTS.md carries the skills, commands, rules and SI front doors ([#258](https://github.com/coco-research/coco/issues/258)) ([#429](https://github.com/coco-research/coco/issues/429)) ([900e31e](https://github.com/coco-research/coco/commit/900e31e3db706023b25de2589b7971870c172e19))
* **cli:** coco uninstall cleans every adapter home and never deletes unmarked files ([#224](https://github.com/coco-research/coco/issues/224)) ([#425](https://github.com/coco-research/coco/issues/425)) ([1b965e1](https://github.com/coco-research/coco/commit/1b965e171b84d39ee59ef4ce1e3affefad3d399c))
* **cli:** resolve newest semver release tag on coco update ([#493](https://github.com/coco-research/coco/issues/493)) ([63ef335](https://github.com/coco-research/coco/commit/63ef335135d8e9c7fcc52140463729fb2dbca37e))
* **codex:** AGENTS.md cites only files the install has, and keeps the /team router ([#261](https://github.com/coco-research/coco/issues/261), [#262](https://github.com/coco-research/coco/issues/262)) ([#421](https://github.com/coco-research/coco/issues/421)) ([9257e6f](https://github.com/coco-research/coco/commit/9257e6fbb2e391d49a4a55f340a47b3655591dd2))
* **codex:** AGENTS.md no longer lists PROMPT-DEFENSE as an agent ([#430](https://github.com/coco-research/coco/issues/430)) ([e4ad965](https://github.com/coco-research/coco/commit/e4ad965a63e407e25cc1ed1b856fde81c463f1c3))
* **codex:** re-installs make no AGENTS.md backup when nothing changed ([#250](https://github.com/coco-research/coco/issues/250)) ([#417](https://github.com/coco-research/coco/issues/417)) ([666062e](https://github.com/coco-research/coco/commit/666062ef4a75afa490bd768d0052043c19cbe753))
* **cursor, windsurf:** install the 13 SI team front doors ([#207](https://github.com/coco-research/coco/issues/207)) ([#423](https://github.com/coco-research/coco/issues/423)) ([a666e06](https://github.com/coco-research/coco/commit/a666e066bc4af8356f2ad30f2ac55b9f489de5c0))
* **cursor:** uninstall removes the generated SI-* commands and keeps user files ([#208](https://github.com/coco-research/coco/issues/208)) ([#418](https://github.com/coco-research/coco/issues/418)) ([883d1b0](https://github.com/coco-research/coco/commit/883d1b01f4dd06a6fbab468e2b3420d19ede3fe1))
* **docs:** name the Apache 2.0 repo licence in the SI notice; README version 1.10.0 ([#508](https://github.com/coco-research/coco/issues/508)) ([0860a88](https://github.com/coco-research/coco/commit/0860a889ae6d9ef87c3b216f6117b52d49712dc7))
* **evals:** record ledger rejection reason when held-out floor is missed ([#488](https://github.com/coco-research/coco/issues/488)) ([dbf94fd](https://github.com/coco-research/coco/commit/dbf94fdc4bb418a2b03fcb5834e86e35145e3098))
* **grok:** /team commands find the team-gate and arch-index scripts on a grok install ([#266](https://github.com/coco-research/coco/issues/266)) ([#427](https://github.com/coco-research/coco/issues/427)) ([a9d6167](https://github.com/coco-research/coco/commit/a9d616721638d6d855708508d97b7fad4aadb6a7))
* **pi-desktop:** --uninstall removes the generated SI prompts ([#226](https://github.com/coco-research/coco/issues/226)) ([#428](https://github.com/coco-research/coco/issues/428)) ([0f58da5](https://github.com/coco-research/coco/commit/0f58da55b33ec32f0f635ee8805107cc03ca1343))
* **release:** 1.11.0 notes start from the 1.10.0 release ([#446](https://github.com/coco-research/coco/issues/446)) ([73acff5](https://github.com/coco-research/coco/commit/73acff55c3b82760957f8e46bfb3918a6ab346ad))
* **router:** use Ollama when LM Studio isn't running, and never fall back to keyword silently ([#420](https://github.com/coco-research/coco/issues/420)) ([a1630ef](https://github.com/coco-research/coco/commit/a1630ef542eea4b42505370c5eb2aa6bc67e1adc))
* **si:** generated SI commands pass arguments as $ARGUMENTS where the host expands it ([#211](https://github.com/coco-research/coco/issues/211)) ([#424](https://github.com/coco-research/coco/issues/424)) ([e1cbd5b](https://github.com/coco-research/coco/commit/e1cbd5b55ad0cf9839111877263570e1bffd427f))
* **site:** Coco casing on cocoresearch.org and the new coco hero subhead ([#412](https://github.com/coco-research/coco/issues/412)) ([fb69a7a](https://github.com/coco-research/coco/commit/fb69a7a797f58d88348af4d3d7438ebd86ba88b8))
* **site:** correct stale install, licence and product lines on /coco/ and the homepage ([#436](https://github.com/coco-research/coco/issues/436)) ([0dac25d](https://github.com/coco-research/coco/commit/0dac25d8344a151be0c482a6e9e47c0cbe658cd0))
* **site:** og-image says Coco without a persona count, and the stale 389 board image is gone ([#413](https://github.com/coco-research/coco/issues/413)) ([4dc28ab](https://github.com/coco-research/coco/commit/4dc28abe7c25d98cf6a20686a913933b2e3a5c70))
* **site:** the counts line sits after the install figure, not inside it ([#415](https://github.com/coco-research/coco/issues/415)) ([0da6701](https://github.com/coco-research/coco/commit/0da6701c9aa84deb211f9b025cf0ba0c309bbd25))
* **vendor:** re-pin humanizer licence after SI v2.0 ([#483](https://github.com/coco-research/coco/issues/483)) ([42b0873](https://github.com/coco-research/coco/commit/42b0873dda86a3026a80e429e52f8993c76a20d2))


### Miscellaneous Chores

* pin the next Coco SI release to 2.0.0 ([#510](https://github.com/coco-research/coco/issues/510)) ([73ef28d](https://github.com/coco-research/coco/commit/73ef28d580a4a2287193929b0a9e8e9d7a104af7))

### 2.0 highlights

#### Added

- **install:** `npx cocosuperintelligence` shows a pack picker in a terminal (defaults ticked, one `[Y/n]`); `--packs`, `--all` and `--yes` skip it, a non-interactive shell takes the defaults, and `--uninstall --packs` prints its removal list before removing (per-pack uninstall covers `claude-code` only in v2.0). A default install delivers the same files as an install without the picker (191 skills, 388 commands, 36 agents on Claude Code).
- **router:** a 120-prompt development split for the description-routing eval (12 of 13 departments), plus development and held-out run records under `evals/routing/runs/`.
- **tests:** `tests/check-readme-prompts.py` checks that every README example prompt routes to the team its command names, under keyword and embedder routing.
- **gsd:** the pinned upstream toolkit ships with the repo and the Claude Code installer links it without replacing an existing user installation.

#### Changed

- **router:** team and cell descriptions in 12 registries were rewritten on the development split only. On the held-out descriptions split (104 labelled prompts, `nomic-embed-text`), top-1 went from 0.596 to 0.712 (62 to 74), top-4 from 0.663 to 0.798, and keyword from 0.490 to 0.510 (paired: 14 fixed, 2 broken; one-sided bootstrap `p = 0.0008`, 10,000 resamples, seed 0; sign test `p = 0.0021`); the 0.75 target is not met yet. On the development split, `nomic-embed-text` top-1 went from 0.642 to 0.917 and keyword from 0.142 to 0.750.
- **docs:** the README's AI example prompt now routes to the AI team under both routing modes; the missing `brew install` tap line is gone from the formula notes.

## [1.10.0](https://github.com/coco-research/coco/compare/v1.9.1...v1.10.0) (2026-10-26)


### Features

* **install:** --uninstall removes only what the install recorded and restores originals ([#388](https://github.com/coco-research/coco/issues/388)) ([f99ef89](https://github.com/coco-research/coco/commit/f99ef89b6065408e7c7dc09b100b75e8c561ab80))
* **install:** JSON plan and manifest of every path the Claude Code installer writes ([#387](https://github.com/coco-research/coco/issues/387)) ([b7599fe](https://github.com/coco-research/coco/commit/b7599fe9bfc63f4c7c7269a5a3f6234bbeffcb30))
* **workflow:** coco-workflow required check for signed PRD, architecture and plan ([#394](https://github.com/coco-research/coco/issues/394)) ([bb40b58](https://github.com/coco-research/coco/commit/bb40b581e137c6b0f7cf9d9a210e622741406bca))


### Bug Fixes

* **install:** keep earlier rows in the manifest after a narrower re-install, so --uninstall stays complete ([#402](https://github.com/coco-research/coco/issues/402)) ([c52f91a](https://github.com/coco-research/coco/commit/c52f91a2d692683cce5ad7b9e4079c4b89f47575))

## [1.9.1](https://github.com/coco-research/coco/compare/v1.9.0...v1.9.1) (2026-10-23)


### Bug Fixes

* **captions:** validate bundled font licence contents ([#381](https://github.com/coco-research/coco/issues/381)) ([6d8e06e](https://github.com/coco-research/coco/commit/6d8e06e77b69d3bccd60c453b08ee42446ad508a))
* **evals:** bound base-check git reads and handle failures ([#380](https://github.com/coco-research/coco/issues/380)) ([f6a9040](https://github.com/coco-research/coco/commit/f6a90400540ab49ddf3a64fd61fe22b011caea20))
* **evals:** reject empty skill improvement scores ([#382](https://github.com/coco-research/coco/issues/382)) ([6f6308b](https://github.com/coco-research/coco/commit/6f6308bdd864f8329b49416d98f928f9b42ed2f9))
* **site:** release figures to 1.9.0; gate checks data-count spans on product pages ([#372](https://github.com/coco-research/coco/issues/372)) ([13d0129](https://github.com/coco-research/coco/commit/13d0129ecc3e238a0a6eefed01d219e24e47369d))

## [1.9.0](https://github.com/coco-research/coco/compare/v1.8.0...v1.9.0) (2026-10-21)


### Features

* **evals:** code-verification pilot skill with grader ([#367](https://github.com/coco-research/coco/issues/367)) ([49636ee](https://github.com/coco-research/coco/commit/49636ee6840747197787b33a8af2a01948d43a6c))
* **evals:** core of the skill improvement round (proposal checks, compose, dev and held-out gates) ([#360](https://github.com/coco-research/coco/issues/360)) ([1984a3d](https://github.com/coco-research/coco/commit/1984a3d30f403e459185a813fe6a410f744c634f))
* **evals:** generate-tests and humanizer pilot skills with graders ([#365](https://github.com/coco-research/coco/issues/365)) ([f0e2644](https://github.com/coco-research/coco/commit/f0e2644a1f84279d16479835dca0e946fd3fe7fe))
* **evals:** improvement-round helpers (dev-only proposer workspace, round ledger, gates) ([#376](https://github.com/coco-research/coco/issues/376)) ([d6312e4](https://github.com/coco-research/coco/commit/d6312e435d0c32d5dd88cb606a8eed73dd45225a))
* **evals:** prd-generator, c4-architecture and writing-plans pilot skills with graders ([#359](https://github.com/coco-research/coco/issues/359)) ([fdc4cc4](https://github.com/coco-research/coco/commit/fdc4cc45503aec4dd7e97d77e6a2c1b631095820))
* **evals:** run one skill improvement round (run_round + CLI) ([#379](https://github.com/coco-research/coco/issues/379)) ([cc8a3f2](https://github.com/coco-research/coco/commit/cc8a3f24a15fcede9c7b0fd97d6c192d30eed3c8))
* **skills:** c4-architecture edit kept by the improvement loop (held-out 0.132 to 0.879) ([#373](https://github.com/coco-research/coco/issues/373)) ([0726926](https://github.com/coco-research/coco/commit/07269261f64d03ac1363ee2adf14b7665dab62d5))
* **skills:** officecli skill and /officecli command for Office files ([#369](https://github.com/coco-research/coco/issues/369)) ([2c17c15](https://github.com/coco-research/coco/commit/2c17c155e6e1363ab922c0f14429a4889c5e4922))


### Bug Fixes

* **evals:** a slow skill executor exits with one line instead of a traceback; timeout configurable ([#358](https://github.com/coco-research/coco/issues/358)) ([460e284](https://github.com/coco-research/coco/commit/460e28471ad2552560b0a751b51051eae28019e0))
* **evals:** held-out gate split across life-time peeks; real-bootstrap tests; public paired helper ([#364](https://github.com/coco-research/coco/issues/364)) ([4656083](https://github.com/coco-research/coco/commit/46560839de52e1db11c2e2cd5d83c1934e18e242))
* **evals:** prd-generator grader penalises restating the brief ([#368](https://github.com/coco-research/coco/issues/368)) ([112c74b](https://github.com/coco-research/coco/commit/112c74bf1f3d07a15b0f59a2fd3facd8d8f1dbbb))
* **evals:** skill executor exits cleanly on a dropped connection and caps reply length ([#363](https://github.com/coco-research/coco/issues/363)) ([85559c8](https://github.com/coco-research/coco/commit/85559c8ef84e64f74641b433d616d1f113ba7358))
* **router:** one shared local opener, '--' ends options, summary truncation flag, errors on stderr ([#370](https://github.com/coco-research/coco/issues/370)) ([715e8ec](https://github.com/coco-research/coco/commit/715e8ec4f4552c4676034d7c8c2e3ddbadc599b6))

## [Unreleased]

### Changed

- Relicensed from MIT to Apache-2.0 from 2026-11-05. Earlier releases remain under MIT.

### Added

- `officecli` skill and `/officecli` command, adapted from OfficeCLI (Apache-2.0) with the install section replaced by a Homebrew check and the update check disabled.

## [1.8.0](https://github.com/coco-research/coco/compare/v1.7.3...v1.8.0) (2026-10-17)


### Features

* **evals:** skill eval harness with dev and held-out splits ([#351](https://github.com/coco-research/coco/issues/351)) ([31c57de](https://github.com/coco-research/coco/commit/31c57debb95ee90e07ef3141c9134c03f378cfad))
* **router:** record decision outcomes (rerouted, kept, overridden, bad) in the local log ([#353](https://github.com/coco-research/coco/issues/353)) ([3433ba4](https://github.com/coco-research/coco/commit/3433ba42f449a66eee56418555c8cf9763851a98))

## [1.7.3](https://github.com/coco-research/coco/compare/v1.7.2...v1.7.3) (2026-10-17)


### Bug Fixes

* **cli:** uninstall matches link targets as paths, not globs, and resolves relative links ([#354](https://github.com/coco-research/coco/issues/354)) ([ee36e66](https://github.com/coco-research/coco/commit/ee36e6649630b8175a89278bcde996f618339591))

## [1.7.2](https://github.com/coco-research/coco/compare/v1.7.1...v1.7.2) (2026-10-17)


### Bug Fixes

* **cli:** uninstall handles a symlinked clone dir and a symlinked ~/.claude ([#350](https://github.com/coco-research/coco/issues/350)) ([6479205](https://github.com/coco-research/coco/commit/6479205f058447620c4f328b27093856a9369e44))

## [1.7.1](https://github.com/coco-research/coco/compare/v1.7.0...v1.7.1) (2026-10-16)


### Bug Fixes

* **assets:** re-render the social card from its source ([#348](https://github.com/coco-research/coco/issues/348)) ([21286b7](https://github.com/coco-research/coco/commit/21286b7d52614aa9b8a03b34c7376e93d3962d5b))
* **cli:** uninstall, install and update only act on a real coco-research/coco clone ([#342](https://github.com/coco-research/coco/issues/342)) ([1ac6cbb](https://github.com/coco-research/coco/commit/1ac6cbb59cbe766758b9036b79ce89234a36969f))
* **evals:** validate q in bh_fdr ([8e14567](https://github.com/coco-research/coco/commit/8e145676dbfec0d312b59947c5fbc00c4e1f69de))
* **grok:** uninstall removes generated commands, MCP block and hooks ([#267](https://github.com/coco-research/coco/issues/267)) ([eaa1110](https://github.com/coco-research/coco/commit/eaa111066f86ea8b75bafedb8811bf188936d4d9))
* **packs:** content gate stores no internal names; reads them at scan time ([#317](https://github.com/coco-research/coco/issues/317)) ([215df3c](https://github.com/coco-research/coco/commit/215df3c6573c2842d0163065fd0344b369404d65))

## [1.7.0](https://github.com/coco-research/coco/compare/v1.6.1...v1.7.0) (2026-10-13)


### Features

* **evals:** paired bootstrap and FDR for candidate-vs-baseline decisions (RSI PR 3) ([d0b2929](https://github.com/coco-research/coco/commit/d0b29297a44e1a13080215ee7b2ed54687bd75de))
* **evals:** paired bootstrap and FDR for RSI decisions ([#311](https://github.com/coco-research/coco/issues/311)) ([d0b2929](https://github.com/coco-research/coco/commit/d0b29297a44e1a13080215ee7b2ed54687bd75de))

## [1.6.1](https://github.com/coco-research/coco/compare/v1.6.0...v1.6.1) (2026-10-10)


### Bug Fixes

* **personas:** remove a minor's death and litigation details from noam-shazeer (lab-0054) ([41e7810](https://github.com/coco-research/coco/commit/41e7810cd93b497c8c9cf935498ea88571b1616c))
* **personas:** remove a minor's death and litigation details from noam-shazeer (lab-0054) ([#338](https://github.com/coco-research/coco/issues/338)) ([41e7810](https://github.com/coco-research/coco/commit/41e7810cd93b497c8c9cf935498ea88571b1616c))

## [1.6.0](https://github.com/coco-research/coco/compare/v1.5.1...v1.6.0) (2026-10-08)


### Features

* **skills:** maker-mdap study notes (CC BY 4.0) ([#329](https://github.com/coco-research/coco/issues/329)) ([8f6abd1](https://github.com/coco-research/coco/commit/8f6abd12417b3a172423f16cb1907d8a94368067))


### Bug Fixes

* **cli:** --help lists all 16 adapters, gated in CI ([#234](https://github.com/coco-research/coco/issues/234)) ([#310](https://github.com/coco-research/coco/issues/310)) ([20fb133](https://github.com/coco-research/coco/commit/20fb133eb7e22b9c52c664c8ac2493c9737635a5))
* **cli:** --help lists all 16 adapters, gated in CI ([#234](https://github.com/coco-research/coco/issues/234)). ([20fb133](https://github.com/coco-research/coco/commit/20fb133eb7e22b9c52c664c8ac2493c9737635a5))
* **install:** --help no longer prints the shebang ([#247](https://github.com/coco-research/coco/issues/247)) ([#313](https://github.com/coco-research/coco/issues/313)) ([2ddb559](https://github.com/coco-research/coco/commit/2ddb55987cf9471634673bf1c5382e63204340f2))
* **install:** --help no longer prints the shebang ([#247](https://github.com/coco-research/coco/issues/247)). ([2ddb559](https://github.com/coco-research/coco/commit/2ddb55987cf9471634673bf1c5382e63204340f2))

## [Unreleased]

- uninstall, install and update refuse a directory that is not a coco-research/coco clone.

## [1.5.1]

### Fixed

- **Aider adapter maintains checksum-guarded backups for `AGENTS.md` and `.aider.conf.yml`.** (#272)
- **Aider adapter writes real option keys to `.aider.conf.yml`.** (#271)
- **Installed the 13 Super Intelligence team front doors, and defaulting every adapter to its bundles.** (#183)
- **`/team` tools now use the placeholder the tooling actually expands.** (#189)

- **The README now says what an install delivers, and CI proves it.** The headline stays at 227 skills, the repository total, with a footnote giving the measured default install: 189 skills, 386 commands and 34 agents on Claude Code. The other 38 skills are the opt-in `reverse-skill` security pack (33) and five Cursor-only skills. `scripts/build-delivery-index.py` now writes `docs/delivered-counts.json` from a real install into a throwaway HOME, every "installed by default" figure in the README and on `coco/index.html` is gated against it, and CI fails if a fresh measurement differs from the committed file. Before this, every count gate compared against a walk of the repository, so nothing noticed that the README's "the totals above are what a plain `bash install.sh` delivers" was false.
- **Agents are 34, not 35.** `agents/PROMPT-DEFENSE.md` is the preamble every agent includes, not a subagent, and is no longer counted by `build-index.py`, the delivery index or the claude-code install receipt. The receipt also stops counting `skills/team-gate`, which has no `SKILL.md`.
- **Bundles are described as installed by default everywhere.** `package.json`, `.claude-plugin.json`, the README System Bundles section, `coco/index.html`, `docs/prd.md`, `docs/INDEX.md`, `docs/architecture.md` and the pi-desktop README still said "opt-in". The README also listed `/team` as a bundle (it is core), left HyperFrames, M0 and Cognee out of the bundle section, and its "full catalog" listed 66 of 75 core skills. The unverifiable "947 total assets" figure is gone; the persona row now says 98 cells, not 70.
- **The CLAUDE.md rules block can no longer damage the file.** A start marker without an end marker made the claude-code and hermes adapters delete everything after it; each install added a blank line; a symlinked `CLAUDE.md` was replaced by a copy; CRLF markers produced a second block. Both adapters now call `scripts/write-rules-block.sh`, which leaves an unterminated block untouched with a warning, is byte-identical on re-run, writes through symlinks, and keeps a `.coco-bak`. Gated by `tests/check-claude-md-block.sh`.
- **`--core-only` works for every adapter.** The root installer forwards it to any adapter whose manifest names bundles, and aider, amazon-q, cline, roo-code, zed and github-copilot-cli exited with "Unknown flag". `tests/smoke.sh` now runs `--core-only --dry-run` for all 16.
- **The windsurf and vscode-continue manifests list the six bundles they install**, which removes a false "-27" row from `adapters/INDEX.md`; that report also measures command shortfalls against the published 386 rather than grok's 389, so adapters delivering all 386 are no longer listed as short.
- **Removed a stale changelog claim** that `cocosuperintelligence` is unpublished; it is on npm at 1.5.0.

### Security

- **Add a content gate for bundle pack files.** (#282)

- **`generate_prd.sh` no longer `eval`s user input.** Interactive answers were assigned with `eval "$var_name='$input'"`, so a value containing a quote could run as shell. Assignment is now `printf -v` into an allow-listed variable name.
- **`stop-server.sh` no longer treats `/tmp/../…` as under `/tmp`.** The old `[[ $path == /tmp/* ]]` glob matched a traversal prefix and then `rm -rf` the directory. The path is canonicalized with `pwd -P` and compared against the real `/tmp` root; only a session directory under that root is deleted. PIDs must be numeric before `kill`.
- **Uninstall no longer glob-matches any path containing the clone name.** `find -lname '*${dir}*'` deleted links into `coco-research` / `coco-connect` when the clone was `coco`. The CLI and the docs now match the resolved clone path plus a trailing slash.
- **Skills no longer instruct `curl | sh` or `npx skills add -y`.** `browser-automation` and `ai-marketing-videos` fetch the inference.sh installer to a file for review; `find-skills` installs without `-y` and still requires an explicit yes that names the package.
- **CLI clone is pinned to the release tag, not floating `main`.** `bin/coco.js` and `bin/coco-bootstrap.sh` clone `v1.5.0` (kept in sync with `package.json`). Existing branch checkouts still `git pull --ff-only` so a tagged pin cannot downgrade a `main` tree.

### Added

- **Every installable bundle now ships a pack.json with a schema gate.** (#281)
- **Hyperframes media-use telemetry is now opt-in.** (#280)
- **Cinematic homepage.** (#279)
- **The loop's skill tree is now documented, with updated PRD counts.** (#200)
- **Completed the Repo Standard document set.** (#199)
- **Vendor the upstream MIT LICENSE verbatim for GSD.** (#283)

- **Local Superintelligence dogfood GIF.** A real `meta_select.py` Stage-A run on this Mac, linked from the README next to Install. Embedding was down (`Connection refused`), so the clip is labeled **degraded: keyword fallback** (`method: keyword`, `degraded: true`).

- **A Grok Build / Grok CLI adapter.** Wires Coco into `~/.grok/{skills,commands,agents,rules,hooks}` the same way the Claude Code adapter wires `~/.claude/`. Commands are flattened to `<ns>:<name>.md` because Grok, like Cursor, discovers user commands as flat `*.md` files and does not recurse. Rules are symlinked from Cursor `.mdc` sources as `*.md`, which is what Grok scans. `--systems` is supported, including Super Intelligence: per-team `SKILL.md` folders land as `si-<team>` skills and the 242 `/SI-*` commands are generated into `~/.grok/commands`. When `~/.coco/bin/coco-platform-mcp` is present, the adapter registers it in `~/.grok/config.toml` so native Grok config wins over Cursor's `~/.cursor/mcp.json` (which uses a relative `./backend` path and fails from a Grok session). When `~/.coco/bin/coco-m0-hook` is present, it writes `~/.grok/hooks/coco-m0.json`. The root installer auto-detects `~/.grok` after VS Code, and the smoke suite and CI dry-run loop cover the new adapter.

- **A real VS Code adapter, replacing the `vscode-continue` stub.** The stub assumed VS Code had no skills system of its own and deferred everything to the Continue extension, which is no longer true: VS Code reads agent skills, agent files and instruction files from `~/.copilot/{skills,agents,instructions}` by default (`chat.agentSkillsLocations`, `chat.agentFilesLocations`, `chat.instructionsFilesLocations`), and the Copilot CLI agent runtime reads the same folders, so one install now serves the editor and the terminal. Skills, agents and commands are symlinked and therefore never go stale. Commands become prompt files named `<ns>-<name>.prompt.md` rather than Claude's `<ns>:<name>.md`, because VS Code derives the slash-command name from the filename and a colon is not a portable filename — `/eng:anti-pattern` is `/eng-anti-pattern` here. Prompt files are the one artifact with no user-level default outside the VS Code profile, so they are installed into `<User>/prompts` and every `<User>/profiles/*/prompts` of every VS Code-family install found, which keeps commands from vanishing when a user switches profile or edition. Rules are the only generated output: VS Code requires the `.instructions.md` extension and an `applyTo` glob where the source is Cursor's `.mdc` with `globs` / `alwaysApply`, so they are compiled on every run. `--systems` is supported, including Super Intelligence, whose SI-* commands are generated into `~/.copilot/coco-generated/si-commands` before being linked. Two adapter-specific flags exist: `--source`, for linking a checkout other than the one the script lives in (running from a git worktree that may later be removed would otherwise leave every symlink dangling), and `--user-dir`, for a VS Code installation the detector cannot find. The root installer now auto-detects VS Code, after Claude Code and Cursor.

### Changed

- **The npm package is now `cocosuperintelligence`, published unscoped.** It was previously named `@coco-research/coco-cli` and had never been published, so no installed version of the old name exists anywhere and nothing downstream breaks. The new name matches the product as the README presents it, and shortens the install to `npx cocosuperintelligence`. Renamed across `package.json`, `bin/coco.js`, `README.md`, `install.sh`, `skills/coco-cli/SKILL.md`, `skills/cli-anything/SKILL.md`, `docs/distribution/npm-github-packages.md` and the publish workflow. `publishConfig.access` was dropped because it only applies to scoped packages; unscoped packages are public by default. Dated entries below that mention the old name are left as written, because they record what was true at the time.

### Fixed

- **`/team ship` no longer reconciles the architecture index mid-pipeline.** Stage 1 previously ran `/team arch build` or `/team arch drift` whenever the index was absent or behind HEAD, which meant every ship following a few commits silently paid for a full index reconciliation, with agents, before any product work began. Stage 1 now only records the pin alongside HEAD and continues, which costs nothing. Refreshing the index is a separate explicit act, and a stale baseline degrades the conformance gate to `UNVERIFIED`, which is the honest outcome.
- **Replaced an unimplementable escape hatch with a real flag.** The architecture gate previously said it could be skipped "on a repository where an index is not wanted", without defining how a pipeline was supposed to know that. `--no-arch` is now a documented flag with its own handling section, reported as `DISABLED (--no-arch)` and distinct from both a pass and `NOT APPLICABLE`. The router explicitly forbids inferring the intent from context, because a condition an agent has to guess at is not a condition.
- **Corrected how the conformance gate reads the pin after a build.** Stage 6 commits, so by the time the gate runs the pin is expected to be behind HEAD; that is precisely what makes `git diff <pin>..HEAD` the set of changes the ship made and any drift attributable to it. Currency is therefore judged once at Stage 1 rather than re-derived at gate time, and `team:architecture.md` documents this baseline convention so the two files cannot contradict each other.
- **The Cursor adapter installed no commands at all.** Its manifest covered only skills and rules, so `~/.cursor/commands/` was never touched and six symlinks left over from an earlier repository location dangled indefinitely. The adapter now installs commands, flattened to `<namespace>:<command>.md` because Cursor discovers user commands with the pattern `~/.cursor/commands/*.md` and does not recurse into subdirectories — a directory symlink resolves correctly while sitting one level too deep to be found. It also prunes command links that point outside the repository or at a directory.
- **Both installers now report skipped targets loudly.** `link_dir` leaves a real file in place rather than overwriting possible user work, which is correct, but it announced this with a quiet `Skip` line and no summary. The consequence observed in practice was an installed command set that went two months out of date while every re-install appeared to succeed. Skips are now prefixed `STALE:`, counted, and summarised with instructions at the end of the run.

- **Removed five phantom artifacts from the `/team ship` handoff table.** The table named `RESEARCH-BRIEF.md`, `ARCHITECTURE-DECISION.md`, `REVIEW-FINDINGS.md`, and `VERIFICATION-REPORT.md`, and no stage was ever instructed to write any of them. `ARCHITECTURE-DECISION.md` was the most consequential, because the single user-facing approval gate promised to present an architecture decision drawn from a file that had no producer anywhere in the repository. Every artifact in the table is now written to `.team-ship/` by the stage that owns it, and each stage body names the artifact it writes. The table also referred to a Verify stage that does not exist in the pipeline; verification is what Stages 7 through 13 are, and `EVIDENCE.md` is its artifact. Stage 14 now writes a real `SHIP-REPORT.md` on both the green and the blocked path.
- **Fixed a dangling tool pointer in the team toolkit registry.** The PRD Generation entry named `/pmstudio-prd`, which no skill declares; the skill identifies itself as `prd-generator`. An agent handed an unresolvable tool name silently falls back to the entry's `Alternative` line, which defeats the purpose of routing through the registry at all. The nine other `pmstudio-*` pointers in the registry were audited and do resolve, because those skills declare `pmstudio-*` names even though their directory names differ.
- **Stopped routing architecture documents to an infrastructure specialist.** The `/team document` type-detection branch for "architecture" and "design doc" sent the work to `senior-cloud-architect` or `senior-backend-eng` and reviewed the result only through `doc-quality`, `grammar-editor`, and `standards-reviewer` — a roster that checks structure, tone, and template conformance, and cannot assess whether the architecture described is sound. The branch now pairs `technical-writer` with the engineering role that owns the system, adds `domain-accuracy` to the review roster, and points at `/util:create-architecture-documentation` for formal published documents.
- **Corrected the asset counts in `.claude-plugin.json`,** which advertised 59 skills, 34 commands and 10 agents against a measured 179 skills, 37 in-repo commands and 34 agents, and understated the installable system bundles as three rather than 5.

### Added

- **A declare-then-verify architecture stage in `/team ship`.** Stage 3 now writes `.team-ship/ARCH-PLAN.json`, declaring the components this ship intends to build, the paths each will occupy, and the paths it must not touch. The declaration is shape-checked immediately and shown at the approval gate, so the intended architecture is something you can disagree with before any code is written. After Stage 6, a new built-as-declared gate checks that every declared path now exists and that nothing landed out of scope. A component declared and then silently dropped is a BLOCK, which no test gate can detect, because tests fail when behaviour breaks rather than when work is quietly abandoned. Implemented by `skills/arch-index/scripts/verify_arch_plan.py` with contract and rationale in `skills/arch-index/references/arch-plan.md`. Earlier analysis rejected forward architecture specifications on the grounds that path checking must be disabled for a system that does not exist yet; that holds only if the check runs at declaration time. Deferring it to after the build moves the check rather than weakening it, which is what makes the declaration enforceable.
- **`arch-index` skill and the `/team arch` action.** Together they produce and maintain `.arch/index.json`, a committed, commit-pinned map from each architectural component of the repository to the real directories and files that implement it. `scripts/validate_index.py` enforces twelve checks with a process exit code, the most important being that every claimed path resolves on disk. `scripts/arch_drift.py` performs a deterministic structural drift scan with no model calls at all, applying a deletion-first rule that removes a component when none of its primary paths survive. `scripts/repo_tree.py` emits a filtered tree whose depth is chosen by measuring the file count against a budget rather than by a fixed cap. The design is adapted from devildev by lak7 (Apache-2.0); the significant addition is that upstream stated its path-matching rule in prose, with a validation checklist of unchecked boxes, and never verified a single path in roughly thirteen hundred lines of code.
- **`team:architecture.md`, the Architecture Conformance Protocol.** Modelled on the Test Evidence Protocol, with the guiding principle "Paths or it does not exist." It carries an explicit list of the rules it does *not* mechanically enforce — currency, semantic drift, decomposition quality, and the exploration read budget — because a gate that overstates its reach is worse than one that does not exist.
- **Failure mode (e), architecture abandoned, in `/team verify`.** This is the reason the rest of the work exists. The four pre-existing failure modes are all test-evidence traps, so a build could satisfy every requirement and every test gate while having silently relocated, merged, or deleted the components it was built against. Tests do not fail when a component moves; they fail when behaviour changes. Failure mode (e) closes that gap with a shell script and no model call, and the Layer 4 verdict rule now spans (a) through (e).
- **Three roles: `solution-architect`, `architecture-reviewer`, and `repo-cartographer`.** All three carry the `all` domain tag, so no new tag was introduced — the tag vocabulary is duplicated in the router and `--roles` validates identifiers only, which means a role carrying an unlisted tag would be silently unselectable with no error. `architecture-reviewer` is the only Layer 3 role that evaluates decomposition; the existing six check structure, tone, template conformance, and factual accuracy, so an unsound architecture previously passed the review layer cleanly.
- **An architecture-conformance hard gate in `/team ship`,** alongside the existing seven. Because `.arch/` is committed rather than gitignored, this gate also runs inside the Stage 11 clean checkout; an untracked index would have made it silently unrunnable in the one path the pipeline designates as authoritative.
- **Registered six architecture-relevant assets in the team toolkit registry,** each of which existed in the repository but was invisible to every `/team` run because Layer 2 agents receive only registry excerpts and never browse the filesystem: `gsd-map-codebase` for codebase mapping, the gitnexus MCP for code-graph queries, `c4-architecture` for diagrams, `api-design-principles` for interface contracts, `/util:architecture-review` for audits, and `/util:create-architecture-documentation` for the formal document suite. Also clarified that the existing Architecture Review Decks entry is a presentation generator rather than an architecture tool.
- **Credited devildev by lak7 (Apache-2.0)** in `CREDITS.md` for the reverse-architecture design that the forthcoming `arch-index` skill builds on.

---

## [1.5.0] — 2026-09-16

### Changed

- **Release bump 1.2.0 → 1.5.0.** Package, plugin, CLI pin, README badge/clone/bootstrap text, and Spec Version now read 1.5.0. No product-feature delta in this cut.

---

## [1.2.0] — 2026-07-31

### Added

- **`coco-loop` skill.** Turns a plain-language goal into a readable charter that the person confirms, then arms and runs a bounded autonomous loop in propose-only mode. It never commits on its own. Requires the [coco-loops](https://github.com/coco-research/coco-loops) framework, which the skill now links with install instructions.
- **`scroll-world` skill.** Builds an immersive scroll-scrubbed landing page in which a pre-rendered camera flies from outside each scene into its interior and then on to the next with no cuts. Contributed upstream by cyw under the MIT license, with the original license retained at `skills/scroll-world/LICENSE`.

### Security

- **Corrected the funding pointer.** `.github/FUNDING.yml` still referenced the account name used before the 2026-07-18 rename to `coco-research`. An unrelated third party had since registered the vacated username, so the repository's Sponsor configuration pointed at a stranger. No funds could have been misdirected, because that account has no Sponsors listing, but the window is now closed.
- **Removed the remaining stale account references from the installer.** The documented `curl`-pipe-to-`bash` command and the commit-verification link in `bin/coco-bootstrap.sh` both pointed at the reclaimed former username, which would have resolved to third-party content had that account created a repository named `coco`.
- **Added a commit-verification gate to `bin/coco-bootstrap.sh`.** The installer now clones first, prints the commit hash, date, and message, and waits for explicit confirmation before running `install.sh`. The default is fail-closed. Only `COCO_BOOTSTRAP_YES=1` or `--yes` skips it; a previous form of this check treated any non-empty value, including `0`, as consent.
- **Pinned GitHub Actions to commit SHAs** and scoped the workflows to `permissions: contents: read`. Pins target `actions/setup-node` v7 and `actions/setup-python` v5, each verified to exist upstream and to match the commit its tag currently points to.
- **Fixed a DOM cross-site-scripting vector** in `skills/brainstorming/scripts/helper.js`, which built its selection indicator by concatenating a label into `innerHTML`. It now assigns `textContent`.
- **Hardened the Cursor adapter installer.** `link_dir()` could silently overwrite a real file, and an `A && B || C` pattern could execute a real command when the dry-run echo failed.
- **Added a Content-Security-Policy** to the generated diagram artifacts, and raised the floor versions of `@modelcontextprotocol/sdk`, `hono`, `vite`, and `wrangler` in the `openai-apps-mcp` template.
- **Added prompt-injection guidance** to `find-skills`, requiring the resolved package name to be surfaced and confirmed before an agent installs a skill on someone's behalf.

Security contributions in this release are by [@imachiever](https://github.com/imachiever) (Rajat Bhatia).

### Fixed

- **Corrected asset counts** for the two new skills. Skills 147 to **149** (core 64 to **66**), total addressable assets 865 to **867**, core install 124 to **126** active assets.

### Changed

- **Bumped Spec Version 1.1.0 to 1.2.0** so that it tracks the release version.

---

## [1.1.0] — 2026-07-18

### Changed

- **Rebranded to CoCo Super Intelligence.** The README now leads with the 389-persona advisory board as the hero capability, with the orchestration framework (skills, persistent state, portability) as the supporting layer. Added new brand lockups (`assets/logo-si.svg` / `logo-si-light.svg`) and a refreshed social card (`assets/og-image.svg`); the original `coco` mark (`logo.svg` / `logo-light.svg`) is preserved unchanged.
- **Repository migrated to the `coco-research` GitHub org.** All URLs, the npm scope (`@coco-research/coco-cli`), the Homebrew tap reference, and the publish workflows now point to `coco-research` instead of the former account name.
- **Relicensed to open-core.** The CoCo core stays MIT, but the Super Intelligence System (`systems/superintelligence/`) is now proprietary — source-available for reference, all rights reserved (see `systems/superintelligence/LICENSE`). The root `LICENSE` carves it out; `package.json`/`.claude-plugin.json` now declare `SEE LICENSE IN LICENSE`, the Homebrew formula uses `:cannot_represent`, and the README badge/labels read "Open-core." Bumped **Spec Version 1.0.0 → 1.1.0**. Note: MIT grants already made on prior releases of the Super Intelligence System remain valid for those snapshots; the change is forward-only.

### Fixed

- **Corrected asset counts.** Skills 146 → **147** (core 63 → 64 — `coco-ads` landed after the previous count fix), total addressable assets 864 → **865**, core install 123 → **124**. Replaced the stale `package.json` description ("59+ skills, 34+ commands") with accurate figures.
- **Expanded attribution.** Added CREDITS.md entries for Vercel and vercel-labs (web guidelines), plus reference sources for Apple (Liquid Glass), OpenAI, and Microsoft (Agent Lightning).

---

## [1.0.0] — 2026-06-07

First stable release. Establishes the Superintelligence board, the update notifier, and accurate docs.

### Added

- **Update notifier** — `npx @coco-research/coco-cli version` and `bash scripts/check-update.sh` report when a newer Coco is available. Checks the GitHub repo at most once per day, prints a one-line banner, sends no telemetry; opt out with `COCO_NO_UPDATE_CHECK=1`. The installer now prints the installed version and how to check for updates.
- **Superintelligence board expanded to 389 personas across 9 teams** (added Finance, Trading, Risk & Compliance, Strategy, Data & Analytics, GTM) plus the cross-team meta-orchestrator.

### Fixed

- **Full SI command family now generated on install.** The claude-code adapter now runs both `build_commands.py` (225 per-team) and `build_meta_commands.py` (17 cross-team), delivering all 242 SI commands instead of 225. The generators are now path-portable (derive the repo root from their own location; honor `COCO_SI_COMMANDS_DIR` / `COCO_SI_REPO`) instead of a hardcoded absolute path.
- **README accuracy** — clarified `/schedule` and `/loop` rely on the host CLI (not shipped by Coco), corrected the `vscode-continue` adapter status to experimental stub, and added Staying Current and Contributing sections.

---

## [0.1.0] — 2026-04-25

Initial public release.

### Added

- **59 skills** across foundational, PM, engineering, design, ops, meta domains
- **34 namespaced slash commands** — team, email, design, eng, pm, util
- **10 specialized subagents** at top level — code-reviewer, pm-advisor, mcp-specialist, refactoring-specialist, test-guardian, typescript-pro, ui-ux-designer, ai-engineer, data-specialist, database-architect
- **3 system bundles** — `gsd` (68 orchestration skills + 24 specialized GSD subagents), `brain` (6 knowledge skills), `team` (multi-agent pipelines)
- **claude-code adapter** wires `systems/<bundle>/agents/` and `systems/<bundle>/commands/` in addition to skills, when installed via `--systems`
- **4 IDE adapters** — `claude-code`, `cursor`, `codex`, `generic` (AGENTS.md)
- **Single-entry installer** — `bash install.sh` auto-detects target IDE
- **Frontmatter spec** — vendor-neutral artifact format ([`docs/architecture.md`](docs/architecture.md))
- **Full docs** — getting-started, install matrix, architecture, recommended-plugins
- **MIT license** — copyright Coco Inc

### Compatibility

- Stable: Claude Code, Cursor, Codex CLI, generic AGENTS.md
- Planned for v0.2: VS Code (via Continue), Antigravity (Google)

---

## Roadmap

### v0.2 (next)

- VS Code adapter (Continue integration)
- Antigravity adapter (experimental, format pending)
- CI: frontmatter linter
- Skill INDEX auto-generator
- Star history badge embed

### Backlog

- Asciinema demo casts
- Per-domain INDEX views (`docs/by-domain/<domain>.md`)
- Plugin distribution channel
- Web demo / playground
