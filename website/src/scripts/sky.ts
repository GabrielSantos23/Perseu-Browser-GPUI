// The interactive sky behind the main page's opening: the reference site's
// daytime clouds, kept alive by a shader. It drifts on a slow current, leans
// with the pointer by depth, and the pointer's wake stirs the clouds. Ported
// from the reference site's components/sky/clouds.tsx. It is a backdrop, so
// it never catches a click.

const PLAIN = "(pointer: coarse), (hover: none), (max-width: 720px)";

const VERT = `
attribute vec2 a_pos;
void main() {
  gl_Position = vec4(a_pos, 0.0, 1.0);
}
`;

/** Steps of the pointer's wake the shader remembers. */
const WAKE = 10;

const FRAG = `
precision highp float;

uniform sampler2D u_img;
uniform sampler2D u_field;
uniform vec2 u_res;
uniform vec2 u_img_size;
uniform float u_time;
uniform vec2 u_lean;
uniform vec4 u_wake[${WAKE}];
uniform float u_develop;
uniform vec3 u_ground;

const mat2 R = mat2(0.8, 0.6, -0.6, 0.8);

float hash(vec2 p) {
  return fract(sin(dot(p, vec2(41.31, 289.17))) * 26737.367);
}

float noise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  return mix(
    mix(hash(i), hash(i + vec2(1.0, 0.0)), f.x),
    mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), f.x),
    f.y
  );
}

float fbm(vec2 p) {
  float sum = 0.0;
  float amp = 0.5;
  for (int i = 0; i < 3; i++) {
    sum += amp * noise(p);
    p = R * p * 2.07 + 11.3;
    amp *= 0.5;
  }
  return sum;
}

// The screen (0..1, y down) onto the picture, covering it, a little larger
// than the screen so leaning never shows an edge.
vec2 cover(vec2 s) {
  float a = u_res.x / u_res.y;
  float A = u_img_size.x / u_img_size.y;
  vec2 ratio = vec2(min(a / A, 1.0), min(A / a, 1.0));
  vec2 anchor = vec2(0.5, 0.5);
  return (s - anchor) * ratio / 1.07 + anchor;
}

// How much a colour is cloud rather than sky: bright and unsaturated.
float cloudOf(vec3 c) {
  float lum = dot(c, vec3(0.299, 0.587, 0.114));
  float sat = max(c.r, max(c.g, c.b)) - min(c.r, min(c.g, c.b));
  return smoothstep(0.55, 0.92, lum) * (1.0 - smoothstep(0.12, 0.42, sat));
}

vec3 sky(vec2 s) {
  vec2 uv = cover(s);
  // Near is bright and low; the open dark is far. The depth is read from a
  // softened copy of the picture, so a whole bank of cloud drifts as one.
  float near = dot(texture2D(u_field, uv).rgb, vec3(0.299, 0.587, 0.114));
  float depth = mix(0.2, 1.0, smoothstep(0.02, 0.45, near)) * mix(0.55, 1.0, s.y);

  // The pointer's wake: each recent step pushes the air it passed through.
  float a = u_res.x / u_res.y;
  vec2 push = vec2(0.0);
  for (int i = 0; i < ${WAKE}; i++) {
    vec4 w = u_wake[i];
    vec2 d = (s - w.xy) * vec2(a, 1.0);
    push += w.zw * exp(-dot(d, d) * 26.0);
  }

  float t = u_time;
  vec2 q = uv * vec2(3.2, 5.0);
  vec2 current = vec2(fbm(q + vec2(t * 0.022, 0.0)), fbm(q + vec2(7.3, -t * 0.018))) - 0.5;

  uv += current * 0.011 * depth;
  uv.x += sin(t * 0.045) * 0.004 * depth;
  uv -= u_lean * vec2(0.014, 0.009) * depth;
  uv -= push * 0.028 * depth;
  vec3 c = texture2D(u_img, uv).rgb;

  // A breath of light on the cloud the pointer passes through.
  return c + cloudOf(c) * min(length(push), 0.3) * 0.22;
}

void main() {
  vec2 frag = vec2(gl_FragCoord.x, u_res.y - gl_FragCoord.y);
  vec3 col = sky(frag / u_res);

  // Arrive out of the page's ground, without drawing the picture in dots.
  col = mix(u_ground, col, u_develop);

  // A whisper of grain, so the gradients never band.
  col += (hash(frag + fract(u_time) * 61.0) - 0.5) * (2.0 / 255.0);
  gl_FragColor = vec4(col, 1.0);
}
`;

/** The page the sky dissolves into. */
const GROUND = [9 / 255, 9 / 255, 11 / 255];

/** The daytime sky, drawn at the source's own size. */
const SKY = "/sky/day-1672.jpg";

