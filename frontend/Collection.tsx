import { useState } from "react";
import {
    ChevronRight,
    Plus,
    Search,
    SlidersHorizontal,
    LayoutGrid,
    Table2,
    LibraryBig,
} from "lucide-react";
import { bottles } from "./demo.json";
import {
    Button,
    Input,
    Choices,
    Name,
    Photo,
    Status,
    type Bottle,
    type Show,
} from "./ui";
const layouts = ["shelf", "cards", "table"] as const;
export function Collection({
    open,
    show,
    close,
    hidden,
}: {
    open: (b: Bottle) => void;
    show: Show;
    close: () => void;
    hidden: boolean;
}) {
    const [query, search] = useState(""),
        [filter, apply] = useState(""),
        [sort, order] = useState(""),
        [page, go] = useState(0),
        [layout, choose] = useState<(typeof layouts)[number]>("shelf");
    const results = bottles.filter(
        (b) =>
            (!filter || b.status === filter) &&
            `${b.name} ${b.brand}`
                .toLowerCase()
                .includes(query.trim().toLowerCase()),
    );
    if (sort) results.sort((a, b) => a.name.localeCompare(b.name));
    const rows = results.slice(page * 8, page * 8 + 8);
    function reset() {
        search("");
        apply("");
        go(0);
    }
    function turn(p: number) {
        go(p);
        document.querySelector<HTMLElement>("#results")?.focus();
    }
    return (
        <section hidden={hidden}>
            <a className="skip" href="#results">
                Skip to results
            </a>
            {rows.length > 0 && (
                <a className="skip" href="#pages">
                    Skip to paging
                </a>
            )}
            <header className="row">
                <div className="heading">
                    <h1 tabIndex={-1}>Collection</h1>
                    <p role="status">
                        {results.length}{" "}
                        {results.length === 1 ? "bottle" : "bottles"}
                        <span className="wide">
                            {" "}
                            / {new Set(results.map((b) => b.name)).size}{" "}
                            {new Set(results.map((b) => b.name)).size === 1
                                ? "release"
                                : "releases"}
                        </span>
                    </p>
                </div>
                <Button
                    id="add"
                    aria-label="Add bottle"
                    variant="primary"
                    onClick={() =>
                        show(
                            "Add bottle",
                            <>
                                <p>
                                    Example only · another purchase of an
                                    existing release.
                                </p>
                                <h3>Starlit Rye</h3>
                                <p>Foxglint Stillworks · 48.5% ABV</p>
                                <Button
                                    id="addPreview"
                                    variant="primary"
                                    onClick={() =>
                                        show(
                                            "Review new purchase",
                                            <>
                                                <h3>Starlit Rye</h3>
                                                <p>
                                                    Reserve Cabinet · Sealed ·
                                                    750 mL
                                                </p>
                                                <p>
                                                    Separate from both existing
                                                    bottles. Preview only, no
                                                    purchase saved.
                                                </p>
                                            </>,
                                            "Close",
                                        )
                                    }
                                >
                                    Review sample bottle
                                </Button>
                            </>,
                        )
                    }
                >
                    <Plus />
                    <span className="wide">Add bottle</span>
                </Button>
            </header>
            <div className="tools">
                <label className="search">
                    <Search />
                    <Input
                        id="search"
                        type="search"
                        aria-label="Search bottles or brands"
                        placeholder="Search bottles or brands"
                        value={query}
                        onChange={(e) => {
                            search(e.target.value);
                            go(0);
                        }}
                    />
                </label>
                <Button
                    id="filters"
                    aria-label="Filters"
                    onClick={() =>
                        show(
                            "Filter bottles",
                            <form
                                onSubmit={(e) => {
                                    e.preventDefault();
                                    apply(
                                        String(
                                            new FormData(e.currentTarget).get(
                                                "status",
                                            ),
                                        ),
                                    );
                                    go(0);
                                    close();
                                }}
                            >
                                <label>
                                    Status
                                    <select name="status" defaultValue={filter}>
                                        <option value="">Any status</option>
                                        <option>Opened</option>
                                        <option>Sealed</option>
                                        <option>Finished</option>
                                    </select>
                                </label>
                                <Button type="submit" variant="primary">
                                    Apply filters
                                </Button>
                            </form>,
                        )
                    }
                >
                    <SlidersHorizontal />
                    <span className="wide">Filters</span>
                </Button>
                <select
                    aria-label="Sort by"
                    value={sort}
                    onChange={(e) => {
                        order(e.target.value);
                        go(0);
                    }}
                >
                    <option value="">Sort by</option>
                    <option>Name</option>
                </select>
                <Choices
                    title="Layout"
                    options={layouts}
                    change={choose}
                    value={layout}
                    icons={[<LibraryBig />, <LayoutGrid />, <Table2 />]}
                />
            </div>
            {(query || filter) && (
                <div className="actions">
                    {filter}
                    <Button
                        id="reset"
                        onClick={() => {
                            reset();
                            document.getElementById("search")?.focus();
                        }}
                    >
                        Clear filters
                    </Button>
                </div>
            )}
            <div
                id="results"
                tabIndex={-1}
                aria-label="Search results"
                role="region"
            >
                {!rows.length ? (
                    <h2>No matching bottles</h2>
                ) : layout === "table" ? (
                    <div
                        className="scroll"
                        role="region"
                        aria-label="Bottle table"
                        tabIndex={0}
                    >
                        <table>
                            <caption>Purchases</caption>
                            <thead>
                                <tr>
                                    {[
                                        "Bottle",
                                        "Style",
                                        "ABV",
                                        "Status",
                                        "Left",
                                        "Location",
                                    ].map((v) => (
                                        <th scope="col" key={v}>
                                            {v}
                                        </th>
                                    ))}
                                </tr>
                            </thead>
                            <tbody>
                                {rows.map((b) => (
                                    <tr key={b.id}>
                                        <th scope="row">
                                            <button
                                                className="link bottle"
                                                data-purchase={b.id}
                                                onClick={() => open(b)}
                                            >
                                                <Name b={b} />
                                            </button>
                                        </th>
                                        <td>{b.style}</td>
                                        <td>{b.abv}%</td>
                                        <td>{b.status}</td>
                                        <td>{b.left} mL</td>
                                        <td>{b.location}</td>
                                    </tr>
                                ))}
                            </tbody>
                        </table>
                    </div>
                ) : (
                    <div className={"grid-list " + layout}>
                        {rows.map((b) => (
                            <button
                                className="bottle"
                                data-purchase={b.id}
                                key={b.id}
                                onClick={() => open(b)}
                            >
                                <Photo b={b} />
                                <div className="name">
                                    <Name b={b} />
                                </div>
                                <p>
                                    {b.style}{" "}
                                    <span className="abv">· {b.abv}% ABV</span>
                                </p>
                                {layout === "cards" && (
                                    <p>
                                        {b.brand}
                                        <br />
                                        {b.location}
                                    </p>
                                )}
                                <Status b={b} />
                            </button>
                        ))}
                    </div>
                )}
            </div>
            {!!rows.length && (
                <footer id="pages" tabIndex={-1} className="row">
                    <span aria-live="polite">
                        {page * 8 + 1}–{page * 8 + rows.length} of{" "}
                        {results.length} bottles
                    </span>
                    <div className="actions">
                        <span>
                            Page {page + 1} of {Math.ceil(results.length / 8)}
                        </span>
                        {page > 0 && (
                            <Button onClick={() => turn(0)}>Previous</Button>
                        )}
                        {results.length > 8 && !page && (
                            <Button onClick={() => turn(1)}>
                                Next <ChevronRight />
                            </Button>
                        )}
                    </div>
                </footer>
            )}
        </section>
    );
}
