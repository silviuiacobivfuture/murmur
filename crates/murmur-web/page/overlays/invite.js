// Invites another Human, or a further machine of one who was invited, and shows
// the code. The session password is held only while this is open.

// `isUnnamed`: the others do not know this Human by a name yet.
const inviteHuman = (own) => ({
  kind: 'invite', isHuman: true, isUnnamed: !own, name: '', own: '', password: '', failure: null, waiting: false, made: null,
});
const inviteMachine = () => ({ ...inviteHuman(null), isHuman: false });

function whyNotInvite(overlay) {
  if (overlay.waiting) return 'Working on it';
  if (!overlay.isHuman) return null;
  const [name, own] = [overlay.name.trim(), overlay.own.trim()];
  if (!name) return 'Enter their name first';
  if (overlay.isUnnamed && !own) return 'Enter your name first';
  if (!isLabel(name) || (overlay.isUnnamed && !isLabel(own))) return LABEL_RULE;
  return overlay.password ? null : 'Enter the session password first';
}

function inviteView(overlay) {
  if (overlay.made) return madeView(overlay.made);
  const missing = whyNotInvite(overlay);
  const reason = blocked() || missing;
  overlay.submit = () => { if (!reason) submitInvite(overlay); };
  const typed = (id, hint, name, options) => field(id, hint, overlay[name], (value) => { overlay[name] = value; }, options);
  return [
    overlayTitle(overlay.isHuman ? 'Invite somebody to this session' : 'Invite another machine of yours'),
    overlay.isHuman ? [
      trustText(),
      typed('human-name', 'Their name, such as ann', 'name'),
      overlay.isUnnamed && typed('own-name', 'Your name, as they will see it', 'own'),
      typed('invite-password', 'Session password', 'password', { type: 'password', autocomplete: 'off' }),
    ] : note('It takes part in this session as yours, and gets neither the session password nor access to your other sessions.'),
    overlay.failure && h('div', { key: 'failure', role: 'alert' }, failureLines(overlay.failure)),
    missing === LABEL_RULE && h('p', { key: 'wrong', class: 'small warn', role: 'alert' }, missing),
    overlayButtons(button('Create invitation', overlay.submit, { look: 'primary', blocked: reason })),
  ];
}

function submitInvite(overlay) {
  const { isHuman, isUnnamed, name, own, password } = overlay;
  Object.assign(overlay, { password: '', failure: null, waiting: true });
  const human = isHuman ? name.trim() : null;
  act({
    kind: 'invite', human, path: 'invite',
    body: { human, owner: isHuman && isUnnamed ? own.trim() : null, password: isHuman ? password : null },
  });
}

function refuseInvite(overlay, failure) {
  Object.assign(overlay, { failure, waiting: false });
  if (overlay.isHuman) wantFocus('invite-password');
}

// Without the dialog nobody would see the code, so it is shown in any case.
function showInvitation(human, { code, expires }) {
  if (!state.overlay || state.overlay.kind !== 'invite') openOverlay(inviteMachine());
  Object.assign(state.overlay, { waiting: false, made: { whom: invited(human), code, expires } });
  wantFocus('copy-invitation');
}

const madeView = ({ whom, code, expires }) => [
  overlayTitle(`Invitation for ${whom}`),
  note(`It works once, until ${exact(expires)}, and only while ${thisMachine()} is online. Send it in a way that nobody else can read.`),
  h('div', { key: 'code', class: 'well secret-code' }, h('pre', null, code)),
  line(button('Copy the invitation', () => copyText(code, 'Copied the invitation'), { id: 'copy-invitation', icon: 'COPY', look: 'primary' })),
  note('On the other computer, connected to the same Tailscale or Headscale network, install murmur and run `murmur accept`. It asks for this code. It is not shown again.'),
  note(`Then, in each Claude session there that should work here, type \`/murmur in ${state.status.session}\`. Those agents appear here, and the owner of the session can put them into teams.`),
];
