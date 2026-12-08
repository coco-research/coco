# Changes to impeccable

Modified from pbakaus/impeccable at e103efe779e2dd01274dabae83531fef00bf2563 for coco.

- `scripts/` is not included. The upstream launcher downloads and runs a binary on first use, which coco does not ship, so the skill is guidance only.
- This fork ships `SKILL.md` and the 5 reference files (`reference/adapt.md`, `reference/document.md`, `reference/harden.md`, `reference/optimize.md`, `reference/overdrive.md`). All other commands and references (`craft`, `shape`, `init`, `extract`, `critique`, `audit`, `polish`, `bolder`, `quieter`, `distill`, `onboard`, `animate`, `colorize`, `typeset`, `layout`, `delight`, `clarify`, `live`, `generate`, `pin`, `unpin`, `hooks`, `doctor`, and the upstream-only reference files) point to upstream at https://github.com/pbakaus/impeccable.
- Setup reads the user's `PRODUCT.md`, `DESIGN.md`, and surface brief directly without inventing missing context.
- Files changed for this fork: `SKILL.md`, `reference/adapt.md`, and `reference/document.md` (trimmed unshipped launcher/engine directives and replaced links to unshipped reference files with upstream pointers).
- `reference/harden.md`: rewrote the JavaScript pluralization anti-pattern example from a template literal to string concatenation so static Markdown parsers resolve its boundaries without changing the guidance.
- `LICENSE` and `NOTICE.md` are unchanged.
