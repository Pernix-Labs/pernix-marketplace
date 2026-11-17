import { render } from "preact";
import { App } from "./app";

// biome-ignore lint/style/noNonNullAssertion: #app is in index.html
render(<App />, document.getElementById("app")!);
