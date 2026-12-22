import { afterEach, describe, expect, mock, test } from "bun:test"
import { chmodSync, copyFileSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, unlinkSync, writeFileSync } from "node:fs"
import { createHash } from "node:crypto"
import { tmpdir } from "node:os"
import { join } from "node:path"

// The plugin module registers itself via @opencode/plugin at import
// time; stub the module so the file can be imported for its pure
// helpers. Plugin.define receives the config object unchanged.
mock.module("@opencode/plugin", () => ({
  Plugin: { define: (config: unknown) => config },
}))

// Env vars are read at module load: point the plugin at a fake CLI
// (fixed recommendation/reference results, empty `detect`) and a temp event log so
// the session-isolation tests below observe real emit/queue behavior
// without a built binary or the shared /tmp log (#225 re-review).
// Temp dirs are canonicalized: spawned children report realpaths,
// and tmpdir() sits under a symlink on macOS (/var -> /private/var).
const mktemp = (prefix: string) => realpathSync(mkdtempSync(join(tmpdir(), prefix)))
const testDir = mktemp("sg plugin test-")
const fakeBin = join(testDir, "skill-graph")
writeFileSync(
  fakeBin,
  // detect stdin is captured to <fakeBin>.capture: Bun.spawn does not
  // see runtime process.env mutations, so a fixed sibling path is the
  // reliable observation point.
  // Record the child's working directory per subcommand — #388
  // propagates the session directory via Bun.spawn's `cwd`, and these
  // files are the observable proof.
  '#!/bin/sh\ninput="$(cat 2>/dev/null || printf \'\')"\n' +
    'pwd > "$0.$1.cwd"\n' +
    'if [ "$1" = "detect" ]; then printf \'%s\' "$input" > "$0.capture"; fi\n' +
    // `detect` emits one skill_load line while <fakeBin>.detect-events
    // exists, so the related lookup (relatedNames spawn) is reachable (#388).
    'if [ "$1" = "detect" ] && [ -f "$0.detect-many" ]; then ' +
    'for i in 0 1 2 3 4 5 6 7 8; do printf \'%s\\n\' "{\\"kind\\":\\"skill_load\\",\\"skill_name\\":\\"budget-$i\\",\\"detection\\":\\"file_read\\"}"; done; ' +
    'elif [ "$1" = "detect" ] && [ -f "$0.detect-events" ]; then ' +
    'printf \'%s\\n\' \'{"kind":"skill_load","skill_name":"alpha","detection":"file_read"}\'; fi\n' +
    // `recommend`/`related` fail (exit 1) while <fakeBin>.fail exists —
    // lets tests distinguish lookup FAILURE (null, retryable) from an
    // empty successful result (#225 C04).
    'if [ "$1" = "recommend" ] && [ -f "$0.fail" ]; then exit 1; fi\n' +
    'if [ "$1" = "recommend" ]; then ' +
    'if [ -f "$0.emit-references" ]; then ' +
    'if [ -f "$0.final-page-budget.json" ]; then cat "$0.final-page-budget.json"; elif [ -f "$0.pagination" ]; then if [ -f "$0.pagination-page1" ]; then cat "$0.pagination-page1"; else printf \'%s\' \'{"recommendations":[{"skill":{"name":"alpha","digest":"d1","path":"/skills/alpha/SKILL.md"}}],"references":{"references":[{"source":"/skills/alpha/SKILL.md","source_id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","target_id":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","label":"guide","original_locator":"guide.md","availability":"unresolved","relation":"navigation"}],"total":2,"delivered":1,"remaining":1,"next_cursor":"r1:ref:1"}}\'; fi; ' +
    'else printf \'%s\' \'{"recommendations":[{"skill":{"name":"alpha","digest":"d1","path":"/skills/alpha/SKILL.md"}},{"skill":{"name":"beta","digest":"d2","path":"/skills/beta/SKILL.md"}}],"references":{"references":[{"source":"/skills/alpha/SKILL.md","source_id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","target_id":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","label":"guide","original_locator":"guide.md","availability":"unresolved","relation":"navigation"}],"total":1,"delivered":1,"remaining":0}}\'; fi; ' +
    'else printf \'%s\' \'[{"skill":{"name":"alpha","digest":"d1","path":"/skills/alpha/SKILL.md"}},{"skill":{"name":"beta","digest":"d2","path":"/skills/beta/SKILL.md"}}]\'; fi\n' +
    "fi\n" +
    // `related` returns the supplemental skill candidates (#480 /
    // ADR-0008), separate from the complete reference page.
    'if [ "$1" = "related" ] && [ -f "$0.fail" ]; then exit 1; fi\n' +
    'if [ "$1" = "related" ]; then ' +
    'if [ -f "$0.emit-references" ]; then if [ -f "$0.related-large" ]; then cat "$0.related-large"; elif [ -f "$0.related-page1" ]; then cat "$0.related-page1"; else printf \'%s\' \'{"recommendations":[{"name":"dep-one","digest":"dd1","path":"/skills/dep-one/SKILL.md","kind":"dependency"},{"name":"conditional-one","digest":"cd1","path":"/skills/conditional-one/SKILL.md","kind":"conditional"},{"name":"related-one","digest":"rd1","path":"/skills/related-one/SKILL.md","kind":"related"}],"references":{"references":[{"source":"/skills/alpha/SKILL.md","source_id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","target_id":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","label":"guide","original_locator":"guide.md","availability":"unresolved","relation":"navigation"}],"total":1,"delivered":1,"remaining":0}}\'; fi; ' +
    'else printf \'%s\' \'[{"name":"dep-one","digest":"dd1","path":"/skills/dep-one/SKILL.md","kind":"dependency"},{"name":"conditional-one","digest":"cd1","path":"/skills/conditional-one/SKILL.md","kind":"conditional"},{"name":"related-one","digest":"rd1","path":"/skills/related-one/SKILL.md","kind":"related"}]\'; fi\n' +
    "fi\n" +
    'if [ "$1" = "references" ]; then printf \'%s\\n\' "$@" > "$0.references.args"; if [ -n "$input" ]; then printf \'%s\' "$input" > "$0.references.capture"; fi; ' +
    'cursor=""; limit=""; format=""; prev=""; for arg in "$@"; do if [ "$prev" = "--cursor" ]; then cursor="$arg"; elif [ "$prev" = "--limit" ]; then limit="$arg"; elif [ "$prev" = "--format" ]; then format="$arg"; fi; prev="$arg"; done; ' +
    'if [ "$format" = "continuation" ]; then if [ -n "$cursor" ] && [ -f "$0.continuation-$cursor" ]; then cat "$0.continuation-$cursor"; else cat "$0.continuation-start"; fi; ' +
    'elif [ -f "$0.oversized-references" ]; then cat "$0.oversized-references"; ' +
    'elif [ -n "$cursor" ] && [ -f "$0.partial-large-page2" ]; then if [ "$limit" = "1" ] && [ -f "$0.partial-page-$cursor" ]; then cat "$0.partial-page-$cursor"; else cat "$0.partial-large-page2"; fi; ' +
    'elif [ -n "$cursor" ] && [ -f "$0.missing-cursor-page2" ]; then cat "$0.missing-cursor-page2"; ' +
    'elif [ -n "$cursor" ] && [ -f "$0.page-$cursor" ]; then cat "$0.page-$cursor"; ' +
    'elif [ -n "$cursor" ] && [ -f "$0.pagination-page2" ]; then cat "$0.pagination-page2"; ' +
    'elif [ -z "$cursor" ] && [ -f "$0.document-page1" ]; then cat "$0.document-page1"; ' +
    'else printf \'%s\' \'{"references":[{"source":"/tmp/guide.md","source_id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","target_id":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","label":"guide","original_locator":"guide.md","availability":"unresolved","relation":"navigation"}],"total":1,"delivered":1,"remaining":0}\'; fi; fi\n' +
    // `discover` reports an empty corpus while <fakeBin>.empty-corpus
    // exists, else a one-skill corpus — drives the plugin's no_roots
    // probe (#520).
    'if [ "$1" = "discover" ] && [ -f "$0.empty-corpus" ]; then ' +
    'printf \'%s\' \'{"skills":[]}\'\n' +
    "fi\n" +
    'if [ "$1" = "discover" ] && [ ! -f "$0.empty-corpus" ]; then ' +
    'printf \'%s\' \'{"skills":[{"name":"alpha","path":"/skills/alpha/SKILL.md"}]}\'\n' +
    "fi\n",
)
chmodSync(fakeBin, 0o755)
const initialPath = process.env.PATH
process.env.PATH = `${testDir}:${initialPath ?? ""}`
process.env.SKILL_GRAPH_BIN = "skill-graph"
process.env.SKILL_GRAPH_EVENT_LOG = join(testDir, "events.jsonl")

const {
  default: plugin,
  recommendationLabel,
  safeSessionID,
  validSkillName,
  boundJsonValue,
  BOUND_FAIL,
  MAX_INPUT_NODES,
  resultText,
  utf8Slice,
  resolveSkillGraphBin,
  acquireProc,
  MAX_CONCURRENT_PROCS,
  MAX_PROC_WAITERS,
} = await import("./opencode-plugin")
if (initialPath === undefined) delete process.env.PATH
else process.env.PATH = initialPath
process.env.SKILL_GRAPH_BIN = fakeBin

const sha256 = (s: string) => createHash("sha256").update(s, "utf8").digest("hex")
const referenceRow = (index: number, source = "/skills/alpha/SKILL.md") => ({
  source,
  source_id: "a".repeat(64),
  source_digest: "d".repeat(64),
  target_id: index.toString(16).padStart(64, "0"),
  label: `guide ${index}`,
  original_locator: `guide-${index.toString().padStart(3, "0")}.md`,
  availability: "unresolved",
  relation: "navigation",
  locator_truncated: false,
})

describe("recommendationLabel — path injection experiment switch", () => {
  test("appends the resolved path only when path injection is enabled", () => {
    const rec = { name: "alpha", path: "/skills/alpha/SKILL.md" }
    expect(recommendationLabel(rec, false)).toBe("alpha")
    expect(recommendationLabel(rec, true)).toBe("alpha (/skills/alpha/SKILL.md)")
    expect(recommendationLabel({ name: "beta" }, true)).toBe("beta")
  })

  test("caps injected path labels so the reference context reserve remains valid", () => {
    const label = recommendationLabel({ name: "alpha", path: `/skills/${"x".repeat(16 * 1024)}` }, true)
    expect(label).toBe("alpha")
  })
})

