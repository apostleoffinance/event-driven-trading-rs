"use client";

import { useState, type FormEvent } from "react";
import Link from "next/link";
import { EDGENEST_LOGO_SRC } from "@/lib/brand-assets";
import { ArrowRight, Activity, BarChart3, BrainCircuit, CheckCircle2, Network, ShieldCheck, Workflow } from "lucide-react";

type SignupState = "idle" | "submitting" | "success" | "error";

const capabilities = [
  { icon: Network, title: "Trading Infrastructure", detail: "One connected workspace for your trading operation." },
  { icon: ShieldCheck, title: "Risk", detail: "Keep exposure, limits and discipline in view." },
  { icon: Workflow, title: "Execution", detail: "Bring planning and account activity together." },
  { icon: BrainCircuit, title: "Intelligence", detail: "Turn trading data into clearer decisions." },
];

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
    <main className="waitlist-v2">
      <header className="waitlist-v2-nav">
        <Link href="/" aria-label="EdgeNest home"><img src={EDGENEST_LOGO_SRC} alt="EdgeNest" /></Link>
        <nav aria-label="Platform capabilities">
          <a href="#infrastructure">Trading Infrastructure</a><a href="#risk">Risk</a><a href="#execution">Execution</a><a href="#intelligence">Intelligence</a>
        </nav>
        <div className="waitlist-v2-actions"><Link href="/login">Sign in</Link><a className="waitlist-v2-nav-cta" href="#join-waitlist">Join waitlist <ArrowRight size={14}/></a></div>
      </header>

      <section className="waitlist-v2-hero">
        <div className="waitlist-v2-copy">
          <span className="waitlist-v2-kicker"><i/> EARLY ACCESS</span>
          <h1>Trade with a clearer<br/><span>point of view.</span></h1>
          <p>One workspace for position sizing, trade journaling, performance analytics and risk oversight.</p>
          <a className="waitlist-v2-primary" href="#join-waitlist">Get early access <ArrowRight size={16}/></a>
          <p className="waitlist-v2-footnote">A focused workspace for deliberate trading.</p>
        </div>
        <div className="waitlist-v2-preview" aria-label="Illustrative EdgeNest trading workspace">
          <div className="waitlist-v2-preview-top"><span className="waitlist-v2-dots"><i/><i/><i/></span><span>EDGE / OVERVIEW</span><b>PAPER</b></div>
          <div className="waitlist-v2-preview-main">
            <aside><span><Activity size={15}/></span><span><BarChart3 size={15}/></span><span><ShieldCheck size={15}/></span></aside>
            <div className="waitlist-v2-preview-content">
              <div className="waitlist-v2-preview-heading"><small>WORKSPACE</small><strong>Trading overview</strong><em>● SYSTEM READY</em></div>
              <div className="waitlist-v2-preview-metrics"><div><small>TRADE JOURNAL</small><b>Organised</b></div><div><small>RISK PLANNING</small><b>Structured</b></div><div><small>PERFORMANCE</small><b>In focus</b></div></div>
              <div className="waitlist-v2-chart"><div><span>Performance review</span><small>Illustrative interface</small></div><svg viewBox="0 0 720 150" role="img" aria-label="Illustrative performance trend"><defs><linearGradient id="waitlist-v2-line"><stop stopColor="#6F9BB8"/><stop offset="100%" stopColor="#4CA3C8"/></linearGradient><linearGradient id="waitlist-v2-fill" x1="0" x2="0" y1="0" y2="1"><stop stopColor="#315570" stopOpacity=".35"/><stop offset="100%" stopColor="#315570" stopOpacity="0"/></linearGradient></defs><path d="M0 116 C45 108 55 88 95 96 S145 112 185 78 S245 91 280 70 S335 88 380 52 S430 70 470 43 S530 57 565 28 S635 50 720 12 L720 150 L0 150Z" fill="url(#waitlist-v2-fill)"/><path d="M0 116 C45 108 55 88 95 96 S145 112 185 78 S245 91 280 70 S335 88 380 52 S430 70 470 43 S530 57 565 28 S635 50 720 12" fill="none" stroke="url(#waitlist-v2-line)" strokeWidth="2.5" strokeLinecap="round"/></svg></div>
            </div>
          </div>
        </div>
      </section>

      <section className="waitlist-v2-capabilities" aria-label="EdgeNest capabilities">
        {capabilities.map(({icon: Icon,title,detail},index)=><article id={["infrastructure","risk","execution","intelligence"][index]} key={title}><span>0{index+1}</span><Icon size={19}/><h2>{title}</h2><p>{detail}</p></article>)}
      </section>

      <section className="waitlist-v2-signup" id="join-waitlist">
        <div className="waitlist-v2-intro"><span className="waitlist-v2-kicker">BE FIRST IN</span><h2>Get on the<br/><span>EdgeNest waitlist.</span></h2><p>Join the early-access list. Tell us a little about how you trade so we can make your first experience count.</p><div><CheckCircle2 size={16}/> Journal access will be free.</div></div>
        <form className="waitlist-v2-form" onSubmit={submit}>
          <div className="waitlist-v2-form-heading"><div><b>Request early access</b><small>Fields marked * are required.</small></div><span>01 / 01</span></div>
          <div className="waitlist-v2-fields">
            <label>Full name *<input name="full_name" autoComplete="name" placeholder="Your name" required maxLength={120}/></label>
            <label>Email address *<input name="email" type="email" autoComplete="email" placeholder="you@example.com" required maxLength={254}/></label>
            <label>Phone number <em>Optional</em><input name="phone" type="tel" autoComplete="tel" placeholder="+234 800 000 0000" maxLength={32}/></label>
            <label>Telegram ID <em>Optional</em><input name="telegram_id" placeholder="@username" maxLength={64}/></label>
            <label>Country<input name="country" autoComplete="country-name" placeholder="Where are you based?" maxLength={100}/></label>
            <label>Primary market<select name="primary_market" defaultValue=""><option value="">Select your market</option><option>Forex</option><option>Crypto</option><option>Commodities</option><option>Indices</option><option>Multi-market</option></select></label>
            <label className="waitlist-v2-wide">Referral code <em>Optional</em><input name="referral_code" placeholder="Have an invite or referral code?" maxLength={64}/></label>
          </div>
          <label className="waitlist-v2-consent"><input type="checkbox" required/><span>I agree to receive EdgeNest early-access updates and understand I can unsubscribe at any time.</span></label>
          <button type="submit" disabled={state==="submitting"}>{state==="submitting"?"Submitting...":"Join the waitlist"} <ArrowRight size={16}/></button>
          {message&&<p className={`waitlist-v2-feedback ${state}`} role="status">{message}</p>}
          <p className="waitlist-v2-privacy">Your details are used only for EdgeNest access and product updates. We don&apos;t sell your personal information.</p>
        </form>
      </section>
      <footer className="waitlist-v2-footer"><Link href="/"><img src={EDGENEST_LOGO_SRC} alt="EdgeNest"/></Link><span>Clarity for the process. Discipline for the trade.</span><a href="mailto:hello@edgenest.app">Contact the team <ArrowRight size={13}/></a></footer>
    </main>
  );
}
