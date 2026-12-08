"use client";

import { ApiError, apiRequest } from "@/lib/api/client";

export type SessionUser = { id: string; email: string; display_name: string };
export type SessionValidation =
  | { status: "authenticated"; user: SessionUser }
  | { status: "unauthenticated" }
  | { status: "unavailable"; message: string };

const SESSION_KEY = "edgenest.auth.session.v2";
let sessionVerified = false;

function readUser(): SessionUser | null {
  if (typeof window === "undefined") return null;
  try {
    const raw = window.sessionStorage.getItem(SESSION_KEY);
    if (!raw) return null;
    const value = JSON.parse(raw) as { user?: SessionUser };
    return value.user?.id && value.user.email ? value.user : null;
  } catch { return null; }
}

function writeUser(user: SessionUser): void {
  if (typeof window !== "undefined") {
    const safeUser: SessionUser = { id: user.id, email: user.email, display_name: user.display_name || user.email };
    window.sessionStorage.setItem(SESSION_KEY, JSON.stringify({ user: safeUser }));
    window.sessionStorage.removeItem("edgenest.auth.session.v1");
    sessionVerified = true;
  }
}

export function getSessionUser(): SessionUser | null { return readUser(); }
export function hasSession(): boolean { return Boolean(readUser()); }
export function clearSession(): void {
  if (typeof window !== "undefined") {
    window.sessionStorage.removeItem(SESSION_KEY);
    window.sessionStorage.removeItem("edgenest.auth.session.v1");
    sessionVerified = false;
  }
}
export function getAccessToken(): string | null { return null; }

export async function login(email: string, password: string): Promise<SessionUser> {
  const response = await apiRequest<{ user: SessionUser }>("/api/v1/auth/login", {
    method: "POST", auth: false, service: "identity", body: JSON.stringify({ email, password }),
  });
  if (!response.user?.id) throw new Error("The identity service returned an invalid session.");
  writeUser(response.user);
  return response.user;
}

export async function register(email: string, display_name: string, password: string): Promise<SessionUser> {
  const response = await apiRequest<{ user: SessionUser }>("/api/v1/auth/register", {
    method: "POST", auth: false, service: "identity", body: JSON.stringify({ email, display_name, password }),
  });
  if (!response.user?.id) throw new Error("The identity service returned an invalid session.");
  writeUser(response.user);
  return response.user;
}

let restoreInFlight: Promise<SessionUser | null> | null = null;
let validationInFlight: Promise<SessionValidation> | null = null;
type BrowserLockManager = { request<T>(name: string, callback: () => Promise<T>): Promise<T> };

/** Always asks the BFF to verify the HttpOnly cookie; cached user hints never unlock the workspace. */
export async function validateSession(): Promise<SessionValidation> {
  if (typeof window === "undefined") return { status: "unauthenticated" };
  if (validationInFlight) return validationInFlight;
  validationInFlight = (async (): Promise<SessionValidation> => {
    try {
      const verify = async (): Promise<SessionValidation> => {
        const payload = await apiRequest<{ authenticated: boolean; user?: SessionUser }>("", {
          method: "POST", auth: false, service: "session", body: JSON.stringify({}),
        });
        if (!payload.authenticated) {
          clearSession();
          return { status: "unauthenticated" };
        }
        if (!payload.user?.id || !payload.user.email) {
          return { status: "unavailable", message: "The identity service returned an invalid session response." };
        }
        writeUser(payload.user);
        return { status: "authenticated", user: payload.user };
      };
      const locks = (navigator as Navigator & { locks?: BrowserLockManager }).locks;
      return locks ? await locks.request("edgenest-bff-session-refresh", verify) : await verify();
    } catch (error) {
      if (error instanceof ApiError && error.status === 401) {
        clearSession();
        return { status: "unauthenticated" };
      }
      return {
        status: "unavailable",
        message: "EdgeNest could not verify your session. Check your connection and try again.",
      };
    } finally {
      validationInFlight = null;
    }
  })();
  return validationInFlight;
}

/** Restores a non-sensitive display hint for legacy callers; not an authorization decision. */
export async function restoreSession(): Promise<SessionUser | null> {
  if (typeof window !== "undefined") window.sessionStorage.removeItem("edgenest.auth.session.v1");
  const cached = readUser();
  if (sessionVerified && cached) return cached;
  if (restoreInFlight) return restoreInFlight;
  restoreInFlight = (async () => {
    const result = await validateSession();
    return result.status === "authenticated" ? result.user : null;
  })().finally(() => { restoreInFlight = null; });
  return restoreInFlight;
}

export async function refreshSession(): Promise<boolean> {
  sessionVerified = false;
  return (await validateSession()).status === "authenticated";
}

export async function logout(): Promise<void> {
  try {
    await apiRequest<void>("/api/v1/auth/logout", {
      method: "POST", auth: false, service: "identity", body: JSON.stringify({}),
    });
  } finally { clearSession(); }
}

export async function getCurrentUser(): Promise<SessionUser> {
  const result = await validateSession();
  if (result.status !== "authenticated") {
    throw new ApiError(
      result.status === "unavailable" ? result.message : "Sign in to continue.",
      result.status === "unavailable" ? 503 : 401,
      result.status === "unavailable" ? "identity_unavailable" : "unauthorized",
    );
  }
  return result.user;
}
