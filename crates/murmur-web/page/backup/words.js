// What the screens say about a backup and about a lost machine, as titles with lines. The
// terminal and the window have the same words, see `backup_words.rs` of murmur-proto.

const NOT_IN_BACKUP = [
  'The key of this machine. A computer with the backup gets a new one, so nobody can pretend to be this machine.',
  'Phones and browsers that signed in, and what other machines may do here. You allow that again.',
  'Hotkeys, notifications, and the look of the window. Set them again.',
  'Automatic backups. Turn them on again.',
  'The log of murmur itself, which `murmur logs` shows.',
  'Your Claude Code conversations. They are files of Claude Code.',
];

const THIEF_READS = [
  'All messages, clips and files that were on it until now, if the disk is not encrypted.',
  'The keys of your Plane accounts that murmur had there. Make new ones in Plane.',
  'What checks your murmur password and your PIN. Choose new ones, since a short one can be guessed.',
  'Copies of backups on it. Nobody can open them without the password of the backup.',
];

const FATES = {
  stays: 'is on this machine and stays as it is',
  back: 'comes back from the backup',
  from_others: 'comes from your other machine',
  invite: 'belongs to somebody else: ask for a new invitation',
};

const filled = (all) => all.filter(([, lines]) => lines.length);

// What is in it, in one sentence.
function hasWords({ rooms: all, plane, files = null }) {
  const own = all.filter((room) => room.is_own);
  const entries = own.reduce((sum, room) => sum + room.entries, 0);
  return `It has ${plural(own.length, 'room', 'rooms')}, ${plural(entries, 'log entry', 'log entries')}, ${plural(plane, 'Plane account', 'Plane accounts')} and ${files === null ? 'no files' : plural(files, 'file', 'files')}.`;
}

// How the automatic ones are.
const stateOfBackups = ({ auto, folder, last = null, copied = [], not_copied: missing = [] }) => [
  `Folder: ${folder}`,
  auto.on && (last === null ? 'There is none yet.' : `Last one: ${exact(last)}`),
  copied.length > 0 && `The newest one is also on ${copied.join(', ')}.`,
  missing.length > 0 && `Not on ${missing.join(', ')} yet. It goes there when they are on.`,
].filter(Boolean);

function previewWords({ has, bytes, rooms: fates, replaces, no_folder: away }, isThrough) {
  const roomWords = (room, index) => {
    const fate = isThrough && fates[index] === 'back' ? 'from_others' : fates[index];
    const agents = room.agents.length ? ` Agents: ${room.agents.map(({ name }) => name).join(', ')}.` : '';
    return `${room.name} (newest entry ${exact(room.newest)}) ${FATES[fate]}.${agents}`;
  };
  return filled([
    ['What is in the backup', [`Made: ${exact(has.at)} on ${has.machine}`, `By murmur ${has.version} on ${has.system}`, `Size: ${size(bytes)}. ${hasWords(has)}`, `Your machines at that time: ${has.machines.join(', ')}`]],
    ['Rooms', has.rooms.map(roomWords)],
    ['What it replaces on this machine', replaces],
    ['Agents that stay away, because their folder is not here', away.map(({ name, folder }) => `${name}: ${folder}`)],
    ['What it cannot bring back', [
      isThrough ? 'Nothing of the rooms: your other machines have what is newer.' : `Everything that is newer than ${exact(has.at)}.`,
      ...((has.files ?? null) === null ? ['Files that only the lost machine had. They are not in this backup.'] : []),
      ...NOT_IN_BACKUP,
    ]],
  ]);
}

// What is left to do afterwards.
const restoredWords = ({ before, waiting, invite, no_folder: away, still }, isAlone) => [
  before && `The state from before is in ${before}.`,
  waiting.length > 0 && `These rooms come when one of their machines is on: ${waiting.join(', ')}.`,
  invite.length > 0 && `These rooms belong to somebody else: ${invite.join(', ')}. Ask for a new invitation.`,
  ...away.map(({ name, folder }) => `The agent ${name} stays away, because ${folder} is not on this computer. Open its project here, then run \`/murmur\` in Claude Code.`),
  still && `${still} is still one of your machines. If it is gone, run \`murmur machines lost ${still}\`.`,
  isAlone && 'The murmur password is the one from the time of the backup. If a machine was lost, change it now.',
].filter(Boolean);

const lostWords = ({ machine, online, rooms: all, only_there: only, leads, serves_page: serves, plane, backups }) => filled([
  ['What happens', [
    `${machine} leaves ${plural(all.length, 'room', 'rooms')} and is not one of your machines any more.`,
    online && `${machine} is on now. Are you sure that it is lost?`,
    serves && 'It serves the web page. Another machine takes that over.',
    ...leads.map((lead) => `The lead ${lead} runs there. A new one is needed.`),
  ].filter(Boolean)],
  ['What only that machine has', [only.length > 0 && `These rooms: ${only.join(', ')}`, plane && 'The key of a Plane account'].filter(Boolean)],
  ['Backups of it on this machine', backups.map(({ at, file }) => `${exact(at)}: ${file}`)],
  ['What somebody who has it can still read', THIEF_READS],
]);

const told = (all) => all.map(([title, lines]) => h('div', { key: title, class: 'lines' }, h('h3', { class: 'medium' }, title), lines.map((line) => note(line))));
