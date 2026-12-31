// Gives the page what it needs of the texts for agents.

contextScript.made = { contextView, openContext, openProposal, hasUnsaved: () => [...texts.all.values()].some(isUnsaved) };
