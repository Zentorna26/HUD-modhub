import { useEffect, useRef, useState, type RefObject } from 'react';
import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { RoomEnvironment } from 'three/addons/environments/RoomEnvironment.js';
import type { Scene } from './api';

export type Shoot = () => string | null;
/** Модель із гри. `rev` змінюється, коли треба перечитати файли; `shoot` робить знімок для обкладинки. */
export function Preview({ id, rev, load: read, shoot }: { id: string; rev: number; load: (id: string) => Promise<Scene>; shoot?: RefObject<Shoot | null> }) {
  const box = useRef<HTMLDivElement>(null);
  const three = useRef<{ group: THREE.Group; frame: () => void; fit: () => void } | null>(null);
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
    const cam = new THREE.PerspectiveCamera(28, 1, 0.01, 20);
    const ctl = new OrbitControls(cam, gl.domElement);
    ctl.enablePan = false;
    const group = new THREE.Group();
    group.rotation.x = -Math.PI / 2; // у грі вгору дивиться Z
    scene.add(group);
    // Малюємо лише коли щось змінилося, щоб не навантажувати відеокарту.
    const frame = () => gl.render(scene, cam);
    ctl.addEventListener('change', frame);
    let size = new THREE.Vector3(0.8, 0.3, 0.1);
    const fit = () => {
      const b = new THREE.Box3().setFromObject(group);
      if (b.isEmpty()) return;
      size = b.getSize(new THREE.Vector3());
      const c = b.getCenter(new THREE.Vector3());
      const t = Math.tan((cam.fov * Math.PI) / 360);
      const d = Math.max(size.y / 2 / t, size.x / 2 / t / cam.aspect) * 1.12 + size.z / 2;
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
      const place = cam.position.clone();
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
      gl.setPixelRatio(Math.min(devicePixelRatio, 2)); gl.setSize(el.clientWidth, el.clientHeight); cam.aspect = old; cam.updateProjectionMatrix(); cam.position.copy(place); ctl.update(); frame();
      return c.toDataURL('image/jpeg', 0.88);
    };
    return () => { three.current = null; if (shoot) shoot.current = null; shown.current = ''; ro.disconnect(); ctl.dispose(); clear(group); pm.dispose(); gl.dispose(); gl.domElement.remove(); };
  }, [shoot]);

  useEffect(() => {
    let live = true;
    read(id).then(async (s) => {
      const tex = await load(s);
      const t = three.current;
      if (!live || !t) return;
      clear(t.group);
      for (const p of s.parts) for (const m of p.model.meshes) {
        const map = m.diffuse ? tex.get(m.diffuse.toLowerCase()) : undefined;
        const bump = m.normal ? tex.get(m.normal.toLowerCase()) : undefined;
        const g = new THREE.BufferGeometry();
        g.setAttribute('position', new THREE.Float32BufferAttribute(m.positions, 3));
        g.setAttribute('normal', new THREE.Float32BufferAttribute(m.normals, 3));
        g.setAttribute('uv', new THREE.Float32BufferAttribute(m.uvs, 2));
        g.setIndex(m.indices);
        const decal = !!m.diffuse?.toLowerCase().includes('decal');
        // Текстуру не знайшли: показуємо форму сірою, а наліпку пропускаємо.
        if (!map && decal) continue;
        if (map) map.colorSpace = THREE.SRGBColorSpace;
        const mat = new THREE.MeshStandardMaterial({ map: map ?? null, color: map ? 0xffffff : 0x6b7572, normalMap: bump ?? null, normalScale: new THREE.Vector2(1, -1), metalness: 0.1, roughness: 0.55, transparent: decal, depthWrite: !decal, polygonOffset: decal, polygonOffsetFactor: -2, side: THREE.DoubleSide });
        // Альфа основної текстури керує фарбуванням, а не прозорістю.
        if (map && !decal) mat.onBeforeCompile = (x) => { x.fragmentShader = x.fragmentShader.replace('#include <map_fragment>', '#include <map_fragment>\ndiffuseColor.a = 1.0;'); };
        const o = new THREE.Mesh(g, mat);
        o.position.set(...p.at);
        t.group.add(o);
      }
      setMsg('');
      if (shown.current !== id) { shown.current = id; t.fit(); } else t.frame();
    }).catch((e) => live && setMsg(String(e)));
    return () => { live = false; };
  }, [id, rev, read]);

  return (
    <div className="relative flex-1 min-h-[300px] rounded-md bg-surface-container-lowest border border-outline-variant/40 overflow-hidden" style={{ backgroundImage: 'radial-gradient(ellipse 60% 70% at 50% 55%, rgba(87,241,219,.13), transparent)' }}>
      <div ref={box} className="absolute inset-0 cursor-grab active:cursor-grabbing" role="img" aria-label="3D-модель зброї зі скіном" />
      {msg && <p className="absolute inset-0 flex items-center justify-center p-gutter-lg text-center text-on-surface-variant">{msg}</p>}
    </div>
  );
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
function clear(g: THREE.Group) {
  for (const o of [...g.children] as THREE.Mesh[]) {
    const m = o.material as THREE.MeshStandardMaterial;
    m.map?.dispose(); m.normalMap?.dispose(); m.dispose(); o.geometry.dispose(); g.remove(o);
  }
}
