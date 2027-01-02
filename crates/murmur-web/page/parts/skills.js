// The skills and the commands of an agent, as its Claude has them now. It is what /skills and
// /help are in Claude Code. The list itself comes from `drive.js`.

const SKILLS_NOTE = 'These are the ones that the agent has now. Choose one to put it into the chat.';
// The own ones first.
const SKILL_GROUPS = [['own', 'Your own'], ['plugin', 'From a plugin'], ['mcp', 'From an MCP server'], ['built_in', 'From Claude Code']];

function openSkills(seat) {
  if (isLocked()) {
    openOverlay({ ...pinPrompt('unlock'), then: () => openSkills(seat) });
    return;
  }
  openOverlay({ kind: 'skills', isSheet: true, seat, part: '', view: skillsView });
  if (!offOf(seat)) driveScript.made.lookAgain(seat);
}

// Puts it into the chat. What is written there stays.
function takeSkill({ who }, name) {
  const draft = draftFor(who);
  if (draft.text.trim() && !draft.text.startsWith('/')) {
    addDone('There is a text in the chat. Send it first, or delete it');
    notices.done.isNo = true;
    draw();
    return;
  }
  draft.text = `/${name} `;
  talk.drafts.set(who, draft);
  openConversation(who);
}

function skillsView(sheet) {
  const { seat, part } = sheet;
  const { aboutSeat, lookAgain, fitting, aboutCommand, isNotHere } = driveScript.made;
  const off = offOf(seat);
  const { state: now, failure } = off ? {} : aboutSeat(seat);
  const problem = failure || (now && now.problem);
  const all = now && !problem ? fitting(now.commands, part.trim().replace(/^\//, '').toLowerCase()) : [];
  return [
    overlayTitle(`Skills and commands: ${seat.name}`),
    h('div', { key: 'all', class: 'scroll servers-sheet' },
      off && h('p', { key: 'off', class: 'line top warn', role: 'status' }, icon('WIFI_SLASH', 16, 'own'), h('span', null, `${off}.`)),
      problem && h('div', { key: 'failure', role: 'alert', class: 'lines' }, failureLines(problem), line(button('Try again', () => lookAgain(seat), { small: true }))),
      !now && !problem && !off && note('Asking its machine'),
      now && !problem && [
        note(SKILLS_NOTE),
        field('skills-search', 'Search', part, (text) => { sheet.part = text; }, { icon: 'MAGNIFYING_GLASS' }),
        !all.length && note('No skill and no command fits.'),
        SKILL_GROUPS.map(([source, title]) => [title, all.filter((one) => one.source === source)]).filter(([, of]) => of.length).map(([title, of]) => h('div', { key: title, class: 'lines server-list' }, heading(title),
          of.map((one) => h('div', { key: one.name, class: 'line wraps' }, h('div', { class: 'lines grow' }, word(`/${oneLine(one.name, 80)}`, 'medium'), h('span', { class: 'small soft wrapped' }, aboutCommand(one))),
            !isNotHere(one) && button('Use', () => takeSkill(seat, one.name), { icon: 'CHAT_TEXT', small: true, 'aria-label': `Put /${oneLine(one.name, 80)} into the chat` }))))),
      ]),
  ];
}
