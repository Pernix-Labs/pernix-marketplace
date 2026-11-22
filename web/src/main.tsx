/// <reference types="vite/client" />
import { render } from "preact";
import "./ui/ui.css";
import "./ui/atoms.css";
import "./pages/pages.css";
import "./shell/shell.css";
import { App } from "./app";
import { live } from "./live";

// biome-ignore lint/style/noNonNullAssertion: #app is in index.html
render(<App />, document.getElementById("app")!);
// /open starts the stream itself after the token exchange.
if (location.pathname !== "/open") live.start();
