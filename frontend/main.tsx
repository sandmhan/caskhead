import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import {
    House,
    LibraryBig,
    Wine,
    Menu,
    Moon,
    Sun,
    ArrowLeft,
    SlidersHorizontal,
    PanelsTopLeft,
} from "lucide-react";
import { Button, Choices, Dialog, type Bottle, type Show } from "./ui";
import { Collection } from "./Collection";
import { Overview } from "./Overview";
import { Details, Tasting } from "./Journal";
import { System } from "./System";
import "./style.css";
import "./responsive.css";

declare global {
    interface Window {
        violations: string[];
    }
}
window.violations = [];
document.addEventListener("securitypolicyviolation", (e) =>
    window.violations.push(`${e.violatedDirective} ${e.blockedURI}`),
);
const links = {
    overview: [House, "Overview"],
    collection: [LibraryBig, "Collection"],
    tastings: [Wine, "Tastings"],
    system: [SlidersHorizontal, "Settings"],
} as const;
type Page = keyof typeof links | "detail" | "tasting";
const themes = ["System", "Paper", "Night"] as const,
    densities = ["Comfortable", "Compact"] as const;
function Brand() {
    return (
        <div className="brand">
            <svg
                width="32"
                height="36"
                viewBox="0 0 32 36"
                fill="none"
                stroke="currentColor"
                strokeWidth="2.1"
                aria-hidden="true"
            >
                <path d="M5 5Q16 1 27 5Q33 18 27 31Q16 35 5 31Q-1 18 5 5ZM12 4Q8 18 12 32M20 4Q24 18 20 32M4 10Q16 7 28 10M4 26Q16 29 28 26" />
            </svg>
            Caskhead
        </div>
    );
}
function Landscape() {
    return (
        <div className="land">
            <svg
                viewBox="0 0 224 150"
                stroke="currentColor"
                strokeWidth=".7"
                fill="none"
                aria-hidden="true"
            >
                <circle cx="156" cy="38" r="17" />
                <path d="M39 83V60L53 46H91L105 60V85M53 46L66 60V84M66 60H105M46 84V68H55V84M77 57V16H81L85 57M74 68h5v7h-5zM91 68h5v7h-5z" />
                {Array.from({ length: 12 }, (_, i) => (
                    <path
                        key={i}
                        d={`M-4 ${93 + i * 6}Q40 ${60 + i * 7} 230 ${110 + i * 5} M${i * 8} 153Q60 ${80 + i * 4} 230 ${45 + i * 9}`}
                    />
                ))}
            </svg>
            Private cellar · Demo
        </div>
    );
}
function App() {
    const restore = useRef<{ id: string; y: number } | null>(null);
    const [page, set] = useState<Page>("collection"),
        [b, pick] = useState<Bottle>(),
        [from, source] = useState<Page>("collection");
    const [theme, themeTo] = useState<(typeof themes)[number]>("System"),
        [density, resize] = useState<(typeof densities)[number]>("Comfortable");
    const [modal, dialog] = useState<{
            title: string;
            body: ReactNode;
            cancel: string;
        }>(),
        [dirty, mark] = useState(false),
        [notice, tell] = useState("");
    const close = () => dialog(undefined),
        show: Show = (title, body, cancel = "Cancel") =>
            dialog({ title, body, cancel });
    function navigate(next: Page, viaNavigation = false) {
        function leave() {
            if (viaNavigation) restore.current = null;
            close();
            mark(false);
            set(next);
            tell("");
        }
        if (dirty) {
            show(
                "Discard this tasting?",
                <>
                    <p>Leaving will discard your unsaved impressions.</p>
                    <Button id="discard" onClick={leave}>
                        Discard
                    </Button>
                </>,
                "Keep editing",
            );
            return;
        }
        leave();
    }
    function open(b: Bottle) {
        restore.current =
            page === "collection" ? { id: b.id, y: scrollY } : null;
        source(page);
        pick(b);
        navigate("detail");
    }
    useLayoutEffect(() => {
        if (page === "collection" && restore.current) {
            const { id, y } = restore.current;
            restore.current = null;
            const target = document.querySelector<HTMLElement>(
                `[data-purchase="${id}"]`,
            );
            if (target) {
                window.scrollTo(0, y);
                target.focus();
                return;
            }
        }
        document.querySelector<HTMLElement>("main h1:not([hidden] *)")?.focus();
        window.scrollTo(0, 0);
    }, [page]);
    const current =
        page === "detail"
            ? "collection"
            : page === "tasting"
              ? "tastings"
              : page;
    const nav = (Object.keys(links) as (keyof typeof links)[]).map((k) => {
        const [Icon, title] = links[k];
        return (
            <a
                key={k}
                aria-current={current === k ? "page" : undefined}
                href={"#" + k}
            >
                <Icon />
                {title}
            </a>
        );
    });
    const [osNight, prefer] = useState(
        matchMedia("(prefers-color-scheme:dark)").matches,
    );
    useLayoutEffect(() => {
        const media = matchMedia("(prefers-color-scheme:dark)");
        const update = () => prefer(media.matches);
        media.addEventListener("change", update);
        return () => media.removeEventListener("change", update);
    }, []);
    const dark = theme === "Night" || (theme === "System" && osNight);
    const rail = (
        <nav aria-label="Cellar">
            <p className="eyebrow">My cellar</p>
            {nav.slice(0, 3)}
            <hr />
            {nav[3]}
            <Button
                variant="ghost"
                id="theme"
                onClick={() => themeTo(dark ? "Paper" : "Night")}
            >
                {dark ? <Sun /> : <Moon />}
                {dark ? "Light mode" : "Dark mode"}
            </Button>
        </nav>
    );
    return (
        <div
            className={`${dark ? "Night" : "Paper"} ${density}`}
            onClick={(e) => {
                const link = (e.target as Element).closest("a");
                if (!link) return;
                const name = link.hash.slice(1);
                if (Object.hasOwn(links, name)) {
                    e.preventDefault();
                    navigate(name as Page, true);
                }
            }}
        >
            <a className="skip" href="#content">
                Skip to content
            </a>
            <aside>
                <Brand />
                {modal?.title !== "Menu" && rail}
                <Landscape />
            </aside>
            <div className="narrow row">
                <Brand />
                <Button
                    aria-label="Menu"
                    id="menu"
                    variant="ghost"
                    onClick={() => show("Menu", null, "Close")}
                >
                    <Menu />
                </Button>
            </div>
            <main id="content" tabIndex={-1}>
                <Collection
                    hidden={page !== "collection"}
                    open={open}
                    show={show}
                    close={close}
                />
                {(page === "overview" || page === "tastings") && (
                    <Overview open={open} journal={page === "tastings"} />
                )}
                {page === "system" && (
                    <System
                        options={
                            <>
                                <Choices
                                    title="Appearance"
                                    options={themes}
                                    change={themeTo}
                                    value={theme}
                                />
                                <Choices
                                    title="Density"
                                    options={densities}
                                    change={resize}
                                    value={density}
                                />
                            </>
                        }
                        show={show}
                        close={close}
                    />
                )}
                {b && (page === "detail" || page === "tasting") && (
                    <>
                        <div className="crumb actions">
                            <Button
                                variant="ghost"
                                id="back"
                                onClick={() =>
                                    navigate(
                                        page === "detail" ? from : "detail",
                                    )
                                }
                            >
                                <ArrowLeft />
                                {page === "tasting"
                                    ? b.name
                                    : links[from as keyof typeof links][1]}
                            </Button>{" "}
                            › {page === "detail" ? b.name : "Tasting history"}
                        </div>
                        {notice && <p role="status">{notice}</p>}
                        {page === "detail" ? (
                            <Details
                                b={b}
                                show={show}
                                taste={() => navigate("tasting")}
                            />
                        ) : (
                            <Tasting
                                b={b}
                                show={show}
                                dirty={() => mark(true)}
                                cancel={() => navigate("detail")}
                                finish={() => {
                                    mark(false);
                                    close();
                                    set("detail");
                                    tell("Preview complete. No tasting saved.");
                                }}
                            />
                        )}
                    </>
                )}
            </main>
            <nav className="bottom" aria-label="Primary">
                {nav.slice(0, 3)}
                <a
                    href="#system"
                    aria-current={current === "system" ? "page" : undefined}
                >
                    <PanelsTopLeft />
                    Settings
                </a>
            </nav>
            {modal && (
                <Dialog
                    key={modal.title}
                    title={modal.title}
                    close={close}
                    cancel={modal.cancel}
                >
                    {modal.title === "Menu" ? rail : modal.body}
                </Dialog>
            )}
        </div>
    );
}
createRoot(document.getElementById("root")!).render(<App />);
