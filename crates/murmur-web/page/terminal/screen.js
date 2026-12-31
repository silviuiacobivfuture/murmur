// What a terminal shows, from what the program in it writes. Only text and colours
// come out of here. Titles, links, the clipboard and pictures are left out on purpose:
// a program there must not reach further into the page.

const SCROLLBACK = 2000;
const BLANK = { text: ' ', width: 1, look: PLAIN };

class Screen {
  // `answer` gets what the program wants to know, such as where the cursor is.
  constructor(columns, rows, answer = () => {}) {
    Object.assign(this, { columns, rows, answer });
    this.reset();
  }

  reset() {
    this.lines = this.blankLines(this.rows);
    this.past = [];
    // How many lines went out of `past`, so that each keeps its number.
    this.dropped = 0;
    this.other = null;
    this.cursor = { row: 0, column: 0, look: PLAIN, isLate: false };
    this.kept = null;
    this.modes = { wrap: true, shows: true, arrows: false, pastes: false, inserts: false, origin: false };
    this.boxes = [false, false];
    this.charset = 0;
    this.top = 0;
    this.bottom = this.rows - 1;
    this.state = this.ground;
    this.last = ' ';
    this.tabs = null;
  }

  blankLines(count) {
    return Array.from({ length: count }, () => this.blankLine());
  }

  blankLine(look = PLAIN) {
    const cell = this.blankCell(look);
    return { cells: Array(this.columns).fill(cell), turn: 0 };
  }

  // What is cleared keeps the colour behind it.
  blankCell(look = this.cursor.look) {
    return look.bg === null ? BLANK : { text: ' ', width: 1, look: lookOf({ ...PLAIN, bg: look.bg }) };
  }

  write(text) {
    for (const letter of text) this.state(letter);
  }

  // The states of what is read: each takes one letter.
  ground(letter) {
    const code = letter.codePointAt(0);
    if (code >= 0x20 && code !== 0x7f && !(code >= 0x80 && code < 0xa0)) this.print(letter);
    else this.control(letter);
  }

  control(letter) {
    const { cursor } = this;
    switch (letter) {
      case '\x1b': this.state = this.escape; break;
      case '\r': this.go(cursor.row, 0); break;
      case '\n': case '\v': case '\f': this.feed(); break;
      case '\b': this.go(cursor.row, cursor.column - 1); break;
      case '\t': this.go(cursor.row, this.nextTab()); break;
      case '\x0e': this.charset = 1; break;
      case '\x0f': this.charset = 0; break;
      default:
    }
  }

  nextTab() {
    const from = this.cursor.column + 1;
    if (!this.tabs) return (Math.floor(this.cursor.column / 8) + 1) * 8;
    return [...this.tabs].filter((tab) => tab >= from).sort((a, b) => a - b)[0] ?? this.columns - 1;
  }

  escape(letter) {
    this.state = this.ground;
    const { cursor } = this;
    switch (letter) {
      case '[': this.sequence = ''; this.state = this.csi; break;
      case ']': case 'P': case 'X': case '^': case '_': this.state = this.ignored; break;
      case '(': case ')': this.state = (kind) => {
        this.boxes[letter === '(' ? 0 : 1] = kind === '0';
        this.state = this.ground;
      }; break;
      case '#': case '%': case '*': case '+': case ' ': this.state = () => { this.state = this.ground; }; break;
      case '7': this.keep(); break;
      case '8': this.restore(); break;
      case 'D': this.feed(); break;
      case 'E': this.feed(); this.go(cursor.row, 0); break;
      case 'M': this.back(); break;
      case 'H': (this.tabs ||= this.usualTabs()).add(cursor.column); break;
      case 'c': this.reset(); break;
      case '\x1b': this.state = this.escape; break;
      default:
    }
  }

  usualTabs() {
    return new Set(Array.from({ length: Math.ceil(this.columns / 8) }, (_, at) => at * 8));
  }

  // Titles, links and the like, up to BEL or ESC \.
  ignored(letter) {
    if (letter === '\x07' || letter === '\x9c' || letter === '\x18') this.state = this.ground;
    else if (letter === '\x1b') this.state = (next) => { this.state = next === '\\' ? this.ground : this.ignored; };
  }

  csi(letter) {
    const code = letter.codePointAt(0);
    if (code >= 0x40 && code <= 0x7e) {
      this.state = this.ground;
      this.carryOut(letter);
    } else if (letter === '\x1b') this.state = this.escape;
    else if (code < 0x20) this.control(letter);
    else if (this.sequence.length < 200) this.sequence += letter;
  }

