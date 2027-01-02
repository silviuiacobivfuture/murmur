// How much history the computer keeps. What is shown of it is in `room/storage.js`.

let storageFailure = null;

async function loadStorage() {
  try {
    state.storage = await call('storage');
    storageFailure = null;
  } catch (failure) {
    storageFailure = failure;
  }
  draw();
}

// An empty field means all. Undefined if it is not a number.
function limitOf(text) {
  if (!text.trim()) return null;
  const limit = Number(text);
  return /^\s*\d+\s*$/.test(text) && limit < 2 ** 32 ? limit : undefined;
}