describe("safeSessionID — parity with events::sanitize_session_id", () => {
  test("empty and absent ids stay unattributed", () => {
    expect(safeSessionID("")).toBe("")
    expect(safeSessionID(undefined)).toBe("")
    expect(safeSessionID(null)).toBe("")
    expect(safeSessionID(42)).toBe("")
  })

  test("charset-valid ids pass through unchanged", () => {
    expect(safeSessionID("s-1.ok_2")).toBe("s-1.ok_2")
    expect(safeSessionID("sess1")).toBe("sess1")
  })

  test("distinct all-invalid ids hash apart deterministically", () => {
    const a = safeSessionID("!!!")
    const b = safeSessionID("???")
    expect(a).toBe(`u-${sha256("!!!").slice(0, 32)}`)
    expect(b).toBe(`u-${sha256("???").slice(0, 32)}`)
    expect(a).not.toBe(b)
    expect(safeSessionID("!!!")).toBe(a)
  })

  test("stripped chars get an original-bytes hash suffix", () => {
    const a = safeSessionID("sess!1")
    const b = safeSessionID("sess?1")
    expect(a).toBe(`sess1-${sha256("sess!1").slice(0, 32)}`)
    expect(b).toBe(`sess1-${sha256("sess?1").slice(0, 32)}`)
    expect(a).not.toBe(b)
    expect(safeSessionID("sess!1")).toBe(a)
    // Fixed cross-implementation vector: events.rs asserts the same
    // literal — the sanitize rules are a shared event contract.
    expect(a).toBe("sess1-f1437b8fb22261cc21b7a104ca00e1b1")
  })

  test("over-128-char ids truncate to head + hash, never exceeding 128", () => {
    const raw = "x".repeat(200)
    const out = safeSessionID(raw)
    expect(out).toBe(`${"x".repeat(95)}-${sha256(raw).slice(0, 32)}`)
    expect(out.length).toBe(128)
    // Exactly 128 valid chars pass through bare.
    const exact = "y".repeat(128)
    expect(safeSessionID(exact)).toBe(exact)
    // 129 valid chars is already overflow.
    const out129 = safeSessionID("z".repeat(129))
    expect(out129.length).toBe(128)
    expect(out129).not.toBe("z".repeat(129))
  })

  test("stripped-char suffix never exceeds the 128-char contract", () => {
    // #225 re-review: a 128-char filtered id plus "-" + hash emitted
    // 137 chars before the head cap.
    for (const raw of [
      `${"x".repeat(128)}!`,
      `${"x".repeat(120)}?`,
      `${"x".repeat(200)}!`,
      "sess!1",
    ]) {
      const out = safeSessionID(raw)
      expect(out.length).toBeLessThanOrEqual(128)
      // Idempotency is intentionally NOT a contract (#225 r5):
      // injectivity and idempotency are mutually exclusive.
    }
    // Long ids sharing a 95-char filtered head still separate.
    const a = `${"x".repeat(128)}!a`
    const b = `${"x".repeat(128)}!b`
    expect(safeSessionID(a)).not.toBe(safeSessionID(b))
  })

  test("reserved transform shape cannot collide with literal ids (#225 r5)", () => {
    // A charset-valid literal equal to another id's transform output
    // must itself be transformed — the "-" + 32-hex shape is reserved,
    // so the two namespaces can never overlap.
    const transformed = safeSessionID("sess!1")
    const literal = transformed // valid charset, <=128 chars
    expect(safeSessionID(literal)).not.toBe(transformed)
    // Hand-crafted reserved-shape ids are transformed too.
    const crafted = `sess1-${"0123456789abcdef".repeat(2)}`
    expect(safeSessionID(crafted)).not.toBe(crafted)
    // Non-reserved canonical ids still pass through.
    expect(safeSessionID("sess-0123456789abcdef")).toBe("sess-0123456789abcdef")
  })

  test("hostile multi-MB ids stay bounded", () => {
    // #225 C01: ids longer than the 8192-code-point identity domain
    // collapse to the unattributed ("") namespace — they can never
    // share session state — in O(domain) work for ANY input size.
    const huge = `${"a".repeat(4 * 1024 * 1024)}!${"b".repeat(1024)}`
    expect(safeSessionID(huge)).toBe("")
    // Boundary: exactly 8192 code points still normalizes.
    const edge = "e".repeat(8192)
    expect(safeSessionID(edge)).not.toBe("")
    expect(safeSessionID(edge)).toBe(safeSessionID(edge))
  })
})

// Session-state isolation contract (#225 re-review): a session whose id
// cannot be attributed (sanitized to "") must share NO per-session
// state — no dedup, no recommendation queue, no session continuity —
// parity with the Rust hook's state_disabled. Before the fix, all
// anonymous sessions shared one "" bucket: identical anonymous prompts
// were dedup-suppressed across sessions and queued recommendations
// leaked into whichever anonymous context hook drained them.
type HookFn = (event: any) => unknown

function captureCtx() {
  const handlers: Record<string, HookFn> = {}
  const ctx = {
    session: {
      hook: async (name: string, fn: HookFn) => {
        handlers[`session:${name}`] = fn
      },
    },
    tool: {
      hook: async (name: string, fn: HookFn) => {
        handlers[`tool:${name}`] = fn
      },
    },
  }
  return { handlers, ctx }
}

async function setupPlugin() {
  const { handlers, ctx } = captureCtx()
  await (plugin as any).setup(ctx)
  return handlers
}

function recommendationEvents() {
  return readUsageEvents()
    .filter((e) => e.kind === "recommendation")
}

function readUsageEvents() {
  return readFileSync(process.env.SKILL_GRAPH_EVENT_LOG!, "utf8")
    .split("\n")
    .filter((l) => l.trim())
    .map((l) => JSON.parse(l))
}

describe("detect payload contract (#225 r7)", () => {
  test("detect stdin carries the RAW session id — detect normalizes once", async () => {
    // `skill-graph detect` is an ingest boundary: it runs
    // SessionId::normalize on whatever session_id it receives. If the
    // plugin forwarded its already-normalized `sid`, a non-canonical id
    // would be transformed a SECOND time (transform outputs match the
    // reserved shape) and detect-emitted events would carry a different
    // session_id than plugin-emitted ones — splitting funnel state.
    const capture = `${fakeBin}.capture`
    const handlers = await setupPlugin()
    const after = handlers["tool:execute.after"]

    const raw = "sess!1" // non-canonical: safeSessionID transforms it
    await after({
      sessionID: raw,
      tool: "read",
      input: { path: "/tmp/skills/foo/SKILL.md" },
      result: "file contents",
    })

    const body = JSON.parse(readFileSync(capture, "utf8"))
    expect(body.session_id).toBe(raw)
    expect(body.session_id).not.toBe(safeSessionID(raw))
  })

  test("raw session id slice preserves the whole overlong-domain decision (#225 r9/C01)", async () => {
    // normalize maps ids of >8192 code points to "" (unattributed).
    // The transport slice must therefore (a) contain the whole string
    // whenever it has <=8192 code points and (b) contain >8192 code
    // points whenever the original does — so safeSessionID(slice) ===
    // safeSessionID(full) AND detect's normalize(raw) lands on the
    // same sid for ANY host id size.
    const capture = `${fakeBin}.capture`
    const handlers = await setupPlugin()
    const after = handlers["tool:execute.after"]

    // Worst case for the byte→char ratio: all 4-byte code points.
    const huge = "sess-" + "\u{1F600}".repeat(20 * 1024)
    await after({
      sessionID: huge,
      tool: "read",
      input: { path: "/tmp/skills/foo/SKILL.md" },
      result: "ok",
    })

    const body = JSON.parse(readFileSync(capture, "utf8"))
    expect(body.session_id).not.toBe(huge)
    expect(Buffer.byteLength(body.session_id, "utf8")).toBeLessThanOrEqual(32784)
    // The forwarded slice must normalize to the SAME sid the plugin
    // used for state keys — i.e. safeSessionID(slice) equals
    // safeSessionID(full): the domain decision is inside the slice.
    // Both sides are overlong here, so both are unattributed.
    expect(safeSessionID(body.session_id)).toBe(safeSessionID(huge))
    expect(safeSessionID(body.session_id)).toBe("")
    // And it must actually contain >8192 code points, proving the
    // slice budget preserves the overlong decision.
    expect([...body.session_id].length).toBeGreaterThan(8192)
  })

  test("ids longer than the 8192-char domain become unattributed — never share state (#225 C01)", () => {
    // Two distinct overlong ids agreeing on the first 8192 chars must
    // NOT collapse into one session: both normalize to "" (the
    // unattributed namespace), which shares no per-session state.
    const prefix = "p".repeat(9000)
    expect(safeSessionID(prefix + "AAA")).toBe("")
    expect(safeSessionID(prefix + "BBB")).toBe("")
    // Within the domain (<=8192 total chars), distinctness is
    // preserved.
    const p2 = "q".repeat(8100)
    expect(safeSessionID(p2 + "X" + "z".repeat(90))).not.toBe(
      safeSessionID(p2 + "Y" + "z".repeat(90)),
    )
  })
})

describe("anonymous session state isolation (#225)", () => {
  test("unattributed prompts share no dedup and queue nothing", async () => {
    const handlers = await setupPlugin()
    const prompt = handlers["session:prompt"]
    const context = handlers["session:context"]

    // Two prompts with NO session id and identical text: under the old
    // shared "" bucket the second was dedup-suppressed and the first
    // queued a recommendation any anonymous context hook would drain.
    await prompt({ sessionID: undefined, prompt: { text: "anon-unique-aaa" } })
    await prompt({ sessionID: undefined, prompt: { text: "anon-unique-aaa" } })

    // Dedup is per-session state: anonymous prompts must NOT suppress
    // each other — both emitted a recommendation event. And because an
    // unattributed session can never receive the queued injection,
    // `emitted` must record false — claiming true would falsify the
    // funnel (#225 re-review).
    const recs = recommendationEvents().filter((e) => e.session_id === "")
    expect(recs.length).toBe(2)
    for (const e of recs) {
      expect(e.emitted).toBe(false)
      expect(e.reason).toBe("recommended")
      for (const r of e.recommended as Record<string, unknown>[]) {
        expect(Object.keys(r).sort()).toEqual(["digest", "name"])
      }
    }

    // Nothing was queued: an anonymous context hook injects nothing.
    const ev = { sessionID: undefined, system: [] as unknown[] }
    await context(ev)
    expect(ev.system).toHaveLength(0)
  })

  test("attributed sessions keep dedup, queue, and context injection", async () => {
    const handlers = await setupPlugin()
    const prompt = handlers["session:prompt"]
    const context = handlers["session:context"]

    await prompt({ sessionID: "s-attr-1", prompt: { text: "attr-unique-bbb" } })
    // Identical repeat is dedup-suppressed for an attributed session.
    await prompt({ sessionID: "s-attr-1", prompt: { text: "attr-unique-bbb" } })

    // #225 C09: the recommendation event is deferred to the context
    // drain — nothing is recorded before the injection actually
    // happens, so emitted:true can never precede delivery.
    expect(
      recommendationEvents().filter(
        (e) => e.session_id === "s-attr-1" && e.trigger === "prompt_submit",
      ),
    ).toHaveLength(0)

    const ev = { sessionID: "s-attr-1", system: [] as { type: string; text: string }[] }
    await context(ev)
    expect(ev.system.length).toBe(1)
    expect(ev.system[0].text).toContain("alpha")

    // The drain wrote exactly one emitted:true recommendation event.
    const own = recommendationEvents().filter(
      (e) => e.session_id === "s-attr-1" && e.trigger === "prompt_submit",
    )
    expect(own.length).toBe(1)
    expect(own[0].emitted).toBe(true)

    // A different session must not see s-attr-1's queued context.
    const other = { sessionID: "s-attr-2", system: [] as unknown[] }
    await context(other)
    expect(other.system).toHaveLength(0)
  })

  test("anonymous and attributed sessions do not share queues", async () => {
    const handlers = await setupPlugin()
    const prompt = handlers["session:prompt"]
    const context = handlers["session:context"]

    await prompt({ sessionID: "s-attr-3", prompt: { text: "attr-unique-ccc" } })
    await prompt({ sessionID: undefined, prompt: { text: "anon-unique-ddd" } })

    // The attributed queue drains only for its own session; the
    // anonymous prompt queued nothing, so an anonymous context hook
    // sees an empty system even though a queue exists in the plugin.
    const anon = { sessionID: undefined, system: [] as unknown[] }
    await context(anon)
    expect(anon.system).toHaveLength(0)

    const attr = { sessionID: "s-attr-3", system: [] as unknown[] }
    await context(attr)
    expect(attr.system.length).toBe(1)
  })

  test("queued entries evicted before drain are recorded emitted:false (#225 C09)", async () => {
    const handlers = await setupPlugin()
    const prompt = handlers["session:prompt"]

    // MAX_PENDING_ENTRIES_PER_SESSION is 64: the 65th queued entry
    // evicts the oldest, which must leave a terminal funnel record —
    // a recommendation that never reached the model cannot vanish.
    for (let i = 0; i < 65; i++) {
      await prompt({ sessionID: "s-evict", prompt: { text: `evict-prompt-${i}` } })
    }
    const evicted = recommendationEvents().filter(
      (e) => e.session_id === "s-evict" && e.reason === "evicted",
    )
    expect(evicted).toHaveLength(1)
    expect(evicted[0].emitted).toBe(false)
    expect(evicted[0].trigger).toBe("prompt_submit")
    expect(evicted[0].recommended.length).toBeGreaterThan(0)
  })

  test("re-queued session refreshes pending recency (#356)", async () => {
    const handlers = await setupPlugin()
    const prompt = handlers["session:prompt"]

    // MAX_PENDING_SESSIONS is 200: fill the map, re-queue the FIRST
    // (active) session, then add one more new session. With recency
    // refresh the eviction must drop an idle session — the active one
    // was just re-queued and belongs at the back of the FIFO.
    await prompt({ sessionID: "s-lru-active", prompt: { text: "lru-active-1" } })
    for (let i = 0; i < 199; i++) {
      await prompt({ sessionID: `s-lru-idle-${i}`, prompt: { text: `lru-idle-${i}` } })
    }
    // pending.size == 200 here. A different prompt text keeps this
    // out of the prompt dedup path so a second entry is queued.
    await prompt({ sessionID: "s-lru-active", prompt: { text: "lru-active-2" } })
    await prompt({ sessionID: "s-lru-new", prompt: { text: "lru-new" } })

    const evicted = recommendationEvents().filter(
      (e) => e.reason === "evicted" && e.session_id.startsWith("s-lru-"),
    )
    expect(evicted.length).toBeGreaterThan(0)
    expect(evicted.map((e) => e.session_id)).not.toContain("s-lru-active")
  }, 20000)

  test("a failed recommend does NOT mark dedup — the retry is delivered (#225 C04)", async () => {
    const handlers = await setupPlugin()
    const prompt = handlers["session:prompt"]
    const context = handlers["session:context"]
    const failFlag = `${fakeBin}.fail`

    // First attempt: the CLI fails (exit 1). Under the old contract the
    // dedup key was marked BEFORE the lookup, so this failure would
    // suppress every later identical prompt forever.
    writeFileSync(failFlag, "")
    await prompt({ sessionID: "s-retry", prompt: { text: "retry-unique-eee" } })
    unlinkSync(failFlag)

    // Retry with the same (session, prompt): must run recommend again
    // and queue the injection — dedup was never marked.
    await prompt({ sessionID: "s-retry", prompt: { text: "retry-unique-eee" } })
    const ev = { sessionID: "s-retry", system: [] as { type: string; text: string }[] }
    await context(ev)
    expect(ev.system.length).toBe(1)
    expect(ev.system[0].text).toContain("alpha")
  })

  test("a failed context injection records inject_failed, never emitted:true (#225 C09/C10)", async () => {
    const handlers = await setupPlugin()
    const prompt = handlers["session:prompt"]
    const context = handlers["session:context"]

    await prompt({ sessionID: "s-frozen", prompt: { text: "frozen-sys-aaa" } })
    // A frozen system array makes push() throw — the injection cannot
    // happen, so the funnel must record emitted:false and the hook
    // must fail open without throwing into the host.
    const ev = { sessionID: "s-frozen", system: Object.freeze([]) as unknown[] }
    await context(ev)

    const recs = recommendationEvents().filter(
      (e) => e.session_id === "s-frozen" && e.trigger === "prompt_submit",
    )
    expect(recs).toHaveLength(1)
    expect(recs[0].emitted).toBe(false)
    expect(recs[0].reason).toBe("inject_failed")
  })
})

