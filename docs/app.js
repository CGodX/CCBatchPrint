(() => {
  // 1. 界面预览切换
  const tabs = document.querySelectorAll('.preview-tab');
  const images = {
    main: document.getElementById('preview-main'),
    impose: document.getElementById('preview-impose'),
  };

  tabs.forEach((tab) => {
    tab.addEventListener('click', () => {
      const target = tab.getAttribute('data-preview');
      tabs.forEach((t) => {
        const active = t === tab;
        t.classList.toggle('is-active', active);
        t.setAttribute('aria-selected', String(active));
      });
      Object.entries(images).forEach(([key, img]) => {
        if (img) img.classList.toggle('is-active', key === target);
      });
    });
  });

  // 2. 动态拉取 GitHub 最新 Release 下载直链
  const GITHUB_LATEST = 'https://api.github.com/repos/CGodX/CCBatchPrint/releases/latest';

  fetch(GITHUB_LATEST, { headers: { Accept: 'application/vnd.github+json' } })
    .then((r) => (r.ok ? r.json() : null))
    .then((data) => {
      if (!data || !data.tag_name) return;
      const tag = data.tag_name.startsWith('v') ? data.tag_name : `v${data.tag_name}`;

      const heroVersion = document.getElementById('hero-version');
      const latestTag = document.getElementById('latest-tag');
      if (heroVersion) heroVersion.textContent = `最新版本 ${tag}`;
      if (latestTag) latestTag.textContent = tag;

      const assets = Array.isArray(data.assets) ? data.assets : [];
      const setupAsset = assets.find((a) => a.name && a.name.endsWith('-setup.exe'));
      const zipAsset = assets.find((a) => a.name && a.name.endsWith('.zip'));

      if (setupAsset && setupAsset.browser_download_url) {
        const setupBtn = document.getElementById('dl-win-setup');
        const heroBtn = document.getElementById('hero-download-btn');
        if (setupBtn) setupBtn.href = setupAsset.browser_download_url;
        if (heroBtn) {
          heroBtn.href = setupAsset.browser_download_url;
          heroBtn.setAttribute('target', '_blank');
          heroBtn.setAttribute('rel', 'noopener');
        }
      }
      if (zipAsset && zipAsset.browser_download_url) {
        const zipBtn = document.getElementById('dl-win-zip');
        if (zipBtn) zipBtn.href = zipAsset.browser_download_url;
      }
    })
    .catch(() => {});
})();
