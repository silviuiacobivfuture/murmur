// Carries out what the Human sets and runs from murmur: the model, the effort and the
// commands of this Claude. It runs inside of Claude Code, so nothing is typed anywhere.
// `murmur hook drive` brings the orders, one line of JSON each, and ends by itself if this
// Claude is no agent of murmur. `murmur hook driven` takes what came of them.

const MURMUR = 'murmur'
/** How often it looks for news to tell, and how long it waits to connect again. */
const BEAT = 5_000
/** The list of commands changes seldom. */
const LIST_EVERY = 12
/** A command without a text that starts no turn in this time has nothing to say. */
const SILENT = 20_000
const EFFORTS = ['low', 'medium', 'high', 'xhigh', 'max']

/** The stream of the running `murmur hook drive`, and its Claude session. */
let child
let connected = ''
let isKeeping = false
/** What the Human chose in murmur. */
let chosen = { agent: {}, subagents: {}, each: {} }
/** What Claude Code itself uses, and the model that it had when the Human chose. */
let own = {}
let basis = ''
let isDropped = false
/** What running subagents use, by ID. */
let others = {}
/** Commands that wait for the answer of a turn, oldest first. */
let waiting = []
/** The command that murmur asked for and that did not begin yet. */
let asked
let turns = 0
let told = ''
let beats = 0
let commands = []
/** Turns that ended and that murmur does not know yet. */
let finished = []
const MOST_FINISHED = 100
/** What the last request of this conversation was answered over. */
let lastRequest

/** The numbers of Claude's API, under murmur's names. */
const tokensOf = (usage) => ({
  input: usage.input_tokens,
  output: usage.output_tokens,
  cache_read: usage.cache_read_input_tokens,
  cache_write: usage.cache_creation_input_tokens,
})

/** How much of the plan and of the context is used, and what Claude Code estimates that
 * the conversation cost. Nothing is worked out here, and what is not known is left out. */
