// Moving a task to another stage: with the mouse, with a finger after a long press, with
// its menu, or with the keyboard. All of them do the same as the buttons on its page.

const HOLD = 380;
let lifted = null;

// The stages it can go to now: the stage, what does it, and why it cannot be.
function movesOf(task) {
  const { state: how, place = {}, marks = [] } = task;
  if (place.goal) return [];
  const may = { later: [['to_do', 'to_do']], to_do: [['later', 'later'], ['in_work', 'give'], ['done', 'accept']], in_work: [['to_do', 'stop'], ['done', 'accept']], review: [['in_work', 'give_back'], ['done', 'accept']], done: [['to_do', 'to_do']] }[how] || [];
  const isAsked = place.asks_first || marks.some(({ mark }) => mark === 'foreign');
  return may.filter(([, what]) => what !== 'stop' || task.worker).map(([stage, what]) => [stage, what, what === 'give' && isAsked ? 'Allow it first, on its page' : what === 'give' && (place.not_ready || null)]);
}

const MOVE_SAID = { to_do: 'Move to To do', later: 'Move to Later', give: 'Give to an agent', stop: 'Take it back to To do', give_back: 'Give it back', accept: 'Finish it' };

function runMove(task, what) {
  if (what === 'accept') {
    openOverlay(askChange({ title: 'Is this task finished?', changes: [[plainLine(task.title, 100), stageLook(task.state)[1], 'Done']], rest: 'the result and the talk about it. You can open the task again.', yes: 'Finish', run: () => withScript(extra, ({ act: start }) => start('accept', task)) }));
    return;
  }
  withScript(extra, ({ act: start }) => start(what, task));
}

function openMoves(task, moves = movesOf(task), at = null) {
  toggleMenu({ id: `move-${task.key}`, at, label: `Move ${task.key}`, isActions: true, choose: (what) => (what === 'open' ? openTask(task.key) : runMove(task, what)), options: [
    ...moves.map(([stage, what, why]) => [what, MOVE_SAID[what], `It comes into ${stageLook(stage)[1]}.`, stageLook(stage)[0], why || whyNoAct(task.key)]),
    ['open', 'Open the task', 'All that is known about it.', 'CHECK_SQUARE'],
  ] });
}

function tellNo(text) {
  addNo(text);
  draw();
}

// M opens the menu, and the arrows with Alt move it at once.
function stepStage(event, task, moves) {
  if (event.isComposing || event.ctrlKey || event.metaKey) return;
  if (event.key === 'm' && !event.altKey && prefs.letters && moves.length) openMoves(task, moves);
  else if (event.altKey && ['ArrowRight', 'ArrowLeft'].includes(event.key)) {
    const order = Object.keys(STAGES);
    const now_ = order.indexOf(task.state);
    const isOn = event.key === 'ArrowRight';
    const [, what, why] = moves.filter(([stage]) => (order.indexOf(stage) > now_) === isOn).at(isOn ? 0 : -1) || [];
    if (!what) tellNo(isOn ? 'It cannot go further now' : 'It cannot go back now');
    else if (why) tellNo(why);
    else runMove(task, what);
  } else return;
  event.preventDefault();
  event.stopPropagation();
}

// `from` is the box of a task. Its menu button and what is typed stay as they are.
function pressTask(event, from) {
  if (event.button !== 0 || lifted || state.overlay || event.target.closest('.only')) return;
  const task = flows.found && flows.found.projects.flatMap(tasksOf).find(({ key }) => key === from.dataset.task);
  const moves = task ? movesOf(task) : [];
  if (!moves.length || whyNoAct(task.key)) return;
  lifted = { task, moves, from, id: event.pointerId, isTouch: event.pointerType !== 'mouse', x: event.clientX, y: event.clientY, isUp: false, hasMoved: false, over: null, timer: null };
  if (lifted.isTouch) lifted.timer = setTimeout(liftTask, HOLD);
  for (const [name, does] of TASK_HOLDS) document.addEventListener(name, does, { capture: true, passive: false });
}