  carryOut(letter) {
    const [, mark, body, middle] = /^([<=>?]?)([\d;:]*)([ -/]*)/.exec(this.sequence);
    const numbers = body ? body.split(/[;:]/).map((text) => Math.min(Number(text), 65535)) : [];
    if (mark === '?' && (letter === 'h' || letter === 'l')) numbers.forEach((mode) => this.setMode(mode, letter === 'h'));
    else if (mark === '>' && letter === 'c') this.answer('\x1b[>0;10;0c');
    if (mark || middle) return;
    const count = Math.max(1, numbers[0] || 1);
    const { cursor } = this;
    const { row, column } = cursor;
    switch (letter) {
      case 'A': this.go(Math.max(row - count, row >= this.top ? this.top : 0), column); break;
      case 'B': case 'e': this.go(Math.min(row + count, row <= this.bottom ? this.bottom : this.rows - 1), column); break;
      case 'C': case 'a': this.go(row, column + count); break;
      case 'D': this.go(row, column - count); break;
      case 'E': this.go(row + count, 0); break;
      case 'F': this.go(row - count, 0); break;
      case 'G': case '`': this.go(row, count - 1); break;
      case 'H': case 'f': this.goTo(count - 1, Math.max(1, numbers[1] || 1) - 1); break;
      case 'd': this.goTo(count - 1, column); break;
      case 'J': this.clear(numbers[0] || 0); break;
      case 'K': this.clearLine(row, numbers[0] || 0); break;
      case 'L': if (this.isInside()) this.scroll(row, this.bottom, -count); break;
      case 'M': if (this.isInside()) this.scroll(row, this.bottom, count); break;
      case 'S': this.scroll(this.top, this.bottom, count, true); break;
      case 'T': this.scroll(this.top, this.bottom, -count); break;
      case '@': this.shift(count); break;
      case 'P': this.shift(-count); break;
      case 'X': this.fill(row, column, column + count); break;
      case 'b': for (let at = 0; at < Math.min(count, this.columns * this.rows); at += 1) this.print(this.last); break;
      case 'g': this.tabs = numbers[0] === 3 ? new Set() : (this.tabs || this.usualTabs()); this.tabs.delete(column); break;
      case 'm': cursor.look = nextLook(cursor.look, numbers); break;
      case 'h': case 'l': if (numbers.includes(4)) this.modes.inserts = letter === 'h'; break;
      case 'n':
        if (numbers[0] === 5) this.answer('\x1b[0n');
        if (numbers[0] === 6) this.answer(`\x1b[${row + 1 - (this.modes.origin ? this.top : 0)};${column + 1}R`);
        break;
      case 'c': if (!numbers[0]) this.answer('\x1b[?62;22c'); break;
      case 'r': this.setRegion(count - 1, Math.min(numbers[1] || this.rows, this.rows) - 1); break;
      case 's': this.keep(); break;
      case 'u': this.restore(); break;
      default:
    }
  }

  setRegion(top, bottom) {
    if (top >= bottom) return;
    Object.assign(this, { top, bottom });
    this.goTo(0, 0);
  }

  setMode(mode, isOn) {
    const named = { 1: 'arrows', 7: 'wrap', 25: 'shows', 2004: 'pastes' }[mode];
    if (named) this.modes[named] = isOn;
    if (mode === 6) {
      this.modes.origin = isOn;
      this.goTo(0, 0);
    }
    if ([47, 1047, 1049].includes(mode)) this.change(isOn, mode === 1049);
  }

  // The second screen, which programs that fill it use. It has no past.
  change(isOther, keeps) {
    if (isOther === Boolean(this.other)) return;
    if (isOther) {
      if (keeps) this.keep();
      this.other = this.lines;
      this.lines = this.blankLines(this.rows);
    } else {
      this.lines = this.other;
      this.other = null;
      if (keeps) this.restore();
    }
    this.touchAll();
  }

  keep() {
    this.kept = { ...this.cursor, boxes: [...this.boxes], charset: this.charset };
  }

  restore() {
    const { boxes = [false, false], charset = 0, ...cursor } = this.kept || { row: 0, column: 0, look: PLAIN };
    Object.assign(this, { boxes: [...boxes], charset });
    Object.assign(this.cursor, cursor);
    this.go(this.cursor.row, this.cursor.column);
  }

  go(row, column) {
    Object.assign(this.cursor, {
      row: Math.min(Math.max(row, 0), this.rows - 1), column: Math.min(Math.max(column, 0), this.columns - 1), isLate: false,
    });
  }

  // As a program counts, which can be from the top of its region.
  goTo(row, column) {
    if (this.modes.origin) this.go(Math.min(this.top + row, this.bottom), column);
    else this.go(row, column);
  }

  isInside() {
    return this.cursor.row >= this.top && this.cursor.row <= this.bottom;
  }

  print(raw) {
    const letter = (this.boxes[this.charset] && BOXES[raw]) || raw;
    const width = widthOf(letter);
    if (width === 0) {
      this.join(letter);
      return;
    }
    this.last = raw;
    const { cursor } = this;
    if (cursor.isLate || cursor.column + width > this.columns) {
      if (this.modes.wrap) {
        this.lines[cursor.row].goesOn = true;
        this.go(cursor.row, 0);
        this.feed();
      } else this.go(cursor.row, this.columns - width);
    }
    if (this.modes.inserts) this.shift(width);
    const { cells } = this.touch(cursor.row);
    const { column } = cursor;
    // Half of a wide letter would stay otherwise.
    if (cells[column].width === 0) cells[column - 1] = BLANK;
    if (cells[column + width] && cells[column + width].width === 0) cells[column + width] = BLANK;
    cells[column] = { text: letter, width, look: cursor.look };
    if (width === 2) cells[column + 1] = { text: '', width: 0, look: cursor.look };
    cursor.column = Math.min(column + width, this.columns - 1);
    cursor.isLate = column + width >= this.columns;
  }

