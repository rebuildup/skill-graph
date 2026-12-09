import assert from "node:assert/strict"
import { createHash } from "node:crypto"
import { readFileSync, readdirSync, statSync } from "node:fs"
import { createRequire } from "node:module"
import { resolve } from "node:path"
import { fileURLToPath } from "node:url"

const [binaryArg, sdkPrefixArg] = process.argv.slice(2)
assert(binaryArg && sdkPrefixArg, "usage: node scripts/verify/frozen-mcp.mjs BINARY SDK_NPM_PREFIX")
const binary = resolve(binaryArg)
const sdkRequire = createRequire(resolve(sdkPrefixArg, "package.json"))
const { Client } = sdkRequire("@modelcontextprotocol/sdk/client/index.js")
const { StdioClientTransport } = sdkRequire("@modelcontextprotocol/sdk/client/stdio.js")
const repo = resolve(fileURLToPath(new URL("..", import.meta.url)))
const roots = [resolve(repo, "fixtures/skills")]
// The candidate's version comes from the source: the frozen server has to
// report the version it was cut for, whatever that version is.
const candidateVersion = readFileSync(resolve(repo, "Cargo.toml"), "utf8")
  .match(/^version\s*=\s*"([^"]+)"/m)?.[1]
assert(candidateVersion, "Cargo.toml version missing")
const client = new Client({ name: "skill-graph-frozen-proof", version: candidateVersion })
const transport = new StdioClientTransport({
  command: binary,
  args: ["mcp"],
  cwd: repo,
  env: { ...process.env, SKILL_GRAPH_HOOK_NOSTATE: "1" },
})

function treeDigest(directory) {
  const hash = createHash("sha256")
  const visit = (current) => {
    for (const entry of readdirSync(current).sort()) {
      const path = resolve(current, entry)
      const relative = path.slice(directory.length + 1)
      if (statSync(path).isDirectory()) {
        hash.update(`dir\0${relative}\0`)
        visit(path)
      } else {
        hash.update(`file\0${relative}\0`)
        hash.update(readFileSync(path))
      }
    }
  }
  visit(directory)
  return hash.digest("hex")
}

function structured(result, label) {
  assert.notEqual(result.isError, true, `${label} returned an MCP tool error`)
  if (result.structuredContent && typeof result.structuredContent === "object") {
    return result.structuredContent
  }
  const text = result.content?.find((part) => part.type === "text")?.text
  assert.equal(typeof text, "string", `${label} returned no structured or text result`)
  return JSON.parse(text)
}

try {
  const before = treeDigest(roots[0])
  await client.connect(transport)
  const server = client.getServerVersion()
  assert.equal(server?.name, "skill-graph")
  assert.equal(server?.version, candidateVersion)

  const listed = await client.listTools()
  const tools = listed.tools ?? []
  assert.deepEqual(tools.map((tool) => tool.name), ["recommend", "references", "discover", "resolve"])
  assert(tools.every((tool) => tool.annotations?.readOnlyHint === true))
  assert(tools.every((tool) => tool.annotations?.destructiveHint === false))

  const discovered = structured(await client.callTool({
    name: "discover",
    arguments: { roots },
  }), "discover")
  assert(discovered.skills.some((skill) => skill.name === "alpha-skill"))

  const recommended = structured(await client.callTool({
    name: "recommend",
    arguments: { query: "alpha skill", roots, max: 3, reference_limit: 1 },
  }), "recommend")
  assert(recommended.recommendations.some((entry) => entry.skill.name === "alpha-skill"))
  assert(Array.isArray(recommended.references.references))

  let cursor
  let delivered = 0
  let total
  do {
    const args = { skills: ["alpha-skill"], roots, limit: 1 }
    if (cursor) args.cursor = cursor
    const { references: page } = structured(await client.callTool({ name: "references", arguments: args }), "references")
    assert(Number.isSafeInteger(page?.total), "references must return a page envelope")
    total ??= page.total
    assert.equal(page.total, total)
    assert.equal(page.references.length, page.delivered)
    delivered += page.references.length
    cursor = page.next_cursor ?? undefined
  } while (cursor)
  assert.equal(delivered, total)
  assert(total >= 2, "fixture must exercise MCP continuation")

  const resolved = structured(await client.callTool({
    name: "resolve",
    arguments: { target: "alpha-skill", roots },
  }), "resolve")
  assert.equal(resolved.kind, "name")
  assert.deepEqual(resolved.skills.map((skill) => skill.name), ["alpha-skill"])

  const invalidRoot = structured(await client.callTool({
    name: "discover",
    arguments: { roots: [resolve(repo, "missing-proof-root")] },
  }), "invalid-root discover")
  assert.equal(invalidRoot.skills.length, 0)
  assert(invalidRoot.errors.length > 0, "invalid roots must remain scoped and report diagnostics")
  const recovered = structured(await client.callTool({
    name: "discover",
    arguments: { roots },
  }), "post-error discover")
  assert(recovered.skills.some((skill) => skill.name === "alpha-skill"))
  assert.equal(treeDigest(roots[0]), before, "MCP tools must not modify their skill roots")
  process.stdout.write("PASS official MCP SDK initialize/list + 4 tools + continuation/root error recovery\n")
} finally {
  await client.close()
}