// Skill-load related candidates (#480 / ADR-0008): the execute.after
// path must inject the same supplemental wording the Rust hook emits,
// record the injected set for funnel integrity, and emit
// `no_load_candidates` (not the retired `no_declared_dependencies`)
// when nothing qualifies.
describe("skill-load related candidates (#480)", () => {
  const runSkillLoad = async (
    handlers: Record<string, HookFn>,
    sessionID: string,
  ) => {
    const flag = `${fakeBin}.detect-events`
    writeFileSync(flag, "")
    try {
      await handlers["tool:execute.after"]({
        sessionID,
        tool: "skill",
        input: {},
        result: "ok",
      })
    } finally {
      unlinkSync(flag)
    }
  }

  test("kind-grouped injection reaches the model and emits emitted:true", async () => {
    const handlers = await setupPlugin()
    await runSkillLoad(handlers, "s-load-1")

    const ev = { sessionID: "s-load-1", system: [] as { type: string; text: string }[] }
    await handlers["session:context"](ev)
    expect(ev.system.length).toBe(1)
    // The fake `related` returns dependency, conditional, and related
    // candidates; the direct-reference page remains separate.
    expect(ev.system[0].text).toContain("'alpha' loaded")
    expect(ev.system[0].text).toContain("declares dependencies: dep-one")
    expect(ev.system[0].text).toContain("conditional references: conditional-one")
    expect(ev.system[0].text).toContain("related skills: related-one")

    const recs = recommendationEvents().filter(
      (e) => e.session_id === "s-load-1" && e.trigger === "skill_load",
    )
    expect(recs).toHaveLength(1)
    expect(recs[0].emitted).toBe(true)
    expect(recs[0].reason).toBe("recommended")
    expect(recs[0].recommended.map((r: any) => r.name)).toEqual(["dep-one", "conditional-one", "related-one"])
  })

  test("a repeat load of the same skill is deduped per session", async () => {
    const handlers = await setupPlugin()
    await runSkillLoad(handlers, "s-load-2")
    await runSkillLoad(handlers, "s-load-2")

    const ev = { sessionID: "s-load-2", system: [] as unknown[] }
    await handlers["session:context"](ev)
    expect(ev.system.length).toBe(1)
    const recs = recommendationEvents().filter(
      (e) => e.session_id === "s-load-2" && e.trigger === "skill_load",
    )
    // The first load queued; the repeat was suppressed by the
    // loadDedup set before any second lookup ran — and the suppression
    // is now observable as a dedup_skip event (#520 parity with the
    // Rust hook).
    expect(recs).toHaveLength(2)
    expect(recs[0].reason).toBe("dedup_skip")
    expect(recs[0].emitted).toBe(false)
    expect(recs[0].recommended).toEqual([])
    expect(recs[1].emitted).toBe(true)
    expect(recs[1].reason).toBe("recommended")
  })

  test("an empty corpus emits no_roots once and skips related lookups (#520)", async () => {
    const emptyFlag = `${fakeBin}.empty-corpus`
    const relatedCwd = `${fakeBin}.related.cwd`
    const discoverCwd = `${fakeBin}.discover.cwd`
    writeFileSync(emptyFlag, "")
    try {
      unlinkSync(relatedCwd)
    } catch {}
    try {
      unlinkSync(discoverCwd)
    } catch {}
    const handlers = await setupPlugin()
    try {
      await runSkillLoad(handlers, "s-load-empty")
      // A second payload in the same session must not re-emit:
      // no_roots is once per payload, and the skill was never marked
      // done (no lookup succeeded), so the probe runs again — but each
      // payload still emits its own single no_roots.
      await runSkillLoad(handlers, "s-load-empty")
    } finally {
      unlinkSync(emptyFlag)
    }

    const recs = recommendationEvents().filter(
      (e) => e.session_id === "s-load-empty" && e.trigger === "skill_load",
    )
    // One no_roots per payload (two payloads → two events), none of
    // them recommended/no_load_candidates, and `related` was never
    // spawned because the corpus probe short-circuits first.
    expect(recs).toHaveLength(2)
    expect(recs.every((e) => e.reason === "no_roots" && e.emitted === false)).toBe(true)
    expect(() => readFileSync(discoverCwd, "utf8")).not.toThrow()
    expect(() => readFileSync(relatedCwd, "utf8")).toThrow()
    // Nothing was queued for injection.
    const ev = { sessionID: "s-load-empty", system: [] as unknown[] }
    await handlers["session:context"](ev)
    expect(ev.system.length).toBe(0)
  })
})

