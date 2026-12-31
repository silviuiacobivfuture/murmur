// Runs before everything else, in old browsers too, so it uses only what all of
// them know. If the page does not start, it says why in place of a blank page.
(function () {
  function tell(event) {
    var early = document.getElementById('early');
    // Gone as soon as the page has drawn itself. From then on it tells its own faults.
    if (!early) return;
    var part = event.target && event.target.src ? 'a part of it did not arrive' : String(event.message || 'a fault in the page');
    early.textContent = 'murmur did not start in this browser: ' + part + '.';
    var late = document.getElementById('late');
    if (late) late.className = 'early';
  }
  // Catches a script that did not load as well, which no other event tells.
  window.addEventListener('error', tell, true);
})();
