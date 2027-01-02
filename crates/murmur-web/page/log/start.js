// The screen itself, and what the page gets of it.

const LOG_TABS = [['events', null, 'Events'], ['machines', null, 'Machines'], ['reach', null, 'Connections']];

// Opens one of its parts, as a warning or the page of a machine does. A machine shows its own
// records.
function aim(tab, machine = null) {
  Object.assign(logs, { tab });
  if (machine) Object.assign(logs.filter, { machine });
  const box = document.getElementById('scroll-log');
  if (box) box.scrollTop = 0;
  if (logs.isOpen && machine) readNewest();
  draw();
}

function logView() {
  // The first answer must not wait for the next second.
  if (logs.tab !== 'events' && !logs.looked) queueMicrotask(tendLog);
  return [
    header('Log', 'What murmur did on all your machines. Texts of messages are never in it.', lockButton(true)),
    h('div', { key: 'log', id: 'scroll-log', class: 'scroll edge', onscroll: onLogScroll }, h('div', { class: 'column log', css: { 'max-width': '1100px' } },
      segmented('log-tab', LOG_TABS, logs.tab, (tab) => aim(tab)),
      h('div', { key: logs.tab, class: 'log-part-view' }, { events: eventsPart, machines: machinesPart, reach: reachPart }[logs.tab]()))),
  ];
}

logs.turn = here.turn;
setInterval(tendLog, 1000);
logScript.made = { logView, aim, leave };
