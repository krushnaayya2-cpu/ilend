import { FakeBridge, isTauri, tauriBridge } from "./bridge";
import { mountIsland } from "./island";
import { demoScript } from "./demo";

const app = document.getElementById("app")!;
if (isTauri()) {
  tauriBridge().then((bridge) => mountIsland(app, bridge));
} else {
  // opened in a normal browser (npm run dev): play a demo session
  const fake = new FakeBridge();
  mountIsland(app, fake);
  demoScript(fake);
}
