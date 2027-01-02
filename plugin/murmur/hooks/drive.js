// Carries out what the Human sets and runs from murmur: the model, the effort and the
// commands of this Claude. It runs inside of Claude Code, so nothing is typed anywhere.
// `murmur hook drive` brings the orders, one line of JSON each, and ends by itself if this
// Claude is no agent of murmur. `murmur hook driven` takes what came of them.

import { account, look, tokensOf, tuneOf, used } from './told.js'

const MURMUR = 'murmur'
/** How often it looks for news to tell, and how long it waits to connect again. */
const BEAT = 5_000
/** The list of commands changes seldom. */
const LIST_EVERY = 12
const LOOK_EVERY = 3
/** A command without a text that starts no turn in this time has nothing to say. */
const SILENT = 20_000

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
/** When Claude answered last. The use of the plan is from then. */
let answered
/** The MCP servers, plugins and tools as they were looked up last. */
let parts
/** A turn of the main conversation runs. */
let isBusy = false
/** A new conversation begins, so that another session is no surprise. */
let isMoving = false
/** `murmur hook driven` ends like this if murmur does not want it. */
const REFUSED = 3
/** How often the start of a new conversation is tried while no turn runs. */
const TRIES = 5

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
  // A server that was turned on or off is to be seen soon.
  if (beats % LOOK_EVERY === 0) parts = await look($)
  beats += 1
  return { own, commands, subagents: others, ...(parts ? { parts } : {}), ...(await used($, lastRequest)), ...(await account($, answered)) }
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

/** What came of a new conversation. Returns 'done', 'refused' or 'lost'. */
async function freshed($, session, what) {
  const env = await $.process.hookEnv()
  const stdin = JSON.stringify({ session_id: session, freshed: what })
  for (let attempt = 0; attempt < TRIES; attempt += 1) {
    try {
      const { exitCode } = await $.process.run([MURMUR, 'hook', 'driven'], { stdin, env, timeoutMs: 10_000 })
      if (exitCode === 0) return 'done'
      if (exitCode === REFUSED) return 'refused'
    } catch {
      // The same as another code.
    }
    await $.clock.sleep(BEAT)
  }
  return 'lost'
}

const FIRST_WORDS = `The Human began a new conversation for you with murmur. You are the same agent as before, with the same name, roles, tasks and notes. If you have open work in murmur, look at it and go on. If you have none, answer in one short sentence and wait.`

/** Begins a new conversation, and takes the agent along. murmur is asked just before: an
 * order that does not count any more would leave the agent behind. */
async function begin($, session, { id, words }) {
  let why = ''
  for (let tries = 0; tries < TRIES; ) {
    while (isBusy) await $.clock.sleep(1_000)
    if ((await $.session.id()) !== session) return
    if (tries === 0 && (await freshed($, session, { id })) !== 'done') return
    isMoving = true
    try {
      const { id: to, skip } = await $.session.load({ messages: [] })
      if (to && to !== session) {
        lastRequest = undefined
        others = {}
        waiting = []
        const taken = await freshed($, session, { id, to })
        // Connects again, now with the new conversation.
        await child?.return?.()
        if (taken === 'done') {
          void keep($)
          await $.prompt.submit({ text: words || FIRST_WORDS })
        }
        return
      }
      why = String(skip ?? 'Claude Code stayed in the conversation')
    } catch (error) {
      why = String(error?.message ?? error)
    } finally {
      isMoving = false
    }
    tries += 1
    await $.clock.sleep(1_000)
  }
  await freshed($, session, { id, why: why || 'Claude Code gave no reason' })
}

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
  if (order.order === 'fresh') {
    last = last.then(() => begin($, session, order)).catch(() => undefined)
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
  if (!connected || isMoving) return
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
    if (e.agentId === undefined) {
      turns += 1
      isBusy = true
    }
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
    if (step?.usage) answered = await $.clock.now()
    if (e.agentId === undefined && step?.usage) {
      // What it wrote is not in this request.
      lastRequest = { tokens: { ...tokensOf(step.usage), output: 0 }, model: step.usage.model }
    }
    return step
  })

  on('turn.complete', async ($, e, next) => {
    const done = await next(e)
    if (e.agentId === undefined) isBusy = false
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
