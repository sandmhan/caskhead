import {
    useLayoutEffect,
    useRef,
    type ComponentProps,
    type ReactNode,
} from "react";
import { Star } from "lucide-react";
import type demo from "./demo.json";
export type Bottle = (typeof demo.bottles)[number];
export type Show = (title: string, body: ReactNode, cancel?: string) => void;

// Locally narrowed shadcn new-york-v4 Button and Input (SHADCN-LICENSE.md).
export function Button({
    variant = "outline",
    className = "",
    ...props
}: ComponentProps<"button"> & { variant?: "primary" | "outline" | "ghost" }) {
    const variants = {
        primary: "bg-primary text-primary-foreground",
        outline: "border border-input bg-background",
        ghost: "hover:bg-accent",
    };
    return (
        <button
            data-slot="button"
            type="button"
            className={`inline-flex items-center justify-center gap-2 rounded-md text-sm font-medium px-4 py-2 ${variants[variant]} ${className}`}
            {...props}
        />
    );
}
export function Input({ className = "", ...props }: ComponentProps<"input">) {
    return (
        <input
            data-slot="input"
            className={`w-full min-w-0 rounded-md border border-input bg-background px-3 py-1 text-base aria-invalid:border-destructive ${className}`}
            {...props}
        />
    );
}
export function Dialog({
    title,
    children,
    close,
    cancel,
}: {
    title: string;
    children: ReactNode;
    close: () => void;
    cancel: string;
}) {
    const ref = useRef<HTMLDialogElement>(null);
    useLayoutEffect(() => {
        const d = ref.current!;
        d.showModal();
        d.querySelector("h2")?.focus();
        return () => d.close();
    }, []);
    return (
        <dialog
            ref={ref}
            aria-labelledby="target"
            onCancel={(e) => {
                e.preventDefault();
                close();
            }}
            onKeyDown={(e) => {
                if (e.key !== "Tab") return;
                const nodes = Array.from(
                    e.currentTarget.querySelectorAll<HTMLElement>(
                        "a,button,input,select,textarea",
                    ),
                );
                const first = nodes[0],
                    last = nodes.at(-1);
                if (
                    e.shiftKey &&
                    (document.activeElement === first ||
                        document.activeElement?.tagName === "H2")
                ) {
                    e.preventDefault();
                    last?.focus();
                } else if (!e.shiftKey && document.activeElement === last) {
                    e.preventDefault();
                    first?.focus();
                }
            }}
        >
            <h2 tabIndex={-1} id="target">
                {title}
            </h2>
            {children}
            <Button onClick={close}>{cancel}</Button>
        </dialog>
    );
}
export function Choices<T extends string>({
    title,
    options,
    value,
    change,
    icons,
}: {
    title: string;
    options: readonly T[];
    value: T;
    change: (v: T) => void;
    icons?: ReactNode[];
}) {
    return (
        <fieldset className="choices">
            <legend className="sr-only">{title}</legend>
            {options.map((v, i) => (
                <label key={v} htmlFor={v}>
                    <input
                        className="sr-only"
                        id={v}
                        name={title}
                        aria-label={v}
                        type="radio"
                        checked={value === v}
                        onChange={() => change(v)}
                    />
                    {icons?.[i]}
                    <span>{v}</span>
                </label>
            ))}
        </fieldset>
    );
}
const files = import.meta.glob("../fixtures/demo/artwork/*.png", {
    query: "?url",
    import: "default",
    eager: true,
});
export function Photo({ b, full = false }: { b: Bottle; full?: boolean }) {
    const ref = useRef<HTMLCanvasElement>(null);
    useLayoutEffect(() => {
        const canvas = ref.current!,
            ctx = canvas.getContext("2d")!,
            stop = new AbortController();
        delete canvas.dataset.ready;
        ctx.clearRect(0, 0, 360, 480);
        async function draw() {
            const path = `../fixtures/demo/artwork/${String(b.row).padStart(2, "0")}.png`;
            const response = await fetch(String(files[path]), {
                signal: stop.signal,
                credentials: "omit",
                redirect: "error",
                mode: "same-origin",
            });
            if (!response.ok) throw Error("Preview unavailable");
            const image = await createImageBitmap(await response.blob());
            if (!stop.signal.aborted) {
                ctx.save();
                if (!full) {
                    // Only these synthetic labels have author-supplied staging paths.
                    const mask = new Path2D(b.outline);
                    mask.roundRect(176 - b.neck, b.top, 2 * b.neck + 8, 27, 5);
                    ctx.clip(mask);
                }
                ctx.drawImage(image, 0, 0);
                ctx.restore();
                canvas.dataset.ready = "true";
            }
            image.close();
        }
        draw().catch(() => {
            if (!stop.signal.aborted) {
                ctx.fillStyle = "#252722";
                ctx.font = "20px sans-serif";
                ctx.fillText("Preview unavailable", 72, 240);
            }
        });
        return () => stop.abort();
    }, [b, full]);
    return (
        <div className={"well tone" + (b.row % 4) + (full ? " full" : "")}>
            <canvas
                ref={ref}
                role="img"
                aria-label={`${b.brand} · ${b.name}, ${b.size} mL`}
                width="360"
                height="480"
            />
            {!full && b.favorite && (
                <Star aria-label="Favorite" role="img" fill="currentColor" />
            )}
        </div>
    );
}
export function Name({ b }: { b: Bottle }) {
    return (
        <>
            {b.name}
            {b.name === "Starlit Rye" && <small> …{b.id.slice(-6)}</small>}
        </>
    );
}
export function Status({ b }: { b: Bottle }) {
    return (
        <div className="row status">
            <strong className={b.status}>● {b.status}</strong>
            {b.left} mL left
        </div>
    );
}
export function date(day: string) {
    return new Date(day + "T00:00Z").toLocaleDateString("en-US", {
        month: "short",
        day: "numeric",
        year: "numeric",
        timeZone: "UTC",
    });
}
