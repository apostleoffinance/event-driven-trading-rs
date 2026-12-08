"use client";

import { useEffect, useState } from "react";
import { usePathname, useRouter } from "next/navigation";
import Link from "next/link";
import { QueryProvider } from "@/features/query/QueryProvider";
import { ThemeProvider } from "@/features/theme/ThemeProvider";
import { Sidebar } from "@/components/layout/Sidebar";
import { Topbar } from "@/components/layout/Topbar";
import { hasSession, restoreSession } from "@/lib/auth/session";
import { EDGENEST_SYMBOL_SRC, EDGENEST_LOGO_SRC } from "@/lib/brand-assets";
import { PerformanceDisplayProvider } from "@/features/performance/PerformanceDisplayProvider";
import { OrganizationProvider } from "@/features/organization/OrganizationProvider";
import { WorkspaceProvider } from "@/features/workspace/WorkspaceProvider";
import { EventStreamProvider, useSharedEventStream } from "@/features/events/EventStreamProvider";

function AuthCheckingScreen() {
  return (
    <main className="auth-checking" role="status" aria-label="Checking your EdgeNest session">
      <img src={EDGENEST_SYMBOL_SRC} alt="" width={58} height={50} />
      <span>SECURE WORKSPACE ACCESS</span>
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
  const isPublicPage = pathname === "/" || pathname === "/waitlist";
  const [authResolved, setAuthResolved] = useState(false);
  const [authenticated, setAuthenticated] = useState(false);

  useEffect(() => {
    let active = true;
    if (isPublicPage) {
      setAuthenticated(false);
      setAuthResolved(true);
      return () => { active = false; };
    }
    setAuthResolved(false);
    const initialize = async () => {
      const user = await restoreSession();
      if (!active) return;
      setAuthenticated(Boolean(user) && hasSession());
      setAuthResolved(true);
    };
    void initialize();
    return () => { active = false; };
  }, [isPublicPage, pathname]);

  useEffect(() => {
    const onSessionExpired = () => {
      setAuthenticated(false);
      setAuthResolved(true);
      router.replace("/login");
    };
    window.addEventListener("edgenest:session-expired", onSessionExpired);
    return () => window.removeEventListener("edgenest:session-expired", onSessionExpired);
  }, [router]);

  useEffect(() => {
    if (!isPublicPage && authResolved && !authenticated && pathname !== "/login") {
      const next = pathname ? `?next=${encodeURIComponent(pathname)}` : "";
      router.replace(`/login${next}`);
    }
    if (authResolved && authenticated && pathname === "/login") {
      router.replace("/workspace");
    }
  }, [authResolved, authenticated, isPublicPage, pathname, router]);

  // Public launch pages bypass authentication and authenticated workspace providers.
  if (isPublicPage) return <div className="public-page">{children}</div>;

  if (!authResolved) return <AuthCheckingScreen />;
  if (pathname === "/login") {
    return authenticated ? <AuthCheckingScreen /> : <div className="auth-page">{children}</div>;
  }
  if (!authenticated) return <AuthCheckingScreen />;
  // Platform administration uses identity APIs only; do not mount tenant/trading providers.
  if (pathname === "/admin" || pathname.startsWith("/admin/")) {
    return (
      <div className="app-shell admin-app-shell">
        <header className="topbar admin-topbar">
          <div className="brand">
            <img className="brand-logo" src={EDGENEST_LOGO_SRC} alt="EdgeNest" width={210} height={48} />
            <span className="env-pill shadow">INTERNAL</span>
          </div>
          <div className="topbar-right">
            <span className="admin-console-label">PLATFORM OPERATIONS</span>
            <Link className="btn" href="/workspace">Return to workspace</Link>
          </div>
        </header>
        <aside className="sidebar admin-sidebar" aria-label="Platform administration navigation">
          <div className="nav-section">PLATFORM</div>
          <Link href="/admin" className={`nav-link${pathname === "/admin" ? " active" : ""}`} aria-current={pathname === "/admin" ? "page" : undefined}>
            <span aria-hidden="true">▦</span><span>Platform overview</span>
          </Link>
          <Link href="/admin/users" className={`nav-link${pathname.startsWith("/admin/users") ? " active" : ""}`} aria-current={pathname.startsWith("/admin/users") ? "page" : undefined}>
            <span aria-hidden="true">♙</span><span>User management</span>
          </Link>
          <Link href="/admin/analytics" className={`nav-link${pathname.startsWith("/admin/analytics") ? " active" : ""}`} aria-current={pathname.startsWith("/admin/analytics") ? "page" : undefined}>
            <span aria-hidden="true">▥</span><span>Product analytics</span>
          </Link>
          <Link href="/admin/waitlist" className={`nav-link${pathname.startsWith("/admin/waitlist") ? " active" : ""}`} aria-current={pathname.startsWith("/admin/waitlist") ? "page" : undefined}>
            <span aria-hidden="true">◷</span><span>Waitlist & access</span>
          </Link>
          <div className="admin-sidebar-note">
            <span className="status-dot warn" aria-hidden="true" />
            Internal access only
          </div>
        </aside>
        <main className="main admin-main">{children}</main>
      </div>
    );
  }

  // Protected providers are deliberately mounted only after the session has
  // been restored. This prevents organization, workspace, event-stream and
  // trading queries from running on public/authentication routes.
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
