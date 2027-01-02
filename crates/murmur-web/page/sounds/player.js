// Plays the sounds of murmur, which the computer works out as for itself.

const loaded = new Map();
let last = 0;

async function soundOf(name) {
  if (!loaded.has(name)) {
    const response = await fetch(`/sounds/${name}.wav${pageVersion()}`);
    if (!response.ok) throw OFFLINE;
    loaded.set(name, await audio.context.decodeAudioData(await response.arrayBuffer()));
  }
  return loaded.get(name);
}

async function playSound(name, share = 1) {
  if (!canPlay()) return false;
  try {
    const source = audio.context.createBufferSource();
    source.buffer = await soundOf(name);
    const gain = audio.context.createGain();
    gain.gain.value = (prefs.volume / 100) * share;
    source.connect(gain).connect(audio.context.destination);
    source.start();
    return true;
  } catch {
    return false;
  }
}

// What the Human wants to hear now. It says so if nothing came.
async function hearSound(name) {
  if (await playSound(name)) return;
  addNo('This page could not play the sound. Press it once more, or look at the sound of this browser');
  draw();
}

// The computer waits for the answer, and plays it somewhere else if there is none. It
// tells all pages, and only the one that it names plays.
async function heardSound({ place: whose, id, sound, quiet }) {
  if (whose !== place || id === last) return;
  last = id;
  const done = await playSound(sound, quiet ? 0.5 : 1);
  call('asks/sounds', { ask: 'played', id, done }, 8000, '').catch(() => {});
}