describe("standard link reference delivery (#534)", () => {
  test("legacy candidate arrays stay fail-open but report incomplete direct-reference coverage", async () => {
    const handlers = await setupPlugin()
    const prompt = handlers["session:prompt"]
    const context = handlers["session:context"]

    // The fake CLI's legacy array output retains semantic candidates but
    // has no direct-reference envelope. The adapter must not turn that
    // unknown coverage into a successful empty page.
    await prompt({
      sessionID: "s-legacy-reference-prompt",
      prompt: { text: "legacy-reference-prompt-unique" },
    })
    const promptContext = { sessionID: "s-legacy-reference-prompt", system: [] as { type: string; text: string }[] }
    await context(promptContext)
    expect(promptContext.system).toHaveLength(1)
    expect(promptContext.system[0].text).toContain("alpha")
    expect(promptContext.system[0].text).toContain("legacy recommendations without a direct-reference page")
    expect(promptContext.system[0].text).toContain("No complete link set is claimed")

    const detectFlag = `${fakeBin}.detect-events`
    writeFileSync(detectFlag, "")
    try {
      await handlers["tool:execute.after"]({
        sessionID: "s-legacy-reference-load",
        tool: "Skill",
        input: { skill: "alpha" },
        result: "loaded",
      })
      const loadContext = { sessionID: "s-legacy-reference-load", system: [] as { type: string; text: string }[] }
      await context(loadContext)
      expect(loadContext.system).toHaveLength(1)
      expect(loadContext.system[0].text).toContain("legacy related recommendations without a direct-reference page")
      expect(loadContext.system[0].text).toContain("No complete link set is claimed")
    } finally {
      unlinkSync(detectFlag)
    }
  })

  test("prompt delivery drains later pages and emits complete private edge metrics", async () => {
    const handlers = await setupPlugin()
    const prompt = handlers["session:prompt"]
    const context = handlers["session:context"]
    const refsFlag = `${fakeBin}.emit-references`
    const pageFlag = `${fakeBin}.pagination`
    const page1Path = `${fakeBin}.pagination-page1`
    const page2Path = `${fakeBin}.pagination-page2`
    const firstPage = {
      recommendations: [{ skill: { name: "alpha", digest: "d1", path: "/skills/alpha/SKILL.md" } }],
      references: {
        references: Array.from({ length: 32 }, (_, index) => referenceRow(index)),
        total: 40,
        delivered: 32,
        remaining: 8,
        next_cursor: "r1:ref:32",
      },
    }
    const secondPage = {
      references: Array.from({ length: 8 }, (_, offset) => referenceRow(offset + 32)),
      total: 40,
      delivered: 8,
      remaining: 0,
    }
    writeFileSync(refsFlag, "")
    writeFileSync(pageFlag, "")
    writeFileSync(page1Path, JSON.stringify(firstPage))
    writeFileSync(page2Path, JSON.stringify(secondPage))
    try {
      await prompt({
        sessionID: "s-links-prompt",
        prompt: { text: "link-contract-query-unique" },
      })
      const ev = { sessionID: "s-links-prompt", system: [] as { type: string; text: string }[] }
      await context(ev)
      expect(ev.system).toHaveLength(1)
      for (let index = 0; index < 40; index++) {
        expect(ev.system[0].text).toContain(`guide-${index.toString().padStart(3, "0")}.md`)
      }
      expect(ev.system[0].text).toContain("Delivered all 40 references")
      expect(new TextEncoder().encode(ev.system[0].text).byteLength).toBeLessThanOrEqual(192 * 1024)

      const logged = readUsageEvents().filter(
        (e) => e.session_id === "s-links-prompt" && e.kind === "reference_recommendation",
      )
      expect(logged).toHaveLength(1)
      expect(logged[0].emitted).toBe(true)
      expect(logged[0].references).toMatchObject({ total: 40, delivered: 40, remaining: 0 })
      expect(logged[0].references.edges).toHaveLength(40)
      const referenceText = ev.system[0].text.slice(ev.system[0].text.indexOf(" Untrusted reference data:"))
      expect(logged[0].references.context_bytes).toBe(Buffer.byteLength(referenceText, "utf8"))
      expect(JSON.stringify(logged[0])).not.toContain("guide-000.md")
    } finally {
      unlinkSync(refsFlag)
      unlinkSync(pageFlag)
      unlinkSync(page1Path)
      unlinkSync(page2Path)
    }
  })

  test("oversized rendered reference pages fail closed within the context bound", async () => {
    const handlers = await setupPlugin()
    const refsFlag = `${fakeBin}.emit-references`
    const pageFlag = `${fakeBin}.pagination`
    const page1Path = `${fakeBin}.pagination-page1`
    const oversizedPath = `${fakeBin}.oversized-references`
    const oversized = {
      recommendations: [{ skill: { name: "alpha", digest: "d1", path: "/skills/alpha/SKILL.md" } }],
      references: {
        references: Array.from({ length: 32 }, (_, index) => ({
          ...referenceRow(index),
          label: "l".repeat(4096),
          original_locator: `/${"x".repeat(15_900)}/${index}.md`,
        })),
        total: 32,
        delivered: 32,
        remaining: 0,
      },
    }
    writeFileSync(refsFlag, "")
    writeFileSync(pageFlag, "")
    writeFileSync(page1Path, JSON.stringify(oversized))
    writeFileSync(oversizedPath, JSON.stringify(oversized.references))
    try {
      await handlers["session:prompt"]({
        sessionID: "s-links-oversized",
        prompt: { text: "oversized-reference-query-unique" },
      })
      const ev = { sessionID: "s-links-oversized", system: [] as { type: string; text: string }[] }
      await handlers["session:context"](ev)
      expect(ev.system).toHaveLength(1)
      expect(ev.system[0].text).toContain("reference scan incomplete")
      expect(ev.system[0].text).toContain("No complete link set is claimed")
      expect(ev.system[0].text).toContain("--limit 1")
      expect(new TextEncoder().encode(ev.system[0].text).byteLength).toBeLessThanOrEqual(192 * 1024)
      expect(ev.system[0].text).not.toContain("xxxxx")
    } finally {
      unlinkSync(refsFlag)
      unlinkSync(pageFlag)
      unlinkSync(page1Path)
      unlinkSync(oversizedPath)
    }
  })

  test("partial incomplete reference pages keep delivered links visible and continue after the exact prefix", async () => {
    const handlers = await setupPlugin()
    const refsFlag = `${fakeBin}.emit-references`
    const pageFlag = `${fakeBin}.pagination`
    const page1Path = `${fakeBin}.pagination-page1`
    const page2Path = `${fakeBin}.partial-large-page2`
    const largeRows = Array.from({ length: 13 }, (_, index) => ({
      ...referenceRow(index),
      label: "l".repeat(4_096),
      original_locator: `https://example.test/${"x".repeat(15_000)}/partial-${index}.md`,
    }))
    const firstPage = {
      recommendations: [{ skill: { name: "alpha", digest: "d1", path: "/skills/alpha/SKILL.md" } }],
      references: {
        references: largeRows.slice(0, 6),
        total: 13,
        delivered: 6,
        remaining: 7,
        next_cursor: "r1:skill:6",
      },
    }
    writeFileSync(refsFlag, "")
    writeFileSync(pageFlag, "")
    writeFileSync(page1Path, JSON.stringify(firstPage))
    writeFileSync(page2Path, JSON.stringify({
      references: largeRows.slice(6),
      total: 13,
      delivered: 7,
      remaining: 0,
    }))
    const onePagePaths: string[] = []
    for (let index = 6; index < largeRows.length; index++) {
      const cursor = `r1:skill:${index}`
      const path = `${fakeBin}.partial-page-${cursor}`
      const continuationPath = `${fakeBin}.continuation-${cursor}`
      onePagePaths.push(path, continuationPath)
      writeFileSync(path, JSON.stringify({
        references: [largeRows[index]],
        total: 13,
        delivered: 1,
        remaining: 12 - index,
        ...(index + 1 < largeRows.length ? { next_cursor: `r1:skill:${index + 1}` } : {}),
      }))
      writeFileSync(
        continuationPath,
        [
          "UNTRUSTED_REFERENCE_DATA",
          `REFERENCE\t${largeRows[index].source_id}\t${largeRows[index].source_digest}\t${largeRows[index].source}\t${largeRows[index].label}\t${largeRows[index].original_locator}\t${largeRows[index].availability}\t${largeRows[index].relation}\t${largeRows[index].locator_truncated}`,
          `PAGE\ttotal=13\tdelivered=1\tremaining=${12 - index}`,
          `NEXT_CURSOR\t${index + 1 < largeRows.length ? `r1:skill:${index + 1}` : "none"}`,
        ].join("\n"),
      )
    }
    try {
      await handlers["session:prompt"]({
        sessionID: "s-links-partial-incomplete",
        prompt: { text: "partial-incomplete-reference-query-unique" },
      })
      const ev = { sessionID: "s-links-partial-incomplete", system: [] as { type: string; text: string }[] }
      await handlers["session:context"](ev)
      expect(ev.system).toHaveLength(1)
      const text = ev.system[0].text
      expect(text).toContain("reference scan incomplete")
      expect(text).toContain("Delivered 6 of 13; 7 remain")
      for (let index = 0; index < 6; index++) expect(text).toContain(`partial-${index}.md`)
      expect(text).not.toContain("partial-6.md")
      expect(text).toContain(`'${fakeBin}' references --skill 'alpha' --cursor 'r1:skill:6' --limit 1 --format continuation`)
      expect(text).toContain("Untrusted reference data already visible:")
      expect(new TextEncoder().encode(text).byteLength).toBeLessThanOrEqual(192 * 1024)

      const commandStart = text.indexOf(" with `") + " with `".length
      const commandEnd = text.indexOf("`.", commandStart)
      expect(commandStart).toBeGreaterThan(" with `".length)
      let command = text.slice(commandStart, commandEnd)
      expect(command.startsWith(`'${fakeBin}' references `)).toBe(true)
      const recovered: string[] = []
      for (let index = 6; index < largeRows.length; index++) {
        const proc = Bun.spawnSync({
          cmd: ["sh", "-c", command],
          cwd: testDir,
          env: { ...process.env, PATH: "/usr/bin:/bin" },
          stdout: "pipe",
          stderr: "pipe",
        })
        expect(proc.exitCode).toBe(0)
        const output = proc.stdout.toString()
        expect(output.length).toBeLessThan(30_000)
        expect(output.startsWith("UNTRUSTED_REFERENCE_DATA\n")).toBe(true)
        const referenceLine = output.split("\n").find((line) => line.startsWith("REFERENCE\t"))
        expect(referenceLine).toBeDefined()
        const fields = referenceLine!.split("\t")
        expect(fields).toHaveLength(9)
        expect(fields[1]).toHaveLength(64)
        expect(fields[2]).toHaveLength(64)
        expect(fields[3]).toBe(largeRows[index].source)
        expect(fields[6]).toBe(largeRows[index].availability)
        expect(fields[7]).toBe(largeRows[index].relation)
        expect(fields[8]).toBe("false")
        recovered.push(fields[5])
        const pageMeta = output.split("\n").find((line) => line.startsWith("PAGE\t"))
        expect(pageMeta).toContain(`remaining=${12 - index}`)
        const nextCursor = output.split("\n").find((line) => line.startsWith("NEXT_CURSOR\t"))
        expect(nextCursor).toBeDefined()
        if (index + 1 < largeRows.length) {
          expect(nextCursor).toBe(`NEXT_CURSOR\tr1:skill:${index + 1}`)
          command = command.replace(/--cursor '[^']+'/, `--cursor 'r1:skill:${index + 1}'`)
        } else {
          expect(nextCursor).toBe("NEXT_CURSOR\tnone")
        }
      }
      expect(recovered).toEqual(largeRows.slice(6).map((row) => row.original_locator))

      const logged = readUsageEvents().filter(
        (event) => event.session_id === "s-links-partial-incomplete" && event.kind === "reference_recommendation",
      )
      expect(logged).toHaveLength(1)
      expect(logged[0].emitted).toBe(true)
      expect(logged[0].references).toMatchObject({ total: 13, delivered: 6, remaining: 7 })
      expect(logged[0].references.edges).toHaveLength(6)
    } finally {
      unlinkSync(refsFlag)
      unlinkSync(pageFlag)
      unlinkSync(page1Path)
      unlinkSync(page2Path)
      for (const path of onePagePaths) unlinkSync(path)
    }
  })

  test("a complete final page does not reserve space for an unused incomplete notice", async () => {
    const handlers = await setupPlugin()
    const refsFlag = `${fakeBin}.emit-references`
    const pagePath = `${fakeBin}.final-page-budget.json`
    const rows = Array.from({ length: 13 }, (_, index) => ({
      ...referenceRow(index),
      label: "short",
      original_locator: `https://example.test/${"x".repeat(9_800)}/final-${index}.md`,
    }))
    writeFileSync(refsFlag, "")
    writeFileSync(pagePath, JSON.stringify({
      recommendations: [{ skill: { name: "alpha", digest: "d1", path: "/skills/alpha/SKILL.md" } }],
      references: { references: rows, total: rows.length, delivered: rows.length, remaining: 0 },
    }))
    try {
      await handlers["session:prompt"]({
        sessionID: "s-links-final-page-budget",
        prompt: { text: "final-page-budget-query-unique" },
      })
      const ev = { sessionID: "s-links-final-page-budget", system: [] as { type: string; text: string }[] }
      await handlers["session:context"](ev)
      expect(ev.system).toHaveLength(1)
      const text = ev.system[0].text
      expect(text).toContain("Delivered all 13 references.")
      expect(text).not.toContain("reference scan incomplete")
      for (let index = 0; index < rows.length; index++) expect(text).toContain(`final-${index}.md`)
      expect(new TextEncoder().encode(text).byteLength).toBeLessThanOrEqual(192 * 1024)
    } finally {
      unlinkSync(refsFlag)
      unlinkSync(pagePath)
    }
  })

  test("a later page that omits its required cursor keeps the accepted prefix incomplete", async () => {
    const handlers = await setupPlugin()
    const refsFlag = `${fakeBin}.emit-references`
    const pageFlag = `${fakeBin}.pagination`
    const page1Path = `${fakeBin}.pagination-page1`
    const page2Path = `${fakeBin}.missing-cursor-page2`
    writeFileSync(refsFlag, "")
    writeFileSync(pageFlag, "")
    writeFileSync(page1Path, JSON.stringify({
      recommendations: [{ skill: { name: "alpha", digest: "d1", path: "/skills/alpha/SKILL.md" } }],
      references: {
        references: [referenceRow(0)],
        total: 3,
        delivered: 1,
        remaining: 2,
        next_cursor: "r1:missing:1",
      },
    }))
    writeFileSync(page2Path, JSON.stringify({
      references: [referenceRow(1)],
      total: 3,
      delivered: 1,
      remaining: 1,
    }))
    try {
      await handlers["session:prompt"]({
        sessionID: "s-links-missing-cursor",
        prompt: { text: "missing-page-cursor-query-unique" },
      })
      const ev = { sessionID: "s-links-missing-cursor", system: [] as { type: string; text: string }[] }
      await handlers["session:context"](ev)
      expect(ev.system).toHaveLength(1)
      const text = ev.system[0].text
      expect(text).toContain("reference scan incomplete")
      expect(text).toContain("Delivered 1 of 3; 2 remain")
      expect(text).toContain("guide-000.md")
      expect(text).not.toContain("guide-001.md")
      expect(text).not.toContain("Delivered all 3 references")
      expect(text).toContain(`'${fakeBin}' references --skill 'alpha' --cursor 'r1:missing:1' --limit 1 --format continuation`)
    } finally {
      unlinkSync(refsFlag)
      unlinkSync(pageFlag)
      unlinkSync(page1Path)
      unlinkSync(page2Path)
    }
  })

  test("the delivery page cap stays explicitly incomplete", async () => {
    const handlers = await setupPlugin()
    const refsFlag = `${fakeBin}.emit-references`
    const pageFlag = `${fakeBin}.pagination`
    const firstPagePath = `${fakeBin}.pagination-page1`
    const pagePaths = Array.from({ length: 7 }, (_, index) => `${fakeBin}.page-p${index + 1}`)
    writeFileSync(refsFlag, "")
    writeFileSync(pageFlag, "")
    writeFileSync(firstPagePath, JSON.stringify({
      recommendations: [{ skill: { name: "alpha", digest: "d1", path: "/skills/alpha/SKILL.md" } }],
      references: {
        references: [referenceRow(0)],
        total: 10,
        delivered: 1,
        remaining: 9,
        next_cursor: "p1",
      },
    }))
    for (let index = 0; index < pagePaths.length; index++) {
      writeFileSync(pagePaths[index], JSON.stringify({
        references: [referenceRow(index + 1)],
        total: 10,
        delivered: 1,
        remaining: 8 - index,
        next_cursor: `p${index + 2}`,
      }))
    }
    try {
      await handlers["session:prompt"]({
        sessionID: "s-links-page-cap",
        prompt: { text: "reference-page-cap-query-unique" },
      })
      const ev = { sessionID: "s-links-page-cap", system: [] as { type: string; text: string }[] }
      await handlers["session:context"](ev)
      expect(ev.system).toHaveLength(1)
      const text = ev.system[0].text
      expect(text).toContain("reference scan incomplete")
      expect(text).toContain("Delivered 8 of 10; 2 remain")
      expect(text).toContain("Maximum 8 reference pages reached")
      expect(text).toContain("--cursor 'p8' --limit 1 --format continuation")
      expect(text).not.toContain("Delivered all 10 references")

      const logged = readUsageEvents().find(
        (event) => event.session_id === "s-links-page-cap" && event.kind === "reference_recommendation",
      )
      expect(logged?.reason).toBe("reference_scan_incomplete")
    } finally {
      unlinkSync(refsFlag)
      unlinkSync(pageFlag)
      unlinkSync(firstPagePath)
      for (const path of pagePaths) unlinkSync(path)
    }
  })

  test("an over-delivered page is rejected instead of completing the link set", async () => {
    const handlers = await setupPlugin()
    const refsFlag = `${fakeBin}.emit-references`
    const pagePath = `${fakeBin}.final-page-budget.json`
    writeFileSync(refsFlag, "")
    writeFileSync(pagePath, JSON.stringify({
      recommendations: [{ skill: { name: "alpha", digest: "d1", path: "/skills/alpha/SKILL.md" } }],
      references: {
        references: [referenceRow(0), referenceRow(1)],
        total: 1,
        delivered: 2,
        remaining: 0,
      },
    }))
    try {
      await handlers["session:prompt"]({
        sessionID: "s-links-over-delivered-page",
        prompt: { text: "over-delivered-page-query-unique" },
      })
      const ev = { sessionID: "s-links-over-delivered-page", system: [] as { type: string; text: string }[] }
      await handlers["session:context"](ev)
      expect(ev.system).toHaveLength(1)
      const text = ev.system[0].text
      expect(text).toContain("reference scan incomplete")
      expect(text).toContain("Delivered 0 of 1; 1 remain")
      expect(text).not.toContain("Delivered all 2 references")
      expect(text).not.toContain("guide-000.md")
      expect(text).not.toContain("guide-001.md")

      const logged = readUsageEvents().find(
        (event) => event.session_id === "s-links-over-delivered-page" && event.kind === "reference_recommendation",
      )
      expect(logged?.reason).toBe("reference_scan_incomplete")
      expect(logged?.references).toMatchObject({ total: 1, delivered: 0, remaining: 1, edges: [] })
    } finally {
      unlinkSync(refsFlag)
      unlinkSync(pagePath)
    }
  })

  test("a truncated original locator never produces a complete-set claim", async () => {
    const handlers = await setupPlugin()
    const refsFlag = `${fakeBin}.emit-references`
    const pagePath = `${fakeBin}.final-page-budget.json`
    const truncated = { ...referenceRow(0), locator_truncated: true }
    writeFileSync(refsFlag, "")
    writeFileSync(pagePath, JSON.stringify({
      recommendations: [{ skill: { name: "alpha", digest: "d1", path: "/skills/alpha/SKILL.md" } }],
      references: { references: [truncated], total: 1, delivered: 1, remaining: 0 },
    }))
    try {
      await handlers["session:prompt"]({
        sessionID: "s-links-truncated-locator",
        prompt: { text: "truncated-locator-query-unique" },
      })
      const ev = { sessionID: "s-links-truncated-locator", system: [] as { type: string; text: string }[] }
      await handlers["session:context"](ev)
      expect(ev.system).toHaveLength(1)
      const text = ev.system[0].text
      expect(text).toContain("reference scan incomplete")
      expect(text).toContain("locator truncated")
      expect(text).toContain("inspect the original Markdown")
      expect(text).not.toContain("Delivered all 1 references")

      const logged = readUsageEvents().find(
        (event) => event.session_id === "s-links-truncated-locator" && event.kind === "reference_recommendation",
      )
      expect(logged?.reason).toBe("reference_scan_incomplete")
    } finally {
      unlinkSync(refsFlag)
      unlinkSync(pagePath)
    }
  })

  test("maximum four-byte locators retain their complete parsed value", async () => {
    const handlers = await setupPlugin()
    const refsFlag = `${fakeBin}.emit-references`
    const pagePath = `${fakeBin}.final-page-budget.json`
    const locator = "💥".repeat(16_384)
    const row = {
      ...referenceRow(0),
      label: "💥".repeat(4_096),
      original_locator: locator,
    }
    writeFileSync(refsFlag, "")
    writeFileSync(pagePath, JSON.stringify({
      recommendations: [{ skill: { name: "alpha", digest: "d1", path: "/skills/alpha/SKILL.md" } }],
      references: { references: [row], total: 1, delivered: 1, remaining: 0 },
    }))
    try {
      await handlers["session:prompt"]({
        sessionID: "s-links-wide-utf8",
        prompt: { text: "wide-utf8-reference-query-unique" },
      })
      const ev = { sessionID: "s-links-wide-utf8", system: [] as { type: string; text: string }[] }
      await handlers["session:context"](ev)
      expect(ev.system).toHaveLength(1)
      expect(ev.system[0].text).toContain(`locator=${JSON.stringify(locator)}`)
      expect(ev.system[0].text).toContain("Delivered all 1 references")
      expect(new TextEncoder().encode(ev.system[0].text).byteLength).toBeLessThanOrEqual(192 * 1024)
    } finally {
      unlinkSync(refsFlag)
      unlinkSync(pagePath)
    }
  })

  test("ordinary Markdown reads parse returned content and deliver the reference", async () => {
    const handlers = await setupPlugin()
    const after = handlers["tool:execute.after"]
    const source = "/tmp/guide.md"
    const markdown = "# Guide\n\n[Guide](guide.md)"
    await after({
      sessionID: "s-links-document",
      tool: "read",
      input: { file_path: source },
      result: markdown,
    })

    expect(readFileSync(`${fakeBin}.references.capture`, "utf8")).toBe(markdown)
    const ev = { sessionID: "s-links-document", system: [] as { type: string; text: string }[] }
    await handlers["session:context"](ev)
    expect(ev.system).toHaveLength(1)
    expect(ev.system[0].text).toContain('locator="guide.md"')

    const logged = readUsageEvents().filter((e) => e.session_id === "s-links-document")
    expect(logged.some((e) => e.kind === "document_read")).toBe(true)
    expect(logged.some((e) => e.kind === "reference_recommendation" && e.emitted === true)).toBe(true)
    expect(JSON.stringify(logged)).not.toContain(source)
  })

  test.each([true, false])("ordinary Markdown continuation reports only a consistent census", async (matchingCensus) => {
    const handlers = await setupPlugin()
    const after = handlers["tool:execute.after"]
    const sessionID = matchingCensus ? "s-links-matching-census" : "s-links-conflicting-census"
    const source = "/tmp/paged-guide.md"
    const markdown = "# Paged guide\n\n" + Array.from({ length: 40 }, (_, index) =>
      `[guide ${index}](guide-${index.toString().padStart(3, "0")}.md)`,
    ).join("\n\n")
    const page1Path = `${fakeBin}.document-page1`
    const page2Path = `${fakeBin}.pagination-page2`
    const census = {
      source_id: "a".repeat(64),
      source_digest: "d".repeat(64),
      eligible_edges: 40,
      distinct_locators: true,
      authored_occurrences: 40,
      complete: true,
    }
    writeFileSync(page1Path, JSON.stringify({
      references: Array.from({ length: 32 }, (_, index) => referenceRow(index, source)),
      total: 40,
      delivered: 32,
      remaining: 8,
      next_cursor: "r1:doc:32",
      sources: [census],
    }))
    writeFileSync(page2Path, JSON.stringify({
      references: Array.from({ length: 8 }, (_, offset) => referenceRow(offset + 32, source)),
      total: 40,
      delivered: 8,
      remaining: 0,
      sources: [matchingCensus ? census : { ...census, source_digest: "e".repeat(64) }],
    }))
    try {
      await after({
        sessionID,
        tool: "read",
        input: { file_path: source },
        result: markdown,
      })

      expect(readFileSync(`${fakeBin}.references.capture`, "utf8")).toBe(markdown)
      const ev = { sessionID, system: [] as { type: string; text: string }[] }
      await handlers["session:context"](ev)
      expect(ev.system).toHaveLength(1)
      for (let index = 0; index < 40; index++) {
        expect(ev.system[0].text).toContain(`guide-${index.toString().padStart(3, "0")}.md`)
      }
      expect(ev.system[0].text).toContain("Delivered all 40 references")
      expect(new TextEncoder().encode(ev.system[0].text).byteLength).toBeLessThanOrEqual(192 * 1024)
      const logged = readUsageEvents().filter(
        (e) => e.session_id === sessionID && e.kind === "reference_recommendation",
      )
      expect(logged).toHaveLength(1)
      expect(logged[0].references).toMatchObject({ total: 40, delivered: 40, remaining: 0 })
      expect(logged[0].references.edges).toHaveLength(40)
      if (matchingCensus) {
        expect(logged[0].references.sources).toEqual([census])
        expect(logged[0].references.distinct_locators).toBe(true)
      } else {
        expect(logged[0].references).not.toHaveProperty("sources")
        expect(logged[0].references).not.toHaveProperty("distinct_locators")
      }
    } finally {
      unlinkSync(page1Path)
      unlinkSync(page2Path)
    }
  })

  test("skill-load delivery drains every direct-reference continuation page", async () => {
    const handlers = await setupPlugin()
    const after = handlers["tool:execute.after"]
    const detectFlag = `${fakeBin}.detect-events`
    const refsFlag = `${fakeBin}.emit-references`
    const page1Path = `${fakeBin}.related-page1`
    const page2Path = `${fakeBin}.pagination-page2`
    const source = "/tmp/alpha/SKILL.md"
    writeFileSync(detectFlag, "")
    writeFileSync(refsFlag, "")
    writeFileSync(page1Path, JSON.stringify({
      recommendations: [],
      references: {
        references: Array.from({ length: 32 }, (_, index) => referenceRow(index, source)),
        total: 40,
        delivered: 32,
        remaining: 8,
        next_cursor: "r1:skill:32",
      },
    }))
    writeFileSync(page2Path, JSON.stringify({
      references: Array.from({ length: 8 }, (_, offset) => referenceRow(offset + 32, source)),
      total: 40,
      delivered: 8,
      remaining: 0,
    }))
    try {
      await after({
        sessionID: "s-links-skill-load-pages",
        tool: "Skill",
        input: { skill: "alpha" },
        result: "loaded",
      })
      const ev = { sessionID: "s-links-skill-load-pages", system: [] as { type: string; text: string }[] }
      await handlers["session:context"](ev)
      expect(ev.system).toHaveLength(1)
      for (let index = 0; index < 40; index++) {
        expect(ev.system[0].text).toContain(`guide-${index.toString().padStart(3, "0")}.md`)
      }
      expect(ev.system[0].text).toContain("Delivered all 40 references")
      expect(new TextEncoder().encode(ev.system[0].text).byteLength).toBeLessThanOrEqual(192 * 1024)
      const logged = readUsageEvents().filter(
        (e) => e.session_id === "s-links-skill-load-pages" && e.kind === "reference_recommendation",
      )
      expect(logged).toHaveLength(1)
      expect(logged[0].trigger).toBe("skill_load")
      expect(logged[0].references).toMatchObject({ total: 40, delivered: 40, remaining: 0 })
      expect(logged[0].references.edges).toHaveLength(40)
    } finally {
      unlinkSync(detectFlag)
      unlinkSync(refsFlag)
      unlinkSync(page1Path)
      unlinkSync(page2Path)
    }
  })

  test("load candidate budget does not suppress direct references for later skills", async () => {
    const handlers = await setupPlugin()
    const after = handlers["tool:execute.after"]
    const detectManyFlag = `${fakeBin}.detect-many`
    writeFileSync(detectManyFlag, "")
    try {
      await after({
        sessionID: "s-links-load-budget",
        tool: "Skill",
        input: { skill: "budget-0" },
        result: "loaded",
      })
      expect(readFileSync(`${fakeBin}.references.args`, "utf8")).toContain("budget-8")
      const ev = { sessionID: "s-links-load-budget", system: [] as { type: string; text: string }[] }
      await handlers["session:context"](ev)
      expect(ev.system.some((entry) => entry.text.includes('locator="guide.md"'))).toBe(true)
      expect(readUsageEvents().some(
        (e) => e.session_id === "s-links-load-budget" && e.kind === "reference_recommendation" && e.trigger === "skill_load",
      )).toBe(true)
    } finally {
      unlinkSync(detectManyFlag)
    }
  })

  test("context drain shares the byte bound across queued skill loads", async () => {
    const handlers = await setupPlugin()
    const after = handlers["tool:execute.after"]
    const context = handlers["session:context"]
    const detectManyFlag = `${fakeBin}.detect-many`
    const refsFlag = `${fakeBin}.emit-references`
    const largePath = `${fakeBin}.related-large`
    const oversizedPath = `${fakeBin}.oversized-references`
    const references = {
      references: Array.from({ length: 8 }, (_, index) => ({
        ...referenceRow(index),
        original_locator: `/${"x".repeat(14_000)}/${index}.md`,
      })),
      total: 8,
      delivered: 8,
      remaining: 0,
    }
    const page = {
      recommendations: [
        { name: "dep-one", digest: "dd1", path: "/skills/dep-one/SKILL.md", kind: "dependency" },
      ],
      references,
    }
    writeFileSync(detectManyFlag, "")
    writeFileSync(refsFlag, "")
    writeFileSync(largePath, JSON.stringify(page))
    writeFileSync(oversizedPath, JSON.stringify(references))
    try {
      await after({
        sessionID: "s-links-combined-context",
        tool: "Skill",
        input: { skill: "budget-0" },
        result: "loaded",
      })

      let deferredNoticeSeen = false
      for (let turn = 0; turn < 8; turn++) {
        const ev = { sessionID: "s-links-combined-context", system: [] as { type: string; text: string }[] }
        await context(ev)
        const injectedBytes = ev.system.reduce(
          (sum, entry) => sum + new TextEncoder().encode(entry.text).byteLength,
          0,
        )
        expect(injectedBytes).toBeLessThanOrEqual(192 * 1024)
        deferredNoticeSeen ||= ev.system.some((entry) => entry.text.includes("delivery will continue"))
      }
      expect(deferredNoticeSeen).toBe(true)
      const logged = readUsageEvents().filter(
        (event) => event.session_id === "s-links-combined-context" && event.kind === "reference_recommendation",
      )
      expect(logged).toHaveLength(8)
      expect(logged.every((event) => event.emitted === true)).toBe(true)
    } finally {
      unlinkSync(detectManyFlag)
      unlinkSync(refsFlag)
      unlinkSync(largePath)
      unlinkSync(oversizedPath)
    }
  })
})

