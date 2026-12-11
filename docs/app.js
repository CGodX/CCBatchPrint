(() => {
  // 1. 界面预览切换 & 高清大图 Lightbox
  const tabs = document.querySelectorAll('.preview-tab');
  const images = {
    main: document.getElementById('preview-main'),
    impose: document.getElementById('preview-impose'),
  };
  let activeKey = 'main';

  tabs.forEach((tab) => {
    tab.addEventListener('click', () => {
      activeKey = tab.getAttribute('data-preview');
      tabs.forEach((t) => {
        const active = t === tab;
        t.classList.toggle('is-active', active);
        t.setAttribute('aria-selected', String(active));
      });
      Object.entries(images).forEach(([key, img]) => {
        if (img) img.classList.toggle('is-active', key === activeKey);
      });
    });
  });

  const lightbox = document.getElementById('lightbox');
  const lbImg = document.getElementById('lightbox-img');
  const lbClose = document.getElementById('lightbox-close');
  const openLb = () => {
    const img = images[activeKey];
    if (!lightbox || !lbImg || !img) return;
    lbImg.src = img.src;
    lightbox.classList.add('is-open');
    lightbox.setAttribute('aria-hidden', 'false');
  };
  const closeLb = () => {
    if (!lightbox) return;
    lightbox.classList.remove('is-open');
    lightbox.setAttribute('aria-hidden', 'true');
  };
  document.getElementById('open-lightbox')?.addEventListener('click', openLb);
  document.querySelector('.preview-stage')?.addEventListener('click', openLb);
  lbClose?.addEventListener('click', closeLb);
  lightbox?.addEventListener('click', (e) => { if (e.target === lightbox) closeLb(); });
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape') closeLb(); });

  // 2. 3D 视差倾斜与高光反射
  const frame = document.getElementById('tilt-frame');
  const sheen = document.getElementById('tilt-sheen');
  if (frame && !window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
    frame.addEventListener('pointermove', (e) => {
      const r = frame.getBoundingClientRect();
      const px = (e.clientX - r.left) / r.width;
      const py = (e.clientY - r.top) / r.height;
      const rx = (0.5 - py) * 7;
      const ry = (px - 0.5) * 9;
      frame.style.transform = `rotateX(${rx.toFixed(2)}deg) rotateY(${ry.toFixed(2)}deg)`;
      if (sheen) {
        sheen.style.setProperty('--sx', `${(px * 100).toFixed(1)}%`);
        sheen.style.setProperty('--sy', `${(py * 100).toFixed(1)}%`);
      }
    });
    frame.addEventListener('pointerleave', () => {
      frame.style.transform = 'rotateX(0deg) rotateY(0deg)';
    });
  }

  // 3. Bento / Download 卡片鼠标光斑追踪
  document.querySelectorAll('.spotlight').forEach((card) => {
    card.addEventListener('pointermove', (e) => {
      const r = card.getBoundingClientRect();
      card.style.setProperty('--mx', `${e.clientX - r.left}px`);
      card.style.setProperty('--my', `${e.clientY - r.top}px`);
    }, { passive: true });
  });

  // 4. 在线智能拼版演示引擎（与软件 smart_nup 算法一致）
  const pgSheet = document.getElementById('pg-sheet');
  const pgGrid = document.getElementById('pg-grid');
  const pgOrient = document.getElementById('pg-orient');
  const pgSheets = document.getElementById('pg-sheets');
  const pgSaved = document.getElementById('pg-saved');

  let state = { count: 4, nup: 4, color: 'color' };

  function smartNup(n) {
    if (n <= 1) return 1;
    if (n <= 2) return 2;
    if (n <= 4) return 4;
    if (n <= 6) return 6;
    return 9;
  }

  function renderPlayground() {
    if (!pgSheet || !pgGrid) return;
    // 横版电子发票在各 N-up 下的最优方向与行列（与 Rust plan.rs 一致）
    const layouts = {
      1: { land: true,  cols: 1, rows: 1 },
      2: { land: false, cols: 1, rows: 2 },
      4: { land: true,  cols: 2, rows: 2 },
      6: { land: false, cols: 2, rows: 3 },
      9: { land: true,  cols: 3, rows: 3 },
    };
    const cfg = layouts[state.nup] || layouts[4];
    pgSheet.classList.toggle('is-landscape', cfg.land);
    pgSheet.classList.toggle('is-portrait', !cfg.land);
    pgSheet.classList.toggle('is-mono', state.color === 'mono');

    pgGrid.style.gridTemplateColumns = `repeat(${cfg.cols}, 1fr)`;
    pgGrid.style.gridTemplateRows = `repeat(${cfg.rows}, 1fr)`;

    const visible = Math.min(state.count, state.nup);
    pgGrid.innerHTML = '';
    for (let i = 1; i <= visible; i++) {
      const el = document.createElement('div');
      el.className = 'inv-card';
      el.innerHTML = `
        <div class="inv-head"><span>电子发票 #${i}</span><span>¥${(i * 128).toFixed(0)}</span></div>
        <div class="inv-lines"><span style="width:82%"></span><span style="width:60%"></span></div>
        <div class="inv-foot"><span>A5 横版</span><span class="inv-stamp"></span></div>
      `;
      pgGrid.appendChild(el);
    }

    const sheets = Math.ceil(state.count / state.nup);
    const saved = Math.max(0, Math.round((1 - sheets / state.count) * 100));
    if (pgOrient) pgOrient.textContent = cfg.land ? 'A4 横向（自动）' : 'A4 纵向（自动）';
    if (pgSheets) pgSheets.textContent = `${sheets} 张 A4`;
    if (pgSaved) pgSaved.textContent = saved > 0 ? `省 ${saved}%` : '标准单页';

    document.querySelectorAll('#pg-count-btns .seg-btn').forEach((b) => {
      b.classList.toggle('is-active', Number(b.dataset.count) === state.count);
    });
    document.querySelectorAll('#pg-nup-btns .seg-btn').forEach((b) => {
      b.classList.toggle('is-active', Number(b.dataset.nup) === state.nup);
    });
    document.querySelectorAll('#pg-color-btns .seg-btn').forEach((b) => {
      b.classList.toggle('is-active', b.dataset.color === state.color);
    });
  }

  document.querySelectorAll('#pg-count-btns .seg-btn').forEach((b) => {
    b.addEventListener('click', () => {
      state.count = Number(b.dataset.count);
      state.nup = smartNup(state.count);
      renderPlayground();
    });
  });
  document.querySelectorAll('#pg-nup-btns .seg-btn').forEach((b) => {
    b.addEventListener('click', () => {
      state.nup = Number(b.dataset.nup);
      renderPlayground();
    });
  });
  document.querySelectorAll('#pg-color-btns .seg-btn').forEach((b) => {
    b.addEventListener('click', () => {
      state.color = b.dataset.color;
      renderPlayground();
    });
  });
  renderPlayground();

  // 5. 滚动渐显
  const io = new IntersectionObserver((entries) => {
    entries.forEach((e) => {
      if (e.isIntersecting) {
        e.target.classList.add('is-visible');
        io.unobserve(e.target);
      }
    });
  }, { threshold: 0.08 });
  document.querySelectorAll('.reveal').forEach((el) => io.observe(el));

  // 6. 动态拉取 GitHub 最新 Release 下载直链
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
        ['dl-win-setup', 'hero-download-btn'].forEach((id) => {
          const btn = document.getElementById(id);
          if (btn) {
            btn.href = setupAsset.browser_download_url;
            btn.setAttribute('target', '_blank');
            btn.setAttribute('rel', 'noopener');
          }
        });
      }
      if (zipAsset && zipAsset.browser_download_url) {
        ['dl-win-zip', 'hero-zip-btn'].forEach((id) => {
          const btn = document.getElementById(id);
          if (btn) {
            btn.href = zipAsset.browser_download_url;
            btn.setAttribute('target', '_blank');
            btn.setAttribute('rel', 'noopener');
          }
        });
      }
    })
    .catch(() => {});
})();