/** The softened copy the shader reads depth from. */
const FIELD_WIDTH = 240;
const FIELD_HEIGHT = 135;

/** Seconds the sky takes to arrive. */
const ARRIVAL = 1.9;

/** How long a step of the pointer's wake lasts, in seconds. */
const WAKE_LIFE = 1.4;

function compile(gl: WebGLRenderingContext, type: number, source: string): WebGLShader | null {
  const shader = gl.createShader(type);
  if (!shader) return null;
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    gl.deleteShader(shader);
    return null;
  }
  return shader;
}

function picture(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const image = new Image();
    image.decoding = "async";
    image.onload = () => resolve(image);
    image.onerror = reject;
    image.src = src;
  });
}

/**
 * The picture itself, plus a softened copy for the depth field: the clouds
 * are near and the open blue is far.
 */
async function landscape(): Promise<{ art: HTMLImageElement; field: HTMLCanvasElement }> {
  const art = await picture(SKY);

  const field = document.createElement("canvas");
  field.width = FIELD_WIDTH;
  field.height = FIELD_HEIGHT;
  const fieldCtx = field.getContext("2d");
  if (!fieldCtx) throw new Error("The sky needs a 2d context.");
  fieldCtx.imageSmoothingEnabled = true;
  fieldCtx.imageSmoothingQuality = "high";
  fieldCtx.drawImage(art, 0, 0, FIELD_WIDTH, FIELD_HEIGHT);

  return { art, field };
}

const easeOut = (t: number) => 1 - Math.pow(1 - Math.min(1, Math.max(0, t)), 3);

