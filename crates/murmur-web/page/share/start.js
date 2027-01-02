// Gives the page what it needs of shared rooms.

shareScript.made = { ownerLine, peoplePart, sharedView, sharedRows, sharedCount, sharedWords, inboxPart, settleShares, answerShared, hasTyped, wishCard, askForAgent, netCard, aroundPart };
settleShares();
// Only the shown room tells when something changed.
setInterval(() => {
  if (!document.hidden && state.phase === 'ready' && isOnline() && [...shares.rooms.values()].some(isShared)) loadShares(true);
}, 5000);
