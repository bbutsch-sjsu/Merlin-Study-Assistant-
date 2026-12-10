// Fixed UI actions for the packaged Mac --smoke-test. Zero simulates missing Firefox.
// The harness can select only a numeric loopback port, never a script or remote URL.
(() => {
  const port = __PORT__;
  const el = id => document.getElementById(id);
  const wizard = el("profile-wizard");
  if (!port) {
    if (!wizard.open || el("wizard-go").value !== "installfirefox" || el("wizard-go").textContent !== "Install Firefox")
      throw Error("Expected explicit Install Firefox confirmation");
    wizard.querySelector('[value="cancel"]').click();
  } else if (wizard.open) {
    if (el("wizard-go").value !== "open") throw Error("Expected an installed Firefox");
    el("wizard-go").click();
  }
  if (port) {
    document.querySelector('[data-page="filters"]').click();
    el("site-query").value = "localhost";
    el("site-query").dispatchEvent(new Event("input"));
    el("site-scope").value = "domain";
    el("site-block").click();
    document.querySelector('[data-page="session"]').click();
    // The harness first checks that this exact page is blocked while the timer is idle.
    // It requests the next UI step only after observing that redirect in Firefox.
    return;
  }
  el("duration-unit").value = "1";
  el("minutes").value = "1";
  el("start").click();
})();
