import { useState } from "react";
import { Expand, Wine, MapPin } from "lucide-react";
import { notes } from "./demo.json";
import {
    Button,
    Input,
    Photo,
    Name,
    Status,
    date,
    type Bottle,
    type Show,
} from "./ui";
function Profile({ b }: { b: Bottle }) {
    return (
        <p>
            {b.style}
            {b.age && ` / ${b.age} years`} / {b.abv}% ABV / {b.abv * 2} proof
        </p>
    );
}
export function Details({
    b,
    show,
    taste,
}: {
    b: Bottle;
    show: Show;
    taste: () => void;
}) {
    const history = notes.filter((n) => n.row === b.row);
    return (
        <>
            <div className="detail">
                <div className="identity">
                    <div className="eyebrow copper">{b.brand}</div>
                    <h1 tabIndex={-1}>{b.name}</h1>
                    <Profile b={b} />
                </div>
                <div className="portrait">
                    <Photo b={b} />
                    <Button
                        id="photo"
                        title="View photo"
                        onClick={() =>
                            show(
                                `Photo · ${b.name}`,
                                <Photo b={b} full />,
                                "Close",
                            )
                        }
                    >
                        <Expand /> <span className="sr-only">View photo</span>
                    </Button>
                </div>
                <div>
                    <hr />
                    <Status b={b} />
                    <progress
                        aria-label={`${b.left} of ${b.size} mL remaining`}
                        value={b.left}
                        max={b.size}
                    />
                    <p>
                        {b.left} of {b.size} mL remaining
                    </p>
                    <dl>
                        {[
                            ["Location", b.location],
                            ["Purchased", `Feb ${b.row}, 2025`],
                            ["Cost", b.cost],
                        ].map(([key, value]) => (
                            <div key={key}>
                                <dt>{key}</dt>
                                <dd>{value}</dd>
                            </div>
                        ))}
                    </dl>
                    <hr />
                    <p>
                        Bottle ID <code>{b.id}</code>
                    </p>
                    <Button variant="primary" id="taste" onClick={taste}>
                        <Wine />
                        Add tasting
                    </Button>
                </div>
            </div>
            <hr />
            <div className="row">
                <h2>Tasting history</h2>
                <p>
                    {history.length}{" "}
                    {history.length === 1 ? "tasting" : "tastings"}
                </p>
            </div>
            {history.map((n) => (
                <article key={n.date} className="entry panel">
                    <strong>{n.rating}</strong>
                    <time>{date(n.date)}</time>
                    <dl>
                        {(["nose", "palate", "finish", "tags"] as const).map(
                            (k) => (
                                <div key={k}>
                                    <dt>{k === "tags" ? "Flavor tags" : k}</dt>
                                    <dd>{n[k]}</dd>
                                </div>
                            ),
                        )}
                    </dl>
                </article>
            ))}
        </>
    );
}
export function Tasting({
    b,
    show,
    cancel,
    dirty,
    finish,
}: {
    b: Bottle;
    show: Show;
    cancel: () => void;
    dirty: () => void;
    finish: () => void;
}) {
    const [invalid, error] = useState(false),
        [rating, score] = useState("");
    const [tags, change] = useState<string[]>([]),
        [pending, type] = useState("");
    const tag = pending.trim(),
        duplicate = tags.some((t) => t.toLowerCase() === tag.toLowerCase());
    const problem = duplicate
        ? "Tag already added."
        : tag && tags.length >= 32
          ? "Remove a tag first (32 maximum)."
          : "";
    function add() {
        if (tag && !problem) {
            change([...tags, tag]);
            type("");
            dirty();
        }
        document.getElementById("tags")?.focus();
    }
    return (
        <>
            <h1 tabIndex={-1}>Add tasting</h1>
            <hr />
            <div className="editor">
                <div>
                    <Photo b={b} />
                    <h2>
                        <Name b={b} />
                    </h2>
                    <p>{b.brand}</p>
                    <Profile b={b} />
                    <hr />
                    <div className="actions">
                        <MapPin />
                        {b.location}
                    </div>
                    <Status b={b} />
                </div>
                <form
                    onInput={dirty}
                    onSubmit={(e) => {
                        e.preventDefault();
                        if (
                            rating &&
                            !/^(?:[0-9](?:\.[0-9])?|10(?:\.0)?)$/.test(rating)
                        ) {
                            error(true);
                            requestAnimationFrame(() =>
                                document.getElementById("errors")?.focus(),
                            );
                            return;
                        }
                        if (problem) {
                            document.getElementById("tags")?.focus();
                            return;
                        }
                        const draft = new FormData(e.currentTarget);
                        draft.set(
                            "Flavor tags",
                            [...tags, tag].filter(Boolean).join(" · "),
                        );
                        const frozen = Array.from(draft.entries());
                        show(
                            "Review tasting",
                            <>
                                <h3>
                                    <Name b={b} />
                                </h3>
                                <code>{b.id}</code>
                                <dl className="review">
                                    {frozen.map(([k, v]) => (
                                        <div key={k}>
                                            <dt>{k}</dt>
                                            <dd>
                                                {String(v) ||
                                                    (k === "Rating"
                                                        ? "Unrated"
                                                        : "None")}
                                            </dd>
                                        </div>
                                    ))}
                                </dl>
                                <p>Simulation only. Nothing will be saved.</p>
                                <Button variant="primary" onClick={finish}>
                                    Finish preview
                                </Button>
                            </>,
                            "Keep editing",
                        );
                    }}
                >
                    {invalid && (
                        <div id="errors" role="alert" tabIndex={-1}>
                            <a href="#rating">
                                Rating must be 0 to 10 with at most one decimal,
                                or blank.
                            </a>
                        </div>
                    )}
                    <div className="pair">
                        <label>
                            Tasting date
                            <Input
                                name="Date"
                                type="date"
                                required
                                defaultValue="2025-04-18"
                            />
                        </label>
                        <div>
                            <label htmlFor="rating">
                                Rating (optional) · / 10
                            </label>
                            <div className="actions">
                                <Input
                                    id="rating"
                                    inputMode="decimal"
                                    name="Rating"
                                    value={rating}
                                    aria-invalid={invalid}
                                    aria-describedby={
                                        invalid ? "errors" : undefined
                                    }
                                    onChange={(e) => {
                                        error(false);
                                        score(e.target.value);
                                    }}
                                />
                                <Button
                                    id="clear"
                                    onClick={() => {
                                        score("");
                                        error(false);
                                        dirty();
                                        document
                                            .getElementById("rating")
                                            ?.focus();
                                    }}
                                >
                                    Clear
                                </Button>
                            </div>
                        </div>
                    </div>
                    {["Nose", "Palate", "Finish"].map((k) => (
                        <label key={k}>
                            {k}
                            <Input id={k.toLowerCase()} name={k} />
                        </label>
                    ))}
                    <div>
                        <label htmlFor="tags">Flavor tags</label>
                        <div className="actions tags">
                            {tags.map((t) => (
                                <Button
                                    key={t}
                                    aria-label={`Remove ${t}`}
                                    className="tag"
                                    onClick={() => {
                                        change(tags.filter((v) => v !== t));
                                        dirty();
                                        document
                                            .getElementById("tags")
                                            ?.focus();
                                    }}
                                >
                                    {t} ×
                                </Button>
                            ))}
                            <Input
                                id="tags"
                                value={pending}
                                placeholder="Add a tag"
                                aria-invalid={!!problem}
                                aria-describedby="tagMessage"
                                onChange={(e) => type(e.target.value)}
                                onKeyDown={(e) => {
                                    if (
                                        e.key === "Enter" &&
                                        !e.nativeEvent.isComposing
                                    ) {
                                        e.preventDefault();
                                        add();
                                    }
                                }}
                            />
                            <Button onClick={add}>Add tag</Button>
                        </div>
                        <p id="tagMessage" role="status" className="problem">
                            {problem}
                        </p>
                    </div>
                    <details>
                        <summary>Add notes</summary>
                        <label>
                            Notes
                            <textarea name="Notes" rows={4} />
                        </label>
                    </details>
                    <hr />
                    <div className="actions end">
                        <Button id="cancel" onClick={cancel}>
                            Cancel
                        </Button>
                        <Button id="review" variant="primary" type="submit">
                            Review tasting
                        </Button>
                    </div>
                </form>
            </div>
        </>
    );
}
