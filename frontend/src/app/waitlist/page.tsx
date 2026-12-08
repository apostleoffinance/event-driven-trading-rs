"use client";

import { useState, type FormEvent } from "react";
import Link from "next/link";
import { ArrowRight, BarChart3, CheckCircle2, ChevronRight, CircleDollarSign, Layers3, ShieldCheck, Sparkles, TrendingUp } from "lucide-react";

type SignupState = "idle" | "submitting" | "success" | "error";

export default function WaitlistPage() {
  const [state, setState] = useState<SignupState>("idle");
  const [message, setMessage] = useState("");

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = event.currentTarget;
    const data = new FormData(form);
    setState("submitting");
    setMessage("");
    try {
      const response = await fetch("/api/bff/gateway/api/v1/waitlist", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          full_name: data.get("full_name"),
          email: data.get("email"),
          phone: data.get("phone") || null,
          telegram_id: data.get("telegram_id") || null,
          country: data.get("country") || null,
          primary_market: data.get("primary_market") || null,
          referral_code: data.get("referral_code") || null,
        }),
      });
      if (!response.ok) throw new Error(response.status === 404 ? "Waitlist registration is not connected yet. Please try again shortly." : "We couldn't submit your request. Please try again.");
      setState("success");
      setMessage("You're on the list. We'll be in touch when early access opens.");
      form.reset();
    } catch (error) {
      setState("error");
      setMessage(error instanceof Error ? error.message : "Something went wrong. Please try again.");
    }
  }

  return (
    <main className="waitlist-page">
      <div className="waitlist-glow waitlist-glow-one" />
      <div className="waitlist-glow waitlist-glow-two" />
      <div className="waitlist-frame">
        <header className="waitlist-nav">
          <Link className="waitlist-brand" href="/" aria-label="EdgeNest home">
            <span className="waitlist-brand-mark"><Layers3 size={19} strokeWidth={2.5} /></span>
            <span>EdgeNest</span>
            <span className="waitlist-paper">PAPER</span>
          </Link>
          <a className="waitlist-nav-cta" href="#join-waitlist">Join waitlist <ArrowRight size={14} /></a>
        </header>

        <section className="waitlist-hero">
          <div className="waitlist-copy">
            <span className="waitlist-eyebrow"><Sparkles size={13} /> EARLY ACCESS</span>
            <h1>Trade with<br /><span>greater clarity.</span></h1>
            <p className="waitlist-lede">Your trading operations, performance and risk — in one command centre. Get early access to EdgeNest and help shape the tools serious traders use every day.</p>
            <a className="waitlist-primary-cta" href="#join-waitlist">Get early access <ArrowRight size={16} /></a>
            <div className="waitlist-proof"><span className="waitlist-proof-icon"><ShieldCheck size={16} /></span><span>Built for disciplined traders. Your journal is free.</span></div>
          </div>

          <div className="waitlist-product-wrap" aria-label="Preview of the EdgeNest trading dashboard">
            <div className="waitlist-product-glass">
              <div className="preview-topline"><span className="preview-avatar">E</span><div><b>Good trading, Alex.</b><small>Your command centre</small></div><span className="preview-live"><i /> PAPER</span></div>
              <div className="preview-metrics">
                <div className="preview-metric"><small>JOURNAL NET P&amp;L</small><strong className="preview-green">+$2,485.60</strong><span>Across selected accounts</span></div>
                <div className="preview-metric"><small>CLOSED TRADES</small><strong>48</strong><span>32 wins · 16 losses</span></div>
              </div>
              <div className="preview-chart-card">
                <div className="preview-chart-heading"><span>Performance overview</span><small>LAST 30 DAYS</small></div>
                <div className="preview-chart">
                  <svg viewBox="0 0 520 175" role="img" aria-label="Illustrative upward performance chart">
                    <defs><linearGradient id="waitlistArea" x1="0" x2="0" y1="0" y2="1"><stop offset="0%" stopColor="#ff982f" stopOpacity=".34"/><stop offset="100%" stopColor="#ff982f" stopOpacity="0"/></linearGradient></defs>
                    <path d="M0 145 C35 135 45 150 78 119 S125 128 155 96 S204 114 238 83 S284 100 318 65 S366 82 398 47 S450 57 520 18 L520 175 L0 175Z" fill="url(#waitlistArea)"/>
                    <path d="M0 145 C35 135 45 150 78 119 S125 128 155 96 S204 114 238 83 S284 100 318 65 S366 82 398 47 S450 57 520 18" fill="none" stroke="#ff982f" strokeWidth="3" strokeLinecap="round"/>
                    <path d="M0 45H520 M0 95H520 M0 145H520" stroke="#ffffff" strokeOpacity=".08" strokeDasharray="4 6"/>
                  </svg>
                </div>
                <div className="preview-axis"><span>01 NOV</span><span>15 NOV</span><span>30 NOV</span></div>
              </div>
              <div className="preview-bottom">
                <div><span className="preview-bottom-icon"><BarChart3 size={15}/></span><span><b>Analytics Lab</b><small>Understand your edge</small></span></div>
                <div><span className="preview-bottom-icon"><ShieldCheck size={15}/></span><span><b>Risk Center</b><small>Stay within your limits</small></span></div>
              </div>
            </div>
            <div className="waitlist-orbit orbit-one" /><div className="waitlist-orbit orbit-two" />
          </div>
        </section>

        <section className="waitlist-feature-strip" aria-label="Platform features">
          <div><TrendingUp size={17}/><span><b>Performance</b><small>Know what is working</small></span></div>
          <div><ShieldCheck size={17}/><span><b>Risk management</b><small>Trade within your rules</small></span></div>
          <div><BarChart3 size={17}/><span><b>Trading journal</b><small>Build a repeatable process</small></span></div>
          <div><CircleDollarSign size={17}/><span><b>Multi-market</b><small>One connected workspace</small></span></div>
        </section>

        <section className="waitlist-signup" id="join-waitlist">
          <div className="waitlist-signup-intro">
            <span className="waitlist-eyebrow">BE FIRST IN</span>
            <h2>Get on the<br /><span>EdgeNest waitlist.</span></h2>
            <p>Join the early-access list. Tell us a little about how you trade so we can make your first experience count.</p>
            <div className="waitlist-free-note"><CheckCircle2 size={16}/> Journal access will be free.</div>
          </div>
          <form className="waitlist-form" onSubmit={submit}>
            <div className="waitlist-form-heading"><div><b>Request early access</b><small>Fields marked * are required.</small></div><span>01 / 01</span></div>
            <div className="waitlist-fields">
              <label className="waitlist-field"><span>Full name *</span><input name="full_name" autoComplete="name" placeholder="Your name" required maxLength={120}/></label>
              <label className="waitlist-field"><span>Email address *</span><input name="email" type="email" autoComplete="email" placeholder="you@example.com" required maxLength={254}/></label>
              <label className="waitlist-field"><span>Phone number <em>Optional</em></span><input name="phone" type="tel" autoComplete="tel" placeholder="+234 800 000 0000" maxLength={32}/></label>
              <label className="waitlist-field"><span>Telegram ID <em>Optional</em></span><input name="telegram_id" placeholder="@username" maxLength={64}/></label>
              <label className="waitlist-field"><span>Country</span><input name="country" autoComplete="country-name" placeholder="Where are you based?" maxLength={100}/></label>
              <label className="waitlist-field"><span>Primary market</span><select name="primary_market" defaultValue=""><option value="">Select your market</option><option>Forex</option><option>Crypto</option><option>Commodities</option><option>Indices</option><option>Multi-market</option></select></label>
              <label className="waitlist-field waitlist-field-wide"><span>Referral code <em>Optional</em></span><input name="referral_code" placeholder="Have an invite or referral code?" maxLength={64}/></label>
            </div>
            <label className="waitlist-consent"><input type="checkbox" required/><span>I agree to receive EdgeNest early-access updates and understand I can unsubscribe at any time.</span></label>
            <button className="waitlist-submit" type="submit" disabled={state === "submitting"}>{state === "submitting" ? "Submitting..." : "Join the waitlist"} <ArrowRight size={16}/></button>
            {message && <p className={`waitlist-feedback ${state}`} role="status">{message}</p>}
            <p className="waitlist-privacy">Your details are used only for EdgeNest access and product updates. We don&apos;t sell your personal information.</p>
          </form>
        </section>
        <footer className="waitlist-footer"><Link className="waitlist-brand" href="/"><span className="waitlist-brand-mark"><Layers3 size={17}/></span><span>EdgeNest</span></Link><span>Trading with structure. Growing with intention.</span><a href="mailto:hello@edgenest.app">Contact the team <ChevronRight size={13}/></a></footer>
      </div>
    </main>
  );
}