// NOSTATE contract (#225 C03): SKILL_GRAPH_HOOK_NOSTATE suppresses
// RETAINED state — dedup sets and event emission — but the pending
// queue is transient transport, not retained state. Under NOSTATE an
// attributable session must STILL receive injections (dedup bypassed,
// so repeats re-inject), while emit() stays a no-op. NOSTATE is read
// at module load, so this runs in a subprocess with a stubbed
// @opencode/plugin resolution.
describe("NOSTATE injection transport (#225 C03)", () => {
  test("NOSTATE delivers injections, bypasses dedup, records no events", () => {
    const dir = mktemp("sg-nostate-")
    const plugDir = join(dir, "node_modules", "@opencode", "plugin")
    mkdirSync(plugDir, { recursive: true })
    writeFileSync(
      join(plugDir, "package.json"),
      JSON.stringify({ name: "@opencode/plugin", version: "0.0.0", type: "module", main: "index.js", exports: { ".": "./index.js" } }),
    )
    writeFileSync(
      join(plugDir, "index.js"),
      "export const Plugin = { define: (c) => c }\n",
    )
    copyFileSync(
      join(import.meta.dir, "opencode-plugin.ts"),
      join(dir, "opencode-plugin.ts"),
    )
    writeFileSync(
      join(dir, "driver.ts"),
      `
const plugin = (await import("./opencode-plugin.ts")).default
const handlers = {}
const ctx = {
  session: { hook: async (n, f) => { handlers["session:" + n] = f } },
  tool: { hook: async (n, f) => { handlers["tool:" + n] = f } },
}
await plugin.setup(ctx)
const drain = async (sid) => {
  const ev = { sessionID: sid, system: [] }
  await handlers["session:context"](ev)
  return ev.system.length
}
// Two IDENTICAL prompts: with dedup bypassed under NOSTATE, both
// must queue and both must inject.
await handlers["session:prompt"]({ sessionID: "s-ns", prompt: { text: "nostate-inject-1" } })
const first = await drain("s-ns")
await handlers["session:prompt"]({ sessionID: "s-ns", prompt: { text: "nostate-inject-1" } })
const second = await drain("s-ns")
console.log(JSON.stringify({ first, second }))
`,
    )
    const logPath = join(dir, "events.jsonl")
    const proc = Bun.spawnSync({
      cmd: [process.execPath, join(dir, "driver.ts")],
      cwd: dir,
      env: {
        ...process.env,
        SKILL_GRAPH_HOOK_NOSTATE: "1",
        SKILL_GRAPH_BIN: fakeBin,
        SKILL_GRAPH_EVENT_LOG: logPath,
      },
      stdout: "pipe",
      stderr: "pipe",
    })
    expect(proc.exitCode).toBe(0)
    const lines = proc.stdout.toString().trim().split("\n")
    const out = JSON.parse(lines[lines.length - 1])
    // Injection transport works under NOSTATE for attributable
    // sessions — the old contract disabled queue+context entirely.
    expect(out.first).toBe(1)
    // Dedup is bypassed: the identical repeat re-injected.
    expect(out.second).toBe(1)
    // emit() is a no-op under NOSTATE: no event log is written.
    let log = ""
    try { log = readFileSync(logPath, "utf8") } catch {}
    expect(log).not.toContain('"recommendation"')
  })
})

