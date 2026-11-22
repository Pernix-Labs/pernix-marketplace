import { RouteView } from "./router";
import { Shell } from "./shell/Shell";

export function App() {
  return (
    <Shell>
      <RouteView />
    </Shell>
  );
}
