"""Managed demo-only cTrader worker entry point."""
from __future__ import annotations
import asyncio, os, signal, time, threading
from .config import ConnectorConfig
from .event_transport import RustEventTransport
from .oauth import CTraderTokenClient, OAuthTokenManager
from .sdk_session import DemoReadOnlySession
from .token_store import EncryptedTokenStore

def run()->None:
    config=ConnectorConfig.from_env()
    secret=os.environ["CTRADER_CLIENT_SECRET"]
    token_key=os.environ["CTRADER_TOKEN_KEY"]
    token_path=os.environ.get("CTRADER_TOKEN_FILE","/var/lib/edgenest/ctrader/tokens.enc")
    rust_url=os.environ["CTRADER_RUST_INGEST_URL"]
    ingest_token=os.environ["CTRADER_INGEST_TOKEN"]
    account_id=int(os.environ["CTRADER_ACCOUNT_ID"])
    store=EncryptedTokenStore(token_path,token_key)
    tokens=store.load()
    if tokens is None:raise RuntimeError("no encrypted cTrader token found; complete OAuth bootstrap before starting worker")
    transport=RustEventTransport(rust_url,ingest_token);transport.start()
    token_client=CTraderTokenClient(config.client_id,secret,config.redirect_uri)
    manager=OAuthTokenManager(token_client,tokens)
    from twisted.internet import reactor
    reactor_thread=threading.Thread(target=lambda: reactor.run(installSignalHandlers=False),name="ctrader-twisted-reactor",daemon=True)
    reactor_thread.start()
    for _ in range(100):
        if reactor.running:break
        time.sleep(0.05)
    if not reactor.running:raise RuntimeError("Twisted reactor failed to start")
    def on_reactor_thread(fn,*args):
        completed=threading.Event()
        failure=[]
        def invoke():
            try:fn(*args)
            except Exception as exc:failure.append(exc)
            finally:completed.set()
        reactor.callFromThread(invoke)
        if not completed.wait(10):raise RuntimeError("Twisted reactor command timed out")
        if failure:raise RuntimeError("Twisted reactor command failed") from None

    stop=asyncio.Event()
    force_refresh=asyncio.Event()
    loop=asyncio.new_event_loop();asyncio.set_event_loop(loop)

    def on_sdk_event(event):
        if isinstance(event,dict) and "schema_version" in event:
            transport.publish(event)
        elif isinstance(event,dict) and event.get("state")=="token_invalidated":
            loop.call_soon_threadsafe(force_refresh.set)
    for sig in (signal.SIGINT,signal.SIGTERM):
        try:loop.add_signal_handler(sig,stop.set)
        except NotImplementedError:pass
    async def supervise():
        session=None
        try:
            while not stop.is_set():
                try:
                    current=await manager.refresh_if_needed()
                    if current is not tokens:store.save(current)
                    session=DemoReadOnlySession(config,secret,current.access_token,account_id,on_sdk_event)
                    on_reactor_thread(session.start)
                    # SDK/Twisted reactor owns its own lifecycle; this supervisor
                    # observes worker health and rotates tokens before expiry.
                    while not stop.is_set():
                        await asyncio.sleep(5)
                        if force_refresh.is_set():
                            force_refresh.clear()
                            refreshed=await manager.refresh_if_needed(force=True)
                        else:
                            refreshed=await manager.refresh_if_needed()
                        if refreshed.refresh_token!=current.refresh_token:
                            store.save(refreshed)
                            on_reactor_thread(session.update_access_token,refreshed.access_token)
                            on_reactor_thread(session.reauthorize_account)
                            current=refreshed
                        if transport.pending>1800:raise RuntimeError("Rust event transport backpressure threshold reached")
                        if not transport.healthy:raise RuntimeError("Rust event transport stopped after delivery failure")
                except Exception:
                    if stop.is_set():break
                    await asyncio.sleep(5)
                finally:
                    if session:
                        on_reactor_thread(session.stop)
                        session=None
        finally:
            transport.close()
            if reactor.running:reactor.callFromThread(reactor.stop)
            reactor_thread.join(timeout=5)
            await token_client.aclose()
    try:loop.run_until_complete(supervise())
    finally:loop.close()
if __name__=="__main__":run()
