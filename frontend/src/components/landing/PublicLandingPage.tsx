"use client";
import Link from "next/link";
import { EDGENEST_LOGO_SRC } from "@/lib/brand-assets";
import { ArrowRight, Activity, BarChart3, Calculator, ShieldCheck, BookOpen, Layers3, Network, Workflow, BrainCircuit } from "lucide-react";

const capabilities = [
  { id: "infrastructure", icon: Network, title: "Trading Infrastructure", detail: "A connected workspace for the systems and workflows around every trade." },
  { id: "risk", icon: ShieldCheck, title: "Risk", detail: "Plan exposure, understand limits and keep risk visible across accounts." },
  { id: "execution", icon: Workflow, title: "Execution", detail: "Bring trade planning, account activity and execution workflows together." },
  { id: "intelligence", icon: BrainCircuit, title: "Intelligence", detail: "Turn journal data and performance analytics into clearer decisions." },
];

export function PublicLandingPage() {
  return (
    <div className="public-landing">
      <div className="landing-orb landing-orb--one" aria-hidden="true" />
      <div className="landing-orb landing-orb--two" aria-hidden="true" />
      <header className="landing-nav">
        <Link href="/" className="landing-brand" aria-label="EdgeNest home">
          <img className="landing-brand-logo" src={EDGENEST_LOGO_SRC} alt="EdgeNest" width={315} height={72} />
        </Link>
        <nav aria-label="Main navigation">
          <a href="#infrastructure">Trading Infrastructure</a>
          <a href="#risk">Risk</a>
          <a href="#execution">Execution</a>
          <a href="#intelligence">Intelligence</a>
          <Link href="/login" className="landing-signin">Sign in</Link>
          <Link href="/waitlist" className="landing-nav-cta">Join waitlist <ArrowRight size={14} /></Link>
        </nav>
      </header>
      <main>
        <section className="landing-hero">
          <div className="landing-kicker"><span /> TRADING WORKSPACE</div>
          <h1>Trade with a clearer<br /><span>point of view.</span></h1>
          <p className="landing-lede">One workspace for position sizing, trade journaling, performance analytics and risk oversight.</p>
          <div className="landing-actions">
            <Link href="/waitlist" className="landing-primary">Join waitlist <ArrowRight size={16} /></Link>
            <a href="#platform" className="landing-secondary">Explore the platform <span>↓</span></a>
          </div>
          <div className="landing-visual" aria-label="Illustration of a trading analytics workspace">
            <div className="landing-visual-top">
              <div><span className="landing-window-dot" /><span className="landing-window-dot" /><span className="landing-window-dot" /></div>
              <span>EDGE / OVERVIEW</span><span className="landing-paper">PAPER</span>
            </div>
            <div className="landing-visual-body">
              <div className="landing-visual-side">
                <span className="active"><Layers3 size={14} /></span><span><Activity size={14} /></span><span><BarChart3 size={14} /></span><span><ShieldCheck size={14} /></span>
              </div>
              <div className="landing-visual-content">
                <div className="landing-visual-heading">
                  <div><small>WORKSPACE</small><strong>Trading overview</strong></div><span>● SYSTEM READY</span>
                </div>
                <div className="landing-visual-metrics">
                  <div><small>TRADE JOURNAL</small><strong>Organised</strong><i /></div>
                  <div><small>RISK PLANNING</small><strong>Structured</strong><i /></div>
                  <div><small>PERFORMANCE</small><strong>In focus</strong><i /></div>
                </div>
                <div className="landing-chart">
                  <div className="landing-chart-label"><span>Performance review</span><span>Illustrative interface</span></div>
                  <svg viewBox="0 0 720 150" role="img" aria-label="Decorative abstract analytics line">
                    <defs>
                      <linearGradient id="edgeLine" x1="0" x2="1"><stop offset="0%" stopColor="#6F869E" /><stop offset="100%" stopColor="#4CA3C8" /></linearGradient>
                      <linearGradient id="edgeFill" x1="0" x2="0" y1="0" y2="1"><stop offset="0%" stopColor="#315570" stopOpacity=".34" /><stop offset="100%" stopColor="#315570" stopOpacity="0" /></linearGradient>
                    </defs>
                    <path d="M0 116 C45 108 55 88 95 96 S145 112 185 78 S245 91 280 70 S335 88 380 52 S430 70 470 43 S530 57 565 28 S635 50 720 12 L720 150 L0 150Z" fill="url(#edgeFill)" />
                    <path d="M0 116 C45 108 55 88 95 96 S145 112 185 78 S245 91 280 70 S335 88 380 52 S430 70 470 43 S530 57 565 28 S635 50 720 12" fill="none" stroke="url(#edgeLine)" strokeWidth="2.5" strokeLinecap="round" />
                  </svg>
                </div>
              </div>
            </div>
          </div>
          <div className="landing-footnote">A focused workspace for deliberate trading.</div>
        </section>
        <section id="platform" className="landing-platform">
          <div className="landing-section-heading">
            <div><span>THE EDGENEST PLATFORM</span><h2>One connected view<br />of your trading operation.</h2></div>
            <p>Less noise. A clearer view of the infrastructure, risk, execution and intelligence behind every trading decision.</p>
          </div>
          <div className="landing-capabilities">
            {capabilities.map(({ id, icon: Icon, title, detail }) => (
              <article className="landing-capability" id={id} key={id}>
                <div className="landing-capability-top"><span>{id === "infrastructure" ? "01" : id === "risk" ? "02" : id === "execution" ? "03" : "04"}</span><Icon size={19} /></div>
                <h3>{title}</h3><p>{detail}</p>
              </article>
            ))}
          </div>
        </section>
      </main>
      <footer className="landing-footer">
        <Link href="/" className="landing-brand"><img className="landing-brand-logo" src={EDGENEST_LOGO_SRC} alt="EdgeNest" width={315} height={72} /></Link>
        <span>Clarity for the process. Discipline for the trade.</span>
        <Link href="/waitlist">Join waitlist <ArrowRight size={13} /></Link>
      </footer>
    </div>
  );
}
