// The words, the sign and the colour of a room that two people control. What another
// machine sent is only ever shown as text.

// `user-check` of Phosphor Icons (MIT License), made as in tools/assets.py. It is only here,
// because the page needs it only for shared rooms. Nothing else has this sign.
ICONS.USER_CHECK = 'm144 158q14-10 23-25t9-33q0-14-5-26-6-13-15-22t-22-15q-12-5-26-5t-26 5q-13 6-22 15t-14 22q-6 12-6 26 0 18 9 33t23 25q-16 5-29.5 14.5t-24.5 22.5q-1 1-1.5 2t-.5 3q0 3 2.5 5.5t5.5 2.5q2 0 3.5-1t2.5-2q8-9 16-16 10-7 19.5-11.5t20.5-7.5q11-2 22-2t22 2q11 3 20.5 7.5t19.5 11.5q8 7 16 16 1 1 2.5 2t3.5 1q3 0 5.5-2.5t2.5-5.5q0-2-.5-3t-1.5-2q-11-13-24.5-22.5t-29.5-14.5zm-88-58q0-11 4-20 4-10 11-17t17-11q9-4 20-4t20 4q10 4 17 11t11 17q4 9 4 20t-4 20q-4 10-11 17t-17 11q-9 4-20 4t-20-4q-10-4-17-11t-11-17q-4-9-4-20zm198 34l-32 32q-2 1-3 1.5t-3 .5-3-.5-3-1.5l-16-16q-1-2-1.5-3t-.5-3q0-3 2.5-5.5t5.5-2.5q2 0 3 .5t3 1.5l10 11 26-27q2-1 3-1.5t3-.5q3 0 5.5 2.5t2.5 5.5q0 2-.5 3t-1.5 3z';
const SIGN = 'USER_CHECK';
const sign = (pixels = 18) => icon(SIGN, pixels, 'shared');

const LEVELS = ['view', 'answer', 'full'];
const LEVEL_NAMES = { view: 'View only', answer: 'View and answer', full: 'Full access' };
// For the line on top of the owner's room, and for that on top of a borrowed one.
const MAY = { view: 'can view', answer: 'can view and answer', full: 'has full access' };
const YOU_MAY = { view: 'You can only view', answer: 'You can answer', full: 'Full access' };
const levelAt = (level) => LEVELS.indexOf(level);

// The latest name that a person has. Without one there is still somebody.
const personOf = (human) => (human ? oneLine(human, 64) : 'another person');

// By the clock that counts, which is that of the owner's machine.
const lengthOf = (millis) => (millis < MINUTE ? 'under a minute' : span(now() - millis));
const leftOf = (until, clock) => `${lengthOf(until - clock)} left`;

// 22:40 today, and with the day if it is another one.
function endOfAccess(until) {
  const [date, today] = [new Date(until), new Date(now())];
  const time = `${two(date.getHours())}:${two(date.getMinutes())}`;
  return date.toDateString() === today.toDateString() ? time : `${DAYS[date.getDay()]} ${date.getDate()} ${MONTHS[date.getMonth()]}, ${time}`;
}

const ASKS = {
  start_unasked: 'Start an agent',
  looser_policy: 'Make a policy less strict',
  remove_agent: 'Remove an agent',
};

// Why an owner's machine refused a guest: what, why and what to do.
function refusalWords(refused, { human, room_name: room }) {
  const who = personOf(human);
  if (refused === 'expired') {
    return { code: 'share.expired', message: `your access to the room ${room} of ${who} is over`, why: 'the time that it was given for has ended', fix: `ask ${who} for access again` };
  }
  if (refused === 'other_machine') {
    return { code: 'share.other_machine', message: 'your access does not count on that machine', why: `${who} gave access to other machines only`, fix: `ask ${who} to add this machine` };
  }
  if (refused && refused.level) {
    return { code: 'share.level', message: `this needs “${LEVEL_NAMES[refused.level] || 'more access'}”`, why: `${who} gave you less than that`, fix: `ask ${who} to change your access, or to do it` };
  }
  return { code: 'share.no_access', message: `${who} ended your access to the room ${room}`, why: 'the owner can end it at any time', fix: `ask ${who} if you still need it` };
}

// The daemon's codes that say the same thing in more than one way.
const WRONG_PASSWORD = ['pair.rejected', 'proof.wrong_password', 'password.of_room', 'control.wrong_password'];
const TOO_MANY = ['pair.throttled', 'proof.wait', 'proof.paused', 'password.guessed'];

// Why access was not given, in plain words. What is not known stays as the daemon said it.
function giveRefusal(failure, name) {
  const { code } = failure;
  const say = (message, why, fix) => ({ code, message, why, fix });
  if (WRONG_PASSWORD.includes(code)) return say('this is not your murmur password', 'nothing was shared', 'type it again');
  if (TOO_MANY.includes(code)) return say('too many wrong passwords', 'murmur now waits, so that nobody can guess it', `try again ${failure.why && /\d/.test(failure.why) ? `later. ${failure.why}` : 'in some minutes'}`);
  if (['login.password', 'control.password_needed', 'proof.missing', 'proof.password'].includes(code)) return say('murmur needs your password for this', 'access is given only with it, each time', 'type it and try again');
  if (code === 'password.none') return say('you have no murmur password yet', 'access is given only with it', 'choose one in Settings, under Password');
  if (['password.behind', 'proof.behind'].includes(code)) return say('your password changed on another machine', `${thisMachine()} does not know the new one yet`, 'enter the password from before the change in Settings');
  if (code === 'share.no_such_guest' || code === 'human.unknown') return say(`${name} is not in this room any more`, 'access is only for a person who is in the room', `invite ${name} again`);
  if (code === 'human.not_yours' || code === 'machine.not_yours') return say('one of these machines is not yours', 'you can share only your own machines', 'go back and choose the machines again');
  if (code === 'machine.unknown') return say('one of these machines left the room', 'murmur does not know it any more', 'go back and choose the machines again');
  return failure;
}

// What a guest had done: an icon, the words, and the agent if it names one. The terminal
// says the same in `murmur room people NAME`.
function doneWords(act) {
  const [[kind, about] = []] = Object.entries(act || {});
  const name = (label) => oneLine(label || '', 64);
  const agent = about && name(about.agent);
  const said = about && oneLine(about.text || '', 300);
  const isYes = about && (about.allow ?? (about.reply && about.reply.allow));
  const found = {
    decide: () => [isYes ? 'CHECK' : 'X', `${isYes ? 'Allowed' : 'Denied'} a message`],
    reply: () => ['CHAT_TEXT', `Answered a question: ${said}`],
    dialog: () => (typeof isYes === 'boolean' ? [isYes ? 'CHECK' : 'X', `${isYes ? 'Allowed' : 'Denied'} what Claude asked`] : ['CHAT_TEXT', 'Answered what Claude asked']),
    write: () => ['PAPER_PLANE_RIGHT', `Wrote to ${agent}: ${said}`, agent],
    start: () => ['ROBOT', `Started ${agent}`, agent],
    stop: () => ['X', `Stopped ${agent}`, agent],
    // It has the new name since then.
    rename: () => ['PENCIL_SIMPLE', `Renamed ${agent} to ${name(about.name)}`, name(about.name)],
    policy: () => ['HAND_PALM', `Set the policy of ${agent} to ${look('policy', about.policy).word}`, agent],
    remove: () => ['TRASH', `Removed ${agent}`, agent],
  }[kind];
  return found ? found() : [SIGN, 'Something that only a newer murmur knows'];
}
