(() => {
  const examples = document.querySelector('.examples');
  const shots = examples.querySelectorAll('.shot');
  const buttons = examples.querySelectorAll('button');
  function showExample(index) {
    shots.forEach((shot, i) => { shot.hidden = i !== index; });
    buttons.forEach((button, i) => button.setAttribute('aria-pressed', String(i === index)));
  }
  buttons.forEach((button, i) => button.addEventListener('click', () => showExample(i)));
  examples.querySelector('.switch').hidden = false;
  showExample(0);

  const dialog = document.querySelector('dialog');
  const preview = dialog.querySelector('img');
  document.querySelectorAll('.shot').forEach(link => {
    link.addEventListener('click', event => {
      if (!dialog.showModal || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
      event.preventDefault();
      preview.src = link.href;
      preview.alt = link.querySelector('img').alt;
      dialog.showModal();
      // On phones, open over the print preview and let readers pan to either panel.
      const area = preview.parentElement;
      preview.decode().then(() => {
        area.scrollLeft = (area.scrollWidth - area.clientWidth) / 2;
        area.scrollTop = 0;
      }).catch(() => {});
    });
  });
  dialog.addEventListener('click', event => {
    if (event.target !== preview) dialog.close();
  });

  // Keep the static Releases links usable when GitHub is offline or rate-limited.
  const api = 'https://api.github.com/repos/CGodX/CCBatchPrint/releases';
  async function fetchRelease(path) {
    const response = await fetch(api + path);
    if (!response.ok) throw new Error('GitHub Releases unavailable');
    return response.json();
  }

  function stat(key, value) {
    const element = document.getElementById('stat-' + key);
    element.textContent = value;
    element.parentElement.hidden = false;
  }

  function downloads(release) {
    return release.assets.reduce((n, asset) => n + asset.download_count, 0);
  }

  async function latestRelease() {
    const release = await fetchRelease('/latest');
    document.getElementById('latest-tag').textContent = release.tag_name;
    stat('date', release.published_at.slice(0, 10));
    stat('current', downloads(release).toLocaleString(document.documentElement.lang));
    for (const [key, suffix] of [['setup', '-setup.exe'], ['zip', '.zip']]) {
      const asset = release.assets.find(item => item.name.endsWith(suffix));
      if (!asset?.browser_download_url) continue;
      document.querySelectorAll('[data-package="' + key + '"]').forEach(link => {
        link.href = asset.browser_download_url;
      });
      if (key === 'setup') stat('size', (asset.size / 1e6).toFixed(1) + ' MB');
    }
  }

  async function totalDownloads() {
    let total = 0;
    for (let page = 1; ; page++) {
      const releases = await fetchRelease('?per_page=100&page=' + page);
      for (const release of releases) total += downloads(release);
      if (releases.length < 100) break;
    }
    stat('total', total.toLocaleString(document.documentElement.lang));
  }
  latestRelease().catch(() => {});
  totalDownloads().catch(() => {});
})();
