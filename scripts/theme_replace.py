import os
import re

ROOT = os.path.join(os.path.dirname(__file__), "..", "ui", "src")

REPLACEMENTS = [
    ("#c6ff3d", "#b388ff"),
    ("#C6FF3D", "#b388ff"),
    ("198, 255, 61", "179, 136, 255"),
    ("198,255,61", "179,136,255"),
    ("#eaffb0", "#eadfff"),
    ("#37e6ff", "#ff6bcb"),
    ("#37E6FF", "#ff6bcb"),
    ("55, 230, 255", "255, 107, 203"),
    ("55,230,255", "255,107,203"),
    ("#ff9f43", "#ff9a6b"),
    ("255, 159, 67", "255, 154, 107"),
    # base surfaces -> deep violet
    ("#07090b", "#090710"),
    ("#0b1014", "#0f0b1a"),
    ("#10171d", "#141021"),
    ("#0d1318", "#100c1a"),
    ("#0f151a", "#120e1e"),
    ("#0f151b", "#120e1e"),
    ("#131b21", "#1c152c"),
    ("#1b252d", "#241b36"),
    ("#1d2830", "#2a2040"),
    ("#26333d", "#34264d"),
    ("#1c252d", "#231b38"),
    ("#24303a", "#2d2246"),
    ("#22303a", "#2b2142"),
    ("#33444f", "#3d2f5c"),
    ("#e6edf3", "#f3effc"),
    ("#b8c8d4", "#c9bfe0"),
    ("#7f93a3", "#9b90b8"),
    ("#5c7081", "#746990"),
    ("#566a7b", "#746a8f"),
    ("#6b8092", "#8a7fa6"),
    ("#66798a", "#8377a0"),
    ("#8296a6", "#a196bd"),
    ("#4f606e", "#6f6489"),
    ("#a9bccb", "#c4b8dd"),
    ("#f1f5f7", "#f5f2ff"),
]

count = 0
for base, _, files in os.walk(ROOT):
    for fn in files:
        if not fn.endswith((".css", ".tsx", ".ts")):
            continue
        path = os.path.join(base, fn)
        with open(path, "r", encoding="utf-8") as f:
            text = f.read()
        orig = text
        for a, b in REPLACEMENTS:
            text = text.replace(a, b)
        if text != orig:
            with open(path, "w", encoding="utf-8") as f:
                f.write(text)
            count += 1
            print("updated", os.path.relpath(path, ROOT))
print("files updated:", count)
