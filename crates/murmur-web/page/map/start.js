// Gives the page what it needs of these screens, once their style is there too.

const style = h('link', { rel: 'stylesheet', href: `/map.css${pageVersion()}` });
await new Promise((ok) => {
  style.addEventListener('load', ok);
  style.addEventListener('error', ok);
  document.head.append(style);
});
mapScript.made = { mapPart, openMove, pressAgent, agentMenu };