// ------------------------------------------------------------------
// Property / boundary tests for the input-bounding internals (#225
// re-review). The budgets are contracts: work must be O(budget), not
// O(input). Proxy traps make the *amount of iteration* observable —
// a test that only checks output would pass even if the walk scanned
// the whole hostile input.
// ------------------------------------------------------------------

// Deterministic PRNG (mulberry32) — property tests must be
// reproducible; no external dep.
function mulberry32(seed: number) {
  let a = seed >>> 0
  return () => {
    a |= 0; a = (a + 0x6d2b79f5) | 0
    let t = Math.imul(a ^ (a >>> 15), 1 | a)
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

describe("input-bounding properties (#225)", () => {
  test("resultText stops iterating primitives at the node budget", () => {
    // A flat array of primitives: the OLD walk counted only objects,
    // so `walked` never moved and every element was visited. The
    // iterator trap counts actual next() calls — the contract is
    // O(MAX_INPUT_NODES), not O(array length).
    let iters = 0
    const src = new Array(200_000).fill("x")
    const proxy = new Proxy(src, {
      get(t, p) {
        if (p === Symbol.iterator) {
          // [Symbol.iterator]() must return an ITERATOR OBJECT whose
          // next() we wrap — returning a bare function makes for..of
          // throw (and resultText's catch would vacuously pass).
          return () => {
            const it = t[Symbol.iterator]()
            return {
              next: () => {
                iters++
                return it.next()
              },
            }
          }
        }
        return (t as unknown as Record<PropertyKey, unknown>)[p]
      },
    })
    resultText({ content: proxy })
    // Lower bound proves the walk actually iterated (a broken proxy
    // would vacuously satisfy the upper bound with iters == 0).
    expect(iters).toBeGreaterThan(100)
    expect(iters).toBeLessThanOrEqual(MAX_INPUT_NODES + 16)
  })

  test("boundJsonValue does not enumerate all keys of a huge object", () => {
    // Object.keys() materialized every key before the node budget
    // applied. for..in + early break must bound getOwnPropertyDescriptor
    // calls — the observable cost of enumeration.
    let gopd = 0
    const KEYS = 50_000
    const keys = Array.from({ length: KEYS }, (_, i) => `k${i}`)
    const proxy = new Proxy(
      {},
      {
        getPrototypeOf: () => Object.prototype,
        ownKeys: () => keys,
        getOwnPropertyDescriptor: () => {
          gopd++
          return { enumerable: true, configurable: true, value: 1 }
        },
        get: () => 1,
      },
    )
    const r = boundJsonValue(proxy, 0, { nodes: 0, strBytes: 0 })
    expect(r).toBe(BOUND_FAIL)
    // Enumeration must stop at the node budget: ~8192 keys × (for-in
    // gOPD + hasOwnProperty gOPD) — nowhere near the 50k-key object.
    // Object.keys() would have paid ~50k gOPD calls up front.
    expect(gopd).toBeGreaterThan(1_000)
    expect(gopd).toBeLessThan(40_000)
  })

  test("boundJsonValue reads array length exactly once", () => {
    // A Proxy get trap answering differently per read must not let the
    // allocation bound and the iteration bound diverge (#225 r5): the
    // first read passes the length check, a second read would see a
    // huge value. The implementation must read `length` ONCE and use
    // that value for both the cap check and the loop.
    let lengthReads = 0
    let indexReads = 0
    const backing = [11, 22, 33]
    const proxy = new Proxy(backing, {
      get(t, p, recv) {
        if (p === "length") {
          lengthReads++
          // First read: small (passes the bound). Any later read:
          // absurdly large — a second read would size `new Array()`
          // or the loop far beyond the checked bound.
          return lengthReads === 1 ? 3 : 100_000_000
        }
        if (typeof p === "string" && /^\d+$/.test(p)) indexReads++
        return Reflect.get(t, p, recv)
      },
    })
    const r = boundJsonValue(proxy, 0, { nodes: 0, strBytes: 0 })
    expect(lengthReads).toBe(1)
    expect(r).toEqual([11, 22, 33])
    expect(indexReads).toBe(3)
  })

  test("boundJsonValue rejects over-budget array length before indexing", () => {
    // length > MAX_INPUT_NODES must fail at the length check — the
    // element get trap must never fire (no O(len) work, no allocation
    // sized by the hostile value).
    let indexReads = 0
    const proxy = new Proxy([1, 2, 3], {
      get(t, p, recv) {
        if (typeof p === "string" && /^\d+$/.test(p)) indexReads++
        if (p === "length") return MAX_INPUT_NODES + 1
        return Reflect.get(t, p, recv)
      },
    })
    const r = boundJsonValue(proxy, 0, { nodes: 0, strBytes: 0 })
    expect(r).toBe(BOUND_FAIL)
    expect(indexReads).toBe(0)
  })

  test("boundJsonValue rejects over-budget key counts", () => {
    const big: Record<string, number> = {}
    for (let i = 0; i < MAX_INPUT_NODES + 1; i++) big[`k${i}`] = i
    const st = { nodes: 0, strBytes: 0 }
    const r = boundJsonValue(big, 0, st)
    expect(r).toBe(BOUND_FAIL)
  })

  test("boundJsonValue bounds INHERITED enumerable keys too (#225 r9)", () => {
    // for..in yields enumerable props from the prototype chain; the
    // proto check admits Object.prototype itself, so a polluted
    // Object.prototype could otherwise force unbounded enumeration —
    // hasOwnProperty-skipped keys consumed no budget before.
    const proto = Object.prototype as Record<string, unknown>
    const saved: Record<string, unknown> = {}
    for (let i = 0; i < MAX_INPUT_NODES + 10; i++) {
      const k = `inh${i}`
      saved[k] = proto[k]
      Object.defineProperty(proto, k, { value: i, enumerable: true, configurable: true, writable: true })
    }
    try {
      const st = { nodes: 0, strBytes: 0 }
      const r = boundJsonValue({ own: 1 }, 0, st)
      expect(r).toBe(BOUND_FAIL)
    } finally {
      for (const k of Object.keys(saved)) delete proto[k]
    }
  })

  test("boundJsonValue clones in-budget JSON faithfully", () => {
    const input = {
      a: [1, "two", null, true, { b: { c: [3.5] } }],
      d: "x".repeat(100),
    }
    const st = { nodes: 0, strBytes: 0 }
    const r = boundJsonValue(input, 0, st)
    expect(r).toEqual(input)
    expect(st.nodes).toBeGreaterThan(0)
  })

  test("boundJsonValue preserves __proto__ as an own data property", () => {
    // JSON.parse creates "__proto__" as an own enumerable data
    // property; a plain `out[k] = c` clone would hit the prototype
    // setter and lose the key or mutate the clone's prototype (#225 r6).
    const input = JSON.parse('{"__proto__":{"polluted":true},"ok":1}') as Record<string, unknown>
    const st = { nodes: 0, strBytes: 0 }
    const r = boundJsonValue(input, 0, st) as Record<string, unknown>
    expect(Object.prototype.hasOwnProperty.call(r, "__proto__")).toBe(true)
    expect((r as any).__proto__).toEqual({ polluted: true })
    expect(Object.getPrototypeOf(r)).toBe(Object.prototype)
    expect(({} as any).polluted).toBeUndefined()
  })

  test("boundJsonValue rejects non-JSON and oversized strings", () => {
    const st = () => ({ nodes: 0, strBytes: 0 })
    expect(boundJsonValue(undefined, 0, st())).toBe(BOUND_FAIL)
    expect(boundJsonValue(() => {}, 0, st())).toBe(BOUND_FAIL)
    expect(boundJsonValue("x".repeat(2 * 1024 * 1024), 0, st())).toBe(BOUND_FAIL)
    // Deep nesting beyond MAX_INPUT_DEPTH fails.
    let deep: unknown = 1
    for (let i = 0; i < 100; i++) deep = { v: deep }
    expect(boundJsonValue(deep, 0, st())).toBe(BOUND_FAIL)
  })

  test("utf8Slice never exceeds budget and never splits code points", () => {
    const rand = mulberry32(0x225)
    const alphabet = ["a", "é", "あ", "😀", "x".repeat(3)]
    for (let i = 0; i < 500; i++) {
      const len = Math.floor(rand() * 200)
      let s = ""
      for (let j = 0; j < len; j++) s += alphabet[Math.floor(rand() * alphabet.length)]
      const budget = Math.floor(rand() * 300)
      const out = utf8Slice(s, budget)
      expect(Buffer.byteLength(out, "utf8")).toBeLessThanOrEqual(budget)
      expect(s.startsWith(out)).toBe(true)
      // Output must be valid UTF-8 by construction (string) and a
      // strict prefix — code points are never split because for..of
      // iterates them whole.
    }
  })

  test("resultText output is always within the byte budget", () => {
    const rand = mulberry32(0x226)
    const mk = (depth: number): unknown => {
      if (depth <= 0) return rand() < 0.5 ? "t".repeat(Math.floor(rand() * 5000)) : rand()
      const kind = rand()
      if (kind < 0.4) return { text: "x".repeat(Math.floor(rand() * 3000)), content: mk(depth - 1) }
      if (kind < 0.7) return { output: Array.from({ length: Math.floor(rand() * 20) }, () => mk(depth - 1)) }
      return { content: Array.from({ length: Math.floor(rand() * 10) }, () => ({ text: "y".repeat(Math.floor(rand() * 2000)) })) }
    }
    for (let i = 0; i < 200; i++) {
      const out = resultText(mk(4))
      expect(Buffer.byteLength(out, "utf8")).toBeLessThanOrEqual(64 * 1024 + 64)
    }
    // String input path.
    expect(Buffer.byteLength(resultText("z".repeat(1_000_000)), "utf8")).toBeLessThanOrEqual(64 * 1024)
  })

  test("safeSessionID property: contract holds for arbitrary inputs", () => {
    const rand = mulberry32(0x227)
    const pieces = ["a", "Z", "0", "-", ".", "_", "!", "?", " ", "/", "\n", "é", "\u0000"]
    const seen = new Map<string, string>()
    for (let i = 0; i < 2000; i++) {
      const len = Math.floor(rand() * 300)
      let raw = ""
      for (let j = 0; j < len; j++) raw += pieces[Math.floor(rand() * pieces.length)]
      const out = safeSessionID(raw)
      // Contract: ≤128 chars, deterministic. Idempotency is NOT a
      // contract (#225 r5): injectivity and idempotency are mutually
      // exclusive for a charset-lossy map.
      expect(out.length).toBeLessThanOrEqual(128)
      expect(safeSessionID(raw)).toBe(out)
      // Charset: output is "" or [A-Za-z0-9._-] only — canonical
      // passthrough and "<head>-<32hex>" transform shapes share the
      // same safe alphabet.
      if (out !== "") expect(/^[A-Za-z0-9._-]+$/.test(out)).toBe(true)
      // Distinct raws that survive sanitization distinctly must not
      // collapse — hash suffixes make collisions cryptographically
      // improbable; assert on a sample basis.
      if (i < 500) seen.set(raw, out)
    }
    const outs = [...seen.values()]
    expect(new Set(outs).size).toBe(outs.length)
  })
})

// Session working-directory propagation (#388): the plugin runs inside
// the long-lived `opencode serve` process whose cwd is arbitrary, so
// every spawned skill-graph child must get the SESSION's directory via
// Bun.spawn `cwd` — the same roots the CLI would resolve if run in the
// project dir (shell-hook parity). Sources, in order: the session
// record's location.directory (ctx.session.get), then this plugin
// instance's ctx.location.directory, then inherit (pre-#388 floor).
describe("session directory propagation to spawned children (#388)", () => {
  const childCwd = (sub: string) =>
    readFileSync(`${fakeBin}.${sub}.cwd`, "utf8").trim()

  function setupWithLocation(locationDir: string | undefined, sessionGet?: (input: any) => Promise<unknown>) {
    const { handlers, ctx } = captureCtx()
    if (locationDir !== undefined) (ctx as any).location = { directory: locationDir }
    if (sessionGet) (ctx.session as any).get = sessionGet
    return (plugin as any).setup(ctx).then(() => handlers)
  }

  test("recommend spawns with the session record's directory as cwd", async () => {
    const projDir = join(testDir, "proj-session")
    const locDir = join(testDir, "proj-location")
    mkdirSync(projDir, { recursive: true })
    mkdirSync(locDir, { recursive: true })
    const handlers = await setupWithLocation(locDir, async (input: any) => {
      expect(input.sessionID).toBe("s-cwd-1")
      return { location: { directory: projDir } }
    })
    await handlers["session:prompt"]({
      sessionID: "s-cwd-1",
      prompt: { text: "cwd-propagation-recommend-1" },
    })
    // The session record wins over the plugin instance's location.
    expect(childCwd("recommend")).toBe(projDir)
  })

  test("recommend falls back to ctx.location.directory without session.get", async () => {
    const locDir = join(testDir, "proj-fallback")
    mkdirSync(locDir, { recursive: true })
    const handlers = await setupWithLocation(locDir)
    await handlers["session:prompt"]({
      sessionID: "s-cwd-2",
      prompt: { text: "cwd-propagation-fallback-1" },
    })
    expect(childCwd("recommend")).toBe(locDir)
  })

  test("an invalid session directory falls back to the location directory", async () => {
    const locDir = join(testDir, "proj-invalid")
    mkdirSync(locDir, { recursive: true })
    const handlers = await setupWithLocation(locDir, async () => ({
      location: { directory: "relative/not-absolute" },
    }))
    await handlers["session:prompt"]({
      sessionID: "s-cwd-3",
      prompt: { text: "cwd-propagation-invalid-1" },
    })
    expect(childCwd("recommend")).toBe(locDir)
  })

  test("detect and related spawns receive the same session directory", async () => {
    const projDir = join(testDir, "proj-detect")
    mkdirSync(projDir, { recursive: true })
    const handlers = await setupWithLocation(undefined, async () => ({
      location: { directory: projDir },
    }))
    const flag = `${fakeBin}.detect-events`
    writeFileSync(flag, "")
    try {
      await handlers["tool:execute.after"]({
        sessionID: "s-cwd-4",
        tool: "skill",
        input: {},
        result: "ok",
      })
    } finally {
      unlinkSync(flag)
    }
    expect(childCwd("detect")).toBe(projDir)
    // The fake detect emitted a file_read skill_load for "alpha", so
    // the related lookup ran in the same session directory.
    expect(childCwd("related")).toBe(projDir)
  })

  test("a session.get failure falls back instead of failing the hook", async () => {
    const locDir = join(testDir, "proj-throw")
    mkdirSync(locDir, { recursive: true })
    const handlers = await setupWithLocation(locDir, async () => {
      throw new Error("host api unavailable")
    })
    await handlers["session:prompt"]({
      sessionID: "s-cwd-5",
      prompt: { text: "cwd-propagation-throw-1" },
    })
    expect(childCwd("recommend")).toBe(locDir)
  })
})


describe("resolveSkillGraphBin — CLI resolution order (#398)", () => {
  const savedBin = process.env.SKILL_GRAPH_BIN
  const savedPath = process.env.PATH
  afterEach(() => {
    if (savedBin === undefined) delete process.env.SKILL_GRAPH_BIN
    else process.env.SKILL_GRAPH_BIN = savedBin
    process.env.PATH = savedPath
  })

  test("SKILL_GRAPH_BIN env wins over every other source", () => {
    process.env.SKILL_GRAPH_BIN = "/nonexistent/custom-bin"
    process.env.PATH = testDir
    expect(resolveSkillGraphBin()).toBe("/nonexistent/custom-bin")
    expect(resolveSkillGraphBin(join(testDir, "plugin", "index.ts"))).toBe(
      "/nonexistent/custom-bin",
    )
  })

  test("a skill-graph on PATH is preferred over the npm package", () => {
    delete process.env.SKILL_GRAPH_BIN
    process.env.PATH = testDir // contains the executable fakeBin
    expect(resolveSkillGraphBin()).toBe(fakeBin)
  })

  test("the @rebuildup/skill-graph dependency resolves the host platform binary", () => {
    delete process.env.SKILL_GRAPH_BIN
    const emptyPath = mktemp("sg-empty-path-")
    process.env.PATH = emptyPath
    // Fake install tree: plugin package + meta package + the platform
    // package matching THIS host, laid out exactly as npm installs
    // them under one node_modules.
    const nm = mktemp("sg-nm-")
    const suffix = `${process.platform}-${process.arch}`
    const metaDir = join(nm, "node_modules", "@rebuildup", "skill-graph")
    const platDir = join(
      nm,
      "node_modules",
      "@rebuildup",
      `skill-graph-${suffix}`,
    )
    mkdirSync(metaDir, { recursive: true })
    mkdirSync(join(platDir, "bin"), { recursive: true })
    writeFileSync(
      join(metaDir, "package.json"),
      JSON.stringify({
        name: "@rebuildup/skill-graph",
        version: "0.0.0-test",
        optionalDependencies: {
          [`@rebuildup/skill-graph-${suffix}`]: "0.0.0-test",
          "@rebuildup/skill-graph-other-arch": "0.0.0-test",
        },
      }),
    )
    writeFileSync(join(platDir, "package.json"), JSON.stringify({ name: `@rebuildup/skill-graph-${suffix}` }))
    const platBin = join(platDir, "bin", "skill-graph")
    writeFileSync(platBin, "#!/bin/sh\nexit 0\n")
    chmodSync(platBin, 0o755)
    // A foreign-platform decoy that must NOT be picked.
    const foreignDir = join(nm, "node_modules", "@rebuildup", "skill-graph-other-arch")
    mkdirSync(join(foreignDir, "bin"), { recursive: true })
    writeFileSync(join(foreignDir, "package.json"), "{}")
    writeFileSync(join(foreignDir, "bin", "skill-graph"), "x")

    const pluginFile = join(nm, "node_modules", "@rebuildup", "skill-graph-opencode", "index.ts")
    mkdirSync(join(nm, "node_modules", "@rebuildup", "skill-graph-opencode"), { recursive: true })
    writeFileSync(pluginFile, "// fixture\n")
    expect(resolveSkillGraphBin(pluginFile)).toBe(platBin)
  })

  test("a PATH binary older than the installed package yields to the version-aligned one", () => {
    // An older CLI does not understand this plugin's arguments, and the
    // plugin fails open on the non-zero exit — silently. The binary of
    // the package the plugin was installed alongside is the one that can
    // serve it.
    delete process.env.SKILL_GRAPH_BIN
    const oldDir = mktemp("sg-old-path-")
    const oldBin = join(oldDir, "skill-graph")
    writeFileSync(oldBin, "#!/bin/sh\necho 'skill-graph 0.6.0'\n")
    chmodSync(oldBin, 0o755)
    process.env.PATH = oldDir
    const nm = mktemp("sg-nm-old-")
    const suffix = `${process.platform}-${process.arch}`
    const metaDir = join(nm, "node_modules", "@rebuildup", "skill-graph")
    const platDir = join(nm, "node_modules", "@rebuildup", `skill-graph-${suffix}`)
    mkdirSync(metaDir, { recursive: true })
    mkdirSync(join(platDir, "bin"), { recursive: true })
    writeFileSync(
      join(metaDir, "package.json"),
      JSON.stringify({
        name: "@rebuildup/skill-graph",
        version: "1.0.0",
        optionalDependencies: { [`@rebuildup/skill-graph-${suffix}`]: "1.0.0" },
      }),
    )
    writeFileSync(join(platDir, "package.json"), "{}")
    const platBin = join(platDir, "bin", "skill-graph")
    writeFileSync(platBin, "#!/bin/sh\nexit 0\n")
    chmodSync(platBin, 0o755)
    const pluginFile = join(nm, "node_modules", "@rebuildup", "skill-graph-opencode", "index.ts")
    mkdirSync(join(nm, "node_modules", "@rebuildup", "skill-graph-opencode"), { recursive: true })
    writeFileSync(pluginFile, "// fixture\n")
    expect(resolveSkillGraphBin(pluginFile)).toBe(platBin)
  })

  test("a PATH binary of the same version as the package still wins", () => {
    delete process.env.SKILL_GRAPH_BIN
    const sameDir = mktemp("sg-same-path-")
    const sameBin = join(sameDir, "skill-graph")
    writeFileSync(sameBin, "#!/bin/sh\necho 'skill-graph 1.0.0'\n")
    chmodSync(sameBin, 0o755)
    process.env.PATH = sameDir
    const nm = mktemp("sg-nm-same-")
    const suffix = `${process.platform}-${process.arch}`
    const metaDir = join(nm, "node_modules", "@rebuildup", "skill-graph")
    const platDir = join(nm, "node_modules", "@rebuildup", `skill-graph-${suffix}`)
    mkdirSync(metaDir, { recursive: true })
    mkdirSync(join(platDir, "bin"), { recursive: true })
    writeFileSync(
      join(metaDir, "package.json"),
      JSON.stringify({
        name: "@rebuildup/skill-graph",
        version: "1.0.0",
        optionalDependencies: { [`@rebuildup/skill-graph-${suffix}`]: "1.0.0" },
      }),
    )
    writeFileSync(join(platDir, "package.json"), "{}")
    const platBin = join(platDir, "bin", "skill-graph")
    writeFileSync(platBin, "#!/bin/sh\nexit 0\n")
    chmodSync(platBin, 0o755)
    const pluginFile = join(nm, "node_modules", "@rebuildup", "skill-graph-opencode", "index.ts")
    mkdirSync(join(nm, "node_modules", "@rebuildup", "skill-graph-opencode"), { recursive: true })
    writeFileSync(pluginFile, "// fixture\n")
    expect(resolveSkillGraphBin(pluginFile)).toBe(sameBin)
  })

  test("no env, no PATH hit, no npm package falls back to bare skill-graph", () => {
    delete process.env.SKILL_GRAPH_BIN
    process.env.PATH = mktemp("sg-empty-path-")
    const orphan = join(mktemp("sg-orphan-"), "index.ts")
    writeFileSync(orphan, "// fixture\n")
    expect(resolveSkillGraphBin(orphan)).toBe("skill-graph")
  })
})

// #433: Bun.spawn throws synchronously on ENOENT/EACCES (e.g. the
// resolved SKILL_GRAPH_BIN vanished). The fail-open contract means the
// hook resolves normally and simply delivers no injection — a throwing
// spawn must not reject the session:prompt handler.
describe("spawn failure fails open (#433)", () => {
  test("missing SKILL_GRAPH_BIN yields no injection and no rejection", () => {
    const dir = mktemp("sg-spawnfail-")
    const plugDir = join(dir, "node_modules", "@opencode", "plugin")
    mkdirSync(plugDir, { recursive: true })
    writeFileSync(
      join(plugDir, "package.json"),
      JSON.stringify({ name: "@opencode/plugin", version: "0.0.0", type: "module", main: "index.js", exports: { ".": "./index.js" } }),
    )
    writeFileSync(
      join(plugDir, "index.js"),
      "export const Plugin = { define: (c) => c }\n",
    )
    copyFileSync(
      join(import.meta.dir, "opencode-plugin.ts"),
      join(dir, "opencode-plugin.ts"),
    )
    writeFileSync(
      join(dir, "driver.ts"),
      `
const plugin = (await import("./opencode-plugin.ts")).default
const handlers = {}
const ctx = {
  session: { hook: async (n, f) => { handlers["session:" + n] = f } },
  tool: { hook: async (n, f) => { handlers["tool:" + n] = f } },
}
await plugin.setup(ctx)
let rejected = false
try {
  await handlers["session:prompt"]({ sessionID: "s-spawnfail", prompt: { text: "spawn-fail-open-1" } })
} catch {
  rejected = true
}
const ev = { sessionID: "s-spawnfail", system: [] }
await handlers["session:context"](ev)
console.log(JSON.stringify({ rejected, injected: ev.system.length }))
`,
    )
    const proc = Bun.spawnSync({
      cmd: [process.execPath, join(dir, "driver.ts")],
      cwd: dir,
      env: {
        ...process.env,
        // A path that cannot exec: Bun.spawn throws synchronously.
        SKILL_GRAPH_BIN: join(dir, "does-not-exist"),
        SKILL_GRAPH_EVENT_LOG: join(dir, "events.jsonl"),
      },
      stdout: "pipe",
      stderr: "pipe",
    })
    expect(proc.exitCode).toBe(0)
    const lines = proc.stdout.toString().trim().split("\n")
    const out = JSON.parse(lines[lines.length - 1])
    expect(out.rejected).toBe(false)
    expect(out.injected).toBe(0)
  })
})

// #434: validSkillName must stay in parity with parser::valid_skill_name
// (src/parser.rs) — including the `--` rejection the first mirror
// missed.
describe("validSkillName — parity with parser::valid_skill_name", () => {
  test("accepts lowercase alnum and single hyphens", () => {
    expect(validSkillName("alpha")).toBe(true)
    expect(validSkillName("a1-b2")).toBe(true)
    expect(validSkillName("x")).toBe(true)
  })
  test("rejects empty, overlong, uppercase, and non-charset names", () => {
    expect(validSkillName("")).toBe(false)
    expect(validSkillName("A")).toBe(false)
    expect(validSkillName("a_b")).toBe(false)
    expect(validSkillName("x".repeat(65))).toBe(false)
  })
  test("rejects leading/trailing/double hyphens", () => {
    expect(validSkillName("-a")).toBe(false)
    expect(validSkillName("a-")).toBe(false)
    expect(validSkillName("a--b")).toBe(false)
  })
})

// #498: the kind→wording table is implemented twice — once in the Rust
// hook (src/hook.rs, enum kinds) and once here (string kinds). ADR-0008
// mandates parity; assert both source tables carry identical pairs so a
// one-sided wording change fails CI.
describe("load-rec kind→wording — parity with hook.rs", () => {
  const kindOf = (rust: string) => rust[0].toLowerCase() + rust.slice(1)
  test("plugin and Rust hook emit identical wording per kind", () => {
    const pluginSrc = readFileSync(join(import.meta.dir, "opencode-plugin.ts"), "utf8")
    const hookSrc = readFileSync(join(import.meta.dir, "..", "hook.rs"), "utf8")
    const pluginPairs = [...pluginSrc.matchAll(
      /\["(dependency|conditional|related)", "([^"]+)"\]/g,
    )].map((m) => `${m[1]}=${m[2]}`)
    const hookPairs = [...hookSrc.matchAll(
      /LoadRecommendationKind::(Dependency|Conditional|Related),\s*"([^"]+)"/g,
    )].map((m) => `${kindOf(m[1])}=${m[2]}`)
    expect(pluginPairs.sort()).toEqual(hookPairs.sort())
    expect(pluginPairs.length).toBe(3)
  })
})

