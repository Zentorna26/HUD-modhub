import { useEffect, useRef, useState, type RefObject } from 'react';
import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { RoomEnvironment } from 'three/addons/environments/RoomEnvironment.js';
import type { Scene } from './api';

/** Фарбування, які гра дозволяє обрати в збройовому магазині: рядки палітри. */
const TINTS = ['Звичайне', 'Зелене', 'Золоте', 'Рожеве', 'Армійське', 'LSPD', 'Помаранчеве', 'Платинове'];
/** Скільки світла гра додає на одиницю сили. День підібрано за скріншотом похмурої погоди; ніч поки лише припущення. */
const SUN = 0.115, MOON = 0.35;
export type Found = Record<string, string>;
export type Shoot = () => string | null;
/** Модель із гри. `rev` змінюється, коли треба перечитати файли; `shoot` робить знімок для обкладинки. */
export function Preview({ id, rev, load: read, shoot, glow, hot, found, ready }: { /** Модель намальовано або її немає. */ ready?: () => void; /** Своя сила світіння: ознака матеріалу → сила. */ glow?: Record<string, number>; /** Матеріал, який треба виділити. */ hot?: string | null; /** Повідомляє колір кожного світного матеріалу на моделі. */ found?: (f: Found) => void; id: string; rev: number; load: (id: string) => Promise<Scene>; shoot?: RefObject<Shoot | null> }) {
  const box = useRef<HTMLDivElement>(null);
  const halo = useRef<HTMLCanvasElement>(null);
  const day = useRef({ k: { value: SUN }, halo: { value: 0 } });
  const lamps = useRef(new Map<string, { value: number; author: number }[]>());
  const dims = useRef<{ key: string | null; set: (v: number) => void }[]>([]);
  const light = useRef<(night: boolean) => void>(() => {});
  const [night, setNight] = useState(false);
  const [lit, setLit] = useState(false);
  const tell = useRef(found);
  tell.current = found;
  const done = useRef(ready);
  done.current = ready;
  const three = useRef<{ group: THREE.Group; frame: () => void; fit: () => void } | null>(null);
  const tint = useRef({ value: 0 });
  const [row, setRow] = useState(0);
  const [tints, setTints] = useState(false);
  const [notes, setNotes] = useState<string[]>([]);
  const shown = useRef('');
  const [msg, setMsg] = useState('Завантажуємо модель…');

  useEffect(() => {
    const el = box.current!;
    let gl: THREE.WebGLRenderer;
    try { gl = new THREE.WebGLRenderer({ antialias: true, alpha: true }); } catch { setMsg('3D-перегляд недоступний: відеокарта не підтримує WebGL'); return; }
    gl.setPixelRatio(Math.min(devicePixelRatio, 2));
    // Без кінематографічної обробки, щоб кольори збігалися з PNG.
    gl.toneMapping = THREE.NoToneMapping;
    el.append(gl.domElement);
    const scene = new THREE.Scene();
    const pm = new THREE.PMREMGenerator(gl);
    scene.environment = pm.fromScene(new RoomEnvironment(), 0.04).texture;
    scene.environmentIntensity = 0.5;
    const key = new THREE.DirectionalLight(0xffffff, 1.5);
    key.position.set(1, 2, 3);
    scene.add(key);
    light.current = (n) => { scene.environmentIntensity = n ? 0.1 : 0.5; key.intensity = n ? 0.18 : 1.5; day.current.k.value = n ? MOON : SUN; };
    const cam = new THREE.PerspectiveCamera(28, 1, 0.01, 20);
    const ctl = new OrbitControls(cam, gl.domElement);
    ctl.enablePan = false;
    const group = new THREE.Group();
    group.rotation.x = -Math.PI / 2; // у грі вгору дивиться Z
    scene.add(group);
    // Малюємо лише коли щось змінилося, щоб не навантажувати відеокарту.
    const black = new THREE.MeshBasicMaterial({ color: 0 });
    // Ореол неону: той самий кадр, де світне лишається, а решта чорна. Розмиває його CSS.
    const glow = () => {
      const c = halo.current, all = group.children as THREE.Mesh[];
      if (!c) return;
      const on = all.some((o) => o.userData.glow);
      c.style.display = on ? '' : 'none';
      if (!on) return;
      const old = all.map((o) => o.material);
      for (const o of all) if (!o.userData.glow) { const m = o.material as THREE.Material; black.side = m.side; o.material = black; }
      // Ореол з'являється лише від справді яскравого світла.
      day.current.halo.value = 1;
      gl.render(scene, cam);
      day.current.halo.value = 0;
      c.width = Math.max(1, gl.domElement.width >> 2); c.height = Math.max(1, gl.domElement.height >> 2);
      c.getContext('2d')!.drawImage(gl.domElement, 0, 0, c.width, c.height);
      all.forEach((o, i) => { o.material = old[i]; });
    };
    const frame = () => { glow(); gl.render(scene, cam); };
    ctl.addEventListener('change', frame);
    let size = new THREE.Vector3(0.8, 0.3, 0.1);
    const fit = () => {
      const b = new THREE.Box3().setFromObject(group);
      if (b.isEmpty()) return;
      size = b.getSize(new THREE.Vector3());
      const c = b.getCenter(new THREE.Vector3());
      const t = Math.tan((cam.fov * Math.PI) / 360);
      const d = Math.max(size.y / 2 / t, size.x / 2 / t / cam.aspect) * 1.12 + size.z / 2 + size.x * 0.1;
      ctl.target.copy(c);
      cam.position.set(c.x + d * 0.18, c.y + d * 0.12, c.z + d * 0.97);
      ctl.minDistance = d * 0.25;
      ctl.maxDistance = d * 1.6;
      ctl.update();
      frame();
    };
    const ro = new ResizeObserver(() => {
      gl.setSize(el.clientWidth, el.clientHeight);
      cam.aspect = el.clientWidth / Math.max(1, el.clientHeight);
      cam.updateProjectionMatrix();
      fit();
    });
    ro.observe(el);
    three.current = { group, frame, fit };
    if (shoot) shoot.current = () => {
      if (!group.children.length) return null;
      const [w, h, old] = [960, 414, cam.aspect];
      const place = cam.position.clone(), limits = [ctl.minDistance, ctl.maxDistance];
      gl.setPixelRatio(1); gl.setSize(w, h, false); cam.aspect = w / h; cam.updateProjectionMatrix(); fit();
      cam.position.sub(ctl.target).multiplyScalar(1.14).add(ctl.target); frame();
      const c = document.createElement('canvas');
      c.width = w; c.height = h;
      const g = c.getContext('2d')!;
      g.fillStyle = '#09100E'; g.fillRect(0, 0, w, h);
      const glow = g.createRadialGradient(w / 2, h * 0.55, 0, w / 2, h * 0.55, w * 0.5);
      glow.addColorStop(0, 'rgba(87,241,219,.2)'); glow.addColorStop(1, 'rgba(87,241,219,0)');
      g.fillStyle = glow; g.fillRect(0, 0, w, h);
      g.drawImage(gl.domElement, 0, 0, w, h);
      if (halo.current && halo.current.style.display !== 'none') { g.globalCompositeOperation = 'screen'; g.filter = 'blur(10px)'; g.drawImage(halo.current, 0, 0, w, h); g.filter = 'none'; g.globalCompositeOperation = 'source-over'; }
      gl.setPixelRatio(Math.min(devicePixelRatio, 2)); gl.setSize(el.clientWidth, el.clientHeight); cam.aspect = old; cam.updateProjectionMatrix(); cam.position.copy(place);
      // Межі наближення порахувалися для знімка, а він ширший за вікно.
      [ctl.minDistance, ctl.maxDistance] = limits; ctl.update(); frame();
      return c.toDataURL('image/jpeg', 0.88);
    };
    return () => { three.current = null; if (shoot) shoot.current = null; shown.current = ''; ro.disconnect(); ctl.dispose(); clear(group); black.dispose(); pm.dispose(); gl.dispose(); gl.domElement.remove(); };
  }, [shoot]);

  useEffect(() => {
    let live = true;
    read(id).then(async (s) => {
      const tex = await load(s);
      const t = three.current;
      if (!live) return;
      if (!t) { done.current?.(); return; }
      clear(t.group);
      lamps.current.clear(); dims.current = [];
      for (const p of s.parts) for (const m of p.model.meshes) {
        const map = m.diffuse ? tex.get(m.diffuse) : undefined;
        const bump = m.normal ? tex.get(m.normal) : undefined;
        const g = new THREE.BufferGeometry();
        g.setAttribute('position', new THREE.Float32BufferAttribute(m.positions, 3));
        g.setAttribute('normal', new THREE.Float32BufferAttribute(m.normals, 3));
        g.setAttribute('uv', new THREE.Float32BufferAttribute(m.uvs, 2));
        g.setIndex(m.indices);
        const pal = m.palette ? tex.get(m.palette) : undefined;
        const decal = m.bucket === 2 || !!m.diffuse?.toLowerCase().includes('decal');
        const clear = decal || m.bucket === 1;
        // Текстуру не знайшли: показуємо форму сірою, а наліпку пропускаємо.
        if (!map && decal) continue;
        if (map) map.colorSpace = THREE.SRGBColorSpace;
        // Гра малює лише лицьовий бік граней. На цьому тримаються скіни з контуром.
        const side = m.bucket === 3 || m.bucket === 1 ? THREE.DoubleSide : THREE.FrontSide;
        const neon = m.emissive > 0 && !!map;
        const mat = neon ? new THREE.MeshBasicMaterial({ map, transparent: clear, depthWrite: !clear, side }) : new THREE.MeshStandardMaterial({ map: map ?? null, color: map ? 0xffffff : 0x6b7572, normalMap: bump ?? null, normalScale: new THREE.Vector2(1, -1), metalness: 0.1, roughness: 0.55, transparent: clear, depthWrite: !clear, alphaTest: m.bucket === 3 ? 0.33 : 0, polygonOffset: decal, polygonOffsetFactor: -2, side });
        if (pal) { pal.colorSpace = THREE.SRGBColorSpace; pal.minFilter = pal.magFilter = THREE.NearestFilter; pal.generateMipmaps = false; }
        // Альфа суцільних текстур — це номер кольору в палітрі, а не прозорість: гра множить на нього колір.
        const code = (pal && !clear ? 'diffuseColor.rgb *= texture2D(uPal, vec2((floor(diffuseColor.a * 255.0 + 0.5) - 31.5) / 128.0, (uRow + 0.5) / uRows)).rgb;\n' : '')
          // Що більша сила, то ближче до повної яскравості. Колір тут уже лінійний.
          + (neon ? 'diffuseColor.rgb = 1.0 - exp(-uK * uPower * diffuseColor.rgb); diffuseColor.rgb = mix(diffuseColor.rgb, pow(diffuseColor.rgb, vec3(4.0)), uHalo) * uDim;\n' : '')
          + (clear || m.bucket === 3 ? '' : 'diffuseColor.a = 1.0;');
        const power = { value: m.emissive, author: m.emissive }, dim = { value: 1 };
        if (neon && m.glow) lamps.current.set(m.glow, [...(lamps.current.get(m.glow) ?? []), power]);
        dims.current.push({ key: neon ? m.glow : null, set: (v) => { dim.value = v; if (!neon) (mat as THREE.MeshStandardMaterial).color.setHex(map ? 0xffffff : 0x6b7572).multiplyScalar(v); } });
        if (map && code) {
          mat.onBeforeCompile = (x) => {
            if (neon) { Object.assign(x.uniforms, { uPower: power, uDim: dim, uK: day.current.k, uHalo: day.current.halo }); x.fragmentShader = 'uniform float uPower; uniform float uDim; uniform float uK; uniform float uHalo;\n' + x.fragmentShader; }
            if (pal) { x.uniforms.uPal = { value: pal }; x.uniforms.uRow = tint.current; x.uniforms.uRows = { value: (pal.image as HTMLImageElement).height }; x.fragmentShader = 'uniform sampler2D uPal; uniform float uRow; uniform float uRows;\n' + x.fragmentShader; }
            x.fragmentShader = x.fragmentShader.replace('#include <map_fragment>', `#include <map_fragment>\n${code}`);
          };
          mat.customProgramCacheKey = () => code;
        }
        const o = new THREE.Mesh(g, mat);
        o.userData.glow = neon;
        o.position.set(...p.at);
        t.group.add(o);
      }
      setNotes(s.notes);
      setLit(lamps.current.size > 0);
      tell.current?.(colors(s, tex));
      paint.current();
      setTints(s.parts.some((p) => p.model.meshes.some((m) => !!m.palette && varied(tex.get(m.palette)))));
      // Автори ховають зайві деталі порожньою моделлю.
      setMsg(t.group.children.length ? '' : 'Модель порожня: автор пака сховав цю деталь');
      if (shown.current !== id) { shown.current = id; t.fit(); } else t.frame();
      done.current?.();
    }).catch((e) => { if (live) { setMsg(String(e)); done.current?.(); } });
    return () => { live = false; };
  }, [id, rev, read]);

  const paint = useRef(() => {});
  paint.current = () => {
    for (const [k, l] of lamps.current) for (const u of l) u.value = glow?.[k] ?? u.author;
    for (const d of dims.current) d.set(!hot || d.key === hot ? 1 : 0.12);
  };
  useEffect(() => { paint.current(); three.current?.frame(); }, [glow, hot]);
  useEffect(() => { light.current(night); three.current?.frame(); }, [night]);
  useEffect(() => { tint.current.value = row; three.current?.frame(); }, [row]);

  return (
    <div className="relative flex-1 min-h-[300px] rounded-md bg-surface-container-lowest border border-outline-variant/40 overflow-hidden" style={{ backgroundImage: 'radial-gradient(ellipse 60% 70% at 50% 55%, rgba(87,241,219,.13), transparent)' }}>
      <div ref={box} className="absolute inset-0 cursor-grab active:cursor-grabbing" role="img" aria-label="3D-модель зброї зі скіном" />
      <canvas ref={halo} className="absolute inset-0 w-full h-full pointer-events-none" style={{ display: 'none', filter: 'blur(9px)', mixBlendMode: 'screen' }} />
      {lit && !msg && <div role="group" aria-label="Освітлення" className="absolute top-3 left-3 flex gap-gutter-xs p-gutter-xs rounded-full border border-outline-variant/60 bg-surface-dim/80">{([[false, 'День'], [true, 'Ніч']] as const).map(([v, t]) => <button key={t} aria-pressed={night === v} title={v ? 'Приблизно: з нічною грою ще не звірено' : 'Приблизно, за похмурим днем у грі'} onClick={() => setNight(v)} className={`btn px-gutter-md py-1 !rounded-full text-label-sm border ${night === v ? 'bg-primary-container border-primary/50 text-on-primary-container' : 'border-transparent text-on-surface-variant hover:text-on-surface'}`}>{t}</button>)}</div>}
      {tints && !msg && <label className="absolute top-3 right-3 flex items-center gap-gutter-sm text-label-sm text-on-surface-variant">Фарбування в грі<select className="field !w-auto !py-1" value={row} onChange={(e) => setRow(+e.target.value)}>{TINTS.map((n, i) => <option key={n} value={i}>{n}</option>)}</select></label>}
      {!msg && !!notes.length && <div className="absolute inset-x-0 bottom-0 flex flex-col gap-gutter-xs p-gutter-sm bg-surface-dim/85 text-body-sm text-warning select-text break-words">{notes.map((n) => <p key={n}>{n}</p>)}</div>}
      {msg && <p className="absolute inset-0 flex items-center justify-center p-gutter-lg text-center text-on-surface-variant">{msg}</p>}
    </div>
  );
}

