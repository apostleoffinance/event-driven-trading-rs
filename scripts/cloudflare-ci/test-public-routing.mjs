import assert from "node:assert/strict";
import { readFileSync, existsSync } from "node:fs";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const rootPage = read("../../frontend/src/app/page.tsx");
const appShell = read("../../frontend/src/components/layout/AppShell.tsx");
const loginPage = read("../../frontend/src/app/login/page.tsx");
const sidebar = read("../../frontend/src/components/layout/Sidebar.tsx");

assert.match(rootPage, /import WaitlistPage from ["']\.\/waitlist\/page["']/);
assert.match(rootPage, /return <WaitlistPage \/>/);
assert.ok(existsSync(new URL("../../frontend/src/app/workspace/page.tsx", import.meta.url)), "Command Centre must exist at /workspace");

assert.match(appShell, /pathname === ["']\/["'] \|\| pathname === ["']\/waitlist["']/);
assert.match(appShell, /if \(isPublicPage\) return <div className="public-page">/);
assert.match(appShell, /if \(!isPublicPage && authResolved && !authenticated && pathname !== ["']\/login["']\)/);
assert.match(appShell, /router\.replace\(["']\/workspace["']\)/);

assert.match(loginPage, /router\.replace\(["']\/workspace["']\)/);
assert.match(loginPage, /requested !== ["']\/["']/);
assert.match(loginPage, /requested !== ["']\/waitlist["']/);
assert.match(loginPage, /: ["']\/workspace["']/);
assert.match(sidebar, /href: ["']\/workspace["'], label: ["']Dashboard["']/);
assert.match(sidebar, /pathname === ["']\/workspace["']/);

console.log("PUBLIC ROUTING CONTRACTS: PASS");
