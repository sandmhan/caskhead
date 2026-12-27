import type { ReactNode } from "react";
import { Button, Input, type Show } from "./ui";
const states = {
    Loading: ["Loading bottles…", "Reading the selected purchases."],
    Empty: ["Your cellar is empty", "Add a bottle to begin your collection."],
    Error: [
        "Could not load bottles",
        "No results are available. Check the connection before trying again.",
    ],
    Conflict: [
        "Filters changed in another window",
        "These results are stale. Reload the current selection before continuing.",
    ],
};
export function System({
    options,
    show,
    close,
}: {
    options: ReactNode;
    show: Show;
    close: () => void;
}) {
    return (
        <section className="samples">
            <h1 tabIndex={-1}>Settings</h1>
            <p>Appearance · this window only</p>
            <div className="actions">{options}</div>
            <hr />
            <h2>Design system</h2>
            <div className="graphs">
                <div className="panel">
                    <div className="eyebrow">Bottle name</div>
                    <div className="name">Starlit Rye</div>
                    <p>Tasting Shelf · 420 mL left</p>
                    <label>
                        Label
                        <Input placeholder="Batch number" />
                    </label>
                    <div className="actions">
                        <Button
                            variant="primary"
                            onClick={() =>
                                show(
                                    "Sample review",
                                    <p>No changes will be saved.</p>,
                                )
                            }
                        >
                            Review
                        </Button>
                        <Button disabled>Save</Button> Preview only
                    </div>
                </div>
                <div className="panel">
                    <table>
                        <caption>Measures</caption>
                        <tbody>
                            <tr>
                                <th scope="row">Capacity</th>
                                <td>750 mL</td>
                            </tr>
                            <tr>
                                <th scope="row">Remaining</th>
                                <td>420 mL</td>
                            </tr>
                        </tbody>
                    </table>
                    <p className="Opened">✓ Photo checked</p>
                    <p className="problem">Preview unavailable</p>
                </div>
            </div>
            <h2>Collection states</h2>
            <div className="actions">
                {Object.entries(states).map(([key, [title, text]]) => (
                    <Button
                        id={key}
                        key={key}
                        onClick={() =>
                            show(
                                title!,
                                <>
                                    <p
                                        role={
                                            key === "Error" ||
                                            key === "Conflict"
                                                ? "alert"
                                                : "status"
                                        }
                                    >
                                        {text}
                                    </p>
                                    <Button
                                        variant="primary"
                                        id="recover"
                                        onClick={close}
                                    >
                                        Return to samples
                                    </Button>
                                </>,
                            )
                        }
                    >
                        {key}
                    </Button>
                ))}
            </div>
        </section>
    );
}
