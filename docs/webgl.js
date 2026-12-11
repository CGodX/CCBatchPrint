// CCBatchPrint WebGL Volumetric Aurora & Blueprint Grid Shader
(() => {
  const canvas = document.getElementById('bg-canvas');
  if (!canvas) return;
  if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;

  const gl = canvas.getContext('webgl', { alpha: false, antialias: false, powerPreference: 'high-performance' });
  if (!gl) return;

  const vertSrc = `
    attribute vec2 a_pos;
    varying vec2 v_uv;
    void main() {
      v_uv = a_pos * 0.5 + 0.5;
      gl_Position = vec4(a_pos, 0.0, 1.0);
    }
  `;

  const fragSrc = `
    precision highp float;
    varying vec2 v_uv;
    uniform vec2 u_res;
    uniform float u_time;
    uniform vec2 u_mouse;
    uniform float u_scroll;

    // 2D Simplex-like hash & noise
    vec2 hash(vec2 p) {
      p = vec2(dot(p, vec2(127.1, 311.7)), dot(p, vec2(269.5, 183.3)));
      return -1.0 + 2.0 * fract(sin(p) * 43758.5453123);
    }

    float noise(vec2 p) {
      vec2 i = floor(p);
      vec2 f = fract(p);
      vec2 u = f * f * (3.0 - 2.0 * f);
      return mix(
        mix(dot(hash(i + vec2(0.0, 0.0)), f - vec2(0.0, 0.0)),
            dot(hash(i + vec2(1.0, 0.0)), f - vec2(1.0, 0.0)), u.x),
        mix(dot(hash(i + vec2(0.0, 1.0)), f - vec2(0.0, 1.0)),
            dot(hash(i + vec2(1.0, 1.0)), f - vec2(1.0, 1.0)), u.x),
        u.y
      );
    }

    float fbm(vec2 p) {
      float v = 0.0;
      float a = 0.5;
      mat2 rot = mat2(0.80, 0.60, -0.60, 0.80);
      for (int i = 0; i < 4; i++) {
        v += a * noise(p);
        p = rot * p * 2.04 + vec2(1.7, 9.2);
        a *= 0.5;
      }
      return v;
    }

    void main() {
      vec2 uv = gl_FragCoord.xy / u_res.xy;
      float aspect = u_res.x / max(u_res.y, 1.0);
      vec2 p = (uv - 0.5) * vec2(aspect, 1.0);
      vec2 m = (u_mouse - 0.5) * vec2(aspect, 1.0);

      float t = u_time * 0.14;

      // Domain-warped volumetric fluid field
      vec2 q = vec2(
        fbm(p * 1.45 + vec2(0.0, t * 0.6)),
        fbm(p * 1.45 + vec2(5.2, -t * 0.45))
      );
      vec2 r = vec2(
        fbm(p * 1.6 + 2.4 * q + vec2(1.7, 9.2) + t * 0.35),
        fbm(p * 1.6 + 2.4 * q + vec2(8.3, 2.8) - t * 0.30)
      );
      float f = fbm(p * 1.4 + 2.0 * r);

      // Optical ribbon caustics
      float ribbon1 = exp(-abs(p.y + 0.15 * sin(p.x * 2.2 + t * 2.0) + 0.35 * f) * 5.2);
      float ribbon2 = exp(-abs(p.y - 0.22 + 0.18 * cos(p.x * 1.8 - t * 1.6) - 0.30 * q.x) * 6.0);

      // Deep obsidian base
      vec3 col = vec3(0.022, 0.028, 0.052);
      // Electric sapphire & cyan-violet aurora
      vec3 cBlue   = vec3(0.11, 0.36, 0.96);
      vec3 cCyan   = vec3(0.06, 0.72, 0.94);
      vec3 cViolet = vec3(0.45, 0.24, 0.92);

      col += cBlue   * smoothstep(-0.35, 0.75, f) * 0.34;
      col += cCyan   * ribbon1 * 0.34;
      col += cViolet * ribbon2 * 0.26;

      // Interactive cursor light-well
      float dMouse = length(p - m);
      float glow = exp(-dMouse * 2.6);
      col += mix(cCyan, cBlue, 0.45) * glow * 0.32;

      // Subtle architectural blueprint dot grid
      vec2 gridPx = gl_FragCoord.xy / 32.0;
      vec2 cell = fract(gridPx) - 0.5;
      float dotMask = smoothstep(0.085, 0.03, length(cell));
      float gridFade = 0.07 + glow * 0.22 + ribbon1 * 0.10;
      col += vec3(0.48, 0.68, 1.0) * dotMask * gridFade;

      // Fine horizontal scanline sheen
      float scan = 0.985 + 0.015 * sin(gl_FragCoord.y * 0.75);
      col *= scan;

      // Soft bottom fade into page background (#07090f)
      float bottomFade = smoothstep(0.0, 0.32, uv.y);
      vec3 bgEnd = vec3(0.027, 0.035, 0.059);
      col = mix(bgEnd, col, bottomFade * clamp(1.0 - u_scroll * 0.65, 0.25, 1.0));

      // Vignette
      float vig = 1.0 - dot(uv - 0.5, uv - 0.5) * 0.85;
      col *= clamp(vig, 0.55, 1.0);

      gl_FragColor = vec4(col, 1.0);
    }
  `;

  function compile(type, src) {
    const s = gl.createShader(type);
    gl.shaderSource(s, src);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) return null;
    return s;
  }

  const vs = compile(gl.VERTEX_SHADER, vertSrc);
  const fs = compile(gl.FRAGMENT_SHADER, fragSrc);
  if (!vs || !fs) return;

  const prog = gl.createProgram();
  gl.attachShader(prog, vs);
  gl.attachShader(prog, fs);
  gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) return;
  gl.useProgram(prog);

  const buf = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buf);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, -1, 1, 1, -1, 1, 1]), gl.STATIC_DRAW);
  const aPos = gl.getAttribLocation(prog, 'a_pos');
  gl.enableVertexAttribArray(aPos);
  gl.vertexAttribPointer(aPos, 2, gl.FLOAT, false, 0, 0);

  const uRes = gl.getUniformLocation(prog, 'u_res');
  const uTime = gl.getUniformLocation(prog, 'u_time');
  const uMouse = gl.getUniformLocation(prog, 'u_mouse');
  const uScroll = gl.getUniformLocation(prog, 'u_scroll');

  const mouse = { x: 0.62, y: 0.58, tx: 0.62, ty: 0.58 };
  window.addEventListener('pointermove', (e) => {
    mouse.tx = e.clientX / Math.max(window.innerWidth, 1);
    mouse.ty = 1.0 - e.clientY / Math.max(window.innerHeight, 1);
  }, { passive: true });

  function resize() {
    const dpr = Math.min(window.devicePixelRatio || 1, 1.5);
    const w = Math.floor(canvas.clientWidth * dpr);
    const h = Math.floor(canvas.clientHeight * dpr);
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
      gl.viewport(0, 0, w, h);
    }
  }
  resize();
  window.addEventListener('resize', resize, { passive: true });

  let start = performance.now();
  let running = true;
  document.addEventListener('visibilitychange', () => { running = !document.hidden; });

  function frame(now) {
    requestAnimationFrame(frame);
    if (!running) return;
    const scrollRatio = Math.min(window.scrollY / Math.max(window.innerHeight, 1), 1.5);
    if (scrollRatio > 1.45) return; // 滚出首屏暂停渲染省电

    mouse.x += (mouse.tx - mouse.x) * 0.06;
    mouse.y += (mouse.ty - mouse.y) * 0.06;

    gl.uniform2f(uRes, canvas.width, canvas.height);
    gl.uniform1f(uTime, (now - start) * 0.001);
    gl.uniform2f(uMouse, mouse.x, mouse.y);
    gl.uniform1f(uScroll, scrollRatio);
    gl.drawArrays(gl.TRIANGLES, 0, 6);
  }
  requestAnimationFrame(frame);
})();
