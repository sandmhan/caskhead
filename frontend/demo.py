"""Build only from the repository's fixed synthetic rows, never a data directory."""

import json
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "fixtures/demo"))
from artwork import artwork, STYLES
from generate import BOTTLES, RELEASES, TASTINGS


def portrait(row):
    release, size, left, amount, currency, location, tag = BOTTLES[row - 1]
    name, brand, style, basis, age = RELEASES[release - 1]
    _, _, _, _, _, neck, top, _ = STYLES[row - 1]
    outline = re.search(r'<clipPath id="bottle"><path d="([^"]+)"', artwork(row))[1]
    cost = (
        "Unknown"
        if amount is None
        else f"{currency} {amount:,}"
        if currency == "JPY"
        else f"{currency} {amount // 100}.{amount % 100:02d}"
    )
    return dict(
        row=row,
        id=f"{200 + row:032x}",
        name=name,
        brand=brand,
        style=style,
        size=size,
        left=left,
        cost=cost,
        location=location,
        favorite=tag == "favorite",
        abv=basis / 100,
        age=age,
        neck=neck,
        top=top,
        outline=outline,
        status="Sealed" if left == size else "Opened" if left else "Finished",
    )


Path("demo.json").write_text(
    json.dumps(
        dict(
            bottles=[
                portrait(row) for row in (1, 3, 4, 6, 5, 7, 8, 2, 9, 10, 11, 12, 13, 14)
            ],
            notes=[
                dict(
                    row=row,
                    date=date,
                    rating="Unrated" if rating is None else str(rating / 10),
                    nose=nose,
                    palate=palate,
                    finish=finish,
                    tags=tags.replace(" ", " · "),
                )
                for row, date, rating, nose, palate, finish, tags in sorted(
                    TASTINGS, key=lambda t: t[1], reverse=True
                )
            ],
        )
    )
)
