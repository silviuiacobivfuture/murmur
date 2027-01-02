// The words of the log, and its times by the clock of the computer.

const PARTS_OF_LOG = {
  murmur: 'murmur', connections: 'Connections', nets: 'Nets', files: 'Files', clipboard: 'Clipboard', messages: 'Messages', agents: 'Agents', tasks: 'Tasks',
  rooms: 'Rooms', login: 'Login', screens: 'Screens', notices: 'Notices', update: 'Updates', machine: 'Machines', other: 'Other',
};
const SEVERITIES = [
  ['error', 'Only errors', 'Something did not work.'],
  ['warning', 'Warnings and errors', 'Also what can become a problem.'],
  ['info', 'Everything', 'Also what murmur did.'],
  ['detail', 'With details', 'Also each step. This is a lot.'],
];
const TIMES = [
  ['hour', 'Last hour', null, HOUR], ['day', 'Last 24 hours', null, DAY], ['week', 'Last 7 days', null, 7 * DAY], ['all', 'All', 'murmur keeps the newest records of each machine.', 0],
];
// An icon, its colour and the word, so that nothing depends on the colour.
const LEVELS = {
  error: ['X_CIRCLE', 'bad', 'Error'], warning: ['WARNING', 'warn', 'Warning'], info: ['CHECK_CIRCLE', 'faint', 'Information'], detail: ['CIRCLE_DASHED', 'faint', 'Detail'],
};
const levelOf = (level) => LEVELS[level] || LEVELS.info;
const partOfLog = (part) => PARTS_OF_LOG[part] || PARTS_OF_LOG.other;
const NOT_KNOWN = 'Not known';

const secondOf = (millis) => `${two(new Date(millis).getHours())}:${two(new Date(millis).getMinutes())}:${two(new Date(millis).getSeconds())}`;
const minuteOf = (millis) => secondOf(millis).slice(0, 5);
const isToday = (millis) => new Date(millis).toDateString() === new Date(now()).toDateString();
const dayOf = (millis) => `${new Date(millis).getDate()} ${MONTHS[new Date(millis).getMonth()]}`;
// The time alone if it was today.
const timeOf = (millis) => (isToday(millis) ? minuteOf(millis) : `${dayOf(millis)}, ${minuteOf(millis)}`);

const percentOf = (tenths) => `${Math.round(tenths / 10)} %`;
const degrees = (tenths) => `${Math.round(tenths / 10)} °C`;

// Each value is one line, so that no record can look like another one.
// What an agent needs to look for the cause. Nothing is in it that the log has not.
function forAgent({ record, machine, at: when }) {
  return [
    'This is one record of the log of murmur. Find the cause.',
    `Machine: ${machine}`,
    `Time: ${new Date(when).toISOString()}`,
    `Severity: ${levelOf(record.level)[2]}. Part: ${partOfLog(record.part)}.${record.code ? ` Code: ${record.code}.` : ''}`,
    `What: ${oneLine(record.text, 1000)}${record.times > 1 ? ` (${record.times} times)` : ''}`,
    `Why: ${record.why ? oneLine(record.why, 1000) : NOT_KNOWN}`,
    record.fix && `What to do: ${oneLine(record.fix, 1000)}`,
    record.peer && `Other machine: ${oneLine(record.peer, 1000)}`,
    record.about && `Same case: ${oneLine(record.about, 1000)}`,
    `The murmur tool \`logs\` shows more, and \`system\` shows how the machines are.${record.code ? ` \`murmur explain ${oneLine(record.code, 1000)}\` explains the code.` : ''}`,
  ].filter(Boolean).join('\n');
}
