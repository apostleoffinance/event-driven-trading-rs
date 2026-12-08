"use client";

import { useCallback, useEffect, useState } from "react";
import { usePathname, useRouter } from "next/navigation";
import { QueryProvider } from "@/features/query/QueryProvider";
import { ThemeProvider } from "@/features/theme/ThemeProvider";
import { Sidebar } from "@/components/layout/Sidebar";
import { Topbar } from "@/components/layout/Topbar";
import { clearSession, validateSession } from "@/lib/auth/session";
import { EDGENEST_SYMBOL_SRC } from "@/lib/brand-assets";
import { PerformanceDisplayProvider } from "@/features/performance/PerformanceDisplayProvider";
import { OrganizationProvider } from "@/features/organization/OrganizationProvider";
import { WorkspaceProvider } from "@/features/workspace/WorkspaceProvider";
import { EventStreamProvider, useSharedEventStream } from "@/features/events/EventStreamProvider";

type AuthStatus = "checking" | "authenticated" | "unauthenticated" | "unavailable";

function AuthCheckingScreen() {
  return (
    <main className="auth-checking" role="status" aria-label="Checking your EdgeNest session">
      <img src={EDGENEST_SYMBOL_SRC} alt="" width={58} height={50} />
      <span>SECURE WORKSPACE ACCESS</span>
    </main>
  );
}

function AuthUnavailableScreen({ onRetry }: { onRetry: () => void }) {
  return (
    <main className="auth-checking" role="alert">
      <img src={EDGENEST_SYMBOL_SRC} alt="" width={58} height={50} />
      <h1>Unable to verify your session</h1>
      <p>EdgeNest cannot confirm your workspace access right now. Your trading workspace remains locked until verification succeeds.</p>
      <button className="btn primary" type="button" onClick={onRetry}>Try again</button>
    </main>
  );
}

function AuthenticatedWorkspace({ children }: { children: React.ReactNode }) {
  const [collapsed, setCollapsed] = useState(false);
  const [mobileOpen, setMobileOpen] = useState(false);
  const stream = useSharedEventStream();
  return (
    <div className={`app-shell${collapsed ? " collapsed" : ""}`}>
      <Topbar collapsed={collapsed} eventConnected={stream.connected} onToggleCollapse={() => {
        if (typeof window !== "undefined" && window.matchMedia("(max-width: 900px)").matches) {
          setMobileOpen(value => !value);
        } else {
          setCollapsed(value => !value);
        }
      }} />
      <Sidebar collapsed={collapsed} mobileOpen={mobileOpen} onNavigate={() => setMobileOpen(false)} />
      <main className="main">{children}</main>
    </div>
  );
}

function ShellInner({ children }: { children: React.ReactNode }) {
  const pathname = usePathname();
  const router = useRouter();
  const [authStatus, setAuthStatus] = useState<AuthStatus>("checking");
  const [verifiedPathname, setVerifiedPathname] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const retryVerification = useCallback(() => setAttempt(value => value + 1), []);

  useEffect(() => {
    let active = true;
    setAuthStatus("checking");
    void validateSession().then(result => {
      if (!active) return;
      setAuthStatus(result.status);
      setVerifiedPathname(pathname);
    });
    return () => { active = false; };
  }, [pathname, attempt]);

  useEffect(() => {
    const onSessionExpired = () => {
      clearSession();
      setAuthStatus("unauthenticated");
      const next = pathname && pathname !== "/" ? `?next=${encodeURIComponent(pathname)}` : "";
      router.replace(`/login${next}`);
    };
    window.addEventListener("edgenest:session-expired", onSessionExpired);
    return () => window.removeEventListener("edgenest:session-expired", onSessionExpired);
  }, [pathname, router]);

  useEffect(() => {
    if (authStatus === "unauthenticated" && pathname !== "/login") {
      const next = pathname && pathname !== "/" ? `?next=${encodeURIComponent(pathname)}` : "";
      router.replace(`/login${next}`);
    }
    if (authStatus === "authenticated" && pathname === "/login") {
      const requested = new URLSearchParams(window.location.search).get("next");
      const destination = requested && requested.startsWith("/") && !requested.startsWith("//") ? requested : "/";
      router.replace(destination);
    }
  }, [authStatus, pathname, router]);

  if (verifiedPathname !== pathname || authStatus === "checking") return <AuthCheckingScreen />;
  if (authStatus === "unavailable") return <AuthUnavailableScreen onRetry={retryVerification} />;
  if (pathname === "/login") {
    return authStatus === "authenticated" ? <AuthCheckingScreen /> : <div className="auth-page">{children}</div>;
  }
  if (authStatus !== "authenticated") return <AuthCheckingScreen />;

  // Protected providers are mounted only after the BFF confirms the HttpOnly
  // session. A cached sessionStorage user hint never unlocks the workspace.
  return (
    <OrganizationProvider>
      <WorkspaceProvider>
        <EventStreamProvider>
          <PerformanceDisplayProvider>
            <AuthenticatedWorkspace>{children}</AuthenticatedWorkspace>
          </PerformanceDisplayProvider>
        </EventStreamProvider>
      </WorkspaceProvider>
    </OrganizationProvider>
  );
}

export function AppShell({ children }: { children: React.ReactNode }) {
  return (
    <ThemeProvider>
      <QueryProvider>
        <ShellInner>{children}</ShellInner>
      </QueryProvider>
    </ThemeProvider>
  );
}
