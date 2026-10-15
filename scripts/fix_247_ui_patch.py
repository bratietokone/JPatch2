from pathlib import Path

path = Path(__file__).resolve().parents[1] / "src" / "gui.rs"
text = path.read_text(encoding="utf-8")
old = "    LOGPIXELSX, OPAQUE, OUT_DEFAULT_PRECIS, PS_SOLID,\n"
new = "    LOGPIXELSX, OPAQUE, OUT_DEFAULT_PRECIS, PS_SOLID, TRANSPARENT,\n"
if text.count(old) != 1:
    raise RuntimeError(f"Expected one wingdi import line, got {text.count(old)}")
path.write_text(text.replace(old, new, 1), encoding="utf-8")
print("Added wingdi::TRANSPARENT import")