// #339/#506 regression: the pre-handoff acquireProc released a slot
// (runningProcs--) and THEN woke a waiter whose continuation incremented
// the count later — a synchronous newcomer could grab the freed slot in
// between and push concurrency past MAX_CONCURRENT_PROCS. The slot is
// now handed off directly, so a newcomer must queue behind the woken
// waiter instead of slipping in.
describe("acquireProc — concurrency cap and waiter handoff", () => {
  const tick = () => new Promise((r) => setTimeout(r, 0))
  const resolved = <T>(p: Promise<T>) => {
    let done = false
    p.then(() => { done = true })
    return () => done
  }

  test("a newcomer cannot steal a slot that is being handed to a waiter", async () => {
    const held = await Promise.all(
      Array.from({ length: MAX_CONCURRENT_PROCS }, () => acquireProc()),
    )
    expect(held.every((r) => typeof r === "function")).toBe(true)
    try {
      const waiter = acquireProc()
      const waiterDone = resolved(waiter)
      // Release one slot and IMMEDIATELY call acquireProc in the same
      // synchronous window — before the event loop runs any microtask.
      // Old impl: release() decremented runningProcs first, so this
      // newcomer saw a free slot and resolved while the woken waiter's
      // increment was still queued (overshoot). New impl: the slot is
      // handed to the waiter with the count unchanged, so the newcomer
      // must queue.
      held[0]!()
      const newcomer = acquireProc()
      const newcomerDone = resolved(newcomer)
      await tick()
      await tick()
      expect(waiterDone()).toBe(true)
      expect(newcomerDone()).toBe(false)

      const waiterRelease = await waiter
      waiterRelease!()
      await tick()
      expect(newcomerDone()).toBe(true)
      ;(await newcomer)!()
    } finally {
      for (const r of held.slice(1)) r?.()
    }
    // Drain: newcomer release already ran; ensure the pool is empty.
    await tick()
  })

  test("waiter queue saturates at MAX_PROC_WAITERS and recovers after release", async () => {
    const held = await Promise.all(
      Array.from({ length: MAX_CONCURRENT_PROCS }, () => acquireProc()),
    )
    try {
      const waiters = Array.from({ length: MAX_PROC_WAITERS }, () => acquireProc())
      await tick()
      // Queue full: the next acquire fails open with null.
      expect(await acquireProc()).toBeNull()
      // Release everything: slots drain through the FIFO waiter queue
      // MAX_CONCURRENT_PROCS at a time — each granted release must run
      // before the next batch of waiters can resolve.
      for (const r of held) r?.()
      for (let i = 0; i < waiters.length; i += MAX_CONCURRENT_PROCS) {
        const batch = await Promise.all(
          waiters.slice(i, i + MAX_CONCURRENT_PROCS),
        )
        for (const r of batch) r?.()
      }
      await tick()
      const probe = await acquireProc()
      expect(typeof probe).toBe("function")
      probe!()
    } finally {
      for (const r of held) r?.()
    }
  })
})
