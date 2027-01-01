"""Оновлює каталог із файлів catalog/*.hudpack та catalog/*.hudmod.  Запуск: python scripts/catalog.py
Пак розкладається на окремі скіни, щоб гравці завантажували лише вибрані, а сам .hudpack після цього видаляється."""
import hashlib, json, pathlib, re, sys, zipfile
root = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else pathlib.Path(__file__).resolve().parent.parent / "catalog"
key = lambda v: tuple(map(int, v.split(".")))


def manifest(f):
    with zipfile.ZipFile(f) as z:
        m = json.loads(z.read("manifest.json"))
        extra = set(z.namelist()) - set(m["files"]) - {"manifest.json"}
        if extra:
            raise SystemExit(f"{f.name}: зайві файли {sorted(extra)}")
        for n, h in m["files"].items():
            if not re.fullmatch(r"cover\.jpg|textures/[\w+.-]+\.png|files/[\w+.-]+\.(ytd|ydr)|game/[\w+.-]+\.(ytd|ydr|ydd|yft|ypt|gfx|xml|dat|meta|ymt|awc|rel)", n, re.I | re.A):
                raise SystemExit(f"{f.name}: заборонений файл {n}")
            if hashlib.sha256(z.read(n)).hexdigest() != h:
                raise SystemExit(f"{f.name}: пошкоджено {n}")
        return m, z.read("cover.jpg") if "cover.jpg" in m["files"] else None


packs_file = root / "packs.json"
packs = {p["name"]: p for p in json.loads(packs_file.read_text(encoding="utf-8"))} if packs_file.exists() else {}
for f in sorted(root.glob("*.hudpack")):
    with zipfile.ZipFile(f) as z:
        info = json.loads(z.read("pack.json"))
        names = [n for n in z.namelist() if n != "pack.json"]
        for n in names:
            if not re.fullmatch(r"skins/[A-Za-z0-9][\w.-]*\.hudmod", n, re.A):
                raise SystemExit(f"{f.name}: зайвий файл {n}")
        # Нова версія пака замінює попередню повністю.
        for old in root.glob("*.hudmod"):
            if manifest(old)[0].get("pack") == info["name"]:
                old.unlink()
        for n in names:
            (root / n.split("/")[1]).write_bytes(z.read(n))
    packs[info["name"]] = {k: info[k] for k in ("name", "author", "version", "description")}
    f.unlink()

best = {}
for f in sorted(root.glob("*.hudmod")):
    m, cover = manifest(f)
    if m["id"] not in best or key(best[m["id"]][0]["version"]) < key(m["version"]):
        data = f.read_bytes()
        best[m["id"]] = ({**m, "file": f.name, "sha256": hashlib.sha256(data).hexdigest(), "size": len(data)}, cover)
for f in root.glob("*.jpg"):
    if f.stem not in best:
        f.unlink()
for i, (m, cover) in best.items():
    if cover:
        (root / f"{i}.jpg").write_bytes(cover)
items = [v[0] for v in best.values()]
packs = [p for n, p in packs.items() if any(m.get("pack") == n for m in items)]
dump = lambda f, v: f.write_text(json.dumps(v, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
dump(root / "index.json", items)
dump(packs_file, packs)
print(f"Скінів у каталозі: {len(items)}, паків: {len(packs)}")
