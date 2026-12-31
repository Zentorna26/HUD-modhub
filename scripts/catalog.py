"""Оновлює catalog/index.json та обкладинки з файлів catalog/*.hudmod.  Запуск: python scripts/catalog.py"""
import hashlib, json, pathlib, sys, zipfile
root = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else pathlib.Path(__file__).resolve().parent.parent / "catalog"
best = {}
for f in sorted(root.glob("*.hudmod")):
    data = f.read_bytes()
    with zipfile.ZipFile(f) as z:
        m = json.loads(z.read("manifest.json"))
        for n, h in m["files"].items():
            if hashlib.sha256(z.read(n)).hexdigest() != h:
                raise SystemExit(f"{f.name}: пошкоджено {n}")
        key = tuple(map(int, m["version"].split(".")))
        if m["id"] in best and best[m["id"]][0] >= key:
            continue
        if "cover.jpg" in m["files"]:
            (root / f"{m['id']}.jpg").write_bytes(z.read("cover.jpg"))
    best[m["id"]] = (key, {**m, "file": f.name, "sha256": hashlib.sha256(data).hexdigest(), "size": len(data)})
items = [v[1] for v in best.values()]
(root / "index.json").write_text(json.dumps(items, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
print(f"Модів у каталозі: {len(items)}")