async function used($) {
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

const tuneOf = (model, effort) => ({
  ...(model ? { model } : {}),
  ...(EFFORTS.includes(effort) ? { effort } : {}),
})
const isSet = (tune) => Boolean(tune && (tune.model || tune.effort))

/** What a request of the main loop or of a subagent is sent with. */
function choice(agent) {
  if (!agent) return chosen.agent ?? {}
  return { ...chosen.subagents, ...chosen.each?.[agent] }
}

async function state($) {
  const model = await $.session.model()
  own = { ...own, ...tuneOf(model) }
  if (isSet(chosen.agent) && basis && model !== basis) {
    // Somebody chose another one in the terminal. The last word counts.
    drop()
  }
  basis = model
  if (beats % LIST_EVERY === 0) {
    const all = await $.command.list()
    commands = all.map(({ name, description, source }) => ({
      name,
      description: description ?? '',
      source,
    }))
  }
  beats += 1
  return { own, commands, subagents: others, ...(await used($)) }
}

function drop() {
  if (!isSet(chosen.agent)) return
  chosen = { ...chosen, agent: {} }
  isDropped = true
}

/** Tells murmur, which then shows it. Nothing of this Claude depends on it. Returns whether
 * murmur has it. */
async function say($, what) {
  const stdin = JSON.stringify(what)
  const env = await $.process.hookEnv()
  for (let attempt = 0; attempt < 3; attempt += 1) {
    try {
      const { exitCode } = await $.process.run([MURMUR, 'hook', 'driven'], {
        stdin,
        env,
        timeoutMs: 10_000,
      })
      if (exitCode === 0) return true
    } catch {
      // The same as another code.
    }
    await $.clock.sleep(BEAT)
  }
  return false
}

const ran = ($, session, id, how) => say($, { session_id: session, ran: { id, ...how } })

async function run($, session, order) {
  const mine = { id: order.id, session, command: order.command, turns, isMoved: false }
  asked = mine
  let done
  try {
    // It waits until the turn is over.
    done = await $.command.run({ command: order.command, args: order.words })
  } catch (error) {
    const how = mine.isMoved ? { how: 'moved' } : { how: 'failed', why: String(error?.message ?? error) }
    return ran($, session, order.id, how)
  } finally {
    if (asked === mine) asked = undefined
  }
  if (mine.isMoved) return ran($, session, order.id, { how: 'moved' })
  if (done?.text !== undefined) {
    return ran($, session, order.id, { how: 'done', text: done.text })
  }
  if (mine.answer !== undefined) {
    return ran($, session, order.id, { how: 'done', text: mine.answer })
  }
  waiting.push(mine)
  await ran($, session, order.id, { how: 'works' })
  await $.clock.sleep(SILENT)
  if (waiting.includes(mine) && turns === mine.turns) {
    waiting = waiting.filter((one) => one !== mine)
    await ran($, session, order.id, { how: 'done', text: '' })
  }
}

/** One after the other, so that each answer belongs to its command. */
let last = Promise.resolve()

async function obey($, session, line) {
  let order
  try {
    order = JSON.parse(line)
  } catch {
    return
  }
  if (order.order === 'tune') {
    chosen = { agent: order.agent ?? {}, subagents: order.subagents ?? {}, each: order.each ?? {} }
    isDropped = false
    return
  }
  if (order.order !== 'run') return
  last = last.then(async () => {
    if ((await $.session.id()) !== session) {
      return ran($, session, order.id, { how: 'moved' })
    }
    return run($, session, order)
  })
  last = last.catch(() => undefined)
}

/** Returns how it ended: 'nobody' if this Claude is no agent, or 'lost'. */
async function listen($) {
  const session = await $.session.id()
  beats = 0
  const input = JSON.stringify({ session_id: session, ...(await state($)) })
  const env = await $.process.hookEnv()
  let rest = ''
  let isHeard = false
  try {
    child = $.process.spawn({ argv: [MURMUR, 'hook', 'drive'], env, input })
    for (;;) {
      const piece = await child.next()
      if (piece.done) {
        return piece.value?.code === 0 && !isHeard ? 'nobody' : 'lost'
      }
      if (piece.value.stream !== 'stdout') continue
      const lines = (rest + piece.value.text).split('\n')
      rest = lines.pop()
      for (const line of lines) {
        isHeard = true
        connected = session
        await obey($, session, line)
      }
    }
  } catch {
    return 'lost'
  } finally {
    child = undefined
    connected = ''
  }
}

/** Stays connected while this Claude is an agent, also after murmur started again. */
async function keep($) {
  if (isKeeping) return
  isKeeping = true
  try {
    for (let tries = 0; tries < 60; tries += 1) {
      const began = await $.clock.now()
      const ended = await listen($)
      if (ended === 'nobody') return
      if ((await $.clock.now()) - began > 60_000) tries = 0
      await $.clock.sleep(BEAT)
    }
  } catch {
    // The next turn begins it again.
  } finally {
    isKeeping = false
  }
}

async function beat($) {
  if (!connected) return
  const session = await $.session.id()
  if (session !== connected) {
    // Another conversation was opened in the terminal. Nothing meant for the old one may
    // run in it.
    await child?.return?.()
    return
  }
  const now = await state($)
  const text = JSON.stringify(now)
  if (text === told && !isDropped && finished.length === 0) return
  told = text
  const dropped = isDropped
  isDropped = false
  const turnsNow = finished
  finished = []
  const isHeard = await say($, { session_id: session, tell: { ...now, dropped, turns: turnsNow } })
  // murmur counts each turn once, so it may hear of one again.
  if (!isHeard) finished = [...turnsNow, ...finished].slice(-MOST_FINISHED)
}

export function register(on) {
  on('session.start', async ($, e, next) => {
    const started = await next(e)
    void keep($)
    $.clock.every(BEAT, () => void beat($).catch(() => undefined))
    return started
  })

  on('turn.start', async ($, e, next) => {
    if (e.agentId === undefined) turns += 1
    return next(e)
  })

  on('turn.step', async function* ($, e, next) {
    const tune = choice(e.agentId)
    if (e.agentId === undefined) {
      own = { ...own, ...tuneOf(undefined, e.effort) }
    } else {
      others = { ...others, [e.agentId]: tuneOf(tune.model ?? e.model, tune.effort ?? e.effort) }
    }
    const step = yield* next(isSet(tune) ? { ...e, ...tune } : e)
    if (e.agentId === undefined && step?.usage) {
      // What it wrote is not in this request.
      lastRequest = { tokens: { ...tokensOf(step.usage), output: 0 }, model: step.usage.model }
    }
    return step
  })

  on('turn.complete', async ($, e, next) => {
    const done = await next(e)
    const turn = {
      id: e.agentId === undefined ? e.turnId : `${e.turnId} ${e.agentId}`,
      subagent: e.agentId !== undefined,
      ...(e.usage ? { model: e.usage.model, tokens: tokensOf(e.usage) } : {}),
    }
    finished = [...finished, turn].slice(-MOST_FINISHED)
    if (e.agentId !== undefined) {
      const { [e.agentId]: _, ...rest } = others
      others = rest
      return done
    }
    const text = done?.text ?? ''
    if (asked?.hasBegun && turns > asked.turns) asked.answer = text
    const mine = waiting.filter((one) => turns > one.turns)
    waiting = waiting.filter((one) => !mine.includes(one))
    for (const one of mine) void ran($, one.session, one.id, { how: 'done', text })
    void keep($)
    return done
  })

  on('command.run', async ($, e, next) => {
    const isMine = e.origin?.kind === 'plugin' && asked && asked.command === e.command
    if (isMine && !asked.hasBegun) {
      // It waited until now. The conversation can be another one since.
      if ((await $.session.id()) !== asked.session) {
        asked.isMoved = true
        return { text: 'murmur did not run this. It was for the conversation before.' }
      }
      asked.hasBegun = true
      asked.turns = turns
      return next(e)
    }
    const done = await next(e)
    if (e.command === 'effort') drop()
    return done
  })
}
