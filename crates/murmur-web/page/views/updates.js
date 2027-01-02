// Machines with different versions, as far as all screens need it. The cards are in
// inbox/versions.js.

const versionsNow = () => state.status && state.status.versions;
// Whether the Human still has to say what to do about them.
const isOpenVersions = ({ later, running }) => !later && !running;
const versionName = (version) => ({ '?': 'version not known yet' }[version] || version || '0.1.1 or older');

const versionsTitle = ({ target, machines: all }) => {
  const behind = all.filter((machine) => !machine.is_newest).map((machine) => machine.machine);
  return `Different versions: ${behind.length > 2 ? `${behind.length} machines need` : `${behind.join(' and ')} ${behind.length > 1 ? 'need' : 'needs'}`} ${target}`;
};

// What keeps a message at a machine with another version, or null.
function versionWait(to) {
  const versions = versionsNow();
  if (!versions) return null;
  const { machine } = address(to);
  const late = versions.machines.filter(({ machine: name, is_newest: isNewest }) => !isNewest && (name === machine || name === thisMachine()));
  const isBetween = machine !== thisMachine() && late.length && versions.machines.find(({ machine: name }) => name === machine);
  // Both could be behind, and with the same version.
  const own = versions.machines.find(({ machine: name }) => name === thisMachine());
  return isBetween && own && own.version !== isBetween.version ? `until ${(late.find(({ machine: name }) => name === machine) || late[0]).machine} has ${versions.target}` : null;
}
