"""Bounded, retrying HTTPS event transport from the isolated SDK worker to Rust."""
from __future__ import annotations
import json, queue, threading, time
from typing import Any
import httpx

class RustEventTransport:
    def __init__(self,url:str,token:str,capacity:int=2048):
        if not url.startswith("https://") and not url.startswith("http://127.0.0.1"):
            raise ValueError("Rust ingestion URL must use HTTPS (localhost is allowed for development)")
        if not token.strip():raise ValueError("ingestion token is required")
        self.url=url.rstrip("/")+"/internal/v1/market-data/ctrader/events"
        self._token=token;self._queue:queue.Queue[dict[str,Any]]=queue.Queue(maxsize=capacity)
        self._stop=threading.Event();self._thread:threading.Thread|None=None
    def publish(self,event:dict[str,Any])->None:
        # Called from Twisted's reactor callback. Never block it waiting for network I/O.
        try:self._queue.put_nowait(event)
        except queue.Full:raise RuntimeError("cTrader event queue is full; backpressure limit reached")
    def start(self)->None:
        if self._thread and self._thread.is_alive():return
        self._stop.clear();self._thread=threading.Thread(target=self._run,name="ctrader-rust-transport",daemon=True);self._thread.start()
    def _run(self)->None:
        with httpx.Client(timeout=httpx.Timeout(5.0)) as client:
            while not self._stop.is_set() or not self._queue.empty():
                try:event=self._queue.get(timeout=.25)
                except queue.Empty:continue
                delivered=False
                for attempt in range(5):
                    try:
                        response=client.post(self.url,json=event,headers={"Authorization":f"Bearer {self._token}"})
                        if response.status_code==202:delivered=True;break
                        if response.status_code<500:break
                    except httpx.HTTPError:pass
                    self._stop.wait(min(2**attempt,8))
                self._queue.task_done()
                if not delivered:
                    # Fail closed: surface loss to process supervisor; never silently drop.
                    self._stop.set()
                    break
    def close(self,timeout:float=10)->None:
        self._stop.set()
        if self._thread:self._thread.join(timeout)
    @property
    def pending(self)->int:return self._queue.qsize()
    @property
    def healthy(self)->bool:return bool(self._thread and self._thread.is_alive()) and not self._stop.is_set()
