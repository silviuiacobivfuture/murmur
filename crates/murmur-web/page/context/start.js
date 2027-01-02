// Gives the page what it needs of the texts for agents.

// A proposal in the Inbox, with the way to it.
const proposalCard = (proposal, room) => block({ key: idOf(proposal.id) }, cardTitle(...SIGNS.text, contextTitle(proposal), ''), proposal.why && note(`Why: ${oneLine(proposal.why, 200)}`),
  line(button('Look at it', () => {
    if (room !== here.id) switchRoom(room);
    openProposal(proposal);
  }, { blocked: whyNotGo(room) })));

contextScript.made = { proposalCard, contextView, openContext, openProposal, hasUnsaved: () => [...texts.all.values()].some(isUnsaved) };
