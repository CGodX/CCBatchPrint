// A stack of luminous, curling sheets. The canvas never captures page input.
(() => {
  const canvas = document.getElementById('bg-canvas');
  const hero = canvas.parentElement;
  const intro = hero.querySelector('.intro');
  const workspace = hero.querySelector('.workspace');
  const control = hero.querySelector('.motion');
  const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)');
  const narrow = matchMedia('(max-width: 800px)');
  const gl = canvas.getContext('webgl', { alpha: false, antialias: false, depth: false });
  if (!gl || !window.ResizeObserver || !window.IntersectionObserver) return;

  const vertex = `
    attribute vec2 position;
    varying vec2 uv;
    void main() {
      uv = position * .5 + .5;
      gl_Position = vec4(position, 0., 1.);
    }
  `;

  const fragment = `
    precision highp float;
    varying vec2 uv;
    uniform vec2 size;
    uniform vec3 pointer;
    uniform vec4 copyBox;
    uniform float time, scroll, mobile;

    float square(float v) { return v*v; }

    // Each band twists around its spine. The variable width bunches the
    // fine paper edges together at a fold, concentrating their light.
    vec3 sheet(float y, float spine, float width, float phase, vec3 tint) {
      float spread = .02 + abs(width);
      float d = (y - spine) / spread;
      float edge = abs(d);
      float shine = exp(-edge * 2.4);
      float thread = fract(d * 6. + phase * .17);
      float aa = min(1., 7. / (size.y * spread));
      float lines = 1. - smoothstep(.0, .065 + aa, abs(thread - .5));
      float film = (1. - smoothstep(.03, 1., edge)) * (.48 + .4 * sin(d * 5. + phase));
      float pulse = pow(.5 + .5*cos(12.*uv.x - time*1.65 + phase*.21), 16.);
      float rim = exp(-abs(y - spine) * 340.) * (.78 + .66*pulse);
      float light = .17 * film + .32 * shine + .32 * lines * shine * (1. - aa);
      return tint * (light + .16 * exp(-edge * .8)) + (.36 + .65 * tint) * rim;
    }

    float hash(vec2 p) {
      vec3 s = fract(p.xyx * vec3(.1031, .1030, .0973));
      s += dot(s, s.yzx + 33.33);
      return fract((s.x + s.y) * s.z);
    }

    float dust(vec2 coord, float t) {
      vec2 cell = floor(coord);
      float seed = hash(cell);
      vec2 center = .5 + .36 * sin(vec2(53., 75.) * seed + t);
      float r = length(fract(coord) - center);
      return smoothstep(.44, 1., seed) * (.6 + .4 * sin(t*2. + seed*42.))
        * (1. - smoothstep(.003, .032, r) + .15 * exp(-r * 12.));
    }

    void main() {
      float t = time * .45;
      vec2 delta = (uv - pointer.xy) * vec2(size.x / size.y, 1.);
      float radius = length(delta);
      float wake = pointer.z * exp(-radius * 4.);
      float ripple = wake * sin(radius * 36. - time * 3.);
      float x = uv.x + .014 * ripple + .035 * sin(.56*t) + scroll * .05;
      float y = uv.y + .028 * ripple + scroll * .09;
      float wave = sin(8.*x - .82*t) * .04;
      float arch = smoothstep(.18, .77, x);
      float lower = .052 + .38 * square(1. - smoothstep(-.22, .26, x))
        + .58 * smoothstep(.35, 1.13, x) + wave;
      float upper = .015 + 1.16 * arch + .075*sin(9.*x + t*.66);
      float curl = .76 + .28*sin(5.*x + t*.48) + .09*cos(12.*x + t*.63);
      if (mobile > .5) {
        lower = .12 + .055 * sin(x*5. + t);
        upper = .29 + .21 * x + .06*sin(x*5.5 + t);
        curl = .49 + .09*cos(5.*x + .65*t);
      }

      vec3 aqua = vec3(.05, .88, 1.);
      vec3 blue = vec3(.055, .25, 1.);
      vec3 violet = vec3(.56, .17, 1.);
      vec3 color = vec3(.017, .035, .092);
      color += vec3(.018, .045, .14) * exp(-4. * length(uv - vec2(.24, .53)));
      color += vec3(.07, .055, .23) * exp(-5. * length(uv - vec2(.8, .82)));
      color += vec3(.04, .15, .28) * wake;

      vec3 beams = sheet(y, curl, .15 + .10*sin(6.*x+t), 3.*x-t, mix(violet, blue, .5+.5*cos(6.*x+t)));
      beams += sheet(y, upper, .19 + .14*cos(7.*x+t), 8.*x+t, mix(blue, aqua, .52+.48*cos(13.*x-t)));
      beams += sheet(y, lower + .072*cos(x*11.+t), .23*sin(4.*x-t*.46), t-6.*x, mix(violet, blue, arch));
      beams += sheet(y, lower, .23*cos(8.*x+t*.61), 9.*x-t, mix(aqua, violet, .5+.5*sin(9.*x-t)));

      // Keep the moving highlights outside the text even as translations reflow.
      vec2 gap = abs(uv - copyBox.xy) - copyBox.zw;
      float exposure = smoothstep(-.015, .078, length(max(gap, 0.)));
      color += min(beams, vec3(1.28)) * (.095 + exposure * 1.24);
      vec2 pixels = uv * size + 12.*pointer.xy*pointer.z;
      float sparks = dust(pixels/43. + vec2(-t*.18, t*.25), t);
      color += vec3(.66,.86,1.) * sparks * (.22 + exposure + .4*wake);
      color += .007 * (hash(gl_FragCoord.xy) - .5);
      gl_FragColor = vec4(color, 1.);
    }
  `;

  function createProgram() {
    const program = gl.createProgram();
    for (const [type, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
      const shader = gl.createShader(type);
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
      gl.deleteShader(shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      console.warn('WebGL:', gl.getProgramInfoLog(program));
      gl.deleteProgram(program);
      return null;
    }
    gl.useProgram(program);
    // One oversize triangle covers the canvas without a diagonal seam.
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    const position = gl.getAttribLocation(program, 'position');
    gl.enableVertexAttribArray(position);
    gl.vertexAttribPointer(position, 2, gl.FLOAT, false, 0, 0);
    const uniforms = {};
    for (const key of ['time', 'size', 'pointer', 'scroll', 'mobile', 'copyBox']) {
      uniforms[key] = gl.getUniformLocation(program, key);
    }
    return uniforms;
  }

  let uniforms;
  let visible = true;
  let paused = reducedMotion.matches;
  let frameId = 0;
  let lastTime = 0;
  let seconds = 0;
  let scroll = 0;
  let x = .5, y = .5, intensity = 0;
  let targetX = x, targetY = y, targetIntensity = 0;

  function draw() {
    gl.uniform2f(uniforms.size, canvas.width, canvas.height);
    gl.uniform3f(uniforms.pointer, x, y, intensity);
    gl.uniform1f(uniforms.time, seconds);
    gl.uniform1f(uniforms.scroll, scroll);
    gl.uniform1f(uniforms.mobile, narrow.matches ? 1 : 0);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  function animate(now) {
    frameId = requestAnimationFrame(animate);
    const elapsed = now - lastTime;
    if (elapsed < (narrow.matches ? 32 : 16)) return;
    lastTime = now;
    const dt = Math.min(elapsed, 64) / 1000;
    const ease = 1 - Math.exp(-dt * 6);
    seconds += dt;
    x += (targetX - x) * ease;
    y += (targetY - y) * ease;
    intensity += (targetIntensity - intensity) * ease;
    if (intensity > .001 && !narrow.matches) {
      workspace.style.setProperty('--pitch', (y - .5) * intensity * 7 + 'deg');
      workspace.style.setProperty('--yaw', (x - .66) * intensity * 9 + 'deg');
    }
    draw();
  }

  function sync() {
    cancelAnimationFrame(frameId);
    control.setAttribute('aria-pressed', String(!paused));
    if (paused || narrow.matches) {
      workspace.style.removeProperty('--pitch');
      workspace.style.removeProperty('--yaw');
    }
    if (!uniforms || document.hidden || !visible) return;
    draw();
    if (!paused) frameId = requestAnimationFrame(animate);
  }

  function updateScroll() {
    if (paused || !visible) return;
    const rect = canvas.getBoundingClientRect();
    scroll = Math.max(0, -rect.top / rect.height);
  }

  function resize() {
    const { width: w, height: h, left, top } = canvas.getBoundingClientRect();
    if (!uniforms || !w || !h) return;
    const scale = Math.min(devicePixelRatio, 1.5, Math.sqrt(1500000 / (w*h)));
    const width = Math.round(w * scale), height = Math.round(h * scale);
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    }
    gl.viewport(0, 0, canvas.width, canvas.height);
    const copy = intro.getBoundingClientRect();
    gl.uniform4f(uniforms.copyBox,
      (copy.left - left + copy.width / 2) / w, 1 - (copy.top - top + copy.height / 2) / h,
      copy.width / (2*w), copy.height / (2*h));
    updateScroll();
    sync();
  }

  function init() {
    uniforms = createProgram();
    if (!uniforms) return;
    canvas.hidden = false;
    control.hidden = false;
    resize();
  }
  canvas.addEventListener('webglcontextlost', event => {
    event.preventDefault();
    cancelAnimationFrame(frameId);
    uniforms = null;
    workspace.style.removeProperty('--pitch');
    workspace.style.removeProperty('--yaw');
    control.hidden = true;
    canvas.hidden = true;
  });
  canvas.addEventListener('webglcontextrestored', init);
  control.addEventListener('click', () => {
    paused = !paused;
    sync();
  });
  reducedMotion.addEventListener('change', event => {
    paused = event.matches;
    sync();
  });
  function follow(event) {
    const rect = canvas.getBoundingClientRect();
    targetX = (event.clientX - rect.left) / rect.width;
    targetY = 1 - (event.clientY - rect.top) / rect.height;
    targetIntensity = 1;
  }
  hero.addEventListener('pointermove', follow, { passive: true });
  hero.addEventListener('pointerdown', follow, { passive: true });
  hero.addEventListener('pointerleave', () => { targetIntensity = 0; });
  window.addEventListener('scroll', updateScroll, { passive: true });
  document.addEventListener('visibilitychange', sync);
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    updateScroll();
    sync();
  }).observe(hero);
  const observer = new ResizeObserver(resize);
  observer.observe(canvas);
  observer.observe(intro);
  init();
})();
