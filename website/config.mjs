import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { fileURLToPath } from "node:url";

const service = process.env.COUNTER_SERVICE;
if (!service || !/^[a-z0-9-]+$/.test(service))
  throw Error("Set COUNTER_SERVICE to the private counter Worker name");
const config = JSON.parse(
  readFileSync(new URL("./wrangler.jsonc", import.meta.url), "utf8"),
);
config.services = [
  { binding: "COUNTERS", service, entrypoint: "VrdxMetrics" },
];
const output = process.argv[2] ?? fileURLToPath(new URL("./.wrangler/production.json", import.meta.url));
mkdirSync(dirname(output), { recursive: true });
config.main = "../" + config.main;
config.assets.directory = "../" + config.assets.directory;
writeFileSync(output, JSON.stringify(config), {
  mode: 0o600,
});
