from pathlib import Path

path = Path("src/gui_v3.rs")
text = path.read_text(encoding="utf-8")
replacements = [
    ("let action_w = sc(300);", "let action_w = sc(350);"),
    ("outer_size_for_client(s(840), s(600))", "outer_size_for_client(s(880), s(600))"),
    ("let width = scale_for_dpi(840, dpi);", "let width = scale_for_dpi(880, dpi);"),
]
for old, new in replacements:
    if old not in text:
        raise SystemExit(f"Expected text not found: {old}")
    text = text.replace(old, new, 1)
path.write_text(text, encoding="utf-8")
print("Force-install label layout widened successfully")
