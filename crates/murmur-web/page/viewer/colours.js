// The colours of code: notes, texts, numbers and the words of the language. It knows only
// a little of each language, and what it does not know stays plain.

const WORDS = new Set(('abstract|alias|and|any|as|assert|async|await|begin|bool|boolean|break|byte|case|catch|char|class|const|constexpr|continue|crate|data|def|default|defer|'
  + 'del|delete|do|done|double|dyn|elif|else|elsif|end|enum|esac|except|export|extends|extern|false|fi|final|finally|float|fn|for|foreach|from|func|function|global|go|goto|'
  + 'if|impl|implements|import|in|include|inherit|init|inline|instanceof|int|interface|internal|is|lambda|let|local|long|loop|match|mod|module|move|mut|mutable|namespace|new|nil|none|None|not|null|'
  + 'nullptr|object|of|operator|or|override|package|pass|private|protected|protocol|pub|public|raise|range|readonly|record|ref|rescue|return|sealed|self|Self|short|signed|sizeof|static|struct|super|'
  + 'suspend|switch|synchronized|template|then|this|throw|throws|trait|true|True|False|try|type|typedef|typename|typeof|undefined|union|unless|unsafe|unsigned|until|use|using|val|var|virtual|void|volatile|when|where|while|with|yield').split('|'));
const SQL = new Set(('add|all|alter|and|as|asc|begin|between|by|case|check|column|commit|constraint|create|default|delete|desc|distinct|drop|else|end|exists|foreign|from|full|group|having|if|in|index|inner|insert|into|'
  + 'is|join|key|left|like|limit|not|null|offset|on|or|order|outer|primary|references|returning|right|rollback|select|set|table|then|transaction|union|unique|update|values|view|when|where|with').split('|'));

const SLASHES = String.raw`\/\/[^\n]*|\/\*[^]*?(?:\*\/|$)`;
const HASH = String.raw`(?<![\w$&{])#[^\n]*`;
const DOUBLE = String.raw`"(?:\\.|[^"\\\n])*"?`;
const SINGLE = String.raw`'(?:\\.|[^'\\\n])*'?`;
// A single sign: in some languages the mark alone means something else.
const LETTER = String.raw`'(?:\\[^\n']{1,10}|[^'\\\n])'`;
const LONG = String.raw`\x60(?:\\.|[^\x60\\])*\x60?`;
const TRIPLE = String.raw`"""[^]*?(?:"""|$)|'''[^]*?(?:'''|$)`;
const NUMBER = String.raw`(?<![\w.])(?:0[xob][\da-fA-F_]+|\d[\d_]*(?:\.\d[\d_]*)?(?:[eE][+-]?\d+)?)\w*`;
const WORD = String.raw`[A-Za-z_$][\w$]*`;

const like = (notes, texts, words = WORDS) => ({ sign: new RegExp(`(${notes})|(${texts})|(${NUMBER})|(${WORD})`, 'g'), words });
const C = like(SLASHES, `${DOUBLE}|${LETTER}`);
const SCRIPT = like(SLASHES, `${DOUBLE}|${SINGLE}|${LONG}`);
const SHELL = like(HASH, `${DOUBLE}|${SINGLE}`);
const LANGUAGES = {
  rust: C, c: C, cpp: C, java: C, csharp: C, kotlin: C, swift: C, scala: C, dart: SCRIPT, go: like(SLASHES, `${DOUBLE}|${LETTER}|${LONG}`), javascript: SCRIPT, typescript: SCRIPT, css: SCRIPT,
  php: like(`${SLASHES}|${HASH}`, `${DOUBLE}|${SINGLE}`), hcl: like(`${SLASHES}|${HASH}`, DOUBLE),
  python: like(HASH, `${TRIPLE}|${DOUBLE}|${SINGLE}`), toml: like(HASH, `${TRIPLE}|${DOUBLE}|${SINGLE}`),
  shell: SHELL, ruby: SHELL, perl: SHELL, r: SHELL, nix: SHELL, powershell: SHELL, elixir: SHELL, yaml: SHELL,
  ini: like(String.raw`(?<=^|\n)[ \t]*[#;][^\n]*`, DOUBLE), batch: like(String.raw`(?<=^|\n)[ \t]*(?:::|[Rr][Ee][Mm]\b)[^\n]*`, DOUBLE),
  sql: like(String.raw`--[^\n]*|\/\*[^]*?(?:\*\/|$)`, `${SINGLE}|${DOUBLE}`, SQL), lua: like(String.raw`--\[\[[^]*?(?:\]\]|$)|--[^\n]*`, `${DOUBLE}|${SINGLE}`),
  json: like('(?!)', DOUBLE),
};
const MARKS = ['note', 'text', 'number'];

// The parts with a colour, in their order: [from, until, kind].
function coloursOf(text, language) {
  if (language === 'diff') return coloursOfLines(text);
  if (['html', 'xml'].includes(language)) return coloursOfMarks(text);
  const known = LANGUAGES[language] || SHELL;
  const found = [];
  for (const match of text.matchAll(known.sign)) {
    const { 0: whole, 4: name, index } = match;
    const isWord = name !== undefined && known.words.has(known.words === SQL ? name.toLowerCase() : name);
    const kind = name === undefined ? MARKS[[1, 2, 3].findIndex((place) => match[place] !== undefined)] : isWord && 'word';
    if (kind) found.push([index, index + whole.length, kind]);
  }
  return found;
}

function coloursOfLines(text) {
  const found = [];
  let at = 0;
  for (const line of text.split('\n')) {
    const kind = /^(\+\+\+|---|@@|diff |index )/.test(line) ? 'word' : { '+': 'added', '-': 'removed' }[line[0]];
    if (kind) found.push([at, at + line.length, kind]);
    at += line.length + 1;
  }
  return found;
}

function coloursOfMarks(text) {
  const found = [];
  for (const { 0: whole, index } of text.matchAll(/<!--[^]*?(?:-->|$)|<\/?[A-Za-z][^<>]*>?/g)) {
    if (whole.startsWith('<!--')) {
      found.push([index, index + whole.length, 'note']);
      continue;
    }
    const [name] = /^<\/?[\w:.-]+/.exec(whole);
    found.push([index, index + name.length, 'word']);
    for (const value of whole.slice(name.length).matchAll(/"[^"]*"|'[^']*'/g)) {
      const from = index + name.length + value.index;
      found.push([from, from + value[0].length, 'text']);
    }
  }
  return found;
}

// Cuts a part of a text where a colour or something found begins or ends. `colours` and
// `hits` are in their order. Gives { text, kind, hit } for each piece.
function piecesOf(text, from, until, colours, hits) {
  const first = (list, end) => {
    let [low, high] = [0, list.length];
    while (low < high) {
      const middle = (low + high) >> 1;
      if (end(list[middle]) <= from) low = middle + 1;
      else high = middle;
    }
    return low;
  };
  let colour = first(colours, ([, end]) => end);
  let hit = first(hits, ([, end]) => end);
  const pieces = [];
  for (let at = from; at < until;) {
    while (colour < colours.length && colours[colour][1] <= at) colour += 1;
    while (hit < hits.length && hits[hit][1] <= at) hit += 1;
    const [start = until, end = until, kind] = colours[colour] || [];
    const [hitStart = until, hitEnd = until] = hits[hit] || [];
    const isColoured = start <= at;
    const isHit = hitStart <= at;
    const next = Math.min(until, isColoured ? end : start, isHit ? hitEnd : hitStart);
    pieces.push({ text: text.slice(at, next), kind: isColoured ? kind : null, hit: isHit ? hit : null });
    at = next;
  }
  return pieces;
}