export function mountSky(holder: HTMLElement): () => void {
  const plain = window.matchMedia(PLAIN).matches;
  if (plain) {
    holder.dataset.plain = "";
    return () => {
      delete holder.dataset.plain;
    };
  }

  const canvas = document.createElement("canvas");
  canvas.className = "sky-canvas";
  canvas.setAttribute("aria-hidden", "true");
  holder.append(canvas);

  const gl = canvas.getContext("webgl", { alpha: false, antialias: false, powerPreference: "low-power" });
  const vert = gl && compile(gl, gl.VERTEX_SHADER, VERT);
  const frag = gl && compile(gl, gl.FRAGMENT_SHADER, FRAG);
  const program = gl?.createProgram();
  if (!gl || !vert || !frag || !program) {
    canvas.remove();
    holder.dataset.plain = "";
    return () => {
      delete holder.dataset.plain;
    };
  }
  gl.attachShader(program, vert);
  gl.attachShader(program, frag);
  gl.bindAttribLocation(program, 0, "a_pos");
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    gl.deleteShader(vert);
    gl.deleteShader(frag);
    gl.deleteProgram(program);
    canvas.remove();
    holder.dataset.plain = "";
    return () => {
      delete holder.dataset.plain;
    };
  }
  gl.useProgram(program);

  const buffer = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);

  const at = (name: string) => gl.getUniformLocation(program, name);
  const u = {
    res: at("u_res"),
    size: at("u_img_size"),
    time: at("u_time"),
    lean: at("u_lean"),
    wake: at("u_wake"),
    develop: at("u_develop"),
  };
  gl.uniform3fv(at("u_ground"), GROUND);
  gl.uniform1i(at("u_img"), 0);
  gl.uniform1i(at("u_field"), 1);

  const still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  const fine = window.matchMedia("(pointer: fine)").matches;
  const narrow = window.innerWidth < 900;

  let ratio = Math.min(window.devicePixelRatio || 1, 1.5) * (narrow ? 0.85 : 1);
  const size = () => {
    const box = holder.getBoundingClientRect();
    const width = Math.max(1, Math.round(box.width * ratio));
    const height = Math.max(1, Math.round(box.height * ratio));
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    }
    gl.viewport(0, 0, width, height);
    gl.uniform2f(u.res, width, height);
  };

  let ready = false;
  let alive = true;
  let visible = true;
  let born = 0;
  let frame = 0;
  let last = 0;
  let frames = 0;
  let slow = 0;
  let tick = 0;

  const aim = { x: 0, y: 0 };
  const lean = { x: 0, y: 0 };
  const wake = new Float32Array(WAKE * 4);
  const pace = new Float32Array(WAKE * 2);
  const ages = new Float32Array(WAKE).fill(WAKE_LIFE);
  let next = 0;
  let pointer: { x: number; y: number; t: number } | null = null;

  const draw = (time: number) => {
    frame = 0;
    if (!alive || !ready) return;
    const dt = last ? Math.min(0.05, (time - last) / 1000) : 1 / 60;
    last = time;
    if (!born) born = time;
    const age = (time - born) / 1000;

    lean.x += (aim.x - lean.x) * (1 - Math.exp(-dt * 2.4));
    lean.y += (aim.y - lean.y) * (1 - Math.exp(-dt * 2.4));
    let stirring = false;
    for (let i = 0; i < WAKE; i++) {
      ages[i] += dt;
      const life = Math.max(0, 1 - ages[i] / WAKE_LIFE);
      const fade = life * life * (3 - 2 * life);
      wake[i * 4 + 2] = pace[i * 2] * fade;
      wake[i * 4 + 3] = pace[i * 2 + 1] * fade;
      if (life > 0) stirring = true;
    }

    const develop = still ? 1 : easeOut(age / ARRIVAL);
    const settling = Math.abs(aim.x - lean.x) + Math.abs(aim.y - lean.y) > 0.001;
    const busy = develop < 1 || stirring || settling;
    tick += 1;
    if (!busy && tick % 2 === 1) {
      if (visible && !still) frame = requestAnimationFrame(draw);
      return;
    }
    gl.uniform1f(u.time, still ? 0 : age + 40);
    gl.uniform2f(u.lean, lean.x, lean.y);
    gl.uniform4fv(u.wake, wake);
    gl.uniform1f(u.develop, develop);
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    frames += 1;
    if (dt > (busy ? 1 / 40 : 1 / 20)) slow += 1;
    if (frames === 90) {
      if (slow > 30 && ratio > 0.6) {
        ratio = Math.max(0.6, ratio * 0.75);
        size();
      }
      frames = 0;
      slow = 0;
    }

    if (visible && (develop < 1 || stirring || settling || !still)) frame = requestAnimationFrame(draw);
  };
  const wakeUp = () => {
    if (!frame && visible && ready && alive) {
      last = 0;
      frame = requestAnimationFrame(draw);
    }
  };

  const move = (event: PointerEvent) => {
    const box = holder.getBoundingClientRect();
    const x = (event.clientX - box.left) / box.width;
    const y = (event.clientY - box.top) / box.height;
    aim.x = x * 2 - 1;
    aim.y = y * 2 - 1;
    const now = event.timeStamp;
    if (pointer && now > pointer.t) {
      const dt = Math.max(0.008, (now - pointer.t) / 1000);
      const prev = (next + WAKE - 1) % WAKE;
      const dx = x - wake[prev * 4];
      const dy = y - wake[prev * 4 + 1];
      if (dx * dx + dy * dy > 0.0004 || ages[prev] > 0.12) {
        wake[next * 4] = x;
        wake[next * 4 + 1] = y;
        pace[next * 2] = Math.max(-2.5, Math.min(2.5, (x - pointer.x) / dt)) * 0.12;
        pace[next * 2 + 1] = Math.max(-2.5, Math.min(2.5, (y - pointer.y) / dt)) * 0.12;
        ages[next] = 0;
        next = (next + 1) % WAKE;
      }
    }
    pointer = { x, y, t: now };
    wakeUp();
  };

  // Resizing clears the canvas, so the sky is drawn again at once, in the
  // same frame, rather than showing a blank one.
  const resize = new ResizeObserver(() => {
    size();
    if (!ready) return;
    cancelAnimationFrame(frame);
    frame = 0;
    draw(performance.now());
  });
  const sight = new IntersectionObserver(([entry]) => {
    visible = Boolean(entry?.isIntersecting) && !document.hidden;
    wakeUp();
  });
  const onVisibility = () => {
    visible = !document.hidden && holder.getBoundingClientRect().bottom > 0;
    wakeUp();
  };

  const texture = gl.createTexture();
  const fieldTexture = gl.createTexture();
  const upload = (target: WebGLTexture | null, unit: number, source: TexImageSource) => {
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, target);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, source);
  };

  const stop = () => {
    alive = false;
    cancelAnimationFrame(frame);
    resize.disconnect();
    sight.disconnect();
    document.removeEventListener("visibilitychange", onVisibility);
    window.removeEventListener("pointermove", move);
    gl.deleteTexture(texture);
    gl.deleteTexture(fieldTexture);
    gl.deleteBuffer(buffer);
    gl.deleteProgram(program);
    gl.deleteShader(vert);
    gl.deleteShader(frag);
    canvas.remove();
    delete holder.dataset.plain;
  };

  landscape()
    .then(({ art, field }) => {
      if (!alive) return;
      upload(texture, 0, art);
      upload(fieldTexture, 1, field);
      gl.uniform2f(u.size, art.naturalWidth, art.naturalHeight);
      size();
      ready = true;
      wakeUp();
    })
    .catch(() => {
      stop();
      holder.dataset.plain = "";
    });

  resize.observe(holder);
  sight.observe(holder);
  document.addEventListener("visibilitychange", onVisibility);
  if (fine && !still) window.addEventListener("pointermove", move, { passive: true });

  return stop;
}
