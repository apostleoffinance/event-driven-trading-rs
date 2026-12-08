#!/usr/bin/env node
import assert from "node:assert/strict";
import { randomBytes, randomUUID } from "node:crypto";

const base = (process.env.STAGING_FRONTEND_URL || "").replace(/\/$/, "");
if (!base) {
  console.error("Set STAGING_FRONTEND_URL to the Cloudflare PR preview URL.");
  process.exit(2);
}
const origin = new URL(base).origin;
assert.equal(new URL(base).protocol, "https:", "Staging preview must use HTTPS.");

const jar = new Map();
const cookieHeader = () => [...jar.entries()].map(([name, value]) => `${name}=${value}`).join("; ");
function setCookies(headers) {
  const values = typeof headers.getSetCookie === "function"
    ? headers.getSetCookie()
    : (headers.get("set-cookie") ? [headers.get("set-cookie")] : []);
  for (const line of values) {
    const pair = line.split(";", 1)[0];
    const index = pair.indexOf("=");
    if (index < 1) continue;
    const name = pair.slice(0, index);
    const value = pair.slice(index + 1);
    const maxAge = line.match(/(?:^|;)\s*Max-Age=(\d+)/i);
    if (maxAge && Number(maxAge[1]) === 0) jar.delete(name);
    else jar.set(name, value);
    if (name.includes("access") || name.includes("refresh")) {
      assert.match(line, /HttpOnly/i, `${name} must be HttpOnly`);
      assert.match(line, /Secure/i, `${name} must be Secure`);
      assert.match(line, /SameSite=Lax/i, `${name} must use SameSite=Lax`);
      assert.match(line, /Path=\//i, `${name} must be scoped to Path=/`);
      assert.doesNotMatch(line, /Domain=/i, `${name} must remain host-only`);
    }
  }
}
async function request(path, options = {}) {
  const headers = new Headers(options.headers || {});
  const cookie = cookieHeader();
  if (cookie) headers.set("Cookie", cookie);
  const response = await fetch(`${base}${path}`, {
    ...options,
    headers,
    redirect: "manual",
    cache: "no-store",
    signal: AbortSignal.timeout(20_000),
  });
  setCookies(response.headers);
  return response;
}
async function csrf() {
  const response = await request("/api/bff/csrf", { method: "GET" });
  assert.equal(response.status, 204, "CSRF bootstrap must return 204");
  const csrfName = jar.has("__Host-edgenest_csrf") ? "__Host-edgenest_csrf" : "edgenest_csrf";
  const token = jar.get(csrfName);
  assert.ok(token, "CSRF bootstrap must set the host-only CSRF cookie");
  return decodeURIComponent(token);
}
async function mutate(path, body) {
  const token = await csrf();
  return request(path, {
    method: "POST",
    headers: {
      Origin: origin,
      "Content-Type": "application/json",
      "X-CSRF-Token": token,
    },
    body: JSON.stringify(body ?? {}),
  });
}
async function json(response) {
  const text = await response.text();
  try { return text ? JSON.parse(text) : null; }
  catch { throw new Error(`Expected JSON from ${response.url}; got: ${text.slice(0, 300)}`); }
}
async function session() {
  const response = await mutate("/api/bff/session", {});
  assert.equal(response.status, 200, "Session verification must return 200");
  return json(response);
}
async function logout() {
  const response = await mutate("/api/bff/identity/api/v1/auth/logout", {});
  assert.equal(response.status, 204, "Logout must return 204");
}

console.log("1/8 BFF health");
{
  const response = await request("/api/bff/health");
  assert.equal(response.status, 200, "BFF health must reach the staging gateway");
  assert.match(await response.text(), /ok/i);
}
console.log("2/8 CSRF bootstrap");
const csrfToken = await csrf();
assert.ok(csrfToken.length >= 16);

const email = `edgenest-preview-${Date.now()}-${randomUUID().slice(0, 8)}@example.com`;
const password = randomBytes(24).toString("base64url");
console.log("3/8 registration and secure cookie issuance");
{
  const response = await mutate("/api/bff/identity/api/v1/auth/register", {
    email,
    display_name: "EdgeNest Preview Acceptance",
    password,
  });
  assert.equal(response.status, 200, `BFF registration failed: ${response.status} ${(await response.clone().text()).slice(0, 300)}`);
  const payload = await json(response);
  assert.ok(payload?.user?.id && payload?.user?.email, "Registration must return a safe user object");
  assert.equal(payload.access_token, undefined, "Access token must not be exposed to browser JavaScript");
  assert.equal(payload.refresh_token, undefined, "Refresh token must not be exposed to browser JavaScript");
  assert.ok([...jar.keys()].some(name => name.includes("access")), "HttpOnly access cookie missing");
  assert.ok([...jar.keys()].some(name => name.includes("refresh")), "HttpOnly refresh cookie missing");
}
console.log("4/8 session, journal and market-data APIs");
{
  const current = await session();
  assert.equal(current.authenticated, true, "Newly registered user must have an authenticated session");
  assert.ok(current.user?.id, "Session response must include the authenticated user");

  const journal = await request("/api/bff/journal/api/v1/journal/accounts");
  assert.equal(journal.status, 200, "Authenticated journal accounts request must pass");
  const journalBody = await json(journal);
  assert.ok(Array.isArray(journalBody?.data), "Journal accounts response must contain data[]");

  const providersResponse = await request("/api/bff/market-data/api/v1/market-data/providers");
  assert.equal(providersResponse.status, 200, "Market-data providers must pass through the BFF");
  const providers = await json(providersResponse);
  assert.ok(Array.isArray(providers?.providers) && providers.providers.length > 0, "Provider registry must contain providers");

  const instrumentsResponse = await request("/api/bff/market-data/api/v1/market-data/instruments");
  assert.equal(instrumentsResponse.status, 200, "Market-data instruments must pass through the BFF");
  const instruments = await json(instrumentsResponse);
  assert.ok(Array.isArray(instruments?.instruments) && instruments.instruments.length > 0, "Instrument catalogue must contain instruments");
}
console.log("5/8 refresh-token rotation");
{
  const accessName = jar.has("__Host-edgenest_access") ? "__Host-edgenest_access" : "edgenest_access";
  const previousAccess = jar.get(accessName);
  assert.ok(previousAccess, "Access cookie missing before refresh test");
  jar.delete(accessName);
  const refreshed = await session();
  assert.equal(refreshed.authenticated, true, "Refresh cookie must restore the session after access-cookie removal");
  assert.ok(jar.get(accessName), "BFF must issue a new access cookie after refresh");
  assert.notEqual(jar.get(accessName), previousAccess, "Refreshed access token must rotate");
}
console.log("6/8 logout and session invalidation");
await logout();
{
  const current = await session();
  assert.equal(current.authenticated, false, "Session must be unauthenticated after logout");
}
console.log("7/8 login using the same staging test identity");
{
  const response = await mutate("/api/bff/identity/api/v1/auth/login", { email, password });
  assert.equal(response.status, 200, `Login failed: ${response.status} ${(await response.clone().text()).slice(0, 300)}`);
  const payload = await json(response);
  assert.ok(payload?.user?.id, "Login must return a safe user object");
  assert.equal(payload.access_token, undefined, "Login must not expose access token to browser JavaScript");
  const current = await session();
  assert.equal(current.authenticated, true, "Login must establish a valid BFF session");
}
console.log("8/8 final logout");
await logout();
{
  const current = await session();
  assert.equal(current.authenticated, false, "Final logout must clear the session");
  const protectedJournal = await request("/api/bff/journal/api/v1/journal/accounts");
  assert.equal(protectedJournal.status, 401, "Protected journal API must reject requests after logout");
}
console.log("PASS: staging BFF registration, login, CSRF, HttpOnly cookies, session restore, refresh rotation, journal, market data and logout.");
console.log(`Staging test identity created: ${email}`);
