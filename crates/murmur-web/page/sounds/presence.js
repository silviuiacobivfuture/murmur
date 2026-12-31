// Says when the Human is on this page, since a page in front of them can be what plays
// the next sound. What plays it is in `player.js`.

// Two pages in one browser are two places. It is no secret.
const place = Math.random().toString(36).slice(2) || 'page';
const audio = { context: null, told: 0, front: false };
const canPlay = () => prefs.volume > 0 && Boolean(audio.context) && audio.context.state === 'running';

function tellPresence() {
  const front = !document.hidden && document.hasFocus();
  if (state.phase !== 'ready' || !isOnline() || (!front && !audio.front)) return;
  audio.front = front;
  audio.told = Date.now();
  // The next one says it again, so nobody has to hear of one that got lost.
  call('asks/sounds', { ask: 'here', place, name: '', front, ago: Math.max(0, Date.now() - human.at), ready: canPlay() }, 8000, '').catch(() => {});
}

// A browser plays nothing before the first touch of a page.
async function noteTouch() {
  const Context = window.AudioContext || window.webkitAudioContext;
  if (Context && prefs.volume > 0 && !canPlay()) {
    audio.context ||= new Context();
    await audio.context.resume().catch(() => {});
    audio.told = 0;
  }
  if (Date.now() - audio.told > 20000) tellPresence();
}

for (const event of ['pointerup', 'keydown']) document.addEventListener(event, noteTouch, { passive: true });
for (const event of ['focus', 'blur']) window.addEventListener(event, tellPresence);
document.addEventListener('visibilitychange', tellPresence);
// Only a page in front says that it is still there.
setInterval(() => { if (!document.hidden && document.hasFocus()) tellPresence(); }, 45000);
