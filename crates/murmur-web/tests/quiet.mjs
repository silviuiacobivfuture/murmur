// Waits for what the page asks the server, however slow the computer is. A fixed time was
// too short on a busy one.
const PAUSE = 5;
// A test may hold an answer back on purpose.
const MOST = 400;
let open = 0;

export const counted = (fetch) => async (...asked) => {
  open += 1;
  try {
    return await fetch(...asked);
  } finally {
    open -= 1;
  }
};

// Until nothing was open for so many pauses in a row.
export const quiet = async (pauses) => {
  for (let calm = 0, all = 0; calm < pauses && all < MOST; all += 1) {
    await new Promise((done) => { setTimeout(done, PAUSE); });
    calm = open ? 0 : calm + 1;
  }
};
