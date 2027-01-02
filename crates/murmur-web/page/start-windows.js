// Whether new agents get a window: words that the settings and the page of a machine share.

// As in murmur-proto.
const START_WINDOWS = 'Show a terminal window for new agents';
function aboutWindows({ all, own, no_window: noWindow, no_background: noBackground }, machine) {
  const wanted = own ?? all;
  if (noWindow && noBackground) return `${machine} cannot start an agent now. It needs a window, and none can open there.`;
  if (wanted && noWindow) return `No window can open on ${machine} now. Until one can, new agents run there in the background.`;
  if (wanted) return `On ${machine}, a window opens. You can watch the agent and type to it.`;
  if (noBackground) return `${machine} cannot run an agent without a window. So a window opens there in any case.`;
  return `On ${machine}, new agents run in the background. You see them in murmur, and can open a window later.`;
}

const USUAL_WINDOWS = { all: true, own: null };
