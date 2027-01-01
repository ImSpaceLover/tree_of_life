# Visual work in Tree of Life

Before making or changing any player, creature, prop, terrain, material, texture, animation, lighting, VFX, icon, HUD, menu, screenshot or concept, read [the current art direction](docs/VISUAL-STYLE.md) and [the first tree plan](docs/FIRST-TREE-PLAN.md). Inspect the relevant comparison image in [docs/visual](docs/visual). Apply the user's latest choices first, then the current guides, then older references. This includes prototypes and procedurally generated content.

- Match W2 without scarf, lantern or pole, S2 / B3 / C3 creatures, F3 item density and the Cinder interface. Keep the left pouch. Frame Wick over the right shoulder, left of centre. Reuse the round wells and the open leather pouch. Keep the compass silent. No quest bar, scissors or spider insignia.
- Build sharp low-poly silhouettes and high-contrast nearest-sampled pixel textures with directional grain and selective highlights. Moss forms deep banks with tall stalks. Lichen forms low, overlapping fans. Use coarse pixels throughout the interface frames and sharper 3D portraits.
- Review materials in the running shader at close and gameplay distances. For UI, also check the smallest readable slot. Label incomplete work explicitly and name any checks you could not run.
- When the user revises a choice, update the relevant guide, prompt or test in the same change. Keep this section outside generated tool blocks.

# Architecture: the game moves to our own ECS, with the base game as a pack

The user decided in January 2027 that the game simulation moves to an entity component system of our own inside `h3-engine`, migrated in place on the branch `ecs`, with the base game loaded as the pack `base` from `content/base/`. Before any gameplay, save, content or mod change, read [docs/ECS.md](docs/ECS.md): its status table says where the work stands and what comes next, and it says how to add components, systems, resources and content. The design and phases are in [the ECS plan](docs/ECS-REWRITE-PLAN.md), and modding builds on it ([the modding plan](docs/MODDING-PLAN.md)).

- Work on the branch `ecs`. `main` takes hotfixes only, and each one is merged into `ecs` at once.
- Continue from the first unfinished row of the status table in `docs/ECS.md`, and update that row in the same commit as the work.
- Each task has a difficulty level and an agent class ("Who can do what" in `docs/ECS.md`). Take only open tasks your class covers. If the next task is above your class, stop and tell the user which task it is and which class it needs.
- Don't add another entity framework or ECS crate. Systems never name content. Trees are one structure type among several: gameplay reads the terrain through the surface query of track S, never through tree chains. Keep ordering and randomness deterministic, as `docs/ECS.md` describes.
- When the user revises an ECS decision, update `docs/ECS.md` and the plan in the same change. Keep this section outside generated tool blocks.

<!-- gitnexus:start -->
# GitNexus — Code Intelligence

This project is indexed by GitNexus as **tree_of_life** (1679 symbols, 7149 relationships, 146 execution flows).

> Index stale? Run `node .gitnexus/run.cjs analyze --index-only` from the project root — it auto-selects an available runner. No `.gitnexus/run.cjs` yet? Bootstrap with `npx`, `bunx`, or `pnpm dlx` — e.g. `bunx gitnexus@latest analyze` (npm 11 npx crash; #1939).

## Always Do

- **MUST run impact before editing.** Use `impact({target: "symbolName", direction: "upstream"})` or `node .gitnexus/run.cjs impact "symbolName" --direction upstream --repo .`; report callers, processes, and risk. Never substitute grep for graph analysis.
- **MUST analyze graph changes before committing.** Use `detect_changes({scope: "all"})` (MCP) or `node .gitnexus/run.cjs detect-changes --scope all --repo .` (CLI fallback). `partial: true` or `truncated: true` is not a clean check — a zero means unseen, not unaffected; re-run it. For regression review: `detect_changes({scope: "compare", base_ref: "main"})` or `node .gitnexus/run.cjs detect-changes --scope compare --base-ref "main" --repo .`.
- MUST warn on HIGH/CRITICAL `risk` pre-edit; never use `riskSharedAxes` to waive a HIGH/CRITICAL `risk` warning. Compare File/symbol: MCP File omits axes; Graph-RAG expands File.
- **MUST treat `risk: UNKNOWN` as unresolved, not as low.** An empty caller set is not evidence the symbol is unused — it can also mean the callers are not resolvable by the index (plain-object property access, dynamic dispatch, cross-language calls). `impact` pairs `UNKNOWN` with a `riskNote` saying so. Confirm with a text search before treating the symbol as safe to change or delete; do not proceed on the strength of a zero.
- **MUST use `query({search_query: "concept"})` for concepts/flows, `context({name: "symbolName"})` for a named symbol, or `impact` for blast radius, on read-only callers, dependencies, imports, or execution flow.** Graph first; text search only for empty/`UNKNOWN`/literals.
- For security review, `explain({target: "fileOrSymbol"})` lists taint findings (source→sink flows; needs `analyze --pdg`).

## Never Do

- NEVER edit a function, class, or method before MCP/CLI impact analysis.
- NEVER ignore HIGH or CRITICAL risk warnings from impact analysis, and never read `UNKNOWN` as an all-clear — it means the walk could not answer, which is the one verdict that requires confirming by other means.
- NEVER rename symbols with find-and-replace — use `rename` which understands the call graph.
- NEVER commit before MCP/CLI graph change analysis.

## Resources

| Resource | Use for |
| --- | --- |
| `gitnexus://repo/tree_of_life/context` | Codebase overview, check index freshness |
| `gitnexus://repo/tree_of_life/clusters` | All functional areas |
| `gitnexus://repo/tree_of_life/processes` | All execution flows |
| `gitnexus://repo/tree_of_life/process/{name}` | Step-by-step execution trace |

## CLI

| Task | Read this skill file |
| --- | --- |
| Understand architecture / "How does X work?" | `.claude/skills/gitnexus-exploring/SKILL.md` |
| Blast radius / "What breaks if I change X?" | `.claude/skills/gitnexus-impact-analysis/SKILL.md` |
| Trace bugs / "Why is X failing?" | `.claude/skills/gitnexus-debugging/SKILL.md` |
| Rename / extract / split / refactor | `.claude/skills/gitnexus-refactoring/SKILL.md` |
| Tools, resources, schema reference | `.claude/skills/gitnexus-guide/SKILL.md` |
| Index, status, clean, wiki CLI commands | `.claude/skills/gitnexus-cli/SKILL.md` |

<!-- gitnexus:end -->
