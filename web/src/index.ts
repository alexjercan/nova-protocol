import "./style.css";
import { initSite } from "./site";
import { initLanding } from "./landing";
import { disablePlayWithoutWebGpu } from "./webgpu";
import { enhanceDownloadButtons } from "./downloads";

initSite();
disablePlayWithoutWebGpu();
initLanding();
void enhanceDownloadButtons();
