"""Conservative per-connection request limiter (historical and normal buckets)."""
from __future__ import annotations

import time


class TokenBucket:
    def __init__(self, rate: float, capacity: int, clock=time.monotonic):
        if rate <= 0 or capacity < 1:
            raise ValueError("rate and capacity must be positive")
        self.rate, self.capacity, self._clock = rate, float(capacity), clock
        self._tokens = float(capacity)
        self._updated = clock()

    def try_acquire(self, tokens: float = 1.0) -> bool:
        if tokens <= 0 or tokens > self.capacity:
            raise ValueError("requested tokens are outside bucket capacity")
        now = self._clock()
        self._tokens = min(self.capacity, self._tokens + max(0.0, now - self._updated) * self.rate)
        self._updated = now
        if self._tokens < tokens:
            return False
        self._tokens -= tokens
        return True


class CTraderRateLimiter:
    """Uses a deliberately lower ceiling than Spotware's documented maxima."""
    def __init__(self):
        self.normal = TokenBucket(rate=40, capacity=40)
        self.historical = TokenBucket(rate=4, capacity=4)

    def acquire(self, *, historical: bool = False) -> bool:
        return (self.historical if historical else self.normal).try_acquire()
