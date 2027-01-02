// What is in the settings. A tab is an id, an icon, a title and its parts. A part is an
// id, a title, one line that says what it is for, what makes its contents, and what the
// search finds in it: titles as they are on the screen, each with more words for it.
//
// Links lead to a part by its id (`openSettings`), so an id stays as it is.

const tabsOfSettings = () => {
  const { status } = state;
  const own = thisMachine();
  const { NEWS = [] } = soundScript.made || {};
  const version = () => [
    setting('Start murmur at login', 'You set it on the page of this machine, with the rest of its settings.', button('Open', () => openMachine(own), { id: 'at-login', 'aria-label': 'Open: Start murmur at login' })),
    setting('Program for new agents', 'You set it on the page of this machine too.', button('Open', () => openMachine(own), { id: 'new-program', 'aria-label': 'Open: Program for new agents' })),
    setting('History and files', 'How long murmur keeps messages and files. You set it on the page of the room.', button('Open', () => openPart('storage'), { id: 'keeps', 'aria-label': 'Open: History and files' })),
    line(word(`murmur ${oneLine(status.version, 40)} on ${own}`), h('span', { class: 'grow' }), button('Machines', () => openView('Machines'))),
  ];
  const ownPart = (which) => lateView(machinesScript, 'ownPart', which);
  const textForAll = () => setting('How your agents work', 'All of your agents read it, in all of your rooms.', button('Open the text', () => openText('global')));
  return [
    ['general', 'GEAR', 'General', [
      ['guide', 'First steps', 'What is done, and what is left until your room works.', () => lateView(lazy, 'guideSettings'), [[GUIDE, 'guide list begin help']]],
      ['page', 'This page', 'For this browser only. How it looks, and where it saves files.', () => [pageSettings(), letterSettings()], [
        ['Theme', 'dark light system colours'], ['Layout', 'herdr side by side'], ['Save files to', 'download folder'], ['Keys of one letter', 'keyboard shortcuts speak'],
      ]],
    ]],
    ['notifications', 'BELL_RINGING', 'Notifications', [
      ['news', 'What murmur tells you', 'Counts on all your machines. What you turn off here stays in murmur.', () => lateView(soundScript, 'newsSettings'), NEWS.map(([, , title, about]) => [title, `${about} notification alert`])],
      ['popups', 'Pop-ups', `Counts on ${own} only. Whether a notification appears, and its buttons.`, () => popupSettings(status.popups), [['Pop-ups', 'notifications simple buttons allow deny off']]],
      ['boxes', 'Look of the boxes', `Counts on ${own} only. Who draws the notifications.`, () => ownPart('boxes'), [['Who shows the boxes', 'notification style own system desktop']]],
      ['place', 'Place on the screen', `Counts on ${own} only. Click the place in the picture of the screen.`, () => ownPart('place'), [['Notification boxes', 'position corner edge move'], ['See it on the screen', 'test sample try']]],
      ['progress', 'Progress of files', `Counts on ${own} only. What you see while files are on their way.`, () => ownPart('progress'), [['Card with the progress', 'copy download paste speed time stop'], ['Badge beside the pointer', 'cursor mouse copy']]],
      ['sounds', 'Sounds', 'They count on all your machines. Each machine has its own volume.', () => lateView(soundScript, 'soundSettings'), [
        ['Pause sounds', 'mute silence'], ['Machine that plays', 'speaker'], ['Volume', 'loud quiet speaker'],
      ]],
      ['quiet', 'When it is quiet', 'When murmur plays no sound.', () => lateView(soundScript, 'quietSettings'), [['Quiet hours', 'night silence sleep'], ['No sound while I look at murmur', 'front silence']]],
    ]],
    ['access', 'LOCK', 'Access', [
      ['password', 'Password and machines', 'One password for all your rooms and machines. A room can have a PIN besides.', () => lateView(ownScript, 'settings'), [
        ['Password', 'change forgot log in login security'], ['Your machines', 'remove rooms find add computer'],
      ]],
      ['nets', 'Nets', 'The networks of your machines and rooms. A room is on one of them.', () => lateView(netScript, 'settings'), [
        ['Nets', 'your new tailscale headscale network tailnet switch rename remove found add ignore trust move room back preview'],
      ]],
      ['web', 'Web page', 'All your machines have one page together. Check on your agents from a phone in the same tailnet.', () => lateView(sheets, 'mobileSettings', status), [['Open the page on a phone', 'mobile code device address'], ['Signed-in devices', 'phone end remove sign out'], ['Served by', 'machine move page pick']]],
    ]],
    ['agents', 'ROBOT', 'Agents', [
      ['texts', 'Text for all agents', 'What each of your agents has to know.', textForAll, [['How your agents work', 'instructions prompt rules']]],
      ['starts', 'New agents', 'For all of your machines. You can still choose for each agent.', startSettings, [[START_WINDOWS, 'headless background start claude desktop spawn']]],
      ['router', 'Messages without an address', `For ${own}: murmur finds the room and agent for your words.`, () => lateView(lazy, 'routeSettings'), [['Router', 'agent chat turn on off'], ['Always show me who gets a message first', 'route send ask'], ['Model', 'router model effort opus sonnet haiku']]],
      ['logs', 'The log of murmur', 'What murmur did and what failed, on all your machines.', () => logSettings(!status.log_closed), [['Agents may read the log', 'logs records errors system permission']]],
      ['defaults', 'Defaults for new rooms', 'Changing them changes no room that is there.', defaultsSettings, [['Default PIN', 'security room']]],
    ]],
    ['tasks', 'CHECK_SQUARE', 'Tasks', [
      ['plane', 'Tasks and Plane', 'For all of your rooms: what your agents work on, in a list that you see too.', planeSettings, [['Plane', 'connect project checks']]],
    ]],
    // Its ID is from before 0.8, and links have it.
    ['advanced', 'DESKTOP', 'This machine', [
      ['hotkeys', 'Hotkeys', `For ${own}: copy, paste and open murmur from any program.`, () => ownPart('hotkeys'), [['Hotkeys', 'keyboard shortcuts copy paste keys second set Moonlight stream']]],
      ['version', 'Version', `The murmur on ${own}, and when it starts.`, version, [['Start murmur at login', 'autostart boot begin update'], ['Program for new agents', 'terminal kitty window start'], ['History and files', 'storage keep delete old messages days limit disk space']]],
      ['sending', 'Faster sending', `For ${own}, if it has a poor connection.`, () => sendingSettings(status.fast_sending), [['Faster sending on poor connections', 'speed slow network standard']]],
      ['backup', 'Backup', `All that murmur knows on ${own}, in one file with a password.`, () => lateView(backupScript, 'settings'), [
        ['Backup', 'save copy export file password'], ['Automatic backups', 'each day folder copies other machines'], ['Restore', 'bring back new computer import disk broken'],
      ]],
    ]],
  ];
};

// What has every typed word, and first what begins with them or has them in its title.
function findSettings(tabs, query) {
  const typed = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const has = (...texts) => typed.every((one) => texts.join(' ').toLowerCase().includes(one));
  const all = tabs.flatMap(([, glyph, tab, parts]) => parts.flatMap(([part, title, about, , inside]) => [
    { part, glyph, tab, title, where: tab, words: about },
    ...inside.filter(([name]) => name !== title).map(([name, words]) => ({ part, glyph, tab, title: name, setting: name, where: `${tab}, ${title}`, words: `${words} ${title}` })),
  ]));
  const rank = ({ title }) => (title.toLowerCase().startsWith(typed.join(' ')) ? 0 : has(title) ? 1 : 2);
  return all.filter((one) => has(one.title, one.words, one.where)).sort((a, b) => rank(a) - rank(b));
}