  // An accent, or a part of a picture letter.
  join(letter) {
    const { row, column, isLate } = this.cursor;
    const { cells } = this.touch(row);
    let at = isLate ? column : column - 1;
    if (at > 0 && cells[at].width === 0) at -= 1;
    if (at >= 0 && cells[at].text.length < 32) cells[at] = { ...cells[at], text: cells[at].text + letter };
  }

  feed() {
    const { row, column } = this.cursor;
    if (row === this.bottom) this.scroll(this.top, this.bottom, 1, true);
    else this.go(row + 1, column);
    this.cursor.isLate = false;
  }

  back() {
    const { row, column } = this.cursor;
    if (row === this.top) this.scroll(this.top, this.bottom, -1);
    else this.go(row - 1, column);
  }

  // Up by `count` lines, or down if it is negative.
  scroll(top, bottom, count, isKept = false) {
    const size = Math.min(Math.abs(count), bottom - top + 1);
    const fresh = Array.from({ length: size }, () => this.blankLine(this.cursor.look));
    if (count > 0) {
      const gone = this.lines.splice(top, size);
      this.lines.splice(bottom + 1 - size, 0, ...fresh);
      if (isKept && top === 0 && !this.other) this.remember(gone);
    } else {
      this.lines.splice(bottom + 1 - size, size);
      this.lines.splice(top, 0, ...fresh);
    }
  }

  remember(lines) {
    this.past.push(...lines);
    const more = this.past.length - SCROLLBACK;
    if (more > 0) {
      this.past.splice(0, more);
      this.dropped += more;
    }
  }

  // Makes room at the cursor, or closes it.
  shift(count) {
    const { row, column } = this.cursor;
    const { cells } = this.touch(row);
    const size = Math.min(Math.abs(count), this.columns - column);
    const blanks = Array(size).fill(this.blankCell());
    if (count > 0) {
      cells.splice(column, 0, ...blanks);
      cells.length = this.columns;
    } else {
      cells.splice(column, size);
      cells.push(...blanks);
    }
  }

  fill(row, from, to) {
    const { cells } = this.touch(row);
    cells.fill(this.blankCell(), Math.max(0, from), Math.min(to, this.columns));
  }

  clearLine(row, part) {
    const { column } = this.cursor;
    this.fill(row, part === 0 ? column : 0, part === 1 ? column + 1 : this.columns);
    if (part !== 1) this.lines[row].goesOn = false;
  }

  clear(part) {
    const { row } = this.cursor;
    if (part === 3) {
      this.dropped += this.past.length;
      this.past = [];
      return;
    }
    if (part < 2) this.clearLine(row, part);
    const [from, to] = [[row + 1, this.rows], [0, row], [0, this.rows]][part] || [0, 0];
    for (let at = from; at < to; at += 1) this.clearLine(at, 2);
  }

  // Each change gives a line a new number, so that only those are drawn again.
  touch(row) {
    const line = this.lines[row];
    line.turn += 1;
    return line;
  }

  touchAll() {
    this.lines.forEach((_, row) => this.touch(row));
  }

  // The program draws again for the new size. Lines are cut and not broken anew.
  resize(columns, rows) {
    if (columns === this.columns && rows === this.rows) return;
    const fit = (line) => {
      const cells = line.cells.slice(0, columns);
      while (cells.length < columns) cells.push(BLANK);
      if (cells[columns - 1].width === 2) cells[columns - 1] = BLANK;
      return { ...line, cells, turn: line.turn + 1 };
    };
    const { cursor } = this;
    this.columns = columns;
    const adapt = (lines, isShown) => {
      const next = lines.map(fit);
      while (next.length > rows) {
        // First what is empty below the cursor, then what is at the top.
        const isEmpty = next.at(-1).cells.every((cell) => cell === BLANK);
        if (isEmpty && (!isShown || next.length - 1 > cursor.row)) next.pop();
        else {
          const gone = next.shift();
          if (!this.other || !isShown) this.remember([gone]);
          if (isShown) cursor.row -= 1;
        }
      }
      while (next.length < rows) next.push(this.blankLine());
      return next;
    };
    if (this.other) this.other = adapt(this.other, false);
    this.lines = adapt(this.lines, true);
    Object.assign(this, { rows, top: 0, bottom: rows - 1, tabs: null });
    this.go(cursor.row, cursor.column);
  }

  // The text of a line, for reading aloud and for tests.
  textOf(line) {
    return line.cells.map(({ text }) => text).join('').trimEnd();
  }

  text() {
    return this.lines.map((line) => this.textOf(line)).join('\n').trimEnd();
  }
}
