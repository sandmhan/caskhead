import tailwind from "@tailwindcss/vite";
export default {
    plugins: [tailwind()],
    build: {
        manifest: true,
        assetsInlineLimit: 0,
        modulePreload: false,
        target: "safari17",
    },
};
