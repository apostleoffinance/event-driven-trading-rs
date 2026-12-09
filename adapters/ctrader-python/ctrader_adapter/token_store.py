"""AES-256-GCM encrypted cTrader token persistence. Key is supplied by secret manager."""
from __future__ import annotations
import base64, json, os, tempfile, time
from pathlib import Path
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from .oauth import TokenSet

class EncryptedTokenStore:
    def __init__(self,path:str,key_b64:str):
        try:self._key=base64.urlsafe_b64decode(key_b64+"="*((4-len(key_b64)%4)%4))
        except Exception as exc:raise ValueError("CTRADER_TOKEN_KEY must be URL-safe base64") from exc
        if len(self._key)!=32:raise ValueError("CTRADER_TOKEN_KEY must decode to exactly 32 bytes")
        self.path=Path(path)
    def save(self,tokens:TokenSet)->None:
        nonce=os.urandom(12);plain=json.dumps({"access_token":tokens.access_token,"refresh_token":tokens.refresh_token,"expires_in":tokens.expires_in,"token_type":tokens.token_type,"saved_at":time.time()}).encode()
        blob=b"ENCT1"+nonce+AESGCM(self._key).encrypt(nonce,plain,b"edgenest-ctrader-token-v1")
        self.path.parent.mkdir(parents=True,exist_ok=True,mode=0o700)
        fd,tmp=tempfile.mkstemp(prefix=".ctrader-token-",dir=self.path.parent)
        try:
            os.fchmod(fd,0o600)
            with os.fdopen(fd,"wb") as out:out.write(blob);out.flush();os.fsync(out.fileno())
            os.replace(tmp,self.path);os.chmod(self.path,0o600)
        finally:
            if os.path.exists(tmp):os.unlink(tmp)
    def load(self)->TokenSet|None:
        if not self.path.exists():return None
        raw=self.path.read_bytes()
        if len(raw)<33 or raw[:5]!=b"ENCT1":raise ValueError("encrypted cTrader token file has an invalid format")
        try:
            plain=AESGCM(self._key).decrypt(raw[5:17],raw[17:],b"edgenest-ctrader-token-v1")
            data=json.loads(plain)
            remaining=int(data["expires_in"]-(time.time()-float(data["saved_at"])))
            # An expired access token can still have a valid refresh token.
            # Force the manager to refresh immediately after process restart.
            remaining=max(1,remaining)
            return TokenSet(str(data["access_token"]),str(data["refresh_token"]),remaining,str(data.get("token_type","Bearer")))
        except ValueError as exc:
            if "expired" in str(exc):raise
            raise ValueError("cannot decrypt cTrader token file; verify secret key") from None
        except Exception:raise ValueError("cannot decrypt cTrader token file; verify secret key") from None
    def delete(self)->None:
        self.path.unlink(missing_ok=True)
