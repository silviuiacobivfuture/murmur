// What a Claude tells murmur about itself: what it used, with which kind of account it is
// logged in, and what it has beside its conversation. What is not known is left out.

export const EFFORTS = ['low', 'medium', 'high', 'xhigh', 'max']

/** The numbers of Claude's API, under murmur's names. */
export const tokensOf = (usage) => ({
  input: usage.input_tokens,
  output: usage.output_tokens,
  cache_read: usage.cache_read_input_tokens,
  cache_write: usage.cache_creation_input_tokens,
})

/** How much of the plan and of the context is used, and what Claude Code estimates that
 * the conversation cost. Nothing is worked out here, and what is not known is left out. */
export async function used($, lastRequest) {
  let usage
  try {
    usage = await $.session.usage()
  } catch {
    // A version that does not know it.
    return {}
  }
  const plan = (usage.rateLimits ?? []).map(({ kind, percentUsed, resetsAt }) => {
    const resets = Date.parse(resetsAt ?? '')
    return {
      kind,
      percent: Math.max(0, Math.floor(percentUsed)),
      ...(resets > 0 ? { resets } : {}),
    }
  })
  const window = usage.context?.window
  // After the context was made smaller, nobody knows it until the next answer.
  const isKnown = usage.context?.tokens !== undefined && lastRequest
  const context = {
    ...(isKnown ? lastRequest : {}),
    ...(window > 0 ? { window: Math.floor(window) } : {}),
  }
  const { usd, hasUnknownPrice } = usage.cost ?? {}
  const cost = { micros: Math.round(usd * 1_000_000), unsure: hasUnknownPrice === true }
  return { plan, context, ...(usd >= 0 ? { cost } : {}) }
}

export const tuneOf = (model, effort) => ({
  ...(model ? { model } : {}),
  ...(EFFORTS.includes(effort) ? { effort } : {}),
})

/** With which kind of account it is logged in. murmur keeps no name and no address. */
export async function account($, answered) {
  // Claude Code can keep it from plugins. That is its decision, and murmur asks nowhere else.
  const { kind, accountId } = await read(() => $.session.identity(), {})
  if (!kind && !answered) return {}
  return { account: { kind: kind ?? '', ...(accountId ? { id: accountId } : {}), ...(answered ? { answered } : {}) } }
}

/** One that this version does not know is left out. */
async function read(ask, otherwise = undefined) {
  try {
    return (await ask()) ?? otherwise
  } catch {
    return otherwise
  }
}

/** What this Claude has beside its conversation. */
export async function look($) {
  const servers = await read(async () => (await $.state.get({ plugin: 'engine', key: 'servers' }))?.value)
  // Without the list nobody knows whether it has none.
  if (!servers) return undefined
  const plugins = await read(async () => (await $.state.get({ plugin: 'engine', key: 'plugins' }))?.value, [])
  const mode = await read(async () => (await $.state.get({ plugin: 'engine', key: 'mode' }))?.value, '')
  const version = (await read(() => $.session.version()))?.version ?? ''
  const tools = {}
  for (const { name } of await read(() => $.tool.list(), [])) {
    const [, server, tool] = /^mcp__(.+?)__(.+)$/.exec(name) ?? []
    if (server) (tools[server] ??= []).push(tool)
  }
  const plain = ({ name, scope, state: how }) => ({ name, scope: scope ?? '', state: how ?? '' })
  return { version: String(version), mode: String(mode), servers: servers.map(plain), plugins: plugins.map(plain), tools }
}
