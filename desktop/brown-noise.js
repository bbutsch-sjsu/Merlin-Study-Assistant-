function studySound(save) {
  const byId = id => document.getElementById(id);
  const audio = byId("noise-player");
  const enabled = byId("noise-enabled");
  const volume = byId("noise-volume");
  const status = byId("noise-status");
  let active = false;
  let loading;
  let revision = 0;

  function setVolume() {
    const level = volume.valueAsNumber;
    audio.volume = level / 100;
    volume.setAttribute("aria-valuetext", level + "%");
    byId("noise-level").textContent = level + "%";
  }

  function loadClip() {
    // Let the media player seek and loop the local blob on both desktop webviews.
    return new Promise((resolve, reject) => {
      const request = new XMLHttpRequest();
      request.open("GET", "brown-noise.mp3");
      request.responseType = "blob";
      request.onload = () => {
        if (request.status !== 200 || !request.response?.size) return reject();
        audio.src = URL.createObjectURL(request.response);
        resolve();
      };
      request.onerror = reject;
      request.send();
    });
  }

  function failed() {
    loading = undefined;
    const url = audio.src;
    audio.removeAttribute("src");
    if (url.startsWith("blob:")) URL.revokeObjectURL(url);
    enabled.checked = false;
    save(false, volume.valueAsNumber);
    status.textContent = "Noise blocker could not play. Turn it on again to retry.";
  }

  async function update() {
    const current = ++revision;
    status.textContent = "";
    if (!active || !enabled.checked) {
      audio.pause();
      if (!active && audio.readyState) audio.currentTime = 0;
      return;
    }
    try {
      loading ??= loadClip().catch(error => { loading = undefined; throw error; });
      await loading;
      if (current === revision) await audio.play();
    } catch {
      if (current === revision && enabled.checked) failed();
    }
  }

  audio.onerror = () => { if (active && enabled.checked) failed(); };
  enabled.onchange = () => { save(enabled.checked, volume.valueAsNumber); update(); };
  volume.oninput = setVolume;
  volume.onchange = () => { setVolume(); save(enabled.checked, volume.valueAsNumber); };

  return {
    restore(on, level) {
      const changed = enabled.checked !== on;
      enabled.checked = on;
      volume.value = level;
      setVolume();
      if (changed) update();
    },
    session(running) {
      if (active === running) return;
      active = running;
      update();
    }
  };
}
