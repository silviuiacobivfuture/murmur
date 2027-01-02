// Gives the page what it needs of these screens.

// Listens once for all tasks, since each of them is drawn again and again.
document.addEventListener('pointerdown', (event) => {
  const from = event.target.closest('[data-task]');
  if (from) pressTask(event, from);
});
flowScript.made = { way: wayView, checks: checksView, overview: overviewPart, goal: goalPart, gates: gatesPart, load: flowsNow };
