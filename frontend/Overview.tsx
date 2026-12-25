import { bottles, notes } from "./demo.json";
import { Photo, date, type Bottle } from "./ui";
const styles = [
    ["Rye", 4, "#efb17e"],
    ["Single Malt", 4, "#99b1a3"],
    ["Blended Whisky", 2, "#d19e95"],
    ["Other styles", 4, "#baae92"],
] as const;
const flavors = [
    ["Fruit", 4],
    ["Oak", 3],
    ["Spice", 3],
    ["Citrus", 2],
    ["Caramel", 1],
] as const;
function Chart() {
    let offset = 0;
    return (
        <div className="chart">
            <svg viewBox="0 0 200 200" aria-hidden="true">
                {styles.map(([name, n, color]) => {
                    const start = offset;
                    offset += n;
                    return (
                        <circle
                            key={name}
                            cx="100"
                            cy="100"
                            r="82"
                            fill="none"
                            stroke={color}
                            strokeWidth="22"
                            pathLength="14"
                            strokeDasharray={`${n - 0.1} 14`}
                            strokeDashoffset={-start}
                            transform="rotate(-90 100 100)"
                        />
                    );
                })}
            </svg>
            <div>
                <h3>14</h3>bottles
            </div>
        </div>
    );
}
export function Overview({
    open,
    journal,
}: {
    open: (b: Bottle) => void;
    journal: boolean;
}) {
    return (
        <div className="overview">
            <header>
                <h1 tabIndex={-1}>{journal ? "Tastings" : "Overview"}</h1>
                <p>All bottles / All time</p>
            </header>
            {!journal && (
                <>
                    <dl className="stats panel">
                        {[
                            ["Bottles", "14", "13 releases"],
                            ["Open bottles", "6", "7 sealed, 1 finished"],
                            ["Tastings", "8", "7 bottles tasted"],
                            ["Average rating", "8.3", "7 rated, 1 unrated"],
                        ].map(([k, v, t]) => (
                            <div key={k}>
                                <dt>{k}</dt>
                                <dd>
                                    {v}
                                    <p>{t}</p>
                                </dd>
                            </div>
                        ))}
                    </dl>
                    <div className="graphs">
                        <section className="panel">
                            <h2>By style</h2>
                            <div className="styles">
                                <Chart />
                                <div>
                                    {styles.map(([name, n, color]) => (
                                        <div key={name} className="row">
                                            <span>
                                                <svg
                                                    width="12"
                                                    height="12"
                                                    aria-hidden="true"
                                                >
                                                    <circle
                                                        cx="6"
                                                        cy="6"
                                                        r="5"
                                                        fill={color}
                                                    />
                                                </svg>{" "}
                                                {name}
                                            </span>
                                            {n}
                                        </div>
                                    ))}
                                </div>
                            </div>
                        </section>
                        <section className="panel">
                            <div className="row">
                                <h2>Most noted flavors</h2>
                                <small>Tastings</small>
                            </div>
                            {flavors.map(([name, n]) => (
                                <div className="flavor" key={name}>
                                    {name}
                                    <progress
                                        value={n}
                                        max={4}
                                        aria-hidden="true"
                                    />
                                    {n}
                                </div>
                            ))}
                        </section>
                    </div>
                </>
            )}
            <div className={journal ? "" : "lower"}>
                <section className="panel">
                    <div className="row">
                        <h2>Recent tastings</h2>
                        {!journal && <a href="#tastings">View all ›</a>}
                    </div>
                    {notes.slice(0, journal ? notes.length : 3).map((note) => {
                        const b = bottles.find(
                            (item) => item.row === note.row,
                        )!;
                        return (
                            <button
                                key={note.date}
                                className="recent"
                                onClick={() => open(b)}
                            >
                                <Photo b={b} />
                                <span>
                                    {b.name}
                                    <p>{note.palate}</p>
                                </span>
                                <time>{date(note.date)}</time>
                                <strong>{note.rating}</strong>
                            </button>
                        );
                    })}
                </section>
                {!journal && (
                    <section className="panel cost">
                        <h2>Acquisition cost</h2>
                        <p>13 priced bottles · 1 missing cost</p>
                        {[
                            ["USD", "231.43"],
                            ["CAD", "170.00"],
                            ["GBP", "153.50"],
                            ["JPY", "9,200"],
                        ].map(([k, v]) => (
                            <div key={k} className="row">
                                <small>{k}</small>
                                {v}
                            </div>
                        ))}
                    </section>
                )}
            </div>
        </div>
    );
}
