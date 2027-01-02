// Sends files from this device to the computer, before the message or clip
// that they belong to.
//
// A file is { file, name, size, id, share, failure, request }. It has an ID as
// soon as the computer has all of it.

const AT_ONCE = 3;
const MAX_UPLOAD = 1024 ** 3;
const MAX_ATTACHED = 256;
const uploads = { waiting: [], active: 0 };

const asUpload = (file) => ({ file, name: file.name, size: file.size, id: null, share: 0, failure: null });
const isUploading = (file) => !file.id && !file.failure;

function startUploads(files) {
  uploads.waiting.push(...files);
  nextUpload();
}

function uploadAgain(files) {
  for (const file of files) Object.assign(file, { id: null, share: 0, failure: null });
  startUploads(files);
}

function nextUpload() {
  while (uploads.active < AT_ONCE && uploads.waiting.length) {
    uploads.active += 1;
    const file = uploads.waiting.shift();
    upload(file)
      .then((id) => { file.id = id; })
      .catch((failure) => {
        file.failure = failure;
        if (failure) addProblem(`${oneLine(file.name, 80)} was not uploaded`, failure);
      })
      .finally(() => {
        file.request = null;
        if (file.settled) file.settled();
        uploads.active -= 1;
        nextUpload();
        draw();
      });
  }
}

// `fetch` cannot tell how much has been sent.
const upload = (file) => new Promise((resolve, reject) => {
  if (file.removed) {
    reject(null);
    return;
  }
  const request = new XMLHttpRequest();
  file.request = request;
  request.open('POST', apiPath(`upload?name=${encodeURIComponent(file.name.toWellFormed())}`));
  request.setRequestHeader('Content-Type', 'application/octet-stream');
  request.upload.onprogress = (event) => {
    file.share = event.loaded / Math.max(event.total, 1);
    draw();
  };
  request.onload = () => {
    let reply = null;
    try {
      reply = JSON.parse(request.responseText, inNewWords);
    } catch {
      // Not from the server.
    }
    if (request.status === 401) signOut();
    if (request.status === 200) resolve(reply);
    else reject(reply && reply.message ? reply : OFFLINE);
  };
  request.onerror = () => reject(OFFLINE);
  request.onabort = () => reject(null);
  request.send(file.file);
});

// The computer deletes what is not used, but until then it takes up room.
function dropUpload(file) {
  file.removed = true;
  if (file.request) file.request.abort();
  if (file.id) call('discard', { files: [file.id] }).catch(() => {});
}

// Leaves out what cannot be sent, and says why.
function usable(files) {
  const fits = files.filter((file) => file.size <= MAX_UPLOAD);
  const large = files.find((file) => file.size > MAX_UPLOAD);
  if (large) {
    addProblem(`${oneLine(large.name, 80)} is too large to send from here`, {
      code: 'page.file_too_large',
      message: `the file has ${size(large.size)}`,
      why: `a browser can send files of up to ${size(MAX_UPLOAD)}`,
      fix: 'send it from a computer with the murmur window or `murmur send`',
    });
  }
  return fits.map(asUpload);
}

// Puts files on the shared clipboard, once all of them have arrived.
async function shareFiles(files) {
  const id = nextAction;
  nextAction += 1;
  const action = {
    kind: 'share', count: files.length, files, path: 'share', patience: 300000,
  };
  pending.set(id, action);
  const settled = files.map((file) => new Promise((resolve) => { file.settled = resolve; }));
  startUploads(files);
  draw();
  await Promise.all(settled);
  // It is not pending any more if its room is gone.
  const wanted = pending.delete(id);
  if (!wanted || files.some((file) => !file.id)) {
    files.forEach(dropUpload);
    draw();
    return;
  }
  act({ ...action, body: { files: files.map((file) => file.id) } });
}

// Files on their way to the computer, for the status line.
const uploadingNow = () => [...talk.drafts.values(), unaddressed.draft || newDraft()].flatMap((draft) => draft.files)
  .concat([...pending.values()].flatMap((action) => (action.kind === 'share' ? action.files : [])))
  .find((file) => file.request);

let picked = null;
// Opens the browser's own file dialog.
function pickFiles(then) {
  const input = document.getElementById('pick');
  picked = then;
  input.value = '';
  input.click();
}

document.getElementById('pick').addEventListener('change', (event) => {
  const files = usable([...event.target.files]);
  if (picked && files.length) picked(files);
  picked = null;
  draw();
});