/** Середній колір текстури там, де на моделі лежить кожен світний матеріал. */
function colors(s: Scene, tex: Map<string, THREE.Texture>): Found {
  const sum = new Map<string, number[]>(), shots = new Map<string, Uint8ClampedArray>();
  for (const p of s.parts) for (const m of p.model.meshes) {
    const im = m.diffuse && m.glow && (tex.get(m.diffuse)?.image as HTMLImageElement | undefined);
    if (!im) continue;
    if (!shots.has(m.diffuse!)) { const c = document.createElement('canvas'); c.width = c.height = 256; const g = c.getContext('2d', { willReadFrequently: true })!; g.drawImage(im, 0, 0, 256, 256); shots.set(m.diffuse!, g.getImageData(0, 0, 256, 256).data); }
    const d = shots.get(m.diffuse!)!, a = sum.get(m.glow!) ?? [0, 0, 0, 0];
    const at = (v: number) => Math.min(255, Math.floor((v - Math.floor(v)) * 256));
    for (let i = 0; i + 2 < m.indices.length; i += 3) {
      const [x, y] = [0, 1].map((k) => (m.uvs[m.indices[i] * 2 + k] + m.uvs[m.indices[i + 1] * 2 + k] + m.uvs[m.indices[i + 2] * 2 + k]) / 3);
      const o = (at(y) * 256 + at(x)) * 4;
      // Альфа тут — номер кольору палітри, тож майже прозорі точки канва могла спотворити.
      if (d[o + 3] < 8) continue;
      for (let k = 0; k < 3; k++) a[k] += d[o + k];
      a[3]++;
    }
    sum.set(m.glow!, a);
  }
  return Object.fromEntries([...sum].map(([k, a]) => [k, `rgb(${a.slice(0, 3).map((v) => Math.round(v / (a[3] || 1))).join(' ')})`]));
}
async function load(s: Scene) {
  const out = new Map<string, THREE.Texture>();
  await Promise.all(Object.entries(s.textures).map(async ([k, url]) => {
    const t = await new THREE.TextureLoader().loadAsync(url);
    t.flipY = false;
    t.wrapS = t.wrapT = THREE.RepeatWrapping;
    t.anisotropy = 8;
    out.set(k, t);
  }));
  return out;
}
/** Чи відрізняються рядки палітри: у білій фарбування нічого не міняє. */
function varied(t?: THREE.Texture) {
  const im = t?.image as HTMLImageElement | undefined;
  if (!im || im.height < 8) return false;
  const c = document.createElement('canvas');
  c.width = im.width; c.height = 8;
  const g = c.getContext('2d')!;
  g.drawImage(im, 0, 0);
  const d = g.getImageData(0, 0, im.width, 8).data, w = im.width * 4;
  for (let i = w; i < d.length; i++) if (Math.abs(d[i] - d[i % w]) > 8) return true;
  return false;
}
function clear(g: THREE.Group) {
  for (const o of [...g.children] as THREE.Mesh[]) {
    const m = o.material as THREE.MeshStandardMaterial;
    m.map?.dispose(); m.normalMap?.dispose?.(); m.dispose(); o.geometry.dispose(); g.remove(o);
  }
}
