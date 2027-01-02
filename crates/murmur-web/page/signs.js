// The sign of each kind of request: an icon and a small picture with it, so that the
// Human knows what is asked before they read it. The window has the same in `signs.rs`,
// which a test compares.

const SIGNS = {
  claude: ['ROBOT', 'agent'],
  question: ['CHAT_TEXT', 'agent'],
  command: ['TERMINAL_WINDOW', 'warn'],
  file: ['PENCIL_SIMPLE', 'warn'],
  web: ['GLOBE', 'warn'],
  tool: ['WRENCH', 'warn'],
  message: ['PAPER_PLANE_RIGHT', 'accent'],
  change: ['HAND_PALM', 'warn'],
  // What can go wrong with a task, by the names of `Risk`.
  money: ['COINS', 'bad'],
  private_data: ['EYE', 'bad'],
  access: ['KEY', 'bad'],
  no_way_back: ['WARNING', 'bad'],
  allow: ['SHIELD_CHECK', 'warn'],
  finish: ['CHECK_SQUARE', 'good'],
  refused: ['X_CIRCLE', 'bad'],
  lead: ['CROWN', 'warn'],
  versions: ['ARROWS_CLOCKWISE', 'accent'],
  text: ['CLIPBOARD_TEXT', 'accent'],
  // Somebody asks for an agent, or to come into a room.
  person: ['USER', 'guest'],
};
const TOOL_SIGNS = { Bash: 'command', Write: 'file', Edit: 'file', WebFetch: 'web', WebSearch: 'web' };
const signOfAsk = ({ permission }) => (!permission ? 'claude' : Object.hasOwn(TOOL_SIGNS, permission.tool) ? TOOL_SIGNS[permission.tool] : 'tool');
const signOfChange = ({ change }) => (change && change.change === 'run' ? 'command' : 'change');
// What can go wrong says more than that it waits.
const signOfTask = ({ task: { place }, wish }) => (wish === 'refused' ? wish : (place && SIGNS[place.careful] && place.careful) || (wish === 'allow' ? wish : 'finish'));
function signOf(what) {
  const { kind, item } = what;
  if (kind === 'dialog') return signOfAsk(askOf(item));
  if (kind === 'change') return signOfChange(what.change);
  if (kind === 'task') return signOfTask(what);
  return { approval: 'message', answer: 'message', leaderless: 'lead', update: 'versions', context: 'text', wish: 'person', knock: 'person', net_answer: 'person', limit: 'change', rule: 'change' }[kind] || kind;
}

// An icon on a field in its colour. The words beside it say the same.
const picture = (glyph, tone) => h('span', { class: `sign ${tone}`, 'aria-hidden': 'true' }, icon(glyph, 20, tone));
const signPicture = (kind) => picture(...SIGNS[kind]);