const TASK_HOLDS = [
  ['pointermove', moveTask], ['pointerup', dropTask], ['pointercancel', () => endLift()],
  ['touchmove', (event) => { if (lifted && lifted.isUp) event.preventDefault(); }],
  ['contextmenu', (event) => { if (lifted && lifted.isTouch) event.preventDefault(); }],
  ['keydown', (event) => {
    if (!lifted || !lifted.isUp || event.key !== 'Escape') return;
    event.preventDefault();
    event.stopPropagation();
    endLift();
  }],
];

function liftTask() {
  lifted.isUp = true;
  if (lifted.isTouch && navigator.vibrate) navigator.vibrate(12);
  hideTip();
  document.body.classList.add('is-dragging');
  document.body.append(h('div', { id: 'task-ghost' }, icon('CHECK_SQUARE', 18, 'own'), word(`${lifted.task.key} ${oneLine(lifted.task.title, 40)}`, 'medium')));
  placeTask();
  say(`${lifted.task.key} is lifted. Drop it on another stage. Escape puts it back.`);
}

// Each time, since the page may have been drawn anew in between.
function placeTask() {
  for (const box of document.querySelectorAll('[data-stage]')) {
    const move = lifted.moves.find(([stage]) => stage === box.dataset.stage);
    box.classList.toggle('can-drop', Boolean(move && !move[2]));
    box.classList.toggle('no-drop', !(move && !move[2]) && box.dataset.stage !== lifted.task.state);
  }
  const ghost = document.getElementById('task-ghost');
  if (ghost) ghost.style.transform = `translate(${Math.min((lifted.nx ?? lifted.x) + 10, innerWidth - ghost.offsetWidth - 8)}px, ${(lifted.ny ?? lifted.y) + (lifted.isTouch ? -56 : 12)}px)`;
}

function moveTask(event) {
  if (!lifted || event.pointerId !== lifted.id) return;
  const far = Math.hypot(event.clientX - lifted.x, event.clientY - lifted.y);
  if (!lifted.isUp) {
    if (lifted.isTouch ? far > 10 : !event.buttons) return endLift();
    if (lifted.isTouch || far <= 6) return undefined;
    liftTask();
  }
  event.preventDefault();
  if (far > 10) lifted.hasMoved = true;
  Object.assign(lifted, { nx: event.clientX, ny: event.clientY });
  const box = document.elementsFromPoint(event.clientX, event.clientY).map((one) => one.closest('[data-stage]')).find(Boolean) || null;
  document.querySelectorAll('[data-stage].over').forEach((one) => one.classList.toggle('over', one === box));
  if (box) box.classList.add('over');
  lifted.over = box && box.dataset.stage;
  const list = lifted.from.closest('.scroll');
  if (list && event.clientY > innerHeight - 70) list.scrollTop += 12;
  else if (list && event.clientY < 110) list.scrollTop -= 12;
  placeTask();
  return undefined;
}

function endLift() {
  if (!lifted) return;
  clearTimeout(lifted.timer);
  lifted = null;
  for (const [name, does] of TASK_HOLDS) document.removeEventListener(name, does, { capture: true });
  document.body.classList.remove('is-dragging');
  const ghost = document.getElementById('task-ghost');
  if (ghost) ghost.remove();
  document.querySelectorAll('[data-stage]').forEach((one) => one.classList.remove('over', 'can-drop', 'no-drop'));
}

function dropTask(event) {
  if (!lifted || event.pointerId !== lifted.id) return;
  const { task, moves, over, isUp, hasMoved, isTouch } = lifted;
  endLift();
  if (!isUp) return;
  event.preventDefault();
  // The press that ends here is no click.
  const stop = (click) => {
    click.preventDefault();
    click.stopPropagation();
  };
  document.addEventListener('click', stop, { capture: true, once: true });
  setTimeout(() => document.removeEventListener('click', stop, { capture: true }), 50);
  if (isTouch && !hasMoved) return openMoves(task, moves, { left: event.clientX, right: event.clientX, top: event.clientY, bottom: event.clientY });
  const move = moves.find(([stage]) => stage === over);
  if (!over || over === task.state) return undefined;
  if (!move) return tellNo(`${task.key} cannot go there now`);
  if (move[2]) return addProblem(`${task.key} cannot begin yet`, { message: move[2], why: 'the checks of this project hold it back', fix: 'open the task, and do what it says' });
  return runMove(task, move[1]);
}
